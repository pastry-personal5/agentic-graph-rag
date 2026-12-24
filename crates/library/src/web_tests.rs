use super::*;
use crate::{Jobs, import_fixture::FixtureLibrary};
use agr_domain::{
    corrections::{Change, Command},
    web::Question,
};
use std::sync::Arc;

const DAY: u64 = 86_400_000;

fn search(term: &str) -> Search {
    Search {
        term: term.into(),
        context: None,
        question: Question::Place,
    }
}

fn page(name: &str) -> Page {
    Page {
        title: name.into(),
        address: format!("https://example.org/{name}"),
        excerpt: format!("{name} is in Paris."),
    }
}

/// Two photos that show the same museum, with one analysis each.
fn seed(fixture: &FixtureLibrary) {
    fixture.initialize();
    fixture.query(
        "CREATE (v:AGRClaimValue {key: 'orsay', kind: 'thing', text: 'Orsay', shared: true})
         WITH v UNWIND ['m', 'n'] AS id
         CREATE (m:AGRMedia {id: id, kind: 'photo', digest: id, filename: id + '.jpg',
                    current_description_id: id + '-text', analyzed_description_id: id + '-text'}),
                (:AGRGeneratedText {id: id + '-text', text: 'An Orsay poster'})-[:AGR_TEXT_OF]->(m),
                (c:AGRClaim {id: id + '-thing', media_id: id, slot: id + '-thing', predicate: 'depicts',
                    origin: 'ai', effective: true})-[:AGR_CLAIM_OF]->(m),
                (c)-[:AGR_CLAIM_VALUE]->(v),
                (c)-[:AGR_CITES {version: id + '-text', field: 'description', start: 3, end: 8, quote: 'Orsay'}]->(m)",
    );
}

/// Give an item the place link that cites a saved finding, and a note.
fn link(fixture: &FixtureLibrary, item: &str, finding: &str) {
    fixture.query(&format!(
        "MATCH (m:AGRMedia {{id: '{item}'}}), (v:AGRClaimValue {{key: 'orsay'}}), (f:AGRWebFinding {{key: '{finding}'}}),
               (thing:AGRClaim {{id: '{item}-thing'}})
         CREATE (c:AGRClaim {{id: '{item}-place', media_id: '{item}', slot: '{item}-place', predicate: 'located_in',
                    origin: 'ai', effective: true, provisional: true}})-[:AGR_CLAIM_OF]->(m),
                (c)-[:AGR_CLAIM_VALUE]->(:AGRClaimValue {{key: '{item}-place', kind: 'place', text: 'Paris', shared: false}}),
                (c)-[:AGR_CLAIM_SUBJECT]->(v),
                (c)-[:AGR_CITES {{version: '{item}-text', field: 'description', start: 3, end: 8, quote: 'Orsay'}}]->(m),
                (c)-[:AGR_CITES_WEB {{start: 0, end: 5, quote: 'Orsay'}}]->(f),
                (thing)-[:AGR_WEB_NOTE {{start: 0, end: 5, quote: 'Orsay'}}]->(f)"
    ));
}

fn counts(fixture: &FixtureLibrary) -> (u64, u64) {
    let rows =
        fixture.query("RETURN COUNT { MATCH (l:AGRWebLookup) }, COUNT { MATCH (f:AGRWebFinding) }");
    (rows[0][0].as_u64().unwrap(), rows[0][1].as_u64().unwrap())
}

