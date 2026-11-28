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

#[cfg(test)]
mod tests {
    use super::{next_pinned_index, pinned_segments, pinned_title};

    #[test]
    fn pinned_bar_cycles_to_older_messages_and_wraps() {
        assert_eq!(next_pinned_index(0, 3), 1);
        assert_eq!(next_pinned_index(2, 3), 0);
        assert_eq!(next_pinned_index(0, 1), 0);
    }

    #[test]
    fn pinned_numbers_count_from_the_oldest() {
        assert_eq!(pinned_title(0, 1), "Pinned Message");
        assert_eq!(pinned_title(0, 3), "Pinned Message");
        assert_eq!(pinned_title(1, 3), "Pinned Message #2");
        assert_eq!(pinned_title(2, 3), "Pinned Message #1");
    }

    #[test]
    fn pinned_line_fills_up_to_three_segments() {
        assert_eq!(pinned_segments(1, 0), vec![(0.0, 36.0)]);
        assert_eq!(pinned_segments(2, 0), vec![(0.0, 16.5), (19.5, 16.5)]);
        assert_eq!(
            pinned_segments(3, 1),
            vec![(0.0, 10.0), (13.0, 10.0), (26.0, 10.0)]
        );
        assert!(pinned_segments(0, 0).is_empty());
    }

    #[test]
    fn pinned_line_scrolls_to_the_current_segment() {
        let top_of = |count, current| pinned_segments(count, current)[current].0;

        assert_eq!(top_of(5, 0), 0.0);
        assert_eq!(top_of(5, 2), 12.0);
        // The last segment is clamped to the line's bottom edge.
        assert_eq!(top_of(5, 4), 24.0);
    }
}
