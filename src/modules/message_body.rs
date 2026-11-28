use gettextrs::gettext;
use tdlib_rs::enums::{MessageContent, MessageSender, MessageSendingState};
use tdlib_rs::types::{Chat, FormattedText, Message};

pub const RECEIPT_PENDING: &str = "🕓";
pub const RECEIPT_SENT: &str = "✓";
pub const RECEIPT_READ: &str = "✓✓";
pub const RECEIPT_FAILED: &str = "!";

/// Delivery mark for an outgoing message, empty for incoming ones.
pub fn receipt(chat: &Chat, message: &Message) -> &'static str {
    if !message.is_outgoing {
        return "";
    }

    match message.sending_state {
        Some(MessageSendingState::Pending(_)) => RECEIPT_PENDING,
        Some(MessageSendingState::Failed(_)) => RECEIPT_FAILED,
        None if message.id <= chat.last_read_outbox_message_id => RECEIPT_READ,
        None => RECEIPT_SENT,
    }
}

/// What a message says, mapped once from its content: previews, captions, notifications
/// and rows all derive from it.
pub enum MessageBody<'a> {
    Text(&'a FormattedText),
    Media {
        label: String,
        caption: &'a FormattedText,
    },
    Service(String),
}

impl<'a> MessageBody<'a> {
    pub fn of(content: &'a MessageContent) -> Self {
        let media = |label: String, caption| MessageBody::Media { label, caption };
        match content {
            MessageContent::MessageText(m) => MessageBody::Text(&m.text),
            MessageContent::MessagePhoto(m) => media(gettext("Photo"), &m.caption),
            MessageContent::MessageVideo(m) => media(gettext("Video"), &m.caption),
            MessageContent::MessageDocument(m) => media(gettext("File"), &m.caption),
            MessageContent::MessageAnimation(m) => media(gettext("GIF"), &m.caption),
            MessageContent::MessageAudio(m) => media(gettext("Audio"), &m.caption),
            MessageContent::MessageVoiceNote(m) => media(gettext("Voice message"), &m.caption),
            other => MessageBody::Service(service_text(other)),
        }
    }

    /// One line: the text, the media kind with its caption, or the service text.
    pub fn summary(&self) -> String {
        match self {
            MessageBody::Text(text) => text.text.clone(),
            MessageBody::Media { label, caption } if caption.text.is_empty() => label.clone(),
            MessageBody::Media { label, caption } => format!("{label}, {}", caption.text),
            MessageBody::Service(text) => text.clone(),
        }
    }

    pub fn caption(&self) -> Option<&'a FormattedText> {
        match self {
            MessageBody::Media { caption, .. } => Some(caption),
            _ => None,
        }
    }
}

pub fn message_text(content: &MessageContent) -> String {
    MessageBody::of(content).summary()
}

fn service_text(content: &MessageContent) -> String {
    match content {
        MessageContent::MessageVideoNote(_) => gettext("Video message"),
        MessageContent::MessageSticker(m) => {
            gettext("{emoji} Sticker").replace("{emoji}", &m.sticker.emoji)
        }
        MessageContent::MessageLocation(_) => gettext("Location"),
        MessageContent::MessageContact(_) => gettext("Contact"),
        MessageContent::MessagePoll(_) => gettext("Poll"),
        MessageContent::MessageAnimatedEmoji(m) => m.emoji.clone(),
        MessageContent::MessageDice(m) => m.emoji.clone(),
        MessageContent::MessageCall(m) if m.is_video => gettext("Video call"),
        MessageContent::MessageCall(_) => gettext("Call"),
        MessageContent::MessageVenue(_) => gettext("Location"),
        MessageContent::MessageStory(_) => gettext("Story"),
        MessageContent::MessageGame(_) => gettext("Game"),
        MessageContent::MessageInvoice(_) => gettext("Invoice"),
        MessageContent::MessageChecklist(_) => gettext("Checklist"),
        MessageContent::MessagePaidMedia(_) => gettext("Paid media"),
        MessageContent::MessageExpiredPhoto | MessageContent::MessageExpiredVideo => {
            gettext("Expired media")
        }
        MessageContent::MessagePinMessage(_) => gettext("Pinned a message"),
        MessageContent::MessageChatAddMembers(_)
        | MessageContent::MessageChatJoinByLink
        | MessageContent::MessageChatJoinByRequest => gettext("Joined the group"),
        MessageContent::MessageChatDeleteMember(_) => gettext("Left the group"),
        MessageContent::MessageChatChangeTitle(m) => {
            gettext("Renamed the group to {title}").replace("{title}", &m.title)
        }
        MessageContent::MessageChatChangePhoto(_) => gettext("Changed the group photo"),
        MessageContent::MessageContactRegistered => gettext("Joined Telegram"),
        MessageContent::MessageScreenshotTaken => gettext("Took a screenshot"),
        MessageContent::MessageGift(_) | MessageContent::MessageUpgradedGift(_) => gettext("Gift"),
        MessageContent::MessageVideoChatStarted(_) => gettext("Video chat started"),
        MessageContent::MessageVideoChatEnded(_) => gettext("Video chat ended"),
        _ => gettext("Unsupported message"),
    }
}

/// Longest text a one-line label (preview, quote, composer bar) gets.
const SNIPPET_CHARS: usize = 100;

/// The start of `text` on one line, for single-line ellipsized labels. Pango shapes a
/// label's whole text to measure it, even when only one line shows, so feeding a long
/// post to a preview label costs milliseconds on every resize frame.
pub fn snippet(text: &str) -> String {
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
        if line.len() >= SNIPPET_CHARS * 4 {
            break;
        }
    }
    line.chars().take(SNIPPET_CHARS).collect()
}

/// Stable id of a message author, a user or a chat (channel posts, anonymous admins).
pub fn sender_key(sender: &MessageSender) -> i64 {
    match sender {
        MessageSender::User(s) => s.user_id,
        MessageSender::Chat(s) => s.chat_id,
    }
}

#[cfg(test)]
mod tests {
    use tdlib_rs::enums::MessageContent;
    use tdlib_rs::types::{FormattedText, MessagePhoto, MessageText};

    use super::{MessageBody, message_text};

    fn text(value: &str) -> FormattedText {
        FormattedText {
            text: value.into(),
            entities: Vec::new(),
        }
    }

    #[test]
    fn media_summary_adds_the_caption_when_there_is_one() {
        let photo = |caption| {
            MessageContent::MessagePhoto(MessagePhoto {
                caption: text(caption),
                ..Default::default()
            })
        };

        assert_eq!(message_text(&photo("")), "Photo");
        assert_eq!(message_text(&photo("beach")), "Photo, beach");
        assert_eq!(
            MessageBody::of(&photo("beach"))
                .caption()
                .map(|c| c.text.as_str()),
            Some("beach")
        );
    }

    #[test]
    fn text_has_no_caption_and_keeps_its_text() {
        let content = MessageContent::MessageText(MessageText {
            text: text("hi"),
            link_preview: None,
            link_preview_options: None,
        });

        assert_eq!(message_text(&content), "hi");
        assert!(MessageBody::of(&content).caption().is_none());
    }

    #[test]
    fn service_messages_are_one_line_of_text() {
        assert_eq!(
            message_text(&MessageContent::MessageContactRegistered),
            "Joined Telegram"
        );
    }
    #[test]
    fn snippet_is_one_short_line() {
        assert_eq!(super::snippet("  two\n\nlines  "), "two lines");
        assert_eq!(super::snippet(&"a".repeat(500)).len(), super::SNIPPET_CHARS);
    }
}
