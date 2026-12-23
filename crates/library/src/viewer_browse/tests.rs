use super::*;
use crate::{browse::DateFilter, import_fixture::FixtureLibrary};
use agr_domain::{
    browse::{DateNode, Located, Position},
    import::Summary,
};
use std::collections::BTreeSet;

const HIDDEN: [std::ops::Range<usize>; 2] = [10..100, 136..140];

fn hidden(i: usize) -> bool {
    HIDDEN.iter().any(|run| run.contains(&i))
}

fn keys(rows: &[Row]) -> Vec<String> {
    rows.iter().map(|row| row.position.id.clone()).collect()
}

fn all() -> Selection {
    Selection {
        base: SelectionBase::All,
        ..Selection::default()
    }
}

/// Every row of an order, newest first, and the same rows read backward.
fn traverse(first: Page, next: impl Fn(&Cursor) -> Page) -> Vec<Row> {
    let mut page = first;
    assert!(page.later.is_none());
    let mut forward = page.rows.clone();
    while let Some(cursor) = &page.earlier {
        page = next(cursor);
        assert!(page.rows.len() <= PAGE_SIZE && !page.rows.is_empty());
        forward.extend(page.rows.clone());
    }
    let mut backward = page.rows.clone();
    while let Some(cursor) = &page.later {
        page = next(cursor);
        backward.splice(..0, page.rows.clone());
    }
    assert_eq!(keys(&backward), keys(&forward));
    forward
}

