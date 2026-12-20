use gettextrs::gettext;
use relm4::ComponentSender;
use relm4::adw::prelude::*;
use relm4::gtk::{gio, glib};
use tdlib_rs::types::Message;

use super::{App, AppMsg};
use crate::modules::message_body;
use crate::modules::preferences;
use crate::modules::store;

impl App {
    /// One per chat: its id replaces the previous notification.
    pub(super) fn notify(&self, message: &Message) {
        if !preferences::load().show_notifications {
            return;
        }

        let store = self.store.borrow();
        let Some(chat) = store.chats.get(&message.chat_id) else {
            return;
        };
        let is_muted = store::is_muted(chat);

        if message.is_outgoing || is_muted || store::main_list_order(chat) == 0 {
            return;
        }

        let body = if !preferences::load().show_preview {
            gettext("New message")
        } else {
            let text = message_body::message_text(&message.content);
            let body = if store::is_group(chat) {
                format!("{}: {text}", store.sender_name(&message.sender_id))
            } else {
                text
            };
            glib::markup_escape_text(&body).to_string()
        };
        let notification = gio::Notification::new(&store.display_title(chat));
        notification.set_body(Some(&body));
        notification
            .set_default_action_and_target_value("app.open-chat", Some(&chat.id.to_variant()));
        relm4::main_application().send_notification(Some(&chat.id.to_string()), &notification);
    }
}

pub(super) fn add_notification_action(sender: &ComponentSender<App>) {
    let action = gio::SimpleAction::new("open-chat", Some(glib::VariantTy::INT64));
    let input = sender.input_sender().clone();
    action.connect_activate(move |_, chat_id| {
        let Some(chat_id) = chat_id.and_then(|v| v.get::<i64>()) else {
            return;
        };
        input.emit(AppMsg::ShowChat(chat_id));
    });
    relm4::main_application().add_action(&action);
}
