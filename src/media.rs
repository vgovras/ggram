//! Media in messages (Unigram's `Controls/Messages/Content`): what a message's media looks
//! like, the registry of TDLib file states, and decoded textures sized for display.
//!
//! Everything here runs on the main thread except the image decode, which runs on GIO's
//! blocking pool. A texture is always decoded to exactly the size the row reserves, so a
//! thumbnail swapped for the real image never changes a row's size.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use relm4::gtk::gdk_pixbuf::Pixbuf;
use relm4::gtk::{self, gdk, gio, glib, prelude::*};
use tdlib_rs::enums::{self, MessageContent, StickerFormat};
use tdlib_rs::functions;
use tdlib_rs::types::{File, PhotoSize};

use crate::libs::textures::{self, TextureCache};
use crate::td;

/// Photos, videos and animations never grow past this, like Unigram's `TelegramMediaMax*`.
const MEDIA_MAX: i32 = 432;
const MEDIA_MIN: i32 = 96;
const STICKER_MAX: i32 = 224;
const VIDEO_NOTE_SIZE: i32 = 224;
/// Size of a media without dimensions.
const FALLBACK_SIZE: (i32, i32) = (320, 200);
/// Thumbnails go first; a download the user asks for goes before everything.
const THUMBNAIL_PRIORITY: i32 = 1;
pub const USER_PRIORITY: i32 = 30;
/// Voice notes up to this size download by themselves.
const VOICE_AUTO_DOWNLOAD: i64 = 512 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaKind {
    Photo,
    Video,
    Animation,
    VideoNote,
    Sticker,
    Document,
    Audio,
    VoiceNote,
}

impl MediaKind {
    /// Shown as a picture with overlays; the others are cards.
    pub fn is_visual(self) -> bool {
        !matches!(self, Self::Document | Self::Audio | Self::VoiceNote)
    }
}

/// The media of a message, as plain data a row can keep. Files are snapshots: the live
/// state comes from [`latest`].
#[derive(Clone, Debug)]
pub struct Media {
    pub kind: MediaKind,
    /// Size of the picture, final before anything is downloaded.
    pub size: (i32, i32),
    /// The file the user opens: the biggest photo, the video, the document.
    pub file: File,
    /// The file the picture shows: a photo size, a video thumbnail, a sticker.
    pub image: Option<File>,
    /// Decoded minithumbnail (a tiny JPEG), the placeholder until `image` is local.
    pub mini: Option<Vec<u8>>,
    pub duration: i32,
    /// Card title (file name, track, "Voice message").
    pub title: String,
    /// Card subtitle (size, duration).
    pub detail: String,
    pub waveform: Vec<u8>,
}

/// What a click on the media's button does next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaState {
    Download,
    Active,
    Open,
}

pub fn media_state(file: &File) -> MediaState {
    if file.local.is_downloading_completed {
        MediaState::Open
    } else if file.local.is_downloading_active || file.remote.is_uploading_active {
        MediaState::Active
    } else {
        MediaState::Download
    }
}

/// Download (or upload) progress, 0 to 1.
pub fn progress(file: &File) -> f64 {
    let total = file.size.max(file.expected_size);
    if total <= 0 {
        return 0.0;
    }

    let done = if file.remote.is_uploading_active {
        file.remote.uploaded_size
    } else {
        file.local.downloaded_size
    };
    (done as f64 / total as f64).clamp(0.0, 1.0)
}

