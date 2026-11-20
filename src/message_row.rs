//! One message in the history list: bubble, grouping, day separator and context menu.
//! Also the row of an in-chat search result.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use relm4::adw::prelude::*;
use relm4::gtk::{gdk, gio, glib};
use relm4::typed_view::list::RelmListItem;
use relm4::{RelmWidgetExt, adw, gtk};
use tdlib_rs::enums::MessageContent;
use tdlib_rs::types::{File, FormattedText};

use crate::media::{self, Media, MediaKind, MediaState, Watch};
use crate::{avatars, markup, td};

/// Messages from one sender closer together than this form one visual group.
const GROUP_GAP_SECONDS: i32 = 300;
/// Space kept free on the far side of a bubble, so it never spans the whole column.
const BUBBLE_FAR_MARGIN: i32 = 64;
const BUBBLE_NEAR_MARGIN: i32 = 12;
/// CSS classes for Telegram's seven base name colors, by `accent_color_id % 7`.
const NAME_COLORS: [&str; 7] = [
    "name-red",
    "name-orange",
    "name-purple",
    "name-green",
    "name-teal",
    "name-blue",
    "name-pink",
];

#[derive(Clone)]
pub struct MessageRow {
    pub id: i64,
    pub is_outgoing: bool,
    pub sender_key: i64,
    /// Sender name, or "You".
    pub author: String,
    /// Group chats show the author's name and avatar next to incoming bubbles.
    pub shows_author: bool,
    pub reply: Option<Reply>,
    /// "Forwarded from <name>", for messages that were forwarded.
    pub forwarded_from: Option<String>,
    pub markup: String,
    /// Plain text for copying: the text, or a media message's caption.
    pub plain: String,
    /// One line describing the message, for reply bars and quotes: "Photo, caption".
    pub summary: String,
    pub media: Option<Media>,
    /// Set for text messages, the only ones ggram can edit.
    pub formatted: Option<FormattedText>,
    pub date_unix: i32,
    /// Day separator text, also the sticky header while this row is at the top.
    pub day: String,
    pub time: String,
    pub is_edited: bool,
    pub is_pinned: bool,
    /// The user may pin and unpin messages in this chat.
    pub can_pin: bool,
    /// Protected chats can't forward their messages.
    pub can_forward: bool,
    /// ✓ sent, ✓✓ read, 🕓 sending; empty for incoming messages.
    pub receipt: &'static str,
    /// First message of its day: shows the day separator.
    pub starts_day: bool,
    /// First of a sender's consecutive messages: name above, space above.
    pub starts_group: bool,
    /// Last of a sender's consecutive messages: avatar beside it.
    pub ends_group: bool,
    /// Sender photo, downloaded when the row is first shown.
    pub photo: Option<File>,
    /// Telegram name color index of the sender.
    pub accent: i32,
    /// Arrived live (not from history): fades in.
    pub is_new: bool,
}

#[derive(Clone)]
pub struct Reply {
    /// Empty until the replied message is loaded.
    pub author: String,
    pub text: String,
}

impl MessageRow {
    pub fn set_content(&mut self, content: &MessageContent) {
        self.summary = td::message_text(content);
        self.media = media::media_of(content);
        if self.media.is_some() {
            let caption = td::caption_of(content);
            self.markup = caption.map(markup::formatted).unwrap_or_default();
            self.plain = caption.map(|c| c.text.clone()).unwrap_or_default();
            self.formatted = None;
            return;
        }

        self.markup = markup::content(content);
        self.plain = self.summary.clone();
        self.formatted = match content {
            MessageContent::MessageText(m) => Some(m.text.clone()),
            _ => None,
        };
    }

    /// Recomputes grouping flags against the neighbours; `true` if any changed.
    pub fn regroup(&mut self, previous: Option<&MessageRow>, next: Option<&MessageRow>) -> bool {
        let starts_day = previous.is_none_or(|p| p.day != self.day);
        let starts_group = starts_day || previous.is_none_or(|p| !p.is_same_group(self));
        let ends_group = next.is_none_or(|n| n.day != self.day || !self.is_same_group(n));
        let flags = (starts_day, starts_group, ends_group);

        if flags == (self.starts_day, self.starts_group, self.ends_group) {
            return false;
        }
        (self.starts_day, self.starts_group, self.ends_group) = flags;
        true
    }

