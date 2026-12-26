//! Themes: photos and videos whose effective findings share a label.

use crate::{
    browse::{self, AccountOption},
    concepts::{self, Placement},
    search::live::fold,
};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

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
    /// The key of the closest concept above it in the list.
    pub parent: Option<String>,
    /// Where its labels are placed, if they are.
    pub placement: Option<Placement>,
    /// Whether this is a concept, whose labels are those of everything below.
    pub concept: bool,
    /// The themes that joined this concept because they name it.
    pub joined: Vec<Theme>,
}

impl Theme {
    /// The themes whose placement the owner can change here.
    pub fn names(&self) -> &[Self] {
        if self.concept {
            &self.joined
        } else {
            std::slice::from_ref(self)
        }
    }
}

/// The key of a concept. Labels are folded words, so none has a colon.
pub fn concept_key(id: &str) -> String {
    format!("concept:{id}")
}

/// The concept that also holds unnamed people, whose finding has no label of
/// its own.
pub const PEOPLE: &str = "people";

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
            parent: None,
            placement: None,
            concept: false,
            joined: vec![],
        };
        if single { &mut exact } else { &mut inexact }.push(theme);
    }
    (exact, inexact)
}

/// Put placed themes under their concepts, which are returned without counts.
/// A theme named by a word of its concept becomes part of the concept.
pub fn nest(themes: &mut Vec<Theme>, placements: &HashMap<String, Placement>) -> Vec<Theme> {
    for theme in themes.iter_mut() {
        let labels = theme.labels.iter();
        let found = labels.filter_map(|label| placements.get(label));
        let owner = found.clone().find(|placement| placement.owner);
        theme.placement = owner.or(found.clone().next()).copied();
    }
    let concept = |theme: &Theme| theme.placement.and_then(|placement| placement.concept);
    let mut within: HashMap<&str, usize> = HashMap::new();
    for id in themes.iter().filter_map(concept) {
        for concept in concepts::path(id) {
            *within.entry(concept.id).or_default() += 1;
        }
    }
    let kept = |id: &str| id == PEOPLE || within.get(id).is_some_and(|themes| *themes > 1);
    let closest = |id: &str| {
        concepts::path(id)
            .into_iter()
            .find(|concept| kept(concept.id))
    };

    let mut labels: HashMap<&str, Vec<String>> = HashMap::new();
    let mut joined: HashMap<&str, Vec<Theme>> = HashMap::new();
    themes.retain_mut(|theme| {
        let Some(id) = concept(theme) else {
            return true;
        };
        for concept in concepts::path(id) {
            let labels = labels.entry(concept.id).or_default();
            labels.extend(theme.labels.iter().cloned());
        }
        theme.parent = closest(id).map(|concept| concept_key(concept.id));
        let named = || {
            concepts::get(id)?
                .words
                .iter()
                .find(|word| fold(word) == theme.key)
        };
        let joins = kept(id) && named().is_some();
        if joins {
            joined.entry(id).or_default().push(theme.clone());
        }
        !joins
    });
    for names in joined.values_mut() {
        names.sort_unstable_by(|a, b| a.name.cmp(&b.name));
    }
    concepts::all()
        .iter()
        .filter(|concept| kept(concept.id))
        .map(|concept| Theme {
            key: concept_key(concept.id),
            name: concept.name.into(),
            items: 0,
            labels: labels.remove(concept.id).unwrap_or_default(),
            parent: concept
                .parent
                .and_then(closest)
                .map(|above| concept_key(above.id)),
            placement: None,
            concept: true,
            joined: joined.remove(concept.id).unwrap_or_default(),
        })
        .collect()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Layout {
    #[default]
    Tree,
    Flat,
}

/// A theme as the list shows it.
#[derive(Clone, Copy, Debug)]
pub struct Row<'a> {
    pub theme: &'a Theme,
    /// How many open concepts it is under.
    pub depth: usize,
    /// Whether its contents show, if it is a concept with any in a tree.
    pub open: Option<bool>,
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
    /// Labels that no job or owner has placed yet.
    pub unplaced: u64,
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

    /// What an earlier list called `theme`. A theme that has joined the concept
    /// it names is found as the concept.
    pub fn again(&self, theme: &Theme) -> Option<&Theme> {
        self.theme(&theme.key).or_else(|| {
            let mut concepts = concepts::all().iter();
            let named = |word: &&str| fold(word) == theme.key;
            let concept = concepts.find(|concept| concept.words.iter().any(named))?;
            let concept = self.theme(&concept_key(concept.id))?;
            let joined = theme
                .labels
                .iter()
                .any(|label| concept.labels.contains(label));
            joined.then_some(concept)
        })
    }

    /// The first `take` rows, and whether more follow. A tree starts closed,
    /// and shows what is in the `open` concepts. A filter finds themes at every
    /// level whose name contains it, or its words in any form.
    pub fn page(
        &self,
        filter: &str,
        layout: Layout,
        open: &HashSet<String>,
        take: usize,
    ) -> (Vec<Row<'_>>, bool) {
        if layout == Layout::Tree && filter.trim().is_empty() {
            return self.tree(open, take);
        }
        let filter = filter.trim().to_lowercase();
        // Spaces keep “men” from matching inside “documents”.
        let words = format!(" {} ", fold(&filter));
        // A theme that joined its concept is still found by its own word.
        let matching =
            |word: &&str| word.contains(&filter) || format!(" {} ", fold(word)).contains(&words);
        let named = |concept: &concepts::Concept, theme: &Theme| {
            concept_key(concept.id) == theme.key && concept.words.iter().any(matching)
        };
        let mut matches = self.themes.iter().filter(|theme| {
            theme.name.to_lowercase().contains(&filter)
                || format!(" {} ", theme.key).contains(&words)
                || theme.concept && concepts::all().iter().any(|concept| named(concept, theme))
        });
        let flat = |theme| Row {
            theme,
            depth: 0,
            open: None,
        };
        let page = matches.by_ref().take(take).map(flat).collect();
        (page, matches.next().is_some())
    }

    fn tree(&self, open: &HashSet<String>, take: usize) -> (Vec<Row<'_>>, bool) {
        let mut below: HashMap<Option<&str>, Vec<&Theme>> = HashMap::new();
        // Reversed, so that the last one to visit comes first.
        for theme in self.themes.iter().rev() {
            below
                .entry(theme.parent.as_deref())
                .or_default()
                .push(theme);
        }
        let row = |theme, depth| Row {
            theme,
            depth,
            open: below
                .contains_key(&Some(&*theme.key))
                .then(|| open.contains(&theme.key)),
        };
        let inside = |key: Option<&str>, depth| {
            let themes = below.get(&key).into_iter().flatten();
            themes.map(|theme| row(theme, depth)).collect::<Vec<_>>()
        };
        let mut next = inside(None, 0);
        let mut rows = vec![];
        while let Some(shown) = next.pop() {
            if rows.len() == take {
                return (rows, true);
            }
            rows.push(shown);
            if shown.open == Some(true) {
                next.extend(inside(Some(&shown.theme.key), shown.depth + 1));
            }
        }
        (rows, false)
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
    pub rows: Vec<browse::Row>,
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
            unplaced: 0,
            themes: rank(themes),
        }
    }

    fn flat<'a>(list: &'a List, filter: &str, take: usize) -> (Vec<&'a Theme>, bool) {
        let (rows, more) = list.page(filter, Layout::Flat, &HashSet::new(), take);
        (rows.into_iter().map(|row| row.theme).collect(), more)
    }

    /// Themes of two items each, and `name < parent: labels` for every result.
    fn nested(labels: &[(&str, &str)]) -> (Vec<Theme>, Vec<String>) {
        let spellings = labels.iter().map(|(label, _)| spelling(label, 2));
        let (mut themes, mut inexact) = group(spellings.collect());
        themes.append(&mut inexact);
        let placement = |concept: &str| Placement {
            concept: concepts::get(concept).map(|concept| concept.id),
            owner: false,
        };
        let placed = labels.iter().filter(|(_, concept)| !concept.is_empty());
        let placed = placed.map(|(label, concept)| (label.to_string(), placement(concept)));
        let mut found = nest(&mut themes, &placed.collect());
        themes.append(&mut found);
        let mut shown: Vec<_> = themes
            .iter()
            .filter(|theme| theme.key != "concept:people" || !theme.labels.is_empty())
            .map(|theme| {
                let mut labels = theme.labels.clone();
                labels.sort();
                let parent = theme.parent.as_deref().unwrap_or("-");
                format!("{} < {parent}: {}", theme.name, labels.join(" "))
            })
            .collect();
        shown.sort();
        (themes, shown)
    }

    #[test]
    fn placed_themes_form_a_tree_without_lonely_concepts() {
        assert_eq!(
            nested(&[
                ("oak", "tree"),
                ("maple", "tree"),
                ("fern", "plant"),
                ("sky", "")
            ])
            .1,
            [
                "Plants < -: fern maple oak",
                "Trees < concept:plant: maple oak",
                "fern < concept:plant: fern",
                "maple < concept:tree: maple",
                "oak < concept:tree: oak",
                "sky < -: sky",
            ]
        );
        // One theme is too few for a concept, so it moves up.
        assert_eq!(
            nested(&[("oak", "tree"), ("fern", "plant"), ("rose", "none")]).1,
            [
                "Plants < -: fern oak",
                "fern < concept:plant: fern",
                "oak < concept:plant: oak",
                "rose < -: rose",
            ]
        );
        assert_eq!(nested(&[("oak", "tree")]).1, ["oak < -: oak"]);
    }

    #[test]
    fn a_concept_absorbs_the_labels_that_name_it() {
        assert_eq!(
            nested(&[("trees", "tree"), ("나무", "tree"), ("oak", "tree")]).1,
            [
                "Plants < -: oak trees 나무",
                "Trees < concept:plant: oak trees 나무",
                "oak < concept:tree: oak",
            ]
        );
        let (themes, _) = nested(&[("trees", "tree"), ("나무", "tree"), ("oak", "tree")]);
        let names = |name: &str| {
            let theme = themes.iter().find(|theme| theme.name == name).unwrap();
            let names = theme.names().iter().map(|theme| &*theme.name);
            names.collect::<Vec<_>>()
        };
        assert_eq!(names("Trees"), ["trees", "나무"]);
        assert!(names("Plants").is_empty());
        assert_eq!(names("oak"), ["oak"]);
        // A name counts as a member, but stays a theme if its concept goes.
        assert_eq!(nested(&[("tree", "tree")]).1, ["tree < -: tree"]);
        let before = nested(&[("tree", ""), ("sky", "")]).0;
        let after = list(nested(&[("tree", "tree"), ("oak", "tree")]).0);
        let again = |key: &str| {
            let theme = before.iter().find(|theme| theme.name == key).unwrap();
            after.again(theme).map(|theme| &*theme.key)
        };
        // `nested` counts no items for a concept, so `list` drops it.
        assert_eq!((again("tree"), again("sky")), (None, None));
        let mut after = after;
        let mut tree = nested(&[("tree", "tree"), ("oak", "tree")]).0;
        tree.retain(|theme| theme.key == "concept:tree");
        after.themes.append(&mut tree);
        let theme = before.iter().find(|theme| theme.name == "tree").unwrap();
        assert_eq!(after.again(theme).unwrap().key, "concept:tree");
        // A label and a concept of one name are different entries.
        let (themes, _) = nested(&[("fish", ""), ("trout", "fish"), ("eel", "fish")]);
        let keys: HashSet<_> = themes.iter().map(|theme| &*theme.key).collect();
        assert!(keys.contains("fish") && keys.contains("concept:fish"));
        assert_eq!(keys.len(), themes.len());
    }

    #[test]
    fn an_owner_choice_places_every_form_of_a_word() {
        let (mut themes, mut inexact) = group(vec![spelling("cranes", 5), spelling("crane", 2)]);
        themes.append(&mut inexact);
        let placement = |concept, owner| Placement { concept, owner };
        let placements = HashMap::from([
            ("cranes".to_owned(), placement(Some("tool"), false)),
            ("crane".to_owned(), placement(Some("people"), true)),
        ]);
        nest(&mut themes, &placements);
        assert_eq!(themes[0].parent.as_deref(), Some("concept:people"));
    }

    #[test]
    fn a_tree_shows_open_concepts_and_a_filter_reaches_closed_ones() {
        let (mut themes, _) = nested(&[
            ("oak", "tree"),
            ("maple", "tree"),
            ("fern", "plant"),
            ("sky", ""),
        ]);
        for theme in &mut themes {
            theme.items = match &*theme.name {
                "Plants" => 9,
                "Trees" => 5,
                "sky" => 7,
                "oak" => 4,
                "People" => 0,
                _ => 2,
            };
        }
        let list = list(themes);
        let page = |filter: &str, layout, open: &[&str], take| {
            let open = open.iter().map(|id| concept_key(id)).collect();
            let (rows, more) = list.page(filter, layout, &open, take);
            let rows: Vec<_> = rows
                .iter()
                .map(|row| {
                    let open = row.open.map_or("", |open| if open { "v" } else { ">" });
                    format!("{}{open}{}", "-".repeat(row.depth), row.theme.name)
                })
                .collect();
            (rows.join(" "), more)
        };
        let tree = |open, take| page("", Layout::Tree, open, take);
        assert_eq!(tree(&[], 9), (">Plants sky".into(), false));
        assert_eq!(tree(&["tree"], 9), (">Plants sky".into(), false));
        assert_eq!(
            tree(&["plant"], 9),
            ("vPlants ->Trees -fern sky".into(), false)
        );
        let all = "vPlants -vTrees --oak --maple -fern sky";
        assert_eq!(tree(&["plant", "tree"], 6), (all.into(), false));
        assert_eq!(
            tree(&["plant", "tree"], 3),
            ("vPlants -vTrees --oak".into(), true)
        );
        assert_eq!(
            page("", Layout::Flat, &[], 9),
            ("Plants sky Trees oak fern maple".into(), false)
        );
        assert_eq!(page("oak", Layout::Tree, &[], 9), ("oak".into(), false));
        // “나무” and “tree” have no row of their own once they join Trees.
        for word in ["나무", "tree", "TREES"] {
            let found = page(word, Layout::Tree, &[], 9);
            assert_eq!(found, ("Trees".into(), false), "{word}");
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
        let (first, more) = flat(&list, "", LIST_PAGE);
        assert_eq!((first.len(), more), (LIST_PAGE, true));
        assert_eq!((&*first[0].name, &*first[1].name), ("sea", "Pond 000"));
        let (all, more) = flat(&list, " POND ", 2 * LIST_PAGE);
        assert_eq!((all.len(), more), (101, false));
        assert_eq!(all[100].name, "Pond 100");
        assert!(flat(&list, "once", LIST_PAGE).0.is_empty());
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
            let page = flat(&list, filter, LIST_PAGE).0;
            let names: Vec<_> = page.iter().map(|theme| &*theme.name).collect();
            assert_eq!(names, found, "{filter}");
        }
    }
}
