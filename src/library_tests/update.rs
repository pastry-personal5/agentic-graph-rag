use crate::library_tests::writer;
use agr_domain::{
    import::Account,
    jobs::{
        Cancel, JobRunner, JobStore, Outcome, Payload, Request as JobRequest, Selection, State,
    },
    removal::{AllowReimport, RemovalStore, Remove},
};
use agr_domain::{
    import::{Digest, Summary},
    jobs::{Job, UpdateCheckpoint, UpdateReason},
    update::{self, Details, Image, PreparedStep, Request, Stop, UpdateStore, VerifiedItem},
    viewer::Kind,
};
use agr_library::*;
use agr_library::{
    FAULT, Jobs,
    import_fixture::{FixtureLibrary, fixture_target},
};
use agr_workflows::Runner;
use serde_json::{Value, json};
use std::sync::Arc;

mod order;
mod scale;
use order::*;
mod identity;
use identity::*;
mod metadata;
use metadata::*;
mod foreground;
use foreground::*;
mod suppression;
use suppression::*;
mod close;
use close::*;
mod legacy;
mod restart;
use legacy::*;
mod browse;
use browse::*;
mod reuse;
use reuse::*;
mod relink;
use relink::*;

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_updates_the_library() {
    let (fixture, library) = seeded();
    receipt_and_matching(&fixture, &library);
    browse_viewer_order(&fixture, &library);
    drive_update_through_queue(&fixture, &library);
    saves_a_stored_photo_through_the_foreground_port(&fixture, &library);
    recovers_when_desktop_worker_closes(&fixture, &library);
    places_viewer_metadata_on_the_capture_timeline(&fixture, &library);
    reconciles_a_qualified_id_during_reimport(&fixture, &library);
    preserves_verified_order_on_interrupted_playback(&fixture, &library);
    suppresses_marked_viewer_slides(&fixture, &library);
    relinks_survivors_after_removal(&fixture, &library);
}

