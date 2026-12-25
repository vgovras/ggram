use super::paging::{mark_read, splice_rows};
use super::*;

impl MessageHistory {
    pub(super) fn apply(&mut self, update: Update, sender: &ComponentSender<Self>) {
        self.apply_to_cache(&update);
        match update {
            Update::NewMessage(u) => self.append_message(&u.message, sender),
            Update::MessageSendSucceeded(u) => {
                self.replace_message(u.old_message_id, &u.message, sender)
            }
            Update::MessageSendFailed(u) if self.chat_id == Some(u.message.chat_id) => {
                self.replace_message(u.old_message_id, &u.message, sender)
            }
            Update::MessageContent(u) if self.chat_id == Some(u.chat_id) => {
                self.update_row(u.message_id, |row| row.set_content(&u.new_content));
            }
            Update::MessageEdited(u) if self.chat_id == Some(u.chat_id) => {
                self.update_row(u.message_id, |row| row.is_edited = true);
            }
            Update::DeleteMessages(u) if u.is_permanent && self.chat_id == Some(u.chat_id) => {
                u.message_ids.iter().for_each(|&id| self.remove_message(id));
                let _ = sender.output(HistoryOutput::PinnedDeleted(u.message_ids));
            }
            Update::MessageIsPinned(u) if self.chat_id == Some(u.chat_id) => {
                self.update_row(u.message_id, |row| row.is_pinned = u.is_pinned);
                let _ = sender.output(HistoryOutput::PinChanged);
            }
            Update::MessageInteractionInfo(u) if self.chat_id == Some(u.chat_id) => {
                let reactions = reactions::from_info(u.interaction_info.as_ref());
                // Channels report every new view this way: no reason to rebuild the row.
                let is_changed = self
                    .find_row(u.message_id)
                    .is_some_and(|(_, row)| row.reactions != reactions);
                if is_changed {
                    self.update_row(u.message_id, |row| row.reactions = reactions);
                }
            }
            _ => {}
        }
    }

    pub(super) fn append_message(&mut self, message: &Message, sender: &ComponentSender<Self>) {
        if self.chat_id != Some(message.chat_id) {
            return;
        }
        // The loaded page ends before the newest messages: appending would leave a gap.
        if self.has_newer {
            self.unseen_count += 1;
            return;
        }

        let should_scroll = message.is_outgoing || self.is_at_bottom();
        let row = self.build_row(message, sender, true, &[]);
        let position = self.messages.len();
        self.messages.insert(position, row);
        self.regroup(position.saturating_sub(1));
        self.regroup(position);
        mark_read(message.chat_id, vec![message.id]);

        if should_scroll {
            self.scroll_to_bottom();
            return;
        }
        self.unseen_count += 1;
    }

    /// A sent message gets its server id; it keeps its place and grouping.
    pub(super) fn replace_message(
        &mut self,
        old_id: i64,
        message: &Message,
        sender: &ComponentSender<Self>,
    ) {
        let Some((position, old)) = self.find_row(old_id) else {
            return;
        };

        let is_selected = self.selection.as_mut().is_some_and(|picked| {
            let was_picked = picked.remove(&old_id);
            if was_picked {
                picked.insert(message.id);
            }
            was_picked
        });
        let row = self.build_row(message, sender, false, &[]);
        self.set_row(
            position,
            MessageRow {
                starts_day: old.starts_day,
                starts_group: old.starts_group,
                ends_group: old.ends_group,
                is_selected,
                ..row
            },
        );
    }

    pub(super) fn remove_message(&mut self, id: i64) {
        if let Some(picked) = self.selection.as_mut() {
            picked.remove(&id);
        }
        let Some(position) = self.messages.find(|row| row.id == id) else {
            return;
        };

        self.messages.remove(position);
        if let Some(previous) = position.checked_sub(1) {
            self.regroup(previous);
        }
        self.regroup(position);
    }

    /// The message leaves the list now; TDLib deletes it when the Undo toast ends.
    pub(super) fn hide_for_delete(&mut self, message_id: i64, sender: &ComponentSender<Self>) {
        let Some(chat_id) = self.chat_id else {
            return;
        };
        let Some((_, row)) = self.find_row(message_id) else {
            return;
        };

        self.finish_delete(sender);
        self.remove_message(message_id);
        let row = MessageRow {
            is_selected: false,
            ..row
        };
        self.pending_delete = Some(PendingDelete { chat_id, row });
        let _ = sender.output(HistoryOutput::DeletePending(message_id));
    }

