//! TDLib glue: the client id, the receive loop and a cache of chats and users
//! (the role Unigram's `ClientService` plays).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicI32, Ordering};

use crate::modules::identity::{Identity, Special, identity_of};
use crate::modules::permissions::{is_channel, status_can_join, status_can_pin, status_can_send};
use relm4::gtk::glib;
use tdlib_rs::enums::{
    ChatAction, ChatList, ChatMemberStatus, ChatType, InputMessageContent, MessageContent,
    MessageOrigin, MessageSender, MessageSendingState, Update, UserStatus,
};
use tdlib_rs::types::{
    BasicGroup, Chat, ChatPosition, DraftMessage, File, FormattedText, Message, Supergroup,
    UpdateChatAction, User,
};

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
    /// Groups as TDLib last sent them, by supergroup / basic group id.
    supergroups: HashMap<i64, Supergroup>,
    basic_groups: HashMap<i64, BasicGroup>,
    /// The chat of each group, learned from `updateNewChat`.
    supergroup_chats: HashMap<i64, i64>,
    basic_group_chats: HashMap<i64, i64>,
    /// Online members by chat id; TDLib sends it for opened group chats.
    online_members: HashMap<i64, i32>,
    /// The user's own id and the Replies bot chat id, from `updateOption`.
    my_id: i64,
    replies_chat_id: i64,
}

impl Store {
    /// Applies a cache update. Returns the id of the chat whose row or header changed.
    /// A private chat has the same id as its user, so user updates return that id.
    pub fn apply(&mut self, update: Update) -> Option<i64> {
        match update {
            Update::NewChat(u) => {
                let id = u.chat.id;
                match &u.chat.r#type {
                    ChatType::Supergroup(t) => self.supergroup_chats.insert(t.supergroup_id, id),
                    ChatType::BasicGroup(t) => self.basic_group_chats.insert(t.basic_group_id, id),
                    _ => None,
                };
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
                Some(u.chat_id)
            }
            Update::ChatIsMarkedAsUnread(u) => {
                self.chats.get_mut(&u.chat_id)?.is_marked_as_unread = u.is_marked_as_unread;
                Some(u.chat_id)
            }
            Update::ChatDraftMessage(u) => {
                let chat = self.chats.get_mut(&u.chat_id)?;
                chat.draft_message = u.draft_message;
                chat.positions = u.positions;
                Some(u.chat_id)
            }
            Update::ChatAddedToList(u) => {
                let chat = self.chats.get_mut(&u.chat_id)?;
                if !chat.chat_lists.contains(&u.chat_list) {
                    chat.chat_lists.push(u.chat_list);
                }
                Some(u.chat_id)
            }
            Update::ChatRemovedFromList(u) => {
                self.chats
                    .get_mut(&u.chat_id)?
                    .chat_lists
                    .retain(|list| *list != u.chat_list);
                Some(u.chat_id)
            }
            Update::Supergroup(u) => {
                let id = u.supergroup.id;
                self.supergroups.insert(id, u.supergroup);
                self.supergroup_chats.get(&id).copied()
            }
            Update::BasicGroup(u) => {
                let id = u.basic_group.id;
                self.basic_groups.insert(id, u.basic_group);
                self.basic_group_chats.get(&id).copied()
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
            Update::Option(u) => {
                let tdlib_rs::enums::OptionValue::Integer(value) = u.value else {
                    return None;
                };
                match u.name.as_str() {
                    "my_id" => self.my_id = value.value,
                    "replies_bot_chat_id" => self.replies_chat_id = value.value,
                    _ => return None,
                }
                self.chats.contains_key(&value.value).then_some(value.value)
            }
            Update::ChatUnreadMentionCount(u) => {
                self.chats.get_mut(&u.chat_id)?.unread_mention_count = u.unread_mention_count;
                Some(u.chat_id)
            }
            Update::MessageMentionRead(u) => {
                self.chats.get_mut(&u.chat_id)?.unread_mention_count = u.unread_mention_count;
                Some(u.chat_id)
            }
            Update::ChatUnreadReactionCount(u) => {
                self.chats.get_mut(&u.chat_id)?.unread_reaction_count = u.unread_reaction_count;
                Some(u.chat_id)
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

    pub fn message_author(&self, message: &Message) -> String {
        if message.is_outgoing {
            return "You".into();
        }
        self.sender_name(&message.sender_id)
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

    fn member_status(&self, chat: &Chat) -> Option<&ChatMemberStatus> {
        match &chat.r#type {
            ChatType::BasicGroup(t) => self.basic_groups.get(&t.basic_group_id).map(|g| &g.status),
            ChatType::Supergroup(t) => self.supergroups.get(&t.supergroup_id).map(|g| &g.status),
            _ => None,
        }
    }

    /// Whether the user may pin and unpin messages in the chat.
    pub fn can_pin(&self, chat: &Chat) -> bool {
        match &chat.r#type {
            ChatType::Private(_) | ChatType::Secret(_) => true,
            _ => self
                .member_status(chat)
                .is_some_and(|status| status_can_pin(status, &chat.permissions, is_channel(chat))),
        }
    }

    /// `Some(is_channel)` when the chat is a public channel or supergroup the user hasn't joined.
    pub fn can_join(&self, chat: &Chat) -> Option<bool> {
        let ChatType::Supergroup(t) = &chat.r#type else {
            return None;
        };
        self.supergroups
            .get(&t.supergroup_id)
            .is_some_and(|group| status_can_join(&group.status))
            .then_some(t.is_channel)
    }

    /// "@username, 1,200 subscribers" line of a search result.
    pub fn result_subtitle(&self, chat: &Chat) -> String {
        let username = match &chat.r#type {
            ChatType::Private(t) => self
                .users
                .get(&t.user_id)
                .and_then(|u| u.usernames.as_ref())
                .and_then(|u| u.active_usernames.first()),
            ChatType::Supergroup(t) => self
                .supergroups
                .get(&t.supergroup_id)
                .and_then(|group| group.usernames.as_ref())
                .and_then(|u| u.active_usernames.first()),
            _ => None,
        };
        let details = match &chat.r#type {
            ChatType::Private(_) | ChatType::Secret(_) => String::new(),
            _ => self.chat_subtitle(chat),
        };

