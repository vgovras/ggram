//! Sidebar search results: local chats, own chats from the server, public chats and contacts.

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use relm4::adw::prelude::*;
use relm4::{RelmWidgetExt, adw, gtk};
use tdlib_rs::enums::ChatList as TdChatList;

use crate::badges::{self, IdentityBadge};
use crate::td::{self, Store};

/// Rows per section.
const SECTION_LIMIT: usize = 50;

/// One result row. A contact without a chat has only a user id.
#[derive(Clone, Copy)]
pub struct Found {
    /// Chat id, or user id when `is_user`.
    pub id: i64,
    pub is_user: bool,
    /// "Global Search" section instead of "Chats".
    pub is_global: bool,
}

pub type Entries = Rc<RefCell<Vec<Found>>>;

/// Ids of the chats in `list` whose title contains `query`, newest first.
pub fn local_matches(store: &Store, list: &TdChatList, query: &str) -> Vec<i64> {
    let query = query.to_lowercase();
    let mut local: Vec<_> = store
        .chats
        .values()
        .filter(|chat| {
            td::list_order(chat, list) != 0 && chat.title.to_lowercase().contains(&query)
        })
        .collect();
    local.sort_by_key(|chat| std::cmp::Reverse(td::list_order(chat, list)));
    local.iter().map(|chat| chat.id).collect()
}

/// Search answers: ids of chats and contacts, each list in the order TDLib gave it.
pub struct Answers<'a> {
    pub local: &'a [i64],
    pub known: &'a [i64],
    pub server: &'a [i64],
    pub public: &'a [i64],
    pub contacts: &'a [i64],
}

/// "Chats": local matches, `search_chats`, then `search_chats_on_server`. "Global Search":
/// public chats, then contacts, without anything already shown. `has_chat` tells whether a
/// chat id is in the store; a contact without a chat becomes a user row.
pub fn collect(a: &Answers, has_chat: impl Fn(i64) -> bool) -> Vec<Found> {
    let mut seen = HashSet::new();
    let chats: Vec<_> = a
        .local
        .iter()
        .chain(a.known)
        .chain(a.server)
        .copied()
        .filter(|&id| has_chat(id) && seen.insert(id))
        .take(SECTION_LIMIT)
        .map(|id| Found {
            id,
            is_user: false,
            is_global: false,
        })
        .collect();

    let global = a
        .public
        .iter()
        .copied()
        .filter(|&id| has_chat(id))
        .map(|id| (id, false))
        .chain(a.contacts.iter().map(|&id| (id, !has_chat(id))))
        .filter(|&(id, _)| seen.insert(id))
        .take(SECTION_LIMIT)
        .map(|(id, is_user)| Found {
            id,
            is_user,
            is_global: true,
        });

    chats.into_iter().chain(global).collect()
}

/// The avatar, title and one-line subtitle of a result; `None` when the store lacks it.
pub fn row(store: &Store, found: Found) -> Option<gtk::ListBoxRow> {
    let (title, subtitle, photo, special, identity) = if found.is_user {
        let user = store.users.get(&found.id)?;
        let username = user
            .usernames
            .as_ref()
            .and_then(|u| u.active_usernames.first())
            .map_or_else(|| "Contact".to_owned(), |name| format!("@{name}"));
        (
            td::user_name(user),
            username,
            user.profile_photo.as_ref().map(|p| p.small.clone()),
            None,
            None,
        )
    } else {
        let chat = store.chats.get(&found.id)?;
        (
            store.display_title(chat),
            td::snippet(&store.result_subtitle(chat)),
            td::chat_photo(chat).cloned(),
            store.special(chat),
            store.identity(chat, true),
        )
    };

    let badge = IdentityBadge::new();
    badge.set(identity);
    let badge_root = &badge.root;
    relm4::view! {
        row = gtk::ListBoxRow {
            gtk::Box {
                set_spacing: 12,
                set_margin_all: 8,

                #[name = "avatar"]
                adw::Avatar {
                    set_size: 40,
                    set_show_initials: true,
                },

                gtk::Box {
                    set_orientation: gtk::Orientation::Vertical,
                    set_valign: gtk::Align::Center,
                    set_hexpand: true,

                    gtk::Box {
                        gtk::Label {
                            add_css_class: "heading",
                            set_xalign: 0.0,
                            set_ellipsize: gtk::pango::EllipsizeMode::End,
                            set_label: &title,
                        },

                        #[local_ref]
                        badge_root -> gtk::Box {},
                    },

                    gtk::Label {
                        add_css_class: "dim-label",
                        set_xalign: 0.0,
                        set_ellipsize: gtk::pango::EllipsizeMode::End,
                        set_single_line_mode: true,
                        set_label: &subtitle,
                    },
                },
            }
        }
    }
    badges::bind_avatar(&avatar, &Rc::default(), &title, photo.as_ref(), special);

    Some(row)
}

/// Section titles: before the first row of each section.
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

#[cfg(test)]
mod tests {
    use super::*;

    fn run(a: Answers, chats: &[i64]) -> Vec<(i64, bool, bool)> {
        collect(&a, |id| chats.contains(&id))
            .iter()
            .map(|f| (f.id, f.is_user, f.is_global))
            .collect()
    }

    const NONE: &[i64] = &[];

    #[test]
    fn orders_local_then_known_then_server_without_duplicates() {
        let found = run(
            Answers {
                local: &[2, 1],
                known: &[4, 1],
                server: &[3, 4],
                public: NONE,
                contacts: NONE,
            },
            &[1, 2, 3, 4],
        );

        assert_eq!(
            found,
            [
                (2, false, false),
                (1, false, false),
                (4, false, false),
                (3, false, false)
            ]
        );
    }

    #[test]
    fn global_skips_shown_chats_and_marks_contacts_without_a_chat() {
        let found = run(
            Answers {
                local: &[1],
                known: NONE,
                server: NONE,
                public: &[1, 5, 8],
                contacts: &[1, 6, 7],
            },
            &[1, 5, 6],
        );

        // 8 is unknown to the store and dropped; 6 is a contact with a chat.
        assert_eq!(
            found,
            [
                (1, false, false),
                (5, false, true),
                (6, false, true),
                (7, true, true)
            ]
        );
    }

    #[test]
    fn caps_each_section() {
        let chats: Vec<i64> = (1..=80).collect();
        let contacts: Vec<i64> = (1000..1080).collect();
        let found = collect(
            &Answers {
                local: &chats,
                known: NONE,
                server: NONE,
                public: NONE,
                contacts: &contacts,
            },
            |id| id <= 80,
        );
        let global = found.iter().filter(|f| f.is_global).count();

        assert_eq!(
            (found.len() - global, global),
            (SECTION_LIMIT, SECTION_LIMIT)
        );
    }
}