    fn is_same_group(&self, next: &MessageRow) -> bool {
        self.sender_key == next.sender_key
            && self.is_outgoing == next.is_outgoing
            && next.date_unix - self.date_unix <= GROUP_GAP_SECONDS
    }

    fn date_label(&self) -> String {
        let edited = if self.is_edited { "edited " } else { "" };
        format!("{edited}{} {}", self.time, self.receipt)
            .trim()
            .to_owned()
    }

    /// `continued` / `followed` tighten the sender-side corners next to the same sender's
    /// bubbles above / below.
    fn bubble_classes(&self) -> Vec<&'static str> {
        let side = if self.is_outgoing {
            "outgoing"
        } else {
            "incoming"
        };
        let optional = [
            (!self.starts_group, "continued"),
            (!self.ends_group, "followed"),
            (self.is_new, "appear"),
            (self.is_sticker(), "sticker"),
        ];

        let mut classes = vec!["bubble", side];
        classes.extend(
            optional
                .into_iter()
                .filter(|(on, _)| *on)
                .map(|(_, class)| class),
        );
        classes
    }

    fn is_sticker(&self) -> bool {
        self.media
            .as_ref()
            .is_some_and(|media| media.kind == MediaKind::Sticker)
    }

    fn reply_markup(reply: &Reply) -> String {
        let author = glib::markup_escape_text(&reply.author);
        let text = glib::markup_escape_text(&reply.text);
        format!("<b>{author}</b>  {text}").trim().to_owned()
    }
}

pub struct MessageRowWidgets {
    day: gtk::Label,
    row: gtk::Box,
    avatar: adw::Avatar,
    avatar_file: Rc<Cell<i32>>,
    bubble: gtk::Box,
    author: gtk::Label,
    forward: gtk::Label,
    reply: gtk::Label,
    text_row: gtk::Box,
    text: gtk::Label,
    date: gtk::Label,
    media: MediaWidgets,
    /// Context menu items; refilled for each bound message.
    menu: gio::Menu,
}

/// The widgets of a message's media: a picture with overlays, or a card. Both are built
/// once in `setup` and only shown or hidden in `bind`.
#[derive(Clone)]
struct MediaWidgets {
    picture_box: gtk::Overlay,
    picture: gtk::Picture,
    button: gtk::Image,
    chip: gtk::Label,
    stamp: gtk::Label,
    progress: gtk::ProgressBar,
    card: gtk::Box,
    card_button: gtk::Button,
    card_title: gtk::Label,
    card_detail: gtk::Label,
    waveform: gtk::DrawingArea,
    waveform_data: Rc<RefCell<Vec<u8>>>,
    /// The message the recycled widgets show now; late results for other rows are dropped.
    message_id: Rc<Cell<i64>>,
    /// The row's interest in its media file; dropped when the row is unbound.
    watch: Rc<RefCell<Vec<Watch>>>,
}

impl RelmListItem for MessageRow {
    type Root = gtk::Box;
    type Widgets = MessageRowWidgets;

