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
