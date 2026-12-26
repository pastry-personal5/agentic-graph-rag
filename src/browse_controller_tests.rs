use super::*;
use crate::browse_worker::{TransferAction, TransferData};
use agr_domain::{
    browse::{CursorOrder, ViewerRow},
    themes,
};
use cxx_qt::casting::Downcast;
use cxx_qt_lib::{QByteArray, QCoreApplication, QQmlApplicationEngine, QUrl};
use std::{
    ptr::{self, NonNull},
    sync::{
        Arc,
        atomic::{AtomicPtr, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

fn row(id: &str, instant: i64) -> Row {
    Row {
        viewer: None,
        position: Position {
            instant_ms: Some(instant),
            id: id.into(),
        },
        accounts: vec![AccountOption {
            id: "account".into(),
            address: "fixture@example.invalid".into(),
            imported: true,
            historical: false,
        }],
        title: None,
        filename: format!("{id}.jpg"),
        kind: "photo".into(),
        local_time: None,
        thumbnail: None,
        historical: false,
    }
}

fn page(rows: Vec<Row>) -> Page {
    Page {
        rows,
        earlier: None,
        later: None,
    }
}

fn reload(rows: Vec<Row>, current: Located<Position>) -> Data {
    Data::Reloaded {
        page: page(rows),
        current,
        accounts: vec![],
        range: SelectionBase::Explicit,
    }
}

fn removed_row(group: &str, removed_ms: u64) -> removal::Removed {
    removal::Removed {
        position: removal::Position {
            removed_ms,
            group_id: group.into(),
        },
        accounts: vec![removal::Account {
            address: "fixture@example.invalid".into(),
            takeout: true,
            viewer: false,
        }],
    }
}

fn detail(row: Row) -> Data {
    Data::Details(Box::new(Located::Found(Details {
        row,
        account_values: vec![],
        capture_origin: None,
        owner_capture: None,
        owner_title: false,
        owner_description: false,
        owner_place: false,
        capture_source: None,
        description: None,
        description_revision: None,
        caption: None,
        location: None,
        location_from_viewer: false,
        capture_place: None,
        capture_place_attribution: None,
        format: None,
        dimensions: None,
        duration_ms: None,
        poster_ms: None,
        findings: vec![],
        transfers: vec![],
        returns: 0,
    })))
}

pub(crate) fn verify_queued_delivery(app: &QCoreApplication) {
    let mut engine = QQmlApplicationEngine::new();
    let created = Arc::new(AtomicPtr::new(ptr::null_mut()));
    let capture = Arc::clone(&created);
    let _connection = engine.pin_mut().on_object_created(move |_, object, _| {
        capture.store(object, Ordering::Relaxed);
    });
    engine.pin_mut().load_data(
        &QByteArray::from("import AgenticGraphRag\nBrowseController {}"),
        &QUrl::default(),
    );
    let mut object = NonNull::new(created.load(Ordering::Relaxed)).expect("Browse controller");
    let mut with_controller = |run: &mut dyn FnMut(Pin<&mut ffi::BrowseController>)| {
        // The engine owns the controller. These borrows stay on its Qt thread
        // and end before delivering a queued signal.
        let object = unsafe { Pin::new_unchecked(object.as_mut()) };
        run(object.downcast_pin().expect("BrowseController"));
    };
    let (sender, requests) = mpsc::channel();
    browse_worker::fixture_sender(Some(sender));
    let deliver_result = |request: Request, result: Result<Reply, Failure>| {
        let Request {
            id,
            receiver,
            action,
            ..
        } = request;
        thread::spawn(move || {
            receiver
                .queue(move |controller| controller.complete(id, action, result))
                .unwrap();
        })
        .join()
        .unwrap();
        app.process_events();
    };
    let deliver = |request: Request, data| {
        deliver_result(
            request,
            Ok(Reply {
                root: PathBuf::new(),
                baseline: 4,
                started: 4,
                observed: 4,
                data,
            }),
        );
    };
    // Answer date tree loads, which take the one request slot, with no dates.
    let receive = || loop {
        let request = requests.recv_timeout(Duration::from_secs(2)).unwrap();
        if !matches!(request.action, Action::DateTree(_)) {
            break request;
        }
        deliver(request, Data::DateTree(vec![]));
    };
    // Nothing but date tree loads is waiting.
    let idle = || {
        while let Ok(request) = requests.try_recv() {
            if !matches!(request.action, Action::DateTree(_)) {
                return false;
            }
            deliver(request, Data::DateTree(vec![]));
        }
        true
    };

    with_controller(&mut |mut controller| {
        controller.as_mut().bind(&QString::from("first"));
        controller.bind(&QString::from("replacement"));
    });
    let old = receive();
    assert_eq!(old.library, "first");
    assert!(idle());
    deliver(old, reload(vec![row("stale", 0)], Located::Missing));
    with_controller(&mut |controller| assert!(controller.rows.is_empty()));
    let request = receive();
    assert_eq!(request.library, "replacement");
    deliver(
        request,
        reload(vec![row("a", 2), row("b", 1)], Located::Missing),
    );
    let count = receive();
    with_controller(&mut |controller| controller.select(&QString::from("a"), false, false));
    deliver(count, Data::Count(99));
    let first = receive();
    assert!(matches!(&first.action, Action::Details(id) if id == "a"));
    with_controller(&mut |mut controller| {
        let a = QString::from("a");
        let b = QString::from("b");
        for _ in 0..100 {
            controller.as_mut().select(&a, false, false);
            controller.as_mut().select(&b, false, false);
        }
        let waiting = controller.pending.iter().enumerate();
        let waiting =
            waiting.filter(|(lane, action)| *lane != Lane::Tree as usize && action.is_some());
        assert_eq!(waiting.count(), 2);
    });
    assert!(idle());
    deliver(first, detail(row("a", 2)));
    with_controller(&mut |controller| {
        assert!(controller.details.is_none());
        assert!(controller.count.is_none());
    });
    deliver(receive(), detail(row("b", 1)));
    let count = receive();
    with_controller(&mut |mut controller| {
        assert_eq!(controller.details.as_ref().unwrap().row.position.id, "b");
        controller.as_mut().bind(&QString::from(""));
        controller.bind(&QString::from("replacement"));
    });
    let old_session = count.session;
    deliver(count, Data::Count(99));
    let request = receive();
    assert_ne!(request.session, old_session);
    assert!(matches!(&request.action, Action::Reload { current: Some(id), .. } if id == "b"));
    let b = row("b", 1);
    deliver(
        request,
        reload(vec![b.clone()], Located::Found(b.position.clone())),
    );
    deliver(receive(), detail(b));
    deliver(receive(), Data::Count(1));
    with_controller(&mut |controller| {
        assert_eq!(controller.details.as_ref().unwrap().row.position.id, "b");
        assert_eq!(controller.count, Some(1));
        assert_eq!(controller.count_revision, Some(4));
        controller.reveal(&QString::from("outside"), &QString::from(""));
    });
    deliver(
        receive(),
        Data::Revealed {
            found: Located::OutsideAccount,
            accounts: vec![],
        },
    );
    deliver(receive(), Data::Count(0));
    with_controller(&mut |mut controller| {
        assert!(controller.details.is_none());
        assert!(controller.current.is_none());
        assert_eq!(controller.notice, "outside");
        controller.as_mut().rust_mut().date_nodes = vec![DateNode {
            account: Some("account".into()),
            year: Some(2025),
            month: None,
            day: None,
            unknown: false,
        }];
        controller.reveal(&QString::from("far"), &QString::from("far-account"));
    });
    let request = receive();
    assert!(
        matches!(&request.action, Action::Reveal { id, account: Some(account) }
        if id == "far" && account == "far-account")
    );
    assert!(request.filter.is_none());
    let mut far = row("far", -1);
    far.accounts.push(far.accounts[0].clone());
    far.accounts[0].id = "far-account".into();
    far.accounts[0].address = "other@example.invalid".into();
    deliver(
        request,
        Data::Revealed {
            found: Located::Found(page(vec![far.clone()])),
            accounts: far.accounts.clone(),
        },
    );
    deliver(receive(), detail(far.clone()));
    deliver(receive(), Data::Count(1));
    with_controller(&mut |controller| {
        assert_eq!(controller.scroll_id, "far");
        assert_eq!(controller.reveal_epoch, 1);
        assert_eq!(controller.scope.as_deref(), Some("far-account"));
        assert!(controller.date_nodes.is_empty());
        assert_eq!(controller.details.as_ref().unwrap().row.position.id, "far");
    });

    with_controller(&mut |controller| controller.set_order(&QString::from("viewer")));
    let mut request = receive();
    for (scope, occurrence) in [("far-account", "first"), ("account", "second")] {
        assert_eq!(request.scope.as_deref(), Some(scope));
        assert!(
            matches!(&request.action, Action::ViewerReload { media: Some(id), .. } if id == "far")
        );
        let position = ViewerPosition::Isolated(occurrence.into());
        let mut viewer_row = far.clone();
        viewer_row.position.id = position.row_id();
        viewer_row.viewer = Some(ViewerRow {
            media_id: "far".into(),
            position,
            gap: None,
        });
        deliver(
            request,
            Data::Reloaded {
                page: page(vec![viewer_row.clone()]),
                current: Located::Found(viewer_row.position.clone()),
                accounts: far.accounts.clone(),
                range: SelectionBase::Explicit,
            },
        );
        let details = receive();
        assert!(matches!(&details.action, Action::Details(id) if id == "far"));
        deliver(details, detail(far.clone()));
        deliver(receive(), Data::Count(1));
        with_controller(&mut |controller| {
            assert_eq!(controller.focus.as_ref(), Some(&viewer_row.position));
            assert_eq!(
                controller.selection,
                Selection::single(&viewer_row.position.id)
            );
        });
        with_controller(&mut |controller| {
            if scope == "far-account" {
                controller.set_account(&QString::from("account"));
            } else {
                controller.set_order(&QString::from("capture"));
            }
        });
        request = receive();
    }
    assert!(matches!(&request.action, Action::Reload { current: Some(id), .. } if id == "far"));
    deliver(
        request,
        reload(vec![far.clone()], Located::Found(far.position.clone())),
    );
    deliver(receive(), detail(far.clone()));
    deliver(receive(), Data::Count(1));
    with_controller(&mut |controller| {
        assert_eq!(controller.focus.as_ref(), Some(&far.position));
        assert_eq!(controller.selection, Selection::single("far"));
    });

    // The visibility switch reads everything again and keeps the item.
    for shown in [true, false] {
        with_controller(&mut |mut controller| {
            // Removal must never act on a selection made with the other setting.
            controller.as_mut().rust_mut().selection.base = SelectionBase::All;
            controller.as_mut().set_historical(shown);
            assert_ne!(controller.selection.base, SelectionBase::All);
        });
        let request = receive();
        assert_eq!(request.historical, shown);
        assert!(matches!(&request.action, Action::Reload { current: Some(id), .. } if id == "far"));
        deliver(
            request,
            reload(vec![far.clone()], Located::Found(far.position.clone())),
        );
        deliver(receive(), detail(far.clone()));
        deliver(receive(), Data::Count(1));
    }
    // A link opens a record that the list leaves out.
    with_controller(&mut |controller| {
        controller.reveal(&QString::from("old"), &QString::from(""));
    });
    deliver(
        receive(),
        Data::Revealed {
            found: Located::Hidden,
            accounts: far.accounts.clone(),
        },
    );
    let details = receive();
    assert!(matches!(&details.action, Action::Details(id) if id == "old"));
    deliver(details, detail(row("old", 0)));
    deliver(receive(), Data::Count(0));
    with_controller(&mut |controller| {
        assert_eq!(controller.notice, "hidden");
        assert_eq!(controller.details.as_ref().unwrap().row.position.id, "old");
    });
    // The offer to show them reveals the item before the reload can finish.
    with_controller(&mut |mut controller| {
        controller.as_mut().set_historical(true);
        controller.reveal(&QString::from("far"), &QString::from(""));
    });
    deliver(receive(), reload(vec![far.clone()], Located::Missing));
    deliver(
        receive(),
        Data::Revealed {
            found: Located::Found(page(vec![far.clone()])),
            accounts: far.accounts.clone(),
        },
    );
    with_controller(&mut |controller| {
        assert_eq!(
            controller.tree_revision,
            Some(4),
            "the date tree is counted again"
        );
    });
    deliver(receive(), detail(far.clone()));
    deliver(receive(), Data::Count(1));

    // A review that changed its accounts drops the earlier list's reply.
    let opened = || {
        Data::Transfer(TransferData::Opened {
            job: Some(agr_library::transfers::Job {
                id: "job".into(),
                account: "account".into(),
                fingerprint: None,
                others: 1,
                since_ms: None,
            }),
            accounts: far.accounts.clone(),
            items: vec!["far".into()],
            next: None,
        })
    };
    let review = |controller: &ffi::BrowseController| -> serde_json::Value {
        serde_json::from_str(&controller.transfers().to_string()).unwrap()
    };
    with_controller(&mut |controller| controller.open_transfers(&QString::from("job")));
    let first = receive();
    with_controller(&mut |controller| {
        controller.set_transfer_view(&QString::from("far-account"), false);
    });
    deliver(first, opened());
    with_controller(&mut |controller| assert_eq!(review(&controller)["status"], "loading"));
    let second = receive();
    assert!(matches!(&second.action, Action::Transfer(_, TransferAction::Open(id)) if id == "job"));
    deliver(second, opened());
    let scan = receive();
    assert!(
        matches!(&scan.action, Action::Transfer(_, TransferAction::Scan { account, view, .. })
        if account == "account" && !view.incoming && view.other.as_deref() == Some("far-account"))
    );
    // Browsing goes ahead of the next step, and a failed step can be repeated.
    with_controller(&mut |controller| controller.poll());
    deliver_result(scan, Err(Failure::Query));
    with_controller(&mut |mut controller| {
        assert_eq!(review(&controller)["status"], "error");
        controller.as_mut().retry_transfers();
    });
    let poll = receive();
    assert!(matches!(&poll.action, Action::Poll(_)));
    deliver(poll, Data::Polled(None));
    let scan = receive();
    assert!(matches!(
        &scan.action,
        Action::Transfer(_, TransferAction::Scan { .. })
    ));
    deliver(scan, Data::Transfer(TransferData::Scanned(vec![])));
    with_controller(&mut |controller| {
        let state = review(&controller);
        assert_eq!(
            (&state["counted"], &state["total"]),
            (&json!(true), &json!(0))
        );
        assert_eq!(state["accounts"][0]["address"], "other@example.invalid");
    });
    assert!(idle());

    // A confirmation captured before the latest library bind is stale even
    // though the media, revision and selection still match the current view.
    with_controller(&mut |controller| {
        controller.request_removal(
            &QString::from("far"),
            &QString::from("4"),
            &QString::from("3"),
        );
    });
    let refresh = receive();
    assert!(matches!(refresh.action, Action::Reload { .. }));
    deliver(
        refresh,
        reload(vec![far.clone()], Located::Found(far.position.clone())),
    );
    deliver(receive(), detail(far.clone()));
    deliver(receive(), Data::Count(1));

    with_controller(&mut |controller| {
        controller.preview_viewer_item(&QString::from("far-account"), &QString::from("slide"));
    });
    deliver(receive(), Data::ViewerPreview(Some(row("far", -1))));
    with_controller(&mut |controller| {
        assert!(controller.viewer_preview.is_some());
        controller.request_removal(
            &QString::from("far"),
            &QString::from("4"),
            &QString::from("4"),
        );
    });
    let request = receive();
    assert!(matches!(request.action, Action::Removal(_)));
    // While the command is pending, a duplicate submission cannot enqueue
    // another removal.
    with_controller(&mut |controller| {
        controller.request_removal(
            &QString::from("far"),
            &QString::from("4"),
            &QString::from("4"),
        );
    });
    assert!(idle());
    deliver(
        request,
        Data::Removal(Ok(RemovalData::Erased { id: "far".into() })),
    );
    with_controller(&mut |controller| {
        assert!(controller.viewer_preview.is_none());
        assert!(controller.details.is_none());
        assert!(controller.rows.is_empty());
    });
    // The erasure settles with a reload of the surviving window.
    let refresh = receive();
    assert!(matches!(refresh.action, Action::Reload { .. }));
    deliver(refresh, reload(vec![], Located::Missing));
    deliver(receive(), Data::Count(0));
    // A removed item cannot be confirmed again: the captured target no
    // longer matches the open details.
    with_controller(&mut |controller| {
        controller.request_removal(
            &QString::from("far"),
            &QString::from("4"),
            &QString::from("4"),
        );
    });
    let refresh = receive();
    assert!(matches!(refresh.action, Action::Reload { .. }));
    deliver(refresh, reload(vec![], Located::Missing));
    deliver(receive(), Data::Count(0));
    with_controller(&mut |controller| {
        assert_eq!(controller.removal_notice, "stale");
        assert!(controller.rows.is_empty());
    });

    // Removed items page by removal time and group ID, and append on demand.
    with_controller(&mut |controller| controller.load_removed(false));
    let request = receive();
    assert!(matches!(
        &request.action,
        Action::Removal(RemovalAction::List(None))
    ));
    let first: Vec<_> = (0..=(REMOVED_PAGE as u64))
        .map(|index| removed_row(&format!("group-{index}"), index))
        .collect();
    deliver(
        request,
        Data::Removal(Ok(RemovalData::Listed {
            rows: first,
            append: false,
        })),
    );
    with_controller(&mut |controller| {
        assert_eq!(controller.removed.len(), REMOVED_PAGE);
        assert!(controller.removed_more);
        controller.load_removed(true);
    });
    let request = receive();
    assert!(matches!(
        &request.action,
        Action::Removal(RemovalAction::List(Some(_)))
    ));
    deliver(
        request,
        Data::Removal(Ok(RemovalData::Listed {
            rows: vec![removed_row("group-tail", 0)],
            append: true,
        })),
    );
    with_controller(&mut |controller| {
        assert_eq!(controller.removed.len(), REMOVED_PAGE + 1);
        assert!(!controller.removed_more);
        assert_eq!(
            controller.removed.last().unwrap().position.group_id,
            "group-tail"
        );
    });
    // The live search instance drops superseded rows and uses the matched
    // canonical ID to restore the selected preview after invalidating a page.
    use agr_domain::search::live::{Cursor as SearchCursor, Page as SearchPage, Query, Rank};
    let submit = |controller: Pin<&mut ffi::BrowseController>, value: &str| {
        controller.submit_search(&QString::from(value));
    };
    let searched = |rows: Vec<Row>, next| {
        Data::Searched(Some(SearchPage {
            accounts: row("example", 0).accounts,
            rows,
            next,
            revision: 4,
        }))
    };
    with_controller(&mut |controller| controller.bind_search(&QString::from("search-library")));
    deliver(receive(), searched(vec![], None));
    with_controller(&mut |controller| submit(controller, "old"));
    let old = receive();
    with_controller(&mut |controller| submit(controller, "tea"));
    deliver(old, searched(vec![row("superseded", 1)], None));
    let first = receive();
    assert!(
        matches!(&first.action, Action::Search { query, cursor: None } if query == &Query::parse("tea").unwrap())
    );
    let cursor = SearchCursor {
        query: Query::parse("tea").unwrap(),
        account: None,
        library: first.library.clone(),
        epoch: first.session,
        revision: 4,
        after: Rank {
            title: 1,
            description: 0,
            capture_ms: Some(10),
            id: "kept".into(),
        },
    };
    deliver(first, searched(vec![row("kept", 10)], Some(cursor)));
    with_controller(&mut |controller| {
        assert_eq!(controller.rows.len(), 1);
        controller.select(&QString::from("kept"), false, false);
    });
    deliver(receive(), detail(row("kept", 10)));
    with_controller(&mut |controller| controller.load_more(true));
    let more = receive();
    assert!(matches!(
        more.action,
        Action::Search {
            cursor: Some(_),
            ..
        }
    ));
    // A continuation failure survives an unrelated detail failure and poll.
    deliver_result(more, Err(Failure::Protocol));
    with_controller(&mut |controller| controller.select(&QString::from("kept"), true, false));
    with_controller(&mut |controller| controller.select(&QString::from("kept"), false, false));
    deliver_result(receive(), Err(Failure::Protocol));
    with_controller(&mut |controller| controller.poll());
    deliver_result(receive(), Err(Failure::Protocol));
    with_controller(&mut |controller| controller.poll());
    deliver(receive(), Data::Polled(None));
    with_controller(&mut |controller| {
        let state = controller.search_view().unwrap();
        assert_eq!(state["status"], "failed");
        assert_eq!(state["detailFailed"], true);
        assert_eq!(controller.rows.len(), 1);
        controller.retry_search(true);
    });
    let detail_retry = receive();
    assert!(matches!(&detail_retry.action, Action::Details(id) if id == "kept"));
    deliver(detail_retry, detail(row("kept", 10)));
    with_controller(&mut |controller| controller.retry_search(false));
    let more = receive();
    assert!(matches!(
        &more.action,
        Action::Search {
            cursor: Some(_),
            ..
        }
    ));
    deliver(more, Data::Searched(None));
    let restarted = receive();
    assert!(matches!(
        restarted.action,
        Action::Search { cursor: None, .. }
    ));
    deliver(
        restarted,
        searched(vec![row("new", 11), row("kept", 10)], None),
    );
    let restored = receive();
    assert!(matches!(&restored.action, Action::Details(id) if id == "kept"));
    deliver(restored, detail(row("kept", 10)));
    with_controller(&mut |controller| {
        assert_eq!(controller.count, Some(1));
        assert_eq!(controller.current_media.as_deref(), Some("kept"));
    });
    // A newer detail revision must refresh the result set before displaying it.
    with_controller(&mut |controller| controller.select(&QString::from("new"), true, false));
    deliver_result(
        receive(),
        Ok(Reply {
            root: PathBuf::new(),
            baseline: 5,
            started: 5,
            observed: 5,
            data: detail(row("new", 11)),
        }),
    );
    let refreshed = receive();
    assert!(matches!(
        &refreshed.action,
        Action::Search { cursor: None, .. }
    ));
    with_controller(&mut |controller| {
        assert!(controller.rows.is_empty());
        assert!(controller.details.is_none());
    });
    let at_new_revision = |request, data| {
        deliver_result(
            request,
            Ok(Reply {
                root: PathBuf::new(),
                baseline: 5,
                started: 5,
                observed: 5,
                data,
            }),
        );
    };
    // The removed current item must not strand the surviving selection.
    at_new_revision(
        refreshed,
        Data::Searched(Some(SearchPage {
            rows: vec![row("kept", 10)],
            accounts: row("kept", 10).accounts,
            next: None,
            revision: 5,
        })),
    );
    let surviving = receive();
    assert!(matches!(&surviving.action, Action::Details(id) if id == "kept"));
    at_new_revision(surviving, detail(row("kept", 10)));
    with_controller(&mut |mut controller| {
        assert_eq!(controller.count, Some(1));
        assert_eq!(controller.current_media.as_deref(), Some("kept"));
        controller
            .as_mut()
            .find_similar(&QString::from("source"), &QString::from(""));
    });
    let similar_page = |result| {
        Data::Similar(Box::new(browse_worker::SimilarityReply {
            result,
            anchor: None,
            next: None,
            coverage: None,
            approximate: false,
            capped: false,
            unavailable: None,
        }))
    };
    let first = receive();
    assert!(
        matches!(&first.action, Action::Similar { anchor, cursor: None } if anchor == "source")
    );
    at_new_revision(first, similar_page(None));
    with_controller(&mut |controller| {
        assert_eq!(
            controller.search_view().unwrap()["status"],
            "refreshPending"
        );
        assert!(controller.rows.is_empty());
        assert!(controller.details.is_none());
    });
    assert!(idle(), "a raced first page must wait for the next poll");
    with_controller(&mut |controller| controller.poll());
    let retry = receive();
    assert!(
        matches!(&retry.action, Action::Similar { anchor, cursor: None } if anchor == "source")
    );
    at_new_revision(
        retry,
        similar_page(Some(SearchPage {
            rows: vec![row("match", 12)],
            accounts: row("match", 12).accounts,
            next: None,
            revision: 5,
        })),
    );
    with_controller(&mut |controller| {
        assert_eq!(controller.search_view().unwrap()["status"], "ready");
        assert_eq!(controller.rows[0].position.id, "match");
        controller.refresh_status(true);
    });
    let raced = receive();
    assert!(matches!(raced.action, Action::Status(None)));
    deliver_result(
        raced,
        Ok(Reply {
            root: PathBuf::new(),
            baseline: 5,
            started: 5,
            observed: 6,
            data: Data::Status(Some(agr_domain::status::Snapshot::default())),
        }),
    );
    with_controller(&mut |mut controller| {
        assert!(controller.status_snapshot.is_none());
        assert!(controller.status_failed);
        controller.as_mut().refresh_status(false);
        controller.refresh_status(false);
    });
    let current = receive();
    assert!(matches!(current.action, Action::Status(None)));
    deliver_result(
        current,
        Ok(Reply {
            root: PathBuf::new(),
            baseline: 6,
            started: 6,
            observed: 6,
            data: Data::Status(Some(agr_domain::status::Snapshot::default())),
        }),
    );
    let status = |controller: &ffi::BrowseController| -> serde_json::Value {
        serde_json::from_str(&controller.status_coverage().to_string()).unwrap()
    };
    with_controller(&mut |controller| {
        assert_eq!(controller.status_revision, Some(6));
        assert!(controller.status_snapshot.is_some());
        assert_eq!(status(&controller)["actionable"], true);
        controller.poll();
    });
    let foreign = receive();
    assert!(matches!(foreign.action, Action::Poll(_)));
    with_controller(&mut |controller| controller.refresh_status(false));
    deliver_result(foreign, Err(Failure::WrongLibrary));
    let queued = receive();
    assert!(matches!(queued.action, Action::Status(Some(6))));
    with_controller(&mut |controller| {
        let coverage = status(&controller);
        assert_eq!(coverage["actionable"], false);
        assert_eq!(coverage["updated"], 0);
        assert!(coverage["snapshot"].is_null());
    });
    let at_status_revision = |request, data| {
        deliver_result(
            request,
            Ok(Reply {
                root: PathBuf::new(),
                baseline: 6,
                started: 6,
                observed: 6,
                data,
            }),
        );
    };
    at_status_revision(queued, Data::Status(None));
    with_controller(&mut |controller| {
        assert_eq!(status(&controller)["state"], "unavailable");
        controller.refresh_status(false);
    });
    let replacement = receive();
    assert!(matches!(replacement.action, Action::Status(None)));
    at_status_revision(
        replacement,
        Data::Status(Some(agr_domain::status::Snapshot::default())),
    );
    with_controller(&mut |controller| {
        assert_eq!(status(&controller)["actionable"], true);
        controller.refresh_status(true);
    });
    let failed = receive();
    deliver_result(failed, Err(Failure::Unavailable));
    with_controller(&mut |controller| {
        let coverage = status(&controller);
        assert_eq!(coverage["state"], "stale");
        assert_eq!(coverage["actionable"], false);
        assert!(!coverage["snapshot"].is_null());
        controller.refresh_status(false);
    });
    let retry = receive();
    with_controller(&mut |controller| {
        let coverage = status(&controller);
        assert_eq!(coverage["state"], "refreshing");
        assert_eq!(coverage["actionable"], false);
    });
    at_new_revision(
        retry,
        Data::Status(Some(agr_domain::status::Snapshot::default())),
    );
    with_controller(&mut |controller| {
        assert_eq!(controller.status_revision, Some(6));
        assert!(controller.status_failed);
        controller.refresh_status(false);
    });
    let old_status = receive();
    assert!(matches!(old_status.action, Action::Status(None)));
    with_controller(&mut |controller| controller.bind_search(&QString::from("")));
    at_new_revision(
        old_status,
        Data::Status(Some(agr_domain::status::Snapshot::default())),
    );
    with_controller(&mut |controller| assert!(controller.status_snapshot.is_none()));
    with_controller(&mut |controller| {
        assert!(controller.accounts.is_empty());
        assert!(controller.rows.is_empty());
        assert!(controller.current_media.is_none());
        assert_eq!(controller.search_view().unwrap()["status"], "unavailable");
    });
    verify_themes(&mut with_controller, &receive, &idle, &deliver_result);
    browse_worker::fixture_sender(None);
}

/// A theme list at a revision, with these names and counts.
type ListOf<'a> = dyn Fn(u64, &[(&str, u64)]) -> Arc<themes::List> + 'a;

/// Concepts in the list, from the read in `request`. Returns the next read.
fn verify_concepts(
    with_controller: &mut dyn FnMut(Use),
    receive: &dyn Fn() -> Request,
    deliver: &dyn Fn(Request, u64, Data),
    list: &ListOf,
    request: Request,
) -> Request {
    let nested = |revision, oak: bool| {
        let named = [("Plants", 9), ("Trees", 5), ("oak", 4), ("sky", 3)];
        let mut nested = Arc::into_inner(list(revision, &named)).unwrap();
        for theme in &mut nested.themes {
            let (key, parent) = match &*theme.name {
                "Plants" => ("concept:plant", None),
                "Trees" => ("concept:tree", Some("concept:plant")),
                "oak" => ("oak", Some("concept:tree")),
                _ => continue,
            };
            theme.key = key.into();
            theme.parent = parent.map(str::to_owned);
            theme.concept = key != "oak";
            if key == "concept:tree" {
                theme.joined = vec![themes::Theme {
                    key: "나무".into(),
                    name: "나무".into(),
                    labels: vec!["나무".into()],
                    concept: false,
                    ..theme.clone()
                }];
            }
        }
        if !oak {
            nested
                .themes
                .retain(|theme| ["Plants", "sky"].contains(&&*theme.name));
        }
        Data::Themes(Some(Arc::new(nested)))
    };
    let panel =
        |controller: &ffi::BrowseController| controller.search_view().unwrap()["themes"].take();
    let rows = |controller: &ffi::BrowseController| {
        let rows = panel(controller)["rows"].take();
        let rows = rows.as_array().unwrap().iter().map(|row| {
            let text = |key: &str| row[key].as_str().unwrap().to_owned();
            format!("{}{}{}", row["depth"], text("name"), text("disclosure"))
        });
        rows.collect::<Vec<_>>().join(" ")
    };
    let empty = || {
        Data::ThemeItems(Some(themes::Page {
            rows: vec![],
            next: None,
            total: 0,
        }))
    };
    deliver(request, 4, nested(4, true));
    with_controller(&mut |mut controller| {
        assert_eq!(rows(&controller), "0Plantsclosed 0sky");
        controller
            .as_mut()
            .toggle_concept(&QString::from("concept:plant"));
        controller
            .as_mut()
            .toggle_concept(&QString::from("concept:tree"));
        assert_eq!(rows(&controller), "0Plantsopen 1Treesopen 2oak 0sky");
        assert!(
            panel(&controller)["key"].is_null(),
            "opening selects nothing"
        );
        controller.as_mut().set_themes_flat(true);
        assert_eq!(rows(&controller), "0Plants 0Trees 0oak 0sky");
        assert_eq!(panel(&controller)["flat"], true);
        controller.as_mut().set_themes_flat(false);
        controller
            .as_mut()
            .choose_theme(&QString::from("concept:tree"));
        assert_eq!(panel(&controller)["concept"], true);
        controller
            .as_mut()
            .place_theme(&QString::from("concept:tree"), &QString::from("bird"));
        assert_eq!(
            panel(&controller)["placing"],
            "",
            "a concept has no concept to change"
        );
        assert_eq!(panel(&controller)["names"][0]["key"], "나무");
        controller.place_theme(&QString::from("나무"), &QString::from("bird"));
    });
    deliver(receive(), 4, empty());
    // A name that joined the concept moves without the concept's other labels.
    let request = receive();
    assert!(matches!(&request.action, Action::PlaceLabels { labels, .. } if labels == &["나무"]));
    deliver(request, 4, Data::Placed(false));
    with_controller(&mut |controller| controller.choose_theme(&QString::from("oak")));
    deliver(receive(), 4, empty());

    // A change that fails keeps the theme, and can be tried again.
    with_controller(&mut |controller| {
        controller.place_theme(&QString::from("oak"), &QString::from("flower"));
    });
    let request = receive();
    assert!(
        matches!(&request.action, Action::PlaceLabels { labels, concept }
        if labels == &["oak"] && concept.as_deref() == Some("flower"))
    );
    deliver(request, 4, Data::Placed(false));
    with_controller(&mut |mut controller| {
        assert_eq!(panel(&controller)["placing"], "failed");
        assert_eq!(panel(&controller)["key"], "oak");
        controller
            .as_mut()
            .place_theme(&QString::from("oak"), &QString::from(""));
        assert_eq!(panel(&controller)["placing"], "saving");
    });
    let request = receive();
    assert!(matches!(
        &request.action,
        Action::PlaceLabels { concept: None, .. }
    ));
    deliver(request, 5, Data::Placed(true));
    // The list is read at once, and open concepts and the choice stay.
    deliver(receive(), 5, nested(5, true));
    deliver(receive(), 5, empty());
    with_controller(&mut |mut controller| {
        assert_eq!(panel(&controller)["placing"], "saved");
        assert_eq!(panel(&controller)["key"], "oak");
        assert_eq!(rows(&controller), "0Plantsopen 1Treesopen 2oak 0sky");
        controller
            .as_mut()
            .choose_theme(&QString::from("concept:tree"));
    });
    deliver(receive(), 5, empty());

    // A chosen concept can disappear.
    with_controller(&mut |mut controller| {
        controller.as_mut().rust_mut().hurry_themes();
        controller.poll();
    });
    deliver(receive(), 6, Data::Polled(None));
    deliver(receive(), 6, nested(6, false));
    with_controller(&mut |controller| {
        assert_eq!(controller.search_view().unwrap()["status"], "gone");
        assert_eq!(panel(&controller)["name"], "Trees");
        assert_eq!(rows(&controller), "0Plants 0sky");
        controller.set_theme_kind(&QString::from("thing"));
    });
    receive()
}

type Use<'a> = &'a mut dyn FnMut(Pin<&mut ffi::BrowseController>);

fn verify_themes(
    with_controller: &mut dyn FnMut(Use),
    receive: &dyn Fn() -> Request,
    idle: &dyn Fn() -> bool,
    deliver_result: &dyn Fn(Request, Result<Reply, Failure>),
) {
    let deliver = |request, revision, data| {
        deliver_result(
            request,
            Ok(Reply {
                root: PathBuf::new(),
                baseline: revision,
                started: revision,
                observed: revision,
                data,
            }),
        );
    };
    let list = |revision, themes: &[(&str, u64)]| {
        Arc::new(themes::List {
            request: themes::Request::default(),
            epoch: 0,
            revision,
            accounts: row("a", 1).accounts,
            total: 90,
            described: 80,
            waiting: 7,
            unplaced: 0,
            themes: themes
                .iter()
                .map(|(name, items)| themes::Theme {
                    key: name.to_lowercase(),
                    name: (*name).into(),
                    items: *items,
                    labels: vec![name.to_lowercase()],
                    parent: None,
                    placement: None,
                    concept: false,
                    joined: vec![],
                })
                .collect(),
        })
    };
    let items = |list: &Arc<themes::List>, rows: &[&str], more: bool| {
        let next = more.then(|| themes::Continuation {
            items: Arc::new(themes::Items {
                list: list.clone(),
                key: "garden".into(),
                ids: vec![],
            }),
            offset: rows.len(),
        });
        Data::ThemeItems(Some(themes::Page {
            rows: rows.iter().map(|id| row(id, 1)).collect(),
            next,
            total: rows.len(),
        }))
    };
    let ids = |controller: &ffi::BrowseController| -> Vec<String> {
        let rows = controller.rows.iter();
        rows.map(|row| row.position.id.clone()).collect()
    };
    let panel =
        |controller: &ffi::BrowseController| controller.search_view().unwrap()["themes"].take();
    let elapse = |mut controller: Pin<&mut ffi::BrowseController>| {
        controller
            .as_mut()
            .rust_mut()
            .themes_mut()
            .unwrap()
            .last_read = None;
        controller.poll();
    };

    // Nothing is read before the first poll of a visible view.
    with_controller(&mut |controller| controller.bind_themes(&QString::from("themes")));
    assert!(idle());
    with_controller(&mut |controller| {
        assert_eq!(panel(&controller)["status"], "loading");
        controller.poll();
    });
    deliver(receive(), 1, Data::Polled(None));
    let request = receive();
    assert!(matches!(request.action, Action::Themes(themes::Kind::All)));
    let first = list(1, &[("Garden", 3), ("Sea", 2)]);
    // A slow read still leaves ten seconds before the next one.
    with_controller(&mut |mut controller| {
        let mut state = controller.as_mut().rust_mut();
        let started = state.themes_mut().unwrap().last_read.as_mut().unwrap();
        *started -= Duration::from_secs(15);
    });
    deliver(request, 1, Data::Themes(Some(first.clone())));
    with_controller(&mut |mut controller| {
        assert_eq!(panel(&controller)["rows"][0]["name"], "Garden");
        assert_eq!(panel(&controller)["waiting"], 7);
        assert_eq!(controller.search_view().unwrap()["status"], "idle");
        controller.as_mut().filter_themes(&QString::from("lake"));
        assert_eq!(panel(&controller)["status"], "noMatch");
        controller.as_mut().filter_themes(&QString::from(""));
        // A theme chosen after another one supersedes its read.
        controller.as_mut().choose_theme(&QString::from("sea"));
        controller.choose_theme(&QString::from("garden"));
    });
    let sea = receive();
    assert!(matches!(&sea.action, Action::ThemeItems { key, .. } if key == "sea"));
    deliver(sea, 1, items(&first, &["wrong"], false));
    with_controller(&mut |controller| assert!(controller.rows.is_empty()));
    deliver(receive(), 1, items(&first, &["a", "b"], true));
    with_controller(&mut |controller| controller.load_more(true));
    let more = receive();
    assert!(matches!(&more.action, Action::MoreThemeItems(from) if from.offset == 2));
    deliver(more, 1, items(&first, &["c"], true));
    with_controller(&mut |mut controller| {
        assert_eq!(ids(&controller), ["a", "b", "c"]);
        controller
            .as_mut()
            .rust_mut()
            .rows
            .extend((0..80).map(|i| row(&format!("x{i}"), 0)));
        controller
            .as_mut()
            .select(&QString::from("b"), false, false);
        controller.select(&QString::from("c"), true, false);
    });

    // Details from a newer revision are shown, and the rows stay.
    let mut request = receive();
    while matches!(&request.action, Action::Details(id) if id != "c") {
        deliver(request, 1, detail(row("b", 1)));
        request = receive();
    }
    deliver(request, 2, detail(row("c", 1)));
    with_controller(&mut |mut controller| {
        assert_eq!(controller.details.as_ref().unwrap().row.position.id, "c");
        assert_eq!(controller.rows.len(), 83);
        assert_eq!(panel(&controller)["updating"], true);
        controller.as_mut().prepare_review();
        assert!(!controller.bulk_resolving, "the rows are behind");
        // The last list read ended less than ten seconds ago.
        controller.poll();
    });
    deliver(receive(), 2, Data::Polled(None));
    assert!(idle());

    // A failed read keeps the rows and waits for the next change.
    with_controller(&mut |controller| elapse(controller));
    deliver(receive(), 2, Data::Polled(None));
    let request = receive();
    assert!(matches!(request.action, Action::Themes(_)));
    deliver_result(request, Err(Failure::Unavailable));
    with_controller(&mut |controller| {
        assert_eq!(panel(&controller)["outOfDate"], true);
        assert_eq!(controller.rows.len(), 83);
        elapse(controller);
    });
    deliver(receive(), 2, Data::Polled(None));
    assert!(idle());
    with_controller(&mut |controller| controller.retry_search(false));

    // A refresh reads as many rows as were loaded and restores by ID.
    let second = list(2, &[("Sea", 9), ("Gardens", 4)]);
    let mut second = Arc::into_inner(second).unwrap();
    second.themes[1].key = "garden".into();
    let second = Arc::new(second);
    deliver(receive(), 2, Data::Themes(Some(second.clone())));
    let request = receive();
    assert!(
        matches!(&request.action, Action::ThemeItems { key, take: 83, list } if key == "garden" && list.revision == 2)
    );
    with_controller(&mut |controller| {
        assert_eq!(panel(&controller)["name"], "Gardens");
        assert_eq!(controller.rows.len(), 83);
    });
    // Its failed items are read again from the new list, not continued.
    deliver_result(request, Err(Failure::Unavailable));
    with_controller(&mut |controller| {
        assert_eq!(controller.search_view().unwrap()["status"], "failed");
        controller.retry_search(false);
    });
    let request = receive();
    assert!(matches!(
        request.action,
        Action::ThemeItems { take: 83, .. }
    ));
    // The current item left the theme. The other selected one takes over.
    deliver(request, 2, items(&second, &["new", "b", "a"], true));
    let request = receive();
    assert!(matches!(&request.action, Action::Details(id) if id == "b"));
    with_controller(&mut |controller| {
        assert_eq!(ids(&controller), ["new", "b", "a"]);
        assert_eq!(controller.current_media.as_deref(), Some("b"));
        assert_eq!(controller.count, Some(1));
        assert_eq!(panel(&controller)["updating"], false);
    });
    deliver(request, 2, detail(row("b", 1)));

    // Only the loaded items are selected, and Remove and Review resolve them the same way.
    with_controller(&mut |mut controller| {
        controller.as_mut().select_all();
        assert_eq!(controller.count, Some(3));
        controller.prepare_removal(false, &QString::from("Gardens"));
    });
    let request = receive();
    assert!(matches!(
        &request.action,
        Action::Resolve {
            selection,
            revision: Some(2),
            ..
        } if selection.base == Default::default()
            && selection.overrides == ["a", "b", "new"].map(|id| (id.to_owned(), true)).into()
    ));
    let ids = ["new", "b", "a"].map(String::from).to_vec();
    let resolved = Data::Resolved {
        ids,
        elsewhere: 0,
        returns: 0,
    };
    deliver(request, 2, resolved);
    with_controller(&mut |controller| {
        assert!(controller.bulk.is_some());
        controller.load_more(true);
    });

    // A continuation that the library outran keeps the rows, and the prepared
    // removal is refused.
    deliver(receive(), 3, Data::ThemeItems(None));
    with_controller(&mut |mut controller| {
        controller.as_mut().confirm_removal();
        assert_eq!(controller.removal_notice, "stale");
        assert_eq!(controller.rows.len(), 3);
        assert_eq!(panel(&controller)["updating"], true);
        let epoch = QString::from(controller.session.to_string().as_str());
        controller.request_removal(&QString::from("b"), &QString::from("2"), &epoch);
    });

    // Removing the open item opens the next one before any refresh.
    let erased = RemovalData::Erased { id: "b".into() };
    deliver(receive(), 3, Data::Removal(Ok(erased)));
    let request = receive();
    assert!(matches!(&request.action, Action::Details(id) if id == "a"));
    deliver(request, 3, detail(row("a", 1)));
    with_controller(&mut |controller| {
        assert_eq!(controller.rows.len(), 2);
        assert_eq!(controller.details.as_ref().unwrap().row.position.id, "a");
        elapse(controller);
    });

    // The chosen theme can lose its last items.
    deliver(receive(), 3, Data::Polled(None));
    deliver(receive(), 3, Data::Themes(Some(list(3, &[("Sea", 9)]))));
    assert!(idle());
    with_controller(&mut |controller| {
        assert_eq!(controller.search_view().unwrap()["status"], "gone");
        assert_eq!(panel(&controller)["name"], "Gardens");
        assert!(controller.rows.is_empty() && controller.details.is_none());
        controller.set_theme_kind(&QString::from("activity"));
    });

    // Another kind clears the list at once.
    let request = receive();
    assert!(matches!(
        request.action,
        Action::Themes(themes::Kind::Activities)
    ));
    let request = verify_concepts(with_controller, receive, &deliver, &list, request);
    with_controller(&mut |controller| {
        assert_eq!(panel(&controller)["status"], "loading");
        controller.bind_themes(&QString::from(""));
    });
    deliver(request, 3, Data::Themes(Some(first.clone())));
    with_controller(&mut |controller| {
        assert_eq!(panel(&controller)["status"], "unavailable");
        assert_eq!(panel(&controller)["kind"], "");
    });

    // Search for a theme names its account before Search has read any.
    with_controller(&mut |mut controller| {
        controller.as_mut().rust_mut().search = None;
        controller.as_mut().bind_search(&QString::from("search"));
    });
    drop(receive());
    with_controller(&mut |mut controller| {
        controller.as_mut().rust_mut().in_flight = None;
        controller.search_for(&QString::from("Garden"), &QString::from("account"));
    });
    let request = receive();
    assert_eq!(request.scope.as_deref(), Some("account"));
    assert!(matches!(&request.action, Action::Search { query, cursor: None } if !query.is_empty()));
}

#[test]
fn read_window_eviction_keeps_reverse_continuation_and_deduplicates_moved_ids() {
    let make_row = |index| row(&format!("row-{index}"), index);
    let cursor = Cursor {
        order: Default::default(),
        library_id: "fixture".into(),
        epoch: 1,
        account_id: None,
        direction: Direction::Earlier,
        position: make_row(50).position,
    };
    let mut state = BrowseControllerRust {
        rows: (50..50 + RETAINED_ROWS as i64)
            .rev()
            .map(make_row)
            .collect(),
        earlier: Some(cursor.clone()),
        viewport: Some((make_row(51).position, 7.0)),
        ..BrowseControllerRust::default()
    };
    let mut inserted: Vec<_> = (1..50).rev().map(make_row).collect();
    // A repaired date can put an already retained ID on a later page.
    inserted.push(row("row-52", 0));
    state.extend(page(inserted), &cursor);
    assert_eq!(state.rows.len(), RETAINED_ROWS);
    assert_eq!(
        state
            .rows
            .iter()
            .filter(|row| row.position.id == "row-52")
            .count(),
        1
    );
    assert_eq!(state.rows.last().unwrap().position.instant_ms, Some(0));
    assert!(state.earlier.is_none());
    let back = state.later.clone().unwrap();
    assert_eq!(back.position, state.rows[0].position);
    assert_eq!(back.direction, Direction::Later);
    state.extend(page((150..200).rev().map(make_row).collect()), &back);
    assert_eq!(state.rows.len(), RETAINED_ROWS);
    assert!(state.later.is_none());
    assert_eq!(
        state.earlier.as_ref().unwrap().position,
        state.rows.last().unwrap().position
    );
    assert_eq!(state.viewport, Some((make_row(51).position, 7.0)));

    let cursor = state.earlier.clone().unwrap();
    for _ in 0..100 {
        let earlier = state.earlier.clone().unwrap();
        let end = earlier.position.instant_ms.unwrap();
        let anchor = (earlier.position.clone(), 7.0);
        state.viewport = Some(anchor.clone());
        let mut next = page(
            ((end - PAGE_SIZE as i64)..end)
                .rev()
                .map(make_row)
                .collect(),
        );
        next.earlier = Some(Cursor {
            position: next.rows.last().unwrap().position.clone(),
            ..cursor.clone()
        });
        state.extend(next, &earlier);
        assert_eq!(state.rows.len(), RETAINED_ROWS);
        assert!(state.lookup(&anchor.0.id).is_some());
        assert_eq!(state.viewport.as_ref(), Some(&anchor));
    }
}

#[test]
fn gaps_join_across_pages_and_are_stepped_over() {
    let at = |id: &str| ViewerPosition::Takeout(id.into());
    let shown = |id: &str| {
        let mut row = row(&at(id).row_id(), 0);
        row.viewer = Some(ViewerRow {
            media_id: id.into(),
            position: at(id),
            gap: None,
        });
        row
    };
    let cursor = Cursor {
        order: CursorOrder::Viewer {
            revision: 1,
            position: at("b"),
        },
        library_id: "fixture".into(),
        epoch: 1,
        account_id: Some("a".into()),
        direction: Direction::Earlier,
        position: shown("a").position,
    };
    let mut state = BrowseControllerRust {
        viewer_order: true,
        rows: vec![shown("a"), Row::gap(at("b"))],
        ..BrowseControllerRust::default()
    };
    let mut next = page(vec![Row::gap(at("c")), shown("d"), Row::gap(at("e"))]);
    next.earlier = Some(cursor.clone());
    state.extend(next, &cursor);

    let ids: Vec<_> = state.rows.iter().map(|row| &row.position.id).collect();
    assert_eq!(ids, ["m:a", "g:m:b", "m:d", "g:m:e"]);
    let gap = state.rows[1].viewer.as_ref().unwrap().gap.as_ref().unwrap();
    assert_eq!((gap.count, &gap.end), (2, &at("c")));
    assert!(state.lookup("g:m:b").is_none());
    assert_eq!(state.beside(0, true), Some(2));
    assert_eq!(state.beside(2, false), Some(0));
    assert_eq!(state.beside(2, true), None);
}