    pub(super) fn undo_delete(&mut self, message_id: i64) {
        if !self.is_pending(message_id) {
            return;
        }
        let Some(PendingDelete { row, .. }) = self.pending_delete.take() else {
            return;
        };

        let position = self
            .messages
            .find(|other| other.id > row.id)
            .unwrap_or(self.messages.len());
        splice_rows(&self.messages, position, 0, vec![row]);
        if let Some(previous) = position.checked_sub(1) {
            self.regroup(previous);
        }
        self.regroup(position);
        self.regroup(position + 1);
    }

    /// A toast that ended without Undo. Toasts of earlier deletions were finished already.
    pub(super) fn finish_delete_of(&mut self, message_id: i64, sender: &ComponentSender<Self>) {
        if self.is_pending(message_id) {
            self.finish_delete(sender);
        }
    }

    pub(super) fn finish_delete(&mut self, sender: &ComponentSender<Self>) {
        let Some(PendingDelete { chat_id, row }) = self.pending_delete.take() else {
            return;
        };

        run(sender, async move {
            functions::delete_messages(chat_id, vec![row.id], true, tdlib::client_id()).await
        });
    }

    fn is_pending(&self, message_id: i64) -> bool {
        self.pending_delete
            .as_ref()
            .is_some_and(|pending| pending.row.id == message_id)
    }

    pub(super) fn set_reply(&mut self, chat_id: i64, message_id: i64, replied: &Message) {
        if self.chat_id != Some(chat_id) {
            return;
        }
        let reply = Reply {
            author: self.store.borrow().message_author(replied),
            text: message_body::snippet(&message_body::message_text(&replied.content)),
        };
        self.update_row(message_id, |row| row.reply = Some(reply));
    }

    /// `pending` holds rows of a page that are built but not inserted yet.
    pub(super) fn build_row(
        &self,
        message: &Message,
        sender: &ComponentSender<Self>,
        is_new: bool,
        pending: &[MessageRow],
    ) -> MessageRow {
        let store = self.store.borrow();
        let chat = store.chats.get(&message.chat_id);
        let reply = match &message.reply_to {
            Some(MessageReplyTo::Message(r)) => {
                Some(self.find_reply(message, r.message_id, sender, pending))
            }
            _ => None,
        };
        let shows_author = chat.is_some_and(store::is_group) && !message.is_outgoing;
        let photo = shows_author
            .then(|| store.sender_photo(&message.sender_id).cloned())
            .flatten();

        let mut row = MessageRow {
            id: message.id,
            is_outgoing: message.is_outgoing,
            sender_key: message_body::sender_key(&message.sender_id),
            sender: message.sender_id.clone(),
            author: store.message_author(message),
            shows_author,
            reply,
            forwarded_from: message
                .forward_info
                .as_ref()
                .map(|info| message_body::snippet(&store.origin_name(&info.origin))),
            markup: String::new(),
            plain: String::new(),
            summary: String::new(),
            media: None,
            formatted: None,
            date_unix: message.date,
            day: format::format_day(message.date),
            time: format::format_time(message.date),
            is_edited: message.edit_date > 0,
            is_pinned: message.is_pinned,
            can_pin: chat.is_some_and(|chat| store.can_pin(chat)),
            can_forward: chat.is_some_and(|chat| !chat.has_protected_content),
            receipt: chat.map_or("", |chat| message_body::receipt(chat, message)),
            starts_day: true,
            starts_group: true,
            ends_group: true,
            photo,
            accent: store.sender_accent(&message.sender_id),
            is_new,
            reactions: reactions::from_info(message.interaction_info.as_ref()),
            can_react: chat.is_some_and(reactions::allowed_in),
            chat_id: message.chat_id,
            is_selected: false,
        };
        row.set_content(&message.content);
        row
    }

    /// The quoted message from the loaded rows, or a placeholder while TDLib fetches it.
    pub(super) fn find_reply(
        &self,
        message: &Message,
        replied_id: i64,
        sender: &ComponentSender<Self>,
        pending: &[MessageRow],
    ) -> Reply {
        let loaded = pending
            .iter()
            .find(|row| row.id == replied_id)
            .cloned()
            .or_else(|| self.find_row(replied_id).map(|(_, row)| row));
        if let Some(row) = loaded {
            return Reply {
                author: row.author,
                text: message_body::snippet(&row.summary),
            };
        }

        let (chat_id, message_id) = (message.chat_id, message.id);
        sender.oneshot_command(async move {
            match functions::get_replied_message(chat_id, message_id, tdlib::client_id()).await {
                Ok(enums::Message::Message(replied)) => HistoryCmd::ReplyLoaded {
                    chat_id,
                    message_id,
                    replied: Box::new(replied),
                },
                Err(_) => HistoryCmd::Done,
            }
        });
        Reply {
            author: String::new(),
            text: gettext("Message"),
        }
    }

