//! Web lookups for Analyze: the text that may be searched, and which service
//! answers it.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// The longest query sent to a service, in bytes.
pub const QUERY_BYTES: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Tavily,
    Wikipedia,
}

impl Source {
    pub fn id(self) -> &'static str {
        match self {
            Self::Tavily => "tavily",
            Self::Wikipedia => "wikipedia",
        }
    }

    pub fn parse(id: &str) -> Option<Self> {
        [Self::Tavily, Self::Wikipedia]
            .into_iter()
            .find(|source| source.id() == id)
    }
}

/// A saved web passage that a finding cites, or a note about what it shows.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Cited {
    pub service: String,
    pub title: String,
    pub address: String,
    pub quote: String,
    /// The whole saved excerpt, which contains the quote.
    pub excerpt: String,
    #[serde(rename = "date")]
    pub retrieved_ms: i64,
    pub note: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Question {
    Identify,
    Place,
    Maker,
    Background,
}

impl Question {
    pub fn id(self) -> &'static str {
        match self {
            Self::Identify => "identify",
            Self::Place => "place",
            Self::Maker => "maker",
            Self::Background => "background",
        }
    }

    pub fn parse(id: &str) -> Option<Self> {
        [Self::Identify, Self::Place, Self::Maker, Self::Background]
            .into_iter()
            .find(|question| question.id() == id)
    }
}

/// One subject to look up. The model copies these words from saved text and
/// never writes a query.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Search {
    pub term: String,
    pub context: Option<String>,
    pub question: Question,
}

impl Search {
    pub fn query(&self, source: Source) -> String {
        match source {
            Source::Tavily => {
                let word = match self.question {
                    Question::Identify | Question::Background => None,
                    Question::Place => Some("location"),
                    Question::Maker => Some("manufacturer"),
                };
                let query = |context| {
                    [Some(self.term.as_str()), context, word]
                        .into_iter()
                        .flatten()
                        .collect::<Vec<_>>()
                        .join(" ")
                };
                let full = query(self.context.as_deref());
                if full.len() <= QUERY_BYTES {
                    full
                } else {
                    query(None)
                }
            }
            // A quoted phrase keeps words from a photo from acting as search
            // operators, so nothing inside may end or widen the phrase.
            Source::Wikipedia => {
                let phrase = self.term.replace(
                    |c| {
                        matches!(c, '"' | '\\' | '*' | '?' | '\u{ff02}' | '«' | '»')
                            || ('\u{201c}'..='\u{201f}').contains(&c)
                    },
                    " ",
                );
                let words: Vec<_> = phrase.split_whitespace().collect();
                format!("\"{}\"", words.join(" "))
            }
        }
    }

    /// The Wikipedia edition for the term's script.
    pub fn edition(&self) -> &'static str {
        let has = |ranges: &[(char, char)]| {
            self.term
                .chars()
                .any(|c| ranges.iter().any(|&(from, to)| (from..=to).contains(&c)))
        };
        if has(&[
            ('가', '힣'),
            ('\u{1100}', '\u{11ff}'),
            ('\u{3130}', '\u{318f}'),
        ]) {
            "ko"
        } else if has(&[('\u{3040}', '\u{30ff}')]) {
            "ja"
        } else if has(&[('\u{3400}', '\u{9fff}'), ('\u{20000}', '\u{3347f}')]) {
            "zh"
        } else {
            "en"
        }
    }
}

/// One search result, with its text as the service returned it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    pub title: String,
    pub address: String,
    pub excerpt: String,
}

/// Why a service gave no answer. A search without results is an answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    NoKey,
    Refused,
    /// The plan or the spending limit is used up.
    Exhausted,
    Busy(Option<Duration>),
    /// A server error, a timeout or an unreadable reply.
    Unavailable,
    /// Nothing left this Mac.
    Unsent,
}

