use std::cell::RefCell;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use relm4::adw::prelude::*;
use relm4::gtk::{gdk, gdk_pixbuf, glib};
use relm4::{adw, gtk};
use tdlib_rs::enums::{
    ChatList, MessageContent, MessageReplyTo, MessageSender, ReactionType, TextEntityType, Update,
    UserStatus,
};
use tdlib_rs::types::{
    Chat, ChatFolderInfo, ChatFolderName, ChatListFolder, ChatPosition, FormattedText, Message,
    MessageInteractionInfo, MessageReaction, MessageReactions, MessageReplyToMessage,
    MessageSenderUser, MessageText, ReactionTypeEmoji, TextEntity, UpdateChatFolders,
    UpdateUnreadChatCount, User,
};

use super::fixtures;
use super::synthetic::SyntheticHistory;
use crate::app::AppMsg;
use crate::modules::store::{self, Store};

const CHAT_COUNT: i64 = 100;
pub(super) const MESSAGE_COUNT: i64 = 200;
const GROUP_MEMBER_IDS: std::ops::Range<i64> = 201..207;
const OWN_USER_ID: i64 = 1_000;
const WINDOW_HEIGHT: i32 = 1000;
/// Pixels per frame of a simulated drag.
const RESIZE_STEP: usize = 12;
/// `MESSAGE_COUNT` in pages of the history's 25.
const HISTORY_PAGES: usize = 8;
/// How long TDLib takes to answer a history request from its local database.
pub const HISTORY_LATENCY: Duration = Duration::from_millis(15);

pub fn simulate_history_latency() {
    std::thread::sleep(HISTORY_LATENCY);
}
/// A step is over once no frame was drawn for this long.
const QUIET: Duration = Duration::from_millis(40);
const POLL: Duration = Duration::from_millis(5);

const FIRST_NAMES: [&str; 10] = [
    "Emma",
    "Daniel",
    "Olivia",
    "James",
    "Charlotte",
    "Liam",
    "Mia",
    "Noah",
    "Sophie",
    "Lucas",
];
const LAST_NAMES: [&str; 7] = [
    "Johnson",
    "Miller",
    "Schneider",
    "Walker",
    "Taylor",
    "O'Brien",
    "Bennett",
];
const GROUP_TITLES: [&str; 6] = [
    "Dev Team 🚀",
    "Family",
    "GNOME Devs",
    "Hiking & Travel ⛰️",
    "Book Club",
    "Rust Meetup",
];
const SHORT_TEXTS: [&str; 12] = [
    "Hi there!",
    "OK 👍",
    "Taking a look now",
    "Ha, nice one 😂",
    "Yes, of course",
    "Thanks a lot!",
    "When can we talk?",
    "I'm already here",
    "+1",
    "Not sure, I need to think 🤔",
    "Sounds good to me",
    "Good morning ☀️",
];
const MEDIUM_TEXTS: [&str; 6] = [
    "I looked at your pull request. It's mostly fine, but I have a couple of notes on error handling. I'll write the comments tonight.",
    "We're meeting tomorrow at six by the subway, then heading to that Georgian restaurant. Are you coming? 🍷",
    "I pushed the fix to the branch, could you take another look when you have a minute? The tests pass locally.",
    "Reminder: the report is due on Friday. If you need help with the charts, write to me, I'm online until seven today.",
    "By the way, a new version of the library is out, and they finally fixed the memory leak with a large number of rows in a list 🎉",
    "The train arrives at 14:35 on platform three, car seven. Can you meet me? The suitcase is heavy 🧳",
];
const PARAGRAPHS: [&str; 6] = [
    "Friends, here is the summary of the week 📊 We closed almost all tasks from the sprint, and only two are left, both about interface performance when the window is resized.",
    "The main problem turned out to be that every message's text was measured again on every frame. For long posts with emoji 😅 and links this is especially costly: shaping text and colour glyphs takes milliseconds.",
    "What we tried: caching sizes, limiting the column width, lazy loading of avatars and inserting history pages in one call. Each change helped a little, but in total frames still dropped to hundreds of milliseconds ⏱️",
    "The plan for next week is this. First, write a reproducible benchmark so we stop guessing. Second, find the real cause in the GTK and libadwaita sources. Third, rewrite the problem part from scratch ✍️",
    "If anyone has ideas or experience with similar tasks, write in the comments or privately. Any help is welcome, especially from those who have already worked with lists of hundreds of rows 🙏",
    "And finally: don't forget to update dependencies and run the checks before merging. Thanks everyone for the work, you're the best! 💪🔥",
];
const LINK: &str = "https://gitlab.gnome.org/GNOME/gtk/-/blob/main/gtk/gtklistbase.c";
/// Synthetic chat folders; `folder_has_chat` decides which chats each one holds.
const FOLDER_NAMES: [(i32, &str); 3] = [(1, "Personal"), (2, "Work"), (3, "Business clients")];
/// A chat whose title has no letters: its avatar shows the first two characters.
pub const NUMERIC_TITLE_INDEX: i64 = 4;
/// The chats pinned to the top of the main list, and the one whose pinned message shows in the bar.
const PINNED_INDEXES: [i64; 2] = [1, 3];
const PINNED_CHAT_ID: i64 = 1;
/// Pinned chats sort above the rest, like TDLib's larger order values for them.
const PINNED_ORDER_BOOST: i64 = 1 << 40;

