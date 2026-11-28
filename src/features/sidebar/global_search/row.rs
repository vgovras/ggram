use relm4::adw::prelude::*;
use relm4::{RelmWidgetExt, gtk};

use super::collect::{Entries, Found};
use crate::modules::chat_tile::{ChatTile, ChatTileData, TileLayout};
use crate::modules::message_body;
use crate::modules::store;
use crate::modules::store::Store;

pub fn row(store: &Store, found: Found) -> Option<gtk::ListBoxRow> {
    let data = if found.is_user {
        let user = store.users.get(&found.id)?;
        let username = user
            .usernames
            .as_ref()
            .and_then(|u| u.active_usernames.first())
            .map_or_else(|| "Contact".to_owned(), |name| format!("@{name}"));
        ChatTileData {
            title: store::user_name(user),
            subtitle: username,
            photo: user.profile_photo.as_ref().map(|p| p.small.clone()),
            special: None,
            identity: None,
            is_online: false,
        }
    } else {
        let chat = store.chats.get(&found.id)?;
        ChatTileData {
            subtitle: message_body::snippet(&store.result_subtitle(chat)),
            ..ChatTileData::from_chat(store, chat, true)
        }
    };

    let tile = ChatTile::new(TileLayout {
        avatar_size: 40,
        row_spacing: 0,
        has_subtitle: true,
        is_heading: true,
        has_online_dot: false,
    });
    tile.root.set_margin_all(8);
    tile.bind(&data);

    Some(gtk::ListBoxRow::builder().child(&tile.root).build())
}

pub fn set_headers(results: &gtk::ListBox, entries: &Entries) {
    let entries = entries.clone();
    results.set_header_func(move |row, before| {
        let entries = entries.borrow();
        let section = |row: &gtk::ListBoxRow| {
            usize::try_from(row.index())
                .ok()
                .and_then(|i| entries.get(i))
                .map(|found| found.is_global)
        };
        let is_global = section(row);
        if is_global.is_some() && is_global != before.and_then(section) {
            let title = if is_global == Some(true) {
                "Global Search"
            } else {
                "Chats"
            };
            let label = gtk::Label::new(Some(title));
            label.add_css_class("heading");
            label.set_xalign(0.0);
            label.set_margin_start(12);
            label.set_margin_top(8);
            label.set_margin_bottom(4);
            row.set_header(Some(&label));
        } else {
            row.set_header(None::<&gtk::Widget>);
        }
    });
}