impl Problem {
    pub fn code(self) -> &'static str {
        match self {
            Self::NoKey => "no_key",
            Self::Refused => "refused",
            Self::Exhausted => "exhausted",
            Self::Busy(_) => "busy",
            Self::Unavailable => "unavailable",
            Self::Unsent => "unsent",
        }
    }

    /// How long to wait before asking Wikipedia again. `None` means that it
    /// didn't answer.
    pub fn wikipedia_wait(self) -> Option<Duration> {
        let wait = match self {
            Self::Busy(Some(wait)) => wait,
            Self::Busy(None) | Self::Unavailable | Self::Unsent => Duration::from_secs(5),
            Self::NoKey | Self::Refused | Self::Exhausted => return None,
        };
        (wait <= Duration::from_secs(60)).then_some(wait)
    }
}

/// What a service said to one search, as the text that its attempt keeps until
/// it is saved. `signature` binds it to the texts of the item.
pub fn answer(signature: &str, source: Source, result: Result<&[Page], Problem>) -> String {
    let mut answer = json!({"signature": signature, "source": source.id()});
    match result {
        Ok(pages) => {
            let page = |page: &Page| json!([page.title, page.address, page.excerpt]);
            answer["pages"] = pages.iter().map(page).collect();
        }
        Err(problem) => answer["problem"] = json!(problem.code()),
    }
    answer.to_string()
}

/// The service and its pages, or `None` for a problem.
pub fn answered(answer: &Value) -> Option<(Source, Vec<Page>)> {
    let pages = answer["pages"].as_array()?.iter().map(|row| {
        let text = |i: usize| row[i].as_str().map(str::to_owned);
        Some(Page {
            title: text(0)?,
            address: text(1)?,
            excerpt: text(2)?,
        })
    });
    Some((
        Source::parse(answer["source"].as_str()?)?,
        pages.collect::<Option<_>>()?,
    ))
}

/// Which service one run of a job asks first. A new run starts with Tavily.
#[derive(Debug, Default)]
pub struct Route {
    /// Why Tavily is left out, and until when. `None` is the rest of the run.
    away: Option<(Problem, Option<Instant>)>,
}

impl Route {
    pub fn source(&self, now: Instant) -> Source {
        match self.reason(now) {
            Some(_) => Source::Wikipedia,
            None => Source::Tavily,
        }
    }

    pub fn reason(&self, now: Instant) -> Option<Problem> {
        self.away
            .filter(|(_, until)| until.is_none_or(|until| now < until))
            .map(|(problem, _)| problem)
    }

