#[derive(Clone, Debug, PartialEq)]
pub struct ComposeTarget {
    pub message_id: i64,
    pub title: String,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum ComposerState {
    #[default]
    Idle,
    Reply(ComposeTarget),
    Edit(ComposeTarget),
}

pub enum Event {
    Reply(ComposeTarget),
    Edit(ComposeTarget),
    Cancel,
    Sent,
    ReplyLoaded(ComposeTarget),
    ReplyGone(i64),
}

impl ComposerState {
    pub fn target(&self) -> Option<&ComposeTarget> {
        match self {
            Self::Idle => None,
            Self::Reply(target) | Self::Edit(target) => Some(target),
        }
    }

    pub fn is_editing(&self) -> bool {
        matches!(self, Self::Edit(_))
    }

    pub fn reply_id(&self) -> Option<i64> {
        match self {
            Self::Reply(target) => Some(target.message_id),
            _ => None,
        }
    }

    pub fn is_editing_message(&self, message_id: i64) -> bool {
        matches!(self, Self::Edit(target) if target.message_id == message_id)
    }

    pub fn next(self, event: Event) -> Self {
        match (self, event) {
            (_, Event::Reply(target)) => Self::Reply(target),
            (_, Event::Edit(target)) => Self::Edit(target),
            (_, Event::Cancel | Event::Sent) => Self::Idle,
            (Self::Reply(waiting), Event::ReplyLoaded(loaded))
                if waiting.message_id == loaded.message_id =>
            {
                Self::Reply(loaded)
            }
            (Self::Reply(waiting), Event::ReplyGone(message_id))
                if waiting.message_id == message_id =>
            {
                Self::Idle
            }
            (state, Event::ReplyLoaded(_) | Event::ReplyGone(_)) => state,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(message_id: i64, title: &str) -> ComposeTarget {
        ComposeTarget {
            message_id,
            title: title.into(),
            text: String::new(),
        }
    }

    #[test]
    fn starting_a_reply_or_edit_replaces_any_state() {
        let edit = ComposerState::Edit(target(1, "Edit Message"));

        assert_eq!(
            edit.clone().next(Event::Reply(target(2, "Reply to Anna"))),
            ComposerState::Reply(target(2, "Reply to Anna"))
        );
        assert_eq!(
            ComposerState::Idle.next(Event::Edit(target(3, "Edit Message"))),
            ComposerState::Edit(target(3, "Edit Message"))
        );
        assert!(edit.is_editing());
    }

    #[test]
    fn cancel_and_sent_go_back_to_idle() {
        let reply = ComposerState::Reply(target(1, "Reply"));

        assert_eq!(reply.clone().next(Event::Cancel), ComposerState::Idle);
        assert_eq!(reply.next(Event::Sent), ComposerState::Idle);
    }

    #[test]
    fn a_loaded_reply_fills_only_the_reply_it_waits_for() {
        let waiting = ComposerState::Reply(target(5, "Reply"));

        assert_eq!(
            waiting
                .clone()
                .next(Event::ReplyLoaded(target(5, "Reply to Anna"))),
            ComposerState::Reply(target(5, "Reply to Anna"))
        );
        assert_eq!(
            waiting
                .clone()
                .next(Event::ReplyLoaded(target(6, "Reply to Bob"))),
            waiting
        );
        assert_eq!(
            ComposerState::Edit(target(5, "Edit")).next(Event::ReplyLoaded(target(5, "x"))),
            ComposerState::Edit(target(5, "Edit"))
        );
    }

    #[test]
    fn a_missing_replied_message_drops_only_its_own_reply() {
        let waiting = ComposerState::Reply(target(5, "Reply"));

        assert_eq!(
            waiting.clone().next(Event::ReplyGone(5)),
            ComposerState::Idle
        );
        assert_eq!(waiting.clone().next(Event::ReplyGone(9)), waiting);
    }
}
