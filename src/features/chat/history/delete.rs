use tdlib_rs::types::MessageProperties;

use super::*;

/// What TDLib allows for all the messages at once.
#[derive(Debug)]
pub struct DeleteChoice {
    message_ids: Vec<i64>,
    /// From selection mode, which deletes without Undo.
    is_selection: bool,
    for_self: bool,
    for_everyone: bool,
}

impl MessageHistory {
    pub(super) fn ask_delete(
        &self,
        message_ids: Vec<i64>,
        is_selection: bool,
        sender: &ComponentSender<Self>,
    ) {
        let Some(chat_id) = self.chat_id else {
            return;
        };

        sender.oneshot_command(async move {
            let (mut for_self, mut for_everyone) = (true, true);
            for &message_id in &message_ids {
                match properties(chat_id, message_id).await {
                    Ok(properties) => {
                        for_self &= properties.can_be_deleted_only_for_self;
                        for_everyone &= properties.can_be_deleted_for_all_users;
                    }
                    Err(error) => return HistoryCmd::Notice(error.message),
                }
            }
            if !for_self && !for_everyone {
                return HistoryCmd::Notice(gettext("You can't delete this here"));
            }
            HistoryCmd::DeleteChoice(DeleteChoice {
                message_ids,
                is_selection,
                for_self,
                for_everyone,
            })
        });
    }
}

async fn properties(
    chat_id: i64,
    message_id: i64,
) -> Result<MessageProperties, tdlib_rs::types::Error> {
    functions::get_message_properties(chat_id, message_id, tdlib::client_id())
        .await
        .map(|enums::MessageProperties::MessageProperties(properties)| properties)
}

pub(super) fn present(
    root: &gtk::Overlay,
    choice: DeleteChoice,
    sender: &ComponentSender<MessageHistory>,
) {
    let count = choice.message_ids.len();
    let heading = if choice.is_selection {
        ngettext(
            "Delete {count} message?",
            "Delete {count} messages?",
            count as u32,
        )
        .replace("{count}", &count.to_string())
    } else {
        gettext("Delete Message?")
    };
    let body = match (choice.for_self, choice.for_everyone) {
        (true, true) => gettext("Delete only your copy, or remove it for everyone in this chat"),
        (true, false) => gettext("Only your copy will be deleted"),
        _ => gettext("This removes it for everyone in this chat"),
    };

    let dialog = adw::AlertDialog::new(Some(&heading), Some(&body));
    dialog.add_response("cancel", &gettext("_Cancel"));
    if choice.for_self {
        dialog.add_response("self", &gettext("Delete for _Me"));
        dialog.set_response_appearance("self", adw::ResponseAppearance::Destructive);
    }
    if choice.for_everyone {
        dialog.add_response("everyone", &gettext("Delete for _Everyone"));
        dialog.set_response_appearance("everyone", adw::ResponseAppearance::Destructive);
    }
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");

    let sender = sender.clone();
    dialog.connect_response(None, move |_, response| {
        let for_everyone = match response {
            "self" => false,
            "everyone" => true,
            _ => return,
        };
        if choice.is_selection {
            sender.input(HistoryMsg::ConfirmDeleteSelected { for_everyone });
        } else if let Some(&message_id) = choice.message_ids.first() {
            sender.input(HistoryMsg::ConfirmDelete {
                message_id,
                for_everyone,
            });
        }
    });
    dialog.present(Some(root));
}