    /// Record why Tavily didn't answer.
    pub fn note(&mut self, problem: Problem, now: Instant) {
        let until = match problem {
            Problem::NoKey | Problem::Refused | Problem::Exhausted => None,
            Problem::Busy(wait) => {
                if matches!(self.away, Some((_, None))) {
                    return;
                }
                now.checked_add(wait.unwrap_or(Duration::from_secs(60)))
            }
            Problem::Unavailable | Problem::Unsent => return,
        };
        self.away = Some((problem, until));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn search(term: &str, context: Option<&str>, question: Question) -> Search {
        Search {
            term: term.into(),
            context: context.map(Into::into),
            question,
        }
    }

    #[test]
    fn tavily_queries_add_the_context_and_one_fixed_word() {
        for (term, context, question, expected) in [
            ("수원 화성", None, Question::Place, "수원 화성 location"),
            (
                "DMG-01",
                Some("handheld"),
                Question::Identify,
                "DMG-01 handheld",
            ),
            ("Game Boy", None, Question::Maker, "Game Boy manufacturer"),
            ("Musée d’Orsay", None, Question::Background, "Musée d’Orsay"),
            (
                "Springfield",
                Some("station"),
                Question::Place,
                "Springfield station location",
            ),
        ] {
            assert_eq!(
                search(term, context, question).query(Source::Tavily),
                expected
            );
        }
        // A query over the limit loses its context, never part of the term.
        let context = "길".repeat(60);
        let long = search("五粮液", Some(&context), Question::Maker);
        assert_eq!(long.query(Source::Tavily), "五粮液 manufacturer");
    }

    #[test]
    fn wikipedia_gets_one_quoted_phrase_without_operators() {
        for (term, expected) in [
            ("Musée d’Orsay", "\"Musée d’Orsay\""),
            (
                "say \"cheese\" OR -intitle:x",
                "\"say cheese OR -intitle:x\"",
            ),
            ("“五粮液”", "\"五粮液\""),
            ("«a» „b‟ ＂c＂", "\"a b c\""),
            (r#"end\" insource:/x/"#, "\"end insource:/x/\""),
            ("Game* Bo?", "\"Game Bo\""),
        ] {
            let sent = search(term, Some("ignored"), Question::Maker).query(Source::Wikipedia);
            assert_eq!(sent, expected);
            assert_eq!(sent.matches('"').count(), 2);
        }
    }

    #[test]
    fn the_script_of_the_term_chooses_the_edition() {
        for (term, edition) in [
            ("수원 화성", "ko"),
            ("水原 화성", "ko"),
            ("スカイツリー", "ja"),
            ("東京スカイツリー", "ja"),
            ("五粮液", "zh"),
            ("Musée d’Orsay", "en"),
            ("DMG-01", "en"),
        ] {
            assert_eq!(search(term, None, Question::Place).edition(), edition);
        }
    }

    #[test]
    fn tavily_is_left_for_the_run_or_for_a_while() {
        let start = Instant::now();
        for problem in [Problem::NoKey, Problem::Refused, Problem::Exhausted] {
            let mut route = Route::default();
            assert_eq!(route.source(start), Source::Tavily);
            route.note(problem, start);
            assert_eq!(
                route.source(start + Duration::from_secs(86_400)),
                Source::Wikipedia
            );
            assert_eq!(route.reason(start), Some(problem));
            // Resume builds a new route.
            assert_eq!(Route::default().source(start), Source::Tavily);
        }
        for (retry, seconds) in [(Some(Duration::from_secs(300)), 300), (None, 60)] {
            let mut route = Route::default();
            route.note(Problem::Busy(retry), start);
            let until = start + Duration::from_secs(seconds);
            assert_eq!(
                route.source(until - Duration::from_millis(1)),
                Source::Wikipedia
            );
            assert_eq!(route.source(until), Source::Tavily);
            assert_eq!(route.reason(until), None);
        }
        // Only this lookup moves after a server error, a timeout or no connection.
        for problem in [Problem::Unavailable, Problem::Unsent] {
            let mut route = Route::default();
            route.note(problem, start);
            assert_eq!(route.source(start), Source::Tavily);
        }
        // A short pause never replaces a refusal that lasts for the run.
        let mut route = Route::default();
        route.note(Problem::Refused, start);
        route.note(Problem::Busy(None), start);
        assert_eq!(
            route.source(start + Duration::from_secs(120)),
            Source::Wikipedia
        );
    }

    #[test]
    fn an_answer_keeps_its_pages_and_names_a_problem() {
        let pages = [Page {
            title: "수원 화성".into(),
            address: "https://ko.wikipedia.org/wiki/a".into(),
            excerpt: "\"Quoted\" text".into(),
        }];
        let read = |text: String| serde_json::from_str::<Value>(&text).unwrap();
        let answer = read(super::answer("s", Source::Wikipedia, Ok(&pages)));
        assert_eq!(answer["signature"], "s");
        assert_eq!(answered(&answer), Some((Source::Wikipedia, pages.to_vec())));
        let empty = read(super::answer("s", Source::Tavily, Ok(&[])));
        assert_eq!(answered(&empty), Some((Source::Tavily, vec![])));
        let refused = read(super::answer("s", Source::Tavily, Err(Problem::Refused)));
        assert_eq!(
            (answered(&refused), &refused["problem"]),
            (None, &json!("refused"))
        );
    }

    #[test]
    fn wikipedia_is_asked_again_after_a_short_wait() {
        let seconds = |seconds| Some(Duration::from_secs(seconds));
        for (problem, wait) in [
            (Problem::Busy(seconds(7)), seconds(7)),
            (Problem::Busy(seconds(60)), seconds(60)),
            (Problem::Busy(seconds(61)), None),
            (Problem::Busy(None), seconds(5)),
            (Problem::Unavailable, seconds(5)),
            (Problem::Unsent, seconds(5)),
            (Problem::Refused, None),
        ] {
            assert_eq!(problem.wikipedia_wait(), wait, "{problem:?}");
        }
    }
}
