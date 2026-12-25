use gettextrs::gettext;
use relm4::gtk::gio;

use super::HistoryMsg;
use crate::components::message_bubble::MessageRow;
use crate::components::widgets::{IdAction, MenuEntry, fill_menu};
use crate::features::chat::{pinned, selection};
use crate::features::forward;
use crate::features::reactions;

type EntryOf = fn(&MessageRow) -> Option<MenuEntry>;

/// The message context menu, top to bottom. A feature adds its item with one line here.
const ENTRIES: &[EntryOf] = &[
    reactions, reply, copy, pin, forward, profile, select, edit, delete,
];

pub fn fill_message_menu(menu: &gio::Menu, row: &MessageRow) {
    let entries: Vec<MenuEntry> = ENTRIES.iter().filter_map(|entry| entry(row)).collect();
    fill_menu(menu, &entries);
}

fn item(label: String, action: &'static str, row: &MessageRow) -> Option<MenuEntry> {
    Some(MenuEntry {
        label,
        action,
        target: Some(row.id),
        custom: None,
    })
}

fn reactions(row: &MessageRow) -> Option<MenuEntry> {
    reactions::menu_entry(row.can_react)
}

fn reply(row: &MessageRow) -> Option<MenuEntry> {
    item(gettext("Reply"), "msg.reply", row)
}

fn forward(row: &MessageRow) -> Option<MenuEntry> {
    forward::menu_entry(row.id, row.can_forward)
}

/// The keyboard's way to what a click on the sender's name or photo does.
fn profile(row: &MessageRow) -> Option<MenuEntry> {
    item(gettext("View Profile"), "msg.profile", row).filter(|_| row.shows_author)
}

fn copy(row: &MessageRow) -> Option<MenuEntry> {
    item(gettext("Copy Text"), "msg.copy", row).filter(|_| !row.plain.is_empty())
}

fn edit(row: &MessageRow) -> Option<MenuEntry> {
    item(gettext("Edit"), "msg.edit", row).filter(|_| row.is_outgoing && row.formatted.is_some())
}

fn pin(row: &MessageRow) -> Option<MenuEntry> {
    pinned::menu_entry(row.id, row.is_pinned, row.can_pin)
}

fn select(row: &MessageRow) -> Option<MenuEntry> {
    Some(selection::menu_entry(row.id))
}

fn delete(row: &MessageRow) -> Option<MenuEntry> {
    item(gettext("Delete"), "msg.delete", row)
}

pub(super) const MESSAGE_ACTIONS: &[IdAction<HistoryMsg>] = &[
    IdAction {
        name: "reply",
        msg: HistoryMsg::Reply,
    },
    IdAction {
        name: "open-media",
        msg: HistoryMsg::OpenMedia,
    },
    IdAction {
        name: "media-action",
        msg: HistoryMsg::MediaAction,
    },
    IdAction {
        name: "forward",
        msg: HistoryMsg::Forward,
    },
    IdAction {
        name: "profile",
        msg: HistoryMsg::OpenSender,
    },
    IdAction {
        name: "pin",
        msg: HistoryMsg::Pin,
    },
    IdAction {
        name: "unpin",
        msg: HistoryMsg::Unpin,
    },
    IdAction {
        name: "edit",
        msg: HistoryMsg::Edit,
    },
    IdAction {
        name: "retry",
        msg: HistoryMsg::Retry,
    },
    IdAction {
        name: "copy",
        msg: HistoryMsg::Copy,
    },
    IdAction {
        name: "delete",
        msg: HistoryMsg::Delete,
    },
    IdAction {
        name: "select",
        msg: HistoryMsg::Select,
    },
    IdAction {
        name: "toggle-select",
        msg: HistoryMsg::ToggleSelect,
    },
];
