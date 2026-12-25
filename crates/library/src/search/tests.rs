use super::*;
use crate::import_fixture::FixtureLibrary;
use agr_domain::removal::{RemovalStore, Remove};
use std::time::Instant;

fn ids(page: &Page) -> Vec<&str> {
    page.rows
        .iter()
        .map(|row| row.position.id.as_str())
        .collect()
}

fn read(db: &Browse, input: &str, account: Option<&str>, cursor: Option<&Cursor>) -> Option<Page> {
    db.search(&Query::parse(input).unwrap(), account, cursor)
        .unwrap()
        .value
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance"]
fn disposable_neo4j_searches_current_library() {
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    fixture.query("DROP INDEX agr_photo_vector_dinov2");
    let db = fixture.browse(5);
    assert!(read(&db, "", None, None).unwrap().accounts.is_empty());
    fixture.query(
        "CREATE (:AGRAccount {id:'a', address:'a@example.invalid'}),
                (:AGRAccount {id:'b', address:'b@example.invalid'})
         WITH 1 AS seed UNWIND range(0,54) AS i
         CREATE (m:AGRMedia {id:right('00'+toString(i),2), filename:'privacy.jpg', kind:'photo',
            owner_title: CASE WHEN i=0 THEN 'Woman drinking tea 五粮液 Café' END,
            current_title_id:'tea-' + toString(i),
            capture_ms: CASE WHEN i < 10 THEN 100-i WHEN i < 53 THEN 90 END})
         CREATE (:AGRGeneratedText {id:m.current_title_id, text:'Tea', kind:'photo_title'})-[:AGR_TEXT_OF]->(m)
         CREATE (:AGRCopy {key:m.id+':a', account_id:'a', media_id:m.id})-[:AGR_COPY_OF]->(m)
         WITH m,i WHERE i IN [0,1,2,3,4,5]
         FOREACH (_ IN CASE WHEN i=0 THEN [1] ELSE [] END |
             CREATE (:AGRCopy {key:m.id+':b', account_id:'b', media_id:m.id})-[:AGR_COPY_OF]->(m)
             CREATE (m)<-[:AGR_SOURCE_OF]-(:AGRSource {key:'b-source', account_id:'b'})
                 <-[:AGR_OBSERVED_IN]-(:AGRObservation {key:'b-caption', origin:'sidecar', caption:'Wuliangye lantern'}))
         FOREACH (_ IN CASE WHEN i=0 THEN [1] ELSE [] END |
             CREATE (m)<-[:AGR_SOURCE_OF]-(:AGRSource {key:'a-source', account_id:'a'})
                 <-[:AGR_OBSERVED_IN]-(:AGRObservation {key:'a-caption', origin:'sidecar', caption:'Jasmine shoes lens canvas quiz'}))
         FOREACH (_ IN CASE WHEN i=1 THEN [1] ELSE [] END |
             SET m.current_description_id='current'
             CREATE (:AGRGeneratedText {id:'current', text:'Women pouring tea'}),
                    (:AGRGeneratedText {id:'former', text:'retiredscript'}))
         FOREACH (_ IN CASE WHEN i=2 THEN [1] ELSE [] END |
             SET m.kind='video', m.current_title_id='generated' REMOVE m.owner_title
             CREATE (:AGRGeneratedText {id:'generated', text:'Midnight'}),
                    (m)<-[:AGR_CLAIM_OF]-(:AGRClaim {effective:true})-[:AGR_CLAIM_VALUE]->(:AGRClaimValue {text:'Tea bamboo'}),
                    (m)<-[:AGR_CLAIM_OF]-(:AGRClaim {effective:false})-[:AGR_CLAIM_VALUE]->(:AGRClaimValue {text:'discarded'}))
         FOREACH (_ IN CASE WHEN i=3 THEN [1] ELSE [] END |
             SET m.capture_place='Jeju', m.place_input='p', m.capture_place_revision='p')
         FOREACH (_ IN CASE WHEN i=4 THEN [1] ELSE [] END |
             SET m.capture_place='Formerplace', m.place_input='new', m.capture_place_revision='old')
         FOREACH (_ IN CASE WHEN i=5 THEN [1] ELSE [] END | SET m.historical=true)",
    );
    assert_eq!(
        ids(&read(&db, "women tea", None, None).unwrap()),
        ["00", "01"]
    );
    assert_eq!(
        ids(&read(&db, "Jasmine women", Some("a"), None).unwrap()),
        ["00"]
    );
    assert_eq!(
        ids(&read(&db, "Wuliangye tea", Some("b"), None).unwrap()),
        ["00"]
    );
    assert_eq!(ids(&read(&db, "粮液", Some("a"), None).unwrap()), ["00"]);
    assert_eq!(ids(&read(&db, "CAFE\u{301}", None, None).unwrap()), ["00"]);
    assert_eq!(
        ids(&read(&db, "shoe lenses canvases quizzes", Some("a"), None).unwrap()),
        ["00"]
    );
    assert!(
        read(&db, "shoe lenses", Some("b"), None)
            .unwrap()
            .rows
            .is_empty()
    );
    let video = read(&db, "midnight bamboo", None, None).unwrap();
    assert_eq!(ids(&video), ["02"]);
    assert_eq!(video.rows[0].kind, "video");
    assert_eq!(ids(&read(&db, "Jeju", None, None).unwrap()), ["03"]);
    // 05 is historical everywhere, and 03 only in account a.
    fixture.query("MATCH (c:AGRCopy) WHERE c.key IN ['03:a', '05:a'] SET c.historical = true");
    let mut shown = fixture.browse(5);
    shown.historical = true;
    assert!(ids(&read(&db, "Jeju", Some("a"), None).unwrap()).is_empty());
    assert_eq!(ids(&read(&shown, "Jeju", Some("a"), None).unwrap()), ["03"]);
    let page = read(&shown, "tea", None, None).unwrap();
    assert!(ids(&page).contains(&"05"));
    assert!(read(&db, "tea", None, page.next.as_ref()).is_none());
    fixture.query("MATCH (c:AGRCopy) REMOVE c.historical");
    for input in [
        "Wuli",
        "len",
        "canva",
        "retiredscript",
        "discarded",
        "Formerplace",
        "privacy",
        "woman midnight",
        "example",
        "ea",
    ] {
        assert!(
            ids(&read(&db, input, None, None).unwrap()).is_empty(),
            "{input}"
        );
    }
    assert!(ids(&read(&db, "Wuliangye", Some("a"), None).unwrap()).is_empty());
    assert!(ids(&read(&db, "Jasmine", Some("b"), None).unwrap()).is_empty());

    let first = read(&db, "Tea", None, None).unwrap();
    assert_eq!(first.rows.len(), PAGE_SIZE);
    assert_eq!(&ids(&first)[..3], ["01", "00", "03"]);
    let next = first.next.as_ref().unwrap();
    let final_page = read(&db, "tea", None, Some(next)).unwrap();
    assert!(final_page.next.is_none());
    assert_eq!(ids(&final_page), ["50", "51", "52", "53", "54", "02"]);
    assert!(read(&db, "tea", Some("a"), Some(next)).is_none());
    assert!(read(&fixture.browse(6), "tea", None, Some(next)).is_none());
    let empty = read(&db, "newpublication", None, None).unwrap();
    assert!(empty.rows.is_empty());
    fixture.query(
        "MATCH (l:AGRLibrary), (m:AGRMedia {id:'04'})
         SET l.revision = l.revision + 1, m.current_description_id='new', m.capture_place_revision=m.place_input
         CREATE (:AGRGeneratedText {id:'new',text:'newpublication'}),
                (m)<-[:AGR_CLAIM_OF]-(:AGRClaim {effective:true})-[:AGR_CLAIM_VALUE]->(:AGRClaimValue {text:'newfinding'})",
    );
    assert!(read(&db, "tea", None, Some(next)).is_none());
    assert_eq!(
        ids(&read(&db, "newpublication formerplace newfinding", None, None).unwrap()),
        ["04"]
    );

    let writable = fixture.open("app").unwrap();
    writable.fixture_merge_viewer_media("00", "01").unwrap();
    assert_eq!(
        ids(&read(&db, "Wuliangye", Some("b"), None).unwrap()),
        ["01"]
    );
    assert!(
        read(&db, "Wuliangye", Some("a"), None)
            .unwrap()
            .rows
            .is_empty()
    );
    writable
        .remove(&Remove {
            command_id: "search-fixture-removal".into(),
            library_id: writable.library_id.clone(),
            media_id: "01".into(),
            revision: db.revision().unwrap(),
        })
        .unwrap();
    assert!(read(&db, "Wuliangye", None, None).unwrap().rows.is_empty());
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance"]
fn disposable_neo4j_searches_by_concept() {
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    fixture.query(
        "CREATE (:AGRAccount {id:'a', address:'a@example.invalid'}), (:AGRAccount {id:'b', address:'b@example.invalid'})
         WITH 1 AS seed UNWIND range(0, 59) AS i
         WITH i, CASE WHEN i < 50 THEN right('0' + toString(i), 2) ELSE 'x' + toString(i) END AS id
         CREATE (m:AGRMedia {id:id, filename:id, kind:'photo', capture_ms:100 - i, historical:i = 59,
             owner_title:CASE i WHEN 49 THEN 'A plant' WHEN 48 THEN 'Red wall' ELSE 'Untitled' END})
         CREATE (:AGRCopy {key:id + ':a', account_id:CASE i WHEN 1 THEN 'b' ELSE 'a' END, media_id:id, historical:i = 59})
             -[:AGR_COPY_OF]->(m)
         WITH m, i, CASE WHEN i < 50 OR i = 59 THEN ['depicts', 'thing', 'Oak'] WHEN i = 50 THEN ['taken_during', 'event', 'oak']
             WHEN i = 51 THEN ['depicts', 'people', 'people'] WHEN i = 52 THEN ['depicts', 'people', 'Mina']
             ELSE ['depicts', 'thing', 'sky'] END AS f
         CREATE (c:AGRClaim {id:m.id, media_id:m.id, predicate:f[0], origin:'ai', effective:true, rejected:i = 47})
             -[:AGR_CLAIM_OF]->(m)
         CREATE (c)-[:AGR_CLAIM_VALUE]->(:AGRClaimValue {key:m.id, kind:f[1], text:f[2]})",
    );
    fixture.query("CREATE (:AGRConceptLabel {label:'oak', concept:'tree', origin:'ai'})");
    fixture.label_values();
    let db = fixture.browse(5);
    // The title comes first, then what only the concept finds.
    let expected: Vec<_> = std::iter::once(49)
        .chain((0..47).chain([48]))
        .map(|i| format!("{i:02}"))
        .collect();
    for word in ["plant", "Plants", "식물"] {
        let mut found = vec![];
        let mut cursor = None;
        loop {
            let page = read(&db, word, None, cursor.as_ref()).unwrap();
            found.extend(ids(&page).into_iter().map(str::to_owned));
            cursor = page.next;
            if cursor.is_none() {
                break;
            }
        }
        // “식물” isn't in the title.
        let mut found_all = found.clone();
        found_all.sort();
        let mut all = expected.clone();
        all.sort();
        assert_eq!(found_all, all, "{word}");
        assert!(word == "식물" || found == expected, "{word}: {found:?}");
    }
    let found = |input: &str, account: Option<&str>| {
        let page = read(&db, input, account, None).unwrap();
        ids(&page).join(" ")
    };
    assert_eq!(found("red plant", None), "48");
    assert_eq!(found("plant tree", Some("b")), "01");
    assert_eq!(found("flower", None), "");
    assert_eq!(found("people", None), "x51");
    assert_eq!(found("사람", None), "x51");
    let mut shown = fixture.browse(5);
    shown.historical = true;
    let last = read(&shown, "red plant", None, None).unwrap();
    assert_eq!(ids(&last), ["48"]);
    let first = read(&shown, "plant", None, None).unwrap();
    let rest = read(&shown, "plant", None, first.next.as_ref()).unwrap();
    assert_eq!(ids(&rest).last(), Some(&"x59"));
}

#[test]
#[ignore = "requires a disposable Neo4j instance and 100,000 synthetic items"]
fn disposable_neo4j_measures_photo_search() {
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    fixture.query("CREATE (:AGRAccount {id:'a', address:'a@example.invalid'})");
    for chunk in 0..20 {
        let first = 5000 * chunk;
        fixture.query(&format!(
            "UNWIND range({first}, {}) AS i
             CREATE (m:AGRMedia {{id:'media-'+toString(i), filename:'synthetic.jpg', kind:'photo',
                capture_ms: i, current_title_id:'title-'+toString(i), current_description_id:'desc-'+toString(i)}})
             CREATE (:AGRGeneratedText {{id:m.current_title_id, text:
                CASE WHEN i % 4999=0 THEN 'Wuliangye' ELSE 'Tea by the coast' END}}),
                (:AGRGeneratedText {{id:m.current_description_id, text:'A bowl beside a window looking onto a street'}}),
                (:AGRCopy {{key:m.id+':a', account_id:'a', media_id:m.id}})-[:AGR_COPY_OF]->(m)
             WITH m, i, 'thing ' + toString(i % 20000) AS label
             CREATE (c:AGRClaim {{id:m.id, media_id:m.id, predicate:'depicts', origin:'ai', effective:true}})-[:AGR_CLAIM_OF]->(m)
             CREATE (c)-[:AGR_CLAIM_VALUE]->(:AGRClaimValue {{key:m.id, kind:'thing', text:label, label:label}})
             MERGE (p:AGRConceptLabel {{label:label}})
             ON CREATE SET p.origin = 'ai', p.concept = CASE WHEN i % 2000 = 0 THEN 'art' WHEN i % 2 = 0 THEN 'tree' ELSE 'bird' END",
            first + 4999,
        ));
    }
    let db = fixture.browse(1);
    for input in [
        "Wuliangye",
        "Tea",
        "absentword",
        "tea street",
        "plant",
        "art",
        "tea bird",
    ] {
        for attempt in 0..4 {
            let start = Instant::now();
            let first = read(&db, input, None, None).unwrap();
            let initial = start.elapsed();
            let more = first.next.as_ref().map(|cursor| {
                let start = Instant::now();
                let page = read(&db, input, None, Some(cursor)).unwrap();
                assert_ne!(ids(&page), ids(&first));
                start.elapsed()
            });
            eprintln!("{input} ({attempt}) first {initial:?}, continuation {more:?}");
            assert!(first.rows.len() <= PAGE_SIZE);
        }
    }
    let plan = fixture.with_store(|store| {
        let mut params = db.terms(&Query::parse("tea").unwrap()).unwrap();
        params["account"] = json!(null);
        params["after"] = json!(null);
        params["limit"] = json!(PAGE_SIZE + 1);
        params["historical"] = json!(false);
        store.profile_fixture(&statement(), params)
    });
    fn bounded(plan: &serde_json::Value) -> bool {
        let capped = plan["operatorType"]
            .as_str()
            .is_some_and(|op| op.starts_with("Top") || op.starts_with("Limit"))
            && plan["records"].as_u64() == Some((PAGE_SIZE + 1) as u64);
        capped
            || plan["children"]
                .as_array()
                .is_some_and(|children| children.iter().any(bounded))
    }
    assert_eq!(plan["records"].as_u64(), Some((PAGE_SIZE + 1) as u64));
    assert!(
        bounded(&plan),
        "missing 48-row page plus lookahead in the query plan"
    );
}
