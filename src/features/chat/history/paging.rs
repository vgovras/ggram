use super::source::{HistorySource, request_history};
use super::*;

/// Every alive row is re-measured on a width change, so fewer rows open a chat faster:
/// 50 → 25 took chat switching from 28 to 19 ms p95 (make bench).
pub(super) const PAGE_SIZE: i32 = 25;
/// Keep loading history until the viewport has at least this many messages.
pub(super) const MIN_LOADED: u32 = 20;

impl MessageHistory {
    pub(super) fn open_history(&mut self, chat_id: i64, sender: &ComponentSender<Self>) {
        let cached = self.cache.take(chat_id);
        let (unread_count, last_read_id) = self
            .store
            .borrow()
            .chats
            .get(&chat_id)
            .map_or((0, 0), |chat| {
                (chat.unread_count, chat.last_read_inbox_message_id)
            });

        if unread_count > 0 && last_read_id != 0 {
            self.jump_to(last_read_id, sender);
            self.reveals_unread = Some(unread_count);
            return;
        }
        if let Some(rows) = cached {
            self.show_cached(chat_id, rows, sender);
            return;
        }
        if HistorySource::current() == HistorySource::Synthetic {
            self.load_older(sender);
            return;
        }

        self.begin_loading(sender);
        self.request_local_page(chat_id, 0, sender);
    }

    /// Rows kept from the last visit, in one splice; the network page merges what is new.
    fn show_cached(
        &mut self,
        chat_id: i64,
        mut rows: Vec<MessageRow>,
        sender: &ComponentSender<Self>,
    ) {
        self.refresh_senders(&mut rows);
        group_rows(&mut rows, None, None);
        splice_rows(&self.messages, 0, 0, rows);
        self.refresh_receipts();
        self.scroll_to_bottom();
        self.begin_loading(sender);
        self.request_sync_page(chat_id, sender);
    }

    pub(super) fn begin_loading(&mut self, sender: &ComponentSender<Self>) {
        self.is_loading = true;
        if !self.messages.is_empty() {
            return;
        }

        let (generation, sender) = (self.generation, sender.clone());
        glib::timeout_add_local_once(SKELETON_DELAY, move || {
            sender.input(HistoryMsg::SkeletonDue(generation));
        });
    }

    pub(super) fn request_local_page(
        &self,
        chat_id: i64,
        from_message_id: i64,
        sender: &ComponentSender<Self>,
    ) {
        let generation = self.generation;
        request_history(
            sender,
            chat_id,
            from_message_id,
            0,
            true,
            move |chat_id, messages| HistoryCmd::LocalHistory {
                chat_id,
                generation,
                messages,
            },
        );
    }

    pub(super) fn request_sync_page(&self, chat_id: i64, sender: &ComponentSender<Self>) {
        let generation = self.generation;
        request_history(sender, chat_id, 0, 0, false, move |chat_id, messages| {
            HistoryCmd::SyncHistory {
                chat_id,
                generation,
                messages,
            }
        });
    }

    pub(super) fn show_local_history(
        &mut self,
        chat_id: i64,
        generation: u64,
        messages: Vec<Message>,
        sender: &ComponentSender<Self>,
    ) {
        if self.chat_id != Some(chat_id) || self.generation != generation {
            return;
        }

        if messages.is_empty() {
            if self.messages.is_empty() {
                self.is_loading = false;
                self.load_older(sender);
            } else {
                self.request_sync_page(chat_id, sender);
            }
            return;
        }

        let is_first_page = self.messages.is_empty();
        self.insert_messages(0, &messages, true, sender);
        if is_first_page {
            self.scroll_to_bottom();
        }

        if self.messages.len() < MIN_LOADED {
            let oldest_id = self.messages.get(0).map_or(0, |item| item.borrow().id);
            self.request_local_page(chat_id, oldest_id, sender);
        } else {
            self.request_sync_page(chat_id, sender);
        }
    }

