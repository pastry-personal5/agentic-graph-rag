use super::*;

pub(super) fn browse_viewer_order(fixture: &FixtureLibrary, library: &Arc<Writable>) {
    use agr_domain::browse::{Selection, SelectionBase};
    fixture.query("CREATE (:AGRAccount {id: 'timeline', key: 'timeline@example.invalid',
                  address: 'timeline@example.invalid', imported: true})
        WITH 1 AS seed UNWIND range(0, 120) AS i
        CREATE (m:AGRMedia {id: 'm' + toString(i), filename: 'image.jpg', kind: 'photo'})
        CREATE (:AGRCopy {key: m.id + ':timeline', account_id: 'timeline', media_id: m.id,
            viewer_count: CASE WHEN i = 0 THEN 2 WHEN i <= 65 THEN 1 ELSE 0 END})-[:AGR_COPY_OF]->(m)
        FOREACH (_ IN CASE WHEN i <= 65 THEN [1] ELSE [] END |
            CREATE (:AGRSource {key: 'v' + toString(i), kind: 'viewer', account_id: 'timeline',
                viewer_head: CASE i WHEN 0 THEN 2 WHEN 64 THEN 1 END})-[:AGR_SOURCE_OF]->(m))
        FOREACH (_ IN CASE WHEN i = 0 THEN [1] ELSE [] END |
            CREATE (:AGRSource {key: 'isolated', kind: 'viewer', account_id: 'timeline', viewer_unverified: true})-[:AGR_SOURCE_OF]->(m))");
    fixture.query(
        "UNWIND range(0, 64) AS i WITH i WHERE i <> 63
        MATCH (a:AGRSource {key: 'v' + toString(i)}), (b:AGRSource {key: 'v' + toString(i+1)})
        CREATE (a)-[:AGR_NEXT]->(b)",
    );
    fixture.query(
        "MATCH (m:AGRMedia {id: 'm0'})
         CREATE (:AGRAccount {id: 'timeline-other', key: 'timeline-other@example.invalid',
                  address: 'timeline-other@example.invalid', imported: true})
         CREATE (:AGRCopy {key: 'm0:timeline-other', media_id: 'm0', account_id: 'timeline-other',
                  viewer_count: 1})-[:AGR_COPY_OF]->(m)
         CREATE (:AGRSource {key: 'other-occurrence', kind: 'viewer', account_id: 'timeline-other',
                  viewer_unverified: true})-[:AGR_SOURCE_OF]->(m)",
    );
    let browse = fixture.browse(41);
    let account = "timeline";
    let keys = |rows: &[agr_domain::browse::Row]| {
        rows.iter()
            .map(|row| row.position.id.clone())
            .collect::<Vec<_>>()
    };
    let first = browse.viewer_page(account, None).unwrap().unwrap();
    assert_eq!(
        keys(&first.rows),
        (0..48).map(|i| format!("v:v{i}")).collect::<Vec<_>>()
    );
    let mut all = keys(&first.rows);
    let mut tail = first;
    while let Some(cursor) = &tail.earlier {
        tail = browse.viewer_page(account, Some(cursor)).unwrap().unwrap();
        all.extend(keys(&tail.rows));
    }
    assert_eq!(&all[64..67], &["v:v64", "v:v65", "v:isolated"]);
    assert_eq!(all.len(), 122);
    let mut backward = keys(&tail.rows);
    let mut page = tail;
    while let Some(cursor) = &page.later {
        page = browse.viewer_page(account, Some(cursor)).unwrap().unwrap();
        backward.splice(..0, keys(&page.rows));
    }
    assert_eq!(backward, all);
    let first_duplicate = browse
        .viewer_anchor(account, None, Some("m0"))
        .unwrap()
        .unwrap();
    let second_duplicate = browse
        .viewer_anchor(account, Some("v:isolated"), None)
        .unwrap()
        .unwrap();
    assert_eq!(first_duplicate.position.id, "v:v0");
    assert_eq!(first_duplicate.media_id(), second_duplicate.media_id());
    let other = "timeline-other";
    assert!(matches!(
        browse.viewer_page(other, page.earlier.as_ref()),
        Err(Failure::Protocol)
    ));
    assert!(
        browse
            .viewer_anchor(other, Some(&second_duplicate.position.id), None)
            .unwrap()
            .is_none()
    );
    let other_anchor = browse
        .viewer_anchor(
            other,
            Some(&second_duplicate.position.id),
            Some(second_duplicate.media_id()),
        )
        .unwrap()
        .unwrap();
    assert_eq!(other_anchor.position.id, "v:other-occurrence");
    assert_eq!(other_anchor.media_id(), first_duplicate.media_id());

    let count = |selection: &Selection| browse.viewer_count(account, selection).unwrap();
    let mut selection = Selection::single(&first_duplicate.position.id);
    assert_eq!(count(&selection), 1);
    selection.toggle(&second_duplicate.position);
    assert_eq!(count(&selection), 2);
    selection.toggle(&first_duplicate.position);
    assert_eq!(count(&selection), 1);
    assert_eq!(browse.viewer_count(other, &selection).unwrap(), 0);

    // A range across the gap counts occurrence keys in displayed order.
    let across_gap = Selection {
        base: SelectionBase::Explicit,
        overrides: all[62..67].iter().map(|key| (key.clone(), true)).collect(),
    };
    assert_eq!(count(&across_gap), 5);
    let around = browse.viewer_around(account, second_duplicate).unwrap();
    assert!(keys(&around.rows).contains(&"v:isolated".into()));
    let selection = Selection {
        base: SelectionBase::All,
        overrides: [("v:isolated".into(), false)].into(),
    };
    assert_eq!(browse.viewer_count(account, &selection).unwrap(), 121);
    let stale = page.earlier.unwrap();
    let _owner = library.lock_playback().unwrap();
    let added = ["cursor-new-first", "cursor-new-second"];
    let job = save_order_steps(
        library,
        "cursor-link",
        account,
        "timeline@example.invalid",
        &added,
    );
    Jobs(library.clone())
        .interrupt_update(&job, agr_domain::jobs::Reason::Owner)
        .unwrap();
    assert!(browse.viewer_page(account, Some(&stale)).unwrap().is_none());
    let fresh = browse.viewer_page(account, None).unwrap().unwrap();
    assert_eq!(
        &keys(&fresh.rows)[..2],
        &added.map(|item| format!("v:{}", update::source_key(account, item)))
    );
}
