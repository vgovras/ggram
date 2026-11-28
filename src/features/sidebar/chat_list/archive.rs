use relm4::ComponentSender;
use tdlib_rs::enums::ChatList as TdChatList;

use super::ChatList;

impl ChatList {
    /// Switches between the main list and the archive: the rows are rebuilt from the store
    /// (once, at idle) and the archive's first page is requested.
    pub(super) fn show_archive(&mut self, is_shown: bool, sender: &ComponentSender<Self>) {
        *self.shown.borrow_mut() = if is_shown {
            TdChatList::Archive
        } else {
            TdChatList::Main
        };
        self.list.clear();
        self.has_all_chats = false;
        self.is_loading_chats = false;

        let chat_ids: Vec<i64> = self.store.borrow().chats.keys().copied().collect();
        for chat_id in chat_ids {
            self.mark_dirty(chat_id, sender);
        }
        if is_shown {
            self.request_chats(sender);
        }
    }
}
