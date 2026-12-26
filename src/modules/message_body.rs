use gettextrs::gettext;
use relm4::gtk::glib;
use tdlib_rs::enums::{MessageContent, MessageSender, MessageSendingState};
use tdlib_rs::types::{Chat, FormattedText, Message};

pub const RECEIPT_PENDING: &str = "🕓";
pub const RECEIPT_SENT: &str = "✓";
pub const RECEIPT_READ: &str = "✓✓";
/// The two marks overlap like one glyph: Adwaita Sans has no ✓, and the fallback font's
/// advance leaves a wide gap between them (-0.35 em in Pango units of 1/1024 pt at 12 px).
const RECEIPT_READ_MARKUP: &str = "<span letter_spacing=\"-3200\">✓</span>✓";

/// Pango markup for a label that may hold a receipt: the text escaped, ✓✓ drawn tight.
pub fn receipt_markup(text: &str) -> String {
    glib::markup_escape_text(text).replace(RECEIPT_READ, RECEIPT_READ_MARKUP)
}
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
    start_of(text, SNIPPET_CHARS)
}

/// The same for the chat list's two-line previews.
pub fn two_line_snippet(text: &str) -> String {
    start_of(text, 2 * SNIPPET_CHARS)
}

fn start_of(text: &str, max_chars: usize) -> String {
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
        if line.len() >= max_chars * 4 {
            break;
        }
    }
    line.chars().take(max_chars).collect()
}

/// Stable id of a message author, a user or a chat (channel posts, anonymous admins).
pub fn sender_key(sender: &MessageSender) -> i64 {
    match sender {
        MessageSender::User(s) => s.user_id,
        MessageSender::Chat(s) => s.chat_id,
    }
}
