use tdlib_rs::types::PhotoSize;

/// Photos, videos and animations never grow past this, like Unigram's `TelegramMediaMax*`.
const MEDIA_MAX: i32 = 432;
const MEDIA_MIN: i32 = 96;
pub(super) const STICKER_MAX: i32 = 224;
pub(super) const VIDEO_NOTE_SIZE: i32 = 224;
const FALLBACK_SIZE: (i32, i32) = (320, 200);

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

pub fn fit_box(width: i32, height: i32, max: i32) -> (i32, i32) {
    if width <= 0 || height <= 0 {
        return (max, max);
    }

    let ratio = (f64::from(max) / f64::from(width))
        .min(f64::from(max) / f64::from(height))
        .min(1.0);
    (
        ((f64::from(width) * ratio).round() as i32).max(1),
        ((f64::from(height) * ratio).round() as i32).max(1),
    )
}

pub fn photo_size_for(sizes: &[PhotoSize], width: i32) -> Option<&PhotoSize> {
    sizes
        .iter()
        .find(|size| size.width >= width)
        .or_else(|| sizes.last())
}
