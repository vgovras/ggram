//! TDLib glue: the client id, the receive loop and a cache of chats and users
//! (the role Unigram's `ClientService` plays).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicI32, Ordering};

use relm4::gtk::glib;
use tdlib_rs::enums::{
    ChatAction, ChatList, ChatType, MessageContent, MessageSender, MessageSendingState, Update,
    UserStatus,
};
use tdlib_rs::types::{Chat, ChatPosition, File, Message, UpdateChatAction, User};

static CLIENT_ID: AtomicI32 = AtomicI32::new(-1);

pub type SharedStore = Rc<RefCell<Store>>;

pub fn client_id() -> i32 {
    CLIENT_ID.load(Ordering::Relaxed)
}

/// Creates a TDLib client and sends the first request, which starts its update stream.
pub fn create_client() {
    let id = tdlib_rs::create_client();
    CLIENT_ID.store(id, Ordering::Relaxed);

    relm4::spawn(async move {
        let _ = tdlib_rs::functions::set_log_verbosity_level(1, id).await;
    });
}

/// Runs `tdlib_rs::receive` on its own thread. It also resolves pending request futures.
pub fn spawn_receiver(on_update: impl Fn(Update) + Send + 'static) {
    std::thread::spawn(move || {
        loop {
            let Some((update, id)) = tdlib_rs::receive() else {
                continue;
            };

            if id != client_id() {
                continue;
            }

            on_update(update);
        }
    });
}

#[derive(Default)]
pub struct Store {
    pub chats: HashMap<i64, Chat>,
    pub users: HashMap<i64, User>,
    /// Who is typing (or recording, uploading…) in each chat. TDLib sends `Cancel` when it stops.
    actions: HashMap<i64, Vec<(MessageSender, ChatAction)>>,
    /// Member counts by supergroup / basic group id.
    supergroup_members: HashMap<i64, i32>,
    basic_group_members: HashMap<i64, i32>,
    /// Online members by chat id; TDLib sends it for opened group chats.
    online_members: HashMap<i64, i32>,
}

/// Chat ids TDLib derives from group ids.
const SUPERGROUP_CHAT_ID_BASE: i64 = -1_000_000_000_000;

impl Store {
    /// Applies a cache update. Returns the id of the chat whose row or header changed.
    /// A private chat has the same id as its user, so user updates return that id.
    pub fn apply(&mut self, update: Update) -> Option<i64> {
        match update {
            Update::NewChat(u) => {
                let id = u.chat.id;
                self.chats.insert(id, u.chat);
                Some(id)
            }
            Update::ChatTitle(u) => {
                self.chats.get_mut(&u.chat_id)?.title = u.title;
                Some(u.chat_id)
            }
            Update::ChatLastMessage(u) => {
                let chat = self.chats.get_mut(&u.chat_id)?;
                chat.last_message = u.last_message;
                chat.positions = u.positions;
                Some(u.chat_id)
            }
            Update::ChatPosition(u) => {
                let chat = self.chats.get_mut(&u.chat_id)?;
                set_position(chat, u.position);
                Some(u.chat_id)
            }
            Update::ChatReadInbox(u) => {
                self.chats.get_mut(&u.chat_id)?.unread_count = u.unread_count;
                Some(u.chat_id)
            }
            Update::ChatReadOutbox(u) => {
                self.chats.get_mut(&u.chat_id)?.last_read_outbox_message_id =
                    u.last_read_outbox_message_id;
                Some(u.chat_id)
            }
            Update::ChatPhoto(u) => {
                self.chats.get_mut(&u.chat_id)?.photo = u.photo;
                Some(u.chat_id)
            }
            Update::ChatNotificationSettings(u) => {
                self.chats.get_mut(&u.chat_id)?.notification_settings = u.notification_settings;
                None
            }
            Update::Supergroup(u) => {
                let id = u.supergroup.id;
                self.supergroup_members
                    .insert(id, u.supergroup.member_count);
                Some(SUPERGROUP_CHAT_ID_BASE - id)
            }
            Update::BasicGroup(u) => {
                let id = u.basic_group.id;
                self.basic_group_members
                    .insert(id, u.basic_group.member_count);
                Some(-id)
            }
            Update::ChatOnlineMemberCount(u) => {
                self.online_members.insert(u.chat_id, u.online_member_count);
                Some(u.chat_id)
            }
            Update::ChatAction(u) => {
                let chat_id = u.chat_id;
                self.set_action(u);
                Some(chat_id)
            }
            Update::User(u) => {
                let id = u.user.id;
                self.users.insert(id, u.user);
                self.chats.contains_key(&id).then_some(id)
            }
            Update::UserStatus(u) => {
                self.users.get_mut(&u.user_id)?.status = u.status;
                self.chats.contains_key(&u.user_id).then_some(u.user_id)
            }
            _ => None,
        }
    }

