use gettextrs::gettext;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use relm4::adw::prelude::*;
use relm4::gtk::{gdk, gio, glib};
use relm4::{adw, gtk};
use tdlib_rs::enums::{Count, FoundChatMessages, SearchMessagesFilter};
use tdlib_rs::functions;
use tdlib_rs::types::Message;

use super::downloads::{self, Watch};
use super::playback::open_stream;
use super::{self as media, Media, MediaKind, MediaState};
use crate::libs::tdlib;
use crate::modules::message_body::MessageBody;

const WINDOW_MARGIN: i32 = 48;
const MIN_CONTENT: i32 = 320;
/// Photos and videos fetched on each side of the viewed one to find its neighbours.
const NEIGHBOUR_WINDOW: i32 = 5;
const ITEM_PAGE: &str = "item";

/// Opens a photo or video of `chat_id` full size, with the chat's other photos and videos
/// as the gallery. A file that isn't local yet downloads with the user's priority while
/// the dialog shows its progress.
pub fn present(
    parent: &impl IsA<gtk::Widget>,
    chat_id: i64,
    message_id: i64,
    media: &Media,
    caption: &str,
) {
    let window = parent.root().and_downcast::<gtk::Window>();
    let (width, height) = window
        .as_ref()
        .map_or((800, 600), |w| (w.width(), w.height()));
    let content = (
        (width - WINDOW_MARGIN).max(MIN_CONTENT),
        (height - WINDOW_MARGIN).max(MIN_CONTENT),
    );

    let stack = gtk::Stack::new();
    stack.add_css_class("osd");
    stack.set_vexpand(true);
    let spinner_page = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .build();
    spinner_page.append(&adw::Spinner::new());
    let progress = gtk::ProgressBar::builder().width_request(200).build();
    spinner_page.append(&progress);
    stack.add_named(&spinner_page, Some("loading"));

    let counter = gtk::Label::new(None);
    counter.add_css_class("heading");
    counter.add_css_class("numeric");
    let previous = nav_button("ggram-back-symbolic", &gettext("Previous"));
    let next = nav_button("ggram-forward-arrow-symbolic", &gettext("Next"));
    let header = adw::HeaderBar::new();
    header.pack_start(&previous);
    header.pack_start(&next);
    header.set_title_widget(Some(&counter));

    let caption_label = gtk::Label::builder()
        .wrap(true)
        .justify(gtk::Justification::Center)
        .margin_top(8)
        .margin_bottom(12)
        .margin_start(16)
        .margin_end(16)
        .visible(false)
        .build();
    let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    page.append(&stack);
    page.append(&caption_label);

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&page));
    let dialog = adw::Dialog::builder()
        .title(if media.title.is_empty() {
            gettext("Media")
        } else {
            media.title.clone()
        })
        .content_width(content.0)
        .content_height(content.1)
        .child(&toolbar)
        .build();

    let viewer = Viewer {
        stack,
        progress,
        dialog: dialog.clone(),
        window,
        content,
        chat_id,
        counter,
        previous,
        next,
        caption: caption_label,
        neighbours: Rc::new(RefCell::new(Neighbours {
            older: None,
            newer: None,
        })),
        generation: Rc::default(),
        watch: Rc::default(),
    };

    let older = viewer.clone();
    viewer
        .previous
        .connect_clicked(move |_| older.go(|n| &n.older));
    let newer = viewer.clone();
    viewer.next.connect_clicked(move |_| newer.go(|n| &n.newer));
    let keys = gtk::EventControllerKey::new();
    let arrows = viewer.clone();
    keys.connect_key_pressed(move |_, key, _, _| {
        match key {
            gdk::Key::Left => arrows.go(|n| &n.older),
            gdk::Key::Right => arrows.go(|n| &n.newer),
            _ => return glib::Propagation::Proceed,
        }
        glib::Propagation::Stop
    });
    toolbar.add_controller(keys);

    // The watch (and with it the download interest) ends with the dialog.
    let closing = viewer.clone();
    dialog.connect_closed(move |_| {
        closing.watch.take();
        closing.clear_page();
    });
    viewer.show_item(Item {
        message_id,
        media: media.clone(),
        caption: caption.to_owned(),
    });
    dialog.present(Some(parent));
}

fn nav_button(icon: &str, label: &str) -> gtk::Button {
    let button = gtk::Button::from_icon_name(icon);
    button.set_tooltip_text(Some(label));
    button.update_property(&[gtk::accessible::Property::Label(label)]);
    button.add_css_class("flat");
    button.set_sensitive(false);
    button
}

