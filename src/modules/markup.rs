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

        if let Some((open, close)) = style_tag(&entity.r#type) {
            markup = format!("{open}{markup}{close}");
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

/// The design's monospace style: Adwaita Mono at 14 px (10.5 pt, in Pango units of 1/1024 pt).
const CODE_OPEN: &str = "<span font_family=\"Adwaita Mono, monospace\" size=\"10752\">";

fn style_tag(kind: &TextEntityType) -> Option<(&'static str, &'static str)> {
    match kind {
        TextEntityType::Bold => Some(("<b>", "</b>")),
        TextEntityType::Italic => Some(("<i>", "</i>")),
        TextEntityType::Underline => Some(("<u>", "</u>")),
        TextEntityType::Strikethrough => Some(("<s>", "</s>")),
        TextEntityType::Code | TextEntityType::Pre | TextEntityType::PreCode(_) => {
            Some((CODE_OPEN, "</span>"))
        }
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
