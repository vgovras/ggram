use super::paging::{mark_read, splice_rows};
use crate::features::chat::*;

impl ChatPage {
    pub(in crate::features::chat) fn apply(
        &mut self,
        update: Update,
        sender: &ComponentSender<Self>,
    ) {
        match update {
            Update::NewMessage(u) => self.append_message(&u.message, sender),
            Update::MessageSendSucceeded(u) => {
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
                self.pinned.emit(PinnedMsg::Deleted(u.message_ids));
            }
            Update::MessageIsPinned(u) if self.chat_id == Some(u.chat_id) => {
                self.update_row(u.message_id, |row| row.is_pinned = u.is_pinned);
                self.pinned.emit(PinnedMsg::PinChanged);
            }
            _ => {}
        }
    }

    pub(in crate::features::chat) fn append_message(
        &mut self,
        message: &Message,
        sender: &ComponentSender<Self>,
    ) {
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
    pub(in crate::features::chat) fn replace_message(
        &mut self,
        old_id: i64,
        message: &Message,
        sender: &ComponentSender<Self>,
    ) {
        let Some((position, old)) = self.find_row(old_id) else {
            return;
        };

        let row = self.build_row(message, sender, false, &[]);
        self.set_row(
            position,
            MessageRow {
                starts_day: old.starts_day,
                starts_group: old.starts_group,
                ends_group: old.ends_group,
                ..row
            },
        );
    }

    pub(in crate::features::chat) fn remove_message(&mut self, id: i64) {
        let Some(position) = self.messages.find(|row| row.id == id) else {
            return;
        };

        self.messages.remove(position);
        if let Some(previous) = position.checked_sub(1) {
            self.regroup(previous);
        }
        self.regroup(position);
    }

    pub(in crate::features::chat) fn set_reply(&mut self, message_id: i64, replied: &Message) {
        let reply = Reply {
            author: self.store.borrow().message_author(replied),
            text: message_body::snippet(&message_body::message_text(&replied.content)),
        };
        self.update_row(message_id, |row| row.reply = Some(reply));
    }

    /// `pending` holds rows of a page that are built but not inserted yet.
    pub(in crate::features::chat) fn build_row(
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
        };
        row.set_content(&message.content);
        row
    }

    /// The quoted message from the loaded rows, or a placeholder while TDLib fetches it.
    pub(in crate::features::chat) fn find_reply(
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
                Ok(enums::Message::Message(replied)) => ChatPageCmd::ReplyLoaded {
                    message_id,
                    replied: Box::new(replied),
                },
                Err(_) => ChatPageCmd::Done,
            }
        });
        Reply {
            author: String::new(),
            text: "…".into(),
        }
    }

    pub(in crate::features::chat) fn row_at(&self, position: u32) -> Option<MessageRow> {
        self.messages
            .get(position)
            .map(|item| item.borrow().clone())
    }

    pub(in crate::features::chat) fn find_row(&self, id: i64) -> Option<(u32, MessageRow)> {
        let position = self.messages.find(|row| row.id == id)?;
        Some((position, self.row_at(position)?))
    }

    pub(in crate::features::chat) fn newest_id(&self) -> Option<i64> {
        let last = self.messages.len().checked_sub(1)?;
        self.row_at(last).map(|row| row.id)
    }

    pub(in crate::features::chat) fn last_message_id(&self) -> i64 {
        let store = self.store.borrow();
        self.chat_id
            .and_then(|id| store.chats.get(&id))
            .and_then(|chat| chat.last_message.as_ref())
            .map_or(0, |message| message.id)
    }

    pub(in crate::features::chat) fn update_row(
        &mut self,
        id: i64,
        change: impl FnOnce(&mut MessageRow),
    ) {
        let Some((position, mut row)) = self.find_row(id) else {
            return;
        };

        change(&mut row);
        self.set_row(position, row);
    }

    /// Rows are immutable once bound: remove and insert to show a change.
    pub(in crate::features::chat) fn set_row(&mut self, position: u32, row: MessageRow) {
        splice_rows(&self.messages, position, 1, vec![row]);
    }

    /// Recomputes the day separator and grouping flags from both neighbours.
    pub(in crate::features::chat) fn regroup(&mut self, position: u32) {
        let Some(mut row) = self.row_at(position) else {
            return;
        };
        let previous = position.checked_sub(1).and_then(|p| self.row_at(p));
        let next = self.row_at(position + 1);

        if row.regroup(previous.as_ref(), next.as_ref()) {
            self.set_row(position, row);
        }
    }
}
