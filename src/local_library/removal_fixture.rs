use super::*;
use crate::browse_worker::REMOVED_PAGE;
use crate::local_library::{FAULT, import_fixture::FixtureLibrary};
use agentic_graph_rag_core::{
    ai::Task,
    import::Digest,
    jobs::{
        JobStore, Payload, Request, Selection,
        tasks::{Settlement, TaskStore},
    },
};

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_removes_shared_items() {
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    let library = fixture.open("app").unwrap();
    let revision = || {
        fixture.query("MATCH (l:AGRLibrary) RETURN l.revision")[0][0]
            .as_u64()
            .unwrap()
    };
    let sample = include_bytes!("../../tests/fixtures/pixel.webp");
    let digest = Digest::of(sample).to_string();
    {
        let _files = library.lock_files().unwrap();
        library.publish_thumbnail(&digest, sample).unwrap();
    }
    fixture.query(&format!(
        "CREATE (:AGRAccount {{id: 'a', address: 'a@example.invalid'}}),
                (:AGRAccount {{id: 'b', address: 'b@example.invalid'}}),
                (m:AGRMedia {{id: 'removed', kind: 'video', filename: 'removed.mp4', thumbnail: '{digest}'}}),
                (shared:AGRMedia {{id: 'survivor', kind: 'photo', filename: 'photo.jpg', thumbnail: '{digest}'}}),
                (:AGRCopy {{key: 'removed:a', account_id: 'a'}})-[:AGR_COPY_OF]->(m),
                (:AGRCopy {{key: 'removed:b', account_id: 'b'}})-[:AGR_COPY_OF]->(m),
                (target:AGRSource {{key: 'target', account_id: 'a', kind: 'viewer', viewer_item: 'a-item'}})-[:AGR_SOURCE_OF]->(m),
                (:AGRSource {{key: 'target-repeat', account_id: 'a', kind: 'viewer', viewer_item: 'repeat'}})-[:AGR_SOURCE_OF]->(m),
                (targetB:AGRSource {{key: 'target-b', account_id: 'b', viewer_item: 'b-item'}})-[:AGR_SOURCE_OF]->(m),
                (:AGRObservation {{key: 'private', caption: 'private'}})-[:AGR_OBSERVED_IN]->(targetB),
                (:AGRIssue {{key: 'issue', media_id: 'removed'}}),
                (:AGRGeneratedText {{id: 'previous-description', text: 'Old private description'}})-[:AGR_TEXT_OF]->(m),
                (:AGRGeneratedText {{id: 'current-description', text: 'Current private description'}})-[:AGR_TEXT_OF]->(m),
                (:AGRGeneratedText {{id: 'other-description', text: 'Retained'}})-[:AGR_TEXT_OF]->(shared),
                (:AGRJob {{id: 'job', update_occurrence: 'target', update_anchor: 'a-item'}}),
                (:AGRReceipt {{key: 'step', occurrence: 'target', added: 1}}),
                (before:AGRSource {{key: 'before', kind: 'viewer', viewer_head: 1, viewer_pending: true}})-[:AGR_SOURCE_OF]->(shared),
                (after:AGRSource {{key: 'after', kind: 'viewer'}})-[:AGR_SOURCE_OF]->(shared),
                (before)-[:AGR_NEXT]->(target)-[:AGR_NEXT]->(after), (before)-[:AGR_NEXT_PENDING]->(after),
                (beforeB:AGRSource {{key: 'before-b', kind: 'viewer', viewer_head: 2}})-[:AGR_SOURCE_OF]->(shared),
                (afterB:AGRSource {{key: 'after-b', kind: 'viewer'}})-[:AGR_SOURCE_OF]->(shared),
                (beforeB)-[:AGR_NEXT]->(targetB)-[:AGR_NEXT]->(afterB),
                (retiredFrom:AGRSource {{key: 'retired-from', kind: 'viewer', viewer_head: 7}})-[:AGR_SOURCE_OF]->(shared),
                (retiredTo:AGRSource {{key: 'retired-to', kind: 'viewer'}})-[:AGR_SOURCE_OF]->(shared),
                (retiredFrom)-[:AGR_NEXT_PAST]->(target), (retiredFrom)-[:AGR_NEXT]->(retiredTo),
                (stale:AGRSource {{key: 'stale-pending', kind: 'viewer', viewer_pending: true}})-[:AGR_SOURCE_OF]->(shared),
                (stale)-[:AGR_NEXT_PENDING]->(after),
                (keptFrom:AGRSource {{key: 'kept-pending-from', kind: 'viewer', viewer_pending: true}})-[:AGR_SOURCE_OF]->(shared),
                (keptTo:AGRSource {{key: 'kept-pending-to', kind: 'viewer', viewer_pending: true}})-[:AGR_SOURCE_OF]->(shared),
                (keptFrom)-[:AGR_NEXT_PENDING]->(keptTo),
                (:AGRUpdateSession {{id: 'sess', update_occurrence: 'target', update_anchor: 'a-item'}})"
    ));
    // An AI task holds a reservation on the item when it is removed.
    let jobs = crate::local_library::Jobs(std::sync::Arc::new(fixture.open("app").unwrap()));
    jobs.add(&Request {
        id: "ai".into(),
        account: agentic_graph_rag_core::import::Account::new("a@example.invalid").unwrap(),
        payload: Payload::Import(Selection::Folder("/synthetic".into())),
        limit: 5,
    })
    .unwrap();
    let claim = jobs.claim().unwrap().unwrap().claim();
    jobs.plan(&claim, Task::PhotoDescription, &["removed".into()])
        .unwrap();
    let lease = jobs.lease(&claim, 1).unwrap().remove(0);
    let in_flight = jobs.reserve(&lease, true, 5).unwrap().unwrap();
    let command = |name: &str, id: &str, revision| Remove {
        command_id: name.into(),
        library_id: library.library_id.clone(),
        media_id: id.into(),
        revision,
    };
    assert_eq!(
        library.remove(&command("old", "removed", revision() + 1)),
        Err(Problem::Stale)
    );
    let first = command("first", "removed", revision());
    FAULT.set(Some(Fault::CommitReplyLost));
    let removed = library.remove(&first).unwrap();
    // The late reply settles its attempt and recreates nothing.
    let settled = jobs.settle(&in_flight.id, Some("late title")).unwrap();
    assert_eq!(
        (settled.settled, settled.result),
        (Some(Settlement::Used), None)
    );
    assert!(!jobs.publish(&lease, &in_flight.id).unwrap());
    assert_eq!(jobs.job("ai").unwrap().unwrap().calls.used, 1);
    assert_eq!(settled.revision, "");
    assert_eq!(
        fixture.query("MATCH (g:AGRGeneratedText) RETURN g.id"),
        [[json!("other-description")]]
    );

    assert_eq!(
        fixture.query("MATCH (t:AGRTask) RETURN t.state, count(t)"),
        [[json!("failed"), json!(1)]]
    );
    assert_eq!(library.remove(&first), Ok(removed.clone()));
    assert!(library.thumbnail_intact(&digest));
    let reopened = fixture.open("app").unwrap();
    let rows = reopened.removed(None, 1).unwrap();
    assert_eq!(
        rows[0]
            .accounts
            .iter()
            .map(|account| account.address.as_str())
            .collect::<Vec<_>>(),
        ["a@example.invalid", "b@example.invalid"]
    );
    assert!(rows[0].accounts[1].takeout && rows[0].accounts[1].viewer);
    assert!(library.removed(Some(&removed), 1).unwrap().is_empty());
    assert_eq!(fixture.query("RETURN COUNT { (:AGRRemovalMarker) }, COUNT { (:AGRObservation) }, COUNT { (:AGRIssue) }"),
        [[json!(4), json!(0), json!(0)]]);
    assert_eq!(fixture.query("MATCH (j:AGRJob {id: 'job'}), (r:AGRReceipt {key: 'step'}), (s:AGRUpdateSession {id: 'sess'}) RETURN j.update_occurrence, j.update_anchor, r.occurrence, r.added, s.update_occurrence, s.update_anchor"),
        [[serde_json::Value::Null, json!("a-item"), serde_json::Value::Null, json!(1), serde_json::Value::Null, json!("a-item")]]);
    // Both accounts keep their order gap. The retired edge vanishes with the
    // removed occurrence while its surviving endpoint keeps its own order and
    // position. Pending evidence for the vacated slots is invalidated, and
    // the unrelated pending pair stays for ordinary reconsideration.
    assert_eq!(fixture.query("MATCH (a)-[e]->(b) WHERE type(e) IN ['AGR_NEXT', 'AGR_NEXT_PENDING', 'AGR_NEXT_PAST'] RETURN type(e), a.key, b.key ORDER BY type(e), a.key"),
        [[json!("AGR_NEXT"), json!("retired-from"), json!("retired-to")],
         [json!("AGR_NEXT_PENDING"), json!("kept-pending-from"), json!("kept-pending-to")]]);
    assert_eq!(fixture.query("MATCH (s:AGRSource {key: 'before'}) RETURN s.viewer_head IS NULL, s.viewer_unverified, s.viewer_pending IS NULL"),
        [[json!(true), json!(true), json!(true)]]);
    assert_eq!(
        fixture.query("MATCH (s:AGRSource {key: 'after'}) RETURN s.viewer_unverified"),
        [[json!(true)]]
    );
    assert_eq!(fixture.query("MATCH (s:AGRSource {key: 'before-b'}) RETURN s.viewer_head IS NULL, s.viewer_unverified"),
        [[json!(true), json!(true)]]);
    assert_eq!(
        fixture.query("MATCH (s:AGRSource {key: 'after-b'}) RETURN s.viewer_unverified"),
        [[json!(true)]]
    );
    assert_eq!(
        fixture.query("MATCH (s:AGRSource {key: 'retired-from'}) RETURN s.viewer_head"),
        [[json!(7)]]
    );
    assert_eq!(
        fixture.query("MATCH (s:AGRSource {key: 'stale-pending'}) RETURN s.viewer_pending IS NULL"),
        [[json!(true)]]
    );
    // A reused command ID with a different binding and a new command against
    // the retired ID produce no writes.
    assert_eq!(
        library.remove(&command("first", "survivor", revision())),
        Err(Problem::Stale)
    );
    assert_eq!(
        library.remove(&command("missing-probe", "removed", revision())),
        Err(Problem::Missing)
    );
    assert_eq!(fixture.query("RETURN COUNT { (:AGRRemoval) }, COUNT { (:AGRReceipt {key: 'remove:missing-probe'}) }, COUNT { (:AGRMedia {id: 'survivor'}) }"),
        [[json!(1), json!(0), json!(1)]]);
    // An interruption before the commit leaves the record, its shared
    // thumbnail and the revision untouched.
    let before_interrupt = revision();
    FAULT.set(Some(Fault::BeforeCommit));
    assert_eq!(
        library.remove(&command("interrupted", "survivor", before_interrupt)),
        Err(Problem::Unavailable)
    );
    assert_eq!(revision(), before_interrupt);
    assert!(library.thumbnail_intact(&digest));
    assert_eq!(
        fixture.query("RETURN COUNT { (:AGRRemoval) }, COUNT { (:AGRMedia {id: 'survivor'}) }"),
        [[json!(1), json!(1)]]
    );

    let allow = AllowReimport {
        command_id: "allow".into(),
        library_id: library.library_id.clone(),
        group_id: removed.group_id,
    };
    FAULT.set(Some(Fault::CommitReplyLost));
    library.allow_reimport(&allow).unwrap();
    assert!(library.removed(None, 2).unwrap().is_empty());
    FAULT.set(Some(Fault::StoppedAfterCommit));
    library
        .remove(&command("second", "survivor", revision()))
        .unwrap();
    assert!(library.thumbnail_intact(&digest));
    library.recover().unwrap();
    assert!(!library.thumbnail_intact(&digest));
    library.allow_reimport(&allow).unwrap();
    assert_eq!(
        library.removed(None, 2).unwrap()[0].position.group_id,
        "second"
    );

    // The qualified ID conflicts with the viewer's actual binding. Removing
    // the viewer first must neither block Takeout removal nor share its marker.
    let viewer_key = update::source_key("a", "conflict");
    fixture.query(&format!(
        "CREATE (v:AGRMedia {{id: 'viewer'}}), (t:AGRMedia {{id: 'takeout'}}),
                (:AGRCopy {{key: 'viewer:a', account_id: 'a'}})-[:AGR_COPY_OF]->(v),
                (:AGRCopy {{key: 'takeout:a', account_id: 'a'}})-[:AGR_COPY_OF]->(t),
                (:AGRSource {{key: '{viewer_key}', account_id: 'a', kind: 'viewer', viewer_item: 'conflict'}})-[:AGR_SOURCE_OF]->(v),
                (:AGRSource {{key: 'export', account_id: 'a', kind: 'takeout', viewer_item: 'conflict'}})-[:AGR_SOURCE_OF]->(t)"
    ));
    library
        .remove(&command("third", "viewer", revision()))
        .unwrap();
    let fourth = library
        .remove(&command("fourth", "takeout", revision()))
        .unwrap();
    library
        .allow_reimport(&AllowReimport {
            command_id: "allow-fourth".into(),
            group_id: fourth.group_id,
            library_id: library.library_id.clone(),
        })
        .unwrap();
    assert_eq!(
        fixture.query("MATCH (m:AGRRemovalMarker)-[:AGR_MARKED_IN]->(g) RETURN m.key, g.id"),
        [[json!(viewer_key), json!("third")]]
    );

    // Same-time groups page by removal time and group ID without missing or
    // repeating an entry across a page boundary.
    fixture.query(&format!(
        "UNWIND range(0, {}) AS index
         CREATE (:AGRRemoval {{id: 'page-' + right('00' + toString(index), 2),
                  removed_ms: 5, accounts: []}})",
        REMOVED_PAGE + 1
    ));
    let all = library.removed(None, 100).unwrap();
    let mut paged = vec![];
    let mut after = None;
    loop {
        let page = library.removed(after.as_ref(), REMOVED_PAGE + 1).unwrap();
        if page.is_empty() {
            break;
        }
        paged.extend(page.iter().map(|row| row.position.group_id.clone()));
        after = page.last().map(|row| row.position.clone());
    }
    let all_ids: Vec<_> = all
        .iter()
        .map(|row| row.position.group_id.as_str())
        .collect();
    assert_eq!(paged, all_ids);
    // The same-time run appears consecutively in group ID order, and the
    // page boundary falls inside it.
    let run: Vec<_> = paged
        .iter()
        .skip_while(|id| !id.starts_with("page-"))
        .take_while(|id| id.starts_with("page-"))
        .collect();
    assert_eq!(run.len(), REMOVED_PAGE + 2);
    assert!(run.windows(2).all(|pair| pair[0] > pair[1]));
}
