use gettextrs::{gettext, ngettext};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use relm4::adw::prelude::*;
use relm4::gtk::glib;
use relm4::{adw, gtk};

use super::attach::{self, ALBUM_MAX, Attachments, is_photo};
use super::paste;
use crate::features::media;
use crate::libs::format::format_file_size;

/// Twice the largest tile, so it stays sharp on HiDPI screens.
const DECODE_MAX: (i32, i32) = (720, 560);
/// Tile heights in rows of one, two and three images.
const TILE_HEIGHTS: [i32; 3] = [280, 170, 120];

/// The files about to be sent. The widgets' handlers hold it weakly, the dialog strongly.
struct Preview {
    dialog: glib::WeakRef<adw::Dialog>,
    items: RefCell<Vec<Item>>,
    images: gtk::Box,
    files: gtk::Box,
    compress: adw::SwitchRow,
    group: adw::SwitchRow,
}

struct Item {
    path: PathBuf,
    /// Set for images.
    picture: Option<gtk::Picture>,
    /// The image's tile or the file's row.
    widget: gtk::Widget,
}

/// Shows the picked files before they are sent: the images (decoded on a worker thread) in
/// the albums they go out in, the name and size of other files, the caption and, for images,
/// whether to compress and group them. More files can be added or pasted.
pub fn present(
    parent: &impl IsA<gtk::Widget>,
    paths: Vec<PathBuf>,
    on_send: impl Fn(Attachments) + 'static,
) {
    let vertical = |spacing| gtk::Box::new(gtk::Orientation::Vertical, spacing);
    let page = vertical(12);
    page.set_margin_top(12);
    page.set_margin_bottom(16);
    page.set_margin_start(16);
    page.set_margin_end(16);

    let compress = adw::SwitchRow::builder().active(true).build();
    let group = adw::SwitchRow::builder()
        .title(gettext("Group Images"))
        .active(true)
        .build();
    let caption = adw::EntryRow::builder().title(gettext("Caption")).build();
    let add = adw::ButtonRow::builder()
        .title(gettext("Add Files"))
        .start_icon_name("list-add-symbolic")
        .build();
    let options = adw::PreferencesGroup::new();
    options.add(&compress);
    options.add(&group);
    options.add(&caption);
    options.add(&add);

    let cancel = gtk::Button::with_label(&gettext("Cancel"));
    let send = gtk::Button::with_label(&gettext("Send"));
    send.add_css_class("suggested-action");
    // Cancel already closes the dialog.
    let header = adw::HeaderBar::builder()
        .show_start_title_buttons(false)
        .show_end_title_buttons(false)
        .build();
    header.pack_start(&cancel);
    header.pack_end(&send);

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(
        &gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .child(&page)
            .build(),
    ));
    let dialog = adw::Dialog::builder()
        .content_width(400)
        .child(&toolbar)
        .build();

    let preview = Rc::new(Preview {
        dialog: dialog.downgrade(),
        items: RefCell::default(),
        images: vertical(12),
        files: vertical(8),
        compress,
        group,
    });
    page.append(&preview.images);
    page.append(&preview.files);
    page.append(&options);

    let weak = Rc::downgrade(&preview);
    preview.group.connect_active_notify(move |_| {
        if let Some(preview) = weak.upgrade() {
            preview.arrange();
        }
    });
    let weak = Rc::downgrade(&preview);
    add.connect_activated(move |button| {
        let weak = weak.clone();
        attach::pick_files(button, move |paths| {
            if let Some(preview) = weak.upgrade() {
                preview.add(paths);
            }
        });
    });
    dialog.add_controller(paste_shortcut(&preview));

    let closing = dialog.downgrade();
    cancel.connect_clicked(move |_| {
        if let Some(dialog) = closing.upgrade() {
            dialog.close();
        }
    });
    let sending = preview.clone();
    send.connect_clicked(move |_| {
        on_send(sending.attachments(caption.text().into()));
        sending.close();
    });

    preview.add(paths);
    dialog.present(Some(parent));
}

/// Ctrl+V adds images and files wherever the focus is; text still goes to the caption.
fn paste_shortcut(preview: &Rc<Preview>) -> gtk::ShortcutController {
    let weak = Rc::downgrade(preview);
    let action = gtk::CallbackAction::new(move |widget, _| {
        let clipboard = widget.clipboard();
        let Some(offer) = paste::offer(&clipboard) else {
            return glib::Propagation::Proceed;
        };
        let (weak, widget) = (weak.clone(), widget.clone());
        glib::spawn_future_local(async move {
            let paths = paste::read(&clipboard, offer).await.unwrap_or_default();
            match weak.upgrade() {
                Some(preview) if !paths.is_empty() => preview.add(paths),
                _ => widget.error_bell(),
            }
        });
        glib::Propagation::Stop
    });
    let controller = gtk::ShortcutController::new();
    controller.set_propagation_phase(gtk::PropagationPhase::Capture);
    controller.add_shortcut(gtk::Shortcut::new(
        gtk::ShortcutTrigger::parse_string("<Control>v"),
        Some(action),
    ));
    controller
}

impl Preview {
    fn add(self: &Rc<Self>, paths: Vec<PathBuf>) {
        for path in paths {
            let remove = gtk::Button::builder()
                .icon_name("ggram-close-symbolic")
                .tooltip_text(gettext("Remove"))
                .css_classes(["circular"])
                .build();
            remove.update_property(&[gtk::accessible::Property::Label(&gettext("Remove"))]);
            let picture = is_photo(&path).then(|| load_picture(&path));
            let widget = match &picture {
                Some(picture) => image_tile(picture, &remove),
                None => file_row(&path, &remove),
            };

            let (weak, target) = (Rc::downgrade(self), widget.downgrade());
            remove.connect_clicked(move |_| {
                if let (Some(preview), Some(target)) = (weak.upgrade(), target.upgrade()) {
                    preview.remove(&target);
                }
            });
            self.items.borrow_mut().push(Item {
                path,
                picture,
                widget,
            });
        }
        self.arrange();
    }