    pub(super) fn merge_history(
        &mut self,
        chat_id: i64,
        generation: u64,
        page: Vec<Message>,
        sender: &ComponentSender<Self>,
    ) {
        if self.chat_id != Some(chat_id) || self.generation != generation {
            return;
        }

        self.is_loading = false;
        self.has_more = !page.is_empty();
        let was_at_bottom = self.is_at_bottom();

        let page_ids: Vec<i64> = page.iter().map(|message| message.id).collect();
        if !overlaps(&self.message_ids(), &page_ids) {
            self.messages.clear();
            self.insert_messages(0, &page, true, sender);
            self.scroll_to_bottom();
        } else if self.merge_page(&page, sender) && was_at_bottom {
            self.scroll_to_bottom();
        }
        if self.has_more && self.messages.len() < MIN_LOADED {
            self.load_older(sender);
        }
    }

    /// Returns whether newer messages were added.
    pub(super) fn merge_page(&mut self, page: &[Message], sender: &ComponentSender<Self>) -> bool {
        let loaded = self.message_ids();
        let page_ids: Vec<i64> = page.iter().map(|message| message.id).collect();
        let missing = split_missing(&loaded, &page_ids);
        let pick = |ids: &[i64]| -> Vec<Message> {
            page.iter()
                .filter(|message| ids.contains(&message.id))
                .cloned()
                .collect()
        };

        // Latest position first, so the earlier ones stay valid.
        for (position, ids) in middle_runs(&loaded, &missing.middle) {
            let position = u32::try_from(position).unwrap_or_default();
            self.insert_messages(position, &pick(&ids), true, sender);
        }
        if !missing.older.is_empty() {
            self.insert_messages(0, &pick(&missing.older), true, sender);
        }
        if missing.newer.is_empty() {
            return false;
        }

        let end = self.messages.len();
        self.insert_messages(end, &pick(&missing.newer), true, sender);
        true
    }

    /// The database page may lack the target itself: then the view scrolls once it arrives.
    pub(super) fn merge_around(
        &mut self,
        chat_id: i64,
        generation: u64,
        page: Vec<Message>,
        sender: &ComponentSender<Self>,
    ) {
        if self.chat_id != Some(chat_id) || self.generation != generation {
            return;
        }

        self.is_loading = false;
        self.merge_page(&page, sender);
        self.has_newer = self.newest_id() < Some(self.last_message_id());
        if let Some(target_id) = self.pending_target {
            self.scroll_to_target(target_id);
        }
    }

    pub(super) fn message_ids(&self) -> Vec<i64> {
        (0..self.messages.len())
            .filter_map(|position| self.messages.get(position).map(|item| item.borrow().id))
            .collect()
    }

    pub(super) fn reset_history(&mut self) {
        self.messages.clear();
        self.generation += 1;
        self.shows_skeleton = false;
        self.reveals_unread = None;
        self.pending_target = None;
        self.is_loading = false;
        self.has_more = true;
        self.has_newer = false;
        self.is_at_bottom = true;
        self.unseen_count = 0;
        self.sticky_day.clear();
    }

    /// Turns ✓ into ✓✓ for outgoing messages up to the last one the peer read.
    /// Walks from the newest message and stops at the first one already marked read.
    pub(super) fn refresh_receipts(&mut self) {
        let last_read_id = self
            .chat_id
            .and_then(|id| {
                self.store
                    .borrow()
                    .chats
                    .get(&id)
                    .map(|c| c.last_read_outbox_message_id)
            })
            .unwrap_or_default();

        for position in (0..self.messages.len()).rev() {
            let Some(row) = self.row_at(position) else {
                continue;
            };

            if row.receipt == message_body::RECEIPT_READ {
                break;
            }
            if row.receipt != message_body::RECEIPT_SENT || row.id > last_read_id {
                continue;
            }

            self.set_row(
                position,
                MessageRow {
                    receipt: message_body::RECEIPT_READ,
                    ..row
                },
            );
        }
    }

