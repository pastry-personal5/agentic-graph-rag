//! The video frame contract: one request per sampled frame returns a candidate
//! title and one observation, and Rust assembles the saved pair from them.

use crate::{
    media::Offset,
    photo_text::{TITLE_LIMIT, limited, reply_json},
    prompts,
};

pub use crate::prompts::VIDEO_FRAME as PROMPT;
/// The reply contract: a title and an observation, validated locally.
pub const SCHEMA_VERSION: u64 = 2;
/// How frames are prepared: upright PNG without metadata within the budget.
pub const PREPARATION_VERSION: u64 = 2;
pub const OBSERVATION_LIMIT: usize = 2048;
/// Separates observations in the assembled description.
const SEPARATOR: &str = "\n\n";
const MAX_FRAMES: usize = 8;
const DESCRIPTION_LIMIT: usize =
    MAX_FRAMES * OBSERVATION_LIMIT + (MAX_FRAMES - 1) * SEPARATOR.len();

pub fn schema() -> serde_json::Value {
    serde_json::json!({"type":"object","properties":{"title":{"type":"string"},"observation":{"type":"string"}},"required":["title","observation"],"additionalProperties":false})
}

pub fn prompt(offset: Offset) -> String {
    prompts::render(&PROMPT.template, &[("offset", &offset.label())])
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Reply {
    title: String,
    observation: String,
}

/// The validated title and observation of a frame reply.
pub fn frame_texts(reply: &str) -> Option<(String, String)> {
    let reply: Reply = serde_json::from_str(reply_json(reply)?).ok()?;
    Some((
        limited(&reply.title, TITLE_LIMIT, true)?.to_owned(),
        limited(&reply.observation, OBSERVATION_LIMIT, false)?.to_owned(),
    ))
}

/// One observation's UTF-8 byte span in the assembled description.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

/// The saved title and description from every frame's validated reply, in
/// elapsed order: the earliest frame's title, and the observations joined by
/// blank lines with each one's byte span.
pub fn assemble(frames: &[(String, String)]) -> Option<(String, String, Vec<Span>)> {
    if frames.len() > MAX_FRAMES {
        return None;
    }
    let title = frames.first()?.0.clone();
    let mut description = String::new();
    let mut spans = Vec::with_capacity(frames.len());
    for (_, observation) in frames {
        if !description.is_empty() {
            description.push_str(SEPARATOR);
        }
        let start = description.len();
        description.push_str(observation);
        spans.push(Span {
            start,
            end: description.len(),
        });
    }
    (description.chars().count() <= DESCRIPTION_LIMIT).then_some((title, description, spans))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_prompts_carry_the_offset_only() {
        let text = prompt(Offset::new(2340, 1000).unwrap());
        assert!(text.contains("0:02.340 elapsed"));
        assert!(!text.contains("{offset}"));
    }

    #[test]
    fn validates_frame_replies() {
        assert_eq!(
            frame_texts("```json\n{\"title\":\" Kayak \",\"observation\":\"A red kayak.\"}\n```"),
            Some(("Kayak".into(), "A red kayak.".into()))
        );
        for reply in [
            r#"{"title":"Kayak","description":"A red kayak."}"#.to_owned(),
            r#"{"title":"Kayak","observation":"A red kayak.","extra":1}"#.to_owned(),
            r#"{"title":"Two\nlines","observation":"A red kayak."}"#.to_owned(),
            format!(
                r#"{{"title":"Kayak","observation":"{}"}}"#,
                "字".repeat(2049)
            ),
            format!(
                r#"{{"title":"{}","observation":"A red kayak."}}"#,
                "a".repeat(161)
            ),
        ] {
            assert_eq!(frame_texts(&reply), None, "{reply}");
        }
        assert!(
            frame_texts(&format!(
                r#"{{"title":"Kayak","observation":"{}"}}"#,
                "字".repeat(722)
            ))
            .is_some()
        );
        assert!(
            frame_texts(&format!(
                r#"{{"title":"Kayak","observation":"{}"}}"#,
                "字".repeat(OBSERVATION_LIMIT)
            ))
            .is_some()
        );
    }

    #[test]
    fn assembles_the_earliest_title_and_spans_in_elapsed_order() {
        let frames = [
            ("빨간 카약".to_owned(), "카약이 있다.".to_owned()),
            ("Later".to_owned(), "A blue sky.".to_owned()),
        ];
        let (title, description, spans) = assemble(&frames).unwrap();
        assert_eq!(title, "빨간 카약");
        assert_eq!(description, "카약이 있다.\n\nA blue sky.");
        for (span, (_, observation)) in spans.iter().zip(&frames) {
            assert_eq!(&description[span.start..span.end], observation);
        }
        // Eight full observations fit the description limit.
        let full = vec![("t".to_owned(), "字".repeat(OBSERVATION_LIMIT)); MAX_FRAMES];
        assert!(assemble(&full).is_some());
        let too_many = (0..=MAX_FRAMES)
            .map(|_| ("t".to_owned(), "字".repeat(OBSERVATION_LIMIT)))
            .collect::<Vec<_>>();
        assert_eq!(assemble(&too_many), None);
        assert_eq!(assemble(&[]), None);
    }
}
