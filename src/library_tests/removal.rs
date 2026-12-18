use crate::browse_worker::REMOVED_PAGE;
use agr_domain::{
    ai::Task,
    import::Digest,
    jobs::{
        JobStore, Payload, Request, Selection,
        tasks::{Settlement, TaskStore},
    },
};
use agr_domain::{
    import::Interruption,
    removal::{AllowReimport, Problem, RemovalStore, Remove},
    update,
};
use agr_library::*;
use agr_library::{FAULT, import_fixture::FixtureLibrary, testing::Next};
use serde_json::json;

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
        let _files = agr_library::testing::lock_files(&library).unwrap();
        agr_library::testing::publish_thumbnail(&library, &digest, sample).unwrap();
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
    let jobs = agr_library::Jobs(std::sync::Arc::new(fixture.open("app").unwrap()));
    jobs.add(&Request {
        id: "ai".into(),
        account: agr_domain::import::Account::new("a@example.invalid").unwrap(),
        payload: Payload::import(Selection::Folder("/synthetic".into())),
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

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_runs_bulk_removal() {
    use agr_domain::{
        browse::{Selection as Rows, SelectionBase},
        import::Account,
        jobs::{Cancel, Event, Outcome, Reason, State},
    };
    use std::{cell::Cell, sync::Arc};

    let fixture = FixtureLibrary::new();
    fixture.initialize();
    let library = Arc::new(fixture.open("app").unwrap());
    let revision = || {
        fixture.query("MATCH (l:AGRLibrary) RETURN l.revision")[0][0]
            .as_u64()
            .unwrap()
    };
    fixture.query(
        "CREATE (:AGRAccount {id: 'a', address: 'a@example.invalid'}),
                (:AGRAccount {id: 'b', address: 'b@example.invalid'})
         WITH 1 AS one
         UNWIND ['shared', 'one', 'two', 'three'] AS id
         CREATE (m:AGRMedia {id: id, kind: 'photo', filename: id + '.jpg', capture_ms: 1000})
         WITH m UNWIND CASE m.id WHEN 'shared' THEN ['a', 'b'] ELSE ['a'] END AS account
         CREATE (:AGRCopy {key: m.id + ':' + account, media_id: m.id, account_id: account,
             capture_ms: 1000, viewer_count: CASE m.id WHEN 'three' THEN 0 ELSE 1 END})-[:AGR_COPY_OF]->(m)",
    );
    // Google Photos rows resolve to distinct items. 'one' has two rows, so it
    // stays selected while either is.
    fixture.query(
        "MATCH (one:AGRMedia {id: 'one'}), (two:AGRMedia {id: 'two'})
         CREATE (:AGRSource {key: 'v1', kind: 'viewer', account_id: 'a'})-[:AGR_SOURCE_OF]->(one),
                (:AGRSource {key: 'v2', kind: 'viewer', account_id: 'a'})-[:AGR_SOURCE_OF]->(one),
                (:AGRSource {key: 'v3', kind: 'viewer', account_id: 'a'})-[:AGR_SOURCE_OF]->(two)",
    );
    let browse = fixture.browse(1);
    let mut rows = Rows {
        base: SelectionBase::All,
        ..Rows::default()
    };
    rows.overrides.insert("v:v1".into(), false);
    rows.overrides.insert("v:v3".into(), false);
    assert_eq!(
        browse.viewer_resolve("a", &rows),
        Ok(vec!["one".into(), "three".into()])
    );
    let rows = Rows {
        base: SelectionBase::Explicit,
        overrides: [
            ("v:v2".into(), true),
            ("v:v1".into(), true),
            ("m:three".into(), true),
        ]
        .into(),
    };
    assert_eq!(
        browse.viewer_resolve("a", &rows),
        Ok(vec!["one".into(), "three".into()])
    );

    let jobs = agr_library::Jobs(library.clone());
    let request = |id: &str, ids: &[&str]| Request {
        id: id.into(),
        account: Account {
            address: String::new(),
            key: String::new(),
        },
        payload: Payload::Remove {
            summary: "January 1970".into(),
            media_ids: ids.iter().map(|id| id.to_string()).collect(),
        },
        limit: 0,
    };
    jobs.add(&request("bulk", &["gone", "one", "shared", "three", "two"]))
        .unwrap();
    let stored = jobs.job("bulk").unwrap().unwrap();
    assert_eq!(stored.analysis.as_ref().unwrap().total, 5);
    assert_eq!(
        stored.payload,
        Payload::Remove {
            summary: "January 1970".into(),
            media_ids: vec![]
        }
    );
    assert_eq!(stored.account.address, "");
    // An import that commits after confirmation stays, though it falls in the
    // confirmed range.
    fixture.query(
        "CREATE (m:AGRMedia {id: 'late', kind: 'photo', filename: 'late.jpg', capture_ms: 1000})
         CREATE (:AGRCopy {key: 'late:a', media_id: 'late', account_id: 'a', capture_ms: 1000})-[:AGR_COPY_OF]->(m)
         WITH m MATCH (l:AGRLibrary) SET l.revision = l.revision + 1",
    );

    // Tasks run in no set order, so each step hides the tasks it does not
    // test behind another label.
    let only = |ids: &[&str]| {
        fixture.query(&format!(
            "MATCH (:AGRJob {{id: 'bulk'}})-[:AGR_REMOVES]->(t) WHERE t:AGRRemoveTask OR t:Hidden
             REMOVE t:AGRRemoveTask SET t:Hidden
             WITH t WHERE t.media_id IN {ids:?} REMOVE t:Hidden SET t:AGRRemoveTask"
        ));
    };

    let claim = jobs.claim().unwrap().unwrap().claim();
    // The first task is already gone. The second commits, but the app stops
    // before the job records it.
    only(&["gone"]);
    let Next::Item(gone, bound, task) =
        agr_library::testing::next_removal(&library, &claim).unwrap()
    else {
        panic!("first task")
    };
    assert_eq!((gone.as_str(), bound), ("gone", revision()));
    let remove = |media: &str, revision| Remove {
        command_id: format!("bulk:{media}"),
        library_id: library.library_id.clone(),
        media_id: media.into(),
        revision,
    };
    assert_eq!(
        library.remove(&remove("gone", bound)),
        Err(Problem::Missing)
    );
    assert_eq!(
        agr_library::testing::settle_removal(&library, &claim, &task, Some(false)),
        Ok(true)
    );
    only(&["one"]);
    let Next::Item(one, bound, _) = agr_library::testing::next_removal(&library, &claim).unwrap()
    else {
        panic!("second task")
    };
    assert_eq!(one, "one");
    library.remove(&remove("one", bound)).unwrap();
    // Another writer moves the library on, and the next task bound an older
    // revision before it.
    fixture.query(
        "MATCH (l:AGRLibrary) SET l.revision = l.revision + 1
         WITH l MATCH (:AGRJob {id: 'bulk'})-[:AGR_REMOVES]->(t {media_id: 'shared'})
         SET t.revision = l.revision - 1",
    );

    // Stop after one settled item, as the owner's Stop does between items.
    let cancel = Cancel::default();
    let reports = Cell::new(0);
    let outcome = library.run_removal(&jobs.job("bulk").unwrap().unwrap(), &cancel, &|_, _| {
        reports.set(reports.get() + 1);
        if reports.get() == 2 {
            cancel.set();
        }
    });
    assert_eq!(outcome, Outcome::Interrupted(Interruption::NotRunning));
    let stopped = jobs
        .apply("bulk", claim.generation, &Event::Interrupt(Reason::Owner))
        .unwrap();
    let progress = stopped.analysis.unwrap();
    // The retried item found its receipt and counts as removed.
    assert_eq!((progress.succeeded, progress.skipped), (1, 1));
    only(&["shared", "three", "two"]);
    jobs.apply("bulk", stopped.generation, &Event::Resume)
        .unwrap();
    let resumed = jobs.claim().unwrap().unwrap();
    assert_eq!(resumed.state, State::Running);
    assert_eq!(
        library.run_removal(&resumed, &Cancel::default(), &|_, _| {}),
        Outcome::Finished
    );
    let done = jobs.job("bulk").unwrap().unwrap();
    let progress = done.analysis.unwrap();
    assert_eq!(done.state, State::Done);
    assert_eq!(
        (progress.total, progress.succeeded, progress.skipped),
        (5, 4, 1)
    );
    assert_eq!(
        fixture.query("MATCH (m:AGRMedia) RETURN m.id"),
        [[json!("late")]]
    );
    assert_eq!(
        fixture.query(
            "RETURN COUNT { (:AGRRemoveTask) }, COUNT { (:AGRCopy) },
                    COUNT { (:AGRRemoval) }, COUNT { (:AGRReceipt {operation: 'remove'}) }"
        ),
        [[json!(0), json!(1), json!(4), json!(4)]]
    );
    // Each item is its own group in Removed items, with every account.
    let groups = library.removed(None, 10).unwrap();
    let shared = groups
        .iter()
        .find(|group| group.position.group_id == "bulk:shared")
        .unwrap();
    assert_eq!(shared.accounts.len(), 2);

    // Cancel ends a job without removing anything more.
    jobs.add(&request("canceled", &["late"])).unwrap();
    let claimed = jobs.claim().unwrap().unwrap();
    jobs.apply("canceled", claimed.generation, &Event::Cancel)
        .unwrap();
    assert_eq!(
        fixture.query("RETURN COUNT { (:AGRRemoveTask) }"),
        [[json!(0)]]
    );
    assert_eq!(
        library.run_removal(&claimed, &Cancel::default(), &|_, _| {}),
        Outcome::Interrupted(Interruption::NotRunning)
    );
    assert_eq!(
        fixture.query("MATCH (m:AGRMedia) RETURN m.id"),
        [[json!("late")]]
    );
}
