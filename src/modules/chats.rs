use tdlib_rs::enums::ChatList;
use tdlib_rs::functions;
use tdlib_rs::types::ChatNotificationSettings;

use crate::libs::tdlib;
use crate::libs::tdlib::{MUTE_FOREVER_S, TdError, call};

pub async fn set_muted(
    chat_id: i64,
    mut settings: ChatNotificationSettings,
    is_muted: bool,
) -> Result<(), TdError> {
    settings.use_default_mute_for = false;
    settings.mute_for = if is_muted { MUTE_FOREVER_S } else { 0 };
    call(functions::set_chat_notification_settings(
        chat_id,
        settings,
        tdlib::client_id(),
    ))
    .await
}

pub async fn set_marked_unread(chat_id: i64, is_marked: bool) -> Result<(), TdError> {
    call(functions::toggle_chat_is_marked_as_unread(
        chat_id,
        is_marked,
        tdlib::client_id(),
    ))
    .await
}

pub async fn mark_read(chat_id: i64, last_message_id: i64) -> Result<(), TdError> {
    call(functions::view_messages(
        chat_id,
        vec![last_message_id],
        None,
        true,
        tdlib::client_id(),
    ))
    .await
    .map(|_| ())
}

pub async fn set_pinned(list: ChatList, chat_id: i64, is_pinned: bool) -> Result<(), TdError> {
    call(functions::toggle_chat_is_pinned(
        list,
        chat_id,
        is_pinned,
        tdlib::client_id(),
    ))
    .await
}

pub async fn set_archived(chat_id: i64, is_archived: bool) -> Result<(), TdError> {
    let list = if is_archived {
        ChatList::Archive
    } else {
        ChatList::Main
    };
    call(functions::add_chat_to_list(
        chat_id,
        list,
        tdlib::client_id(),
    ))
    .await
}
