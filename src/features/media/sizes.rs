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
        (f64::from(width) * ratio).round() as i32,
        (f64::from(height) * ratio).round() as i32,
    )
}

pub fn photo_size_for(sizes: &[PhotoSize], width: i32) -> Option<&PhotoSize> {
    sizes
        .iter()
        .find(|size| size.width >= width)
        .or_else(|| sizes.last())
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
}
