//! Live photo-search input and stable continuation keys.

use crate::browse::{AccountOption, Row};

mod marks;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query(Vec<String>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TooLong;

impl Query {
    pub fn parse(input: &str) -> Result<Self, TooLong> {
        let input = input.trim();
        if input.chars().count() > 256 {
            return Err(TooLong);
        }
        let mut terms: Vec<String> = Vec::new();
        for word in words(input) {
            if !terms.contains(&word) {
                terms.push(word);
            }
        }
        if terms.len() > 16 {
            return Err(TooLong);
        }
        terms.sort_unstable();
        Ok(Self(terms))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn terms(&self) -> impl Iterator<Item = (bool, Vec<String>)> + '_ {
        self.0.iter().map(|term| {
            let han = term.chars().next().is_some_and(is_han);
            (han, forms(term))
        })
    }
}

/// The key that groups labels which differ only in letter case, punctuation or
/// word form. It keeps word order and is never shown.
pub fn fold(label: &str) -> String {
    // The last form is the plural. The first is a guessed singular, which
    // splits pairs such as prize and prizes.
    let words = words(label);
    let key: Vec<_> = words.iter().filter_map(|word| forms(word).pop()).collect();
    key.join(" ")
}

/// Lowercase words in order. Han text next to other text is a separate word.
fn words(input: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut han = false;
    let mut finish = |word: &mut String| {
        if !word.is_empty() {
            words.push(std::mem::take(word));
        }
    };
    for ch in input.chars() {
        if marks::contains(ch) {
            if !word.is_empty() {
                word.push(ch);
            }
        } else if ch.is_alphanumeric() {
            if is_han(ch) != han {
                finish(&mut word);
                han = is_han(ch);
            }
            word.extend(ch.to_lowercase());
        } else {
            finish(&mut word);
        }
    }
    finish(&mut word);
    words
}

fn is_han(ch: char) -> bool {
    matches!(ch,
        '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}'
        | '\u{20000}'..='\u{2ffff}' | '\u{30000}'..='\u{3347f}' | '\u{3007}')
}

/// Each group lists the singular first and the preferred plural last.
const IRREGULAR: &[&[&str]] = &[
    &["woman", "women"],
    &["man", "men"],
    &["person", "people"],
    &["child", "children"],
    &["foot", "feet"],
    &["tooth", "teeth"],
    &["mouse", "mice"],
    &["goose", "geese"],
    &["knife", "knives"],
    &["leaf", "leaves"],
    &["shelf", "shelves"],
    &["bus", "buses"],
    &["photo", "photos"],
    &["potato", "potatoes"],
    &["tomato", "tomatoes"],
    &["movie", "movies"],
    &["cookie", "cookies"],
    &["pie", "pies"],
    &["tie", "ties"],
    &["shoe", "shoes"],
    &["lens", "lenses"],
    &["gas", "gases"],
    &["canvas", "canvases"],
    &["status", "statuses"],
    &["quiz", "quizzes"],
    &["wolf", "wolves"],
    &["hero", "heroes"],
    &["cactus", "cactuses", "cacti"],
    &["ski", "skis"],
    &["scarf", "scarfs", "scarves"],
    &["volcano", "volcanos", "volcanoes"],
    &["mango", "mangos", "mangoes"],
    &["loaf", "loaves"],
    &["snowman", "snowmen"],
    &["bookshelf", "bookshelves"],
    &["tv", "tvs"],
];
const INVARIANT: &[&str] = &["fish", "sheep", "deer", "species", "series", "news"];

fn forms(term: &str) -> Vec<String> {
    if let Some(group) = IRREGULAR.iter().find(|group| group.contains(&term)) {
        return group.iter().map(|&word| word.into()).collect();
    }
    if term.len() < 3
        || !term.bytes().all(|ch| ch.is_ascii_lowercase())
        || INVARIANT.contains(&term)
    {
        return vec![term.into()];
    }
    let mut variants = regular_forms(term);
    // A regular rule must not invent a singular or plural for a word with
    // an explicit exception (for example, len/lens or canva/canvas).
    variants.retain(|word| {
        word == term
            || (!INVARIANT.contains(&word.as_str())
                && !IRREGULAR.iter().any(|group| group.contains(&word.as_str())))
    });
    variants
}

fn regular_forms(term: &str) -> Vec<String> {
    if let Some(stem) = term
        .strip_suffix("ies")
        .filter(|stem| consonant_ending(stem))
    {
        return vec![format!("{stem}y"), term.into()];
    }
    if let Some(stem) = term
        .strip_suffix("es")
        .filter(|stem| (takes_es(stem) && !stem.ends_with('s')) || stem.ends_with("ss"))
    {
        return vec![stem.into(), term.into()];
    }
    if let Some(stem) = term
        .strip_suffix('s')
        .filter(|_| !term.ends_with("ss") && !term.ends_with("us") && !term.ends_with("is"))
    {
        return vec![stem.into(), term.into()];
    }
    let plural = if let Some(stem) = term.strip_suffix('y').filter(|stem| consonant_ending(stem)) {
        format!("{stem}ies")
    } else if takes_es(term) {
        format!("{term}es")
    } else {
        format!("{term}s")
    };
    vec![term.into(), plural]
}

fn consonant_ending(word: &str) -> bool {
    word.as_bytes()
        .last()
        .is_some_and(|ch| ch.is_ascii_lowercase() && !b"aeiou".contains(ch))
}

fn takes_es(word: &str) -> bool {
    ["ch", "sh", "x", "z", "s"]
        .iter()
        .any(|suffix| word.ends_with(suffix))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rank {
    pub title: u64,
    pub description: u64,
    pub capture_ms: Option<i64>,
    pub id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cursor {
    pub query: Query,
    pub account: Option<String>,
    pub library: String,
    pub epoch: u64,
    pub revision: u64,
    pub after: Rank,
}

#[derive(Debug)]
pub struct Page {
    pub rows: Vec<Row>,
    pub accounts: Vec<AccountOption>,
    pub next: Option<Cursor>,
    pub revision: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_terms_preserving_han_and_combining_marks() {
        let query = Query::parse("  WULIANGYE五粮液 Wuliangye cafe\u{301} ").unwrap();
        assert_eq!(query.0, ["cafe\u{301}", "wuliangye", "五粮液"]);
        assert!(Query::parse("!∞?").unwrap().is_empty());
        assert!(Query::parse(&"x".repeat(257)).is_err());
        assert!(Query::parse("a b c d e f g h i j k l m n o p q").is_err());
    }

    #[test]
    fn common_inflections_are_bidirectional() {
        for (a, b) in [
            ("woman", "women"),
            ("man", "men"),
            ("tea", "teas"),
            ("box", "boxes"),
            ("city", "cities"),
            ("beach", "beaches"),
            ("house", "houses"),
            ("glass", "glasses"),
            ("shoe", "shoes"),
            ("lens", "lenses"),
            ("gas", "gases"),
            ("canvas", "canvases"),
            ("status", "statuses"),
            ("quiz", "quizzes"),
        ] {
            assert!(forms(a).contains(&b.into()), "{a} → {b}");
            assert!(forms(b).contains(&a.into()), "{b} → {a}");
        }
        for group in [
            &["wolf", "wolves"][..],
            &["hero", "heroes"],
            &["cactus", "cactuses", "cacti"],
            &["ski", "skis"],
            &["scarf", "scarfs", "scarves"],
            &["volcano", "volcanos", "volcanoes"],
            &["mango", "mangos", "mangoes"],
            &["loaf", "loaves"],
            &["snowman", "snowmen"],
            &["bookshelf", "bookshelves"],
            &["tv", "tvs"],
        ] {
            for word in group {
                assert_eq!(forms(word), group, "{word}");
            }
        }
        assert_eq!(forms("五粮液"), ["五粮液"]);
        assert_eq!(forms("len"), ["len"]);
        assert_eq!(forms("canva"), ["canva"]);
        assert_eq!(forms("new"), ["new"]);
    }

    #[test]
    fn labels_fold_to_one_key_across_case_and_word_forms() {
        for (a, b) in [
            ("Garden", "gardens"),
            ("prize", "prizes"),
            ("avalanche", "avalanches"),
            ("axe", "axes"),
            ("brownie", "brownies"),
            ("city", "Cities"),
            ("woman", "women"),
            ("TV", "TVs"),
            ("mangos", "mangoes"),
            ("cacti", "cactuses"),
            ("tea ceremony", "Tea-Ceremonies"),
        ] {
            assert_eq!(fold(a), fold(b), "{a} / {b}");
        }
        assert_ne!(fold("house boat"), fold("boat house"));
        assert_ne!(fold("kayak"), fold("카약"));
        assert_ne!(fold("new york new york"), fold("new york"));
        let long = "a b c d e f g h i j k l m n o p q r";
        assert_eq!(fold(long).split(' ').count(), 18);
        assert_eq!(fold("— !? 🎉"), "");
    }
}
