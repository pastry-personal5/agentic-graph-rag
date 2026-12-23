use super::{decisions::Between, *};
use crate::{FAULT, Fault, corrections::Problem, import_fixture::FixtureLibrary};
use agr_domain::{
    media::THUMBNAIL_RECIPE,
    removal::{RemovalStore, Remove},
    similarity::{ARTIFACT_DIGEST, DIMENSIONS, PROFILE},
    transfers::{Change, Command, Decision, Outcome},
    update::match_keys,
};
use std::time::{Duration, Instant};

const TIME: i64 = 1_800_000_015_000;

/// One account's source of an item, as an import or a viewer read stores it.
#[derive(Clone)]
struct Source {
    media: String,
    account: &'static str,
    name: String,
    size: (u64, u64),
    ms: i64,
    viewer: bool,
    kind: Kind,
    /// The only time known, instead of `ms`.
    local: Option<&'static str>,
}

fn source(media: &str, account: &'static str, name: &str, size: (u64, u64), ms: i64) -> Source {
    Source {
        media: media.into(),
        account,
        name: name.into(),
        size,
        ms,
        viewer: false,
        kind: Kind::Photo,
        local: None,
    }
}

/// The export of each account has the account's ID as its fingerprint.
fn seed(fixture: &FixtureLibrary, sources: &[Source]) {
    let rows: Vec<_> = sources
        .iter()
        .map(|seen| {
            let ms = seen.local.is_none().then_some(seen.ms);
            let keys = match_keys(&seen.name, seen.kind, seen.size, ms, seen.local);
            json!({
                "id": seen.media, "account": seen.account, "name": seen.name, "ms": ms,
                "kind": if seen.kind == Kind::Video { "video" } else { "photo" },
                "local_time": seen.local, "local": keys.local.map(|key| key.to_string()),
                "key": format!("{}-{}-{}", seen.media, seen.account, seen.name),
                "width": seen.size.0, "height": seen.size.1, "viewer": seen.viewer,
                "utc": keys.utc.map(|key| key.to_string()),
            })
        })
        .collect();
    fixture.with_store(|store| {
        store
            .select(
                "UNWIND $rows AS row
                 MERGE (m:AGRMedia {id: row.id})
                 ON CREATE SET m.kind = row.kind, m.filename = row.name, m.capture_ms = row.ms,
                     m.width = row.width, m.height = row.height,
                     m.digest = CASE WHEN NOT row.viewer THEN row.id END
                 MERGE (c:AGRCopy {key: row.id + ':' + row.account})
                 ON CREATE SET c.media_id = row.id, c.account_id = row.account, c.capture_ms = row.ms,
                     c.capture_unknown = CASE WHEN row.ms IS NULL THEN true END
                 MERGE (c)-[:AGR_COPY_OF]->(m)
                 CREATE (s:AGRSource {key: row.key, account_id: row.account, match_utc: row.utc,
                     match_local: row.local,
                     kind: CASE WHEN row.viewer THEN 'viewer' ELSE 'takeout' END,
                     title: CASE WHEN NOT row.viewer THEN row.name END,
                     fingerprint: CASE WHEN NOT row.viewer THEN row.account END,
                     viewer_observation: CASE WHEN row.viewer THEN row.key + ':seen' END})-[:AGR_SOURCE_OF]->(m)
                 CREATE (:AGRObservation {key: row.key + ':seen', instant_ms: row.ms, local_time: row.local_time,
                     origin: CASE WHEN row.viewer THEN 'viewer' WHEN row.ms IS NULL THEN 'embedded' ELSE 'sidecar' END,
                     filename: CASE WHEN row.viewer THEN row.name END,
                     width: CASE WHEN row.viewer THEN row.width END,
                     height: CASE WHEN row.viewer THEN row.height END})-[:AGR_OBSERVED_IN]->(s)",
                json!({"rows": rows}),
            )
            .unwrap()
    });
}