    fn setup(item: &gtk::ListItem) -> (gtk::Box, MessageRowWidgets) {
        item.set_activatable(false);
        item.set_focusable(false);

        relm4::view! {
            // The column width limit is an adw::ClampScrollable around the whole list.
            root = gtk::Box {
                    set_orientation: gtk::Orientation::Vertical,

                    #[name = "day"]
                    gtk::Label {
                        add_css_class: "day-separator",
                        set_halign: gtk::Align::Center,
                        set_margin_top: 12,
                        set_margin_bottom: 8,
                    },

                    #[name = "row"]
                    gtk::Box {
                        set_spacing: 8,

                        #[name = "avatar"]
                        adw::Avatar {
                            set_size: 32,
                            set_show_initials: true,
                            set_valign: gtk::Align::End,
                        },

                        #[name = "bubble"]
                        gtk::Box {
                            set_orientation: gtk::Orientation::Vertical,
                            set_spacing: 4,

                            #[name = "author"]
                            gtk::Label {
                                set_xalign: 0.0,
                                set_ellipsize: gtk::pango::EllipsizeMode::End,
                            },

                            #[name = "forward"]
                            gtk::Label {
                                add_css_class: "forwarded",
                                add_css_class: "dim-label",
                                set_xalign: 0.0,
                                set_ellipsize: gtk::pango::EllipsizeMode::End,
                                set_single_line_mode: true,
                                set_max_width_chars: 40,
                            },

                            #[name = "reply"]
                            gtk::Label {
                                add_css_class: "reply-quote",
                                set_xalign: 0.0,
                                set_ellipsize: gtk::pango::EllipsizeMode::End,
                                set_single_line_mode: true,
                                set_max_width_chars: 40,
                            },

                            #[name = "picture_box"]
                            gtk::Overlay {
                                add_css_class: "media",
                                set_visible: false,
                                // Rounds the corners: GTK clips to the border radius.
                                set_overflow: gtk::Overflow::Hidden,

                                #[name = "picture"]
                                gtk::Picture {
                                    set_can_shrink: true,
                                    set_content_fit: gtk::ContentFit::Cover,
                                },

                                add_overlay: button = &gtk::Image {
                                    add_css_class: "osd",
                                    add_css_class: "media-button",
                                    set_pixel_size: 24,
                                    set_halign: gtk::Align::Center,
                                    set_valign: gtk::Align::Center,
                                    set_can_target: false,
                                },

                                add_overlay: chip = &gtk::Label {
                                    add_css_class: "osd",
                                    add_css_class: "media-chip",
                                    set_halign: gtk::Align::Start,
                                    set_valign: gtk::Align::Start,
                                    set_can_target: false,
                                },

                                add_overlay: stamp = &gtk::Label {
                                    add_css_class: "osd",
                                    add_css_class: "media-chip",
                                    add_css_class: "numeric",
                                    set_halign: gtk::Align::End,
                                    set_valign: gtk::Align::End,
                                    set_can_target: false,
                                },

                                add_overlay: progress = &gtk::ProgressBar {
                                    add_css_class: "osd",
                                    set_valign: gtk::Align::End,
                                    set_visible: false,
                                    set_can_target: false,
                                },
                            },

                            #[name = "card"]
                            gtk::Box {
                                set_spacing: 8,
                                set_visible: false,

                                #[name = "card_button"]
                                gtk::Button {
                                    add_css_class: "circular",
                                    add_css_class: "suggested-action",
                                    add_css_class: "card-button",
                                    set_valign: gtk::Align::Center,
                                },

                                gtk::Box {
                                    set_orientation: gtk::Orientation::Vertical,
                                    set_valign: gtk::Align::Center,

                                    #[name = "card_title"]
                                    gtk::Label {
                                        add_css_class: "heading",
                                        set_xalign: 0.0,
                                        set_ellipsize: gtk::pango::EllipsizeMode::End,
                                        set_single_line_mode: true,
                                        set_max_width_chars: 28,
                                    },

                                    #[name = "waveform"]
                                    gtk::DrawingArea {
                                        set_content_width: WAVEFORM_WIDTH,
                                        set_content_height: WAVEFORM_HEIGHT,
                                        set_halign: gtk::Align::Start,
                                        set_visible: false,
                                    },

                                    #[name = "card_detail"]
                                    gtk::Label {
                                        add_css_class: "caption",
                                        add_css_class: "dim-label",
                                        set_xalign: 0.0,
                                        set_ellipsize: gtk::pango::EllipsizeMode::End,
                                        set_single_line_mode: true,
                                    },
                                },
                            },

                            #[name = "text_row"]
                            gtk::Box {
                                set_spacing: 8,

                                #[name = "text"]
                                gtk::Label {
                                    add_css_class: "message-text",
                                    set_xalign: 0.0,
                                    set_wrap: true,
                                    set_wrap_mode: gtk::pango::WrapMode::WordChar,
                                    // ~432 px, Unigram's MessageMaxWidth. Not selectable: no caret
                                    // in bubbles, copying goes through the context menu.
                                    set_max_width_chars: 50,
                                },

                                #[name = "date"]
                                gtk::Label {
                                    add_css_class: "message-meta",
                                    add_css_class: "numeric",
                                    set_halign: gtk::Align::End,
                                    set_valign: gtk::Align::End,
                                },
                            },
                        },
                    },
            }
        }

        let menu = gio::Menu::new();
        add_context_menu(&bubble, &menu);
        let media = MediaWidgets {
            picture_box,
            picture,
            button,
            chip,
            stamp,
            progress,
            card,
            card_button,
            card_title,
            card_detail,
            waveform,
            waveform_data: Rc::default(),
            message_id: Rc::default(),
            watch: Rc::default(),
        };
        connect_media(&media);

        (
            root,
            MessageRowWidgets {
                day,
                row,
                avatar,
                avatar_file: Rc::default(),
                bubble,
                author,
                forward,
                reply,
                text_row,
                text,
                date,
                media,
                menu,
            },
        )
    }