/// Builds a message's media; `None` for text and everything ggram shows as text.
pub fn media_of(content: &MessageContent) -> Option<Media> {
    match content {
        MessageContent::MessagePhoto(m) => {
            let sizes = &m.photo.sizes;
            let biggest = sizes.last()?;
            let size = media_size(biggest.width, biggest.height);
            let shown = photo_size_for(sizes, size.0)?;
            Some(Media {
                image: Some(shown.photo.clone()),
                mini: mini(m.photo.minithumbnail.as_ref()),
                ..base(MediaKind::Photo, size, &biggest.photo)
            })
        }
        MessageContent::MessageVideo(m) => {
            let v = &m.video;
            Some(Media {
                image: v.thumbnail.as_ref().map(|t| t.file.clone()),
                mini: mini(v.minithumbnail.as_ref()),
                duration: v.duration,
                title: v.file_name.clone(),
                detail: format_file_size(v.video.size),
                ..base(MediaKind::Video, media_size(v.width, v.height), &v.video)
            })
        }
        MessageContent::MessageAnimation(m) => {
            let a = &m.animation;
            Some(Media {
                image: a.thumbnail.as_ref().map(|t| t.file.clone()),
                mini: mini(a.minithumbnail.as_ref()),
                duration: a.duration,
                title: a.file_name.clone(),
                detail: format_file_size(a.animation.size),
                ..base(
                    MediaKind::Animation,
                    media_size(a.width, a.height),
                    &a.animation,
                )
            })
        }
        MessageContent::MessageVideoNote(m) => {
            let v = &m.video_note;
            Some(Media {
                image: v.thumbnail.as_ref().map(|t| t.file.clone()),
                mini: mini(v.minithumbnail.as_ref()),
                duration: v.duration,
                ..base(
                    MediaKind::VideoNote,
                    (VIDEO_NOTE_SIZE, VIDEO_NOTE_SIZE),
                    &v.video,
                )
            })
        }
        MessageContent::MessageSticker(m) => {
            let s = &m.sticker;
            // Animated stickers (TGS, WebM) show their static thumbnail in phase 1.
            let image = match s.format {
                StickerFormat::Webp => Some(s.sticker.clone()),
                _ => s.thumbnail.as_ref().map(|t| t.file.clone()),
            };
            Some(Media {
                image,
                ..base(
                    MediaKind::Sticker,
                    fit_box(s.width, s.height, STICKER_MAX),
                    &s.sticker,
                )
            })
        }
        MessageContent::MessageDocument(m) => {
            let d = &m.document;
            Some(Media {
                title: d.file_name.clone(),
                detail: format_file_size(d.document.size),
                ..base(MediaKind::Document, (0, 0), &d.document)
            })
        }
        MessageContent::MessageAudio(m) => {
            let a = &m.audio;
            let title = match (a.performer.is_empty(), a.title.is_empty()) {
                (_, true) => a.file_name.clone(),
                (true, false) => a.title.clone(),
                (false, false) => format!("{} – {}", a.performer, a.title),
            };
            Some(Media {
                duration: a.duration,
                title,
                detail: format!(
                    "{}, {}",
                    format_duration(a.duration),
                    format_file_size(a.audio.size)
                ),
                ..base(MediaKind::Audio, (0, 0), &a.audio)
            })
        }
        MessageContent::MessageVoiceNote(m) => {
            let v = &m.voice_note;
            Some(Media {
                duration: v.duration,
                title: "Voice message".into(),
                detail: format_duration(v.duration),
                waveform: decode_waveform(&v.waveform),
                ..base(MediaKind::VoiceNote, (0, 0), &v.voice)
            })
        }
        _ => None,
    }
}

fn base(kind: MediaKind, size: (i32, i32), file: &File) -> Media {
    Media {
        kind,
        size,
        file: file.clone(),
        image: None,
        mini: None,
        duration: 0,
        title: String::new(),
        detail: String::new(),
        waveform: Vec::new(),
    }
}

fn mini(thumbnail: Option<&tdlib_rs::types::Minithumbnail>) -> Option<Vec<u8>> {
    let bytes = glib::base64_decode(&thumbnail?.data);
    (!bytes.is_empty()).then_some(bytes)
}

/// Whether a voice note downloads without a click.
pub fn auto_downloads(media: &Media) -> bool {
    media.kind == MediaKind::VoiceNote && media.file.size <= VOICE_AUTO_DOWNLOAD
}