/// A photo or video of the chat, as the gallery shows it.
#[derive(Clone)]
struct Item {
    message_id: i64,
    media: Media,
    caption: String,
}

/// The nearest items before and after the viewed one, in message order.
struct Neighbours<T> {
    older: Option<T>,
    newer: Option<T>,
}

struct Located {
    position: i32,
    total: i32,
    around: Neighbours<Item>,
}

#[derive(Clone)]
struct Viewer {
    stack: gtk::Stack,
    progress: gtk::ProgressBar,
    dialog: adw::Dialog,
    window: Option<gtk::Window>,
    content: (i32, i32),
    chat_id: i64,
    counter: gtk::Label,
    previous: gtk::Button,
    next: gtk::Button,
    caption: gtk::Label,
    neighbours: Rc<RefCell<Neighbours<Item>>>,
    /// Bumped by every item shown, so a late answer for an earlier item is ignored.
    generation: Rc<Cell<u64>>,
    watch: Rc<RefCell<Option<Watch>>>,
}

impl Viewer {
    fn show_item(&self, item: Item) {
        let generation = self.generation.get() + 1;
        self.generation.set(generation);
        self.set_neighbours(Neighbours {
            older: None,
            newer: None,
        });
        self.counter.set_label("");
        self.caption.set_label(&item.caption);
        self.caption.set_visible(!item.caption.is_empty());

        self.load(&item.media);
        self.locate(item.message_id, generation);
    }

    /// Moves to the neighbour on one side, if there is one.
    fn go(&self, side: fn(&Neighbours<Item>) -> &Option<Item>) {
        let target = side(&self.neighbours.borrow()).clone();
        if let Some(item) = target {
            self.show_item(item);
        }
    }

    fn locate(&self, message_id: i64, generation: u64) {
        let viewer = self.clone();
        glib::spawn_future_local(async move {
            let Some(located) = fetch_located(viewer.chat_id, message_id).await else {
                return;
            };
            if viewer.generation.get() == generation {
                viewer.apply(located);
            }
        });
    }

    fn apply(&self, located: Located) {
        self.counter.set_label(
            &gettext("{position} of {total}")
                .replace("{position}", &located.position.to_string())
                .replace("{total}", &located.total.to_string()),
        );
        self.set_neighbours(located.around);
    }

    fn set_neighbours(&self, around: Neighbours<Item>) {
        self.previous.set_sensitive(around.older.is_some());
        self.next.set_sensitive(around.newer.is_some());
        self.neighbours.replace(around);
    }

    fn load(&self, media: &Media) {
        self.watch.take();
        self.clear_page();
        let file = downloads::latest(&media.file);
        if media::media_state(&file) == MediaState::Open {
            self.show(media, &file.local.path);
            return;
        }

        self.stack.set_visible_child_name("loading");
        if media::media_state(&file) == MediaState::Download {
            downloads::download(&media.file);
        }
        let viewer = self.clone();
        let shown = media.clone();
        let is_shown = Cell::new(false);
        let watch = downloads::watch(&media.file, move |file| {
            viewer.progress.set_fraction(media::progress(file));
            if file.local.is_downloading_completed && !is_shown.replace(true) {
                viewer.show(&shown, &file.local.path);
            }
        });
        self.watch.replace(Some(watch));
    }

    fn show(&self, media: &Media, path: &str) {
        self.clear_page();
        match media.kind {
            MediaKind::Photo => self.show_photo(path),
            kind => self.show_video(path, kind == MediaKind::Animation),
        }
    }

    fn clear_page(&self) {
        let Some(page) = self.stack.child_by_name(ITEM_PAGE) else {
            return;
        };
        if let Some(video) = page.downcast_ref::<gtk::Video>() {
            video.set_media_stream(None::<&gtk::MediaStream>);
        }
        self.stack.remove(&page);
    }

