use tdlib_rs::enums::{self, InputMessageContent, InputMessageReplyTo};
use tdlib_rs::functions;
use tdlib_rs::types::{
    DraftMessage, Error, FormattedText, InputMessageReplyToMessage, InputMessageText,
};

use crate::libs::tdlib;

pub enum DraftChange {
    Clear,
    Set { text: String, reply_to: Option<i64> },
}

#[derive(Debug, Default, PartialEq)]
pub enum DraftState {
    #[default]
    None,
    /// A formatted draft is still being turned into Markdown: the composer is empty only
    /// because the answer hasn't arrived, so it must not clear the stored draft.
    Pending,
    /// Storing it again would give it a new date and move the chat up the list.
    Restored { text: String, reply_to: Option<i64> },
}

/// What leaving the chat does to its stored draft. Edit mode is never a draft.
pub fn draft_change(
    draft: &DraftState,
    is_editing: bool,
    text: String,
    reply_to: Option<i64>,
    has_stored_draft: bool,
) -> Option<DraftChange> {
    if is_editing || *draft == DraftState::Pending {
        return None;
    }
    if text.is_empty() {
        return has_stored_draft.then_some(DraftChange::Clear);
    }

    let current = DraftState::Restored { text, reply_to };
    if *draft == current {
        return None;
    }
    let DraftState::Restored { text, reply_to } = current else {
        return None;
    };
    Some(DraftChange::Set { text, reply_to })
}

/// A stored draft's text and the message it replies to.
pub struct Restore {
    pub text: FormattedText,
    pub reply_to: Option<i64>,
}

pub fn restore_of(draft: DraftMessage) -> Option<Restore> {
    let DraftMessage {
        reply_to,
        input_message_text: InputMessageContent::InputMessageText(content),
        ..
    } = draft
    else {
        return None;
    };

    let reply_to = match reply_to {
        Some(InputMessageReplyTo::Message(reply)) => Some(reply.message_id),
        _ => None,
    };
    Some(Restore {
        text: content.text,
        reply_to,
    })
}

/// The text goes through the Markdown parser, so other Telegram clients see its formatting.
pub async fn store_draft(chat_id: i64, change: DraftChange) -> Result<(), Error> {
    let id = tdlib::client_id();
    let draft = match change {
        DraftChange::Clear => None,
        DraftChange::Set {
            text,
            reply_to: reply,
        } => Some(DraftMessage {
            reply_to: reply.map(reply_to),
            date: i32::try_from(relm4::gtk::glib::real_time() / 1_000_000).unwrap_or_default(),
            input_message_text: InputMessageContent::InputMessageText(InputMessageText {
                text: parse_markdown(text, id).await,
                link_preview_options: None,
                clear_draft: false,
            }),
            effect_id: 0,
            suggested_post_info: None,
        }),
    };

    functions::set_chat_draft_message(chat_id, None, draft, id).await
}

pub fn reply_to(message_id: i64) -> InputMessageReplyTo {
    InputMessageReplyTo::Message(InputMessageReplyToMessage {
        message_id,
        quote: None,
        checklist_task_id: 0,
    })
}

/// Parses `**bold**`, `__italic__`, `` `code` `` and `[text](url)`; on error sends the text as is.
pub async fn parse_markdown(text: String, client_id: i32) -> FormattedText {
    let plain = FormattedText {
        text,
        entities: Vec::new(),
    };

    match functions::parse_markdown(plain.clone(), client_id).await {
        Ok(enums::FormattedText::FormattedText(parsed)) => parsed,
        Err(_) => plain,
    }
}

pub async fn markdown_source(formatted: FormattedText) -> Result<String, Error> {
    let enums::FormattedText::FormattedText(markdown) =
        functions::get_markdown_text(formatted, tdlib::client_id()).await?;
    Ok(markdown.text)
}
