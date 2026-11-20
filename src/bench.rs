//! Layout benchmark (`make bench`): the real window and components filled with synthetic
//! chats, no TDLib client. `GGRAM_BENCH=layout` runs all scenarios, `GGRAM_BENCH=cross`
//! only those with "cross" in the title. A script of resizes, breakpoint crossings
//! and chat openings runs against the frame clock; every frame's layout phase is timed and
//! printed as p50 / p95 / max per scenario.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use relm4::adw::prelude::*;
use relm4::gtk::{gdk, gdk_pixbuf, glib};
use relm4::{adw, gtk};
use tdlib_rs::enums::{
    ChatAvailableReactions, ChatList, ChatType, MessageContent, MessageReplyTo, MessageSender,
    TextEntityType, UserStatus, UserType,
};
use tdlib_rs::types::{
    Chat, ChatPosition, ChatTypeBasicGroup, ChatTypePrivate, FormattedText, Message,
    MessageReplyToMessage, MessageSenderUser, MessageText, TextEntity, User,
};

use crate::app::AppMsg;
use crate::td::Store;

const CHAT_COUNT: i64 = 100;
const MESSAGE_COUNT: i64 = 200;
const GROUP_MEMBER_IDS: std::ops::Range<i64> = 201..207;
const WINDOW_HEIGHT: i32 = 1000;
/// Pixels per frame of a simulated drag.
const RESIZE_STEP: usize = 12;
/// `MESSAGE_COUNT` in pages of the chat view's 50.
const HISTORY_PAGES: usize = 4;
/// How long TDLib takes to answer a history request from its local database.
pub const HISTORY_LATENCY: Duration = Duration::from_millis(15);
/// A step is over once no frame was drawn for this long.
const QUIET: Duration = Duration::from_millis(40);
const POLL: Duration = Duration::from_millis(5);

const FIRST_NAMES: [&str; 10] = [
    "Анна",
    "Дмитрий",
    "Olivia",
    "Сергей",
    "Екатерина",
    "Liam",
    "Мария",
    "Алексей",
    "Sophie",
    "Владимир",
];
const LAST_NAMES: [&str; 7] = [
    "Иванова",
    "Петров",
    "Schneider",
    "Кузнецов",
    "Смирнова",
    "O'Brien",
    "Волков",
];
const GROUP_TITLES: [&str; 6] = [
    "Команда разработки 🚀",
    "Семья",
    "GNOME Devs",
    "Походы и путешествия ⛰️",
    "Книжный клуб",
    "Rust Moscow",
];
const SHORT_TEXTS: [&str; 12] = [
    "Привет!",
    "Ок 👍",
    "Сейчас посмотрю",
    "Ha, nice one 😂",
    "Да, конечно",
    "Спасибо большое!",
    "Когда созвонимся?",
    "Я уже на месте",
    "+1",
    "Не уверен, надо подумать 🤔",
    "Sounds good to me",
    "Доброе утро ☀️",
];
const MEDIUM_TEXTS: [&str; 6] = [
    "Посмотрел твой пулреквест — в целом всё хорошо, но есть пара замечаний по обработке ошибок. Напишу комментарии вечером.",
    "Мы завтра собираемся в шесть у метро, потом идём в тот грузинский ресторан. Ты с нами? 🍷",
    "I pushed the fix to the branch, could you take another look when you have a minute? The tests pass locally.",
    "Напоминаю, что в пятницу дедлайн по отчёту. Если нужна помощь с графиками — пишите, я сегодня до семи на связи.",
    "Кстати, вышла новая версия библиотеки, там наконец починили утечку памяти при большом количестве строк в списке 🎉",
    "Поезд прибывает в 14:35 на третий путь, вагон седьмой. Встретишь? Чемодан тяжёлый 🧳",
];
const PARAGRAPHS: [&str; 6] = [
    "Друзья, делюсь итогами недели 📊 Мы закрыли почти все задачи из спринта, остались только две, связанные с производительностью интерфейса при изменении размера окна.",
    "Главная проблема оказалась в том, что текст каждого сообщения измерялся заново на каждом кадре. Для длинных постов с эмодзи 😅 и ссылками это особенно дорого: шейпинг кириллицы и цветных глифов занимает миллисекунды.",
    "Что мы попробовали: кэширование размеров, ограничение ширины колонки, отложенную загрузку аватаров и вставку страниц истории одним вызовом. Каждое изменение дало немного, но в сумме кадры всё ещё проседали до сотен миллисекунд ⏱️",
    "План на следующую неделю такой. Во-первых, написать воспроизводимый бенчмарк, чтобы не гадать. Во-вторых, найти настоящую причину по исходникам GTK и libadwaita. В-третьих, переписать проблемную часть с нуля ✍️",
    "Если у кого-то есть идеи или опыт с похожими задачами — пишите в комментариях или лично. Любая помощь пригодится, особенно от тех, кто уже работал со списками на сотни строк 🙏",
    "И напоследок: не забудьте обновить зависимости и прогнать проверки перед слиянием. Спасибо всем за работу, вы лучшие! 💪🔥",
];
const LINK: &str = "https://gitlab.gnome.org/GNOME/gtk/-/blob/main/gtk/gtklistbase.c";

