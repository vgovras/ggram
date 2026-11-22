use std::path::{Path, PathBuf};

use relm4::adw::prelude::*;
use relm4::gtk::{self, gio};
use tdlib_rs::enums::{InputFile, InputMessageContent};
use tdlib_rs::types::{InputFileLocal, InputMessageDocument, InputMessagePhoto};

const PHOTO_EXTENSIONS: [&str; 4] = ["jpg", "jpeg", "png", "webp"];

pub fn pick_file(parent: &impl IsA<gtk::Widget>, on_pick: impl FnOnce(PathBuf) + 'static) {
    let window = parent.root().and_downcast::<gtk::Window>();
    let dialog = gtk::FileDialog::builder()
        .title("Send File")
        .modal(true)
        .build();

    dialog.open(window.as_ref(), gio::Cancellable::NONE, move |result| {
        if let Some(path) = result.ok().and_then(|file| file.path()) {
            on_pick(path);
        }
    });
}

pub fn file_content(path: &Path) -> InputMessageContent {
    let file = InputFile::Local(InputFileLocal {
        path: path.to_string_lossy().into_owned(),
    });

    if !is_photo(path) {
        return InputMessageContent::InputMessageDocument(InputMessageDocument {
            document: file,
            thumbnail: None,
            disable_content_type_detection: false,
            caption: None,
        });
    }
    InputMessageContent::InputMessagePhoto(InputMessagePhoto {
        photo: file,
        thumbnail: None,
        added_sticker_file_ids: Vec::new(),
        width: 0,
        height: 0,
        caption: None,
        show_caption_above_media: false,
        self_destruct_type: None,
        has_spoiler: false,
    })
}

fn is_photo(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            PHOTO_EXTENSIONS.contains(&extension.to_ascii_lowercase().as_str())
        })
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::is_photo;

    #[test]
    fn images_are_photos_and_the_rest_documents() {
        assert!(is_photo(Path::new("/tmp/cat.JPG")));
        assert!(is_photo(Path::new("shot.webp")));
        assert!(!is_photo(Path::new("report.pdf")));
        assert!(!is_photo(Path::new("noextension")));
    }
}
