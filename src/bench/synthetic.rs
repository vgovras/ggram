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

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(messages: &[Message]) -> Vec<i64> {
        messages.iter().map(|message| message.id).collect()
    }

    #[test]
    fn local_pages_are_a_subset_of_full_pages() {
        let full = ids(&SyntheticHistory::page(1, 0, 0, 80, false));
        let local = ids(&SyntheticHistory::page(1, 0, 0, 80, true));

        assert_eq!(local.len(), LOCAL_MESSAGES as usize);
        assert!(local.iter().all(|id| full.contains(id)));
        assert!(full.len() > local.len());
    }

    #[test]
    fn pages_follow_the_cursor_without_overlap() {
        let first = ids(&SyntheticHistory::page(1, 0, 0, 20, false));
        let second = ids(&SyntheticHistory::page(
            1,
            *first.last().unwrap(),
            0,
            20,
            false,
        ));

        assert_eq!(first.len(), 20);
        assert_eq!(second.len(), 20);
        assert!(second.iter().all(|id| !first.contains(id)));
        assert!(second[0] < *first.last().unwrap());
    }

    #[test]
    fn negative_offset_without_an_anchor_is_empty() {
        assert!(SyntheticHistory::page(1, 0, -5, 20, false).is_empty());
    }

    #[test]
    fn negative_offset_returns_newer_neighbours_then_the_anchor_and_older() {
        let anchor = 100;
        let page = ids(&SyntheticHistory::page(1, anchor, -4, 10, false));

        assert_eq!(page.len(), 10);
        assert_eq!(page[..4], [104, 103, 102, 101]);
        assert_eq!(page[4], anchor);
        assert_eq!(page[5], anchor - 1);
    }

    #[test]
    fn around_pages_stop_at_the_newest_message() {
        let page = ids(&SyntheticHistory::page(1, MESSAGE_COUNT - 1, -5, 10, false));

        assert_eq!(page[0], MESSAGE_COUNT);
        assert_eq!(page.len(), 10);
    }

    #[test]
    fn local_around_pages_stay_inside_the_cache() {
        let anchor = MESSAGE_COUNT - 10;
        let local = ids(&SyntheticHistory::page(1, anchor, -3, 80, true));
        let full = ids(&SyntheticHistory::page(1, anchor, -3, 80, false));

        assert_eq!(local.len(), LOCAL_MESSAGES as usize - 7);
        assert!(local.iter().all(|id| full.contains(id)));
        assert!(local.iter().all(|id| *id > MESSAGE_COUNT - LOCAL_MESSAGES));
    }
}
