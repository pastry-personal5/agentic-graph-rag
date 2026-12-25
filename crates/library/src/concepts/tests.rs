use super::*;
use crate::import_fixture::FixtureLibrary;
use agr_domain::{
    corrections::{Change, Command},
    removal::{RemovalStore, Remove},
};
use serde_json::json;
use std::time::Duration;

/// Photos, each with one finding for each label.
fn seed(items: &[(&str, &[&str])]) -> FixtureLibrary {
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    fixture.query("CREATE (:AGRAccount {id:'a', address:'a@example.invalid'})");
    for (id, labels) in items {
        fixture.query(&format!(
            "CREATE (m:AGRMedia {{id:'{id}', filename:'{id}', kind:'photo', photo_input:'{id}'}})
             CREATE (:AGRCopy {{key:'{id}:a', account_id:'a', media_id:'{id}', viewer_count:0}})-[:AGR_COPY_OF]->(m)
             WITH m UNWIND {labels:?} AS label
             CREATE (c:AGRClaim {{id:'{id}-' + label, slot:label, media_id:'{id}', predicate:'depicts',
                 origin:'ai', effective:true}})-[:AGR_CLAIM_OF]->(m)
             CREATE (c)-[:AGR_CLAIM_VALUE]->(:AGRClaimValue {{key:c.id, kind:'thing', text:label}})"
        ));
    }
    fixture.label_values();
    fixture
}

fn correct(db: &Browse, library: &Writable, media: &str, change: Change) {
    let snapshot = db.correction(media).unwrap().unwrap();
    let command = Command {
        library: library.library_id.clone(),
        media: media.into(),
        key: format!("{media}-{}", snapshot.revision),
        revision: snapshot.revision,
        changes: vec![change],
    };
    library.correct(&command).unwrap();
}

fn remove(db: &Browse, library: &Writable, media: &str) {
    library
        .remove(&Remove {
            command_id: format!("remove-{media}"),
            library_id: library.library_id.clone(),
            media_id: media.into(),
            revision: db.revision().unwrap(),
        })
        .unwrap();
}

fn placed(db: &Browse) -> Vec<(String, Option<&'static str>, bool)> {
    let deadline = Instant::now() + Duration::from_secs(10);
    let placements = db.placements(deadline).unwrap().into_iter();
    let mut placed: Vec<_> = placements
        .map(|(label, placement)| (label, placement.concept, placement.owner))
        .collect();
    placed.sort();
    placed
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance"]
fn disposable_neo4j_labels_follow_every_write() {
    let fixture = seed(&[("m1", &["Oak"]), ("m2", &["Oak"])]);
    let (db, library) = (fixture.browse(1), fixture.open("app").unwrap());
    let edit = |media: &str, change| {
        correct(&db, &library, media, change);
        fixture.assert_labels();
    };
    edit(
        "m1",
        Change::Add {
            predicate: "has_theme".into(),
            kind: "theme".into(),
            value: "Autumn".into(),
            subject: None,
        },
    );
    edit(
        "m1",
        Change::Replace {
            claim: "m1-Oak".into(),
            value: "Maple".into(),
        },
    );
    // Two items share the node that the owner renames from the first.
    fixture.query(
        "MATCH (:AGRClaim {id:'m2-Oak'})-[:AGR_CLAIM_VALUE]->(v), (m:AGRMedia {id:'m1'})
         CREATE (c:AGRClaim {id:'m1-shared', slot:'shared', media_id:'m1', predicate:'depicts',
             origin:'ai', effective:true})-[:AGR_CLAIM_OF]->(m), (c)-[:AGR_CLAIM_VALUE]->(v)",
    );
    edit(
        "m1",
        Change::Rename {
            claim: "m1-shared".into(),
            entity: "m2-Oak".into(),
            revision: 0,
            name: "Grandfather's Tree".into(),
        },
    );
    let label = "MATCH (v:AGRClaimValue {key:'m2-Oak'}) RETURN v.label";
    assert_eq!(fixture.query(label), [[json!("grandfather's tree")]]);
    // Removing the item that holds the rename also resets the name.
    remove(&db, &library, "m1");
    fixture.assert_labels();
    assert_eq!(fixture.query(label), [[json!("oak")]]);
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance"]
fn disposable_neo4j_saves_owner_placements() {
    let fixture = seed(&[("m1", &["oak", "oaks"])]);
    let (db, library) = (fixture.browse(1), fixture.open("app").unwrap());
    fixture.query(
        "CREATE (:AGRConceptLabel {label:'oak', concept:'flower', origin:'ai', attempt:'x', prompt_version:1}),
                (:AGRConceptLabel {label:'elm', concept:'retired', origin:'ai'})",
    );
    // A concept that left the list no longer places its labels.
    assert_eq!(placed(&db), [("oak".into(), Some("flower"), false)]);
    let labels = ["oak".to_owned(), "oaks".to_owned()];
    let start = db.revision().unwrap();
    library.place_label(&labels, Some("tree"), start).unwrap();
    let both = |concept| labels.clone().map(|label| (label, concept, true)).to_vec();
    assert_eq!(placed(&db), both(Some("tree")));
    assert_eq!(db.revision().unwrap(), start + 1);
    // Sending the same command again changes nothing.
    library.place_label(&labels, Some("tree"), start).unwrap();
    assert_eq!(db.revision().unwrap(), start + 1);

    let stale = library.place_label(&labels, Some("flower"), start);
    assert_eq!(stale, Err(Problem::Stale));
    for concept in ["oak", "nature"] {
        let unknown = library.place_label(&labels, Some(concept), start + 1);
        assert_eq!(unknown, Err(Problem::Invalid("concept")));
    }
    let nothing = library.place_label(&[], Some("tree"), start + 1);
    assert_eq!(nothing, Err(Problem::Invalid("labels")));
    assert_eq!(placed(&db), both(Some("tree")));

    // One form of the word takes the other along.
    library.place_label(&labels[..1], None, start + 1).unwrap();
    assert_eq!(placed(&db), both(None));
    assert_eq!(db.revision().unwrap(), start + 2);
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance"]
fn disposable_neo4j_removal_forgets_labels() {
    let fixture = seed(&[("m1", &["oak", "elm"]), ("m2", &["Oak"])]);
    let (db, library) = (fixture.browse(1), fixture.open("app").unwrap());
    correct(
        &db,
        &library,
        "m1",
        Change::Rename {
            claim: "m1-elm".into(),
            entity: "m1-elm".into(),
            revision: 0,
            name: "Old Friend".into(),
        },
    );
    fixture.query(
        "UNWIND ['oak', 'elm', 'old friend'] AS label
         CREATE (:AGRConceptLabel {label:label, concept:'tree', origin:'ai'})
         WITH collect(label) AS labels CREATE (:AGRConceptWork {job_id:'job', batch:1, labels:labels})",
    );
    let left = || {
        let rows = fixture.query(
            "MATCH (n:AGRConceptLabel|AGRConceptWork)
             UNWIND coalesce(n.labels, [n.label]) AS label
             WITH label WHERE label <> '' RETURN label ORDER BY label",
        );
        rows.iter()
            .map(|row| row[0].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    remove(&db, &library, "m1");
    // “elm” was the finding's text and “old friend” its name.
    assert_eq!(left(), ["oak", "oak"]);
    remove(&db, &library, "m2");
    assert!(left().is_empty());
}
