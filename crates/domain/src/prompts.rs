//! AI prompts kept as YAML under `assets/prompts/` and embedded at build time.

use serde::Deserialize;
use std::{collections::BTreeMap, sync::LazyLock};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Prompt {
    pub version: u64,
    /// Documents the template; the tests check it against the placeholders.
    pub variables: Vec<String>,
    pub template: String,
    #[serde(default)]
    pub sections: BTreeMap<String, Section>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Section {
    /// Documents the template; the tests check it against the placeholders.
    pub variables: Vec<String>,
    pub template: String,
}

pub static ASK_PLAN: LazyLock<Prompt> =
    LazyLock::new(|| parse(include_str!("../../../assets/prompts/ask_plan.yaml")));
pub static ASK_ANSWER: LazyLock<Prompt> =
    LazyLock::new(|| parse(include_str!("../../../assets/prompts/ask_answer.yaml")));
pub static ASK_INVESTIGATE: LazyLock<Prompt> =
    LazyLock::new(|| parse(include_str!("../../../assets/prompts/ask_investigate.yaml")));

pub static BACKEND_TEST: LazyLock<Prompt> =
    LazyLock::new(|| parse(include_str!("../../../assets/prompts/backend_test.yaml")));
pub static GRAPH_CLAIMS: LazyLock<Prompt> =
    LazyLock::new(|| parse(include_str!("../../../assets/prompts/graph_claims.yaml")));
pub static PHOTO_TEXT: LazyLock<Prompt> =
    LazyLock::new(|| parse(include_str!("../../../assets/prompts/photo_text.yaml")));
pub static PLACE_CONCEPTS: LazyLock<Prompt> =
    LazyLock::new(|| parse(include_str!("../../../assets/prompts/place_concepts.yaml")));
pub static REVIEW_CLAIMS: LazyLock<Prompt> =
    LazyLock::new(|| parse(include_str!("../../../assets/prompts/review_claims.yaml")));
pub static VIDEO_FRAME: LazyLock<Prompt> =
    LazyLock::new(|| parse(include_str!("../../../assets/prompts/video_frame.yaml")));
pub static WEB_CLAIMS: LazyLock<Prompt> =
    LazyLock::new(|| parse(include_str!("../../../assets/prompts/web_claims.yaml")));

fn parse(yaml: &str) -> Prompt {
    // The files are embedded, so the tests below catch a bad one before it ships.
    serde_saphyr::from_str(yaml).expect("embedded prompt YAML is valid")
}

/// Replaces each `{name}` with its value in one pass, so a value that contains
/// `{name}` text is never expanded again. Other braces stay as they are.
pub fn render(template: &str, values: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        rest = &rest[i + 1..];
        let hit = values
            .iter()
            .find_map(|(name, value)| Some((value, rest.strip_prefix(name)?.strip_prefix('}')?)));
        match hit {
            Some((value, after)) => {
                out.push_str(value);
                rest = after;
            }
            None => out.push('{'),
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_prompt_parses_and_uses_its_declared_variables() {
        for prompt in [
            &*BACKEND_TEST,
            &*GRAPH_CLAIMS,
            &*PHOTO_TEXT,
            &*VIDEO_FRAME,
            &*REVIEW_CLAIMS,
            &*PLACE_CONCEPTS,
            &*ASK_PLAN,
            &*ASK_INVESTIGATE,
            &*ASK_ANSWER,
            &*WEB_CLAIMS,
        ] {
            let parts = std::iter::once((&prompt.variables, &prompt.template)).chain(
                prompt
                    .sections
                    .values()
                    .map(|s| (&s.variables, &s.template)),
            );
            for (variables, template) in parts {
                for name in variables {
                    assert!(template.contains(&format!("{{{name}}}")), "{name} unused");
                }
            }
        }
        assert!(PHOTO_TEXT.sections.contains_key("capture_date"));
        assert!(GRAPH_CLAIMS.sections.contains_key("repair"));
    }

    #[test]
    fn render_fills_once_and_keeps_other_braces() {
        assert_eq!(
            render(r#"{"a":1} {x} {y} {"#, &[("x", "{y}"), ("y", "2")]),
            r#"{"a":1} {y} 2 {"#
        );
    }
}
