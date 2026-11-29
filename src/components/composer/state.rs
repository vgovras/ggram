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