    fn bind(&mut self, widgets: &mut MessageRowWidgets, root: &mut gtk::Box) {
        // Read back by the chat view's sticky day header.
        root.set_widget_name(&self.day);
        widgets.day.set_label(&self.day);
        widgets.day.set_visible(self.starts_day);

        let (align, start, end) = if self.is_outgoing {
            (gtk::Align::End, BUBBLE_FAR_MARGIN, BUBBLE_NEAR_MARGIN)
        } else {
            (gtk::Align::Start, BUBBLE_NEAR_MARGIN, BUBBLE_FAR_MARGIN)
        };
        widgets.row.set_halign(align);
        widgets.row.set_margin_start(start);
        widgets.row.set_margin_end(end);
        widgets
            .row
            .set_margin_top(if self.starts_group { 8 } else { 2 });
        widgets.bubble.set_css_classes(&self.bubble_classes());

        // Every bubble of a group keeps the avatar's space, so they stay aligned.
        widgets.avatar.set_visible(self.shows_author);
        widgets
            .avatar
            .set_opacity(if self.ends_group { 1.0 } else { 0.0 });
        widgets.avatar.set_text(Some(&self.author));
        let photo = self.photo.as_ref().filter(|_| self.ends_group);
        avatars::bind(&widgets.avatar, &widgets.avatar_file, photo);

        widgets.author.set_label(&self.author);
        widgets
            .author
            .set_css_classes(&["message-author", name_color(self.accent)]);
        widgets
            .author
            .set_visible(self.shows_author && self.starts_group);

        widgets.forward.set_visible(self.forwarded_from.is_some());
        if let Some(name) = &self.forwarded_from {
            let name = glib::markup_escape_text(name);
            widgets
                .forward
                .set_markup(&format!("Forwarded from <b>{name}</b>"));
        }

        widgets.reply.set_visible(self.reply.is_some());
        if let Some(reply) = &self.reply {
            widgets.reply.set_markup(&Self::reply_markup(reply));
        }

        widgets.text.set_markup(&self.markup);
        widgets.text.set_visible(!self.plain.is_empty());
        widgets.date.set_label(&self.date_label());
        // A picture without a caption carries the time on a chip over its corner.
        let has_stamp = self.bind_media(&widgets.media);
        widgets.text_row.set_visible(!has_stamp);
        fill_message_menu(&widgets.menu, self);
    }

    fn unbind(&mut self, widgets: &mut MessageRowWidgets, _root: &mut gtk::Box) {
        widgets.media.message_id.set(0);
        widgets.media.watch.borrow_mut().clear();
    }
}