/// Give the photos of a query one current vector each.
fn vectors(fixture: &FixtureLibrary, photos: &str) {
    fixture.query(&format!(
        "{photos}
         SET m.thumbnail = m.id, m.thumbnail_recipe = {THUMBNAIL_RECIPE}, m.thumbnail_bytes = 1
         CREATE (:AGRPhotoEmbeddingDinov2 {{media_id: m.id, current: true, thumbnail: m.id,
             recipe: {THUMBNAIL_RECIPE}, bytes: 1, profile: '{PROFILE}', artifact: '{ARTIFACT_DIGEST}',
             dimensions: {DIMENSIONS}, metric: 'cosine',
             values: [i IN range(0, {DIMENSIONS} - 1) | CASE i WHEN 0 THEN 1.0 ELSE 0.0 END]}})"
    ));
}

fn incoming() -> View {
    View {
        incoming: true,
        ..View::default()
    }
}

fn accounts(fixture: &FixtureLibrary) {
    fixture.query(
        "UNWIND ['a', 'b', 'c'] AS id
         CREATE (:AGRAccount {id: id, key: id, address: id + '@example.invalid', imported: true})
         CREATE (:AGRImport {id: 'import-' + id, request_id: 'job-' + id, account_id: id,
             fingerprint: id, state: CASE id WHEN 'c' THEN 'running' ELSE 'finished' END})",
    );
}

