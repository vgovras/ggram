//! One message in the history list: bubble, grouping, day separator and context menu.

pub mod bubble_media;

use gettextrs::gettext;
use std::cell::Cell;
use std::rc::Rc;

use relm4::adw::prelude::*;
use relm4::gtk::{gio, glib};
use relm4::typed_view::list::RelmListItem;
use relm4::{adw, gtk};
use tdlib_rs::enums::{MessageContent, MessageSender};
use tdlib_rs::types::{File, FormattedText};

use crate::components::widgets::{add_context_menu_with, animations_enabled};
use crate::components::{avatar, links};
use crate::features::chat::history::menu::fill_message_menu;
use crate::features::media::{self, Media, MediaKind};
use crate::features::reactions::{self, Reaction};
use crate::modules::markup;
use crate::modules::message_body::{self, MessageBody};
use bubble_media::MediaContent;

/// Messages from one sender closer together than this form one visual group.
const GROUP_GAP_SECONDS: i32 = 300;
/// Space kept free on the far side of a bubble, so it never spans the whole column.
const BUBBLE_FAR_MARGIN: i32 = 64;
const BUBBLE_MAX_WIDTH: i32 = 520;
/// The tail's 8 px beside the bubble (CSS margin) bring the tip to 12 px.
const BUBBLE_NEAR_MARGIN: i32 = 4;
/// A sent bubble starts this far left of its place and springs into it.
const SEND_SPRING_OFFSET: i32 = 48;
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
    pub chat_id: i64,
    pub is_outgoing: bool,
    pub sender_key: i64,
    pub sender: MessageSender,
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
    /// Arrived live (not from history): fades in, and an outgoing one springs in.
    pub is_new: bool,
    pub reactions: Vec<Reaction>,
    /// The chat allows reactions: the context menu offers a quick row.
    pub can_react: bool,
    /// Picked in selection mode: ringed, with a check beside it.
    pub is_selected: bool,
}

#[derive(Clone)]
pub struct Reply {
    /// Empty until the replied message is loaded.
    pub author: String,
    pub text: String,
}

