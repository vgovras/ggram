use relm4::adw::prelude::*;
use relm4::{ComponentController, adw};

use super::{App, last_chat};
use crate::components::avatar;
use crate::features::chat::ChatPageMsg;
use crate::features::media;
use crate::features::sidebar::SidebarMsg;
use crate::libs::tdlib;
use crate::modules::store;

impl App {
    pub(super) fn reset_session(&mut self, window: &adw::ApplicationWindow) {
        self.is_ready = false;
        self.open_chat = None;
        *self.store.borrow_mut() = store::Store::default();
        avatar::clear();
        media::clear();
        last_chat::forget();
        self.chat_page.emit(ChatPageMsg::Reset);
        self.sidebar.emit(SidebarMsg::Clear);
        window.change_action_state("archived", &false.to_variant());
        tdlib::create_client();
    }
}
