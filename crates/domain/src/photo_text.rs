//! The photo title and description contract: prompt, reply schema and validation.

use crate::jobs::tasks::OriginalPhotoMetadata;
use serde_json::Value;

pub use crate::prompts::PHOTO_TEXT as PROMPT;
pub const SCHEMA_VERSION: u64 = 3;
pub const PREPARATION_VERSION: u64 = 4;
pub(crate) const TITLE_LIMIT: usize = 160;
pub(crate) const DESCRIPTION_LIMIT: usize = 4000;
const MAX_REPLY_BYTES: usize = 64 * 1024;

pub fn schema() -> Value {
    serde_json::json!({"type":"object","properties":{"title":{"type":"string"},"description":{"type":"string"}},"required":["title","description"],"additionalProperties":false})
}

pub fn prompt(metadata: &OriginalPhotoMetadata) -> String {
    let base = &PROMPT.template;
    match metadata.capture_date.as_deref() {
        Some(date) => {
            let note = &PROMPT.sections["capture_date"].template;
            format!(
                "{base}\n{}",
                crate::prompts::render(note, &[("date", date)])
            )
        }
        None => base.clone(),
    }
}

fn validated(text: &str, title: bool) -> Option<&str> {
    limited(
        text,
        if title {
            TITLE_LIMIT
        } else {
            DESCRIPTION_LIMIT
        },
        title,
    )
}

/// Trimmed text within `limit` characters, without controls other than line
/// breaks and tabs, which a title may not contain either.
pub(crate) fn limited(text: &str, limit: usize, title: bool) -> Option<&str> {
    let text = text.trim();
    if text.is_empty()
        || text.chars().count() > limit
        || (title && text.contains(['\u{2028}', '\u{2029}']))
        || text
            .chars()
            .any(|c| c.is_control() && (title || !matches!(c, '\n' | '\r' | '\t')))
    {
        return None;
    }
    Some(text)
}

/// The validated title and description of a reply: the structured output when
/// the request used the schema, else the text, which may wrap the object in a
/// code fence.
pub fn texts(structured: Option<&Value>, text: &str, schema: bool) -> Option<(String, String)> {
    let fields = if schema {
        serde_json::from_value(structured?.clone()).ok()?
    } else {
        parse_photo_reply(text)?
    };
    Some((
        validated(&fields.title, true)?.to_owned(),
        validated(&fields.description, false)?.to_owned(),
    ))
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct PhotoTexts {
    title: String,
    description: String,
}

fn parse_photo_reply(reply: &str) -> Option<PhotoTexts> {
    serde_json::from_str(reply_json(reply)?).ok()
}

/// The JSON object of a reply, which may be wrapped in a code fence.
pub(crate) fn reply_json(reply: &str) -> Option<&str> {
    if reply.len() > MAX_REPLY_BYTES {
        return None;
    }
    let reply = reply.trim();
    let json = if reply.starts_with("```") {
        let (opening, rest) = reply.split_once('\n')?;
        let (content, closing) = rest.rsplit_once('\n')?;
        if !matches!(opening.trim_end(), "```" | "```json") || closing.trim() != "```" {
            return None;
        }
        content
    } else {
        reply
    };
    Some(json)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn photo_prompts_use_the_capture_date_and_keep_coordinates_local() {
        let metadata = OriginalPhotoMetadata {
            capture_date: Some("2026-05-04".to_owned()),
            camera_place: crate::import::Place::new(-33.5, 126.5, None),
            ..OriginalPhotoMetadata::default()
        };
        let message = prompt(&metadata);
        assert!(message.contains("2026-05-04"));
        assert!(!message.contains("126.5"));
        assert!(!message.contains("-33.5"));
        assert!(!prompt(&OriginalPhotoMetadata::default()).contains("records a capture date"));
    }

    #[test]
    fn validates_photo_text_before_staging() {
        assert_eq!(validated(" 海尔 (Haier) ", true), Some("海尔 (Haier)"));
        assert_eq!(validated("\n ", false), None);
        assert_eq!(validated("One title\nAnother title", true), None);
        assert_eq!(validated("One title\u{2028}Another title", true), None);
        assert_eq!(validated("Photo\0caption", false), None);
        assert_eq!(validated(&"字".repeat(DESCRIPTION_LIMIT + 1), false), None);
    }

    #[test]
    fn accepts_only_a_complete_photo_reply_object() {
        let object = r#"{"title":"Kayak","description":"A red kayak."}"#;
        for reply in [object.to_owned(), format!("```json\r\n{object}\r\n```")] {
            assert_eq!(parse_photo_reply(&reply).unwrap().title, "Kayak");
        }
        for reply in [
            format!("Here is the result: {object}"),
            format!("```json\n{object}"),
            format!("{object}\nHere is more text"),
            r#"{"title":"Kayak","title":"Canoe","description":"A red kayak."}"#.to_owned(),
            r#"{"title":"Kayak","description":"A red kayak.","extra":true}"#.to_owned(),
            format!("{object}{}", " ".repeat(MAX_REPLY_BYTES)),
        ] {
            assert!(parse_photo_reply(&reply).is_none());
        }
    }
}
