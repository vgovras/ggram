use relm4::ComponentSender;
use tdlib_rs::enums::ChatList as TdChatList;

use super::ChatList;

impl ChatList {
    /// Shows the main list, a folder or the archive: the rows are rebuilt from the store
    /// (once, at idle) and the first page is requested for every list but the main one.
    pub(super) fn show_list(&mut self, list: TdChatList, sender: &ComponentSender<Self>) {
        *self.shown.borrow_mut() = list;
        self.list.clear();
        self.has_all_chats = false;
        self.is_loading_chats = false;

        let chat_ids: Vec<i64> = self.store.borrow().chats.keys().copied().collect();
        for chat_id in chat_ids {
            self.mark_dirty(chat_id, sender);
        }
        if !matches!(self.shown_list(), TdChatList::Main) {
            self.request_chats(sender);
        }
    }
}
