use tdlib_rs::types::Message;

use super::run::{MESSAGE_COUNT, history};

/// The newest messages TDLib would already have on disk when a chat opens.
const LOCAL_MESSAGES: i64 = 50;
/// TDLib's cap on the newer messages of one `get_chat_history` answer.
const MAX_NEWER_NEIGHBOURS: u32 = 99;

pub struct SyntheticHistory;

impl SyntheticHistory {
    /// Up to `limit` messages older than `from_message_id` (0 = from the newest), newest
    /// first. A negative `offset` with a `from_message_id` answers like TDLib: that many
    /// newer neighbours, then `from_message_id` itself and what is older, up to `limit`.
    /// `only_local` keeps what is cached.
    pub fn page(
        chat_id: i64,
        from_message_id: i64,
        offset: i32,
        limit: i32,
        only_local: bool,
    ) -> Vec<Message> {
        if offset < 0 && from_message_id == 0 {
            return Vec::new();
        }

        let oldest_local = if only_local {
            MESSAGE_COUNT - LOCAL_MESSAGES
        } else {
            0
        };
        let newest_first = history(chat_id)
            .into_iter()
            .rev()
            .filter(|message| message.id > oldest_local);
        let limit = usize::try_from(limit).unwrap_or_default();

        if offset < 0 {
            let neighbours = offset.unsigned_abs().min(MAX_NEWER_NEIGHBOURS) as usize;
            let messages: Vec<Message> = newest_first.collect();
            let at = messages
                .iter()
                .position(|message| message.id <= from_message_id)
                .unwrap_or(messages.len());
            return messages
                .into_iter()
                .skip(at.saturating_sub(neighbours))
                .take(limit)
                .collect();
        }

        newest_first
            .filter(|message| from_message_id == 0 || message.id < from_message_id)
            .take(limit)
            .collect()
    }
}
