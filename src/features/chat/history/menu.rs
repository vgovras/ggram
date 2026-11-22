use relm4::gtk::gio;

use super::row::MessageRow;
use crate::features::chat::pinned;
use crate::features::forward;
use crate::libs::widgets::{MenuEntry, fill_menu};

type EntryOf = fn(&MessageRow) -> Option<MenuEntry>;

/// The message context menu, top to bottom. A feature adds its item with one line here.
const ENTRIES: &[EntryOf] = &[reply, forward, copy, edit, pin, delete];

pub fn fill_message_menu(menu: &gio::Menu, row: &MessageRow) {
    let entries: Vec<MenuEntry> = ENTRIES.iter().filter_map(|entry| entry(row)).collect();
    fill_menu(menu, &entries);
}

fn item(label: &'static str, action: &'static str, row: &MessageRow) -> Option<MenuEntry> {
    Some(MenuEntry {
        label,
        action,
        target: Some(row.id),
    })
}

fn reply(row: &MessageRow) -> Option<MenuEntry> {
    item("Reply", "msg.reply", row)
}

fn forward(row: &MessageRow) -> Option<MenuEntry> {
    forward::menu_entry(row.id, row.can_forward)
}

fn copy(row: &MessageRow) -> Option<MenuEntry> {
    item("Copy Text", "msg.copy", row).filter(|_| !row.plain.is_empty())
}

fn edit(row: &MessageRow) -> Option<MenuEntry> {
    item("Edit", "msg.edit", row).filter(|_| row.is_outgoing && row.formatted.is_some())
}

fn pin(row: &MessageRow) -> Option<MenuEntry> {
    pinned::menu_entry(row.id, row.is_pinned, row.can_pin)
}

fn delete(row: &MessageRow) -> Option<MenuEntry> {
    item("Delete", "msg.delete", row)
}
