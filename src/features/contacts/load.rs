use std::collections::HashSet;

use tdlib_rs::enums;
use tdlib_rs::functions;
use tdlib_rs::types::User;

use crate::libs::tdlib::{self, TdError, call};
use crate::modules::store::{SharedStore, user_name};

#[derive(Debug)]
pub struct Fetched {
    user_ids: Vec<i64>,
    users: Vec<User>,
}

/// The contact list. Users the store doesn't know yet are fetched one by one; a user that
/// fails to load is left out.
pub async fn fetch(known: HashSet<i64>) -> Result<Fetched, TdError> {
    let enums::Users::Users(contacts) = call(functions::get_contacts(tdlib::client_id())).await?;

    let mut users = Vec::new();
    for &user_id in contacts.user_ids.iter().filter(|id| !known.contains(id)) {
        if let Ok(enums::User::User(user)) =
            call(functions::get_user(user_id, tdlib::client_id())).await
        {
            users.push(user);
        }
    }

    Ok(Fetched {
        user_ids: contacts.user_ids,
        users,
    })
}

/// Keeps the fetched users in the store and returns the contacts' ids, sorted by name.
pub fn cache(store: &SharedStore, fetched: Fetched) -> Vec<i64> {
    let mut store = store.borrow_mut();
    store
        .users
        .extend(fetched.users.into_iter().map(|user| (user.id, user)));

    let mut ids = fetched.user_ids;
    ids.retain(|id| store.users.contains_key(id));
    ids.sort_by_cached_key(|id| {
        store
            .users
            .get(id)
            .map(user_name)
            .unwrap_or_default()
            .to_lowercase()
    });
    ids
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;
    use crate::bench::fixtures;
    use crate::modules::store::Store;

    fn named(id: i64, first_name: &str) -> User {
        User {
            first_name: first_name.into(),
            last_name: String::new(),
            ..fixtures::user(id)
        }
    }

    #[test]
    fn contacts_are_sorted_by_name_and_ids_without_a_user_are_dropped() {
        let store: SharedStore = Rc::new(RefCell::new(Store::default()));
        store.borrow_mut().users.insert(1, named(1, "Olena"));
        let fetched = Fetched {
            user_ids: vec![1, 2, 3],
            users: vec![named(2, "anna")],
        };

        assert_eq!(cache(&store, fetched), vec![2, 1]);
        assert!(store.borrow().users.contains_key(&2));
    }
}
