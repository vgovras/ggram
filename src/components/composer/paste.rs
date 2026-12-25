use gettextrs::gettext;
use std::path::{Path, PathBuf};

use relm4::gtk::prelude::*;
use relm4::gtk::{gdk, gio, glib};
use relm4::{ComponentSender, gtk};

use super::{Composer, ComposerMsg, ComposerOutput};
use crate::libs::paths;

pub const DIRECTORY: &str = "pasted";

/// Image types Telegram accepts as they are, with the extension of the saved file.
const IMAGES: [(&str, &str); 3] = [
    ("image/png", "png"),
    ("image/jpeg", "jpg"),
    ("image/webp", "webp"),
];

/// Pasting an image or a copied file opens the attachment preview; text is pasted as usual.
pub fn install(view: &gtk::TextView, sender: &ComponentSender<Composer>) {
    let sender = sender.clone();
    view.connect_paste_clipboard(move |view| {
        let clipboard = view.clipboard();
        let formats = clipboard.formats().union_deserialize_types();
        let has_files = formats.contains_type(gdk::FileList::static_type());
        // Office apps offer copied text as a picture too: the text wins.
        let has_image = !formats.contains_type(glib::Type::STRING)
            && IMAGES
                .iter()
                .any(|(mime, _)| formats.contain_mime_type(mime));
        if !has_files && !has_image {
            return;
        }

        view.stop_signal_emission_by_name("paste-clipboard");
        let (view, sender) = (view.clone(), sender.clone());
        glib::spawn_future_local(async move {
            if has_files && let Some(path) = copied_file(&clipboard).await {
                sender.input(ComposerMsg::Preview(path));
            } else if has_image {
                match save_image(&clipboard).await {
                    Ok(path) => sender.input(ComposerMsg::Preview(path)),
                    Err(_) => {
                        let error = gettext("Could not paste the image");
                        let _ = sender.output(ComposerOutput::Toast(error));
                    }
                }
            } else {
                view.buffer().paste_clipboard(&clipboard, None, true);
            }
        });
    });
}

/// The copied file, if it is a single local one: the preview shows one file.
async fn copied_file(clipboard: &gdk::Clipboard) -> Option<PathBuf> {
    let value = clipboard
        .read_value_future(gdk::FileList::static_type(), glib::Priority::DEFAULT)
        .await
        .ok()?;
    let files = value.get::<gdk::FileList>().ok()?.files();
    let [file] = files.as_slice() else {
        return None;
    };
    file.path().filter(|path| path.is_file())
}

/// Stores the clipboard's image as it is, without decoding it on the main thread.
async fn save_image(clipboard: &gdk::Clipboard) -> Result<PathBuf, glib::Error> {
    let (stream, mime) = clipboard
        .read_future(&IMAGES.map(|(mime, _)| mime), glib::Priority::DEFAULT)
        .await?;
    let extension = IMAGES
        .iter()
        .find(|(known, _)| *known == mime)
        .map_or("png", |(_, extension)| extension);
    let path = paths::new_cache_file(DIRECTORY, extension)
        .map_err(|error| glib::Error::new(gio::IOErrorEnum::Failed, &error.to_string()))?;

    let saved = write(&stream, &path).await;
    if saved.is_err() {
        let _ = std::fs::remove_file(&path);
    }
    saved.map(|()| path)
}

async fn write(stream: &gio::InputStream, path: &Path) -> Result<(), glib::Error> {
    let output = gio::File::for_path(path)
        .create_future(gio::FileCreateFlags::PRIVATE, glib::Priority::DEFAULT)
        .await?;
    let flags =
        gio::OutputStreamSpliceFlags::CLOSE_SOURCE | gio::OutputStreamSpliceFlags::CLOSE_TARGET;
    let size = output
        .splice_future(stream, flags, glib::Priority::DEFAULT)
        .await?;
    if size == 0 {
        return Err(glib::Error::new(gio::IOErrorEnum::Failed, "Empty image"));
    }
    Ok(())
}
