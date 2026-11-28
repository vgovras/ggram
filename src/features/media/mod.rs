//! Everything here runs on the main thread except the image decode, which runs on GIO's
//! blocking pool. A texture is always decoded to exactly the size the row reserves, so a
//! thumbnail swapped for the real image never changes a row's size.

pub mod content;
pub mod downloads;
pub mod playback;
pub mod player;
mod sizes;
pub mod viewer;

use gettextrs::gettext;
use relm4::gtk::gdk_pixbuf::Pixbuf;
use relm4::gtk::{gdk, gio, glib};
use tdlib_rs::enums::{MessageContent, StickerFormat};
use tdlib_rs::types::File;

use crate::libs::format::{format_duration, format_file_size};
use crate::libs::textures::{self, TextureCache};
use downloads::{download_now, latest};
use sizes::{STICKER_MAX, VIDEO_NOTE_SIZE, fit_box, media_size, photo_size_for};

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
    pub title: String,
    pub detail: String,
    pub waveform: Vec<u8>,
}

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
                title: gettext("Voice message"),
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

pub fn auto_downloads(media: &Media) -> bool {
    media.kind == MediaKind::VoiceNote && media.file.size <= VOICE_AUTO_DOWNLOAD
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

/// Packs 5-bit samples (0 to 31) for a sent voice note: the inverse of `unpack_waveform`.
pub fn encode_waveform(samples: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0; (samples.len() * 5).div_ceil(8)];
    for (index, sample) in samples.iter().enumerate() {
        let bit = index * 5;
        let shifted = u16::from(sample & 31) << (bit % 8);
        bytes[bit / 8] |= shifted as u8;
        if let Some(high) = bytes.get_mut(bit / 8 + 1) {
            *high |= (shifted >> 8) as u8;
        }
    }
    bytes
}

/// Decoded pictures kept for scrolling back: about 170 pictures of 432 x 432.
const TEXTURE_CACHE_BYTES: usize = 128 * 1024 * 1024;

thread_local! {
    static TEXTURES: TextureCache<TextureKey> = TextureCache::new(TEXTURE_CACHE_BYTES);
}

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

pub fn clear() {
    downloads::clear();
    TEXTURES.with(TextureCache::clear);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waveform_unpacks_five_bit_samples() {
        // 0b00000_00001, 0b00010_00011 … packed little-endian, 5 bits at a time.
        let bytes = [0b0010_0001, 0b1000_1100, 0b0000_0000];
        assert_eq!(unpack_waveform(&bytes), vec![1, 1, 3, 1]);
        assert!(unpack_waveform(&[]).is_empty());
    }

    #[test]
    fn waveform_round_trips() {
        let samples: Vec<u8> = (0..100).map(|index| (index * 7 % 32) as u8).collect();
        assert_eq!(unpack_waveform(&encode_waveform(&samples)), samples);
        // Little-endian 5-bit fields: 31 at bits 0..5, then 31 at bits 10..15.
        assert_eq!(
            encode_waveform(&[31, 0, 31]),
            vec![0b0001_1111, 0b0111_1100]
        );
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
