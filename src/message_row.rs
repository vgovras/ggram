//! One message in the history list: bubble, grouping, day separator and context menu.
//! Also the row of an in-chat search result.

use std::cell::Cell;
use std::rc::Rc;

use relm4::adw::prelude::*;
use relm4::gtk::{gdk, gio, glib};
use relm4::typed_view::list::RelmListItem;
use relm4::{RelmWidgetExt, adw, gtk};
use tdlib_rs::enums::MessageContent;
use tdlib_rs::types::{File, FormattedText};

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
    pub markup: String,
    /// Plain text for copying and reply previews.
    pub plain: String,
    /// Set for text messages, the only ones ggram can edit.
    pub formatted: Option<FormattedText>,
    pub date_unix: i32,
    /// Day separator text, also the sticky header while this row is at the top.
    pub day: String,
    pub time: String,
    pub is_edited: bool,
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
        self.markup = markup::content(content);
        self.plain = td::message_text(content);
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
    reply: gtk::Label,
    text: gtk::Label,
    date: gtk::Label,
    /// Context menu items; refilled for each bound message.
    menu: gio::Menu,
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

                            #[name = "reply"]
                            gtk::Label {
                                add_css_class: "reply-quote",
                                set_xalign: 0.0,
                                set_ellipsize: gtk::pango::EllipsizeMode::End,
                                set_single_line_mode: true,
                                set_max_width_chars: 40,
                            },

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

        (
            root,
            MessageRowWidgets {
                day,
                row,
                avatar,
                avatar_file: Rc::default(),
                bubble,
                author,
                reply,
                text,
                date,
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

        widgets.reply.set_visible(self.reply.is_some());
        if let Some(reply) = &self.reply {
            widgets.reply.set_markup(&Self::reply_markup(reply));
        }

        widgets.text.set_markup(&self.markup);
        widgets.text.set_visible(!self.plain.is_empty());
        widgets.date.set_label(&self.date_label());
        fill_message_menu(&widgets.menu, self);
    }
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
    let items = [
        ("Reply", "msg.reply", true),
        ("Copy Text", "msg.copy", !row.plain.is_empty()),
        (
            "Edit",
            "msg.edit",
            row.is_outgoing && row.formatted.is_some(),
        ),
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
fn add_context_menu(bubble: &gtk::Box, menu: &gio::Menu) {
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
