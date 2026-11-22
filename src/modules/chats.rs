//! Changes to a chat that more than one screen makes.

use tdlib_rs::enums::ChatList;
use tdlib_rs::functions;
use tdlib_rs::types::{ChatNotificationSettings, Error};

use crate::td;

pub async fn set_muted(
    chat_id: i64,
    mut settings: ChatNotificationSettings,
    is_muted: bool,
) -> Result<(), Error> {
    settings.use_default_mute_for = false;
    // TDLib treats the largest value as "forever".
    settings.mute_for = if is_muted { i32::MAX } else { 0 };
    functions::set_chat_notification_settings(chat_id, settings, td::client_id()).await
}

pub async fn set_marked_unread(chat_id: i64, is_marked: bool) -> Result<(), Error> {
    functions::toggle_chat_is_marked_as_unread(chat_id, is_marked, td::client_id()).await
}

pub async fn mark_read(chat_id: i64, last_message_id: i64) -> Result<(), Error> {
    functions::view_messages(chat_id, vec![last_message_id], None, true, td::client_id())
        .await
        .map(|_| ())
}

pub async fn set_pinned(list: ChatList, chat_id: i64, is_pinned: bool) -> Result<(), Error> {
    functions::toggle_chat_is_pinned(list, chat_id, is_pinned, td::client_id()).await
}

pub async fn set_archived(chat_id: i64, is_archived: bool) -> Result<(), Error> {
    let list = if is_archived {
        ChatList::Archive
    } else {
        ChatList::Main
    };
    functions::add_chat_to_list(chat_id, list, td::client_id()).await
}