    /// The photo fits the window, decoded to that size on a worker thread. A double click
    /// switches to its real size and back.
    fn show_photo(&self, path: &str) {
        let picture = gtk::Picture::builder()
            .content_fit(gtk::ContentFit::Contain)
            .can_shrink(true)
            .build();
        let scrolled = gtk::ScrolledWindow::builder().child(&picture).build();
        self.stack.add_named(&scrolled, Some(ITEM_PAGE));
        self.stack.set_visible_child_name(ITEM_PAGE);

        let (path, max) = (path.to_owned(), self.content);
        let fitted = picture.clone();
        let fit_path = path.clone();
        glib::spawn_future_local(async move {
            if let Some(texture) = media::decode_fit(fit_path, max).await {
                fitted.set_paintable(Some(&texture));
            }
        });

        let is_actual_size = Rc::new(Cell::new(false));
        let click = gtk::GestureClick::new();
        click.connect_pressed(move |gesture, presses, _, _| {
            if presses != 2 {
                return;
            }
            gesture.set_state(gtk::EventSequenceState::Claimed);

            let is_actual = !is_actual_size.get();
            is_actual_size.set(is_actual);
            picture.set_can_shrink(!is_actual);
            picture.set_content_fit(if is_actual {
                gtk::ContentFit::ScaleDown
            } else {
                gtk::ContentFit::Contain
            });
            let (picture, path) = (picture.clone(), path.clone());
            glib::spawn_future_local(async move {
                let texture = if is_actual {
                    gio::spawn_blocking(move || gdk::Texture::from_filename(path).ok())
                        .await
                        .ok()
                        .flatten()
                } else {
                    media::decode_fit(path, max).await
                };
                if let Some(texture) = texture {
                    picture.set_paintable(Some(&texture));
                }
            });
        });
        scrolled.add_controller(click);
    }

    fn show_video(&self, path: &str, is_looped: bool) {
        let viewer = self.clone();
        let stream = open_stream(path, self.window.clone(), move || {
            viewer.dialog.close();
        });
        stream.set_loop(is_looped);
        let video = gtk::Video::builder()
            .media_stream(&stream)
            .autoplay(true)
            .build();
        self.stack.add_named(&video, Some(ITEM_PAGE));
        self.stack.set_visible_child_name(ITEM_PAGE);
    }
}

/// The viewed item's place among the chat's photos and videos, and its neighbours.
async fn fetch_located(chat_id: i64, message_id: i64) -> Option<Located> {
    let client_id = tdlib::client_id();
    let Count::Count(position) = functions::get_chat_message_position(
        chat_id,
        None,
        SearchMessagesFilter::PhotoAndVideo,
        message_id,
        client_id,
    )
    .await
    .ok()?;
    let FoundChatMessages::FoundChatMessages(found) = functions::search_chat_messages(
        chat_id,
        None,
        String::new(),
        None,
        message_id,
        -NEIGHBOUR_WINDOW,
        2 * NEIGHBOUR_WINDOW + 1,
        Some(SearchMessagesFilter::PhotoAndVideo),
        client_id,
    )
    .await
    .ok()?;

    let items = found
        .messages
        .iter()
        .filter_map(|message| Some((message.id, item_of(message)?)))
        .collect();
    Some(Located {
        position: position.count,
        total: found.total_count,
        around: neighbours(items, message_id),
    })
}

fn item_of(message: &Message) -> Option<Item> {
    Some(Item {
        message_id: message.id,
        media: media::media_of(&message.content)?,
        caption: MessageBody::of(&message.content)
            .caption()
            .map_or_else(String::new, |caption| caption.text.clone()),
    })
}

/// The items nearest to `message_id` on each side. `items` are (message id, item) pairs in
/// any order; the viewed message itself is not a neighbour.
fn neighbours<T>(mut items: Vec<(i64, T)>, message_id: i64) -> Neighbours<T> {
    items.retain(|(id, _)| *id != message_id);
    items.sort_by_key(|(id, _)| *id);
    let newer_start = items.partition_point(|(id, _)| *id < message_id);
    let newer = items.split_off(newer_start);
    Neighbours {
        older: items.pop().map(|(_, item)| item),
        newer: newer.into_iter().next().map(|(_, item)| item),
    }
}

#[cfg(test)]
mod tests {
    use super::neighbours;

    #[test]
    fn neighbours_are_the_nearest_items_on_each_side() {
        let items = vec![(7, "d"), (1, "a"), (5, "viewed"), (3, "b"), (9, "e")];
        let found = neighbours(items, 5);
        assert_eq!(found.older, Some("b"));
        assert_eq!(found.newer, Some("d"));
    }

    #[test]
    fn the_ends_of_the_gallery_have_no_neighbour_on_their_side() {
        let items = || vec![(1, "a"), (3, "b"), (5, "c")];
        let newest = neighbours(items(), 5);
        assert_eq!((newest.older, newest.newer), (Some("b"), None));
        let oldest = neighbours(items(), 1);
        assert_eq!((oldest.older, oldest.newer), (None, Some("b")));
    }
}
