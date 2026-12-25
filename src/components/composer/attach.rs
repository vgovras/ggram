use gettextrs::gettext;
use std::path::{Path, PathBuf};

use relm4::adw::prelude::*;
use relm4::gtk::{self, gio};
use tdlib_rs::enums::{InputFile, InputMessageContent};
use tdlib_rs::types::{FormattedText, InputFileLocal, InputMessageDocument, InputMessagePhoto};

const PHOTO_EXTENSIONS: [&str; 4] = ["jpg", "jpeg", "png", "webp"];

/// TDLib's largest album.
pub const ALBUM_MAX: usize = 10;

/// The picked files, as the preview sends them.
#[derive(Debug)]
pub struct Attachments {
    pub images: Vec<PathBuf>,
    pub files: Vec<PathBuf>,
    pub caption: String,
    /// Images go as photos (Telegram compresses them) rather than as documents.
    pub as_photos: bool,
    /// Images go together, in albums of up to `ALBUM_MAX`.
    pub is_grouped: bool,
}

impl Attachments {
    /// The contents of each message or album in order; the first one carries the caption.
    pub fn into_messages(
        self,
        mut caption: Option<FormattedText>,
    ) -> Vec<Vec<InputMessageContent>> {
        let album = if self.is_grouped { ALBUM_MAX } else { 1 };
        let mut messages: Vec<Vec<InputMessageContent>> = Vec::new();
        for images in self.images.chunks(album) {
            let is_album = images.len() > 1;
            messages.push(
                images
                    .iter()
                    .map(|path| file_content(path, caption.take(), self.as_photos, is_album))
                    .collect(),
            );
        }
        for path in &self.files {
            messages.push(vec![file_content(path, caption.take(), false, false)]);
        }
        messages
    }
}

pub fn pick_files(parent: &impl IsA<gtk::Widget>, on_pick: impl FnOnce(Vec<PathBuf>) + 'static) {
    let window = parent.root().and_downcast::<gtk::Window>();
    let dialog = gtk::FileDialog::builder()
        .title(gettext("Add Files"))
        .modal(true)
        .build();

    dialog.open_multiple(window.as_ref(), gio::Cancellable::NONE, move |result| {
        let Ok(files) = result else { return };
        let files = files.iter::<gio::File>().flatten();
        let paths: Vec<_> = files.filter_map(|file| file.path()).collect();
        if !paths.is_empty() {
            on_pick(paths);
        }
    });
}

fn file_content(
    path: &Path,
    caption: Option<FormattedText>,
    as_photo: bool,
    is_album: bool,
) -> InputMessageContent {
    let file = InputFile::Local(InputFileLocal {
        path: path.to_string_lossy().into_owned(),
    });

    if !as_photo {
        return InputMessageContent::InputMessageDocument(InputMessageDocument {
            document: file,
            thumbnail: None,
            // An album holds one type only.
            disable_content_type_detection: is_album,
            caption,
        });
    }
    InputMessageContent::InputMessagePhoto(InputMessagePhoto {
        photo: file,
        thumbnail: None,
        added_sticker_file_ids: Vec::new(),
        width: 0,
        height: 0,
        caption,
        show_caption_above_media: false,
        self_destruct_type: None,
        has_spoiler: false,
    })
}

pub fn is_photo(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            PHOTO_EXTENSIONS.contains(&extension.to_ascii_lowercase().as_str())
        })
}