    fn set_action(&mut self, update: UpdateChatAction) {
        let actions = self.actions.entry(update.chat_id).or_default();
        actions.retain(|(sender, _)| *sender != update.sender_id);

        if !matches!(update.action, ChatAction::Cancel) {
            actions.push((update.sender_id, update.action));
        }
    }

    /// "typing…", "Anna is typing…" or "3 people are typing…", while anyone is.
    pub fn chat_activity(&self, chat: &Chat) -> Option<String> {
        let actions = self.actions.get(&chat.id)?;
        let (sender, action) = actions.first()?;
        let verb = action_verb(action);

        if actions.len() > 1 {
            return Some(format!("{} people are {verb}…", actions.len()));
        }
        if !is_group(chat) {
            return Some(format!("{verb}…"));
        }
        Some(format!("{} is {verb}…", self.sender_name(sender)))
    }

    pub fn sender_name(&self, sender: &MessageSender) -> String {
        match sender {
            MessageSender::User(s) => self
                .users
                .get(&s.user_id)
                .map(user_name)
                .unwrap_or_default(),
            MessageSender::Chat(s) => self
                .chats
                .get(&s.chat_id)
                .map(|c| c.title.clone())
                .unwrap_or_default(),
        }
    }

    /// First name or chat title, for "Anna: text" previews.
    fn sender_short_name(&self, sender: &MessageSender) -> String {
        match sender {
            MessageSender::User(s) => self
                .users
                .get(&s.user_id)
                .map(|u| u.first_name.clone())
                .unwrap_or_default(),
            MessageSender::Chat(_) => self.sender_name(sender),
        }
    }

    /// "You" or the sender's first name before a group's last message preview.
    pub fn preview_author(&self, chat: &Chat, message: &Message) -> Option<String> {
        if !is_group(chat) {
            return None;
        }
        if message.is_outgoing {
            return Some("You".into());
        }
        Some(self.sender_short_name(&message.sender_id))
    }

    pub fn sender_photo(&self, sender: &MessageSender) -> Option<&File> {
        match sender {
            MessageSender::User(s) => self
                .users
                .get(&s.user_id)?
                .profile_photo
                .as_ref()
                .map(|p| &p.small),
            MessageSender::Chat(s) => chat_photo(self.chats.get(&s.chat_id)?),
        }
    }

    /// Telegram's name color index (0 red … 6 pink) for group sender names.
    pub fn sender_accent(&self, sender: &MessageSender) -> i32 {
        match sender {
            MessageSender::User(s) => self.users.get(&s.user_id).map_or(0, |u| u.accent_color_id),
            MessageSender::Chat(s) => self.chats.get(&s.chat_id).map_or(0, |c| c.accent_color_id),
        }
    }

    pub fn is_online(&self, chat: &Chat) -> bool {
        let ChatType::Private(t) = &chat.r#type else {
            return false;
        };
        self.users
            .get(&t.user_id)
            .is_some_and(|u| matches!(u.status, UserStatus::Online(_)))
    }

    /// Username and phone of a private chat's user, for the profile dialog.
    pub fn profile_details(&self, chat: &Chat) -> Vec<(&'static str, String)> {
        let ChatType::Private(t) = &chat.r#type else {
            return Vec::new();
        };
        let Some(user) = self.users.get(&t.user_id) else {
            return Vec::new();
        };
        let username = user
            .usernames
            .as_ref()
            .and_then(|u| u.active_usernames.first())
            .map(|name| ("Username", format!("@{name}")));
        let phone =
            (!user.phone_number.is_empty()).then(|| ("Phone", format!("+{}", user.phone_number)));

        username.into_iter().chain(phone).collect()
    }

    pub fn chat_subtitle(&self, chat: &Chat) -> String {
        match &chat.r#type {
            ChatType::Private(t) => self
                .users
                .get(&t.user_id)
                .map(user_status)
                .unwrap_or_default(),
            ChatType::Secret(t) => self
                .users
                .get(&t.user_id)
                .map(user_status)
                .unwrap_or_default(),
            ChatType::Supergroup(t) if t.is_channel => self
                .supergroup_members
                .get(&t.supergroup_id)
                .map_or_else(|| "Channel".into(), |&n| count_label(n, "subscriber")),
            ChatType::Supergroup(t) => {
                self.group_subtitle(chat.id, self.supergroup_members.get(&t.supergroup_id))
            }
            ChatType::BasicGroup(t) => {
                self.group_subtitle(chat.id, self.basic_group_members.get(&t.basic_group_id))
            }
        }
    }

    /// "120 members, 5 online", or "Group" before the count is known.
    fn group_subtitle(&self, chat_id: i64, members: Option<&i32>) -> String {
        let Some(&members) = members else {
            return "Group".into();
        };
        let members = count_label(members, "member");

        match self.online_members.get(&chat_id) {
            Some(&online) if online > 1 => format!("{members}, {online} online"),
            _ => members,
        }
    }
}