impl MessageRow {
    pub fn set_content(&mut self, content: &MessageContent) {
        let body = MessageBody::of(content);
        self.summary = body.summary();
        self.media = media::media_of(content);
        if self.media.is_some() {
            let caption = body.caption();
            self.markup = caption.map(markup::formatted).unwrap_or_default();
            self.plain = caption.map(|c| c.text.clone()).unwrap_or_default();
            self.formatted = None;
            return;
        }

        self.markup = markup::content(content);
        self.plain = self.summary.clone();
        self.formatted = match body {
            MessageBody::Text(text) => Some(text.clone()),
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

    /// Sets the row's margins. A sent bubble springs from `SEND_SPRING_OFFSET` to its place;
    /// a spring still running survives the rebind that a sent message's id change causes.
    fn place_row(&self, widgets: &mut MessageRowWidgets, start: i32, end: i32) {
        widgets.row.set_margin_start(start);
        let is_springing = widgets
            .spring
            .as_ref()
            .is_some_and(|spring| spring.state() == adw::AnimationState::Playing);
        if self.is_outgoing && is_springing {
            return;
        }

        widgets.spring = None;
        if self.is_new && self.is_outgoing && animations_enabled() {
            let from = end + SEND_SPRING_OFFSET;
            widgets.row.set_margin_end(from);
            widgets.spring = Some(send_spring(&widgets.row, from, end));
        } else {
            widgets.row.set_margin_end(end);
        }
    }

    fn is_same_group(&self, next: &MessageRow) -> bool {
        self.sender_key == next.sender_key
            && self.is_outgoing == next.is_outgoing
            && next.date_unix - self.date_unix <= GROUP_GAP_SECONDS
    }

    fn date_label(&self) -> String {
        let edited = if self.is_edited {
            format!("{} ", gettext("edited"))
        } else {
            String::new()
        };
        // A failed message shows its mark as the retry button beside the bubble.
        let receipt = if self.is_failed() { "" } else { self.receipt };
        format!("{edited}{} {receipt}", self.time).trim().to_owned()
    }

    fn is_failed(&self) -> bool {
        self.receipt == message_body::RECEIPT_FAILED
    }

    /// `followed` marks a bubble with the same sender's bubble below it: only the last one
    /// of a group has the sender-side tail and a square corner under it.
    fn bubble_classes(&self) -> Vec<&'static str> {
        let side = if self.is_outgoing {
            "outgoing"
        } else {
            "incoming"
        };
        let optional = [
            (!self.ends_group, "followed"),
            (self.is_new, "appear"),
            (self.is_selected, "selected"),
            (self.is_sticker(), "sticker"),
            (self.is_media_only(), "media-only"),
            (self.is_captioned_media(), "captioned"),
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

    fn is_captioned_media(&self) -> bool {
        let is_visual = self
            .media
            .as_ref()
            .is_some_and(|media| media.kind.is_visual() && media.kind != MediaKind::Sticker);
        is_visual && !self.plain.is_empty()
    }

    /// A photo or video with nothing else in its bubble: shown without the bubble's frame.
    fn is_media_only(&self) -> bool {
        let is_visual = self
            .media
            .as_ref()
            .is_some_and(|media| media.kind.is_visual() && media.kind != MediaKind::Sticker);
        let shows_name = self.shows_author && self.starts_group;
        is_visual
            && self.plain.is_empty()
            && self.reply.is_none()
            && self.forwarded_from.is_none()
            && !shows_name
    }
}

pub struct MessageRowWidgets {
    day: gtk::Label,
    row: gtk::Box,
    check: gtk::Image,
    avatar: adw::Avatar,
    avatar_file: Rc<Cell<i32>>,
    bubble: gtk::Box,
    bubble_overlay: gtk::Overlay,
    tail: gtk::Image,
    retry: gtk::Button,
    author: gtk::Label,
    forward: gtk::Label,
    reply: gtk::Box,
    reply_author: gtk::Label,
    reply_text: gtk::Label,
    text_row: gtk::Grid,
    text: gtk::Label,
    date: gtk::Label,
    media: MediaContent,
    pills: reactions::Pills,
    /// (chat, message) of the bound message when it takes reactions, read on each menu opening.
    reaction_target: Rc<Cell<Option<(i64, i64)>>>,
    message_id: Rc<Cell<i64>>,
    /// Context menu items; refilled for each bound message.
    menu: gio::Menu,
    spring: Option<adw::SpringAnimation>,
}

impl RelmListItem for MessageRow {
    type Root = gtk::Box;
    type Widgets = MessageRowWidgets;

    fn setup(item: &gtk::ListItem) -> (gtk::Box, MessageRowWidgets) {
        let media = MediaContent::new();
        let (picture_box, card) = (&media.picture_box, &media.card);
        let pills = reactions::Pills::new();
        let pills_root = &pills.root;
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
                        set_spacing: 6,
                        // An aligned widget that fills vertically is measured width-for-height,
                        // and a wrapping GtkLabel answers that with a binary search of Pango
                        // layouts (gtkwidget.c, gtklabel.c). Start keeps the plain width.
                        set_valign: gtk::Align::Start,

                        #[name = "check"]
                        gtk::Image {
                            add_css_class: "selection-check",
                            set_icon_name: Some("ggram-check-symbolic"),
                            set_pixel_size: 14,
                            set_valign: gtk::Align::Center,
                            set_visible: false,
                        },

                        #[name = "avatar"]
                        adw::Avatar {
                            set_size: 32,
                            set_show_initials: true,
                            set_valign: gtk::Align::End,
                        },

                        #[name = "retry"]
                        gtk::Button {
                            set_label: "!",
                            set_tooltip_text: Some(&gettext("Retry")),
                            update_property: &[gtk::accessible::Property::Label(&gettext("Retry"))],
                            set_action_name: Some("msg.retry"),
                            add_css_class: "circular",
                            add_css_class: "destructive-action",
                            set_valign: gtk::Align::End,
                            set_visible: false,
                        },

                        // The only max-width tool GTK has: on wide windows a long text bubble
                        // stops at BUBBLE_MAX_WIDTH instead of spanning the column.
                        adw::Clamp {
                            set_maximum_size: BUBBLE_MAX_WIDTH,
                            set_tightening_threshold: BUBBLE_MAX_WIDTH,
                            // GtkBox allocates its only expanding child without measuring it
                            // width-for-height (gtkboxlayout.c).
                            set_hexpand: true,

                        #[wrap(Some)]
                        #[name = "column"]
                        set_child = &gtk::Box {
                            set_orientation: gtk::Orientation::Vertical,

                            #[name = "bubble_overlay"]
                            gtk::Overlay {
                                // Aligned in `bind`: see `row`.
                                set_valign: gtk::Align::Start,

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
                                    gtk::Box {
                                        add_css_class: "reply-quote",
                                        set_spacing: 6,

                                        #[name = "reply_author"]
                                        gtk::Label {
                                            add_css_class: "reply-author",
                                            set_ellipsize: gtk::pango::EllipsizeMode::End,
                                            set_single_line_mode: true,
                                            set_max_width_chars: 20,
                                        },

                                        #[name = "reply_text"]
                                        gtk::Label {
                                            set_xalign: 0.0,
                                            set_ellipsize: gtk::pango::EllipsizeMode::End,
                                            set_single_line_mode: true,
                                            set_max_width_chars: 40,
                                        },
                                    },

                                    #[local_ref]
                                    picture_box -> gtk::Overlay {},

                                    #[local_ref]
                                    card -> gtk::Box {},

                                    // A Grid sizes its columns from plain widths; a Box would measure
                                    // the wrapping text width-for-height (make bench: switch chat p95
                                    // 36 → 15 ms with the two valigns and hexpand above).
                                    #[name = "text_row"]
                                    gtk::Grid {
                                        set_column_spacing: 8,

                                        #[name = "text"]
                                        attach[0, 0, 1, 1] = &gtk::Label {
                                            add_css_class: "message-text",
                                            set_xalign: 0.0,
                                            set_wrap: true,
                                            set_wrap_mode: gtk::pango::WrapMode::WordChar,
                                            // ~432 px, Unigram's MessageMaxWidth. Not selectable: no caret
                                            // in bubbles, copying goes through the context menu.
                                            set_max_width_chars: 50,
                                            // The minimum-width pass lays the text out at this width; at
                                            // the default 0 that is one word per line. 10 halved chat
                                            // opening (make bench: 63 → 28 ms p95); 5 keeps most of the cost.
                                            set_width_chars: 10,
                                            connect_activate_link => |label, uri| {
                                                links::open(label, uri);
                                                glib::Propagation::Stop
                                            },
                                        },

                                        #[name = "date"]
                                        attach[1, 0, 1, 1] = &gtk::Label {
                                            add_css_class: "message-meta",
                                            add_css_class: "numeric",
                                            set_halign: gtk::Align::End,
                                            set_valign: gtk::Align::End,
                                        },
                                    },
                                },

                                #[name = "tail"]
                                add_overlay = &gtk::Image {
                                    add_css_class: "bubble-tail",
                                    set_pixel_size: 16,
                                    set_valign: gtk::Align::End,
                                    set_can_target: false,
                                },
                            },

                            #[local_ref]
                            pills_root -> gtk::Box {},
                        },
                        },
                    },
            }
        }