impl MessageRow {
    /// Shows the row's media, or hides the media widgets. Returns whether the time is on
    /// a chip over the picture instead of in the text row.
    fn bind_media(&self, widgets: &MediaWidgets) -> bool {
        widgets.message_id.set(self.id);
        widgets.watch.borrow_mut().clear();
        widgets.picture_box.set_visible(false);
        widgets.card.set_visible(false);
        let Some(media) = &self.media else {
            return false;
        };

        let has_stamp = media.kind.is_visual() && self.plain.is_empty();
        if media.kind.is_visual() {
            self.bind_picture(widgets, media);
            widgets.stamp.set_label(&self.date_label());
        } else {
            widgets.card.set_visible(true);
            widgets.card_title.set_label(&media.title);
            let is_voice = media.kind == MediaKind::VoiceNote;
            widgets.card_title.set_visible(!is_voice);
            widgets.waveform.set_visible(is_voice);
            widgets.waveform_data.replace(media.waveform.clone());
            widgets.waveform.queue_draw();
        }
        widgets.stamp.set_visible(has_stamp);

        refresh_media(widgets, media, &media::latest(&media.file));
        let (view, shown) = (widgets.clone(), media.clone());
        let watch = media::watch(&media.file, move |file| {
            refresh_media(&view, &shown, file);
        });
        widgets.watch.borrow_mut().push(watch);

        let file = media::latest(&media.file);
        if media::auto_downloads(media) && media::media_state(&file) == MediaState::Download {
            media::download(&media.file);
        }
        has_stamp
    }

    /// The picture's size is final here, before any download: the placeholder paintable
    /// reports it, and textures are decoded to exactly it.
    fn bind_picture(&self, widgets: &MediaWidgets, media: &Media) {
        let size = media.size;
        // The shown picture is another file than the one the viewer opens: interest in it
        // too, so a row scrolled past cancels its pending download.
        if let Some(image) = &media.image {
            let watch = media::watch(image, |_| {});
            widgets.watch.borrow_mut().push(watch);
        }
        widgets.picture_box.set_visible(true);
        widgets.picture_box.set_size_request(-1, size.1);
        widgets.picture_box.set_css_classes(match media.kind {
            MediaKind::VideoNote => &["media", "circle"],
            MediaKind::Sticker => &["media", "sticker"],
            _ => &["media"],
        });
        widgets
            .picture
            .set_paintable(Some(&media::placeholder(size)));

        let has_full = Rc::new(Cell::new(false));
        let show = {
            let (picture, current, has_full) = (
                widgets.picture.clone(),
                widgets.message_id.clone(),
                has_full.clone(),
            );
            let id = self.id;
            move |texture: &gdk::Texture, is_full: bool| {
                if current.get() != id || (has_full.get() && !is_full) {
                    return;
                }
                has_full.set(has_full.get() || is_full);
                picture.set_paintable(Some(texture));
            }
        };

        if let Some(image) = media.image.clone() {
            let on_full = show.clone();
            let cached = media::texture(&image, size, {
                let image = image.clone();
                move || {
                    if let Some(texture) = media::texture(&image, size, || {}) {
                        on_full(&texture, true);
                    }
                }
            });
            if let Some(texture) = cached {
                show(&texture, true);
                return;
            }
        }
        if let Some(bytes) = &media.mini {
            let on_mini = show.clone();
            let cached = media::mini_texture(bytes, size, {
                let bytes = bytes.clone();
                move || {
                    if let Some(texture) = media::mini_texture(&bytes, size, || {}) {
                        on_mini(&texture, false);
                    }
                }
            });
            if let Some(texture) = cached {
                show(&texture, false);
            }
        }
    }
}

/// Narrow enough for a voice card to fit the chat pane at its smallest width.
const WAVEFORM_WIDTH: i32 = 96;
const WAVEFORM_HEIGHT: i32 = 24;