    fn remove(&self, widget: &gtk::Widget) {
        self.items
            .borrow_mut()
            .retain(|item| item.widget != *widget);
        if self.items.borrow().is_empty() {
            self.close();
        } else {
            self.arrange();
        }
    }

    fn close(&self) {
        if let Some(dialog) = self.dialog.upgrade() {
            dialog.close();
        }
    }

    /// Puts the tiles in rows again, one block per album, and updates the title and options.
    fn arrange(&self) {
        let items = self.items.borrow();
        for item in items.iter() {
            if let Some(parent) = item.widget.parent().and_downcast::<gtk::Box>() {
                parent.remove(&item.widget);
            }
        }
        for container in [&self.images, &self.files] {
            while let Some(child) = container.first_child() {
                container.remove(&child);
            }
        }

        let (images, files): (Vec<_>, Vec<_>) =
            items.iter().partition(|item| item.picture.is_some());
        let block = if self.group.is_active() {
            ALBUM_MAX
        } else {
            images.len().max(1)
        };
        for album in images.chunks(block) {
            self.images.append(&album_rows(album));
        }
        // A single image shows whole; tiles are filled.
        let fit = if images.len() == 1 {
            gtk::ContentFit::Contain
        } else {
            gtk::ContentFit::Cover
        };
        for picture in images.iter().filter_map(|item| item.picture.as_ref()) {
            picture.set_content_fit(fit);
        }
        for file in &files {
            self.files.append(&file.widget);
        }

        self.images.set_visible(!images.is_empty());
        self.files.set_visible(!files.is_empty());
        self.compress.set_visible(!images.is_empty());
        self.compress.set_title(&ngettext(
            "Compress Image",
            "Compress Images",
            images.len() as u32,
        ));
        self.group.set_visible(images.len() > 1);
        if let Some(dialog) = self.dialog.upgrade() {
            let count = items.len();
            let title = if files.is_empty() {
                ngettext("Send Image", "Send {count} Images", count as u32)
            } else {
                ngettext("Send File", "Send {count} Files", count as u32)
            };
            dialog.set_title(&title.replace("{count}", &count.to_string()));
        }
    }

    fn attachments(&self, caption: String) -> Attachments {
        let items = self.items.borrow();
        let (images, files): (Vec<_>, Vec<_>) =
            items.iter().partition(|item| item.picture.is_some());
        let paths = |items: Vec<&Item>| items.iter().map(|item| item.path.clone()).collect();
        Attachments {
            images: paths(images),
            files: paths(files),
            caption,
            as_photos: self.compress.is_active(),
            is_grouped: self.group.is_active(),
        }
    }
}

/// Rows of three, with rows of two first for what is left over.
fn album_rows(items: &[&Item]) -> gtk::Box {
    let rows = gtk::Box::new(gtk::Orientation::Vertical, 4);
    let mut rest = items;
    while !rest.is_empty() {
        let columns = match rest.len() {
            1 => 1,
            count if count % 3 == 0 => 3,
            _ => 2,
        };
        let (row_items, others) = rest.split_at(columns);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        row.set_homogeneous(true);
        for item in row_items {
            item.widget.set_height_request(TILE_HEIGHTS[columns - 1]);
            row.append(&item.widget);
        }
        rows.append(&row);
        rest = others;
    }
    rows
}

fn image_tile(picture: &gtk::Picture, remove: &gtk::Button) -> gtk::Widget {
    remove.add_css_class("osd");
    remove.set_halign(gtk::Align::End);
    remove.set_valign(gtk::Align::Start);
    remove.set_margin_top(4);
    remove.set_margin_end(4);

    // Overlay children aren't measured: the row sets the tile's size, not the picture.
    let tile = gtk::Overlay::builder()
        .child(&gtk::Box::default())
        .hexpand(true)
        .overflow(gtk::Overflow::Hidden)
        .css_classes(["card"])
        .build();
    tile.add_overlay(picture);
    tile.add_overlay(remove);
    tile.upcast()
}

fn load_picture(path: &Path) -> gtk::Picture {
    let picture = gtk::Picture::new();
    let (widget, file) = (picture.clone(), path.to_string_lossy().into_owned());
    glib::spawn_future_local(async move {
        if let Some(texture) = media::decode_fit(file, DECODE_MAX).await {
            widget.set_paintable(Some(&texture));
        }
    });
    picture
}

fn file_row(path: &Path, remove: &gtk::Button) -> gtk::Widget {
    let file_name = path
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    let name = gtk::Label::builder()
        .label(file_name)
        .ellipsize(gtk::pango::EllipsizeMode::Middle)
        .xalign(0.0)
        .build();
    name.add_css_class("heading");
    let bytes: i64 =
        std::fs::metadata(path).map_or(0, |meta| meta.len().try_into().unwrap_or_default());
    let size = gtk::Label::builder()
        .label(format_file_size(bytes))
        .xalign(0.0)
        .build();
    size.add_css_class("dim-label");
    let info = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(4)
        .hexpand(true)
        .build();
    info.append(&name);
    info.append(&size);

    remove.add_css_class("flat");
    remove.set_valign(gtk::Align::Center);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    row.append(&info);
    row.append(remove);
    row.upcast()
}