// ---- Pure helpers ------------------------------------------------------------------

/// The picture size of a photo, video or animation: the source size, scaled down to fit
/// 432 × 432, then raised to at least 96 × 96 (Unigram's `AspectView`).
pub fn media_size(width: i32, height: i32) -> (i32, i32) {
    if width <= 0 || height <= 0 {
        return FALLBACK_SIZE;
    }

    let (mut w, mut h) = (f64::from(width), f64::from(height));
    let max = f64::from(MEDIA_MAX);
    if w > max || h > max {
        let ratio = (max / w).min(max / h);
        (w, h) = (w * ratio, h * ratio);
    }

    let min = f64::from(MEDIA_MIN);
    (w.max(min).round() as i32, h.max(min).round() as i32)
}

/// A sticker: scaled down to fit a `max` square, keeping its aspect ratio.
pub fn fit_box(width: i32, height: i32, max: i32) -> (i32, i32) {
    if width <= 0 || height <= 0 {
        return (max, max);
    }

    let ratio = (f64::from(max) / f64::from(width))
        .min(f64::from(max) / f64::from(height))
        .min(1.0);
    (
        (f64::from(width) * ratio).round() as i32,
        (f64::from(height) * ratio).round() as i32,
    )
}

/// The smallest photo size at least `width` wide, else the biggest one.
pub fn photo_size_for(sizes: &[PhotoSize], width: i32) -> Option<&PhotoSize> {
    sizes
        .iter()
        .find(|size| size.width >= width)
        .or_else(|| sizes.last())
}

/// "0:05", "1:05", "1:02:03".
pub fn format_duration(seconds: i32) -> String {
    let seconds = seconds.max(0);
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);

    if hours > 0 {
        return format!("{hours}:{minutes:02}:{seconds:02}");
    }
    format!("{minutes}:{seconds:02}")
}

/// "512 B", "1.5 KB", "3.2 MB".
pub fn format_file_size(bytes: i64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];

    let mut value = bytes.max(0) as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }

    if unit == 0 {
        return format!("{} {}", value as i64, UNITS[0]);
    }
    format!("{value:.1} {}", UNITS[unit])
}

/// A voice note's waveform: base64 text of 5-bit samples, 0 to 31.
pub fn decode_waveform(encoded: &str) -> Vec<u8> {
    unpack_waveform(&glib::base64_decode(encoded))
}

fn unpack_waveform(bytes: &[u8]) -> Vec<u8> {
    (0..bytes.len() * 8 / 5)
        .map(|index| {
            let bit = index * 5;
            let low = u16::from(bytes[bit / 8]);
            let high = u16::from(bytes.get(bit / 8 + 1).copied().unwrap_or(0));
            (((high << 8 | low) >> (bit % 8)) & 31) as u8
        })
        .collect()
}

// ---- File registry -----------------------------------------------------------------

type Watcher = Rc<dyn Fn(&File)>;

thread_local! {
    /// The last state TDLib reported for each file.
    static FILES: RefCell<HashMap<i32, File>> = RefCell::default();
    static WATCHERS: RefCell<HashMap<i32, Vec<(u64, Watcher)>>> = RefCell::default();
    static NEXT_TOKEN: Cell<u64> = const { Cell::new(1) };
    /// Files the user asked for: scrolling away must not cancel them.
    static REQUESTED: RefCell<HashSet<i32>> = RefCell::default();
    static TEXTURES: TextureCache<TextureKey> = TextureCache::new(TEXTURE_CACHE_BYTES);
}

/// `Update::File`: stores the state and tells the rows watching that file.
pub fn file_updated(file: File) {
    let id = file.id;
    FILES.with_borrow_mut(|files| files.insert(id, file.clone()));
    notify(&file);
}

