use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use tdlib_rs::enums::ChatList as TdChatList;

use crate::modules::store;
use crate::modules::store::Store;

const SECTION_LIMIT: usize = 50;

/// One result row. A contact without a chat has only a user id.
#[derive(Clone, Copy)]
pub struct Found {
    pub id: i64,
    pub is_user: bool,
    pub is_global: bool,
}

pub type Entries = Rc<RefCell<Vec<Found>>>;

pub fn local_matches(store: &Store, list: &TdChatList, query: &str) -> Vec<i64> {
    let query = query.to_lowercase();
    let mut local: Vec<_> = store
        .chats
        .values()
        .filter(|chat| {
            store::list_order(chat, list) != 0
                && store.display_title(chat).to_lowercase().contains(&query)
        })
        .collect();
    local.sort_by_key(|chat| std::cmp::Reverse(store::list_order(chat, list)));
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
