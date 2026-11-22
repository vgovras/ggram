//! Small chat and profile photos: downloaded through TDLib once, decoded once on a worker
//! thread, shared by the chat list, the chat header and group message rows.

use std::cell::Cell;
use std::rc::Rc;

use relm4::adw;
use relm4::gtk::gdk;
use tdlib_rs::enums;
use tdlib_rs::functions;
use tdlib_rs::types::File;

use crate::libs::textures::{self, TextureCache};
use crate::td;

/// The largest avatar is 96 px; twice that keeps it sharp on HiDPI screens.
const DECODE_SIZE: (i32, i32) = (192, 192);
const CACHE_BYTES: usize = 32 * 1024 * 1024;

thread_local! {
    /// Textures by TDLib file id; a new photo gets a new file id.
    static TEXTURES: TextureCache<i32> = TextureCache::new(CACHE_BYTES);
}

/// The photo, if it's decoded. Otherwise starts loading it and calls `on_ready` once done.
/// Never decodes on the main thread: a JPEG decode there drops frames mid-animation.
pub fn get(file: &File, on_ready: impl FnOnce() + 'static) -> Option<gdk::Texture> {
    if let Some(texture) = TEXTURES.with(|cache| cache.get(&file.id)) {
        return Some(texture);
    }

    let file_id = file.id;
    let local_path = file
        .local
        .is_downloading_completed
        .then(|| file.local.path.clone());
    let decode = async move {
        let path = match local_path {
            Some(path) => path,
            None => download(file_id).await?,
        };
        textures::decode_file(path, DECODE_SIZE).await
    };
    TEXTURES.with(|cache| cache.load(file_id, decode, on_ready));
    None
}

/// Shows `photo` on a list row's avatar, loading it only now that the row is visible.
/// `bound_file` remembers which photo the recycled widget shows, so a late load for a
/// previous row is dropped.
pub fn bind(avatar: &adw::Avatar, bound_file: &Rc<Cell<i32>>, photo: Option<&File>) {
    bound_file.set(photo.map_or(0, |file| file.id));
    let Some(file) = photo else {
        avatar.set_custom_image(None::<&gdk::Paintable>);
        return;
    };

    let (widget, bound, file_id) = (avatar.clone(), bound_file.clone(), file.id);
    let texture = get(file, move || {
        if bound.get() != file_id {
            return;
        }
        let texture = TEXTURES.with(|cache| cache.get(&file_id));
        widget.set_custom_image(texture.as_ref());
    });
    avatar.set_custom_image(texture.as_ref());
}

pub fn clear() {
    TEXTURES.with(TextureCache::clear);
}

/// Downloads the file and returns its local path.
async fn download(file_id: i32) -> Option<String> {
    let result = functions::download_file(file_id, 1, 0, 0, true, td::client_id()).await;
    let Ok(enums::File::File(file)) = result else {
        return None;
    };
    Some(file.local.path)
}