pub(super) fn is_enabled() -> bool {
    static IS_ENABLED: OnceLock<bool> = OnceLock::new();
    *IS_ENABLED.get_or_init(|| std::env::var_os("GGRAM_BENCH").is_some())
}

/// Deterministic pseudo-random numbers, so every run lays out the same text.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) % sides) as usize
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.roll(items.len() as u64)]
    }
}

pub fn fill_store(store: &mut Store) -> Vec<i64> {
    let user_ids = (1..=CHAT_COUNT).chain(GROUP_MEMBER_IDS);
    store
        .users
        .extend(user_ids.map(|id| (id, synthetic_user(id))));
    store.users.insert(OWN_USER_ID, own_user());
    store.apply(Update::Option(tdlib_rs::types::UpdateOption {
        name: "my_id".into(),
        value: tdlib_rs::enums::OptionValue::Integer(tdlib_rs::types::OptionValueInteger {
            value: OWN_USER_ID,
        }),
    }));

    let chats: Vec<Chat> = (1..=CHAT_COUNT).map(synthetic_chat).collect();
    let ids = chats.iter().map(|chat| chat.id).collect();
    for list in synthetic_lists() {
        store.apply(unread_count_update(&chats, list));
    }
    store.apply(Update::ChatFolders(UpdateChatFolders {
        chat_folders: FOLDER_NAMES
            .iter()
            .map(|&(id, name)| ChatFolderInfo {
                id,
                name: ChatFolderName {
                    text: plain_text(name),
                    animate_custom_emoji: false,
                },
                ..Default::default()
            })
            .collect(),
        main_chat_list_position: 0,
        are_tags_enabled: false,
    }));
    store
        .chats
        .extend(chats.into_iter().map(|chat| (chat.id, chat)));
    ids
}

fn synthetic_lists() -> Vec<ChatList> {
    std::iter::once(ChatList::Main)
        .chain(
            FOLDER_NAMES
                .iter()
                .map(|&(id, _)| ChatList::Folder(ChatListFolder { chat_folder_id: id })),
        )
        .collect()
}

fn unread_count_update(chats: &[Chat], list: ChatList) -> Update {
    let in_list = || {
        chats
            .iter()
            .filter(|chat| store::list_order(chat, &list) != 0)
    };
    let unread_count = in_list().filter(|chat| chat.unread_count > 0).count() as i32;
    let unread_unmuted_count = in_list()
        .filter(|chat| chat.unread_count > 0 && !store::is_muted(chat))
        .count() as i32;

    Update::UnreadChatCount(UpdateUnreadChatCount {
        total_count: in_list().count() as i32,
        chat_list: list,
        unread_count,
        unread_unmuted_count,
        marked_as_unread_count: 0,
        marked_as_unread_unmuted_count: 0,
    })
}

/// Folder 1 takes every other chat, folder 2 every third one.
fn folder_has_chat(folder_id: i32, index: i64) -> bool {
    match folder_id {
        1 => index % 2 == 0,
        2 => index % 3 == 0,
        _ => index % 5 == 1,
    }
}

/// A `get_chat_history` page; see `SyntheticHistory::page`.
pub fn history_page(chat_id: i64, from_message_id: i64, offset: i32, limit: i32) -> Vec<Message> {
    SyntheticHistory::page(chat_id, from_message_id, offset, limit, false)
}

fn is_group_chat(index: i64) -> bool {
    index % 3 == 0
}

