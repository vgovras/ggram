use gettextrs::gettext;
use std::cell::RefCell;
use std::future::Future;
use std::rc::Rc;

use crate::components::widgets::{IdAction, MenuEntry, fill_menu, id_actions};
use crate::libs::tdlib::TdError;
use crate::modules::chats;
use crate::modules::store;
use crate::modules::store::SharedStore;
use relm4::gtk::gio;
use tdlib_rs::enums::ChatList;

/// The list the sidebar shows; the pin item acts on it.
pub type ShownList = Rc<RefCell<ChatList>>;

#[derive(Clone, Copy)]
pub struct RowState {
    pub is_pinned: bool,
    pub is_muted: bool,
    pub has_unread: bool,
    pub is_archived: bool,
}

#[derive(Clone, Copy)]
enum Action {
    Pin(i64),
    Mute(i64),
    Read(i64),
    Archive(i64),
}

const ACTIONS: &[IdAction<Action>] = &[
    IdAction {
        name: "pin",
        msg: Action::Pin,
    },
    IdAction {
        name: "mute",
        msg: Action::Mute,
    },
    IdAction {
        name: "read",
        msg: Action::Read,
    },
    IdAction {
        name: "archive",
        msg: Action::Archive,
    },
];

pub fn fill_row_menu(menu: &gio::Menu, chat_id: i64, state: RowState) {
    let entry = |label, action| MenuEntry {
        label,
        action,
        target: Some(chat_id),
        custom: None,
    };

    fill_menu(
        menu,
        &[
            entry(
                if state.is_pinned {
                    gettext("Unpin")
                } else {
                    gettext("Pin")
                },
                "chat.pin",
            ),
            entry(
                if state.is_muted {
                    gettext("Unmute")
                } else {
                    gettext("Mute")
                },
                "chat.mute",
            ),
            entry(
                if state.has_unread {
                    gettext("Mark as Read")
                } else {
                    gettext("Mark as Unread")
                },
                "chat.read",
            ),
            entry(
                if state.is_archived {
                    gettext("Unarchive")
                } else {
                    gettext("Archive")
                },
                "chat.archive",
            ),
        ],
    )
}

pub fn row_actions(
    store: SharedStore,
    shown_list: ShownList,
    on_error: impl Fn(String) + 'static,
) -> gio::SimpleActionGroup {
    let on_error = Rc::new(on_error);
    id_actions(ACTIONS, move |action| {
        run(&store, &shown_list.borrow(), action, &on_error);
    })
}

fn run(
    store: &SharedStore,
    list: &ChatList,
    action: Action,
    on_error: &Rc<impl Fn(String) + 'static>,
) {
    let store = store.borrow();
    match action {
        Action::Pin(chat_id) => {
            let Some(chat) = store.chats.get(&chat_id) else {
                return;
            };
            let is_pinned = store::is_pinned(chat, list);
            spawn(
                chats::set_pinned(list.clone(), chat_id, !is_pinned),
                on_error,
            );
        }
        Action::Mute(chat_id) => {
            let Some(chat) = store.chats.get(&chat_id) else {
                return;
            };
            let settings = chat.notification_settings.clone();
            spawn(
                chats::set_muted(chat_id, settings, !store::is_muted(chat)),
                on_error,
            );
        }
        Action::Read(chat_id) => {
            let Some(chat) = store.chats.get(&chat_id) else {
                return;
            };
            let last_unread_id = chat
                .last_message
                .as_ref()
                .map(|message| message.id)
                .filter(|_| chat.unread_count > 0);
            let is_marked = chat.is_marked_as_unread;
            if last_unread_id.is_none() && !is_marked {
                spawn(chats::set_marked_unread(chat_id, true), on_error);
                return;
            }
            spawn(
                async move {
                    if let Some(message_id) = last_unread_id {
                        chats::mark_read(chat_id, message_id).await?;
                    }
                    if is_marked {
                        chats::set_marked_unread(chat_id, false).await?;
                    }
                    Ok(())
                },
                on_error,
            );
        }
        Action::Archive(chat_id) => {
            let Some(chat) = store.chats.get(&chat_id) else {
                return;
            };
            let is_archived = store::list_order(chat, &ChatList::Archive) != 0;
            spawn(chats::set_archived(chat_id, !is_archived), on_error);
        }
    }
}

fn spawn(
    request: impl Future<Output = Result<(), TdError>> + 'static,
    on_error: &Rc<impl Fn(String) + 'static>,
) {
    let on_error = on_error.clone();
    relm4::spawn_local(async move {
        if let Err(error) = request.await {
            on_error(error.to_string());
        }
    });
}