fn notify(file: &File) {
    let watchers: Vec<Watcher> = WATCHERS.with_borrow(|watchers| {
        watchers
            .get(&file.id)
            .map(|list| list.iter().map(|(_, watcher)| watcher.clone()).collect())
            .unwrap_or_default()
    });
    watchers.iter().for_each(|watcher| watcher(file));
}

/// Tells the watchers of `file` its state changed, e.g. a voice note started playing.
pub fn touch(file: &File) {
    notify(&latest(file));
}

/// The freshest state known for a file the row holds a snapshot of.
pub fn latest(file: &File) -> File {
    FILES
        .with_borrow(|files| files.get(&file.id).cloned())
        .unwrap_or_else(|| file.clone())
}

/// A row's interest in a file. While it lives, `on_change` runs for every update of the
/// file. Dropping it, when the row is unbound or rebound, stops that, and a download nobody
/// asked for and nobody shows any more is cancelled.
pub struct Watch {
    file_id: i32,
    token: u64,
    /// The file was local already: there is no download to cancel.
    is_local: bool,
}

impl Drop for Watch {
    fn drop(&mut self) {
        let is_last = WATCHERS.with_borrow_mut(|watchers| {
            let Some(list) = watchers.get_mut(&self.file_id) else {
                return false;
            };
            list.retain(|(token, _)| *token != self.token);
            let is_empty = list.is_empty();
            if is_empty {
                watchers.remove(&self.file_id);
            }
            is_empty
        });
        if !is_last
            || self.is_local
            || REQUESTED.with_borrow(|requested| requested.contains(&self.file_id))
        {
            return;
        }

        let file_id = self.file_id;
        relm4::spawn(async move {
            let _ = functions::cancel_download_file(file_id, true, td::client_id()).await;
        });
    }
}

pub fn watch(file: &File, on_change: impl Fn(&File) + 'static) -> Watch {
    let token = NEXT_TOKEN.replace(NEXT_TOKEN.get() + 1);
    WATCHERS.with_borrow_mut(|watchers| {
        watchers
            .entry(file.id)
            .or_default()
            .push((token, Rc::new(on_change)));
    });
    Watch {
        file_id: file.id,
        token,
        is_local: latest(file).local.is_downloading_completed,
    }
}

/// Starts a download the user asked for; progress arrives through `file_updated`.
pub fn download(file: &File) {
    let id = file.id;
    REQUESTED.with_borrow_mut(|requested| requested.insert(id));
    relm4::spawn(async move {
        let _ = functions::download_file(id, USER_PRIORITY, 0, 0, false, td::client_id()).await;
    });
}

pub fn cancel(file: &File) {
    let id = file.id;
    REQUESTED.with_borrow_mut(|requested| requested.remove(&id));
    relm4::spawn(async move {
        let _ = functions::cancel_download_file(id, false, td::client_id()).await;
    });
}

/// Log out: forget every file and texture.
pub fn clear() {
    FILES.with_borrow_mut(HashMap::clear);
    WATCHERS.with_borrow_mut(HashMap::clear);
    REQUESTED.with_borrow_mut(HashSet::clear);
    TEXTURES.with(TextureCache::clear);
}

// ---- Textures ----------------------------------------------------------------------

/// Decoded pictures kept for scrolling back: about 170 pictures of 432 x 432.
const TEXTURE_CACHE_BYTES: usize = 128 * 1024 * 1024;