fn receipt_and_matching(fixture: &FixtureLibrary, library: &Arc<Writable>) {
    let jobs = Jobs(library.clone());
    let queued = jobs
        .add(&JobRequest {
            id: "update".into(),
            account: Account::new("fixture@example.invalid").unwrap(),
            payload: Payload::Update {
                account_id: "a".into(),
                start_item: "item-a".into(),
                follow_up: None,
            },
            limit: agr_domain::ai::DEFAULT_CALL_LIMIT,
        })
        .unwrap();
    let job = jobs.claim().unwrap().unwrap();
    assert_eq!(job.id, queued.id);
    writer(library).require_import(&job, "a").unwrap();
    assert_eq!(
        writer(library).require_import(&job, "other"),
        Err(UpdateReason::ImportIncomplete.into())
    );
    let claim = job.claim();
    let cancel = Cancel::default();
    let item = |id: &str| VerifiedItem {
        account_id: "a".into(),
        item_id: id.into(),
        kind: Some(Kind::Photo),
        document: 1,
        route: 1,
    };
    let a = item("item-a");
    let b = item("item-b");
    let request = |step| Request {
        claim: &claim,
        step,
        cancel: &cancel,
    };
    let first = || PreparedStep {
        suppression_revision: 0,
        previous: None,
        item: &a,
        details: Some(Details {
            filename: Some("image.webp".into()),
            dimensions: Some((1, 1)),
            instant_ms: Some(60_000),
            ..Details::default()
        }),
        image: Image::Bytes(include_bytes!("../../tests/fixtures/pixel.webp").to_vec()),
        suppression_only: false,
    };
    FAULT.set(Some(Fault::CommitReplyLost));
    let one = writer(library).commit(&request(1), first()).unwrap();
    assert_eq!((one.added, one.matched, one.failed), (1, 0, 0));
    assert!(!writer(library).needs_image(&a, None).unwrap());
    let browse = fixture.browse(42);
    let preview = browse.viewer_preview("a", &a.item_id).unwrap().unwrap();
    assert!(preview.thumbnail.is_some());
    assert!(
        browse
            .viewer_preview("other", &a.item_id)
            .unwrap()
            .is_none()
    );
    assert_eq!(
        writer(library).commit(&request(1), first()),
        Ok(one.clone())
    );
    assert_eq!(
        writer(library).commit(&request(2), first()),
        Err(UpdateReason::RepeatedItem.into())
    );
    let two = writer(library)
        .commit(
            &request(2),
            PreparedStep {
                suppression_revision: 0,
                previous: Some(&one),
                item: &b,
                details: None,
                image: Image::Unavailable,
                suppression_only: false,
            },
        )
        .unwrap();
    assert_eq!((two.added, two.matched, two.failed), (2, 0, 1));
    assert_eq!(fixture.query(
        "MATCH (a:AGRSource)-[:AGR_NEXT]->(b:AGRSource) RETURN a.viewer_item, b.viewer_item, a.viewer_head IS NOT NULL"
    ), [vec![json!("item-a"), json!("item-b"), json!(true)]]);
    FAULT.set(Some(Fault::CommitReplyLost));
    writer(library).finish(&request(3), &two).unwrap();
    assert_eq!(jobs.job("update").unwrap().unwrap().state, State::Done);
    assert_eq!(
        fixture.query("MATCH (m:AGRMedia) RETURN count(m), count(m.digest), count(m.thumbnail)"),
        [[json!(2), json!(0), json!(1)]]
    );
    reuse_viewer_during_import(fixture, library);

    let following = jobs
        .add(&JobRequest {
            id: "following".into(),
            account: job.account.clone(),
            payload: Payload::Update {
                account_id: "a".into(),
                start_item: "item-b".into(),
                follow_up: None,
            },
            limit: agr_domain::ai::DEFAULT_CALL_LIMIT,
        })
        .unwrap();
    let claimed = jobs.claim().unwrap().unwrap();
    assert_eq!(claimed.id, following.id);
    let claim = claimed.claim();
    let request = |step| Request {
        claim: &claim,
        step,
        cancel: &cancel,
    };
    let c = item("item-c");
    let commit = |step, item, previous| {
        writer(library)
            .commit(
                &request(step),
                PreparedStep {
                    suppression_revision: 0,
                    item,
                    previous,
                    details: Some(Details::default()),
                    image: Image::Unavailable,
                    suppression_only: false,
                },
            )
            .unwrap()
    };
    let one = commit(1, &b, None);
    let two = commit(2, &c, Some(&one));
    let three = commit(3, &a, Some(&two));
    assert_eq!(
        fixture.query("MATCH (a)-[:AGR_NEXT_PENDING]->(b) RETURN a.viewer_item, b.viewer_item"),
        [[json!("item-c"), json!("item-a")]]
    );
    writer(library).finish(&request(4), &three).unwrap();
    assert_eq!(
        fixture.query(
            "MATCH (a)-[:AGR_NEXT]->(b) RETURN a.viewer_item, b.viewer_item ORDER BY a.viewer_item"
        ),
        [
            [json!("item-b"), json!("item-c")],
            [json!("item-c"), json!("item-a")]
        ]
    );
    assert_eq!(
        fixture.query("MATCH ()-[p:AGR_NEXT_PENDING]->() RETURN count(p)"),
        [[json!(0)]]
    );

    let start = |name: &str, id: &str| {
        jobs.add(&JobRequest {
            id: name.into(),
            account: job.account.clone(),
            payload: Payload::Update {
                account_id: "a".into(),
                start_item: id.into(),
                follow_up: None,
            },
            limit: agr_domain::ai::DEFAULT_CALL_LIMIT,
        })
        .unwrap();
        jobs.claim().unwrap().unwrap().claim()
    };
    let claim = start("with-removal", "item-b");
    let request = |step| Request {
        claim: &claim,
        step,
        cancel: &cancel,
    };
    let prepared = |item, previous, suppression_revision| PreparedStep {
        item,
        previous,
        suppression_revision,
        details: None,
        image: Image::Unavailable,
        suppression_only: false,
    };
    let first = writer(library)
        .commit(&request(1), prepared(&b, None, 0))
        .unwrap();
    let revision = fixture.query("MATCH (l:AGRLibrary) RETURN l.revision")[0][0]
        .as_u64()
        .unwrap();
    let c_id = fixture
        .query("MATCH (:AGRSource {viewer_item: 'item-c'})-[:AGR_SOURCE_OF]->(m) RETURN m.id")[0]
        [0]
    .as_str()
    .unwrap()
    .to_owned();
    let removal = library
        .remove(&Remove {
            command_id: "remove-in-update".into(),
            library_id: library.library_id.clone(),
            media_id: c_id.clone(),
            revision,
        })
        .unwrap();
    let suppressed = writer(library)
        .commit(&request(2), prepared(&c, Some(&first), 0))
        .unwrap();
    assert_eq!(
        (suppressed.suppressed, suppressed.occurrence.as_deref()),
        (1, None)
    );
    let after_gap = writer(library)
        .commit(&request(3), prepared(&a, Some(&suppressed), 1))
        .unwrap();
    writer(library).finish(&request(4), &after_gap).unwrap();
    assert_eq!(
        fixture.query("MATCH ()-[p:AGR_NEXT|AGR_NEXT_PENDING]->() RETURN count(p)"),
        [[json!(0)]]
    );
    library
        .allow_reimport(&AllowReimport {
            command_id: "allow-in-update".into(),
            library_id: library.library_id.clone(),
            group_id: removal.group_id,
        })
        .unwrap();
    let claim = start("run-after-allow", "item-c");
    let request = Request {
        claim: &claim,
        step: 1,
        cancel: &cancel,
    };
    assert_eq!(
        writer(library).commit(&request, prepared(&c, None, 1)),
        Err(Stop::SuppressionChanged)
    );
    assert_eq!(
        writer(library)
            .commit(&request, prepared(&c, None, 2))
            .unwrap()
            .added,
        1
    );
    assert_ne!(
        fixture
            .query("MATCH (:AGRSource {viewer_item: 'item-c'})-[:AGR_SOURCE_OF]->(m) RETURN m.id"),
        [[json!(c_id)]]
    );
}

