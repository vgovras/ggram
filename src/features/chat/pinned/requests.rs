use tdlib_rs::enums::{FoundChatMessages, SearchMessagesFilter};
use tdlib_rs::functions;
use tdlib_rs::types::{Error, Message};

use crate::libs::tdlib;

const PINNED_LIMIT: i32 = 100;

/// The pinned messages, newest first; empty when there are none or the request fails.
pub async fn load(chat_id: i64) -> Vec<Message> {
    #[cfg(feature = "bench")]
    if crate::bench::is_enabled() {
        return crate::bench::pinned_messages(chat_id);
    }

    let result = functions::search_chat_messages(
        chat_id,
        None,
        String::new(),
        None,
        0,
        0,
        PINNED_LIMIT,
        Some(SearchMessagesFilter::Pinned),
        tdlib::client_id(),
    )
    .await;

    match result {
        Ok(FoundChatMessages::FoundChatMessages(found)) => found.messages,
        Err(_) => Vec::new(),
    }
}

pub async fn pin(chat_id: i64, message_id: i64) -> Result<(), Error> {
    functions::pin_chat_message(chat_id, message_id, false, false, tdlib::client_id()).await
}

pub async fn unpin(chat_id: i64, message_id: i64) -> Result<(), Error> {
    functions::unpin_chat_message(chat_id, message_id, tdlib::client_id()).await
}

pub async fn unpin_all(chat_id: i64) -> Result<(), Error> {
    functions::unpin_all_chat_messages(chat_id, tdlib::client_id()).await
}
