//! Themes: photos and videos whose effective findings share a label.

use crate::{
    browse::{AccountOption, Row},
    search::live::fold,
};
use std::{collections::HashMap, sync::Arc};

pub const LIST_PAGE: usize = 100;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    All,
    Themes,
    Activities,
    Things,
}

impl Kind {
    /// The predicate and value type of each finding that can name a theme.
    pub fn findings(self) -> &'static [(&'static str, &'static str)] {
        const FINDINGS: &[(&str, &str)] = &[
            ("has_theme", "theme"),
            ("shows_activity", "activity"),
            ("depicts", "thing"),
        ];
        match self {
            Self::All => FINDINGS,
            Self::Themes => &FINDINGS[..1],
            Self::Activities => &FINDINGS[1..2],
            Self::Things => &FINDINGS[2..],
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Request {
    pub account: Option<String>,
    pub kind: Kind,
}

/// How many items carry one spelling of a label.
pub struct Spelling {
    /// Lowercase and normalized by the database.
    pub label: String,
    pub text: String,
    pub items: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Theme {
    pub key: String,
    pub name: String,
    pub items: u64,
    /// The normalized labels behind the key, for reading its items.
    pub labels: Vec<String>,
}

/// Group spellings by theme key. The second result holds the themes whose
/// count may include an item twice, because they have several spellings.
pub fn group(spellings: Vec<Spelling>) -> (Vec<Theme>, Vec<Theme>) {
    let mut keys: HashMap<String, Vec<Spelling>> = HashMap::new();
    for spelling in spellings {
        let key = fold(&spelling.label);
        if !key.is_empty() {
            keys.entry(key).or_default().push(spelling);
        }
    }
    let (mut exact, mut inexact) = (vec![], vec![]);
    for (key, mut spellings) in keys {
        // The label that most items carry names the theme, in the spelling
        // that most of them use. An item with two spellings of one label
        // weighs twice here, but never in the count.
        let mut labels: HashMap<&str, u64> = HashMap::new();
        for spelling in &spellings {
            *labels.entry(&spelling.label).or_default() += spelling.items;
        }
        let mut labels: Vec<_> = labels
            .into_iter()
            .map(|(label, items)| (label.to_owned(), items))
            .collect();
        labels.sort_unstable_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        spellings.sort_unstable_by(|a, b| b.items.cmp(&a.items).then_with(|| a.text.cmp(&b.text)));
        let single = spellings.len() == 1;
        let items = spellings.iter().map(|spelling| spelling.items).sum();
        let Some(name) = spellings
            .into_iter()
            .find(|spelling| spelling.label == labels[0].0)
        else {
            continue;
        };
        let theme = Theme {
            key,
            name: name.text,
            items,
            labels: labels.into_iter().map(|(label, _)| label).collect(),
        };
        if single { &mut exact } else { &mut inexact }.push(theme);
    }
    (exact, inexact)
}

/// Every theme of one account and kind, at one library revision.
#[derive(Debug)]
pub struct List {
    /// As answered: an account that no longer exists becomes all accounts.
    pub request: Request,
    pub epoch: u64,
    pub revision: u64,
    pub accounts: Vec<AccountOption>,
    /// Current items in the account, how many are described, and how many of
    /// those wait for analysis.
    pub total: u64,
    pub described: u64,
    pub waiting: u64,
    pub themes: Vec<Theme>,
}

/// Keep the labels that at least two items share, most items first.
pub fn rank(mut themes: Vec<Theme>) -> Vec<Theme> {
    themes.retain(|theme| theme.items > 1);
    themes.sort_unstable_by(|a, b| {
        (b.items.cmp(&a.items))
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.key.cmp(&b.key))
    });
    themes
}

impl List {
    pub fn theme(&self, key: &str) -> Option<&Theme> {
        self.themes.iter().find(|theme| theme.key == key)
    }

    /// The first `take` themes whose name contains `filter`, or its words in
    /// any form, and whether more follow.
    pub fn page(&self, filter: &str, take: usize) -> (Vec<&Theme>, bool) {
        let filter = filter.trim().to_lowercase();
        // Spaces keep “men” from matching inside “documents”.
        let words = format!(" {} ", fold(&filter));
        let mut matches = self.themes.iter().filter(|theme| {
            theme.name.to_lowercase().contains(&filter)
                || format!(" {} ", theme.key).contains(&words)
        });
        let page = matches.by_ref().take(take).collect();
        (page, matches.next().is_some())
    }
}

/// The ordered items of one theme in `list`.
#[derive(Debug)]
pub struct Items {
    pub list: Arc<List>,
    pub key: String,
    pub ids: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Continuation {
    pub items: Arc<Items>,
    pub offset: usize,
}

pub struct Page {
    pub rows: Vec<Row>,
    pub next: Option<Continuation>,
    pub total: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spelling(text: &str, items: u64) -> Spelling {
        Spelling {
            label: text.to_lowercase(),
            text: text.into(),
            items,
        }
    }

    fn list(themes: Vec<Theme>) -> List {
        List {
            request: Request::default(),
            epoch: 0,
            revision: 0,
            accounts: vec![],
            total: 0,
            described: 0,
            waiting: 0,
            themes: rank(themes),
        }
    }

    #[test]
    fn spellings_of_one_label_form_one_theme_named_by_its_common_form() {
        let (exact, inexact) = group(vec![
            spelling("Garden", 3),
            spelling("garden", 2),
            spelling("gardens", 4),
            spelling("kayak", 1),
            spelling("카약", 2),
            spelling("!!", 9),
        ]);
        assert_eq!(exact.len(), 2);
        assert_eq!(inexact.len(), 1);
        assert_eq!(inexact[0].name, "Garden");
        assert_eq!(inexact[0].labels, ["garden", "gardens"]);
        let tie = group(vec![spelling("gardens", 1), spelling("garden", 1)]).1;
        assert_eq!(tie[0].name, "garden");
    }

    #[test]
    fn lists_shared_labels_by_count_and_pages_the_filtered_names() {
        let mut spellings: Vec<_> = (0..101)
            .map(|i| spelling(&format!("Pond {i:03}"), 2))
            .collect();
        spellings.push(spelling("sea", 5));
        spellings.push(spelling("once", 1));
        let list = list(group(spellings).0);
        assert_eq!(list.themes.len(), 102);
        let (first, more) = list.page("", LIST_PAGE);
        assert_eq!((first.len(), more), (LIST_PAGE, true));
        assert_eq!((&*first[0].name, &*first[1].name), ("sea", "Pond 000"));
        let (all, more) = list.page(" POND ", 2 * LIST_PAGE);
        assert_eq!((all.len(), more), (101, false));
        assert_eq!(all[100].name, "Pond 100");
        assert!(list.page("once", LIST_PAGE).0.is_empty());
    }

    #[test]
    fn the_filter_finds_a_name_by_part_or_by_any_word_form() {
        let spellings = ["Garden", "document", "Tea-Ceremony"].map(|text| spelling(text, 2));
        let list = list(group(spellings.into()).0);
        for (filter, found) in [
            ("gard", &["Garden"][..]),
            ("Gardens", &["Garden"]),
            ("tea ceremonies", &["Tea-Ceremony"]),
            // "men" is a form of "man", and only part of "documents".
            ("man", &[]),
            ("?", &[]),
        ] {
            let page = list.page(filter, LIST_PAGE).0;
            let names: Vec<_> = page.iter().map(|theme| &*theme.name).collect();
            assert_eq!(names, found, "{filter}");
        }
    }
}
