use super::*;

pub(super) fn save_order_steps(
    library: &Arc<Writable>,
    id: &str,
    account: &str,
    address: &str,
    items: &[&str],
) -> Job {
    let jobs = Jobs(library.clone());
    let (job, _) = jobs
        .begin_update(
            JobRequest {
                id: id.into(),
                account: Account::new(address).unwrap(),
                payload: Payload::Update {
                    account_id: account.into(),
                    start_item: items[0].into(),
                    follow_up: None,
                },
                limit: agr_domain::ai::DEFAULT_CALL_LIMIT,
            },
            None,
            15,
        )
        .unwrap();
    let claim = job.claim();
    let cancel = Cancel::default();
    let mut saved = None;
    for (index, item_id) in items.iter().enumerate() {
        let step = index as u64 + 1;
        saved = Some(
            writer(library)
                .commit(
                    &Request {
                        claim: &claim,
                        step,
                        cancel: &cancel,
                    },
                    PreparedStep {
                        suppression_revision: library.suppression_revision().unwrap(),
                        previous: saved.as_ref(),
                        item: &VerifiedItem {
                            account_id: account.into(),
                            item_id: (*item_id).into(),
                            kind: Some(Kind::Video),
                            document: 1,
                            route: step,
                        },
                        details: Some(Details::default()),
                        image: Image::Unavailable,
                        suppression_only: false,
                    },
                )
                .unwrap(),
        );
    }
    jobs.job(&job.id).unwrap().unwrap()
}

pub(super) fn preserves_verified_order_on_interrupted_playback(
    fixture: &FixtureLibrary,
    library: &Arc<Writable>,
) {
    use agr_domain::{
        jobs::Reason,
        update::{Next, Operation, Playback, Reply, ViewerPort},
    };
    use std::time::Duration;
    let _owner = library.lock_playback().unwrap();
    let jobs = Jobs(library.clone());
    let scan = |id: &str, items: &[&str]| {
        save_order_steps(library, id, "a", "fixture@example.invalid", items)
    };
    let pause_scan = |id, items: &[&str]| {
        let job = scan(id, items);
        jobs.interrupt_update(&job, Reason::Owner).unwrap();
    };
    let active = || {
        fixture.query(
            "MATCH (s:AGRSource {account_id: 'a'})-[:AGR_NEXT]->(t)
         WHERE s.viewer_item STARTS WITH 'order-'
         RETURN s.viewer_item, t.viewer_item ORDER BY s.viewer_item",
        )
    };
    let edges = |pairs: &[(&str, &str)]| {
        pairs
            .iter()
            .map(|(left, right)| {
                vec![
                    json!(format!("order-{left}")),
                    json!(format!("order-{right}")),
                ]
            })
            .collect::<Vec<_>>()
    };
    pause_scan(
        "order-initial",
        &["order-a", "order-b", "order-c", "order-d", "order-e"],
    );
    pause_scan("order-insert", &["order-a", "order-x", "order-b"]);
    assert_eq!(
        active(),
        edges(&[("a", "x"), ("b", "c"), ("c", "d"), ("d", "e"), ("x", "b")])
    );
    pause_scan("order-move", &["order-b", "order-d"]);
    assert_eq!(
        active(),
        edges(&[("a", "x"), ("b", "d"), ("d", "e"), ("x", "b")])
    );
    assert_eq!(
        fixture.query(
            "MATCH (:AGRSource {viewer_item: 'order-c'})-[:AGR_SOURCE_OF]->(m:AGRMedia)
         RETURN count(m)"
        ),
        [[json!(1)]]
    );
    let order = || {
        fixture.query(
            "MATCH (s:AGRSource {account_id: 'a'})-[r:AGR_NEXT|AGR_NEXT_PENDING|AGR_NEXT_PAST]->(t)
         WHERE s.viewer_item STARTS WITH 'order-'
         RETURN s.viewer_item, t.viewer_item, type(r), properties(r)
         ORDER BY s.viewer_item, t.viewer_item, type(r)",
        )
    };
    let before = order();
    let current = VerifiedItem {
        account_id: "a".into(),
        item_id: "order-b".into(),
        kind: Some(Kind::Video),
        document: 1,
        route: 1,
    };
    for (id, next, reason) in [
        (
            "order-inconclusive",
            Err(UpdateReason::ViewerUnavailable.into()),
            UpdateReason::ViewerUnavailable,
        ),
        (
            "order-manual-jump",
            Ok(Reply::Next(Next::Item(VerifiedItem {
                item_id: "order-e".into(),
                route: 3,
                ..current.clone()
            }))),
            UpdateReason::ViewerMoved,
        ),
        (
            "order-wraparound",
            Ok(Reply::Next(Next::Item(VerifiedItem {
                route: 2,
                ..current.clone()
            }))),
            UpdateReason::RepeatedItem,
        ),
    ] {
        let job = scan(id, &["order-b"]);
        let port = ViewerPort::default();
        let viewer = port.attach();
        std::thread::scope(|scope| {
            let run = scope.spawn(|| {
                update::run_foreground(
                    &writer(library),
                    &port,
                    &job,
                    &Playback::default(),
                    Duration::ZERO,
                    |_| {},
                )
            });
            let timeout = Duration::from_secs(5);
            let call = viewer.recv_timeout(timeout).unwrap();
            assert!(
                matches!(&call.operation, Operation::Current { item, .. } if item == "order-b")
            );
            call.finish(Ok(Reply::Item(current.clone())));
            let call = viewer.recv_timeout(timeout).unwrap();
            assert!(matches!(&call.operation, Operation::Verify(item) if item == &current));
            call.finish(Ok(Reply::Item(current.clone())));
            let call = viewer.recv_timeout(timeout).unwrap();
            assert!(matches!(&call.operation, Operation::Next(item) if item == &current));
            call.finish(next);
            assert_eq!(run.join().unwrap(), Outcome::UpdateInterrupted(reason));
        });
        jobs.interrupt_update(&job, Reason::Update(reason)).unwrap();
        assert_eq!(order(), before);
    }
    let job = scan("order-verified-end", &["order-b"]);
    let request = Request {
        claim: &job.claim(),
        step: 2,
        cancel: &Cancel::default(),
    };
    let saved = job.checkpoint.as_deref().unwrap();
    let busy = agr_library::testing::lock_files(library).unwrap();
    assert_eq!(
        writer(library).finish(&request, saved),
        Err(UpdateReason::LibraryBusy.into())
    );
    assert_eq!(order(), before);
    drop(busy);
    writer(library).finish(&request, saved).unwrap();
    assert_eq!(active(), edges(&[("a", "x"), ("d", "e"), ("x", "b")]));
}