    pub(super) fn row_at(&self, position: u32) -> Option<MessageRow> {
        self.messages
            .get(position)
            .map(|item| item.borrow().clone())
    }

    pub(super) fn find_row(&self, id: i64) -> Option<(u32, MessageRow)> {
        let position = self.messages.find(|row| row.id == id)?;
        Some((position, self.row_at(position)?))
    }

    pub(super) fn newest_id(&self) -> Option<i64> {
        let last = self.messages.len().checked_sub(1)?;
        self.row_at(last).map(|row| row.id)
    }

    pub(super) fn last_message_id(&self) -> i64 {
        let store = self.store.borrow();
        self.chat_id
            .and_then(|id| store.chats.get(&id))
            .and_then(|chat| chat.last_message.as_ref())
            .map_or(0, |message| message.id)
    }

    pub(super) fn update_row(&mut self, id: i64, change: impl FnOnce(&mut MessageRow)) {
        let Some((position, mut row)) = self.find_row(id) else {
            return;
        };

        change(&mut row);
        self.set_row(position, row);
    }

    /// Rows are immutable once bound: remove and insert to show a change.
    pub(super) fn set_row(&mut self, position: u32, row: MessageRow) {
        splice_rows(&self.messages, position, 1, vec![row]);
    }

    /// Recomputes the day separator and grouping flags from both neighbours.
    pub(super) fn regroup(&mut self, position: u32) {
        let Some(mut row) = self.row_at(position) else {
            return;
        };
        let previous = position.checked_sub(1).and_then(|p| self.row_at(p));
        let next = self.row_at(position + 1);

        if row.regroup(previous.as_ref(), next.as_ref()) {
            self.set_row(position, row);
        }
    }

    /// Names, photos and colors of cached rows as the store has them now: users and chats
    /// change while the chat is closed.
    pub(super) fn refresh_senders(&self, rows: &mut [MessageRow]) {
        let store = self.store.borrow();
        for row in rows {
            if !row.is_outgoing {
                row.author = store.sender_name(&row.sender);
            }
            if row.shows_author {
                row.photo = store.sender_photo(&row.sender).cloned();
            }
            row.accent = store.sender_accent(&row.sender);
        }
    }

    /// Keeps a closed chat's cached rows current. New messages are left to the network
    /// page that runs when the chat opens again.
    fn apply_to_cache(&mut self, update: &Update) {
        let Some(chat_id) = chat_of(update) else {
            return;
        };
        if self.chat_id == Some(chat_id) {
            return;
        }
        let Some(rows) = self.cache.rows_mut(chat_id) else {
            return;
        };

        match update {
            Update::MessageContent(u) => {
                if let Some(row) = rows.iter_mut().find(|row| row.id == u.message_id) {
                    row.set_content(&u.new_content);
                }
            }
            Update::MessageEdited(u) => {
                if let Some(row) = rows.iter_mut().find(|row| row.id == u.message_id) {
                    row.is_edited = true;
                }
            }
            Update::MessageIsPinned(u) => {
                if let Some(row) = rows.iter_mut().find(|row| row.id == u.message_id) {
                    row.is_pinned = u.is_pinned;
                }
            }
            Update::MessageInteractionInfo(u) => {
                if let Some(row) = rows.iter_mut().find(|row| row.id == u.message_id) {
                    row.reactions = reactions::from_info(u.interaction_info.as_ref());
                }
            }
            Update::DeleteMessages(u) => rows.retain(|row| !u.message_ids.contains(&row.id)),
            // The sent message comes back with the network page under its new id.
            Update::MessageSendSucceeded(u) => rows.retain(|row| row.id != u.old_message_id),
            Update::MessageSendFailed(u) => {
                if let Some(row) = rows.iter_mut().find(|row| row.id == u.old_message_id) {
                    row.id = u.message.id;
                    row.receipt = message_body::RECEIPT_FAILED;
                }
            }
            _ => {}
        }
    }
}

/// The chat of an update that changes messages already shown.
fn chat_of(update: &Update) -> Option<i64> {
    match update {
        Update::MessageContent(u) => Some(u.chat_id),
        Update::MessageEdited(u) => Some(u.chat_id),
        Update::MessageIsPinned(u) => Some(u.chat_id),
        Update::MessageInteractionInfo(u) => Some(u.chat_id),
        Update::DeleteMessages(u) if u.is_permanent => Some(u.chat_id),
        Update::MessageSendSucceeded(u) => Some(u.message.chat_id),
        Update::MessageSendFailed(u) => Some(u.message.chat_id),
        _ => None,
    }
}
