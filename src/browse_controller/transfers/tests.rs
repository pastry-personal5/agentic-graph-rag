use super::*;
use agr_domain::{
    transfers::{Evidence, Outcome},
    viewer::Kind,
};
use agr_library::transfers::Found;

const LIBRARY: &str = "library";

fn held(media: &str, account: &str) -> Held {
    Held {
        media: media.into(),
        account: account.into(),
        kind: Kind::Photo,
        capture_ms: None,
        bytes: vec![],
        facts: vec![],
        duration_ms: None,
        historical: false,
        corrected: media == "old-0",
    }
}

/// An item that came from the first account, with its matches there.
fn listed(item: &str, matches: &[(&str, Evidence, bool)]) -> Listed {
    let item = held(item, "new");
    Listed {
        moved_to: None,
        matches: matches
            .iter()
            .map(|(other, evidence, clear)| {
                let other = held(other, "old");
                Found {
                    pair: Pair {
                        source: other.side(),
                        destination: item.side(),
                        stamp: format!("{} {}", other.media, item.media),
                    },
                    other,
                    moved_to: None,
                    evidence: *evidence,
                    clear: *clear,
                }
            })
            .collect(),
        more: false,
        item,
    }
}

fn clear(at: usize) -> Listed {
    listed(
        &format!("new-{at}"),
        &[(&format!("old-{at}"), Evidence::Details, true)],
    )
}

fn review() -> Review {
    Review {
        id: "job".into(),
        view: View {
            incoming: true,
            ..View::default()
        },
        wanted: PAGE,
        ..Review::default()
    }
}

fn opened(items: usize) -> TransferData {
    TransferData::Opened {
        job: Some(Job {
            id: "job".into(),
            account: "new".into(),
            fingerprint: None,
            others: 1,
            since_ms: Some(7),
        }),
        accounts: vec![],
        items: (0..items).map(|at| format!("new-{at}")).collect(),
        next: None,
    }
}

/// Answer every read, with a clear pair for each item below `matching`.
fn drain(review: &mut Review, items: usize, matching: usize) -> (usize, usize) {
    let (mut scans, mut shows) = (0, 0);
    let find = |ids: &[String]| {
        (0..matching)
            .map(clear)
            .filter(|listed| ids.contains(&listed.item.media))
            .collect::<Vec<_>>()
    };
    while let Some(action) = review.step(LIBRARY) {
        let data = match &action {
            TransferAction::Open(id) => {
                assert_eq!(id, "job");
                opened(items)
            }
            TransferAction::Scan { ids, view, .. } => {
                assert!(ids.len() <= SLICE && view.since_ms == Some(7));
                scans += 1;
                TransferData::Scanned(find(ids))
            }
            TransferAction::Show { ids, .. } => {
                assert!(ids.len() <= PAGE);
                shows += 1;
                TransferData::Shown {
                    listed: find(ids),
                    rows: HashMap::new(),
                    similar: HashMap::new(),
                }
            }
            _ => panic!("only reads"),
        };
        review.accept(action, data);
    }
    (scans, shows)
}

fn commit(review: &mut Review) -> (String, Change) {
    match review.step(LIBRARY) {
        Some(TransferAction::Commit(command)) => (command.key, command.change),
        _ => panic!("a commit"),
    }
}

fn settle(review: &mut Review, recorded: u64, skipped: u64) {
    review.settle(Ok(Outcome { recorded, skipped }));
}

fn batch(review: &mut Review, frozen: Frozen, together: bool) {
    review.batch = Some(Batch {
        key: "key".into(),
        job: "job".into(),
        frozen,
        decision: Decision::Move,
        together,
        done: 0,
        recorded: 0,
        skipped: 0,
        stopping: false,
    });
}

#[test]
fn counts_every_match_and_shows_one_page() {
    let mut review = review();
    let (scans, shows) = drain(&mut review, 1_100, 60);
    assert_eq!((scans, shows), (3, 1));
    let state = review.state();
    assert_eq!(state["counted"], true);
    assert_eq!((&state["total"], &state["clear"]), (&json!(60), &json!(60)));
    assert_eq!(state["more"], true);
    assert_eq!(review.rows()["pairs"].as_array().unwrap().len(), PAGE);
    review.wanted += PAGE;
    assert_eq!(drain(&mut review, 1_100, 60), (0, 1));
    assert_eq!(review.rows()["pairs"].as_array().unwrap().len(), 60);
}