fn seeded() -> (FixtureLibrary, Arc<Writable>) {
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    let library = Arc::new(fixture.open("app").unwrap());
    fixture.query("CREATE (:AGRAccount {id: 'a', key: 'fixture@example.invalid', address: 'fixture@example.invalid', imported: true})");
    (fixture, library)
}

/// One scenario of `disposable_neo4j_updates_the_library` on its own fresh instance.
/// Scenarios that build on earlier steps run only in the full test.
macro_rules! focused_update {
    ($($name:ident => $scenario:ident),* $(,)?) => {$(
        #[test]
        #[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
        fn $name() {
            let (fixture, library) = seeded();
            $scenario(&fixture, &library);
        }
    )*};
}

focused_update! {
    disposable_neo4j_update_receipts => receipt_and_matching,
    disposable_neo4j_update_browses_viewer_order => browse_viewer_order,
    disposable_neo4j_update_recovers_when_worker_closes => recovers_when_desktop_worker_closes,
    disposable_neo4j_update_places_viewer_metadata => places_viewer_metadata_on_the_capture_timeline,
    disposable_neo4j_update_reconciles_qualified_ids => reconciles_a_qualified_id_during_reimport,
    disposable_neo4j_update_preserves_interrupted_order => preserves_verified_order_on_interrupted_playback,
    disposable_neo4j_update_suppresses_marked_slides => suppresses_marked_viewer_slides,
    disposable_neo4j_update_relinks_after_removal => relinks_survivors_after_removal,
}