/// The button, chip, progress bar and card text for the file's state.
fn refresh_media(widgets: &MediaWidgets, media: &Media, file: &File) {
    let state = media::media_state(file);
    let is_active = state == MediaState::Active;
    let is_playing = media::is_playing(file);
    let total = media::format_file_size(file.size.max(file.expected_size));
    let done = media::format_file_size(if file.remote.is_uploading_active {
        file.remote.uploaded_size
    } else {
        file.local.downloaded_size
    });
    let transfer = format!("{done} / {total}");

    if media.kind.is_visual() {
        let icon = match (media.kind, state) {
            (MediaKind::Photo | MediaKind::Sticker, _) => None,
            (_, MediaState::Active) => Some("process-stop-symbolic"),
            (_, MediaState::Download) => Some("folder-download-symbolic"),
            (_, MediaState::Open) => Some("media-playback-start-symbolic"),
        };
        widgets.button.set_visible(icon.is_some());
        widgets.button.set_icon_name(icon);

        let chip = match media.kind {
            _ if is_active => transfer,
            MediaKind::Photo | MediaKind::Sticker => String::new(),
            _ => media::format_duration(media.duration),
        };
        widgets.chip.set_visible(!chip.is_empty());
        widgets.chip.set_label(&chip);
        widgets.progress.set_visible(is_active);
        widgets.progress.set_fraction(media::progress(file));
        return;
    }

    let icon = match (media.kind, state) {
        (_, MediaState::Active) => "process-stop-symbolic",
        (_, MediaState::Download) => "folder-download-symbolic",
        (MediaKind::Document, MediaState::Open) => "document-open-symbolic",
        (_, MediaState::Open) if is_playing => "media-playback-pause-symbolic",
        (_, MediaState::Open) => "media-playback-start-symbolic",
    };
    widgets.card_button.set_icon_name(icon);
    widgets
        .card_detail
        .set_label(if is_active { &transfer } else { &media.detail });
}

/// Hooks the media widgets up: the waveform's drawing and the clicks.
fn connect_media(widgets: &MediaWidgets) {
    let data = widgets.waveform_data.clone();
    widgets
        .waveform
        .set_draw_func(move |area, cr, width, height| {
            draw_waveform(area, cr, width, height, &data.borrow());
        });

    // A click on the picture opens the viewer; the card's button downloads, plays or opens.
    let click = gtk::GestureClick::builder()
        .button(gdk::BUTTON_PRIMARY)
        .build();
    let id = widgets.message_id.clone();
    click.connect_released(move |gesture, _, _, _| {
        if let Some(widget) = gesture.widget() {
            let _ = widget.activate_action("msg.open-media", Some(&id.get().to_variant()));
        }
    });
    widgets.picture_box.add_controller(click);

    let id = widgets.message_id.clone();
    widgets.card_button.connect_clicked(move |button| {
        let _ = button.activate_action("msg.media-action", Some(&id.get().to_variant()));
    });
}

/// One bar per sample, 2 px wide with 1 px gaps, in the label's colour.
fn draw_waveform(
    area: &gtk::DrawingArea,
    cr: &relm4::gtk::cairo::Context,
    width: i32,
    height: i32,
    samples: &[u8],
) {
    if samples.is_empty() {
        return;
    }

    let color = area.color();
    cr.set_source_rgba(
        f64::from(color.red()),
        f64::from(color.green()),
        f64::from(color.blue()),
        f64::from(color.alpha()),
    );
    let bars = usize::try_from(width / 3).unwrap_or_default().max(1);
    for bar in 0..bars {
        let sample = samples[bar * samples.len() / bars];
        let bar_height = (f64::from(sample) / 31.0 * f64::from(height)).max(2.0);
        let x = bar as f64 * 3.0;
        cr.rectangle(x, (f64::from(height) - bar_height) / 2.0, 2.0, bar_height);
    }
    let _ = cr.fill();
}

/// One in-chat search hit.
pub struct SearchResultRow {
    pub message_id: i64,
    pub author: String,
    pub date: String,
    pub text: String,
}

pub struct SearchResultWidgets {
    author: gtk::Label,
    date: gtk::Label,
    text: gtk::Label,
}

impl RelmListItem for SearchResultRow {
    type Root = gtk::Box;
    type Widgets = SearchResultWidgets;