fn effective(fixture: &FixtureLibrary, id: &str) -> Option<bool> {
    let rows = fixture.query(&format!(
        "MATCH (c:AGRClaim {{id: '{id}'}}) RETURN c.effective"
    ));
    rows.first().and_then(|row| row[0].as_bool())
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance"]
fn disposable_neo4j_saves_web_lookups() {
    let fixture = FixtureLibrary::new();
    seed(&fixture);
    let jobs = Jobs(Arc::new(fixture.open("app").unwrap()));
    let orsay = search("Orsay");
    let reuse = |item: &str, search: &Search, tavily: bool, now: u64| {
        jobs.write(|tx| Ok(super::reuse(tx, item, search, tavily, now)?))
            .unwrap()
    };
    let save = |item: &str, source: Source, search: &Search, pages: &[Page], now: u64| {
        jobs.write(|tx| Ok(super::save(tx, item, source, search, pages, now)?))
            .unwrap()
    };
    assert_eq!(reuse("m", &orsay, true, 0), None);

    // The findings keep the order of the service, and spacing or case don't
    // make a new query.
    let pages = [page("Orsay"), page("Seine")];
    let first = save("m", Source::Tavily, &orsay, &pages, 0);
    assert_eq!(first.len(), 2);
    assert_eq!(reuse("n", &search("orsay"), true, DAY), Some(first.clone()));
    let read = jobs
        .write(|tx| {
            Ok(super::pages(
                tx,
                &[first[1].clone(), "gone".into(), first[0].clone()],
            )?)
        })
        .unwrap();
    assert_eq!(
        read,
        [
            (first[1].clone(), pages[1].clone()),
            (first[0].clone(), pages[0].clone())
        ]
    );
    let saved = fixture.query(
        "MATCH (l:AGRWebLookup)-[r:AGR_WEB_RESULT]->(f)
         RETURN l.service, l.query, l.found, f.service, f.retrieved_ms ORDER BY r.position LIMIT 1",
    );
    assert_eq!(
        json!(saved[0]),
        json!(["tavily", "orsay location", true, "tavily", 0])
    );
    // The same text asked with another question is another query.
    let maker = Search {
        question: Question::Maker,
        ..orsay.clone()
    };
    assert_eq!(reuse("m", &maker, true, DAY), None);

    // An empty Tavily answer is reused for 30 days, and one with results for 180.
    let nothing = search("Nothing here");
    assert!(save("m", Source::Tavily, &nothing, &[], 0).is_empty());
    assert_eq!(reuse("m", &nothing, true, 30 * DAY - 1), Some(vec![]));
    assert_eq!(reuse("m", &nothing, true, 30 * DAY), None);
    assert!(reuse("m", &orsay, true, 180 * DAY - 1).is_some());
    assert_eq!(reuse("m", &orsay, true, 180 * DAY), None);

    // Tavily first, then Wikipedia with results, and an empty Wikipedia answer
    // only while Tavily can't be used.
    let suwon = search("수원 화성");
    assert!(save("m", Source::Wikipedia, &suwon, &[], 0).is_empty());
    assert_eq!(reuse("m", &suwon, true, DAY), None);
    assert_eq!(reuse("m", &suwon, false, DAY), Some(vec![]));
    let encyclopedia = save("m", Source::Wikipedia, &suwon, &[page("Suwon")], 0);
    assert_eq!(reuse("m", &suwon, true, DAY), Some(encyclopedia));
    let paid = save("m", Source::Tavily, &suwon, &[page("Hwaseong")], 0);
    assert_eq!(reuse("m", &suwon, false, DAY), Some(paid));
    assert_eq!(counts(&fixture), (4, 4));

    // A new answer keeps the finding that a claim cites, with its date.
    link(&fixture, "m", &first[0]);
    let later = 200 * DAY;
    let again = save("m", Source::Tavily, &orsay, &[page("Orsay")], later);
    assert!(!first.contains(&again[0]));
    assert_eq!(counts(&fixture), (4, 4));
    let dates = fixture.query(
        "MATCH (f:AGRWebFinding {title: 'Orsay'}) RETURN f.retrieved_ms ORDER BY f.retrieved_ms",
    );
    assert_eq!(json!(dates), json!([[0], [later]]));

    // Cleanup works in batches, and keeps what is current or cited.
    let sweep = |now| jobs.write(|tx| Ok(super::sweep(tx, now, 2)?)).unwrap();
    assert_eq!(sweep(later), 2);
    assert_eq!(sweep(later), 1);
    assert_eq!(sweep(later), 0);
    assert_eq!(counts(&fixture), (1, 2));
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance"]
fn disposable_neo4j_web_links_follow_their_subject() {
    let fixture = FixtureLibrary::new();
    seed(&fixture);
    let library = Arc::new(fixture.open("app").unwrap());
    let jobs = Jobs(library.clone());
    let key = |item: &'static str| {
        jobs.write(|tx| {
            let search = search("Orsay");
            Ok(match super::reuse(tx, item, &search, true, DAY)? {
                Some(keys) => keys,
                None => super::save(tx, item, Source::Tavily, &search, &[page("Orsay")], 0)?,
            })
        })
        .unwrap()
        .remove(0)
    };
    for item in ["m", "n"] {
        link(&fixture, item, &key(item));
    }
    let correct = |change: Change, key: &str, revision: u64| {
        library
            .correct(&Command {
                library: library.library_id.clone(),
                media: "m".into(),
                key: key.into(),
                revision,
                changes: vec![change],
            })
            .unwrap()
    };
    // A rename keeps the subject. A correction takes its link, on this item only.
    correct(
        Change::Rename {
            claim: "m-thing".into(),
            entity: "orsay".into(),
            revision: 0,
            name: "Musée d’Orsay".into(),
        },
        "rename",
        0,
    );
    assert_eq!(effective(&fixture, "m-place"), Some(true));
    correct(
        Change::Replace {
            claim: "m-thing".into(),
            value: "Louvre".into(),
        },
        "replace",
        1,
    );
    assert_eq!(effective(&fixture, "m-place"), Some(false));
    assert_eq!(effective(&fixture, "n-place"), Some(true));

    // A changed description takes both the finding and its link.
    jobs.write(|tx| Ok(crate::analysis::invalidate(tx, "n")?))
        .unwrap();
    assert_eq!(effective(&fixture, "n-thing"), Some(false));
    assert_eq!(effective(&fixture, "n-place"), Some(false));
    fixture.query("MATCH (c:AGRClaim) WHERE c.media_id = 'n' SET c.effective = true");

    // The lookup and its finding stay while another item uses them.
    assert_eq!(counts(&fixture), (1, 1));
    let remove = |tx: &Transaction<'_>, item: &str| {
        crate::corrections::purge(tx, item)?;
        crate::analysis::purge(tx, item)
    };
    jobs.write(|tx| Ok(remove(tx, "m")?)).unwrap();
    assert_eq!(counts(&fixture), (1, 1));
    assert_eq!(effective(&fixture, "n-place"), Some(true));
    // A merge hands the lookup to the item that stays, so nothing is searched
    // again.
    fixture.query("CREATE (:AGRMedia {id: 'keep', kind: 'photo', digest: 'keep'})");
    jobs.write(|tx| {
        crate::analysis::transfer(tx, "n", "keep")?;
        Ok(remove(tx, "n")?)
    })
    .unwrap();
    assert_eq!(effective(&fixture, "n-place"), None);
    assert_eq!(counts(&fixture), (1, 1));
    jobs.write(|tx| Ok(remove(tx, "keep")?)).unwrap();
    assert_eq!(counts(&fixture), (0, 0));
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance"]
fn disposable_neo4j_removes_links_with_a_corroborating_photo() {
    let fixture = FixtureLibrary::new();
    seed(&fixture);
    let jobs = Jobs(Arc::new(fixture.open("app").unwrap()));
    let key = jobs
        .write(|tx| {
            Ok(super::save(
                tx,
                "m",
                Source::Tavily,
                &search("Orsay"),
                &[page("Orsay")],
                0,
            )?)
        })
        .unwrap()
        .remove(0);
    link(&fixture, "m", &key);
    // The poster in `m` was corroborated by `n`, so it goes with `n`.
    fixture.query(
        "MATCH (c:AGRClaim {id: 'm-thing'}), (n:AGRMedia {id: 'n'})
         CREATE (c)-[:AGR_CITES {version: 'n-text', field: 'nearby_description', start: 3, end: 8, quote: 'Orsay'}]->(n)",
    );
    jobs.write(|tx| Ok(crate::analysis::purge(tx, "n")?))
        .unwrap();
    assert_eq!(effective(&fixture, "m-thing"), None);
    assert_eq!(effective(&fixture, "m-place"), None);
    // `m` still uses the lookup, for its next analysis.
    assert_eq!(counts(&fixture), (1, 1));
}