        let no_hyphens = gtk::pango::AttrList::new();
        no_hyphens.insert(gtk::pango::AttrInt::new_insert_hyphens(false));
        text.set_attributes(Some(&no_hyphens));

        let menu = gio::Menu::new();
        let reaction_target: Rc<Cell<Option<(i64, i64)>>> = Rc::default();
        add_context_menu_with(&bubble, &menu, {
            let reaction_target = reaction_target.clone();
            move |popover, slot| reactions::open_quick_row(popover, slot, reaction_target.get())
        });
        let message_id: Rc<Cell<i64>> = Rc::default();
        add_select_click(&bubble, message_id.clone());
        for sender in [avatar.upcast_ref::<gtk::Widget>(), author.upcast_ref()] {
            add_profile_click(sender, message_id.clone());
        }
        (
            root,
            MessageRowWidgets {
                day,
                row,
                check,
                avatar,
                avatar_file: Rc::default(),
                bubble,
                bubble_overlay,
                tail,
                retry,
                author,
                forward,
                reply,
                reply_author,
                reply_text,
                text_row,
                text,
                date,
                media,
                pills,
                reaction_target,
                message_id,
                menu,
                spring: None,
            },
        )
    }

    fn bind(&mut self, widgets: &mut MessageRowWidgets, root: &mut gtk::Box) {
        // Read back by the history's sticky day header.
        root.set_widget_name(&self.day);
        widgets.day.set_label(&self.day);
        widgets.day.set_visible(self.starts_day);

        let (align, start, end) = if self.is_outgoing {
            (gtk::Align::End, BUBBLE_FAR_MARGIN, BUBBLE_NEAR_MARGIN)
        } else {
            (gtk::Align::Start, BUBBLE_NEAR_MARGIN, BUBBLE_FAR_MARGIN)
        };
        widgets.row.set_halign(align);
        widgets.bubble_overlay.set_halign(align);
        widgets.check.set_visible(self.is_selected);
        widgets.message_id.set(self.id);
        self.place_row(widgets, start, end);
        widgets
            .row
            .set_margin_top(if self.starts_group { 8 } else { 2 });
        widgets.bubble.set_css_classes(&self.bubble_classes());
        widgets
            .tail
            .set_visible(self.ends_group && !self.is_sticker() && !self.is_media_only());
        widgets.tail.set_icon_name(Some(if self.is_outgoing {
            "ggram-bubble-tail-out-symbolic"
        } else {
            "ggram-bubble-tail-symbolic"
        }));
        widgets.tail.set_halign(align);
        widgets.tail.set_css_classes(&[
            "bubble-tail",
            if self.is_outgoing {
                "outgoing"
            } else {
                "incoming"
            },
        ]);

        // Every bubble of a group keeps the avatar's space, so they stay aligned.
        widgets.avatar.set_visible(self.shows_author);
        widgets
            .avatar
            .set_opacity(if self.ends_group { 1.0 } else { 0.0 });
        widgets.avatar.set_can_target(self.ends_group);
        widgets.avatar.set_text(Some(&self.author));
        let photo = self.photo.as_ref().filter(|_| self.ends_group);
        avatar::bind(&widgets.avatar, &widgets.avatar_file, photo);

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
                .set_markup(&gettext("Forwarded from <b>{name}</b>").replace("{name}", &name));
        }

        widgets.reply.set_visible(self.reply.is_some());
        if let Some(reply) = &self.reply {
            widgets.reply_author.set_label(&reply.author);
            widgets.reply_author.set_visible(!reply.author.is_empty());
            widgets.reply_text.set_label(&reply.text);
        }

        widgets.retry.set_visible(self.is_failed());
        widgets
            .retry
            .set_action_target_value(Some(&glib::Variant::from(self.id)));

        widgets.text.set_markup(&self.markup);
        widgets.text.set_visible(!self.plain.is_empty());
        widgets
            .date
            .set_markup(&message_body::receipt_markup(&self.date_label()));
        // A picture without a caption carries the time on a chip over its corner.
        let has_stamp = widgets.media.bind(
            self.id,
            self.media.as_ref(),
            self.plain.is_empty(),
            &self.date_label(),
        );
        widgets.text_row.set_visible(!has_stamp);
        widgets.pills.bind(self.id, &self.reactions, align);
        widgets
            .reaction_target
            .set(self.can_react.then_some((self.chat_id, self.id)));
        fill_message_menu(&widgets.menu, self);
    }

    fn unbind(&mut self, widgets: &mut MessageRowWidgets, _root: &mut gtk::Box) {
        widgets.media.unbind();
    }
}