/// Account a moved 94 of its 200 slides to b, along with one identical file.
#[test]
#[ignore = "requires a fresh disposable Neo4j instance"]
fn disposable_neo4j_hides_historical_records() {
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    fixture.with_store(|store| {
        store
            .select(
                "CREATE (:AGRAccount {id: 'a', address: 'a@example.invalid', key: 'a'}),
                        (:AGRAccount {id: 'b', address: 'b@example.invalid', key: 'b'})
                 WITH 1 AS seed UNWIND range(0, 199) AS i
                 WITH i, right('00' + toString(i), 3) AS id, i IN $hidden AS moved
                 CREATE (m:AGRMedia {id: id, filename: 'image.jpg', kind: 'photo',
                            capture_ms: 1000000 - i * 1000, historical: moved})
                        <-[:AGR_COPY_OF]-(:AGRCopy {key: id + ':a', media_id: id, account_id: 'a',
                            capture_ms: 1000000 - i * 1000, viewer_count: 1, historical: moved}),
                       (:AGRSource {key: 's' + id, kind: 'viewer', account_id: 'a',
                            viewer_head: CASE i WHEN 0 THEN 1 END})-[:AGR_SOURCE_OF]->(m)
                 WITH count(*) AS made UNWIND ['same', 'both', 'gone'] AS id
                 CREATE (m:AGRMedia {id: id, filename: 'image.jpg', kind: 'photo', capture_ms: 5000,
                            historical: id = 'gone'})
                 WITH m UNWIND CASE m.id WHEN 'gone' THEN ['a'] ELSE ['a', 'b'] END AS account
                 CREATE (:AGRCopy {key: m.id + ':' + account, media_id: m.id, account_id: account,
                            capture_ms: 5000, viewer_count: 0,
                            historical: account = 'a' AND m.id <> 'both'})-[:AGR_COPY_OF]->(m)",
                json!({"hidden": HIDDEN.into_iter().flatten().collect::<Vec<_>>()}),
            )
            .unwrap();
        store
            .select(
                "MATCH (m:AGRMedia) SET m.summary = $summary",
                json!({"summary": Summary::default().to_json()}),
            )
            .unwrap()
    });
    fixture.query(
        "UNWIND range(0, 198) AS i
         MATCH (a:AGRSource {key: 's' + right('00' + toString(i), 3)}),
               (b:AGRSource {key: 's' + right('00' + toString(i + 1), 3)})
         CREATE (a)-[:AGR_NEXT]->(b)",
    );
    let browse = fixture.browse(1);
    let mut shown = fixture.browse(1);
    shown.historical = true;
    let slides = |all: bool| {
        (0..200)
            .filter(move |&i| all || !hidden(i))
            .map(|i| format!("{i:03}"))
    };
    let set = |ids: Vec<String>| ids.into_iter().collect::<BTreeSet<_>>();
    let with = |all: bool, more: &[&str]| {
        slides(all)
            .chain(more.iter().map(|id| id.to_string()))
            .collect::<BTreeSet<_>>()
    };

    // Rows, counts and selections agree for every way of picking an account.
    let node = |account: Option<&str>| {
        Some(DateFilter {
            nodes: vec![DateNode {
                account: account.map(str::to_owned),
                ..DateNode::default()
            }],
            zone: "UTC".into(),
        })
    };
    for (historical, scope, filter, expected) in [
        (false, None, None, with(false, &["same", "both"])),
        (false, None, node(None), with(false, &["same", "both"])),
        (false, Some("a"), None, with(false, &["both"])),
        (false, None, node(Some("a")), with(false, &["both"])),
        (
            false,
            Some("b"),
            None,
            set(vec!["same".into(), "both".into()]),
        ),
        (true, None, None, with(true, &["same", "both", "gone"])),
        (true, Some("a"), None, with(true, &["same", "both", "gone"])),
        (
            true,
            None,
            node(Some("a")),
            with(true, &["same", "both", "gone"]),
        ),
    ] {
        let mut db = fixture.browse(1);
        db.historical = historical;
        db.filter = filter;
        let rows = traverse(db.page(scope, None).unwrap(), |cursor| {
            db.page(scope, Some(cursor)).unwrap()
        });
        assert_eq!(rows.len(), expected.len());
        assert_eq!(set(keys(&rows)), expected);
        assert_eq!(db.count(scope, &all()), Ok(expected.len() as u64));
        assert_eq!(set(db.resolve(scope, &all()).unwrap()), expected);
        // A range from slide 5 to slide 145 reaches across both hidden runs.
        let edge = |i: i64| Position {
            instant_ms: Some(1_000_000 - i * 1000),
            id: format!("{i:03}"),
        };
        let mut range = Selection::default();
        range.range(edge(5), edge(145));
        let inside: BTreeSet<_> = expected
            .iter()
            .filter(|id| ("005"..="145").contains(&id.as_str()))
            .cloned()
            .collect();
        assert_eq!(db.count(scope, &range), Ok(inside.len() as u64));
        assert_eq!(set(db.resolve(scope, &range).unwrap()), inside);
        // An item hidden after it was selected leaves the selection.
        let mut picked = Selection {
            base: SelectionBase::Explicit,
            overrides: ["000", "050", "same", "both", "gone"]
                .map(|id| (id.to_owned(), true))
                .into(),
        };
        let kept: BTreeSet<_> = picked
            .overrides
            .keys()
            .filter(|id| expected.contains(*id))
            .cloned()
            .collect();
        assert_eq!(db.count(scope, &picked), Ok(kept.len() as u64));
        assert_eq!(set(db.resolve(scope, &picked).unwrap()), kept);
        // Clearing a hidden item doesn't subtract it from the total.
        picked.base = SelectionBase::All;
        picked.overrides.values_mut().for_each(|on| *on = false);
        let left = (expected.len() - kept.len()) as u64;
        assert_eq!(db.count(scope, &picked), Ok(left));
        assert_eq!(db.resolve(scope, &picked).unwrap().len() as u64, left);
        let single = Selection::single("gone");
        let held = u64::from(expected.contains("gone"));
        assert_eq!(db.count(scope, &single), Ok(held));
        assert_eq!(db.resolve(scope, &single).unwrap().len() as u64, held);
    }

    let counted = |db: &Browse, account: Option<&str>| -> u64 {
        let counts = db.date_counts("UTC").unwrap();
        counts
            .iter()
            .filter(|entry| entry.account.as_deref() == account)
            .map(|entry| entry.count)
            .sum()
    };
    for (account, current, everything) in
        [(None, 108, 203), (Some("a"), 107, 203), (Some("b"), 2, 2)]
    {
        assert_eq!(counted(&browse, account), current, "{account:?}");
        assert_eq!(counted(&shown, account), everything, "{account:?}");
    }

    // An open item that leaves the view is hidden, not gone from the library.
    let mut picked = fixture.browse(1);
    for (filter, id) in [
        (None, "gone"),
        (node(None), "gone"),
        (node(Some("a")), "gone"),
        (node(Some("a")), "same"),
    ] {
        picked.filter = filter;
        assert!(
            matches!(picked.find_shown(None, id), Ok(Located::Hidden)),
            "{id}"
        );
    }
    assert!(matches!(
        picked.find_shown(None, "both"),
        Ok(Located::Found(_))
    ));
    assert!(matches!(
        picked.find_shown(None, "never"),
        Ok(Located::Missing)
    ));

    // A link to a hidden item still opens its details.
    for (scope, id, hides) in [
        (None, "gone", true),
        (Some("a"), "same", true),
        (Some("b"), "same", false),
        (None, "same", false),
    ] {
        let found = browse.find_row(scope, id).unwrap();
        assert_eq!(matches!(found, Located::Hidden), hides, "{scope:?} {id}");
        let Located::Found(details) = browse.details(scope, id).unwrap() else {
            panic!("details of {id}")
        };
        assert_eq!(details.row.historical_in(scope), hides);
        assert!(matches!(
            shown.find_row(scope, id).unwrap(),
            Located::Found(_)
        ));
    }
    let page = browse.page(None, None).unwrap();
    assert_eq!(
        shown.page(None, page.earlier.as_ref()).err(),
        Some(Failure::Protocol)
    );

    // Google Photos order keeps the place of hidden slides. The second run
    // ends the first page.
    let page = |db: &Browse, cursor: Option<&Cursor>| db.viewer_page("a", cursor).unwrap().unwrap();
    let rows = traverse(page(&browse, None), |cursor| page(&browse, Some(cursor)));
    let expected: Vec<_> = (0..200)
        .filter(|i| !hidden(*i) || HIDDEN.iter().any(|run| run.start == *i))
        .map(|i| format!("{}v:s{i:03}", if hidden(i) { "g:" } else { "" }))
        .chain(["m:both".into()])
        .collect();
    assert_eq!(expected[47], "g:v:s136");
    assert_eq!(keys(&rows), expected);
    let gaps: Vec<_> = rows
        .iter()
        .filter_map(|row| Some(row.viewer.as_ref()?.gap.as_ref()?.count))
        .collect();
    assert_eq!(gaps, [90, 4]);
    assert_eq!(
        traverse(page(&shown, None), |cursor| page(&shown, Some(cursor))).len(),
        203
    );
    assert_eq!(
        shown
            .viewer_page("a", page(&browse, None).earlier.as_ref())
            .err(),
        Some(Failure::Protocol)
    );
    // Centering on a hidden slide shows its whole run as one gap.
    for id in ["v:s050", "g:v:s010"] {
        let center = browse.viewer_anchor("a", Some(id), None).unwrap().unwrap();
        assert!(center.is_gap());
        let around = browse.viewer_around("a", center).unwrap();
        let at = around.rows.iter().position(Row::is_gap).unwrap();
        assert_eq!(around.rows[at].position.id, "g:v:s010");
        let gap = around.rows[at].viewer.as_ref().unwrap().gap.as_ref();
        assert_eq!(gap.unwrap().count, 90);
        assert_eq!(
            keys(&around.rows)[at - 1..=at + 1],
            ["v:s009", "g:v:s010", "v:s100"]
        );
    }

    // A hidden item without an observed position leaves no gap.
    let center = browse
        .viewer_anchor("a", Some("m:same"), None)
        .unwrap()
        .unwrap();
    let around = browse.viewer_around("a", center).unwrap();
    assert_eq!(keys(&around.rows).last().unwrap(), "m:both");
    assert!(!keys(&around.rows).contains(&"g:m:same".into()));

    for (db, total) in [(&browse, 107), (&shown, 203)] {
        assert_eq!(db.viewer_count("a", &all()), Ok(total));
        assert_eq!(db.viewer_resolve("a", &all()).unwrap().len() as u64, total);
    }
    let mut picked = Selection {
        base: SelectionBase::Explicit,
        overrides: ["v:s000", "v:s050", "m:same", "m:both"]
            .map(|id| (id.to_owned(), true))
            .into(),
    };
    assert_eq!(browse.viewer_count("a", &picked), Ok(2));
    assert_eq!(
        browse.viewer_resolve("a", &picked),
        Ok(vec!["000".into(), "both".into()])
    );
    picked.base = SelectionBase::All;
    picked.overrides.values_mut().for_each(|on| *on = false);
    assert_eq!(browse.viewer_count("a", &picked), Ok(105));
    assert_eq!(browse.viewer_resolve("a", &picked).unwrap().len(), 105);

    // An account that moved everything is one gap.
    fixture.query("MATCH (c:AGRCopy {account_id: 'a'}) SET c.historical = true");
    let empty = page(&browse, None);
    assert_eq!(keys(&empty.rows), ["g:v:s000"]);
    assert_eq!(
        empty.rows[0]
            .viewer
            .as_ref()
            .unwrap()
            .gap
            .as_ref()
            .unwrap()
            .count,
        200
    );
    assert!(empty.earlier.is_none() && empty.later.is_none());
    assert_eq!(browse.viewer_count("a", &all()), Ok(0));
    assert_eq!(browse.viewer_resolve("a", &all()), Ok(vec![]));
    assert_eq!(browse.count(Some("a"), &all()), Ok(0));
    let kept = browse.page(Some("b"), None).unwrap();
    assert_eq!(keys(&kept.rows), ["same", "both"]);
}
