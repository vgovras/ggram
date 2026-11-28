use crate::features::chat::*;

use super::paging::PAGE_SIZE;

/// Where history pages come from: TDLib, or the bench's synthetic chats, which have no
/// local database phase.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::features::chat) enum HistorySource {
    Tdlib,
    Synthetic,
}

impl HistorySource {
    pub(in crate::features::chat) fn current() -> Self {
        if bench::is_enabled() {
            HistorySource::Synthetic
        } else {
            HistorySource::Tdlib
        }
    }
}

/// `get_chat_history` page from `from_message_id`; a negative `offset` reaches newer messages.
pub(in crate::features::chat) fn request_history(
    sender: &ComponentSender<ChatPage>,
    chat_id: i64,
    from_message_id: i64,
    offset: i32,
    only_local: bool,
    into_cmd: impl FnOnce(i64, Vec<Message>) -> ChatPageCmd + Send + 'static,
) {
    if HistorySource::current() == HistorySource::Synthetic {
        let page = bench::history_page(chat_id, from_message_id, offset, PAGE_SIZE);
        sender.spawn_oneshot_command(move || {
            bench::simulate_history_latency();
            into_cmd(chat_id, page)
        });
        return;
    }

    sender.oneshot_command(async move {
        let result = functions::get_chat_history(
            chat_id,
            from_message_id,
            offset,
            PAGE_SIZE,
            only_local,
            tdlib::client_id(),
        )
        .await;
        match result {
            Ok(Messages::Messages(page)) => {
                into_cmd(chat_id, page.messages.into_iter().flatten().collect())
            }
            Err(error) => ChatPageCmd::Failed(error.message),
        }
    });
}