    fn setup(_item: &gtk::ListItem) -> (gtk::Box, SearchResultWidgets) {
        relm4::view! {
            root = gtk::Box {
                set_orientation: gtk::Orientation::Vertical,
                set_spacing: 4,
                set_margin_all: 8,

                gtk::Box {
                    set_spacing: 8,

                    #[name = "author"]
                    gtk::Label {
                        add_css_class: "heading",
                        set_xalign: 0.0,
                        set_hexpand: true,
                        set_ellipsize: gtk::pango::EllipsizeMode::End,
                    },

                    #[name = "date"]
                    gtk::Label {
                        add_css_class: "caption",
                        add_css_class: "dim-label",
                        add_css_class: "numeric",
                    },
                },

                #[name = "text"]
                gtk::Label {
                    add_css_class: "dim-label",
                    set_xalign: 0.0,
                    set_wrap: true,
                    set_lines: 2,
                    set_ellipsize: gtk::pango::EllipsizeMode::End,
                },
            }
        }

        (root, SearchResultWidgets { author, date, text })
    }

    fn bind(&mut self, widgets: &mut SearchResultWidgets, _root: &mut gtk::Box) {
        widgets.author.set_label(&self.author);
        widgets.date.set_label(&self.date);
        widgets.text.set_label(&self.text);
    }
}

fn name_color(accent: i32) -> &'static str {
    NAME_COLORS[accent.rem_euclid(7) as usize]
}

fn fill_message_menu(menu: &gio::Menu, row: &MessageRow) {
    let id = row.id.to_variant();
    let (pin_label, pin_action) = if row.is_pinned {
        ("Unpin", "msg.unpin")
    } else {
        ("Pin", "msg.pin")
    };
    let items = [
        ("Reply", "msg.reply", true),
        ("Forward", "msg.forward", row.can_forward),
        ("Copy Text", "msg.copy", !row.plain.is_empty()),
        (
            "Edit",
            "msg.edit",
            row.is_outgoing && row.formatted.is_some(),
        ),
        (pin_label, pin_action, row.can_pin),
        ("Delete", "msg.delete", true),
    ];

    menu.remove_all();
    for (label, action, is_shown) in items {
        if !is_shown {
            continue;
        }
        let item = gio::MenuItem::new(Some(label), None);
        item.set_action_and_target_value(Some(action), Some(&id));
        menu.append_item(&item);
    }
}

/// Right click or long press on a bubble. Capture phase, so a link label doesn't take
/// the click first.
pub fn add_context_menu(bubble: &impl IsA<gtk::Widget>, menu: &gio::Menu) {
    let click = gtk::GestureClick::builder()
        .button(gdk::BUTTON_SECONDARY)
        .propagation_phase(gtk::PropagationPhase::Capture)
        .build();
    let click_menu = menu.clone();
    click.connect_pressed(move |gesture, _, x, y| {
        gesture.set_state(gtk::EventSequenceState::Claimed);
        popup_menu(gesture.widget().as_ref(), &click_menu, x, y);
    });
    bubble.add_controller(click);

    let long_press = gtk::GestureLongPress::builder().touch_only(true).build();
    let press_menu = menu.clone();
    long_press.connect_pressed(move |gesture, x, y| {
        gesture.set_state(gtk::EventSequenceState::Claimed);
        popup_menu(gesture.widget().as_ref(), &press_menu, x, y);
    });
    bubble.add_controller(long_press);
}

/// A new popover per opening, unparented after it closes. The unparent waits for idle
/// so the clicked item can still find `msg.*` actions through its ancestors.
fn popup_menu(parent: Option<&gtk::Widget>, menu: &gio::Menu, x: f64, y: f64) {
    let Some(parent) = parent else {
        return;
    };

    let popover = gtk::PopoverMenu::from_model(Some(menu));
    popover.set_parent(parent);
    popover.set_has_arrow(false);
    popover.set_halign(gtk::Align::Start);
    popover.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
    popover.connect_closed(|popover| {
        let popover = popover.clone();
        glib::idle_add_local_once(move || popover.unparent());
    });
    popover.popup();
}