fn synthetic_user(id: i64) -> User {
    let mut dice = Dice(id as u64);
    let status = if id % 7 == 1 {
        UserStatus::Online(Default::default())
    } else {
        UserStatus::Recently(Default::default())
    };

    User {
        first_name: dice.pick(&FIRST_NAMES).into(),
        last_name: dice.pick(&LAST_NAMES).into(),
        status,
        accent_color_id: (id % 7) as i32,
        ..fixtures::user(id)
    }
}

fn own_user() -> User {
    User {
        first_name: "Viktor".into(),
        last_name: "Bench".into(),
        phone_number: "380501234567".into(),
        status: UserStatus::Online(Default::default()),
        ..fixtures::user(OWN_USER_ID)
    }
}

fn synthetic_chat(index: i64) -> Chat {
    let (base, title) = if index == NUMERIC_TITLE_INDEX {
        (fixtures::private_chat(index), "2402".to_owned())
    } else if is_group_chat(index) {
        let title = GROUP_TITLES[(index as usize / 3) % GROUP_TITLES.len()];
        (
            fixtures::basic_group_chat(index),
            format!("{title} {index}"),
        )
    } else {
        let user = synthetic_user(index);
        (
            fixtures::private_chat(index),
            format!("{} {}", user.first_name, user.last_name),
        )
    };
    let last_message = history(base.id).pop();
    let mut notification_settings = tdlib_rs::types::ChatNotificationSettings::default();
    if index % 5 == 0 {
        notification_settings.mute_for = i32::MAX;
    }

    let unread_count = if index % 4 == 0 { index as i32 * 3 } else { 0 };
    let is_pinned = PINNED_INDEXES.contains(&index);
    let order = last_message.as_ref().map_or(1, |m| i64::from(m.date))
        + if is_pinned { PINNED_ORDER_BOOST } else { 0 };
    let lists = std::iter::once(ChatList::Main).chain(
        FOLDER_NAMES
            .iter()
            .filter(|&&(id, _)| folder_has_chat(id, index))
            .map(|&(id, _)| ChatList::Folder(ChatListFolder { chat_folder_id: id })),
    );

    Chat {
        title,
        accent_color_id: (index % 7) as i32,
        positions: lists
            .map(|list| ChatPosition {
                list,
                order,
                is_pinned,
                source: None,
            })
            .collect(),
        last_read_outbox_message_id: last_message.as_ref().map_or(0, |m| m.id - 3),
        last_read_inbox_message_id: last_message
            .as_ref()
            .map_or(0, |m| m.id - i64::from(unread_count).min(MESSAGE_COUNT - 1)),
        last_message,
        unread_count,
        notification_settings,
        ..base
    }
}

/// The Pinned filter's answer: one message in the pinned chat, none elsewhere.
pub fn pinned_messages(chat_id: i64) -> Vec<Message> {
    if chat_id != PINNED_CHAT_ID {
        return Vec::new();
    }
    // A photo with a caption, so the card shows its thumbnail as in the design.
    let mut message = fixtures::message(chat_id, 1, "");
    message.content = media_content(chat_id, 2 * MEDIA_EVERY, &mut Dice(1));
    vec![message]
}

pub(super) fn history(chat_id: i64) -> Vec<Message> {
    let mut dice = Dice(chat_id.unsigned_abs() + 17);
    let now = glib::DateTime::now_local().map_or(0, |now| now.to_unix()) as i32;
    let mut date = now - 3 * 24 * 3600;
    let step = (3 * 24 * 3600 / MESSAGE_COUNT) as u64;
    let mut sender_id = chat_id;
    let mut is_outgoing = false;

    (1..=MESSAGE_COUNT)
        .map(|id| {
            date += 20 + dice.roll(2 * step) as i32;
            // Two of three messages continue the previous sender's group.
            if dice.roll(3) == 0 {
                is_outgoing = dice.roll(3) == 0;
                sender_id = synthetic_sender(chat_id, &mut dice);
            }
            let reply_to = (id > 10 && dice.roll(8) == 0).then(|| {
                MessageReplyTo::Message(MessageReplyToMessage {
                    chat_id,
                    message_id: id - 1 - dice.roll(8) as i64,
                    ..Default::default()
                })
            });
            let text = synthetic_text(&mut dice);

            let mut message = synthetic_message(MessageSeed {
                id,
                chat_id,
                sender_id,
                is_outgoing,
                date: date.min(now),
                reply_to,
                text,
            });
            if id % MEDIA_EVERY == 0 && has_media() {
                message.content = media_content(chat_id, id, &mut dice);
            }
            if id % REACTION_EVERY == 0 {
                message.interaction_info = Some(synthetic_interactions(&mut dice));
            }
            message
        })
        .collect()
}

