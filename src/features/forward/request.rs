use gettextrs::gettext;
use std::fmt;

use tdlib_rs::enums::Messages;
use tdlib_rs::functions;

use crate::libs::tdlib;
use crate::libs::tdlib::{TdError, call};

pub enum ForwardError {
    /// TDLib answers with `null` for each message it can't forward; none forwarded is this error.
    Refused,
    Td(TdError),
}

impl fmt::Display for ForwardError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ForwardError::Refused => write!(f, "{}", gettext("This message can't be forwarded")),
            ForwardError::Td(error) => write!(f, "{error}"),
        }
    }
}

pub async fn forward_messages(
    from_chat_id: i64,
    message_ids: Vec<i64>,
    to_chat_id: i64,
) -> Result<(), ForwardError> {
    let sent = call(functions::forward_messages(
        to_chat_id,
        None,
        from_chat_id,
        message_ids,
        None,
        false,
        false,
        tdlib::client_id(),
    ))
    .await
    .map_err(ForwardError::Td)?;

    let Messages::Messages(sent) = sent;
    if sent.messages.iter().any(Option::is_some) {
        Ok(())
    } else {
        Err(ForwardError::Refused)
    }
}
