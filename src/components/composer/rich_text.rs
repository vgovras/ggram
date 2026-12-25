//! The composer's formatted text. Every Telegram entity is a tag in the text buffer.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use relm4::gtk::prelude::*;
use relm4::{adw, gtk};
use tdlib_rs::enums::TextEntityType;
use tdlib_rs::types::{FormattedText, TextEntity, TextEntityTypeTextUrl};

const CODE_FONT: &str = "Adwaita Mono, monospace";

type Tags = Vec<(gtk::TextTag, TextEntityType)>;

#[derive(Clone)]
pub struct RichText {
    pub buffer: gtk::TextBuffer,
    /// Changes made by code are not reported as typing.
    pub is_programmatic: Rc<Cell<bool>>,
    styles: Rc<Tags>,
    /// Links and entities the composer keeps but can't create: one tag for each.
    others: Rc<RefCell<Tags>>,
    /// Styles switched at the cursor for the text typed next, as indexes into `styles`.
    typing: Rc<RefCell<Option<Vec<usize>>>>,
}

/// What the link dialog edits: character offsets, the text between them and its link.
pub struct LinkTarget {
    pub range: (i32, i32),
    pub text: String,
    pub url: Option<String>,
}

impl RichText {
    pub fn new() -> Self {
        let buffer = gtk::TextBuffer::new(None);
        let styles = [
            TextEntityType::Bold,
            TextEntityType::Italic,
            TextEntityType::Underline,
            TextEntityType::Strikethrough,
            TextEntityType::Code,
            TextEntityType::Spoiler,
            TextEntityType::BlockQuote,
        ];
        let text = Self {
            styles: Rc::new(
                styles
                    .into_iter()
                    .map(|kind| (add_tag(&buffer, &kind), kind))
                    .collect(),
            ),
            buffer,
            is_programmatic: Rc::default(),
            others: Rc::default(),
            typing: Rc::default(),
        };
        text.style_typed_text();
        text
    }

    pub fn is_empty(&self) -> bool {
        self.buffer.char_count() == 0
    }

    pub fn clear(&self) {
        self.set(&FormattedText::default());
    }