/// Every this many messages is a photo, video, sticker, document or voice note (25%).
const MEDIA_EVERY: i64 = 4;
/// Every this many messages carries one to three reaction pills.
const REACTION_EVERY: i64 = 3;
const REACTION_EMOJIS: [&str; 6] = ["🔥", "😍", "👍", "❤️", "😂", "🎉"];

/// `GGRAM_BENCH_MEDIA=0` runs the same history without media, for comparing.
fn has_media() -> bool {
    std::env::var("GGRAM_BENCH_MEDIA").map_or(true, |value| value != "0")
}

/// Pictures the synthetic media messages point to, written once. TDLib isn't running, so
/// their files are local already and decode like real downloads.
struct MediaFiles {
    landscape: String,
    portrait: String,
    thumbnail: String,
    sticker: String,
}

fn media_files() -> &'static MediaFiles {
    static FILES: OnceLock<MediaFiles> = OnceLock::new();
    FILES.get_or_init(|| {
        let dir = std::env::temp_dir().join("ggram-bench-media");
        let _ = std::fs::create_dir_all(&dir);
        let write = |name: &str, width: i32, height: i32, format: &str| {
            let path = dir.join(name).to_string_lossy().into_owned();
            write_picture(&path, width, height, format);
            path
        };
        let files = MediaFiles {
            landscape: write("landscape.jpg", 1280, 960, "jpeg"),
            portrait: write("portrait.jpg", 960, 1280, "jpeg"),
            thumbnail: write("thumbnail.jpg", 320, 240, "jpeg"),
            sticker: write("sticker.png", 512, 512, "png"),
        };
        time_decode(&files.landscape);
        files
    })
}

/// A picture with detail, so the decode costs what a photo's does.
fn write_picture(path: &str, width: i32, height: i32, format: &str) {
    let Some(pixbuf) =
        gdk_pixbuf::Pixbuf::new(gdk_pixbuf::Colorspace::Rgb, false, 8, width, height)
    else {
        return;
    };
    for y in 0..height {
        for x in 0..width {
            let noise = (x.wrapping_mul(31) ^ y.wrapping_mul(17)) as u8;
            pixbuf.put_pixel(
                x as u32,
                y as u32,
                (x * 255 / width) as u8 ^ (noise & 15),
                (y * 255 / height) as u8,
                noise,
                255,
            );
        }
    }
    let _ = pixbuf.savev(path, format, &[]);
}

fn time_decode(path: &str) {
    // The first decode starts the loader; time the second of each.
    let _ = gdk_pixbuf::Pixbuf::from_file_at_scale(path, 432, 324, false);
    let start = Instant::now();
    let scaled = gdk_pixbuf::Pixbuf::from_file_at_scale(path, 432, 324, false);
    let at_scale = start.elapsed();
    let _ = gdk_pixbuf::Pixbuf::from_file(path);

    let start = Instant::now();
    let full = gdk_pixbuf::Pixbuf::from_file(path)
        .ok()
        .and_then(|p| p.scale_simple(432, 324, gdk_pixbuf::InterpType::Bilinear));
    let full_then_scale = start.elapsed();
    eprintln!(
        "decode 1280x960 -> 432x324: from_file_at_scale {at_scale:?} (ok: {}), \
         from_file + scale_simple {full_then_scale:?} (ok: {})",
        scaled.is_ok(),
        full.is_some()
    );
}

fn local_file(id: i64, path: &str, size: i64) -> tdlib_rs::types::File {
    tdlib_rs::types::File {
        id: i32::try_from(id).unwrap_or_default(),
        size,
        expected_size: size,
        local: tdlib_rs::types::LocalFile {
            path: path.into(),
            is_downloading_completed: true,
            downloaded_size: size,
            ..Default::default()
        },
        ..Default::default()
    }
}

fn remote_file(id: i64, size: i64) -> tdlib_rs::types::File {
    tdlib_rs::types::File {
        id: i32::try_from(id).unwrap_or_default(),
        size,
        expected_size: size,
        local: tdlib_rs::types::LocalFile {
            can_be_downloaded: true,
            ..Default::default()
        },
        ..Default::default()
    }
}

