use super::*;
use crate::{Jobs, Writable, import_fixture::FixtureLibrary};
use agr_domain::{
    corrections::{Change, Command},
    jobs::JobStore as _,
    removal::{RemovalStore, Remove},
    themes::Kind,
};

const PAGE: usize = 48;

fn request(account: Option<&str>, kind: Kind) -> Request {
    Request {
        account: account.map(str::to_owned),
        kind,
    }
}

fn list(db: &Browse, account: Option<&str>, kind: Kind) -> Arc<List> {
    Arc::new(db.themes(&request(account, kind)).unwrap().unwrap())
}

fn ids(page: &Page) -> Vec<&str> {
    let ids = page.rows.iter().map(|row| row.position.id.as_str());
    ids.collect()
}

/// Every theme as `name: items`. Each count must equal its listed items.
fn themes(db: &Browse, account: Option<&str>, kind: Kind) -> Vec<String> {
    let list = list(db, account, kind);
    let themes = list.themes.iter().map(|theme| {
        let page = db.theme_items(&list, &theme.key, PAGE).unwrap().unwrap();
        assert_eq!(page.rows.len() as u64, theme.items, "{}", theme.name);
        assert_eq!(page.total as u64, theme.items);
        format!("{}: {}", theme.name, ids(&page).join(" "))
    });
    themes.collect()
}

