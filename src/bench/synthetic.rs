use tdlib_rs::types::Message;

use super::{MESSAGE_COUNT, history};

/// The newest messages TDLib would already have on disk when a chat opens.
const LOCAL_MESSAGES: i64 = 50;

pub struct SyntheticHistory;

impl SyntheticHistory {
    /// Up to `limit` messages older than `from_message_id` (0 = from the newest), newest
    /// first. Negative offsets (newer pages) are empty. `only_local` keeps what is cached.
    pub fn page(
        chat_id: i64,
        from_message_id: i64,
        offset: i32,
        limit: i32,
        only_local: bool,
    ) -> Vec<Message> {
        if offset < 0 {
            return Vec::new();
        }

        let oldest_local = if only_local {
            MESSAGE_COUNT - LOCAL_MESSAGES
        } else {
            0
        };
        history(chat_id)
            .into_iter()
            .rev()
            .filter(|message| message.id > oldest_local)
            .filter(|message| from_message_id == 0 || message.id < from_message_id)
            .take(usize::try_from(limit).unwrap_or_default())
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
    fn newer_pages_are_empty() {
        assert!(SyntheticHistory::page(1, 0, -5, 20, false).is_empty());
    }
}
