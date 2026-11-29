use gettextrs::gettext;
use relm4::gtk::{self, prelude::*};

pub const LINE_WIDTH: i32 = 3;
pub const LINE_HEIGHT: i32 = 36;
const SEGMENT_GAP: f64 = 3.0;
/// Segment height once there are four or more pinned messages.
const SEGMENT_MAX: f64 = 12.0;

/// The next older pinned message; after the oldest, the newest again (list is newest first).
pub fn next_pinned_index(index: usize, count: usize) -> usize {
    if index + 1 >= count { 0 } else { index + 1 }
}

/// Like Unigram: "Pinned Message #1" is the oldest of several; the newest has no number.
pub fn pinned_title(index: usize, count: usize) -> String {
    if count <= 1 || index == 0 {
        return gettext("Pinned Message");
    }
    gettext("Pinned Message #{number}").replace("{number}", &(count - index).to_string())
}

/// Segments of the line as (top, height), oldest first. Up to three messages fill the
/// line; more get 12 px segments scrolled so the current one is centered. Callers clip to
/// the line's height.
fn pinned_segments(count: usize, current: usize) -> Vec<(f64, f64)> {
    if count == 0 {
        return Vec::new();
    }

    let line = f64::from(LINE_HEIGHT);
    let gap = SEGMENT_GAP;
    let (height, offset) = if count < 4 {
        ((line - (count - 1) as f64 * gap) / count as f64, 0.0)
    } else {
        let step = SEGMENT_MAX + gap;
        let total = count as f64 * step - gap;
        let centered = (line - SEGMENT_MAX) / 2.0 - current as f64 * step;
        (SEGMENT_MAX, centered.clamp(line - total, 0.0))
    };

    (0..count)
        .map(|i| (offset + i as f64 * (height + gap), height))
        .collect()
}

pub fn draw_line(
    area: &gtk::DrawingArea,
    cr: &gtk::cairo::Context,
    width: i32,
    height: i32,
    (current, count): (usize, usize),
) {
    let color = area.color();
    cr.rectangle(0.0, 0.0, f64::from(width), f64::from(height));
    cr.clip();

    for (index, (top, segment)) in pinned_segments(count, current).into_iter().enumerate() {
        let alpha = if index == current { 1.0 } else { 0.3 };
        cr.set_source_rgba(
            f64::from(color.red()),
            f64::from(color.green()),
            f64::from(color.blue()),
            f64::from(color.alpha()) * alpha,
        );
        cr.rectangle(0.0, top, f64::from(width), segment);
        let _ = cr.fill();
    }
}
