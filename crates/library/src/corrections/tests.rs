use super::*;
use crate::import_fixture::FixtureLibrary;
use agr_domain::{browse::Located, search::live::Query};

fn command(
    library: &Writable,
    media: &str,
    key: &str,
    revision: u64,
    changes: Vec<Change>,
) -> Command {
    Command {
        library: library.library_id.clone(),
        media: media.into(),
        key: key.into(),
        revision,
        changes,
    }
}

fn seed(fixture: &FixtureLibrary) {
    fixture.initialize();
    fixture.query(
        "CREATE (:AGRAccount {id:'a', address:'owner@example.invalid'}),
            (m:AGRMedia {id:'m', kind:'photo', filename:'first.jpg', capture_ms:100, photo_input:'input',
                current_description_id:'description', capture_place_revision:'place', place_input:'place',
                capture_place:'Generated Place'}),
            (v:AGRMedia {id:'v', kind:'video', filename:'second.mov', capture_ms:200}),
            (n:AGRMedia {id:'n', kind:'photo'}),
            (unrelated:AGRMedia {id:'unrelated', kind:'photo'}),
            (:AGRCopy {key:'m:a', account_id:'a', media_id:'m', capture_ms:100, viewer_count:0})-[:AGR_COPY_OF]->(m),
            (:AGRCopy {key:'v:a', account_id:'a', media_id:'v', capture_ms:200, viewer_count:0})-[:AGR_COPY_OF]->(v),
            (:AGRSource {key:'m-source', account_id:'a', kind:'takeout'})-[:AGR_SOURCE_OF]->(m),
            (:AGRGeneratedText {id:'description', text:'A red kayak', kind:'photo_description'})-[:AGR_TEXT_OF]->(m),
            (kayak:AGRClaimValue {key:'kayak', kind:'thing', text:'Kayak', shared:true}),
            (c:AGRClaim {id:'original', media_id:'m', slot:'red', predicate:'depicts', origin:'ai', effective:true})
                -[:AGR_CLAIM_OF]->(m), (c)-[:AGR_CLAIM_VALUE]->(kayak),
            (c)-[:AGR_CITES {version:'description', field:'description', start:2, end:11, quote:'red kayak'}]->(m),
            (other:AGRClaim {id:'other', media_id:'v', slot:'different', predicate:'depicts', origin:'ai', effective:true})
                -[:AGR_CLAIM_OF]->(v), (other)-[:AGR_CLAIM_VALUE]->(kayak),
            (neighbor:AGRClaim {id:'neighbor', media_id:'n', slot:'neighbor', predicate:'depicts', origin:'ai', effective:true})
                -[:AGR_CLAIM_OF]->(n), (neighbor)-[:AGR_CLAIM_VALUE]->(kayak),
            (separate:AGRClaim {id:'same-label', media_id:'unrelated', slot:'unrelated', predicate:'depicts', origin:'ai', effective:true})
                -[:AGR_CLAIM_OF]->(unrelated),
            (separate)-[:AGR_CLAIM_VALUE]->(:AGRClaimValue {key:'unrelated-kayak', kind:'thing', text:'Kayak', shared:true})",
    );
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance"]
fn disposable_neo4j_applies_owner_corrections() {
    let fixture = FixtureLibrary::new();
    seed(&fixture);
    let library = fixture.open("app").unwrap();
    let db = fixture.browse(1);
    let first = db.correction("m").unwrap().unwrap();
    assert_eq!(first.claims[0].links, 3);
    let edit = command(
        &library,
        "m",
        "edit",
        first.revision,
        vec![
            Change::Title("Summer paddle".into()),
            Change::Description("Our canoe outing".into()),
            Change::Place("Owner Cove".into()),
            Change::Capture("2026-06-07T12:10:00+09:00".into()),
            Change::Replace {
                claim: "original".into(),
                value: "Canoe".into(),
            },
        ],
    );
    let before = db.revision().unwrap();
    crate::FAULT.set(Some(Fault::CommitReplyLost));
    assert_eq!(library.correct(&edit).unwrap(), before + 1);
    assert_eq!(library.correct(&edit).unwrap(), before + 1);
    let mut wrong = edit.clone();
    wrong.changes.push(Change::Title("Other title".into()));
    assert!(matches!(
        library.correct(&wrong),
        Err(Problem::Invalid("title"))
    ));
    wrong.changes = vec![Change::Title("Other title".into())];
    assert_eq!(library.correct(&wrong), Err(Problem::Stale));
    wrong.key = "stale-draft".into();
    assert_eq!(library.correct(&wrong), Err(Problem::Stale));
    let partial = command(
        &library,
        "m",
        "partial",
        first.revision + 1,
        vec![
            Change::Title("Title in a rolled-back batch".into()),
            Change::Reject {
                claim: "not-a-current-claim".into(),
            },
        ],
    );
    assert_eq!(library.correct(&partial), Err(Problem::Stale));
    assert_eq!(db.revision().unwrap(), before + 1);

    let Located::Found(details) = db.details(Some("a"), "m").unwrap() else {
        panic!("corrected media missing")
    };
    assert_eq!(details.row.title.as_deref(), Some("Summer paddle"));
    assert_eq!(details.description.as_deref(), Some("Our canoe outing"));
    assert_eq!(details.capture_place.as_deref(), Some("Owner Cove"));
    assert_eq!(
        details.row.position.instant_ms,
        corrections::capture("2026-06-07T12:10:00+09:00").unwrap().0
    );
    assert_eq!(
        db.search(&Query::parse("paddle cove canoe").unwrap(), Some("a"), None)
            .unwrap()
            .value
            .unwrap()
            .rows[0]
            .position
            .id,
        "m"
    );
    assert!(
        db.search(&Query::parse("generated place").unwrap(), None, None)
            .unwrap()
            .value
            .unwrap()
            .rows
            .is_empty()
    );
    assert_eq!(
        fixture.query(
            "MATCH (c:AGRClaim {origin:'owner'})-[:AGR_SUPERSEDES]->(old:AGRClaim {id:'original'})
        MATCH (c)-[cite:AGR_CITES]->(:AGRMedia {id:'m'})
        MATCH (e:AGROwnerEdit {id:cite.version}) RETURN old.effective, e.value"
        ),
        vec![vec![json!(false), json!("Canoe")]]
    );
    let writable = library.store();
    let tx = writable.lock(&library.library_id).unwrap();
    let mut findings = vec![
        json!({"slot":"new guess", "predicate":"depicts", "kind":"thing", "value":"Kayak",
        "evidence":[{"media":"m","version":"regenerated","field":"description","start":20,"end":29,"quote":"red kayak"}]}),
    ];
    slots::reconcile(&tx, &json!("m"), &mut findings).unwrap();
    assert_eq!(findings[0]["slot"], "red");
    drop(tx);

    let video = db.correction("v").unwrap().unwrap();
    library
        .correct(&command(
            &library,
            "v",
            "video-edits",
            video.revision,
            vec![
                Change::Title("Video paddle".into()),
                Change::Capture("2026-06-07".into()),
                Change::Rename {
                    claim: "other".into(),
                    entity: "kayak".into(),
                    revision: 0,
                    name: "Sea kayak".into(),
                },
                Change::Add {
                    predicate: "taken_at".into(),
                    kind: "place".into(),
                    value: "Cove".into(),
                    subject: None,
                },
            ],
        ))
        .unwrap();
    let video = db.correction("v").unwrap().unwrap();
    assert_eq!(video.claims[0].value, "Sea kayak");
    assert_eq!(
        db.correction("n").unwrap().unwrap().claims[0].value,
        "Sea kayak"
    );
    assert_eq!(
        db.correction("unrelated").unwrap().unwrap().claims[0].value,
        "Kayak"
    );
    library
        .correct(&command(
            &library,
            "v",
            "separate",
            video.revision,
            vec![Change::Separate {
                claim: "other".into(),
                entity: "kayak".into(),
            }],
        ))
        .unwrap();
    let video = db.correction("v").unwrap().unwrap();
    let separated = video
        .claims
        .iter()
        .find(|claim| claim.predicate == "depicts")
        .unwrap();
    assert_ne!(separated.entity.as_deref(), Some("kayak"));
    library
        .correct(&command(
            &library,
            "v",
            "reject",
            video.revision,
            vec![Change::Reject {
                claim: separated.id.clone(),
            }],
        ))
        .unwrap();
    assert!(db.correction("v").unwrap().unwrap().claims[0].rejected);

    let video_revision = db.correction("v").unwrap().unwrap().revision;
    let start = std::sync::Barrier::new(2);
    let (left, right) = std::thread::scope(|threads| {
        let correct = |key: &'static str| {
            let library = &library;
            let start = &start;
            threads.spawn(move || {
                let draft = command(
                    library,
                    "v",
                    key,
                    video_revision,
                    vec![Change::Title(key.into())],
                );
                start.wait();
                library.correct(&draft)
            })
        };
        let left = correct("one editor");
        let right = correct("another editor");
        (left.join().unwrap(), right.join().unwrap())
    });
    assert!(matches!(
        (left, right),
        (Ok(_), Err(Problem::Stale)) | (Err(Problem::Stale), Ok(_))
    ));

    use agr_domain::removal::{AllowReimport, RemovalStore, Remove};
    let removed = library
        .remove(&Remove {
            command_id: "remove".into(),
            media_id: "m".into(),
            library_id: library.library_id.clone(),
            revision: db.revision().unwrap(),
        })
        .unwrap();
    assert_eq!(
        fixture.query("MATCH (e:AGROwnerEdit {media_id:'m'}) RETURN count(e)"),
        vec![vec![json!(0)]]
    );
    assert_eq!(library.correct(&edit), Err(Problem::Missing));
    library
        .allow_reimport(&AllowReimport {
            command_id: "allow".into(),
            library_id: library.library_id.clone(),
            group_id: removed.group_id,
        })
        .unwrap();
    assert_eq!(
        fixture.query("MATCH (:AGRRemovalMarker {key:'m-source'}) RETURN count(*)"),
        [[json!(0)]]
    );
    assert!(db.correction("m").unwrap().is_none());
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance"]
fn disposable_neo4j_resolves_correction_merge() {
    let fixture = FixtureLibrary::new();
    seed(&fixture);
    let library = fixture.open("app").unwrap();
    let db = fixture.browse(1);
    library
        .correct(&command(
            &library,
            "m",
            "keep",
            0,
            vec![Change::Title("Mine".into())],
        ))
        .unwrap();
    library
        .correct(&command(
            &library,
            "v",
            "from",
            0,
            vec![
                Change::Title("From viewer".into()),
                Change::Place("Inherited Cove".into()),
                Change::Replace {
                    claim: "other".into(),
                    value: "Board".into(),
                },
            ],
        ))
        .unwrap();
    assert_eq!(
        library.fixture_merge_viewer_media("v", "m"),
        Err(Failure::CorrectionConflict)
    );
    let conflict = db.correction_merge("fixture").unwrap().unwrap();
    assert_eq!(conflict["conflicts"][0]["from"], "From viewer");
    assert_eq!(conflict["conflicts"][0]["keep"], "Mine");
    let key = conflict["key"].as_str().unwrap();
    let stamp = conflict["stamp"].as_str().unwrap();
    assert_eq!(
        library.resolve_correction_merge(key, stamp, &json!({})),
        Err(Problem::Invalid("merge"))
    );
    library
        .resolve_correction_merge(key, stamp, &json!({"title":"from"}))
        .unwrap();
    library
        .resolve_correction_merge(key, stamp, &json!({"title":"from"}))
        .unwrap();
    library.fixture_merge_viewer_media("v", "m").unwrap();
    let retained = db.correction("m").unwrap().unwrap();
    assert_eq!(retained.title.as_deref(), Some("From viewer"));
    assert_eq!(retained.place.as_deref(), Some("Inherited Cove"));
    assert!(
        retained
            .claims
            .iter()
            .any(|claim| claim.owner && claim.value == "Board")
    );
    assert!(db.correction_merge("fixture").unwrap().is_none());
}