#[derive(Clone, PartialEq, Eq, Hash)]
enum Source {
    File(i32),
    Mini(u64),
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct TextureKey {
    source: Source,
    size: (i32, i32),
}

/// The picture of a file at exactly `size`, covering it. Returns it when it is decoded
/// already; otherwise starts the download (thumbnail priority) and the decode on a worker
/// thread and calls `on_ready` once the texture is cached.
pub fn texture(
    file: &File,
    size: (i32, i32),
    on_ready: impl FnOnce() + 'static,
) -> Option<gdk::Texture> {
    let key = TextureKey {
        source: Source::File(file.id),
        size,
    };
    if let Some(texture) = TEXTURES.with(|cache| cache.get(&key)) {
        return Some(texture);
    }

    let file = latest(file);
    let local_path = file
        .local
        .is_downloading_completed
        .then(|| file.local.path.clone());
    let decode = async move {
        let path = match local_path {
            Some(path) => path,
            None => download_now(file.id).await?,
        };
        textures::decode_file(path, size).await
    };
    TEXTURES.with(|cache| cache.load(key, decode, on_ready));
    None
}

/// The minithumbnail, scaled up to `size`.
pub fn mini_texture(
    bytes: &[u8],
    size: (i32, i32),
    on_ready: impl FnOnce() + 'static,
) -> Option<gdk::Texture> {
    let hash = bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    });
    let key = TextureKey {
        source: Source::Mini(hash),
        size,
    };
    if let Some(texture) = TEXTURES.with(|cache| cache.get(&key)) {
        return Some(texture);
    }

    let bytes = bytes.to_vec();
    TEXTURES.with(|cache| cache.load(key, textures::decode_bytes(bytes, size), on_ready));
    None
}

/// Waits for TDLib to finish the download and returns the local path.
async fn download_now(file_id: i32) -> Option<String> {
    let result =
        functions::download_file(file_id, THUMBNAIL_PRIORITY, 0, 0, true, td::client_id()).await;
    let Ok(enums::File::File(file)) = result else {
        return None;
    };
    file.local
        .is_downloading_completed
        .then_some(file.local.path)
}

/// A picture that fits `max`, decoded for the viewer. Not cached.
pub async fn decode_fit(path: String, max: (i32, i32)) -> Option<gdk::Texture> {
    gio::spawn_blocking(move || {
        let (width, height) = Pixbuf::file_info(&path).map(|(_, w, h)| (w, h))?;
        let ratio = (f64::from(max.0) / f64::from(width))
            .min(f64::from(max.1) / f64::from(height))
            .min(1.0);
        let pixbuf = Pixbuf::from_file_at_scale(
            &path,
            ((f64::from(width) * ratio) as i32).max(1),
            ((f64::from(height) * ratio) as i32).max(1),
            false,
        )
        .ok()?;
        Some(textures::texture_from_pixbuf(&pixbuf))
    })
    .await
    .ok()
    .flatten()
}

/// An empty paintable that only reports `size`: the picture's natural size before any
/// texture is known.
pub fn placeholder(size: (i32, i32)) -> gdk::Paintable {
    gdk::Paintable::new_empty(size.0, size.1)
}

// ---- Audio -------------------------------------------------------------------------

thread_local! {
    /// The voice note or track playing now: one at a time.
    static PLAYER: RefCell<Option<(File, gtk::MediaFile)>> = const { RefCell::new(None) };
}

/// A stream for a local audio or video file. When GTK's backend can't play it (a missing
/// codec), the file opens in the default application and `on_failed` runs.
pub fn open_stream(
    path: &str,
    window: Option<gtk::Window>,
    on_failed: impl Fn() + 'static,
) -> gtk::MediaFile {
    let stream = gtk::MediaFile::for_filename(path);
    let path = path.to_owned();
    stream.connect_error_notify(move |stream| {
        if stream.error().is_none() {
            return;
        }
        on_failed();
        open_with_default_app(window.as_ref(), &path);
    });
    stream
}

pub fn open_with_default_app(window: Option<&gtk::Window>, path: &str) {
    let launcher = gtk::FileLauncher::new(Some(&gio::File::for_path(path)));
    launcher.launch(window, gio::Cancellable::NONE, |_| {});
}

pub fn is_playing(file: &File) -> bool {
    PLAYER.with_borrow(|player| {
        player
            .as_ref()
            .is_some_and(|(playing, stream)| playing.id == file.id && stream.is_playing())
    })
}

