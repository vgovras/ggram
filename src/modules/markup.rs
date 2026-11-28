//! Entity offsets count UTF-16 code units. The text is cut at every entity edge and each
//! piece is wrapped in the tags of the entities covering it, so the markup is always
//! well-formed, even for overlapping entities.

use relm4::gtk::glib;
use tdlib_rs::enums::{MessageContent, TextEntityType};
use tdlib_rs::types::{FormattedText, TextEntity};

use crate::modules::message_body::MessageBody;

pub fn content(content: &MessageContent) -> String {
    match MessageBody::of(content) {
        MessageBody::Text(text) => formatted(text),
        body => glib::markup_escape_text(&body.summary()).into(),
    }
}

pub fn formatted(text: &FormattedText) -> String {
    let units: Vec<u16> = text.text.encode_utf16().collect();
    let mut cuts = vec![0, units.len()];

    for entity in &text.entities {
        let (start, end) = span(entity, units.len());
        cuts.extend([start, end]);
    }
    cuts.sort_unstable();
    cuts.dedup();

    cuts.windows(2)
        .map(|cut| segment(&units, cut[0], cut[1], &text.entities))
        .collect()
}

/// The target of the text's first link: a URL, a text link, a mention or an e-mail address.
pub fn first_link(text: &FormattedText) -> Option<String> {
    let units: Vec<u16> = text.text.encode_utf16().collect();
    text.entities.iter().find_map(|entity| {
        let (start, end) = span(entity, units.len());
        let entity_text = String::from_utf16_lossy(&units[start..end]);
        link_target(&entity.r#type, entity_text)
    })
}

fn span(entity: &TextEntity, len: usize) -> (usize, usize) {
    let start = usize::try_from(entity.offset).unwrap_or(0).min(len);
    let length = usize::try_from(entity.length).unwrap_or(0);
    (start, (start + length).min(len))
}

fn segment(units: &[u16], start: usize, end: usize, entities: &[TextEntity]) -> String {
    let text = String::from_utf16_lossy(&units[start..end]);
    let mut markup = String::from(glib::markup_escape_text(&text));
    let mut link = None;

    for entity in entities {
        let (entity_start, entity_end) = span(entity, units.len());
        if entity_start > start || end > entity_end {
            continue;
        }

        if let Some(tag) = style_tag(&entity.r#type) {
            markup = format!("<{tag}>{markup}</{tag}>");
            continue;
        }
        let entity_text = String::from_utf16_lossy(&units[entity_start..entity_end]);
        link = link.or_else(|| link_target(&entity.r#type, entity_text));
    }

    match link {
        Some(url) => format!(
            "<a href=\"{}\">{markup}</a>",
            glib::markup_escape_text(&url)
        ),
        None => markup,
    }
}

fn style_tag(kind: &TextEntityType) -> Option<&'static str> {
    match kind {
        TextEntityType::Bold => Some("b"),
        TextEntityType::Italic => Some("i"),
        TextEntityType::Underline => Some("u"),
        TextEntityType::Strikethrough => Some("s"),
        TextEntityType::Code | TextEntityType::Pre | TextEntityType::PreCode(_) => Some("tt"),
        _ => None,
    }
}

fn link_target(kind: &TextEntityType, text: String) -> Option<String> {
    match kind {
        TextEntityType::Url if text.contains("://") => Some(text),
        TextEntityType::Url => Some(format!("https://{text}")),
        TextEntityType::TextUrl(link) => Some(link.url.clone()),
        TextEntityType::EmailAddress => Some(format!("mailto:{text}")),
        TextEntityType::PhoneNumber => Some(format!("tel:{text}")),
        TextEntityType::Mention => Some(format!("https://t.me/{}", text.trim_start_matches('@'))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entity(offset: i32, length: i32, kind: TextEntityType) -> TextEntity {
        TextEntity {
            offset,
            length,
            r#type: kind,
        }
    }

    fn text(text: &str, entities: Vec<TextEntity>) -> FormattedText {
        FormattedText {
            text: text.into(),
            entities,
        }
    }

    #[test]
    fn escapes_plain_text() {
        assert_eq!(formatted(&text("a < b & c", vec![])), "a &lt; b &amp; c");
    }

    #[test]
    fn wraps_overlapping_styles_per_piece() {
        let input = text(
            "bold both italic",
            vec![
                entity(0, 9, TextEntityType::Bold),
                entity(5, 11, TextEntityType::Italic),
            ],
        );

        assert_eq!(
            formatted(&input),
            "<b>bold </b><i><b>both</b></i><i> italic</i>"
        );
    }

    #[test]
    fn counts_offsets_in_utf16_units() {
        // 👋 is two UTF-16 units.
        let input = text("👋 hi", vec![entity(3, 2, TextEntityType::Bold)]);

        assert_eq!(formatted(&input), "👋 <b>hi</b>");
    }

    #[test]
    fn first_link_is_the_first_entity_with_a_target() {
        let input = text(
            "bold see example.com",
            vec![
                entity(0, 4, TextEntityType::Bold),
                entity(9, 11, TextEntityType::Url),
            ],
        );

        assert_eq!(first_link(&input).as_deref(), Some("https://example.com"));
        assert_eq!(first_link(&text("plain", vec![])), None);
    }

    #[test]
    fn links_bare_urls_with_a_scheme() {
        let input = text("see example.com", vec![entity(4, 11, TextEntityType::Url)]);

        assert_eq!(
            formatted(&input),
            "see <a href=\"https://example.com\">example.com</a>"
        );
    }
}