fn seed(fixture: &FixtureLibrary) {
    fixture.initialize();
    fixture.query(
        "CREATE (:AGRAccount {id:'a', address:'a@example.invalid'}),
                (:AGRAccount {id:'b', address:'b@example.invalid'})
         WITH 1 AS seed UNWIND [
            {id:'g1', ms:100, held:['a'], found:[['has_theme','theme','Garden','n1'], ['depicts','thing','kayak','n2'],
                ['has_theme','theme','!!','n3']]},
            {id:'g2', ms:300, held:['a','b'], found:[['has_theme','theme','garden','n4'], ['depicts','thing','gardens','n5']]},
            {id:'g3', held:['b'], kind:'video', found:[['depicts','thing','gardens','n6'], ['has_theme','theme','!!','n7']]},
            {id:'h1', ms:50, held:['a'], old:['a'], found:[['has_theme','theme','garden','n8']]},
            {id:'h2', ms:60, held:['a','b'], old:['a'], found:[['has_theme','theme','garden','n9']]},
            {id:'k1', ms:20, held:['a'], found:[['shows_activity','activity','카약','n10']]},
            {id:'k2', ms:20, held:['a'], found:[['shows_activity','activity','카약','n10'], ['depicts','thing','茶道','n11']]},
            {id:'p1', ms:9, held:['a'], found:[['depicts','thing','pond','shared'], ['depicts','thing','茶道','n12']]},
            {id:'p2', ms:8, held:['a'], found:[['depicts','thing','pond','shared']]},
            {id:'p3', ms:7, held:['a'], found:[['depicts','thing','pond','n13']]},
            {id:'x1', ms:6, held:['a'], found:[['taken_during','event','garden','n14'], ['taken_at','place','garden','n15']]},
            {id:'x2', ms:5, held:['a'], found:[['has_theme','theme','garden','n16','rejected'], ['depicts','thing','garden','n17','competing']]}
         ] AS item
         CREATE (m:AGRMedia {id:item.id, filename:item.id, kind:coalesce(item.kind, 'photo'), capture_ms:item.ms,
             photo_input:item.id, historical: size(coalesce(item.old, [])) = size(item.held)})
         FOREACH (account IN item.held | CREATE (:AGRCopy {key:item.id+':'+account, account_id:account, media_id:item.id,
             capture_ms:item.ms, viewer_count:0, historical: account IN coalesce(item.old, [])})-[:AGR_COPY_OF]->(m))
         WITH m, item UNWIND item.found AS f
         MERGE (v:AGRClaimValue {key:f[3]}) ON CREATE SET v.kind = f[1], v.text = f[2]
         CREATE (c:AGRClaim {id:item.id+'-'+f[3], slot:f[3], media_id:item.id, predicate:f[0], origin:'ai',
             effective: coalesce(f[4] <> 'competing', true), rejected: f[4] = 'rejected'})-[:AGR_CLAIM_OF]->(m)
         CREATE (c)-[:AGR_CLAIM_VALUE]->(v)",
    );
    fixture.query(
        "MATCH (m:AGRMedia) WHERE m.id IN ['g1', 'g2', 'h1']
         SET m.current_description_id = m.id + '-text', m.analyzed_description_id = CASE m.id WHEN 'g1' THEN 'g1-text' END",
    );
    fixture.label_values();
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance"]
fn disposable_neo4j_groups_findings_into_themes() {
    let fixture = FixtureLibrary::new();
    seed(&fixture);
    let db = fixture.browse(1);
    assert_eq!(
        themes(&db, None, Kind::All),
        [
            "garden: g2 g1 h2 g3",
            "pond: p1 p2 p3",
            "茶道: k2 p1",
            "카약: k1 k2"
        ]
    );
    assert_eq!(themes(&db, None, Kind::Themes), ["garden: g2 g1 h2"]);
    assert_eq!(themes(&db, None, Kind::Activities), ["카약: k1 k2"]);
    assert_eq!(
        themes(&db, None, Kind::Things),
        ["pond: p1 p2 p3", "gardens: g2 g3", "茶道: k2 p1"]
    );
    assert_eq!(themes(&db, Some("b"), Kind::All), ["garden: g2 h2 g3"]);
    assert_eq!(themes(&db, Some("a"), Kind::Themes), ["Garden: g2 g1"]);
    let all = list(&db, None, Kind::All);
    assert_eq!((all.total, all.described, all.waiting), (11, 2, 1));
    assert_eq!(all.accounts.len(), 2);
    let gone = list(&db, Some("gone"), Kind::All);
    assert_eq!(gone.request.account, None);
    assert_eq!(gone.themes, all.themes);

    let mut shown = fixture.browse(1);
    shown.historical = true;
    assert_eq!(themes(&shown, None, Kind::Themes), ["garden: g2 g1 h2 h1"]);
    assert_eq!(
        themes(&shown, Some("a"), Kind::Themes),
        ["garden: g2 g1 h2 h1"]
    );
    let counted = list(&shown, None, Kind::All);
    assert_eq!((counted.total, counted.described), (11, 2));

    // Pages follow one snapshot, until the view or the library changes.
    let key = &all.themes[0].key;
    let first = db.theme_items(&all, key, 3).unwrap().unwrap();
    assert_eq!(ids(&first), ["g2", "g1", "h2"]);
    assert_eq!(first.total, 4);
    let next = first.next.unwrap();
    let last = db.more_theme_items(&next, 3).unwrap().unwrap();
    assert_eq!(ids(&last), ["g3"]);
    assert_eq!(last.rows[0].kind, "video");
    assert!(last.next.is_none());
    assert!(db.theme_items(&all, "absent", 3).unwrap().is_none());
    assert!(!shown.is_current(&all).unwrap());
    assert!(shown.theme_items(&all, key, 3).unwrap().is_none());
    assert!(shown.more_theme_items(&next, 3).unwrap().is_none());
    fixture.query("MATCH (l:AGRLibrary) SET l.revision = l.revision + 1");
    assert!(!db.is_current(&all).unwrap());
    assert!(db.theme_items(&all, key, 3).unwrap().is_none());
    assert!(db.more_theme_items(&next, 3).unwrap().is_none());

    // A commit during the read discards it.
    let done = std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|threads| {
        threads.spawn(|| {
            while !done.load(std::sync::atomic::Ordering::Relaxed) {
                fixture.query("MATCH (l:AGRLibrary) SET l.revision = l.revision + 1");
            }
        });
        let read = (0..20).map(|_| db.themes(&Request::default()));
        let discarded = read.into_iter().any(|list| list.unwrap().is_none());
        done.store(true, std::sync::atomic::Ordering::Relaxed);
        assert!(discarded);
    });

    // A missed deadline also ends the statement on the server.
    let slow = "UNWIND range(1, 3000000000) AS slow WITH slow WHERE slow % 7 = 8 RETURN count(slow) AS result";
    let deadline = Instant::now() + Duration::from_secs(1);
    assert!(db.query_until(slow, json!({}), deadline).is_err());
    let running = "SHOW TRANSACTIONS YIELD currentQuery
         WHERE currentQuery CONTAINS '3000000000' AND NOT currentQuery CONTAINS 'SHOW' RETURN count(*)";
    let start = Instant::now();
    while fixture.query(running) != [[json!(0)]] {
        assert!(start.elapsed() < Duration::from_secs(10), "still running");
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn correct(db: &Browse, library: &Writable, media: &str, change: Change) {
    let snapshot = db.correction(media).unwrap().unwrap();
    let command = Command {
        library: library.library_id.clone(),
        media: media.into(),
        key: format!("{media}-{}", snapshot.revision),
        revision: snapshot.revision,
        changes: vec![change],
    };
    library.correct(&command).unwrap();
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance"]
fn disposable_neo4j_themes_follow_corrections() {
    let fixture = FixtureLibrary::new();
    seed(&fixture);
    let db = fixture.browse(1);
    let library = fixture.open("app").unwrap();
    let edit = |media: &str, change| correct(&db, &library, media, change);
    let garden = || themes(&db, None, Kind::All)[0].clone();
    let claim = |id: &str| id.to_owned();

    edit(
        "g1",
        Change::Reject {
            claim: claim("g1-n1"),
        },
    );
    assert_eq!(garden(), "garden: g2 h2 g3");
    // Another finding of the same photo still carries the label.
    edit(
        "g2",
        Change::Reject {
            claim: claim("g2-n4"),
        },
    );
    assert_eq!(garden(), "gardens: g2 h2 g3");
    edit(
        "k1",
        Change::Replace {
            claim: claim("k1-n10"),
            value: "Garden".into(),
        },
    );
    edit(
        "x1",
        Change::Add {
            predicate: "has_theme".into(),
            kind: "theme".into(),
            value: "gardens".into(),
            subject: None,
        },
    );
    assert_eq!(garden(), "gardens: g2 h2 k1 x1 g3");
    assert!(themes(&db, None, Kind::Activities).is_empty());

    // Only the items linked to the renamed node move.
    edit(
        "p1",
        Change::Rename {
            claim: claim("p1-shared"),
            entity: "shared".into(),
            revision: 0,
            name: "Lake".into(),
        },
    );
    let things = themes(&db, None, Kind::Things);
    assert!(things.contains(&"Lake: p1 p2".into()), "{things:?}");
    assert!(!things.iter().any(|theme| theme.starts_with("pond")));
    // A separated finding keeps its label until it is rejected.
    edit(
        "p2",
        Change::Separate {
            claim: claim("p2-shared"),
            entity: "shared".into(),
        },
    );
    assert!(themes(&db, None, Kind::Things).contains(&"Lake: p1 p2".into()));
    let separated = db.correction("p2").unwrap().unwrap().claims.remove(0);
    edit(
        "p2",
        Change::Reject {
            claim: separated.id,
        },
    );
    let things = themes(&db, None, Kind::Things);
    assert!(!things.iter().any(|theme| theme.starts_with("Lake")));

    // A merged item counts once, at the capture time it inherits, and a
    // removed one leaves.
    library.fixture_merge_viewer_media("h2", "g3").unwrap();
    assert_eq!(garden(), "gardens: g2 g3 k1 x1");
    library
        .remove(&Remove {
            command_id: "remove".into(),
            library_id: library.library_id.clone(),
            media_id: "g2".into(),
            revision: db.revision().unwrap(),
        })
        .unwrap();
    assert_eq!(garden(), "gardens: g3 k1 x1");
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance"]
fn disposable_neo4j_counts_items_by_concept() {
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    fixture.query(
        "CREATE (:AGRAccount {id:'a', address:'a@example.invalid'})
         WITH 1 AS seed UNWIND [
            {id:'i1', ms:90, found:[['depicts','thing','Oak'], ['has_theme','theme','tree']]},
            {id:'i2', ms:80, found:[['depicts','thing','oak']]},
            {id:'i3', ms:70, found:[['depicts','thing','fern']]},
            {id:'i4', ms:60, found:[['depicts','thing','maple','rejected'], ['taken_during','event','tree'], ['depicts','people','People']]},
            {id:'i5', ms:50, old:true, found:[['depicts','thing','oak'], ['depicts','people','people']]},
            {id:'i6', ms:40, found:[['depicts','people','Mina'], ['depicts','people','people']]},
            {id:'i7', ms:30, found:[['depicts','people','Mina'], ['depicts','thing','eagle'], ['depicts','people','people','rejected']]},
            {id:'i8', ms:20, kind:'video', found:[['depicts','people','people']]}
         ] AS item
         CREATE (m:AGRMedia {id:item.id, filename:item.id, kind:coalesce(item.kind, 'photo'), capture_ms:item.ms,
             photo_input:item.id, historical:coalesce(item.old, false)})
         CREATE (:AGRCopy {key:item.id+':a', account_id:'a', media_id:item.id, capture_ms:item.ms, viewer_count:0,
             historical:coalesce(item.old, false)})-[:AGR_COPY_OF]->(m)
         WITH m, item UNWIND item.found AS f
         CREATE (c:AGRClaim {id:item.id+'-'+f[2], slot:f[2], media_id:item.id, predicate:f[0], origin:'ai',
             effective:true, rejected:f[3] = 'rejected'})-[:AGR_CLAIM_OF]->(m)
         CREATE (c)-[:AGR_CLAIM_VALUE]->(:AGRClaimValue {key:c.id, kind:f[1], text:f[2]})",
    );
    fixture.query(
        "UNWIND [['oak','tree'], ['tree','tree'], ['maple','tree'], ['fern','plant'], ['heron','bird']] AS row
         CREATE (:AGRConceptLabel {label:row[0], concept:row[1], origin:'ai'})",
    );
    fixture.label_values();
    let db = fixture.browse(1);
    let all = [
        "People: i4 i6 i8",
        "Plants: i1 i2 i3",
        "Oak: i1 i2",
        "Trees: i1 i2",
    ];
    assert_eq!(themes(&db, None, Kind::All), all);
    assert_eq!(themes(&db, Some("a"), Kind::All), all);
    assert_eq!(list(&db, None, Kind::All).unplaced, 1);
    // One kind has no unnamed people, and leaves Trees with one theme.
    assert_eq!(
        themes(&db, None, Kind::Things),
        ["Plants: i1 i2 i3", "Oak: i1 i2"]
    );
    let mut shown = fixture.browse(1);
    shown.historical = true;
    assert_eq!(
        themes(&shown, None, Kind::All),
        [
            "People: i4 i5 i6 i8",
            "Plants: i1 i2 i3 i5",
            "Trees: i1 i2 i5",
            "oak: i1 i2 i5"
        ]
    );

    // A corrected label moves its item, and a renamed person leaves People.
    let library = fixture.open("app").unwrap();
    library
        .place_label(&["eagle".into()], Some("bird"), db.revision().unwrap())
        .unwrap();
    let change = Change::Replace {
        claim: "i2-oak".into(),
        value: "heron".into(),
    };
    correct(&db, &library, "i2", change);
    let change = Change::Rename {
        claim: "i4-People".into(),
        entity: "i4-People".into(),
        revision: 0,
        name: "Jun".into(),
    };
    correct(&db, &library, "i4", change);
    assert_eq!(
        themes(&db, None, Kind::All),
        [
            "Animals: i2 i7",
            "Birds: i2 i7",
            "People: i6 i8",
            "Plants: i1 i3"
        ]
    );
}

fn timed<T>(name: &str, runs: usize, read: impl Fn() -> T) -> T {
    let mut times = Vec::with_capacity(runs);
    let mut last = None;
    for _ in 0..runs {
        let start = Instant::now();
        last = Some(read());
        times.push(start.elapsed());
    }
    let first = times[0];
    times.sort_unstable();
    let p95 = times[(runs * 95).div_ceil(100) - 1];
    let [first, median, p95] = [first, times[runs / 2], p95].map(|time| time.as_millis());
    eprintln!("{name}: first {first} ms, median {median} ms, p95 {p95} ms, {runs} runs");
    last.unwrap()
}

/// Operators of a plan with their rows, and the peak memory of the statement.
fn plan(fixture: &FixtureLibrary, name: &str, statement: &str, mut params: Value) {
    params["historical"] = json!(false);
    let plan = fixture.with_store(|store| {
        store.profile_fixture(
            &format!("CALL () {{ {statement} }} RETURN sum(size(result)) AS size"),
            params,
        )
    });
    fn walk(plan: &Value, lines: &mut Vec<String>) {
        for child in plan["children"].as_array().into_iter().flatten() {
            walk(child, lines);
        }
        lines.push(format!(
            "{} {}",
            plan["operatorType"].as_str().unwrap(),
            plan["records"]
        ));
    }
    let mut lines = vec![];
    walk(&plan, &mut lines);
    let memory = &plan["arguments"]["GlobalMemory"];
    eprintln!("{name} plan, memory {memory}: {}", lines.join(" > "));
}

#[test]
#[ignore = "requires a disposable Neo4j instance and 100,000 synthetic items"]
fn disposable_neo4j_measures_themes() {
    const ITEMS: usize = 100_000;
    const BATCH: usize = 500;
    const CONCEPTS: &str = "tree flower bird fish insect reptile dog cat fruit vegetable drink dessert meal \
        car boat aircraft bicycle train house room bridge road water mountain beach weather sky footwear hat \
        jewelry furniture tableware container appliance electronics tool toy book sport game music dance travel \
        celebration ceremony art";
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    fixture.query(
        "UNWIND range(0, 4) AS i
         CREATE (:AGRAccount {id: toString(i), key: toString(i), address: toString(i) + '@example.invalid'})
         RETURN count(*)",
    );
    // Ten findings for each item: one of two very common labels and one of 20
    // common ones on shared nodes, five from a long middle in both word forms
    // on their own nodes, and three labels that occur once. Half of the items
    // also show unnamed people. Four in five labels have a concept, and
    // “garden” gives half of the items one.
    for first in (0..ITEMS).step_by(BATCH) {
        fixture.query(&format!(
            "UNWIND range({first}, {}) AS i
             CREATE (m:AGRMedia {{id: 'synthetic-media-identifier-' + right('000000000' + toString(i), 9),
                 filename: 'synthetic.jpg', kind: CASE WHEN i % 100 = 99 THEN 'video' ELSE 'photo' END,
                 capture_ms: i, photo_input: toString(i), current_description_id: 'text-' + toString(i),
                 analyzed_description_id: CASE WHEN i % 10 > 0 THEN 'text-' + toString(i) END}})
             FOREACH (account IN CASE WHEN i % 10 = 0 THEN [i % 5, (i + 1) % 5] ELSE [i % 5] END |
                 CREATE (:AGRCopy {{key: m.id + ':' + toString(account), account_id: toString(account),
                     media_id: m.id, capture_ms: i}})-[:AGR_COPY_OF]->(m))
             WITH m, i UNWIND range(0, 9) AS n
             WITH m, i, n, CASE
                 WHEN n = 0 THEN ['garden', 'portrait'][i % 2]
                 WHEN n = 1 THEN 'common subject ' + toString(i % 20)
                 WHEN n < 6 THEN toString((i * 7919 + n * 104729) % 5000) + ' Old ' + ['lamp', 'lamps'][i % 2]
                 WHEN n = 6 THEN toString(i % 50000) + ' small box'
                 ELSE 'Single ceramic object ' + toString(i) + ' ' + toString(n) END AS text
             CREATE (c:AGRClaim {{id: m.id + ':' + toString(n), media_id: m.id, slot: toString(n), origin: 'ai',
                 effective: true, predicate: ['has_theme', 'shows_activity', 'depicts', 'depicts'][n % 4]}})
                 -[:AGR_CLAIM_OF]->(m)
             MERGE (v:AGRClaimValue {{key: CASE WHEN n < 2 THEN text ELSE c.id END}})
             ON CREATE SET v.text = text, v.kind = ['theme', 'activity', 'thing', 'thing'][n % 4],
                 v.label = normalize(toLower(text))
             CREATE (c)-[:AGR_CLAIM_VALUE]->(v)
             WITH v.label AS label, n, CASE WHEN n = 0 THEN i % 2 * 45 WHEN n = 1 THEN i % 20
                 WHEN n < 6 THEN (i * 7919 + n * 104729) % 5000 WHEN n = 6 THEN i % 50000 ELSE i + n END AS k
             WHERE n = 0 OR k % 5 > 0
             MERGE (p:AGRConceptLabel {{label: label}})
             ON CREATE SET p.origin = 'ai', p.concept = split('{CONCEPTS}', ' ')[k % 46]
             RETURN count(*)",
            first + BATCH - 1
        ));
        fixture.query(&format!(
            "UNWIND range({first}, {}) AS i WITH i WHERE i % 4 < 2
             MATCH (m:AGRMedia {{id: 'synthetic-media-identifier-' + right('000000000' + toString(i), 9)}})
             CREATE (c:AGRClaim {{id: m.id + ':people', media_id: m.id, slot: 'people', origin: 'ai',
                 effective: true, predicate: 'depicts'}})-[:AGR_CLAIM_OF]->(m)
             CREATE (c)-[:AGR_CLAIM_VALUE]->(:AGRClaimValue {{key: c.id, text: 'people', kind: 'people', label: 'people'}})
             RETURN count(*)",
            first + BATCH - 1
        ));
    }
    let db = fixture.browse(1);
    let read = |account: Option<&str>, kind| {
        let request = request(account, kind);
        move |db: &Browse| Arc::new(db.themes(&request).unwrap().unwrap())
    };
    let all = read(None, Kind::All);
    let all = timed("list, all accounts", 20, || all(&db));
    let one = read(Some("1"), Kind::All);
    timed("list, one account", 5, || one(&db));
    let kind = read(None, Kind::Activities);
    timed("list, one kind", 5, || kind(&db));
    eprintln!(
        "{} themes, {} described, {} waiting",
        all.themes.len(),
        all.described,
        all.waiting
    );
    let common = agr_domain::search::live::fold("garden");
    let rare = all.themes.last().unwrap().key.clone();
    let concepts = all.themes.iter().filter(|theme| theme.concept);
    let largest = concepts.max_by_key(|theme| theme.labels.len()).unwrap();
    let people = all.theme("concept:people").unwrap();
    assert_eq!(people.items, ITEMS as u64 / 2);
    assert_eq!(all.theme(&common).unwrap().items, ITEMS as u64 / 2);
    let items = |key: &str, take| db.theme_items(&all, key, take).unwrap().unwrap();
    let page = timed("items, common theme", 20, || items(&common, PAGE));
    assert_eq!(page.total, ITEMS / 2);
    assert_eq!(
        timed("items, rare theme", 5, || items(&rare, PAGE)).total,
        2
    );
    eprintln!(
        "{}: {} labels, {} items",
        largest.name,
        largest.labels.len(),
        largest.items
    );
    let opened = timed("items, largest concept", 20, || items(&largest.key, PAGE));
    assert_eq!(opened.total as u64, largest.items);
    timed("items, unnamed people", 5, || items(&people.key, PAGE));
    let next = page.next.unwrap();
    timed("items, next page", 5, || {
        db.more_theme_items(&next, PAGE).unwrap().unwrap()
    });
    let first = read(None, Kind::All);
    timed("refresh with ten pages", 5, || {
        let list = first(&db);
        db.theme_items(&list, &common, 10 * PAGE).unwrap().unwrap()
    });
    // One worker serves both, so a page can wait for a whole theme read.
    timed("Browse page alone", 5, || db.page(None, None).unwrap());

    timed("list statement alone", 5, || {
        let deadline = Instant::now() + DEADLINE;
        db.query_until(&list_statement(None), params(None, Kind::All), deadline)
            .unwrap()
            .len()
    });
    let listed = db.query_until(
        &list_statement(None),
        params(None, Kind::All),
        Instant::now() + DEADLINE,
    );
    let listed = listed.unwrap();
    let bytes = |rows: &Vec<Vec<Value>>| serde_json::to_string(rows).unwrap().len();
    eprintln!(
        "list response: {} labels, {} bytes",
        listed.len(),
        bytes(&listed)
    );
    let mut args = params(None, Kind::All);
    args["labels"] = json!(all.theme(&common).unwrap().labels);
    args["people"] = json!(false);
    let found = db.query_until(
        &items_statement(None),
        args.clone(),
        Instant::now() + DEADLINE,
    );
    eprintln!("items response: {} bytes", bytes(&found.unwrap()));
    plan(
        &fixture,
        "list",
        &list_statement(None),
        params(None, Kind::All),
    );
    plan(&fixture, "items", &items_statement(None), args);

    // A first job saves its labels in one transaction, and cancels in one.
    let jobs = Jobs(Arc::new(fixture.open("app").unwrap()));
    let estimate = timed("concepts, estimate", 1, || {
        jobs.concepts_estimate().unwrap()
    });
    eprintln!("concepts estimate: {estimate}");
    let request = jobs.concepts_request(true, "concepts".into(), 1).unwrap();
    jobs.add(&request).unwrap();
    let job = timed("concepts, first claim", 1, || {
        jobs.claim().unwrap().unwrap()
    });
    assert!(job.analysis.unwrap().total > 300_000);
    timed("concepts, cancel", 1, || {
        jobs.write(|tx| Ok(crate::concepts::job::cancel(tx, "concepts")?))
            .unwrap()
    });
    let left = fixture.query("MATCH (w:AGRConceptWork) RETURN count(w)");
    assert_eq!(left, [[json!(0)]]);
}
