use gettextrs::gettext;
use relm4::adw::prelude::*;
use relm4::gtk::glib;
use relm4::{RelmWidgetExt, gtk};
use tdlib_rs::types::Message;

use super::collect::{Entries, Found};
use crate::libs::format;
use crate::modules::chat_tile::{ChatTile, ChatTileData, TileLayout};
use crate::modules::message_body;
use crate::modules::store;
use crate::modules::store::Store;

/// Characters kept before the first hit, so a hit deep in a long message still shows.
const LEAD_CHARS: usize = 20;

pub fn row(store: &Store, found: Found) -> Option<gtk::ListBoxRow> {
    let data = if found.is_user {
        let user = store.users.get(&found.id)?;
        let username = user
            .usernames
            .as_ref()
            .and_then(|u| u.active_usernames.first())
            .map_or_else(|| gettext("Contact"), |name| format!("@{name}"));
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

/// A message of a message tab: chat title, date, and the text with the query in bold.
pub fn message_row(store: &Store, message: &Message, query: &str) -> Option<gtk::ListBoxRow> {
    let chat = store.chats.get(&message.chat_id)?;
    let title = store.display_title(chat);
    let date = format!(
        "{}, {}",
        format::format_day(message.date),
        format::format_time(message.date)
    );
    let text = message_body::message_text(&message.content);
    let excerpt = excerpt(&text, query);

    relm4::view! {
        root = gtk::Box {
            set_orientation: gtk::Orientation::Vertical,
            set_spacing: 4,
            set_margin_all: 8,

            gtk::Box {
                set_spacing: 8,

                gtk::Label {
                    add_css_class: "heading",
                    set_label: &title,
                    set_xalign: 0.0,
                    set_hexpand: true,
                    set_ellipsize: gtk::pango::EllipsizeMode::End,
                },

                gtk::Label {
                    add_css_class: "caption",
                    add_css_class: "dim-label",
                    add_css_class: "numeric",
                    set_label: &date,
                },
            },

            gtk::Label {
                add_css_class: "dim-label",
                set_use_markup: true,
                set_label: &excerpt,
                set_xalign: 0.0,
                set_single_line_mode: true,
                set_ellipsize: gtk::pango::EllipsizeMode::End,
            },
        }
    }

    Some(gtk::ListBoxRow::builder().child(&root).build())
}

/// Pango markup of one line of `text` around the first hit of `query`, the hit in bold.
fn excerpt(text: &str, query: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let from = find(&chars, query).map_or(0, |at| at.saturating_sub(LEAD_CHARS));
    let rest: String = chars[from..].iter().collect();
    let line: Vec<char> = message_body::snippet(&rest).chars().collect();
    let lead = if from > 0 { "…" } else { "" };

    match find(&line, query) {
        Some(at) => {
            let end = at + query.chars().count();
            format!(
                "{lead}{}<b>{}</b>{}",
                escape(&line[..at]),
                escape(&line[at..end]),
                escape(&line[end..])
            )
        }
        None => format!("{lead}{}", escape(&line)),
    }
}

fn escape(chars: &[char]) -> String {
    String::from(glib::markup_escape_text(&chars.iter().collect::<String>()))
}

/// Index of the first match of `query` in `chars`, ignoring case.
fn find(chars: &[char], query: &str) -> Option<usize> {
    let count = query.chars().count();
    if count == 0 {
        return None;
    }

    let needle: Vec<char> = query.chars().flat_map(char::to_lowercase).collect();
    chars.windows(count).position(|window| {
        window
            .iter()
            .flat_map(|c| c.to_lowercase())
            .eq(needle.iter().copied())
    })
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
                gettext("Global Search")
            } else {
                gettext("Chats")
            };
            let label = gtk::Label::new(Some(&title));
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

#[cfg(test)]
mod tests {
    use super::excerpt;

    #[test]
    fn bolds_the_hit() {
        assert_eq!(excerpt("Hello world", "world"), "Hello <b>world</b>");
    }

    #[test]
    fn matches_ignoring_case() {
        assert_eq!(excerpt("Say HELLO", "hello"), "Say <b>HELLO</b>");
    }

    #[test]
    fn escapes_markup_around_and_inside_the_hit() {
        assert_eq!(excerpt("a < b & c", "b"), "a &lt; <b>b</b> &amp; c");
    }

    #[test]
    fn plain_escaped_text_without_a_hit() {
        assert_eq!(excerpt("plain & simple", "zzz"), "plain &amp; simple");
    }

    #[test]
    fn keeps_a_hit_deep_in_a_long_message() {
        let text = format!("{} needle tail", "x".repeat(200));

        let markup = excerpt(&text, "needle");

        assert!(markup.starts_with('…'));
        assert!(markup.contains("<b>needle</b>"));
        assert!(markup.chars().count() < 60);
    }
}