        match username {
            Some(name) if details.is_empty() => format!("@{name}"),
            Some(name) => format!("@{name}, {details}"),
            None if details.is_empty() => self.chat_subtitle(chat),
            None => details,
        }
    }

    /// Whether the user may write to the chat (post, in a channel).
    pub fn can_send(&self, chat: &Chat) -> bool {
        match &chat.r#type {
            ChatType::Private(_) | ChatType::Secret(_) => true,
            _ => self
                .member_status(chat)
                .is_some_and(|status| status_can_send(status, &chat.permissions, is_channel(chat))),
        }
    }

    /// Who a forwarded message came from.
    pub fn origin_name(&self, origin: &MessageOrigin) -> String {
        let name = match origin {
            MessageOrigin::User(o) => self.users.get(&o.sender_user_id).map(user_name),
            MessageOrigin::HiddenUser(o) => Some(o.sender_name.clone()),
            MessageOrigin::Chat(o) => self.chats.get(&o.sender_chat_id).map(|c| c.title.clone()),
            MessageOrigin::Channel(o) => self.chats.get(&o.chat_id).map(|c| c.title.clone()),
        };

        name.filter(|name| !name.is_empty())
            .unwrap_or_else(|| "Unknown".into())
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
            ChatType::Supergroup(t) if t.is_channel => {
                self.supergroups.get(&t.supergroup_id).map_or_else(
                    || "Channel".into(),
                    |g| count_label(g.member_count, "subscriber"),
                )
            }
            ChatType::Supergroup(t) => self.group_subtitle(
                chat.id,
                self.supergroups
                    .get(&t.supergroup_id)
                    .map(|g| g.member_count),
            ),
            ChatType::BasicGroup(t) => self.group_subtitle(
                chat.id,
                self.basic_groups
                    .get(&t.basic_group_id)
                    .map(|g| g.member_count),
            ),
        }
    }

    /// "120 members, 5 online", or "Group" before the count is known.
    fn group_subtitle(&self, chat_id: i64, members: Option<i32>) -> String {
        let Some(members) = members else {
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

/// TDLib's sort order of the chat in `list`; 0 when it isn't in that list.
pub fn list_order(chat: &Chat, list: &ChatList) -> i64 {
    chat.positions
        .iter()
        .find(|p| p.list == *list)
        .map_or(0, |p| p.order)
}

pub fn main_list_order(chat: &Chat) -> i64 {
    list_order(chat, &ChatList::Main)
}

/// Pinned to the top of `list`.
pub fn is_pinned(chat: &Chat, list: &ChatList) -> bool {
    chat.positions
        .iter()
        .any(|p| p.list == *list && p.is_pinned)
}

/// The draft's text and date, when the chat has a non-empty text draft.
pub fn draft_text(chat: &Chat) -> Option<(&str, i32)> {
    let DraftMessage {
        input_message_text: InputMessageContent::InputMessageText(content),
        date,
        ..
    } = chat.draft_message.as_ref()?
    else {
        return None;
    };

    (!content.text.text.trim().is_empty()).then_some((content.text.text.as_str(), *date))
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

pub fn user_name(user: &User) -> String {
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

impl Store {
    pub fn special(&self, chat: &Chat) -> Option<Special> {
        if chat.id == self.my_id && self.my_id != 0 {
            return Some(Special::SavedMessages);
        }
        if chat.id == self.replies_chat_id && self.replies_chat_id != 0 {
            return Some(Special::Replies);
        }
        let ChatType::Private(t) = &chat.r#type else {
            return None;
        };
        let user = self.users.get(&t.user_id)?;
        matches!(user.r#type, tdlib_rs::enums::UserType::Deleted).then_some(Special::DeletedAccount)
    }

    /// The title to show: the special name, or the chat's own.
    pub fn display_title(&self, chat: &Chat) -> String {
        self.special(chat)
            .map_or_else(|| chat.title.clone(), |s| s.name().to_owned())
    }

    /// Premium is left out of the chat list for the user's own chat.
    pub fn identity(&self, chat: &Chat, in_list: bool) -> Option<Identity> {
        match &chat.r#type {
            ChatType::Private(t) => {
                let user = self.users.get(&t.user_id)?;
                let is_premium = user.is_premium && !(in_list && user.id == self.my_id);
                identity_of(user.verification_status.as_ref(), is_premium)
            }
            ChatType::Supergroup(t) => {
                let group = self.supergroups.get(&t.supergroup_id)?;
                identity_of(group.verification_status.as_ref(), false)
            }
            _ => None,
        }
    }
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

#[cfg(test)]
mod store_tests {
    use tdlib_rs::enums::{ChatList, ChatMemberStatus, InputMessageContent, OptionValue, Update};
    use tdlib_rs::types::{
        ChatMemberStatusCreator, ChatMemberStatusMember, ChatNotificationSettings, ChatPosition,
        DraftMessage, FormattedText, InputMessageText, OptionValueInteger, UpdateChatDraftMessage,
        UpdateChatIsMarkedAsUnread, UpdateChatNotificationSettings, UpdateChatPosition,
        UpdateChatUnreadMentionCount, UpdateNewChat, UpdateOption, UpdateSupergroup,
    };

    use super::{Store, draft_text, is_muted, list_order};
    use crate::bench::fixtures;
    use crate::modules::identity::Special;

    fn store_with(chat: tdlib_rs::types::Chat) -> Store {
        let mut store = Store::default();
        store.apply(Update::NewChat(UpdateNewChat { chat }));
        store
    }

    fn creator() -> ChatMemberStatus {
        ChatMemberStatus::Creator(ChatMemberStatusCreator::default())
    }

    #[test]
    fn new_chat_is_cached_and_reported() {
        let mut store = Store::default();
        let chat = fixtures::private_chat(5);

        let changed = store.apply(Update::NewChat(UpdateNewChat { chat }));

        assert_eq!(changed, Some(5));
        assert_eq!(store.chats[&5].title, "Test User 5");
    }

    #[test]
    fn updates_for_unknown_chats_change_nothing() {
        let mut store = Store::default();

        let changed = store.apply(Update::ChatIsMarkedAsUnread(UpdateChatIsMarkedAsUnread {
            chat_id: 9,
            is_marked_as_unread: true,
        }));

        assert_eq!(changed, None);
    }

    #[test]
    fn position_updates_move_a_chat_between_lists_and_drop_it_at_order_zero() {
        let mut store = store_with(fixtures::private_chat(5));
        let position = |list, order| {
            Update::ChatPosition(UpdateChatPosition {
                chat_id: 5,
                position: ChatPosition {
                    list,
                    order,
                    is_pinned: false,
                    source: None,
                },
            })
        };

        store.apply(position(ChatList::Archive, 70));
        assert_eq!(list_order(&store.chats[&5], &ChatList::Archive), 70);
        assert_eq!(list_order(&store.chats[&5], &ChatList::Main), 1);

        store.apply(position(ChatList::Main, 0));
        assert_eq!(list_order(&store.chats[&5], &ChatList::Main), 0);
    }

    #[test]
    fn draft_update_sets_the_draft_text_and_positions() {
        let mut store = store_with(fixtures::private_chat(5));
        let draft = DraftMessage {
            reply_to: None,
            date: 40,
            input_message_text: InputMessageContent::InputMessageText(InputMessageText {
                text: FormattedText {
                    text: "see you".into(),
                    entities: Vec::new(),
                },
                link_preview_options: None,
                clear_draft: false,
            }),
            effect_id: 0,
            suggested_post_info: None,
        };

        store.apply(Update::ChatDraftMessage(UpdateChatDraftMessage {
            chat_id: 5,
            draft_message: Some(draft),
            positions: Vec::new(),
        }));

        assert_eq!(draft_text(&store.chats[&5]), Some(("see you", 40)));
        assert_eq!(list_order(&store.chats[&5], &ChatList::Main), 0);
    }

    #[test]
    fn marked_unread_flag_follows_the_update() {
        let mut store = store_with(fixtures::private_chat(5));

        store.apply(Update::ChatIsMarkedAsUnread(UpdateChatIsMarkedAsUnread {
            chat_id: 5,
            is_marked_as_unread: true,
        }));

        assert!(store.chats[&5].is_marked_as_unread);
    }

    #[test]
    fn muting_comes_from_notification_settings() {
        let mut store = store_with(fixtures::private_chat(5));
        assert!(!is_muted(&store.chats[&5]));

        store.apply(Update::ChatNotificationSettings(
            UpdateChatNotificationSettings {
                chat_id: 5,
                notification_settings: ChatNotificationSettings {
                    mute_for: i32::MAX,
                    ..Default::default()
                },
            },
        ));

        assert!(is_muted(&store.chats[&5]));
    }

    #[test]
    fn unread_mentions_follow_the_update() {
        let mut store = store_with(fixtures::private_chat(5));

        store.apply(Update::ChatUnreadMentionCount(
            UpdateChatUnreadMentionCount {
                chat_id: 5,
                unread_mention_count: 2,
            },
        ));

        assert_eq!(store.chats[&5].unread_mention_count, 2);
    }

    #[test]
    fn supergroup_status_decides_pin_send_and_join() {
        let channel = fixtures::supergroup_chat(7, true);
        let chat_id = channel.id;
        let mut store = store_with(channel);
        let set_status = |store: &mut Store, status| {
            store.apply(Update::Supergroup(UpdateSupergroup {
                supergroup: fixtures::supergroup(7, true, status),
            }));
        };

        set_status(&mut store, ChatMemberStatus::Left);
        let chat = &store.chats[&chat_id];
        assert_eq!(store.can_join(chat), Some(true));
        assert!(!store.can_send(chat));
        assert!(!store.can_pin(chat));

        set_status(
            &mut store,
            ChatMemberStatus::Member(ChatMemberStatusMember::default()),
        );
        let chat = &store.chats[&chat_id];
        assert_eq!(store.can_join(chat), None);
        assert!(!store.can_send(chat));

        set_status(&mut store, creator());
        let chat = &store.chats[&chat_id];
        assert!(store.can_send(chat));
        assert!(store.can_pin(chat));
    }

    #[test]
    fn group_updates_find_their_chat_through_the_reverse_map() {
        let channel = fixtures::supergroup_chat(7, true);
        let chat_id = channel.id;
        let mut store = Store::default();
        let update = |store: &mut Store| {
            store.apply(Update::Supergroup(UpdateSupergroup {
                supergroup: fixtures::supergroup(7, true, ChatMemberStatus::Left),
            }))
        };

        assert_eq!(update(&mut store), None);

        store.apply(Update::NewChat(UpdateNewChat { chat: channel }));
        assert_eq!(update(&mut store), Some(chat_id));
        assert_eq!(store.can_join(&store.chats[&chat_id]), Some(true));
    }

    #[test]
    fn a_group_chat_cannot_be_joined_from_a_basic_group() {
        let store = store_with(fixtures::basic_group_chat(3));

        assert_eq!(store.can_join(&store.chats[&-3]), None);
    }

    #[test]
    fn own_chat_is_saved_messages_once_my_id_is_known() {
        let mut store = store_with(fixtures::private_chat(5));
        assert_eq!(store.special(&store.chats[&5]), None);

        let changed = store.apply(Update::Option(UpdateOption {
            name: "my_id".into(),
            value: OptionValue::Integer(OptionValueInteger { value: 5 }),
        }));

        assert_eq!(changed, Some(5));
        let chat = &store.chats[&5];
        assert_eq!(store.special(chat), Some(Special::SavedMessages));
        assert_eq!(store.display_title(chat), "Saved Messages");
    }
}