    pub(super) fn load_older(&mut self, sender: &ComponentSender<Self>) {
        let Some(chat_id) = self.chat_id else {
            return;
        };
        if self.is_loading || !self.has_more {
            return;
        }

        self.begin_loading(sender);
        let from_message_id = self.messages.get(0).map_or(0, |item| item.borrow().id);
        request_history(
            sender,
            chat_id,
            from_message_id,
            0,
            false,
            |chat_id, messages| HistoryCmd::History { chat_id, messages },
        );
    }

    /// After a jump: the next page below the newest loaded message.
    pub(super) fn load_newer(&mut self, sender: &ComponentSender<Self>) {
        let Some(chat_id) = self.chat_id else {
            return;
        };
        let Some(newest_id) = self.newest_id() else {
            return;
        };
        if self.is_loading || !self.has_newer {
            return;
        }

        self.is_loading = true;
        request_history(
            sender,
            chat_id,
            newest_id,
            1 - PAGE_SIZE,
            false,
            |chat_id, messages| HistoryCmd::Newer { chat_id, messages },
        );
    }

    pub(super) fn prepend_history(
        &mut self,
        chat_id: i64,
        messages: Vec<Message>,
        sender: &ComponentSender<Self>,
    ) {
        if self.chat_id != Some(chat_id) {
            return;
        }

        self.is_loading = false;
        self.has_more = !messages.is_empty();
        let is_first_page = self.messages.is_empty();

        self.insert_messages(0, &messages, true, sender);

        if is_first_page {
            self.scroll_to_bottom();
        }
        if self.has_more && self.messages.len() < MIN_LOADED {
            self.load_older(sender);
        }
    }

    pub(super) fn append_newer(
        &mut self,
        chat_id: i64,
        messages: Vec<Message>,
        sender: &ComponentSender<Self>,
    ) {
        if self.chat_id != Some(chat_id) {
            return;
        }

        self.is_loading = false;
        let newest_id = self.newest_id().unwrap_or_default();
        let newer: Vec<Message> = messages.into_iter().filter(|m| m.id > newest_id).collect();
        if newer.is_empty() {
            self.has_newer = false;
            return;
        }

        // Messages below the viewport stay unread until the user scrolls to the bottom.
        let reaches_latest = newer.iter().any(|m| m.id >= self.last_message_id());
        self.insert_messages(self.messages.len(), &newer, reaches_latest, sender);
        self.has_newer = self.newest_id() < Some(self.last_message_id());
    }

    /// The page around a search hit replaces the history; the hit scrolls into view.
    pub(super) fn show_around(
        &mut self,
        chat_id: i64,
        generation: u64,
        target_id: i64,
        messages: Vec<Message>,
        sender: &ComponentSender<Self>,
    ) {
        if self.chat_id != Some(chat_id) || self.generation != generation {
            return;
        }

        self.show_around_page(target_id, &messages, sender);
    }

    pub(super) fn show_local_around(
        &mut self,
        chat_id: i64,
        generation: u64,
        target_id: i64,
        messages: Vec<Message>,
        sender: &ComponentSender<Self>,
    ) {
        if self.chat_id != Some(chat_id) || self.generation != generation {
            return;
        }

        if messages.is_empty() {
            self.request_around(chat_id, target_id, AroundKind::Network, sender);
            return;
        }

        self.show_around_page(target_id, &messages, sender);
        self.is_loading = true;
        self.request_around(chat_id, target_id, AroundKind::Sync, sender);
    }

    pub(super) fn show_around_page(
        &mut self,
        target_id: i64,
        messages: &[Message],
        sender: &ComponentSender<Self>,
    ) {
        self.is_loading = false;
        self.insert_messages(0, messages, false, sender);
        self.has_newer = self.newest_id() < Some(self.last_message_id());
        self.is_at_bottom = !self.has_newer;
        self.scroll_to_target(target_id);
    }

