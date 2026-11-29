use std::time::{Duration, Instant};

use tdlib_rs::enums::ChatAction;
use tdlib_rs::functions;

use crate::libs::tdlib;

/// TDLib expects a repeated "typing" action while the user keeps typing.
const TYPING_REPEAT: Duration = Duration::from_secs(5);

#[derive(Debug, PartialEq)]
enum TypingAction {
    Send,
    Cancel,
    Skip,
}

#[derive(Default)]
pub struct Typing {
    last_sent: Option<Instant>,
}

impl Typing {
    pub fn on_text_changed(&mut self, chat_id: i64, is_empty: bool, is_editing: bool) {
        let now = Instant::now();

        match typing_action(self.last_sent, now, is_empty, is_editing) {
            TypingAction::Send => {
                self.last_sent = Some(now);
                send(chat_id, Some(ChatAction::Typing));
            }
            TypingAction::Cancel => self.cancel(chat_id),
            TypingAction::Skip => {}
        }
    }

    pub fn cancel(&mut self, chat_id: i64) {
        if self.last_sent.take().is_some() {
            send(chat_id, None);
        }
    }
}

fn typing_action(
    last: Option<Instant>,
    now: Instant,
    is_empty: bool,
    is_editing: bool,
) -> TypingAction {
    if is_editing {
        return TypingAction::Skip;
    }

    match (is_empty, last) {
        (true, Some(_)) => TypingAction::Cancel,
        (true, None) => TypingAction::Skip,
        (false, Some(last)) if now.duration_since(last) < TYPING_REPEAT => TypingAction::Skip,
        (false, _) => TypingAction::Send,
    }
}

fn send(chat_id: i64, action: Option<ChatAction>) {
    relm4::spawn(async move {
        let _ = functions::send_chat_action(chat_id, None, action, tdlib::client_id()).await;
    });
}
