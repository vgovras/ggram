use tdlib_rs::functions;
use tdlib_rs::types::Error;

use crate::libs::tdlib;
use crate::modules::store::Store;

/// `Some(is_channel)` while the chat is a public channel or group the user hasn't joined.
pub fn can_join(store: &Store, chat_id: Option<i64>) -> Option<bool> {
    store.can_join(store.chats.get(&chat_id?)?)
}

pub async fn join(chat_id: i64) -> Result<(), Error> {
    functions::join_chat(chat_id, tdlib::client_id()).await
}
