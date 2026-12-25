//! The short, fixed tree of concepts that labels are placed in.

use crate::search::live::fold;
use std::sync::LazyLock;

pub struct Concept {
    pub id: &'static str,
    pub name: &'static str,
    pub parent: Option<&'static str>,
    /// English and Korean words that find this concept in a search.
    pub words: Vec<&'static str>,
    /// Holds other concepts only, so no label is placed in it.
    pub group: bool,
}

/// Where a label belongs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    /// `None` when no concept fits.
    pub concept: Option<&'static str>,
    /// Chosen by the owner, so jobs keep it.
    pub owner: bool,
}

// The file is embedded, so the tests below catch a bad one before it ships.
static ALL: LazyLock<Vec<Concept>> = LazyLock::new(|| {
    include_str!("../../../assets/concepts.tsv")
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| {
            let mut columns = line.split('\t');
            let mut next = || columns.next().unwrap_or_default();
            let (id, name, parent) = (next(), next(), next());
            let words: Vec<_> = next().split_whitespace().collect();
            Concept {
                id,
                name,
                parent: (!parent.is_empty()).then_some(parent),
                group: words.is_empty(),
                words,
            }
        })
        .collect()
});

/// Every concept, each after its parent.
pub fn all() -> &'static [Concept] {
    &ALL
}

pub fn get(id: &str) -> Option<&'static Concept> {
    all().iter().find(|concept| concept.id == id)
}

/// The concept, then each broader one.
pub fn path(id: &str) -> Vec<&'static Concept> {
    std::iter::successors(get(id), |concept| concept.parent.and_then(get)).collect()
}

/// The concept and everything under it.
pub fn below(id: &str) -> Vec<&'static Concept> {
    let within = |concept: &&Concept| path(concept.id).iter().any(|above| above.id == id);
    all().iter().filter(within).collect()
}

/// The concepts that any of these forms of one word names.
pub fn named(forms: &[String]) -> Vec<&'static Concept> {
    let keys: Vec<_> = forms.iter().map(|form| fold(form)).collect();
    let named = |concept: &&Concept| concept.words.iter().any(|word| keys.contains(&fold(word)));
    all().iter().filter(named).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::live::Query;
    use std::collections::HashSet;

    fn ids(concepts: Vec<&Concept>) -> Vec<&str> {
        concepts.into_iter().map(|concept| concept.id).collect()
    }

    #[test]
    fn the_list_is_a_shallow_tree_whose_words_name_one_concept_each() {
        assert_eq!(all().len(), 60);
        let (mut seen, mut words) = (HashSet::new(), HashSet::new());
        for concept in all() {
            assert!(seen.insert(concept.id), "{} repeats", concept.id);
            // A parent comes first, so there is no unknown one and no loop.
            assert!(concept.parent.is_none_or(|parent| seen.contains(parent)));
            assert!(path(concept.id).len() <= 3, "{} is too deep", concept.id);
            for word in &concept.words {
                assert!(!word.contains(' ') && *word == word.to_lowercase());
                assert!(words.insert(fold(word)), "{word} names two concepts");
            }
            let korean = concept.words.iter().filter(|word| !word.is_ascii());
            let korean = korean.count();
            assert_eq!(korean == 0, concept.group, "{}", concept.id);
            assert_eq!(
                korean == concept.words.len(),
                concept.group,
                "{}",
                concept.id
            );
        }
        let groups = all().iter().filter(|concept| concept.group);
        assert_eq!(
            ids(groups.collect()),
            ["built", "nature", "household", "activity"]
        );
    }

    #[test]
    fn finds_broader_and_narrower_concepts() {
        assert_eq!(get("tree").unwrap().name, "Trees");
        assert!(get("oak").is_none() && path("oak").is_empty() && below("oak").is_empty());
        assert_eq!(ids(path("tree")), ["tree", "plant"]);
        assert_eq!(ids(path("dog")), ["dog", "mammal", "animal"]);
        assert_eq!(ids(below("plant")), ["plant", "tree", "flower"]);
        assert_eq!(ids(below("mammal")), ["mammal", "dog", "cat"]);
        assert!(!ids(below("animal")).contains(&"people"));
    }

    #[test]
    fn a_search_word_names_a_concept_in_any_form() {
        for (word, found) in [
            ("plant", &["plant"][..]),
            ("Plants", &["plant"]),
            ("식물", &["plant"]),
            ("person", &["people"]),
            ("oak", &[]),
        ] {
            let query = Query::parse(word).unwrap();
            let (_, forms) = query.terms().next().unwrap();
            assert_eq!(ids(named(&forms)), found, "{word}");
        }
    }
}
