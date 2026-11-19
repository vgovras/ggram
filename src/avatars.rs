//! Small chat and profile photos: downloaded through TDLib once, decoded once on a worker
//! thread, shared by the chat list, the chat header and group message rows.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use relm4::adw;
use relm4::gtk::{gdk, gio};
use tdlib_rs::enums;
use tdlib_rs::functions;
use tdlib_rs::types::File;

use crate::td;

type Waiter = Box<dyn FnOnce()>;

thread_local! {
    /// Textures by TDLib file id; a new photo gets a new file id.
    static TEXTURES: RefCell<HashMap<i32, gdk::Texture>> = RefCell::default();
    /// Loads in flight (download and/or decode) and the callbacks waiting for each.
    static WAITERS: RefCell<HashMap<i32, Vec<Waiter>>> = RefCell::default();
}

/// The photo, if it's decoded. Otherwise starts loading it and calls `on_ready` once done.
/// Never decodes on the main thread: a JPEG decode there drops frames mid-animation.
pub fn get(file: &File, on_ready: impl FnOnce() + 'static) -> Option<gdk::Texture> {
    if let Some(texture) = TEXTURES.with_borrow(|t| t.get(&file.id).cloned()) {
        return Some(texture);
    }

    let local_path = file
        .local
        .is_downloading_completed
        .then(|| file.local.path.clone());
    wait(file.id, local_path, Box::new(on_ready));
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
        let texture = TEXTURES.with_borrow(|t| t.get(&file_id).cloned());
        widget.set_custom_image(texture.as_ref());
    });
    avatar.set_custom_image(texture.as_ref());
}

pub fn clear() {
    TEXTURES.with_borrow_mut(HashMap::clear);
    WAITERS.with_borrow_mut(HashMap::clear);
}

/// Queues `waiter`; the first waiter for a file starts the download (unless the file is
/// already local) and the decode.
fn wait(file_id: i32, local_path: Option<String>, waiter: Waiter) {
    let is_first = WAITERS.with_borrow_mut(|waiters| {
        let list = waiters.entry(file_id).or_default();
        list.push(waiter);
        list.len() == 1
    });
    if !is_first {
        return;
    }

    relm4::spawn_local(async move {
        let texture = match local_path {
            Some(path) => decode(path).await,
            None => download(file_id).await,
        };
        let waiters = WAITERS
            .with_borrow_mut(|w| w.remove(&file_id))
            .unwrap_or_default();
        let Some(texture) = texture else {
            return;
        };

        TEXTURES.with_borrow_mut(|t| t.insert(file_id, texture));
        waiters.into_iter().for_each(|notify| notify());
    });
}

async fn download(file_id: i32) -> Option<gdk::Texture> {
    let result = functions::download_file(file_id, 1, 0, 0, true, td::client_id()).await;
    let Ok(enums::File::File(file)) = result else {
        return None;
    };
    decode(file.local.path).await
}

/// `Texture::from_filename` is thread-safe; run it on GIO's blocking pool.
async fn decode(path: String) -> Option<gdk::Texture> {
    gio::spawn_blocking(move || gdk::Texture::from_filename(path).ok())
        .await
        .ok()
        .flatten()
}