/// "1 member", "1,234 members".
fn count_label(count: i32, noun: &str) -> String {
    let digits = count.to_string();
    let mut grouped = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }

    let plural = if count == 1 { "" } else { "s" };
    format!("{grouped} {noun}{plural}")
}

pub fn chat_photo(chat: &Chat) -> Option<&File> {
    chat.photo.as_ref().map(|p| &p.small)
}

fn set_position(chat: &mut Chat, position: ChatPosition) {
    chat.positions.retain(|p| p.list != position.list);

    if position.order != 0 {
        chat.positions.push(position);
    }
}

pub fn main_list_order(chat: &Chat) -> i64 {
    chat.positions
        .iter()
        .find(|p| p.list == ChatList::Main)
        .map_or(0, |p| p.order)
}

pub fn is_muted(chat: &Chat) -> bool {
    chat.notification_settings.mute_for > 0
}

pub fn is_group(chat: &Chat) -> bool {
    match &chat.r#type {
        ChatType::BasicGroup(_) => true,
        ChatType::Supergroup(t) => !t.is_channel,
        _ => false,
    }
}

fn user_name(user: &User) -> String {
    format!("{} {}", user.first_name, user.last_name)
        .trim()
        .to_owned()
}

fn user_status(user: &User) -> String {
    let status = match &user.status {
        UserStatus::Online(_) => "online",
        UserStatus::Offline(s) => return format!("last seen {}", format_last_seen(s.was_online)),
        UserStatus::Recently(_) => "last seen recently",
        UserStatus::LastWeek(_) => "last seen within a week",
        UserStatus::LastMonth(_) => "last seen within a month",
        UserStatus::Empty => "last seen a long time ago",
    };
    status.into()
}

fn action_verb(action: &ChatAction) -> &'static str {
    match action {
        ChatAction::RecordingVoiceNote
        | ChatAction::RecordingVideoNote
        | ChatAction::RecordingVideo => "recording",
        ChatAction::UploadingPhoto(_)
        | ChatAction::UploadingVideo(_)
        | ChatAction::UploadingDocument(_)
        | ChatAction::UploadingVoiceNote(_)
        | ChatAction::UploadingVideoNote(_) => "sending a file",
        ChatAction::ChoosingSticker => "choosing a sticker",
        _ => "typing",
    }
}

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

/// Day separator text: "Today", "Yesterday", "12 November", "12 November 2024".
pub fn format_day(unix_time: i32) -> String {
    let Ok(date) = glib::DateTime::from_unix_local(unix_time.into()) else {
        return String::new();
    };
    let Ok(now) = glib::DateTime::now_local() else {
        return String::new();
    };
    let yesterday = now.add_days(-1).map(|d| d.ymd()).ok();

    if date.ymd() == now.ymd() {
        return "Today".into();
    }
    if Some(date.ymd()) == yesterday {
        return "Yesterday".into();
    }

    let format = if date.year() == now.year() {
        "%e %B"
    } else {
        "%e %B %Y"
    };
    date.format(format)
        .map(|s| s.trim().to_owned())
        .unwrap_or_default()
}

/// Stable id of a message author, a user or a chat (channel posts, anonymous admins).
pub fn sender_key(sender: &MessageSender) -> i64 {
    match sender {
        MessageSender::User(s) => s.user_id,
        MessageSender::Chat(s) => s.chat_id,
    }
}

/// "14:05" for today, "12 Nov" for older dates.
pub fn format_date(unix_time: i32) -> String {
    format_unix(unix_time, "%H:%M", "%e %b")
}

/// "14:05", whatever the day: message bubbles show the day in separators.
pub fn format_time(unix_time: i32) -> String {
    format_unix(unix_time, "%H:%M", "%H:%M")
}

/// "at 14:05" for today, "12 Nov" for older dates.
fn format_last_seen(unix_time: i32) -> String {
    format_unix(unix_time, "at %H:%M", "%e %b")
}

fn format_unix(unix_time: i32, today_format: &str, older_format: &str) -> String {
    let Ok(date) = glib::DateTime::from_unix_local(unix_time.into()) else {
        return String::new();
    };
    let Ok(now) = glib::DateTime::now_local() else {
        return String::new();
    };
    let format = if date.ymd() == now.ymd() {
        today_format
    } else {
        older_format
    };

    date.format(format)
        .map(|s| s.trim().to_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::count_label;

    #[test]
    fn snippet_is_one_short_line() {
        assert_eq!(super::snippet("  two\n\nlines  "), "two lines");
        assert_eq!(super::snippet(&"a".repeat(500)).len(), super::SNIPPET_CHARS);
    }

    #[test]
    fn groups_thousands_and_pluralizes() {
        assert_eq!(count_label(1, "member"), "1 member");
        assert_eq!(count_label(999, "member"), "999 members");
        assert_eq!(count_label(1234567, "subscriber"), "1,234,567 subscribers");
    }
}