#[test]
fn orders_matches_by_evidence_then_similarity() {
    let mut review = review();
    review.accept(TransferAction::Open("job".into()), opened(1));
    let found = [
        ("far", Evidence::Time, false),
        ("near", Evidence::Time, false),
        ("unknown", Evidence::Time, false),
        ("name", Evidence::Reshaped, false),
    ];
    let scan = review.step(LIBRARY).unwrap();
    review.accept(scan, TransferData::Scanned(vec![listed("new-0", &found)]));
    let show = review.step(LIBRARY).unwrap();
    let score = |other: &str, score| (("new-0".to_owned(), other.to_owned()), score);
    let shown = TransferData::Shown {
        listed: vec![listed("new-0", &found)],
        rows: HashMap::new(),
        similar: HashMap::from([score("far", 0.2), score("near", 0.9)]),
    };
    assert!(review.accept(show, shown));
    let rows = review.rows();
    let matches = rows["pairs"][0]["matches"].as_array().unwrap();
    let order: Vec<_> = matches.iter().map(|found| &found["other"]["id"]).collect();
    assert_eq!(order, ["name", "near", "far", "unknown"]);
    assert!(matches[3]["similarity"].is_null());
}

#[test]
fn commits_in_chunks_that_a_retry_repeats() {
    let mut review = review();
    drain(&mut review, 450, 450);
    let clear = review
        .entries
        .iter()
        .filter_map(|entry| entry.clear.clone());
    let pairs: Vec<_> = clear.map(|(pair, _)| pair).collect();
    assert_eq!(pairs.len(), 450);
    batch(
        &mut review,
        Frozen::Pairs {
            pairs,
            corrected: 1,
        },
        true,
    );
    let (key, change) = commit(&mut review);
    assert_eq!((key.as_str(), change.len()), ("key:0", CHUNK));
    // A lost reply leaves the step in place, with the same key.
    review.failed = true;
    assert!(review.step(LIBRARY).is_none());
    review.failed = false;
    assert_eq!(commit(&mut review), (key, change));
    settle(&mut review, 198, 2);
    assert_eq!(commit(&mut review).0, "key:200");
    settle(&mut review, 200, 0);
    let (key, change) = commit(&mut review);
    assert_eq!((key.as_str(), change.len()), ("key:400", 50));
    settle(&mut review, 50, 0);
    assert_eq!(
        review.result,
        json!({"undo": false, "recorded": 448, "skipped": 2, "left": 0})
    );
    // The skipped pairs return to the list.
    drain(&mut review, 450, 2);
    assert_eq!(review.state()["total"], 2);
}

#[test]
fn stops_after_the_chunk_that_is_being_recorded() {
    let mut review = review();
    let keys = (0..500).map(|at| format!("t{at}")).collect();
    batch(&mut review, Frozen::Keys(keys), true);
    commit(&mut review);
    review.batch.as_mut().unwrap().stopping = true;
    settle(&mut review, 200, 0);
    assert!(review.batch.is_none());
    assert_eq!(
        review.result,
        json!({"undo": true, "recorded": 200, "skipped": 0, "left": 300})
    );
    assert!(review.stale);
}

#[test]
fn a_single_decision_rereads_only_the_pairs_that_share_a_copy() {
    let mut review = review();
    review.accept(TransferAction::Open("job".into()), opened(3));
    let shared = || {
        vec![
            listed("new-0", &[("shared", Evidence::Time, false)]),
            listed("new-1", &[("shared", Evidence::Time, false)]),
            clear(2),
        ]
    };
    let scan = review.step(LIBRARY).unwrap();
    review.accept(scan, TransferData::Scanned(shared()));
    let show = review.step(LIBRARY).unwrap();
    let shown = |listed| TransferData::Shown {
        listed,
        rows: HashMap::new(),
        similar: HashMap::new(),
    };
    review.accept(show, shown(shared()));
    let pair = shared()[0].matches[0].pair.clone();
    batch(
        &mut review,
        Frozen::Pairs {
            pairs: vec![pair],
            corrected: 0,
        },
        false,
    );
    commit(&mut review);
    settle(&mut review, 1, 0);
    let Some(TransferAction::Show { account, ids, view }) = review.step(LIBRARY) else {
        panic!("a reread")
    };
    assert_eq!(ids, ["new-0", "new-1"]);
    // The decided pair is gone. The other one stays in place.
    review.accept(
        TransferAction::Show { account, ids, view },
        shown(vec![shared().remove(1)]),
    );
    let left: Vec<_> = review.entries.iter().map(|entry| &entry.media).collect();
    assert_eq!(left, ["new-1", "new-2"]);
    assert!(review.step(LIBRARY).is_none());
}

#[test]
fn a_shared_item_is_historical_only_in_the_account_it_left() {
    let account = |id: &str, historical| AccountOption {
        id: id.into(),
        address: format!("{id}@example.invalid"),
        imported: true,
        historical,
    };
    let row = Row {
        accounts: vec![account("old", true), account("new", false)],
        ..Row::gap(agr_domain::browse::ViewerPosition::Takeout("shared".into()))
    };
    let mut review = review();
    review.rows.insert("shared".into(), row);
    let historical = |account| {
        let side = held("shared", account).side();
        review.side(&side, None)["historical"].clone()
    };
    assert_eq!(
        (historical("old"), historical("new")),
        (json!(true), json!(false))
    );
}