    pub(super) fn scroll_to_target(&mut self, target_id: i64) -> bool {
        let Some(position) = self.messages.find(|row| row.id == target_id) else {
            return false;
        };
        self.pending_target = None;
        // Opened at the last read message: its successor, the first unread, shows.
        let scroll_to = match self.reveals_unread.take() {
            Some(unread_count) => {
                self.unseen_count = u32::try_from(unread_count).unwrap_or_default();
                (position + 1).min(self.messages.len() - 1)
            }
            None => position,
        };
        self.messages
            .view
            .scroll_to(scroll_to, gtk::ListScrollFlags::NONE, None);
        true
    }

    /// Inserts a TDLib page (newest first) at `position` with one `items-changed`: rows are
    /// built oldest first (so replies find quotes inside the page), grouped, then spliced
    /// in. Only the two neighbours outside the page are regrouped afterwards.
    ///
    /// A page that opens below unread messages must not mark them read: the user has not
    /// scrolled to them.
    pub(super) fn insert_messages(
        &mut self,
        position: u32,
        messages: &[Message],
        marks_read: bool,
        sender: &ComponentSender<Self>,
    ) {
        let mut rows: Vec<MessageRow> = Vec::with_capacity(messages.len());
        for message in messages.iter().rev() {
            let row = self.build_row(message, sender, false, &rows);
            rows.push(row);
        }

        let previous = position.checked_sub(1).and_then(|p| self.row_at(p));
        let next = self.row_at(position);
        group_rows(&mut rows, previous.as_ref(), next.as_ref());
        let count = u32::try_from(rows.len()).unwrap_or_default();
        splice_rows(&self.messages, position, 0, rows);

        if let Some(previous) = position.checked_sub(1) {
            self.regroup(previous);
        }
        self.regroup(position + count);

        let Some(chat_id) = self.chat_id else {
            return;
        };
        if marks_read {
            mark_read(chat_id, messages.iter().map(|m| m.id).collect());
        }
    }

    /// Replaces the history with the page around `message_id`.
    pub(super) fn jump_to(&mut self, message_id: i64, sender: &ComponentSender<Self>) {
        let Some(chat_id) = self.chat_id else {
            return;
        };

        self.reset_history();
        self.begin_loading(sender);
        self.pending_target = Some(message_id);
        let kind = match HistorySource::current() {
            HistorySource::Synthetic => AroundKind::Network,
            HistorySource::Tdlib => AroundKind::Local,
        };
        self.request_around(chat_id, message_id, kind, sender);
    }

    pub(super) fn request_around(
        &self,
        chat_id: i64,
        target_id: i64,
        kind: AroundKind,
        sender: &ComponentSender<Self>,
    ) {
        let generation = self.generation;
        request_history(
            sender,
            chat_id,
            target_id,
            -PAGE_SIZE / 2,
            kind == AroundKind::Local,
            move |chat_id, messages| match kind {
                AroundKind::Local => HistoryCmd::LocalAround {
                    chat_id,
                    generation,
                    target_id,
                    messages,
                },
                AroundKind::Network => HistoryCmd::Around {
                    chat_id,
                    generation,
                    target_id,
                    messages,
                },
                AroundKind::Sync => HistoryCmd::SyncAround {
                    chat_id,
                    generation,
                    messages,
                },
            },
        );
    }

    /// The scroll-down button: after a jump it reloads the latest page.
    pub(super) fn jump_to_latest(&mut self, sender: &ComponentSender<Self>) {
        if !self.has_newer {
            self.scroll_to_bottom();
            return;
        }

        self.reset_history();
        self.load_older(sender);
    }

