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

/// What the clipboard holds besides text.
#[derive(Clone, Copy)]
pub struct Offer {
    has_files: bool,
    has_image: bool,
}

/// `None` when only text can be pasted.
pub fn offer(clipboard: &gdk::Clipboard) -> Option<Offer> {
    let formats = clipboard.formats().union_deserialize_types();
    let offer = Offer {
        has_files: formats.contains_type(gdk::FileList::static_type()),
        // Office apps offer copied text as a picture too: the text wins.
        has_image: !formats.contains_type(glib::Type::STRING)
            && IMAGES
                .iter()
                .any(|(mime, _)| formats.contain_mime_type(mime)),
    };
    (offer.has_files || offer.has_image).then_some(offer)
}

/// The copied local files, or the image stored as a file. Empty when the files are elsewhere.
pub async fn read(clipboard: &gdk::Clipboard, offer: Offer) -> Result<Vec<PathBuf>, glib::Error> {
    if offer.has_files {
        let files = copied_files(clipboard).await;
        if !files.is_empty() {
            return Ok(files);
        }
    }
    if offer.has_image {
        return save_image(clipboard).await.map(|path| vec![path]);
    }
    Ok(Vec::new())
}

/// Pasting images or copied files opens the attachment preview; text is pasted as usual.
pub fn install(view: &gtk::TextView, sender: &ComponentSender<Composer>) {
    let sender = sender.clone();
    view.connect_paste_clipboard(move |view| {
        let clipboard = view.clipboard();
        let Some(offer) = offer(&clipboard) else {
            return;
        };

        view.stop_signal_emission_by_name("paste-clipboard");
        let (view, sender) = (view.clone(), sender.clone());
        glib::spawn_future_local(async move {
            match read(&clipboard, offer).await {
                Ok(paths) if paths.is_empty() => {
                    view.buffer().paste_clipboard(&clipboard, None, true);
                }
                Ok(paths) => sender.input(ComposerMsg::Preview(paths)),
                Err(_) => {
                    let error = gettext("Could not paste the image");
                    let _ = sender.output(ComposerOutput::Toast(error));
                }
            }
        });
    });
}

async fn copied_files(clipboard: &gdk::Clipboard) -> Vec<PathBuf> {
    let value = clipboard
        .read_value_future(gdk::FileList::static_type(), glib::Priority::DEFAULT)
        .await;
    let Some(list) = value
        .ok()
        .and_then(|value| value.get::<gdk::FileList>().ok())
    else {
        return Vec::new();
    };
    let paths = list.files().into_iter().filter_map(|file| file.path());
    paths.filter(|path| path.is_file()).collect()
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