fn media_content(chat_id: i64, id: i64, dice: &mut Dice) -> MessageContent {
    use tdlib_rs::enums::{StickerFormat, StickerFullType, ThumbnailFormat};
    use tdlib_rs::types::{
        Document, MessageDocument, MessagePhoto, MessageSticker, MessageVideo, MessageVoiceNote,
        Photo, PhotoSize, Sticker, Thumbnail, Video, VoiceNote,
    };

    let files = media_files();
    let file_id = chat_id.abs() * 1000 + id;
    let photo = |path: &str, width: i32, height: i32, caption: FormattedText| {
        MessageContent::MessagePhoto(MessagePhoto {
            photo: Photo {
                has_stickers: false,
                minithumbnail: None,
                sizes: vec![PhotoSize {
                    r#type: "x".into(),
                    photo: local_file(file_id, path, 200_000),
                    width,
                    height,
                    progressive_sizes: Vec::new(),
                }],
            },
            caption,
            show_caption_above_media: false,
            has_spoiler: false,
            is_secret: false,
        })
    };

    match (id / MEDIA_EVERY) % 7 {
        0 => photo(&files.landscape, 1280, 960, plain_text("")),
        1 => photo(&files.portrait, 960, 1280, plain_text("")),
        2 => photo(&files.landscape, 1280, 960, synthetic_text(dice)),
        3 => MessageContent::MessageVideo(MessageVideo {
            video: Video {
                duration: 47,
                width: 1280,
                height: 720,
                file_name: "clip.mp4".into(),
                mime_type: "video/mp4".into(),
                thumbnail: Some(Thumbnail {
                    format: ThumbnailFormat::Jpeg,
                    width: 320,
                    height: 180,
                    file: local_file(file_id + 500, &files.thumbnail, 12_000),
                }),
                has_stickers: false,
                supports_streaming: true,
                minithumbnail: None,
                video: remote_file(file_id, 8_400_000),
            },
            alternative_videos: Vec::new(),
            storyboards: Vec::new(),
            cover: None,
            start_timestamp: 0,
            caption: plain_text(""),
            show_caption_above_media: false,
            has_spoiler: false,
            is_secret: false,
        }),
        4 => MessageContent::MessageSticker(MessageSticker {
            sticker: Sticker {
                id: file_id,
                set_id: 0,
                width: 512,
                height: 512,
                emoji: "🙂".into(),
                format: StickerFormat::Webp,
                full_type: StickerFullType::Regular(Default::default()),
                thumbnail: None,
                sticker: local_file(file_id, &files.sticker, 30_000),
            },
            is_premium: false,
        }),
        5 => MessageContent::MessageDocument(MessageDocument {
            document: Document {
                file_name: "report-2026.pdf".into(),
                mime_type: "application/pdf".into(),
                minithumbnail: None,
                thumbnail: None,
                document: remote_file(file_id, 2_400_000),
            },
            caption: plain_text(""),
        }),
        _ => MessageContent::MessageVoiceNote(MessageVoiceNote {
            voice_note: VoiceNote {
                duration: 12,
                waveform: {
                    let samples: Vec<u8> = (0..100u32)
                        .map(|i| (4 + (i * 7 + i / 3) % 26) as u8)
                        .collect();
                    gtk::glib::base64_encode(&crate::features::media::encode_waveform(&samples))
                        .into()
                },
                mime_type: "audio/ogg".into(),
                voice: remote_file(file_id, 40_000),
                ..Default::default()
            },
            caption: plain_text(""),
            is_listened: false,
        }),
    }
}

fn synthetic_sender(chat_id: i64, dice: &mut Dice) -> i64 {
    if chat_id > 0 {
        return chat_id;
    }
    GROUP_MEMBER_IDS.start + dice.roll(GROUP_MEMBER_IDS.count() as u64) as i64
}

fn synthetic_text(dice: &mut Dice) -> FormattedText {
    match dice.roll(20) {
        0..=9 => plain_text(dice.pick(&SHORT_TEXTS)),
        10..=14 => plain_text(dice.pick(&MEDIUM_TEXTS)),
        _ => long_post(dice),
    }
}

fn plain_text(text: &str) -> FormattedText {
    FormattedText {
        text: text.into(),
        entities: Vec::new(),
    }
}