    pub fn set(&self, text: &FormattedText) {
        self.is_programmatic.set(true);
        self.buffer.set_text(&text.text);
        self.is_programmatic.set(false);
        self.typing.take();
        for (tag, _) in self.others.take() {
            self.buffer.tag_table().remove(&tag);
        }

        let units: Vec<u16> = text.text.encode_utf16().collect();
        let to_chars = |offset: i32| {
            let end = usize::try_from(offset).unwrap_or(0).min(units.len());
            String::from_utf16_lossy(&units[..end]).chars().count() as i32
        };
        for entity in text.entities.iter().filter(|e| !is_automatic(&e.r#type)) {
            let start = to_chars(entity.offset);
            let end = to_chars(entity.offset + entity.length);
            self.apply(&entity.r#type, start, end);
        }
    }

    /// The text without the spaces around it.
    pub fn get(&self) -> FormattedText {
        let (start, end) = self.buffer.bounds();
        let full = self.buffer.text(&start, &end, true);
        let text = full.trim();
        let first = leading_spaces(&full);

        // Telegram counts UTF-16 units, the buffer counts characters.
        let mut offsets = vec![0];
        for c in text.chars() {
            offsets.push(offsets[offsets.len() - 1] + c.len_utf16() as i32);
        }
        let last = offsets.len() as i32 - 1;

        let mut entities = Vec::new();
        for (tag, kind) in self.tags() {
            for (start, end) in self.ranges(&tag) {
                let start = offsets[(start - first).clamp(0, last) as usize];
                let end = offsets[(end - first).clamp(0, last) as usize];
                if start < end {
                    entities.push(TextEntity {
                        offset: start,
                        length: end - start,
                        r#type: kind.clone(),
                    });
                }
            }
        }
        entities.sort_by_key(|entity| (entity.offset, -entity.length));
        FormattedText {
            text: text.to_owned(),
            entities,
        }
    }

    /// Switches a style of the selection, or of what is typed next. Quotes take whole lines.
    pub fn toggle(&self, kind: &TextEntityType) {
        let (start, end) = if is_quote(kind) {
            self.lines()
        } else {
            self.selection()
        };
        let Some(index) = self.styles.iter().position(|(_, style)| style == kind) else {
            return;
        };

        if start == end {
            let mut typing = self
                .typing
                .take()
                .unwrap_or_else(|| styles_before(&self.buffer, &self.styles, start));
            if typing.contains(&index) {
                typing.retain(|style| *style != index);
            } else {
                typing.retain(|style| !clashes(&self.styles[*style].1, kind));
                typing.push(index);
            }
            self.typing.replace(Some(typing));
            return;
        }

        let tag = &self.styles[index].0;
        if self.is_covered(tag, start, end) {
            self.buffer.remove_tag(tag, &self.at(start), &self.at(end));
        } else {
            self.apply(kind, start, end);
        }
    }

    pub fn clear_formatting(&self) {
        let (start, end) = self.selection();
        if start == end {
            self.typing.replace(Some(Vec::new()));
        } else {
            self.buffer.remove_all_tags(&self.at(start), &self.at(end));
        }
    }

    /// The link under the cursor or the selection, or else the selected text.
    pub fn link_target(&self) -> LinkTarget {
        let (start, end) = self.selection();
        let link = self.others.borrow().iter().find_map(|(tag, kind)| {
            let TextEntityType::TextUrl(link) = kind else {
                return None;
            };
            let mut ranges = self.ranges(tag).into_iter();
            let range = ranges.find(|(from, to)| *from <= start && end <= *to)?;
            Some((range, link.url.clone()))
        });
        let (range, url) = match link {
            Some((range, url)) => (range, Some(url)),
            None => ((start, end), None),
        };
        let text = self
            .buffer
            .text(&self.at(range.0), &self.at(range.1), true)
            .into();
        LinkTarget { range, text, url }
    }

    /// Without a `url` the text stays and stops being a link.
    pub fn set_link(&self, target: &LinkTarget, text: &str, url: Option<String>) {
        let (start, mut end) = target.range;
        if text != target.text {
            self.buffer.begin_user_action();
            self.buffer.delete(&mut self.at(start), &mut self.at(end));
            self.buffer.insert(&mut self.at(start), text);
            self.buffer.end_user_action();
            end = start + text.chars().count() as i32;
        }

        let kind = TextEntityType::TextUrl(TextEntityTypeTextUrl {
            url: url.clone().unwrap_or_default(),
        });
        if url.is_some() {
            self.apply(&kind, start, end);
        } else {
            self.remove_clashing(&kind, start, end);
        }
        self.buffer.place_cursor(&self.at(end));
    }

    fn apply(&self, kind: &TextEntityType, start: i32, end: i32) {
        self.remove_clashing(kind, start, end);
        let style = self.styles.iter().find(|(_, style)| style == kind);
        let tag = style.map_or_else(
            || {
                let tag = add_tag(&self.buffer, kind);
                self.others.borrow_mut().push((tag.clone(), kind.clone()));
                tag
            },
            |(tag, _)| tag.clone(),
        );
        self.buffer.apply_tag(&tag, &self.at(start), &self.at(end));
    }

    fn remove_clashing(&self, kind: &TextEntityType, start: i32, end: i32) {
        for (tag, other) in self.tags() {
            if clashes(kind, &other) {
                self.buffer.remove_tag(&tag, &self.at(start), &self.at(end));
            }
        }
    }

    /// Typed text continues the styles before it, unless they were switched at the cursor.
    fn style_typed_text(&self) {
        let (styles, typing) = (self.styles.clone(), self.typing.clone());
        let is_programmatic = self.is_programmatic.clone();
        self.buffer.connect_local("insert-text", true, move |args| {
            let buffer = args[0].get::<gtk::TextBuffer>().ok()?;
            let end = args[1].get::<gtk::TextIter>().ok()?;
            let length = args[2].get::<&str>().ok()?.chars().count() as i32;
            if is_programmatic.get() {
                return None;
            }

            let start = end.offset() - length;
            let from = buffer.iter_at_offset(start);
            let switched = typing.take();
            let active = switched
                .clone()
                .unwrap_or_else(|| styles_before(&buffer, &styles, start));
            for (index, (tag, _)) in styles.iter().enumerate() {
                if active.contains(&index) {
                    buffer.apply_tag(tag, &from, &end);
                } else if switched.is_some() {
                    buffer.remove_tag(tag, &from, &end);
                }
            }
            None
        });

        let typing = self.typing.clone();
        self.buffer.connect_mark_set(move |_, _, mark| {
            if mark.name().as_deref() == Some("insert") {
                typing.take();
            }
        });
    }

    fn tags(&self) -> Tags {
        let mut tags = (*self.styles).clone();
        tags.extend(self.others.borrow().iter().cloned());
        tags
    }

    fn at(&self, offset: i32) -> gtk::TextIter {
        self.buffer.iter_at_offset(offset)
    }

    fn ranges(&self, tag: &gtk::TextTag) -> Vec<(i32, i32)> {
        let mut iter = self.buffer.start_iter();
        let mut start = iter.has_tag(tag).then_some(0);
        let mut ranges = Vec::new();
        while iter.forward_to_tag_toggle(Some(tag)) {
            match start.take() {
                Some(start) => ranges.push((start, iter.offset())),
                None => start = Some(iter.offset()),
            }
        }
        if let Some(start) = start {
            ranges.push((start, self.buffer.char_count()));
        }
        ranges
    }

    fn is_covered(&self, tag: &gtk::TextTag, start: i32, end: i32) -> bool {
        (start..end).all(|offset| {
            let iter = self.at(offset);
            iter.has_tag(tag) || iter.char().is_whitespace()
        })
    }

    /// Offsets of the selection without the spaces around it, or of the cursor twice.
    fn selection(&self) -> (i32, i32) {
        let Some((start, end)) = self.buffer.selection_bounds() else {
            let cursor = self.buffer.cursor_position();
            return (cursor, cursor);
        };

        let text = self.buffer.text(&start, &end, true);
        let length = text.trim().chars().count() as i32;
        if length == 0 {
            return (start.offset(), end.offset());
        }
        let start = start.offset() + leading_spaces(&text);
        (start, start + length)
    }

    fn lines(&self) -> (i32, i32) {
        let (start, end) = self.selection();
        let (mut start, mut end) = (self.at(start), self.at(end));
        start.set_line_offset(0);
        if !end.ends_line() {
            end.forward_to_line_end();
        }
        (start.offset(), end.offset())
    }
}

fn leading_spaces(text: &str) -> i32 {
    text.chars().take_while(|c| c.is_whitespace()).count() as i32
}

fn styles_before(buffer: &gtk::TextBuffer, styles: &Tags, offset: i32) -> Vec<usize> {
    if offset == 0 {
        return Vec::new();
    }
    let before = buffer.iter_at_offset(offset - 1);
    let tags = styles.iter().enumerate();
    tags.filter(|(_, (tag, _))| before.has_tag(tag))
        .map(|(index, _)| index)
        .collect()
}

fn add_tag(buffer: &gtk::TextBuffer, kind: &TextEntityType) -> gtk::TextTag {
    let shade = gtk::gdk::RGBA::new(0.5, 0.5, 0.5, 0.25);
    let tag = gtk::TextTag::new(None);
    match kind {
        TextEntityType::Bold => tag.set_weight(700),
        TextEntityType::Italic => tag.set_style(gtk::pango::Style::Italic),
        TextEntityType::Underline => tag.set_underline(gtk::pango::Underline::Single),
        TextEntityType::Strikethrough => tag.set_strikethrough(true),
        TextEntityType::Spoiler => tag.set_background_rgba(Some(&shade)),
        TextEntityType::TextUrl(_) | TextEntityType::MentionName(_) => {
            let style = adw::StyleManager::default();
            let accent = style.accent_color().to_standalone_rgba(style.is_dark());
            tag.set_foreground_rgba(Some(&accent));
        }
        kind if is_code(kind) => tag.set_family(Some(CODE_FONT)),
        kind if is_quote(kind) => {
            tag.set_left_margin(16);
            tag.set_paragraph_background_rgba(Some(&shade));
        }
        _ => {}
    }
    buffer.tag_table().add(&tag);
    tag
}

/// Telegram finds these in the text by itself.
fn is_automatic(kind: &TextEntityType) -> bool {
    matches!(
        kind,
        TextEntityType::Mention
            | TextEntityType::Hashtag
            | TextEntityType::Cashtag
            | TextEntityType::BotCommand
            | TextEntityType::Url
            | TextEntityType::EmailAddress
            | TextEntityType::PhoneNumber
            | TextEntityType::BankCardNumber
            | TextEntityType::MediaTimestamp(_)
    )
}

fn is_code(kind: &TextEntityType) -> bool {
    matches!(
        kind,
        TextEntityType::Code | TextEntityType::Pre | TextEntityType::PreCode(_)
    )
}

fn is_quote(kind: &TextEntityType) -> bool {
    matches!(
        kind,
        TextEntityType::BlockQuote | TextEntityType::ExpandableBlockQuote
    )
}

fn is_link(kind: &TextEntityType) -> bool {
    matches!(
        kind,
        TextEntityType::TextUrl(_) | TextEntityType::MentionName(_)
    )
}

/// Telegram's rules: code takes no other style, and quotes and links don't nest.
fn clashes(a: &TextEntityType, b: &TextEntityType) -> bool {
    if is_quote(a) || is_quote(b) {
        return is_quote(a) && is_quote(b) && a != b;
    }
    (is_link(a) && is_link(b)) || ((is_code(a) || is_code(b)) && a != b)
}