fn all_items(db: &Browse, job: &Job, limit: usize) -> Vec<String> {
    let (mut ids, mut next) = db.job_items(job, None, limit).unwrap();
    while let Some(after) = next {
        let page = db.job_items(job, Some(&after), limit).unwrap();
        ids.extend(page.0);
        next = page.1;
    }
    ids
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance"]
fn disposable_neo4j_matches_transfers() {
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    accounts(&fixture);
    let (full, small, square) = ((4000, 3000), (1333, 1000), (3000, 3000));
    // Each group has its own minute.
    let at = |group: i64| TIME + group * 600_000;
    let mut viewer = source("page-b", "b", "page.jpg", small, at(7) - 15_000);
    viewer.viewer = true;
    let mut sources = vec![
        source("same", "a", "same.jpg", full, at(0)),
        source("same", "b", "same.jpg", full, at(0)),
        source("detail-a", "a", "detail.jpg", full, at(1)),
        source("detail-b", "b", "detail.jpg", full, at(1) + 20_000),
        source("resized-a", "a", "resized.jpg", full, at(2)),
        source("resized-b", "b", "resized.jpg", small, at(2)),
        source("cropped-a", "a", "cropped.jpg", full, at(3)),
        source("cropped-b", "b", "cropped.jpg", square, at(3)),
        source("renamed-a", "a", "renamed.jpg", full, at(4)),
        source("renamed-b", "b", "other.jpg", small, at(4)),
        source("bytes-a", "a", "bytes.jpg", full, at(5)),
        source("bytes-b", "b", "other-bytes.jpg", small, at(5)),
        // The third account shares a's record, so b has two possible sources.
        source("shared", "a", "shared.jpg", full, at(6)),
        source("shared", "c", "shared.jpg", full, at(6)),
        source("shared-b", "b", "shared.jpg", full, at(6)),
        source("page-a", "a", "page.jpg", full, at(7)),
        viewer,
        source("moment-a", "a", "one.jpg", full, at(8)),
        source("moment-b", "b", "two.jpg", square, at(8)),
        // An owner corrected the time of a's record.
        source("fixed-a", "a", "fixed.jpg", full, at(9)),
        source("fixed-b", "b", "fixed.jpg", full, at(9)),
        // Only a has these, as after a partial pass of the source.
        source("left", "a", "left.jpg", full, at(10)),
    ];
    for i in 0..12 {
        sources.push(source(
            &format!("burst-a{i:02}"),
            "a",
            &format!("{i}.jpg"),
            full,
            at(11),
        ));
    }
    sources.push(source("burst-b", "b", "new.jpg", full, at(11)));
    seed(&fixture, &sources);
    fixture.query("MATCH (m:AGRMedia) WHERE m.id IN ['bytes-a', 'bytes-b', 'moment-a', 'moment-b'] SET m.rendition_digest = left(m.id, 5)");
    fixture.query("MATCH (c:AGRCopy {media_id: 'fixed-a'})-[:AGR_COPY_OF]->(m) SET c.capture_ms = 5000, m.capture_ms = 5000");

    let db = fixture.browse(1);
    assert_eq!(db.transfer_job("job-c"), Ok(None));
    assert_eq!(db.transfer_job("absent"), Ok(None));
    let job = db.transfer_job("job-b").unwrap().unwrap();
    assert_eq!((job.account.as_str(), job.others), ("b", 2));
    let ids = all_items(&db, &job, ITEMS);
    assert_eq!(ids.len(), 10);
    assert_eq!((ids[0].as_str(), ids[9].as_str()), ("burst-b", "same"));
    for limit in [1, 3, 10] {
        assert_eq!(all_items(&db, &job, limit), ids);
    }

    // An update session reviews the items it visited.
    fixture.query(
        "CREATE (:AGRUpdateSession {id: 'visit', kind: 'update', state: 'done', update_account: 'b'})
         WITH 1 AS seed UNWIND ['page-b-b-page.jpg', 'same-b-same.jpg'] AS occurrence
         CREATE (:AGRReceipt {key: occurrence, job_id: 'visit', step: 1, occurrence: occurrence})",
    );
    let visit = db.transfer_job("visit").unwrap().unwrap();
    assert_eq!(all_items(&db, &visit, 1), ["page-b", "same"]);

    type Found = Vec<(String, Evidence, bool)>;
    let find = |account: &str, ids: &[String]| -> Vec<(String, Found)> {
        let listed = db.transfer_matches(account, ids, &incoming()).unwrap();
        listed
            .into_iter()
            .map(|listed| {
                let matches = listed.matches.into_iter();
                (
                    listed.item.media,
                    matches
                        .map(|found| {
                            let id = format!("{}:{}", found.other.media, found.other.account);
                            (id, found.evidence, found.clear)
                        })
                        .collect(),
                )
            })
            .collect()
    };
    let expected = [
        ("page-b", "page-a:a", Evidence::Resized, true),
        ("fixed-b", "fixed-a:a", Evidence::Details, true),
        ("bytes-b", "bytes-a:a", Evidence::Bytes, true),
        ("renamed-b", "renamed-a:a", Evidence::Time, false),
        ("cropped-b", "cropped-a:a", Evidence::Reshaped, false),
        ("resized-b", "resized-a:a", Evidence::Resized, true),
        ("detail-b", "detail-a:a", Evidence::Details, true),
        ("same", "same:a", Evidence::Identical, true),
    ];
    let ids: Vec<String> = ids.into_iter().chain(["page-b".into()]).collect();
    let found = find("b", &ids);
    for (item, other, evidence, clear) in expected {
        let (_, matches) = found.iter().find(|(id, _)| id == item).expect(item);
        assert_eq!(matches, &[(other.into(), evidence, clear)], "{item}");
        // The other side gives the same answer, whichever was imported first.
        let (other, _) = other.split_once(':').unwrap();
        let reverse = find("a", &[other.into()]);
        assert_eq!(
            reverse[0].1,
            [(format!("{item}:b"), evidence, clear)],
            "{other}"
        );
    }
    let (_, shared) = found.iter().find(|(id, _)| id == "shared-b").unwrap();
    assert_eq!(
        shared,
        &["shared:a", "shared:c"].map(|id| (id.to_owned(), Evidence::Details, false))
    );
    // a and c hold one record, yet b's twin still competes with it.
    let (_, twin) = &find("a", &["shared".into()])[0];
    assert_eq!(twin.len(), 2);
    assert!(twin.iter().all(|(.., clear)| !clear));
    assert!(!found.iter().any(|(id, _)| id == "moment-b"));
    assert_eq!(found.len(), 10);
    assert_eq!(find("a", &["left".into(), "absent".into()]), []);
    let burst = &db
        .transfer_matches("b", &["burst-b".into()], &incoming())
        .unwrap()[0];
    assert_eq!((burst.matches.len(), burst.more), (8, true));

    // Without an instant, items match by their local minute.
    let film = |media, account| Source {
        kind: Kind::Video,
        ..source(media, account, "film.mp4", full, at(12))
    };
    let local = |media, account| Source {
        local: Some("2026-12-20T10:00:05"),
        ..source(media, account, "local.jpg", full, 0)
    };
    seed(
        &fixture,
        &[
            film("film-a", "a"),
            film("film-b", "b"),
            local("local-a", "a"),
            local("local-b", "b"),
        ],
    );
    let details = |other: &str, clear| vec![(format!("{other}:a"), Evidence::Details, clear)];
    assert_eq!(
        find("b", &["film-b".into(), "local-b".into()]),
        [
            ("film-b".into(), details("film-a", true)),
            ("local-b".into(), details("local-a", true)),
        ]
    );
    // Another length needs a look.
    fixture.query("MATCH (m:AGRMedia {kind: 'video'}) SET m.duration_ms = CASE m.id WHEN 'film-a' THEN 3000 ELSE 60000 END");
    assert_eq!(find("b", &["film-b".into()])[0].1, details("film-a", false));
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance"]
fn disposable_neo4j_records_transfers() {
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    accounts(&fixture);
    let size = (4000, 3000);
    let at = |group: i64| TIME + group * 600_000;
    let twin = |name: &str, group| {
        ["a", "b"].map(|account| {
            source(
                &format!("{name}-{account}"),
                account,
                &format!("{name}.jpg"),
                size,
                at(group),
            )
        })
    };
    let mut sources = vec![
        source("same", "a", "same.jpg", size, at(0)),
        source("same", "b", "same.jpg", size, at(0)),
    ];
    for (name, group) in [
        ("one", 1),
        ("two", 2),
        ("three", 3),
        ("four", 4),
        ("page", 5),
        ("loop", 6),
    ] {
        sources.extend(twin(name, group));
    }
    seed(&fixture, &sources);
    let db = fixture.browse(1);
    let library = fixture.open("app").unwrap();

    let review = |account: &str, ids: &[&str], view: &View| {
        let ids: Vec<_> = ids.iter().map(|id| (*id).to_owned()).collect();
        db.transfer_matches(account, &ids, view).unwrap()
    };
    let command = |key: &str, change| Command {
        library: library.library_id.clone(),
        key: key.into(),
        change,
    };
    let decide = |key: &str, decision, together, pairs| {
        let job = "job-b".into();
        command(
            key,
            Change::Decide {
                decision,
                job,
                together,
                pairs,
            },
        )
    };
    let outcome = |recorded, skipped| Ok(Outcome { recorded, skipped });
    // The hidden copies, after checking that both flags follow the decisions.
    let hidden = || -> Vec<String> {
        for (statement, meaning) in crate::import_fixture::RECORD_CHECKS {
            assert_eq!(fixture.query(statement), [[json!(0)]], "{meaning}");
        }
        let rows =
            fixture.query("MATCH (c:AGRCopy {historical: true}) RETURN c.key ORDER BY c.key");
        rows.iter()
            .map(|row| row[0].as_str().unwrap().to_owned())
            .collect()
    };
    let count = || fixture.query("MATCH (t:AGRTransfer) RETURN count(t)")[0][0].clone();
    let pick = |account: &str, id: &str, other: &str, view: &View| {
        let listed = review(account, &[id], view).pop().expect(id);
        let found = listed
            .matches
            .into_iter()
            .find(|found| found.other.media == other);
        found.unwrap_or_else(|| panic!("{id} and {other}"))
    };

    // The sheet freezes five pairs, and one of them changes before the commit.
    let ids = ["four-b", "three-b", "two-b", "one-b", "same"];
    let frozen: Vec<_> = review("b", &ids, &incoming())
        .into_iter()
        .map(|mut listed| {
            assert!(listed.matches[0].clear);
            listed.matches.remove(0).pair
        })
        .collect();
    assert_eq!(frozen.len(), 5);
    fixture.query(
        "MATCH (s:AGRSource {title: 'two.jpg', account_id: 'a'}) SET s.title = 'renamed.jpg'",
    );
    let batch = decide("batch", Decision::Move, true, frozen.clone());
    FAULT.set(Some(Fault::BeforeCommit));
    assert!(library.transfer(&batch).is_err());
    assert_eq!((hidden(), count()), (vec![], json!(0)));
    assert_eq!(review("b", &ids, &incoming()).len(), 5);
    let before = db.revision().unwrap();
    FAULT.set(Some(Fault::CommitReplyLost));
    assert_eq!(library.transfer(&batch), outcome(4, 1));
    assert_eq!(library.transfer(&batch), outcome(4, 1));
    assert_eq!((db.revision().unwrap(), count()), (before + 1, json!(4)));
    let moved = ["four-a:a", "one-a:a", "same:a", "three-a:a"];
    assert_eq!(hidden(), moved);
    let reused = decide("batch", Decision::Copy, true, frozen.clone());
    assert_eq!(library.transfer(&reused), Err(Problem::Stale));
    // The same pairs in another command are no longer what the owner saw.
    let again = decide("again", Decision::Copy, true, frozen.clone());
    assert_eq!(library.transfer(&again), outcome(0, 5));

    // The changed pair is back in the list, for an individual decision.
    let left = review("b", &ids, &incoming());
    assert_eq!(left.len(), 1);
    let found = &left[0].matches[0];
    assert_eq!((left[0].item.media.as_str(), found.clear), ("two-b", false));
    let pair = vec![found.pair.clone()];
    let distinct = decide("distinct", Decision::Distinct, false, pair);
    assert_eq!(library.transfer(&distinct), outcome(1, 0));
    assert_eq!(review("b", &ids, &incoming()), []);
    assert_eq!(hidden(), moved);

    let between = Between::default();
    let all = db.transfer_decisions(&between, None, 10).unwrap();
    assert_eq!((all.len(), db.transfer_total(&between)), (5, Ok(5)));
    assert_eq!(all[0].decision, Decision::Distinct);
    let mut paged = db.transfer_decisions(&between, None, 2).unwrap();
    paged.extend(db.transfer_decisions(&between, paged.last(), 10).unwrap());
    assert_eq!(paged, all);
    let keys: Vec<_> = all.iter().map(|known| known.key.clone()).collect();
    assert_eq!(db.transfer_keys(&between).unwrap(), keys);
    let away = Between {
        source: Some("b".into()),
        destination: None,
    };
    assert_eq!(db.transfer_total(&away), Ok(0));

    // A chain leaves the item current in its last account only.
    seed(&fixture, &[source("one-c", "c", "one.jpg", size, at(1))]);
    let onward = review("c", &["one-c"], &incoming()).pop().unwrap();
    assert!(onward.matches.iter().all(|found| !found.clear));
    let gone = onward
        .matches
        .iter()
        .find(|found| found.other.media == "one-a")
        .unwrap();
    assert!(gone.other.historical);
    assert_eq!(gone.moved_to.as_deref(), Some("b"));
    let pair = pick("c", "one-c", "one-b", &incoming()).pair;
    let onward = decide("onward", Decision::Move, false, vec![pair]);
    assert_eq!(library.transfer(&onward), outcome(1, 0));
    assert_eq!(
        hidden(),
        ["four-a:a", "one-a:a", "one-b:b", "same:a", "three-a:a"]
    );
    // A job that saw the item in its first account later can move it back.
    let later = View {
        since_ms: Some(u64::MAX >> 12),
        ..incoming()
    };
    let pair = pick("a", "one-a", "one-c", &later).pair;
    let back = decide("back", Decision::Move, false, vec![pair]);
    assert_eq!(library.transfer(&back), outcome(1, 0));
    assert_eq!(
        hidden(),
        ["four-a:a", "one-b:b", "one-c:c", "same:a", "three-a:a"]
    );
    // The move that this one ended stays ended after an undo.
    let last = db.transfer_history("one-a").unwrap();
    assert_eq!(last.len(), 2);
    assert!(last[0].ended_ms.is_none() && last[1].ended_ms.is_some());
    let undo = command("undo", Change::Undo(vec![last[0].key.clone()]));
    assert_eq!(library.transfer(&undo), outcome(1, 0));
    assert_eq!(library.transfer(&undo), outcome(1, 0));
    assert_eq!(hidden(), ["four-a:a", "one-b:b", "same:a", "three-a:a"]);

    // Undoing a batch returns its pairs to the list and keeps the history.
    let same = db.transfer_history("same").unwrap();
    let undo = Change::Undo(vec![same[0].key.clone(), "absent".into()]);
    assert_eq!(library.transfer(&command("undo same", undo)), outcome(1, 1));
    assert_eq!(hidden(), ["four-a:a", "one-b:b", "three-a:a"]);
    assert!(db.transfer_history("same").unwrap()[0].ended_ms.is_some());
    let pair = &review("b", &["same"], &incoming())[0].matches[0];
    assert_eq!((pair.evidence, pair.clear), (Evidence::Identical, true));

    // An update that visits the old account later is a new sighting.
    fixture.query(
        "UNWIND [['old', 1], ['new', 9000000000000]] AS session
         CREATE (:AGRUpdateSession {id: session[0], kind: 'update', state: 'done', update_account: 'a', created_ms: session[1]})
         WITH session UNWIND CASE session[0] WHEN 'old' THEN ['four-a', 'three-a'] ELSE ['four-a'] END AS media
         CREATE (:AGRReceipt {key: session[0] + media, job_id: session[0], step: 1,
             occurrence: media + '-a-' + split(media, '-')[0] + '.jpg'})",
    );
    assert!(db.transfer_history("four-b").unwrap()[0].seen_again);
    assert!(!db.transfer_history("three-b").unwrap()[0].seen_again);

    // The destination merges into its source, which leaves an identical file.
    let pair = pick("b", "page-b", "page-a", &incoming()).pair;
    let page = decide("page", Decision::Move, true, vec![pair]);
    assert_eq!(library.transfer(&page), outcome(1, 0));
    library
        .fixture_merge_viewer_media("page-b", "page-a")
        .unwrap();
    assert_eq!(hidden(), ["four-a:a", "one-b:b", "page-a:a", "three-a:a"]);
    // Two merges can turn separate moves into a loop. The newer one stands.
    seed(
        &fixture,
        &["a", "b"].map(|account| {
            source(
                &format!("loop2-{account}"),
                account,
                "loop2.jpg",
                size,
                at(7),
            )
        }),
    );
    let there = pick("b", "loop-b", "loop-a", &incoming()).pair;
    let there = decide("there", Decision::Move, true, vec![there]);
    assert_eq!(library.transfer(&there), outcome(1, 0));
    let back = pick("a", "loop2-a", "loop2-b", &incoming()).pair;
    let back = decide("and back", Decision::Move, true, vec![back]);
    assert_eq!(library.transfer(&back), outcome(1, 0));
    fixture.query(
        "MATCH (t:AGRTransfer {source_media: 'loop2-b'}) SET t.decided_ms = t.decided_ms + 1",
    );
    library
        .fixture_merge_viewer_media("loop2-b", "loop-b")
        .unwrap();
    library
        .fixture_merge_viewer_media("loop2-a", "loop-a")
        .unwrap();
    assert_eq!(
        hidden(),
        ["four-a:a", "loop-b:b", "one-b:b", "page-a:a", "three-a:a"]
    );

    // Removing a destination makes its source current. Removing a source
    // leaves the destination as it was.
    let removed = |ids: &[&str]| {
        let ids: Vec<_> = ids.iter().map(|id| (*id).to_owned()).collect();
        db.transfer_returns(&ids).unwrap()
    };
    assert_eq!(
        (
            removed(&["three-b", "same"]),
            removed(&["three-b", "three-a"])
        ),
        (1, 0)
    );
    let remove = |id: &str| {
        library
            .remove(&Remove {
                command_id: format!("remove {id}"),
                library_id: library.library_id.clone(),
                media_id: id.into(),
                revision: db.revision().unwrap(),
            })
            .unwrap();
    };
    remove("three-b");
    assert_eq!(db.transfer_history("three-a").unwrap(), []);
    remove("four-a");
    assert_eq!(db.transfer_history("four-b").unwrap(), []);
    assert_eq!(hidden(), ["loop-b:b", "one-b:b", "page-a:a"]);
    // A third account that turns out to hold a hidden record makes it current.
    seed(&fixture, &[source("one-b", "c", "one.jpg", size, at(1))]);
    fixture.with_store(|store| {
        let tx = store.lock(&library.library_id).unwrap();
        settle(&tx, &["one-b".to_owned()].into()).unwrap();
        tx.commit().unwrap();
    });
    assert_eq!(hidden(), ["loop-b:b", "one-b:b", "page-a:a"]);

    let rows = db.transfer_rows(&["one-a", "same", "absent"]).unwrap();
    assert_eq!((rows.len(), rows["same"].accounts.len()), (2, 2));
    // Only current vectors count.
    vectors(
        &fixture,
        "MATCH (m:AGRMedia) WHERE m.id IN ['one-a', 'one-b', 'same']",
    );
    fixture.query("MATCH (e:AGRPhotoEmbeddingDinov2 {media_id: 'same'}) SET e.current = false");
    let similar =
        db.transfer_similarity(&[("one-a", "one-b"), ("one-a", "same"), ("one-a", "one-c")]);
    let similar = similar.unwrap();
    assert!(
        similar[0].is_some_and(|score| (score - 1.0).abs() < 1e-6),
        "{similar:?}"
    );
    assert_eq!(similar[1..], [None, None]);
}

fn report(name: &str, mut times: Vec<Duration>) {
    times.sort();
    let at = |part: usize| times[(times.len() - 1) * part / 100];
    println!(
        "{name}: p50 {:?}, p95 {:?}, worst {:?} over {}",
        at(50),
        at(95),
        at(100),
        times.len()
    );
}

/// 50,000 photos in account a and what became of them in b. An event is 20
/// bursts of five shots within one second, seven seconds apart.
#[test]
#[ignore = "requires a fresh disposable Neo4j instance"]
fn disposable_neo4j_measures_transfers() {
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    accounts(&fixture);
    let photos: Vec<usize> = (0..50_000).collect();
    for chunk in photos.chunks(2_500) {
        let mut sources = vec![];
        for &i in chunk {
            let ms = TIME + (i / 100) as i64 * 86_400_000 + (i % 100 / 5) as i64 * 7_000;
            let name = format!("IMG_{i:05}.jpg");
            let full = (4000, 3000);
            sources.push(source(
                &format!("{i:05}-aaaaaaaa-bbbb-4ccc-8ddd-eeee"),
                "a",
                &name,
                full,
                ms,
            ));
            // Of ten photos, one is the same file, five keep their size, three
            // are smaller and one was renamed.
            let kept = if i % 10 == 0 { "a" } else { "b" };
            let id = format!("{i:05}-{}aaaaaaa-bbbb-4ccc-8ddd-eeee", kept);
            let size = if (6..9).contains(&(i % 10)) {
                (1333, 1000)
            } else {
                full
            };
            let name = if i % 10 == 9 {
                format!("renamed-{i}.jpg")
            } else {
                name
            };
            sources.push(source(&id, "b", &name, size, ms));
        }
        seed(&fixture, &sources);
    }
    // The first page's photos were indexed.
    vectors(&fixture, "MATCH (m:AGRMedia) WHERE m.id >= '49900'");
    fixture.query("CALL db.awaitIndexes(60)");
    let db = fixture.browse(1);
    let plan = |name: String, statement: &str, mut params: Value, index: &str| {
        let statement = db.guarded(statement, &mut params);
        let plan = fixture.with_store(|store| store.profile_fixture(&statement, params));
        let (mut work, mut hits, mut used) = (vec![&plan], 0, BTreeSet::new());
        while let Some(node) = work.pop() {
            let operator = node["operatorType"].as_str().unwrap();
            let detail = node["arguments"]["Details"].as_str().unwrap_or_default();
            // The library is one node, so scanning its label reads one row.
            assert!(
                !operator.contains("AllNodesScan")
                    && (!operator.contains("NodeByLabelScan") || detail.contains(":AGRLibrary")),
                "{operator} {detail}"
            );
            let cost = node["dbHits"].as_u64().unwrap_or_default();
            hits += cost;
            used.extend(node["arguments"]["UsedIndexes"].as_str().map(str::to_owned));
            work.extend(node["children"].as_array().unwrap());
        }
        println!("plan for {name}: {hits} hits, {used:?}");
        assert!(used.iter().any(|used| used.contains(index)), "{used:?}");
        assert!(hits < 500_000, "{hits}");
    };
    // A page is the matches and everything its rows show.
    let page = |ids: &[String]| {
        let start = Instant::now();
        let listed = db.transfer_matches("b", ids, &incoming()).unwrap();
        assert_eq!(listed.len(), ids.len());
        let pairs: Vec<_> = listed
            .iter()
            .flat_map(|listed| {
                let item = listed.item.media.as_str();
                let matches = listed.matches.iter();
                matches.map(move |found| (item, found.other.media.as_str()))
            })
            .collect();
        let media: BTreeSet<_> = pairs.iter().flat_map(|(a, b)| [*a, *b]).collect();
        let media: Vec<_> = media.into_iter().collect();
        assert_eq!(db.transfer_rows(&media).unwrap().len(), media.len());
        let similar = db.transfer_similarity(&pairs).unwrap();
        let indexed = |id: &str| id >= "49900";
        assert!(
            similar
                .iter()
                .zip(&pairs)
                .all(|(score, (item, _))| score.is_some() == indexed(item)),
            "{similar:?}"
        );
        start.elapsed()
    };
    let open = || {
        let start = Instant::now();
        let job = db.transfer_job("job-b").unwrap().unwrap();
        let (ids, next) = db.transfer_items(&job, None).unwrap();
        page(&ids[..48]);
        (start.elapsed(), job, ids, next)
    };
    // Clearing the plan cache stands in for the first review after a restart.
    let clear = || fixture.query("CALL db.clearQueryCaches()");
    clear();
    let (cold, job, mut ids, mut next) = open();
    println!("first page: cold {cold:?}");
    report("first page: warm", (0..20).map(|_| open().0).collect());
    // The planner's statistics are still old here, as right after an import.
    let accounts = ["a", "b", "c"].map(str::to_owned);
    let (items, params) = items_statement(&job, None, ITEMS);
    let rows = db.query(&items, params.clone()).unwrap();
    println!("items: {} bytes", json!(rows).to_string().len());
    plan("items".into(), &items, params, "agr_source_export");
    for size in [48, 500] {
        let lookup = Lookup {
            media: ids[..size].iter().cloned().collect(),
            ..Lookup::default()
        };
        let mut next = Lookup::default();
        for item in copies(|text, params| db.query(text, params), &accounts, &lookup).unwrap() {
            next.add(&item, &mut Lookup::default());
        }
        let params = parameters(&accounts, &next, &Value::Null);
        let rows = db.query(&statement(), params.clone()).unwrap();
        println!(
            "copies for {size}: {} rows, {} bytes",
            rows.len(),
            json!(rows).to_string().len()
        );
        plan(
            format!("{size} items"),
            &statement(),
            params,
            "agr_copy_capture",
        );
    }

    let start = Instant::now();
    while let Some(after) = next {
        let more = db.transfer_items(&job, Some(&after)).unwrap();
        ids.extend(more.0);
        next = more.1;
    }
    println!(
        "the other {} items: {:?}",
        ids.len() - ITEMS,
        start.elapsed()
    );
    assert_eq!(ids.len(), 50_000);
    // Plan the rest with current statistics.
    fixture.query("CALL db.prepareForReplanning(60)");
    clear();
    println!("later page: cold {:?}", page(&ids[25_000..25_048]));
    let later = ids[1_000..].chunks(48).step_by(17);
    report("later page: warm", later.map(page).collect());

    // Counting the matches and freezing the clear ones are one pass.
    let start = Instant::now();
    let (mut clear, mut slices) = (0, vec![]);
    for slice in ids.chunks(500) {
        let at = Instant::now();
        let listed = db.transfer_matches("b", slice, &incoming()).unwrap();
        clear += listed
            .iter()
            .filter(|listed| listed.matches[0].clear)
            .count();
        slices.push(at.elapsed());
    }
    println!("total and every clear pair: {:?}", start.elapsed());
    report("one slice of 500", slices);
    assert_eq!(clear, 45_000);
}
