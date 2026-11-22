use relm4::adw::prelude::*;
use relm4::{ComponentController, adw};

use super::{App, last_chat};
use crate::chat_view::ChatViewMsg;
use crate::features::media;
use crate::features::sidebar::SidebarMsg;
use crate::modules::avatars;
use crate::td;

impl App {
    pub(super) fn reset_session(&mut self, window: &adw::ApplicationWindow) {
        self.is_ready = false;
        *self.store.borrow_mut() = td::Store::default();
        avatars::clear();
        media::clear();
        last_chat::forget();
        self.chat_view.emit(ChatViewMsg::Close);
        self.sidebar.emit(SidebarMsg::Clear);
        window.change_action_state("archived", &false.to_variant());
        td::create_client();
    }
}