pub fn is_enabled() -> bool {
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

/// Fills the store with synthetic chats and users; returns the chat ids, newest first.
pub fn fill_store(store: &mut Store) -> Vec<i64> {
    let user_ids = (1..=CHAT_COUNT).chain(GROUP_MEMBER_IDS);
    store
        .users
        .extend(user_ids.map(|id| (id, synthetic_user(id))));

    let chats: Vec<Chat> = (1..=CHAT_COUNT).map(synthetic_chat).collect();
    let ids = chats.iter().map(|chat| chat.id).collect();
    store
        .chats
        .extend(chats.into_iter().map(|chat| (chat.id, chat)));
    ids
}

/// A `get_chat_history` page: up to `limit` messages older than `from_message_id`
/// (0 = from the newest), newest first. Negative offsets (newer pages) are empty.
pub fn history_page(chat_id: i64, from_message_id: i64, offset: i32, limit: i32) -> Vec<Message> {
    if offset < 0 {
        return Vec::new();
    }

    history(chat_id)
        .into_iter()
        .rev()
        .filter(|message| from_message_id == 0 || message.id < from_message_id)
        .take(usize::try_from(limit).unwrap_or_default())
        .collect()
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
        id,
        first_name: dice.pick(&FIRST_NAMES).into(),
        last_name: dice.pick(&LAST_NAMES).into(),
        usernames: None,
        phone_number: String::new(),
        status,
        profile_photo: None,
        accent_color_id: (id % 7) as i32,
        background_custom_emoji_id: 0,
        upgraded_gift_colors: None,
        profile_accent_color_id: 0,
        profile_background_custom_emoji_id: 0,
        emoji_status: None,
        is_contact: true,
        is_mutual_contact: true,
        is_close_friend: false,
        verification_status: None,
        is_premium: false,
        is_support: false,
        restriction_info: None,
        active_story_state: None,
        restricts_new_chats: false,
        paid_message_star_count: 0,
        have_access: true,
        r#type: UserType::Regular,
        language_code: String::new(),
        added_to_attachment_menu: false,
    }
}

fn synthetic_chat(index: i64) -> Chat {
    let (id, r#type, title) = if is_group_chat(index) {
        let title = GROUP_TITLES[(index as usize / 3) % GROUP_TITLES.len()];
        let r#type = ChatType::BasicGroup(ChatTypeBasicGroup {
            basic_group_id: index,
        });
        (-index, r#type, format!("{title} {index}"))
    } else {
        let user = synthetic_user(index);
        let r#type = ChatType::Private(ChatTypePrivate { user_id: index });
        (
            index,
            r#type,
            format!("{} {}", user.first_name, user.last_name),
        )
    };
    let last_message = history(id).pop();
    let mut notification_settings = tdlib_rs::types::ChatNotificationSettings::default();
    if index % 5 == 0 {
        notification_settings.mute_for = i32::MAX;
    }

    Chat {
        id,
        r#type,
        title,
        photo: None,
        accent_color_id: (index % 7) as i32,
        background_custom_emoji_id: 0,
        upgraded_gift_colors: None,
        profile_accent_color_id: 0,
        profile_background_custom_emoji_id: 0,
        permissions: Default::default(),
        positions: vec![ChatPosition {
            list: ChatList::Main,
            order: last_message.as_ref().map_or(1, |m| i64::from(m.date)),
            is_pinned: false,
            source: None,
        }],
        last_read_outbox_message_id: last_message.as_ref().map_or(0, |m| m.id - 3),
        last_message,
        chat_lists: vec![ChatList::Main],
        message_sender_id: None,
        block_list: None,
        has_protected_content: false,
        is_translatable: false,
        is_marked_as_unread: false,
        view_as_topics: false,
        has_scheduled_messages: false,
        can_be_deleted_only_for_self: true,
        can_be_deleted_for_all_users: true,
        can_be_reported: false,
        default_disable_notification: false,
        unread_count: if index % 4 == 0 { index as i32 * 3 } else { 0 },
        last_read_inbox_message_id: 0,
        unread_mention_count: 0,
        unread_reaction_count: 0,
        notification_settings,
        available_reactions: ChatAvailableReactions::All(Default::default()),
        message_auto_delete_time: 0,
        emoji_status: None,
        background: None,
        theme: None,
        action_bar: None,
        business_bot_manage_bar: None,
        video_chat: Default::default(),
        pending_join_requests: None,
        reply_markup_message_id: 0,
        draft_message: None,
        client_data: String::new(),
    }
}

/// The whole history of a chat, oldest first: short replies, a few sentences, and long
/// multi-paragraph posts with emoji and a link.
fn history(chat_id: i64) -> Vec<Message> {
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
            message
        })
        .collect()
}

/// Every this many messages is a photo, video, sticker, document or voice note (25%).
const MEDIA_EVERY: i64 = 4;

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