/// Plays the local file, or pauses it when it is the one playing. Starting another one
/// stops the first. Returns the files whose rows need a refresh.
pub fn toggle_play(file: &File) -> Vec<File> {
    let file = latest(file);
    let mut changed = vec![file.clone()];

    PLAYER.with_borrow_mut(|player| {
        if let Some((playing, stream)) = player.as_ref()
            && playing.id == file.id
        {
            stream.set_playing(!stream.is_playing());
            return;
        }

        if let Some((previous, stream)) = player.take() {
            stream.set_playing(false);
            changed.push(previous);
        }
        let notified = file.clone();
        let failed = file.clone();
        let stream = open_stream(&file.local.path, None, move || notify(&latest(&failed)));
        // The end of the track pauses it: its row goes back to the play icon.
        stream.connect_playing_notify(move |_| notify(&latest(&notified)));
        stream.set_playing(true);
        *player = Some((file, stream));
    });
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_is_scaled_down_and_raised_to_the_minimum() {
        assert_eq!(media_size(800, 600), (432, 324));
        assert_eq!(media_size(600, 1200), (216, 432));
        assert_eq!(media_size(300, 200), (300, 200));
        assert_eq!(media_size(2000, 100), (432, 96));
        assert_eq!(media_size(40, 40), (96, 96));
        assert_eq!(media_size(0, 0), FALLBACK_SIZE);
    }

    #[test]
    fn stickers_fit_the_square_and_never_grow() {
        assert_eq!(fit_box(512, 512, 224), (224, 224));
        assert_eq!(fit_box(512, 256, 224), (224, 112));
        assert_eq!(fit_box(100, 80, 224), (100, 80));
        assert_eq!(fit_box(0, 0, 224), (224, 224));
    }

    #[test]
    fn photo_size_is_the_smallest_that_is_wide_enough() {
        let size = |width| PhotoSize {
            width,
            ..Default::default()
        };
        let sizes = [size(90), size(320), size(800), size(1280)];

        assert_eq!(photo_size_for(&sizes, 300).map(|s| s.width), Some(320));
        assert_eq!(photo_size_for(&sizes, 432).map(|s| s.width), Some(800));
        assert_eq!(photo_size_for(&sizes, 5000).map(|s| s.width), Some(1280));
        assert!(photo_size_for(&[], 100).is_none());
    }

    #[test]
    fn durations_and_sizes_read_like_telegram() {
        assert_eq!(format_duration(5), "0:05");
        assert_eq!(format_duration(65), "1:05");
        assert_eq!(format_duration(3723), "1:02:03");
        assert_eq!(format_file_size(512), "512 B");
        assert_eq!(format_file_size(1536), "1.5 KB");
        assert_eq!(format_file_size(3 * 1024 * 1024 + 200 * 1024), "3.2 MB");
    }

    #[test]
    fn waveform_unpacks_five_bit_samples() {
        // 0b00000_00001, 0b00010_00011 … packed little-endian, 5 bits at a time.
        let bytes = [0b0010_0001, 0b1000_1100, 0b0000_0000];
        assert_eq!(unpack_waveform(&bytes), vec![1, 1, 3, 1]);
        assert!(unpack_waveform(&[]).is_empty());
    }

    #[test]
    fn state_follows_the_file() {
        let mut file = File::default();
        assert_eq!(media_state(&file), MediaState::Download);

        file.local.is_downloading_active = true;
        assert_eq!(media_state(&file), MediaState::Active);

        file.local.is_downloading_completed = true;
        assert_eq!(media_state(&file), MediaState::Open);
    }

    #[test]
    fn progress_is_the_downloaded_share() {
        let mut file = File {
            size: 200,
            ..Default::default()
        };
        file.local.downloaded_size = 50;
        assert_eq!(progress(&file), 0.25);
        assert_eq!(progress(&File::default()), 0.0);
    }
}
