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

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{TYPING_REPEAT, TypingAction, typing_action};

    #[test]
    fn typing_repeats_every_few_seconds_and_cancels_when_empty() {
        let start = Instant::now();
        let soon = start + Duration::from_secs(1);
        let later = start + TYPING_REPEAT;

        assert_eq!(typing_action(None, start, false, false), TypingAction::Send);
        assert_eq!(
            typing_action(Some(start), soon, false, false),
            TypingAction::Skip
        );
        assert_eq!(
            typing_action(Some(start), later, false, false),
            TypingAction::Send
        );
        assert_eq!(
            typing_action(Some(start), soon, true, false),
            TypingAction::Cancel
        );
        assert_eq!(typing_action(None, soon, true, false), TypingAction::Skip);
    }

    #[test]
    fn editing_is_never_typing() {
        let now = Instant::now();

        assert_eq!(typing_action(None, now, false, true), TypingAction::Skip);
        assert_eq!(
            typing_action(Some(now), now, true, true),
            TypingAction::Skip
        );
    }
}
