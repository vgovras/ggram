//! Which chats and contacts the results show, and in which section.

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use tdlib_rs::enums::ChatList as TdChatList;

use crate::td::{self, Store};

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

pub fn local_matches(store: &Store, list: &TdChatList, query: &str) -> Vec<i64> {
    let query = query.to_lowercase();
    let mut local: Vec<_> = store
        .chats
        .values()
        .filter(|chat| {
            td::list_order(chat, list) != 0
                && store.display_title(chat).to_lowercase().contains(&query)
        })
        .collect();
    local.sort_by_key(|chat| std::cmp::Reverse(td::list_order(chat, list)));
    local.iter().map(|chat| chat.id).collect()
}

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

#[cfg(test)]
mod tests {
    use super::*;

    fn run(a: Answers, chats: &[i64]) -> Vec<(i64, bool, bool)> {
        collect(&a, |id| chats.contains(&id))
            .iter()
            .map(|f| (f.id, f.is_user, f.is_global))
            .collect()
    }

    #[test]
    fn local_matches_use_the_displayed_title() {
        let mut store = Store::default();
        let own_chat = crate::bench::fixtures::private_chat(5);
        let other_chat = crate::bench::fixtures::private_chat(6);
        store.apply(tdlib_rs::enums::Update::NewChat(
            tdlib_rs::types::UpdateNewChat { chat: own_chat },
        ));
        store.apply(tdlib_rs::enums::Update::NewChat(
            tdlib_rs::types::UpdateNewChat { chat: other_chat },
        ));
        store.apply(tdlib_rs::enums::Update::Option(
            tdlib_rs::types::UpdateOption {
                name: "my_id".into(),
                value: tdlib_rs::enums::OptionValue::Integer(tdlib_rs::types::OptionValueInteger {
                    value: 5,
                }),
            },
        ));

        let found = local_matches(&store, &TdChatList::Main, "saved");

        assert_eq!(found, [5]);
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