fn long_post(dice: &mut Dice) -> FormattedText {
    let count = 3 + dice.roll(4);
    let paragraphs: Vec<&str> = (0..count).map(|_| dice.pick(&PARAGRAPHS)).collect();
    let body = paragraphs.join("\n\n");
    let heading_length = paragraphs[0].split_inclusive(['.', '!', '?']).next();
    let heading_length = heading_length.map_or(0, utf16_length);
    let text = format!("{body}\n\nMore: {LINK}");

    let entities = vec![
        TextEntity {
            offset: 0,
            length: heading_length,
            r#type: TextEntityType::Bold,
        },
        TextEntity {
            offset: utf16_length(&text) - utf16_length(LINK),
            length: utf16_length(LINK),
            r#type: TextEntityType::Url,
        },
    ];
    FormattedText { text, entities }
}

fn utf16_length(text: &str) -> i32 {
    text.encode_utf16().count() as i32
}

struct MessageSeed {
    id: i64,
    chat_id: i64,
    sender_id: i64,
    is_outgoing: bool,
    date: i32,
    reply_to: Option<MessageReplyTo>,
    text: FormattedText,
}

fn synthetic_interactions(dice: &mut Dice) -> MessageInteractionInfo {
    let first = dice.roll(REACTION_EMOJIS.len() as u64);
    let reactions = (0..1 + dice.roll(3))
        .map(|index| MessageReaction {
            r#type: ReactionType::Emoji(ReactionTypeEmoji {
                emoji: REACTION_EMOJIS[(first + index) % REACTION_EMOJIS.len()].into(),
            }),
            total_count: 1 + dice.roll(9) as i32,
            is_chosen: index == 0 && dice.roll(4) == 0,
            used_sender_id: None,
            recent_sender_ids: Vec::new(),
        })
        .collect();

    MessageInteractionInfo {
        reactions: Some(MessageReactions {
            reactions,
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn synthetic_message(seed: MessageSeed) -> Message {
    Message {
        sender_id: MessageSender::User(MessageSenderUser {
            user_id: seed.sender_id,
        }),
        is_outgoing: seed.is_outgoing,
        date: seed.date,
        edit_date: if seed.id % 9 == 0 { seed.date } else { 0 },
        reply_to: seed.reply_to,
        content: MessageContent::MessageText(MessageText {
            text: seed.text,
            link_preview: None,
            link_preview_options: None,
        }),
        ..fixtures::message(seed.chat_id, seed.id, "")
    }
}

#[derive(Clone, Copy)]
enum Action {
    Resize(i32),
    /// Opens a chat the way a click on its row does.
    Show(i64),
    Close,
    Scroll(Edge),
    /// Clicks the folder tab at this index: 0 is "All Chats".
    Folder(u32),
}

#[derive(Clone, Copy)]
enum Edge {
    Top,
    Bottom,
}

struct Step {
    /// Index into `Bench::scenarios`; `None` for setup steps that aren't timed.
    scenario: Option<usize>,
    action: Action,
    /// Wait for the frames to stop (animations, history pages) before the next step.
    /// Without it the next step starts right after the frame, like a pointer drag.
    waits_for_quiet: bool,
}

struct Frame {
    layout: Duration,
    total: Duration,
}

struct Scenario {
    title: &'static str,
    frames: Vec<Frame>,
}

struct Bench {
    window: adw::ApplicationWindow,
    input: relm4::Sender<AppMsg>,
    steps: std::vec::IntoIter<Step>,
    current: Option<Step>,
    scenarios: Vec<Scenario>,
    frame_start: Instant,
    /// End of the phase before layout: `before-paint`, or `update` when it ran.
    layout_start: Instant,
    layout: Duration,
    /// The frame ran a layout phase. Frames that only paint (a fading scrollbar) are
    /// not counted: they would dilute the percentiles.
    has_layout: bool,
    last_activity: Instant,
}

fn script(chat_ids: &[i64]) -> (Vec<Scenario>, Vec<Step>) {
    let mut scenarios = Vec::new();
    let mut steps = Vec::new();
    let filter = std::env::var("GGRAM_BENCH").unwrap_or_default();
    let mut add = |title: Option<&'static str>, actions: Vec<Action>, waits_for_quiet: bool| {
        if title.is_some_and(|title| !is_selected(title, &filter)) {
            return;
        }
        let scenario = title.map(|title| {
            scenarios.push(Scenario {
                title,
                frames: Vec::new(),
            });
            scenarios.len() - 1
        });
        steps.extend(actions.into_iter().map(|action| Step {
            scenario,
            action,
            waits_for_quiet,
        }));
    };
    // The way back visits other widths: GTK caches a row's height per width.
    let sweep = |from: i32, to: i32| -> Vec<Action> {
        let down = (to..=from).rev().step_by(RESIZE_STEP);
        let up = (to + RESIZE_STEP as i32 / 2..=from).step_by(RESIZE_STEP);
        down.chain(up).map(Action::Resize).collect()
    };
    let crossings = || -> Vec<Action> {
        let widths = [684, 764].into_iter().cycle();
        widths.take(16).map(Action::Resize).collect()
    };
    let group_chat = chat_ids.iter().copied().find(|&id| id < 0).unwrap_or(1);
    let opened: Vec<i64> = chat_ids.iter().copied().skip(1).take(8).collect();
    let show_all = || opened.iter().copied().map(Action::Show).collect();
    let show_and_close = || -> Vec<Action> {
        let pairs = opened.iter().map(|&id| [Action::Show(id), Action::Close]);
        pairs.flatten().collect()
    };
    // Tab 0 is "All Chats", then the folders in order.
    let switch_folders = || -> Vec<Action> {
        (0..4)
            .flat_map(|_| [Action::Folder(1), Action::Folder(0)])
            .collect()
    };

    // Scrolling to the top loads the next history page, until all of it is loaded.
    let mut open_group_chat = vec![Action::Resize(1500), Action::Show(group_chat)];
    open_group_chat.extend([Action::Scroll(Edge::Top); HISTORY_PAGES]);
    open_group_chat.push(Action::Scroll(Edge::Bottom));

    add(None, open_group_chat, true);
    add(Some("Resize, two panes"), sweep(1500, 744), false);
    add(Some("Cross breakpoint, chat open"), crossings(), true);
    add(None, vec![Action::Resize(588)], true);
    add(Some("Resize, collapsed, chat open"), sweep(588, 360), false);
    add(None, vec![Action::Close], true);
    add(Some("Resize, collapsed, chat list"), sweep(588, 360), false);
    add(Some("Cross breakpoint, chat list"), crossings(), true);
    add(None, vec![Action::Resize(400)], true);
    add(
        Some("Open chat and go back, collapsed"),
        show_and_close(),
        true,
    );
    add(None, vec![Action::Resize(1100)], true);
    add(Some("Switch chat, two panes"), show_all(), true);
    add(Some("Switch folder"), switch_folders(), true);

    (scenarios, steps)
}

/// `GGRAM_BENCH=layout` runs every scenario, any other value those whose title contains it.
fn is_selected(title: &str, filter: &str) -> bool {
    filter == "layout" || title.to_lowercase().contains(&filter.to_lowercase())
}

pub fn start(window: &adw::ApplicationWindow, input: &relm4::Sender<AppMsg>, chat_ids: &[i64]) {
    let (scenarios, steps) = script(chat_ids);
    // A blinking cursor animates with frames of its own, which would dilute the numbers.
    window.settings().set_gtk_cursor_blink(false);
    let now = Instant::now();
    let bench = Rc::new(RefCell::new(Bench {
        window: window.clone(),
        input: input.clone(),
        steps: steps.into_iter(),
        current: None,
        scenarios,
        frame_start: now,
        layout_start: now,
        layout: Duration::ZERO,
        has_layout: false,
        last_activity: now,
    }));

    window.connect_map(move |window| {
        let Some(clock) = window.frame_clock() else {
            return;
        };
        watch_frames(&clock, &bench);

        let bench = bench.clone();
        glib::timeout_add_local(POLL, move || bench.borrow_mut().poll());
    });
}

/// Times the layout phase of every frame: from the end of `update` (or `before-paint`)
/// to the end of `layout`. The handlers run after GTK's own, which do the work.
fn watch_frames(clock: &gdk::FrameClock, bench: &Rc<RefCell<Bench>>) {
    let on_phase = |signal: &str, on_emit: fn(&mut Bench)| {
        let bench = bench.clone();
        clock.connect_local(signal, true, move |_| {
            on_emit(&mut bench.borrow_mut());
            None
        });
    };

    on_phase("before-paint", |bench| {
        bench.frame_start = Instant::now();
        bench.layout_start = bench.frame_start;
        bench.layout = Duration::ZERO;
        bench.has_layout = false;
    });
    on_phase("update", |bench| bench.layout_start = Instant::now());
    on_phase("layout", |bench| {
        let now = Instant::now();
        bench.layout += now - bench.layout_start;
        bench.layout_start = now;
        bench.has_layout = true;
    });
    on_phase("after-paint", Bench::end_frame);
}

impl Bench {
    fn end_frame(&mut self) {
        let now = Instant::now();
        let frame = Frame {
            layout: self.layout,
            total: now - self.frame_start,
        };
        self.last_activity = now;

        let Some(step) = &self.current else {
            return;
        };
        if let Some(scenario) = step.scenario
            && self.has_layout
        {
            self.scenarios[scenario].frames.push(frame);
        }
        if !step.waits_for_quiet {
            self.advance();
        }
    }

    fn poll(&mut self) -> glib::ControlFlow {
        if self.last_activity.elapsed() < QUIET {
            return glib::ControlFlow::Continue;
        }
        self.advance()
    }

    fn advance(&mut self) -> glib::ControlFlow {
        self.current = self.steps.next();
        self.last_activity = Instant::now();
        let Some(step) = &self.current else {
            self.report();
            relm4::main_application().quit();
            return glib::ControlFlow::Break;
        };

        match step.action {
            Action::Resize(width) => self.window.set_default_size(width, WINDOW_HEIGHT),
            Action::Show(chat_id) => self.input.emit(AppMsg::ShowChat(chat_id)),
            Action::Close => self.input.emit(AppMsg::CloseChat),
            Action::Scroll(edge) => self.scroll_messages(edge),
            Action::Folder(index) => self.click_folder_tab(index),
        }
        glib::ControlFlow::Continue
    }

    fn click_folder_tab(&self, index: u32) {
        let Some(tabs) = find_with_class::<gtk::Box>(self.window.upcast_ref(), "folder-tabs")
        else {
            return;
        };
        let tab = tabs
            .observe_children()
            .item(index)
            .and_then(|tab| tab.downcast::<gtk::ToggleButton>().ok());
        if let Some(tab) = tab {
            tab.set_active(true);
        }
    }

    fn scroll_messages(&self, edge: Edge) {
        let Some(list) = find_message_list(self.window.upcast_ref()) else {
            return;
        };
        let position = match edge {
            Edge::Top => 0,
            Edge::Bottom => list
                .model()
                .map_or(0, |model| model.n_items().saturating_sub(1)),
        };
        list.scroll_to(position, gtk::ListScrollFlags::NONE, None);
    }

    fn report(&self) {
        println!(
            "\n{:<34} {:>6}  {:>26}  {:>26}",
            "scenario", "frames", "layout ms p50 / p95 / max", "frame ms p50 / p95 / max"
        );
        for scenario in &self.scenarios {
            let layout = percentiles(scenario.frames.iter().map(|frame| frame.layout));
            let total = percentiles(scenario.frames.iter().map(|frame| frame.total));
            println!(
                "{:<34} {:>6}  {layout:>26}  {total:>26}",
                scenario.title,
                scenario.frames.len()
            );
        }
        println!("(layout: the frame clock's layout phase. frame: all phases, Cairo renderer.)");
    }
}

pub(super) fn find_message_list(widget: &gtk::Widget) -> Option<gtk::ListView> {
    find_with_class(widget, "messages")
}

fn find_with_class<T: IsA<gtk::Widget>>(widget: &gtk::Widget, class: &str) -> Option<T> {
    if let Some(found) = widget.downcast_ref::<T>()
        && widget.has_css_class(class)
    {
        return Some(found.clone());
    }

    let mut child = widget.first_child();
    while let Some(widget) = child {
        if let Some(found) = find_with_class(&widget, class) {
            return Some(found);
        }
        child = widget.next_sibling();
    }
    None
}

fn percentiles(durations: impl Iterator<Item = Duration>) -> String {
    let mut sorted: Vec<f64> = durations.map(|d| d.as_secs_f64() * 1000.0).collect();
    sorted.sort_by(f64::total_cmp);
    let Some(&max) = sorted.last() else {
        return "-".into();
    };
    let at = |percent: usize| sorted[(sorted.len() * percent).div_ceil(100).saturating_sub(1)];

    format!("{:.1} / {:.1} / {max:.1}", at(50), at(95))
}
