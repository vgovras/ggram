use gettextrs::gettext;
use std::path::{Path, PathBuf};

use relm4::adw::prelude::*;
use relm4::gtk::glib;
use relm4::{adw, gtk};

use super::attach::{Attachment, is_photo};
use crate::features::media;
use crate::libs::format::format_file_size;

const THUMBNAIL_MAX: (i32, i32) = (360, 280);

/// Shows a picked file before it is sent: the picture of an image (decoded on a worker
/// thread), the name and size of any other file, the caption and, for images, whether
/// to compress it.
pub fn present(
    parent: &impl IsA<gtk::Widget>,
    path: PathBuf,
    on_send: impl Fn(Attachment) + 'static,
) {
    let is_image = is_photo(&path);
    let page = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .margin_top(12)
        .margin_bottom(16)
        .margin_start(16)
        .margin_end(16)
        .build();

    if is_image {
        let picture = gtk::Picture::builder()
            .content_fit(gtk::ContentFit::Contain)
            .halign(gtk::Align::Center)
            .build();
        picture.set_size_request(THUMBNAIL_MAX.0, THUMBNAIL_MAX.1);
        page.append(&picture);

        let file = path.to_string_lossy().into_owned();
        glib::spawn_future_local(async move {
            if let Some(texture) = media::decode_fit(file, THUMBNAIL_MAX).await {
                picture.set_paintable(Some(&texture));
            }
        });
    } else {
        page.append(&file_info(&path));
    }

    let options = adw::PreferencesGroup::new();
    let compress = adw::SwitchRow::builder()
        .title(gettext("Compress Image"))
        .active(true)
        .build();
    if is_image {
        options.add(&compress);
    }
    let caption = adw::EntryRow::builder().title(gettext("Caption")).build();
    options.add(&caption);
    page.append(&options);

    let cancel = gtk::Button::with_label(&gettext("Cancel"));
    let send = gtk::Button::with_label(&gettext("Send"));
    send.add_css_class("suggested-action");
    let header = adw::HeaderBar::new();
    header.pack_start(&cancel);
    header.pack_end(&send);

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&page));
    let dialog = adw::Dialog::builder()
        .title(gettext("Send File"))
        .content_width(400)
        .child(&toolbar)
        .build();

    let closing = dialog.clone();
    cancel.connect_clicked(move |_| {
        closing.close();
    });
    let sending = dialog.clone();
    send.connect_clicked(move |_| {
        on_send(Attachment {
            path: path.clone(),
            caption: caption.text().into(),
            as_photo: is_image && compress.is_active(),
        });
        sending.close();
    });
    dialog.present(Some(parent));
}

fn file_info(path: &Path) -> gtk::Box {
    let info = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(4)
        .halign(gtk::Align::Center)
        .build();
    let file_name = path
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    let name = gtk::Label::builder()
        .label(file_name)
        .ellipsize(gtk::pango::EllipsizeMode::Middle)
        .max_width_chars(40)
        .build();
    name.add_css_class("heading");
    let bytes: i64 =
        std::fs::metadata(path).map_or(0, |meta| meta.len().try_into().unwrap_or_default());
    let size = gtk::Label::new(Some(&format_file_size(bytes)));
    size.add_css_class("dim-label");
    info.append(&name);
    info.append(&size);
    info
}
