use gettextrs::gettext;
use relm4::adw::prelude::*;
use relm4::{ComponentController, ComponentSender, adw};
use tdlib_rs::enums::{ConnectionState, Update};

use super::App;
use crate::features::chat::ChatPageMsg;
use crate::features::media;
use crate::features::settings::SettingsMsg;
use crate::features::sidebar::SidebarMsg;

impl App {
    pub(super) fn route(
        &mut self,
        update: Update,
        window: &adw::ApplicationWindow,
        sender: &ComponentSender<Self>,
    ) {
        match update {
            Update::AuthorizationState(u) => {
                self.set_authorization_state(u.authorization_state, window, sender)
            }
            Update::ConnectionState(u) => self
                .sidebar
                .emit(SidebarMsg::Connection(connection_text(&u.state))),
            Update::NewMessage(ref u) => {
                if !window.is_active() {
                    self.notify(&u.message);
                }
                self.chat_page.emit(ChatPageMsg::Td(Box::new(update)));
            }
            Update::File(u) => media::downloads::file_updated(u.file),
            Update::ChatFolders(_) | Update::UnreadChatCount(_) => {
                self.store.borrow_mut().apply(update);
                self.sidebar.emit(SidebarMsg::FoldersChanged);
                self.settings.emit(SettingsMsg::FoldersChanged);
            }
            Update::MessageSendSucceeded(_)
            | Update::MessageSendFailed(_)
            | Update::MessageIsPinned(_)
            | Update::MessageInteractionInfo(_)
            | Update::MessageContent(_)
            | Update::MessageEdited(_)
            | Update::DeleteMessages(_) => {
                self.chat_page.emit(ChatPageMsg::Td(Box::new(update)));
            }
            _ => {
                let Some(chat_id) = self.store.borrow_mut().apply(update) else {
                    return;
                };
                self.sidebar.emit(SidebarMsg::Changed(chat_id));
                self.chat_page.emit(ChatPageMsg::ChatChanged(chat_id));
            }
        }
    }
}

fn connection_text(state: &ConnectionState) -> Option<String> {
    match state {
        ConnectionState::WaitingForNetwork => Some(gettext("Waiting for network…")),
        ConnectionState::ConnectingToProxy => Some(gettext("Connecting to proxy…")),
        ConnectionState::Connecting => Some(gettext("Connecting…")),
        ConnectionState::Updating => Some(gettext("Updating…")),
        ConnectionState::Ready => None,
    }
}
