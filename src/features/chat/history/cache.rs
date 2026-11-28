use std::collections::VecDeque;

const CACHED_CHATS: usize = 8;
const CACHED_ROWS: usize = 100;

/// The newest rows of recently closed chats, most recent first. Reopening one renders
/// from here at once; the network page that follows adds what arrived meanwhile.
pub(super) struct HistoryCache<Row> {
    entries: VecDeque<(i64, Vec<Row>)>,
}

impl<Row> Default for HistoryCache<Row> {
    fn default() -> Self {
        Self {
            entries: VecDeque::new(),
        }
    }
}

impl<Row> HistoryCache<Row> {
    /// `rows` are oldest first; only the newest `CACHED_ROWS` are kept.
    pub(super) fn put(&mut self, chat_id: i64, mut rows: Vec<Row>) {
        self.entries.retain(|(id, _)| *id != chat_id);
        if rows.is_empty() {
            return;
        }

        let excess = rows.len().saturating_sub(CACHED_ROWS);
        rows.drain(..excess);
        self.entries.push_front((chat_id, rows));
        self.entries.truncate(CACHED_CHATS);
    }

    pub(super) fn take(&mut self, chat_id: i64) -> Option<Vec<Row>> {
        let index = self.entries.iter().position(|(id, _)| *id == chat_id)?;
        self.entries.remove(index).map(|(_, rows)| rows)
    }

    pub(super) fn rows_mut(&mut self, chat_id: i64) -> Option<&mut Vec<Row>> {
        self.entries
            .iter_mut()
            .find(|(id, _)| *id == chat_id)
            .map(|(_, rows)| rows)
    }

    pub(super) fn clear(&mut self) {
        self.entries.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::{CACHED_CHATS, CACHED_ROWS, HistoryCache};

    #[test]
    fn keeps_only_the_newest_rows_of_a_chat() {
        let mut cache = HistoryCache::default();
        let rows: Vec<usize> = (0..CACHED_ROWS + 5).collect();

        cache.put(1, rows);

        let cached = cache.take(1).unwrap_or_default();
        assert_eq!(cached.len(), CACHED_ROWS);
        assert_eq!(cached.first(), Some(&5));
        assert_eq!(cache.take(1), None);
    }

    #[test]
    fn drops_the_least_recently_closed_chat() {
        let mut cache = HistoryCache::default();
        let chats = i64::try_from(CACHED_CHATS).unwrap_or_default();

        for chat_id in 0..=chats {
            cache.put(chat_id, vec![chat_id]);
        }

        assert_eq!(cache.take(0), None);
        assert_eq!(cache.take(chats), Some(vec![chats]));
    }

    #[test]
    fn closing_a_chat_again_replaces_its_rows() {
        let mut cache = HistoryCache::default();

        cache.put(1, vec![1]);
        cache.put(1, vec![2]);
        cache.put(2, Vec::new());

        assert_eq!(cache.take(1), Some(vec![2]));
        assert_eq!(cache.take(2), None);
    }
}