/// A click on the bubble toggles its selection; the history ignores it outside selection mode.
fn add_select_click(bubble: &gtk::Box, message_id: Rc<Cell<i64>>) {
    let click = gtk::GestureClick::new();
    click.connect_pressed(move |gesture, _, _, _| {
        if let Some(widget) = gesture.widget() {
            let target = glib::Variant::from(message_id.get());
            let _ = widget.activate_action("msg.toggle-select", Some(&target));
        }
    });
    bubble.add_controller(click);
}

/// A click on the sender's name or photo opens their profile; in selection mode the history
/// ignores it, and the bubble's own click still picks the message.
fn add_profile_click(sender: &gtk::Widget, message_id: Rc<Cell<i64>>) {
    sender.set_cursor_from_name(Some("pointer"));
    let click = gtk::GestureClick::new();
    click.connect_released(move |gesture, _, _, _| {
        if let Some(widget) = gesture.widget() {
            let target = glib::Variant::from(message_id.get());
            let _ = widget.activate_action("msg.profile", Some(&target));
        }
    });
    sender.add_controller(click);
}

/// Damping 0.75 and stiffness 380 are the design's send spring.
fn send_spring(row: &gtk::Box, from: i32, to: i32) -> adw::SpringAnimation {
    let target = adw::CallbackAnimationTarget::new({
        let row = row.clone();
        move |margin| row.set_margin_end(margin.round() as i32)
    });
    let params = adw::SpringParams::new(0.75, 1.0, 380.0);
    let spring = adw::SpringAnimation::new(row, f64::from(from), f64::from(to), params, target);
    spring.play();
    spring
}

fn name_color(accent: i32) -> &'static str {
    NAME_COLORS[accent.rem_euclid(7) as usize]
}