    /// Prefetches a screen ahead in both directions, tracks the jump button and the sticky
    /// day. Returns whether the visible state changed.
    pub(super) fn on_scroll(&mut self, sender: &ComponentSender<Self>) -> bool {
        let Some(adjustment) = self.messages.view.vadjustment() else {
            return false;
        };
        let (value, page) = (adjustment.value(), adjustment.page_size());
        if value < page {
            self.load_older(sender);
        }
        if value + 2.0 * page > adjustment.upper() {
            self.load_newer(sender);
        }

        let is_at_bottom = self.is_at_bottom();
        let sticky_day = if value > 0.0 {
            self.top_day()
        } else {
            String::new()
        };
        let has_unseen = is_at_bottom && self.unseen_count > 0;
        if is_at_bottom == self.is_at_bottom && !has_unseen && sticky_day == self.sticky_day {
            return false;
        }

        let reached_bottom = is_at_bottom && !self.is_at_bottom && !self.has_newer;
        self.is_at_bottom = is_at_bottom;
        self.sticky_day = sticky_day;
        if is_at_bottom {
            self.unseen_count = 0;
        }
        if reached_bottom {
            self.mark_unread_loaded();
        }
        true
    }

    pub(super) fn mark_unread_loaded(&self) {
        let Some(chat_id) = self.chat_id else {
            return;
        };
        let last_read_id = self
            .store
            .borrow()
            .chats
            .get(&chat_id)
            .map_or(0, |chat| chat.last_read_inbox_message_id);
        let unread: Vec<i64> = self
            .message_ids()
            .into_iter()
            .filter(|&id| id > last_read_id)
            .collect();

        if !unread.is_empty() {
            mark_read(chat_id, unread);
        }
    }

    /// Day of the row under the top edge; rows store it as their widget name.
    pub(super) fn top_day(&self) -> String {
        let view = &self.messages.view;
        let x = f64::from(view.width()) / 2.0;

        view.pick(x, 8.0, gtk::PickFlags::DEFAULT)
            .and_then(|widget| row_root(&widget, view))
            .map(|row| row.widget_name().to_string())
            .unwrap_or_default()
    }

    pub(super) fn is_at_bottom(&self) -> bool {
        let Some(adjustment) = self.messages.view.vadjustment() else {
            return true;
        };
        adjustment.value() + adjustment.page_size() >= adjustment.upper() - 48.0
    }

    pub(super) fn scroll_to_bottom(&self) {
        let count = self.messages.len();
        if count == 0 {
            return;
        }

        self.messages
            .view
            .scroll_to(count - 1, gtk::ListScrollFlags::NONE, None);
    }
}

/// Sets grouping flags inside a page, against its neighbours in the list.
pub(super) fn group_rows(
    rows: &mut [MessageRow],
    previous: Option<&MessageRow>,
    next: Option<&MessageRow>,
) {
    for index in 0..rows.len() {
        let (before, rest) = rows.split_at_mut(index);
        let Some((current, after)) = rest.split_first_mut() else {
            continue;
        };
        current.regroup(before.last().or(previous), after.first().or(next));
    }
}

