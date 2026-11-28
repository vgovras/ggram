use tdlib_rs::enums::{MessageContent, MessageSender, MessageSendingState};
use tdlib_rs::types::{Chat, FormattedText, Message};

pub const RECEIPT_PENDING: &str = "🕓";
pub const RECEIPT_SENT: &str = "✓";
pub const RECEIPT_READ: &str = "✓✓";

/// Delivery mark for an outgoing message, empty for incoming ones.
pub fn receipt(chat: &Chat, message: &Message) -> &'static str {
    if !message.is_outgoing {
        return "";
    }

    match message.sending_state {
        Some(MessageSendingState::Pending(_)) => RECEIPT_PENDING,
        Some(MessageSendingState::Failed(_)) => "!",
        None if message.id <= chat.last_read_outbox_message_id => RECEIPT_READ,
        None => RECEIPT_SENT,
    }
}

/// The caption of a media message.
pub fn caption_of(content: &MessageContent) -> Option<&FormattedText> {
    match content {
        MessageContent::MessagePhoto(m) => Some(&m.caption),
        MessageContent::MessageVideo(m) => Some(&m.caption),
        MessageContent::MessageAnimation(m) => Some(&m.caption),
        MessageContent::MessageDocument(m) => Some(&m.caption),
        MessageContent::MessageAudio(m) => Some(&m.caption),
        MessageContent::MessageVoiceNote(m) => Some(&m.caption),
        _ => None,
    }
}

/// One-line text for a message: its text or caption, or the media kind.
pub fn message_text(content: &MessageContent) -> String {
    match content {
        MessageContent::MessageText(m) => m.text.text.clone(),
        MessageContent::MessagePhoto(m) => with_caption("Photo", &m.caption.text),
        MessageContent::MessageVideo(m) => with_caption("Video", &m.caption.text),
        MessageContent::MessageDocument(m) => with_caption("File", &m.caption.text),
        MessageContent::MessageAnimation(m) => with_caption("GIF", &m.caption.text),
        MessageContent::MessageAudio(m) => with_caption("Audio", &m.caption.text),
        MessageContent::MessageVoiceNote(_) => "Voice message".into(),
        MessageContent::MessageVideoNote(_) => "Video message".into(),
        MessageContent::MessageSticker(m) => format!("{} Sticker", m.sticker.emoji),
        MessageContent::MessageLocation(_) => "Location".into(),
        MessageContent::MessageContact(_) => "Contact".into(),
        MessageContent::MessagePoll(_) => "Poll".into(),
        MessageContent::MessageAnimatedEmoji(m) => m.emoji.clone(),
        MessageContent::MessageDice(m) => m.emoji.clone(),
        MessageContent::MessageCall(m) if m.is_video => "Video call".into(),
        MessageContent::MessageCall(_) => "Call".into(),
        MessageContent::MessageVenue(_) => "Location".into(),
        MessageContent::MessageStory(_) => "Story".into(),
        MessageContent::MessageGame(_) => "Game".into(),
        MessageContent::MessageInvoice(_) => "Invoice".into(),
        MessageContent::MessageChecklist(_) => "Checklist".into(),
        MessageContent::MessagePaidMedia(_) => "Paid media".into(),
        MessageContent::MessageExpiredPhoto | MessageContent::MessageExpiredVideo => {
            "Expired media".into()
        }
        MessageContent::MessagePinMessage(_) => "Pinned a message".into(),
        MessageContent::MessageChatAddMembers(_)
        | MessageContent::MessageChatJoinByLink
        | MessageContent::MessageChatJoinByRequest => "Joined the group".into(),
        MessageContent::MessageChatDeleteMember(_) => "Left the group".into(),
        MessageContent::MessageChatChangeTitle(m) => format!("Renamed the group to {}", m.title),
        MessageContent::MessageChatChangePhoto(_) => "Changed the group photo".into(),
        MessageContent::MessageContactRegistered => "Joined Telegram".into(),
        MessageContent::MessageScreenshotTaken => "Took a screenshot".into(),
        MessageContent::MessageGift(_) | MessageContent::MessageUpgradedGift(_) => "Gift".into(),
        MessageContent::MessageVideoChatStarted(_) => "Video chat started".into(),
        MessageContent::MessageVideoChatEnded(_) => "Video chat ended".into(),
        _ => "Unsupported message".into(),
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

fn with_caption(kind: &str, caption: &str) -> String {
    if caption.is_empty() {
        return kind.into();
    }

    format!("{kind}, {caption}")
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
    #[test]
    fn snippet_is_one_short_line() {
        assert_eq!(super::snippet("  two\n\nlines  "), "two lines");
        assert_eq!(super::snippet(&"a".repeat(500)).len(), super::SNIPPET_CHARS);
    }
}