/// Prints how long a 1280 x 960 photo takes to decode for a 432 x 324 bubble, two ways.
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
                waveform:
                    "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="
                        .into(),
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

/// Three to six paragraphs: a bold first sentence and a link at the end.
fn long_post(dice: &mut Dice) -> FormattedText {
    let count = 3 + dice.roll(4);
    let paragraphs: Vec<&str> = (0..count).map(|_| dice.pick(&PARAGRAPHS)).collect();
    let body = paragraphs.join("\n\n");
    let heading_length = paragraphs[0].split_inclusive(['.', '!', '?']).next();
    let heading_length = heading_length.map_or(0, utf16_length);
    let text = format!("{body}\n\nПодробнее: {LINK}");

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

fn synthetic_message(seed: MessageSeed) -> Message {
    Message {
        id: seed.id,
        sender_id: MessageSender::User(MessageSenderUser {
            user_id: seed.sender_id,
        }),
        chat_id: seed.chat_id,
        sending_state: None,
        scheduling_state: None,
        is_outgoing: seed.is_outgoing,
        is_pinned: false,
        is_from_offline: false,
        can_be_saved: true,
        has_timestamped_media: false,
        is_channel_post: false,
        is_paid_star_suggested_post: false,
        is_paid_ton_suggested_post: false,
        contains_unread_mention: false,
        date: seed.date,
        edit_date: if seed.id % 9 == 0 { seed.date } else { 0 },
        forward_info: None,
        import_info: None,
        interaction_info: None,
        unread_reactions: Vec::new(),
        fact_check: None,
        suggested_post_info: None,
        reply_to: seed.reply_to,
        topic_id: None,
        self_destruct_type: None,
        self_destruct_in: 0.0,
        auto_delete_in: 0.0,
        via_bot_user_id: 0,
        sender_business_bot_user_id: 0,
        sender_boost_count: 0,
        paid_message_star_count: 0,
        author_signature: String::new(),
        media_album_id: 0,
        effect_id: 0,
        restriction_info: None,
        summary_language_code: String::new(),
        content: MessageContent::MessageText(MessageText {
            text: seed.text,
            link_preview: None,
            link_preview_options: None,
        }),
        reply_markup: None,
    }
}

// ---- Script --------------------------------------------------------------------------

#[derive(Clone, Copy)]
enum Action {
    Resize(i32),
    /// Opens a chat the way a click on its row does.
    Show(i64),
    /// Back to the list (Escape).
    Close,
    /// Scrolls the message list to an end.
    Scroll(Edge),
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

/// Builds the script. Widths cross the 600 px breakpoint of the split view.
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
        let widths = [560, 640].into_iter().cycle();
        widths.take(16).map(Action::Resize).collect()
    };
    let group_chat = chat_ids.iter().copied().find(|&id| id < 0).unwrap_or(1);
    let opened: Vec<i64> = chat_ids.iter().copied().skip(1).take(8).collect();
    let show_all = || opened.iter().copied().map(Action::Show).collect();
    let show_and_close = || -> Vec<Action> {
        let pairs = opened.iter().map(|&id| [Action::Show(id), Action::Close]);
        pairs.flatten().collect()
    };

    // Scrolling to the top loads the next history page, until all of it is loaded.
    let mut open_group_chat = vec![Action::Resize(1500), Action::Show(group_chat)];
    open_group_chat.extend([Action::Scroll(Edge::Top); HISTORY_PAGES]);
    open_group_chat.push(Action::Scroll(Edge::Bottom));

    add(None, open_group_chat, true);
    add(Some("Resize, two panes"), sweep(1500, 620), false);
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

    (scenarios, steps)
}

/// `GGRAM_BENCH=layout` runs every scenario, any other value those whose title contains it.
fn is_selected(title: &str, filter: &str) -> bool {
    filter == "layout" || title.to_lowercase().contains(&filter.to_lowercase())
}

/// Starts the benchmark once the window is on screen.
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

    /// Timer fallback: moves on when the frames have stopped.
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
        }
        glib::ControlFlow::Continue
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

/// The history `ListView`, found by its CSS class.
fn find_message_list(widget: &gtk::Widget) -> Option<gtk::ListView> {
    if let Some(list) = widget.downcast_ref::<gtk::ListView>()
        && list.has_css_class("messages")
    {
        return Some(list.clone());
    }

    let mut child = widget.first_child();
    while let Some(widget) = child {
        if let Some(list) = find_message_list(&widget) {
            return Some(list);
        }
        child = widget.next_sibling();
    }
    None
}

/// "p50 / p95 / max" in milliseconds.
fn percentiles(durations: impl Iterator<Item = Duration>) -> String {
    let mut sorted: Vec<f64> = durations.map(|d| d.as_secs_f64() * 1000.0).collect();
    sorted.sort_by(f64::total_cmp);
    let Some(&max) = sorted.last() else {
        return "-".into();
    };
    let at = |percent: usize| sorted[(sorted.len() * percent).div_ceil(100).saturating_sub(1)];

    format!("{:.1} / {:.1} / {max:.1}", at(50), at(95))
}