/// Replaces `removed` rows at `position` with `rows` in one `items-changed`.
/// `TypedListView` has no splice; unsorted and unfiltered, its selection model wraps the
/// `gio::ListStore` of `BoxedAnyObject`s directly.
pub(super) fn splice_rows(
    list: &TypedListView<MessageRow, gtk::NoSelection>,
    position: u32,
    removed: u32,
    rows: Vec<MessageRow>,
) {
    let Some(store) = list
        .selection_model
        .model()
        .and_downcast::<gio::ListStore>()
    else {
        return;
    };
    let objects: Vec<glib::BoxedAnyObject> =
        rows.into_iter().map(glib::BoxedAnyObject::new).collect();
    store.splice(position, removed, &objects);
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum AroundKind {
    Local,
    Network,
    Sync,
}

/// Latest index first, so inserting one run doesn't shift the next. `loaded` is ascending.
/// A history that answered with no messages and has nothing more to load.
pub(super) fn answered_empty(row_count: u32, is_loading: bool, has_more: bool) -> bool {
    row_count == 0 && !is_loading && !has_more
}

pub(super) fn middle_runs(loaded: &[i64], middle: &[i64]) -> Vec<(usize, Vec<i64>)> {
    let mut runs: Vec<(usize, Vec<i64>)> = Vec::new();

    for &id in middle {
        let index = loaded.partition_point(|&loaded_id| loaded_id < id);
        match runs.iter_mut().find(|(run_index, _)| *run_index == index) {
            Some((_, ids)) => ids.push(id),
            None => runs.push((index, vec![id])),
        }
    }
    runs.sort_by_key(|(index, _)| std::cmp::Reverse(*index));
    runs
}

/// Whether a network page reaches back to the loaded rows (both ascending ids for
/// `loaded`). More messages than one page arrived while a cached chat was closed would
/// otherwise leave a hole that paging from the oldest row never fills.
pub(super) fn overlaps(loaded: &[i64], page: &[i64]) -> bool {
    let (Some(&newest_loaded), Some(&oldest_page)) = (loaded.last(), page.iter().min()) else {
        return true;
    };
    oldest_page <= newest_loaded
}

#[derive(Debug, Default, PartialEq)]
pub(super) struct Missing {
    pub(super) older: Vec<i64>,
    /// Inside the loaded range (a gap in TDLib's database).
    pub(super) middle: Vec<i64>,
    pub(super) newer: Vec<i64>,
}

/// `loaded` is ascending.
pub(super) fn split_missing(loaded: &[i64], page: &[i64]) -> Missing {
    let (first, last) = (loaded.first().copied(), loaded.last().copied());
    let mut missing = Missing::default();

    for &id in page {
        if loaded.binary_search(&id).is_ok() {
            continue;
        }
        match (first, last) {
            (Some(first), _) if id < first => missing.older.push(id),
            (_, Some(last)) if id < last => missing.middle.push(id),
            _ => missing.newer.push(id),
        }
    }
    missing
}

pub(super) fn mark_read(chat_id: i64, message_ids: Vec<i64>) {
    relm4::spawn(async move {
        let _ =
            functions::view_messages(chat_id, message_ids, None, true, tdlib::client_id()).await;
    });
}

#[cfg(test)]
mod tests {
    use super::{Missing, answered_empty, middle_runs, overlaps, split_missing};

    #[test]
    fn an_empty_history_counts_as_answered_only_when_nothing_is_pending() {
        assert!(answered_empty(0, false, false));
        assert!(!answered_empty(0, true, false));
        assert!(!answered_empty(0, false, true));
        assert!(!answered_empty(1, false, false));
    }

    #[test]
    fn a_page_entirely_newer_than_the_loaded_rows_does_not_overlap() {
        assert!(!overlaps(&[1, 2, 3], &[9, 8, 7]));
        assert!(overlaps(&[1, 2, 3], &[5, 4, 3]));
        assert!(overlaps(&[], &[9, 8]));
        assert!(overlaps(&[1, 2], &[]));
    }

    #[test]
    pub(super) fn network_page_adds_only_the_missing_messages_where_they_belong() {
        // The page is newest first, as TDLib returns it.
        let page = [9, 8, 7, 6, 5, 4, 3];

        assert_eq!(
            split_missing(&[4, 5, 7, 8], &page),
            Missing {
                older: vec![3],
                middle: vec![6],
                newer: vec![9],
            }
        );
        assert_eq!(
            split_missing(&[3, 4, 5, 6, 7, 8, 9], &page),
            Missing::default()
        );
        assert_eq!(
            split_missing(&[], &[2, 1]),
            Missing {
                newer: vec![2, 1],
                ..Missing::default()
            }
        );
    }

    #[test]
    pub(super) fn missing_messages_inside_the_range_go_in_one_run_per_gap() {
        let runs = middle_runs(&[1, 5, 9], &[8, 7, 3, 2]);

        assert_eq!(runs, vec![(2, vec![8, 7]), (1, vec![3, 2])]);
        assert!(middle_runs(&[1, 5], &[]).is_empty());
    }
}
