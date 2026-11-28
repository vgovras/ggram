use std::fmt;

use tdlib_rs::enums::Messages;
use tdlib_rs::functions;

use crate::libs::tdlib;
use crate::libs::tdlib::{TdError, call};

pub enum ForwardError {
    /// TDLib answers with `null` for a message it can't forward.
    Refused,
    Td(TdError),
}

impl fmt::Display for ForwardError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ForwardError::Refused => write!(f, "This message can't be forwarded"),
            ForwardError::Td(error) => write!(f, "{error}"),
        }
    }
}

pub async fn forward_message(
    from_chat_id: i64,
    message_id: i64,
    to_chat_id: i64,
) -> Result<(), ForwardError> {
    let sent = call(functions::forward_messages(
        to_chat_id,
        None,
        from_chat_id,
        vec![message_id],
        None,
        false,
        false,
        tdlib::client_id(),
    ))
    .await
    .map_err(ForwardError::Td)?;

    let Messages::Messages(sent) = sent;
    if sent.messages.iter().all(Option::is_some) {
        Ok(())
    } else {
        Err(ForwardError::Refused)
    }
}
