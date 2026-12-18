use super::*;

pub(super) fn drive_update_through_queue(fixture: &FixtureLibrary, library: &Arc<Writable>) {
    use crate::library_update::Runner;
    use agr_domain::{
        jobs::JobQueue,
        update::{Next, Operation, Reply, ViewerPort},
    };
    use std::time::Duration;
    let port = ViewerPort::default();
    let viewer = port.attach();
    let queue = JobQueue::open(
        Jobs(library.clone()),
        Runner::new(
            crate::workflow_tests::IntoServices::into_services(library),
            port,
        ),
        false,
        Box::new(|_| {}),
    )
    .unwrap();
    let previous = queue.store().job("run-after-allow").unwrap().unwrap();
    assert_eq!(previous.state, State::Stopped);
    let anchor = previous.checkpoint.as_ref().unwrap().anchor.clone();
    let target = fixture.query("MATCH (:AGRSource {account_id: 'a', viewer_item: 'item-c'})-[:AGR_SOURCE_OF]->(m) RETURN m.id");
    let revision = fixture.query("MATCH (l:AGRLibrary) RETURN l.revision")[0][0]
        .as_u64()
        .unwrap();
    library
        .remove(&Remove {
            command_id: "remove-stopped-anchor".into(),
            library_id: library.library_id.clone(),
            media_id: target[0][0].as_str().unwrap().into(),
            revision,
        })
        .unwrap();
    let resumed = queue.resume(&previous.id, previous.generation).unwrap();
    assert!(resumed.checkpoint.as_ref().unwrap().occurrence.is_none());
    assert_eq!(resumed.checkpoint.as_ref().unwrap().anchor, anchor);

    let item = VerifiedItem {
        account_id: "a".into(),
        item_id: "fixture-start".into(),
        kind: Some(Kind::Photo),
        document: 2,
        route: 4,
    };
    let suppressed = VerifiedItem {
        item_id: anchor.clone(),
        route: 3,
        ..item.clone()
    };
    std::thread::scope(|scope| {
        let running = scope.spawn(|| queue.run_next());
        let expected = [
            "open",
            "next-from-removed",
            "read",
            "image",
            "verify",
            "next",
        ];
        for kind in expected {
            let call = viewer.recv_timeout(Duration::from_secs(5)).unwrap();
            assert_eq!(call.claim.job_id, previous.id);
            let (actual, reply) = match &call.operation {
                Operation::Open {
                    account,
                    item: start,
                } => {
                    assert_eq!((account.as_str(), start.as_str()), ("a", anchor.as_str()));
                    ("open", Reply::Item(suppressed.clone()))
                }
                Operation::Next(expected) if expected == &suppressed => {
                    ("next-from-removed", Reply::Next(Next::Item(item.clone())))
                }
                Operation::Read(expected) => {
                    assert_eq!(expected, &item);
                    ("read", Reply::Details(Some(Details::default())))
                }
                Operation::Current { .. } | Operation::Download(_) => {
                    panic!("unexpected foreground request in the legacy fixture")
                }
                Operation::Fetch(expected) => {
                    assert_eq!(expected, &item);
                    ("image", Reply::Image(None))
                }
                Operation::Verify(expected) => {
                    assert_eq!(expected, &item);
                    ("verify", Reply::Item(item.clone()))
                }
                Operation::Next(expected) => {
                    assert_eq!(expected, &item);
                    ("next", Reply::Next(Next::End(item.clone())))
                }
            };
            assert_eq!(actual, kind);
            call.finish(Ok(reply));
        }
        assert_eq!(running.join().unwrap(), Ok(true));
    });
    let done = queue.store().job(&previous.id).unwrap().unwrap();
    assert_eq!(done.state, State::Done);
    assert_eq!(done.checkpoint.unwrap().step, 2);
    assert_eq!(fixture.query("MATCH (:AGRSource {account_id: 'a', viewer_item: 'fixture-start'})-[:AGR_SOURCE_OF]->(m) RETURN count(m)"), [[json!(1)]]);
    assert_eq!(fixture.query("MATCH (:AGRSource {account_id: 'a', viewer_item: 'fixture-start'})<-[:AGR_NEXT]-() RETURN count(*)"), [[json!(0)]]);
    let issues = library.viewer_issues(&previous.id, true, None, 48).unwrap();
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].code, "image_unavailable");
}
