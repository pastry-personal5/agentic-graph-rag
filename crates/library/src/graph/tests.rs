use super::*;
use crate::import_fixture::FixtureLibrary;

fn request(focus: NodeId, kind: RelationKind, direction: Direction, size: usize) -> Request {
    Request {
        focus,
        kind,
        direction,
        size,
        filters: Filters::default(),
        root: None,
    }
}

fn media(id: &str) -> NodeId {
    NodeId::Media(id.into())
}
fn entity(id: &str) -> NodeId {
    NodeId::Entity(id.into())
}
fn claim(id: &str) -> RelationId {
    RelationId::Claim(id.into())
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance"]
fn disposable_neo4j_projects_graph_neighborhoods() {
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    // Claims and observed Next remain fully usable without the optional vector index.
    fixture.query("DROP INDEX agr_photo_vector_dinov2");
    let db = fixture.browse(5);
    assert_eq!(db.graph_coverage().unwrap().value.unwrap().total, 0);
    fixture.query(
        "CREATE (a:AGRAccount {id:'a', address:'a@example.invalid'}),
                (b:AGRAccount {id:'b', address:'b@example.invalid'}),
                (m:AGRMedia {id:'m', filename:'private.jpg', kind:'photo', owner_title:'Harbor', current_description_id:'d'}),
                (n:AGRMedia {id:'n', filename:'private.mov', kind:'video'}),
                (h:AGRMedia {id:'h', filename:'private.jpg', kind:'photo', historical:true}),
                (m)<-[:AGR_COPY_OF]-(:AGRCopy {key:'m:a', account_id:'a', media_id:'m'}),
                (m)<-[:AGR_COPY_OF]-(:AGRCopy {key:'m:b', account_id:'b', media_id:'m'}),
                (n)<-[:AGR_COPY_OF]-(:AGRCopy {key:'n:a', account_id:'a', media_id:'n'}),
                (n)<-[:AGR_COPY_OF]-(:AGRCopy {key:'n:b', account_id:'b', media_id:'n'}),
                (event:AGRClaimValue {key:'event', kind:'event', text:'Harbor Run'}),
                (place:AGRClaimValue {key:'place', kind:'place', text:'Harbor'}),
                (same:AGRClaimValue {key:'same', kind:'place', text:'Harbor'}),
                (c1:AGRClaim {id:'c1', effective:true, origin:'owner', predicate:'taken_during'})-[:AGR_CLAIM_OF]->(m),
                (c1)-[:AGR_CLAIM_VALUE]->(event),
                (c2:AGRClaim {id:'c2', effective:true, origin:'ai', predicate:'taken_during', provisional:true})-[:AGR_CLAIM_OF]->(m),
                (c2)-[:AGR_CLAIM_VALUE]->(event),
                (c3:AGRClaim {id:'c3', effective:true, origin:'ai', predicate:'took_place_at'})-[:AGR_CLAIM_OF]->(m),
                (c3)-[:AGR_CLAIM_SUBJECT]->(event), (c3)-[:AGR_CLAIM_VALUE]->(place),
                (c4:AGRClaim {id:'c4', effective:true, origin:'ai', predicate:'depicts'})-[:AGR_CLAIM_OF]->(m),
                (c4)-[:AGR_CLAIM_VALUE]->(same),
                (retired:AGRClaim {id:'retired', effective:false, origin:'ai', predicate:'taken_during'})-[:AGR_CLAIM_OF]->(m),
                (retired)-[:AGR_CLAIM_VALUE]->(same), (retired)-[:AGR_COMPETES_WITH]->(c1),
                (rejected:AGRClaim {id:'rejected', effective:true, rejected:true, origin:'owner', predicate:'depicts'})-[:AGR_CLAIM_OF]->(m),
                (rejected)-[:AGR_CLAIM_VALUE]->(same),
                (m)<-[:AGR_SOURCE_OF]-(ma:AGRSource {key:'ma', kind:'viewer', account_id:'a'}),
                (n)<-[:AGR_SOURCE_OF]-(na:AGRSource {key:'na', kind:'viewer', account_id:'a'}),
                (m)<-[:AGR_SOURCE_OF]-(mb:AGRSource {key:'mb', kind:'viewer', account_id:'b'}),
                (n)<-[:AGR_SOURCE_OF]-(nb:AGRSource {key:'nb', kind:'viewer', account_id:'b'}),
                (h)<-[:AGR_SOURCE_OF]-(ha:AGRSource {key:'ha', kind:'viewer', account_id:'a'}),
                (m)<-[:AGR_SOURCE_OF]-(ma2:AGRSource {key:'ma2', kind:'viewer', account_id:'a'}),
                (ma)-[:AGR_NEXT {step:3, seen_ms:123, job_id:'update'}]->(na),
                (mb)-[:AGR_NEXT]->(nb), (ma2)-[:AGR_NEXT]->(ma),
                (na)-[:AGR_NEXT]->(ha), (na)-[:AGR_NEXT_PENDING]->(ma2), (nb)-[:AGR_NEXT_PAST]->(mb)",
    );
    fixture.query(
        "MATCH (m:AGRMedia {id:'m'}), (n:AGRMedia {id:'n'}), (c:AGRClaim {id:'c1'}),
               (other:AGRClaim {id:'retired'})
         CREATE (text:AGRGeneratedText {id:'earlier', kind:'photo_description', text:'船 café at the harbor',
                   original_capture_date:'2026-08-25'})-[:AGR_TEXT_OF]->(m),
                (video:AGRGeneratedText {id:'video-text', kind:'video_description', text:'waves at dusk'})-[:AGR_TEXT_OF]->(n),
                (video)-[:AGR_OBSERVES {start:0, end:13}]->(frame:AGRVideoFrame {key:'f', media_id:'n', offset_value:7, offset_timescale:2}),
                (c)-[:AGR_SUPPORTED_BY]->(frame),
                (c)-[:AGR_CITES {version:'earlier',field:'description',start:4,end:9,quote:'café'}]->(m),
                (c)-[:AGR_CITES {version:'earlier',field:'capture_date',start:0,end:10,quote:'2026-08-25'}]->(m),
                (c)-[:AGR_CITES {version:'missing',field:'title',start:0,end:4,quote:'Boat'}]->(m),
                (vtitle:AGRGeneratedText {id:'video-title', kind:'video_title', text:'Evening video'})-[:AGR_TEXT_OF]->(n),
                (c)-[:AGR_CITES {version:'video-title',field:'video_title',start:0,end:7,quote:'Evening'}]->(n),
                (c)-[:AGR_CITES {version:'retired',field:'candidate',start:0,end:6,quote:'Harbor'}]->(m),
                (c)-[:AGR_CITES {version:'video-text',field:'observation',start:0,end:5,quote:'waves'}]->(n),
                (c)-[:AGR_SUPERSEDES]->(other)
         SET c.job_id = 'job', c.attempt = 'attempt'",
    );
    assert_eq!(
        db.graph_page(
            request(media("m"), RelationKind::Similarity, Direction::Outgoing, 1),
            None
        )
        .unwrap()
        .value
        .unwrap()
        .similarity,
        Some(SimilarityStatus::Unavailable)
    );
    use agr_domain::graph::{EvidenceGroup, EvidenceItems};
    for id in ["retired", "rejected"] {
        assert_eq!(
            db.graph_evidence(&claim(id), EvidenceGroup::Citations, None)
                .unwrap()
                .value,
            Some(None)
        );
    }
    let evidence = db
        .graph_evidence(&claim("c1"), EvidenceGroup::Citations, None)
        .unwrap()
        .value
        .flatten()
        .unwrap();
    let provenance = evidence.claim.unwrap();
    assert_eq!(provenance.attempt.as_deref(), Some("attempt"));
    assert_eq!(provenance.job.as_deref(), Some("job"));
    let EvidenceItems::Citations(citations) = evidence.items else {
        panic!("missing citations")
    };
    assert_eq!(citations.len(), 6);
    assert!(
        citations
            .iter()
            .any(|cite| cite.field == "video_title" && cite.context.is_some())
    );
    assert!(
        citations
            .iter()
            .any(|cite| cite.field == "candidate" && cite.context.is_some())
    );
    assert!(citations.iter().any(|citation| citation.quote == "café"
        && citation.context == Some(("船 ".into(), " at the harbor".into()))));
    assert!(
        citations
            .iter()
            .any(|citation| citation.field == "capture_date" && citation.context.is_some())
    );
    assert!(
        citations
            .iter()
            .any(|citation| citation.quote == "Boat" && citation.context.is_none())
    );
    assert!(
        citations
            .iter()
            .any(|citation| citation.frame_time == Some((7, 2)))
    );
    for group in [EvidenceGroup::History, EvidenceGroup::Competition] {
        let evidence = db
            .graph_evidence(&claim("c1"), group, None)
            .unwrap()
            .value
            .flatten()
            .unwrap();
        assert!(
            matches!(evidence.items, EvidenceItems::Claims(records) if records[0].id == "retired")
        );
    }
    let mut filtered = request(media("m"), RelationKind::Claim, Direction::Outgoing, 1);
    filtered.filters.categories.insert("event".into());
    let page = db
        .graph_page(filtered.clone(), None)
        .unwrap()
        .value
        .unwrap();
    assert_eq!(page.relationships[0].id, claim("c4"));
    assert!(page.next.is_none());
    filtered.filters.predicates.insert("depicts".into());
    filtered.filters.hide_next = true;
    let availability = db
        .graph_availability(filtered.focus, filtered.filters, None)
        .unwrap()
        .value
        .unwrap();
    assert!(availability.node.is_some());
    assert!(availability.groups.is_empty());
    assert!(availability.hidden_relationships);
    assert!(availability.unfiltered_claims);
    assert_eq!(availability.rejected_decisions[0].id, "rejected");
    fixture.query(
        "MATCH (m:AGRMedia {id:'m'}), (c:AGRClaim {id:'c1'})
         UNWIND range(1,15) AS i
         CREATE (earlier:AGRClaim {id:'version-'+toString(i),effective:false,origin:'ai',predicate:'taken_during'})
                -[:AGR_CLAIM_OF]->(m)
         CREATE (c)-[:AGR_SUPERSEDES]->(earlier)",
    );
    let history = db
        .graph_evidence(&claim("c1"), EvidenceGroup::History, None)
        .unwrap()
        .value
        .flatten()
        .unwrap();
    let history_cursor = history.next.as_ref().unwrap();
    let continuation = db
        .graph_evidence(&claim("c1"), EvidenceGroup::History, Some(history_cursor))
        .unwrap()
        .value
        .flatten()
        .unwrap();
    assert!(matches!(continuation.items, EvidenceItems::Claims(records) if records.len() == 4));
    assert!(continuation.next.is_none());
    assert!(
        db.graph_evidence(
            &claim("c1"),
            EvidenceGroup::Competition,
            Some(history_cursor)
        )
        .unwrap()
        .value
        .is_none()
    );
    assert!(
        fixture
            .browse(6)
            .graph_evidence(&claim("c1"), EvidenceGroup::History, Some(history_cursor))
            .unwrap()
            .value
            .is_none()
    );
    let revision = db.revision().unwrap();
    let coverage = db.graph_coverage().unwrap().value.unwrap();
    assert_eq!(
        coverage,
        Coverage {
            total: 2,
            described: 1,
            waiting: 1,
            photo_index_coverage: Some((0, 1)),
        }
    );
    let out = request(media("m"), RelationKind::Claim, Direction::Outgoing, 1);
    let first = db.graph_page(out.clone(), None).unwrap().value.unwrap();
    let Some(Node::Media(focus)) = first.focus else {
        panic!("missing focus")
    };
    assert_eq!(focus.accounts.len(), 2);
    assert_eq!(focus.analysis, AnalysisState::AwaitingAnalysis);
    assert_eq!(first.relationships[0].id, claim("c1"));
    assert!(
        matches!(&first.relationships[0].details, RelationDetails::Claim { origin, competing: 1, .. } if origin == "owner")
    );
    let cursor = first.next.as_ref().unwrap();
    let mut changed_filters = out.clone();
    changed_filters.filters.categories.insert("event".into());
    assert!(
        db.graph_page(changed_filters, Some(cursor))
            .unwrap()
            .value
            .is_none()
    );
    let mut root_exception = request(
        entity("event"),
        RelationKind::Claim,
        Direction::Outgoing,
        12,
    );
    root_exception.filters.categories.insert("place".into());
    assert!(
        db.graph_page(root_exception.clone(), None)
            .unwrap()
            .value
            .unwrap()
            .relationships
            .is_empty()
    );
    root_exception.root = Some(entity("place"));
    assert_eq!(
        db.graph_page(root_exception, None)
            .unwrap()
            .value
            .unwrap()
            .relationships[0]
            .id,
        claim("c3")
    );
    let second = db
        .graph_page(out.clone(), Some(cursor))
        .unwrap()
        .value
        .unwrap();
    assert_eq!(second.relationships[0].id, claim("c2"));
    assert!(matches!(
        second.relationships[0].details,
        RelationDetails::Claim {
            provisional: true,
            ..
        }
    ));
    let third = db
        .graph_page(out.clone(), second.next.as_ref())
        .unwrap()
        .value
        .unwrap();
    assert_eq!(third.relationships[0].id, claim("c4"));
    assert!(third.next.is_none());
    assert!(
        db.graph_page(
            request(media("n"), RelationKind::Claim, Direction::Outgoing, 1),
            Some(cursor)
        )
        .unwrap()
        .value
        .is_none()
    );
    assert!(
        fixture
            .browse(6)
            .graph_page(out.clone(), Some(cursor))
            .unwrap()
            .value
            .is_none()
    );

    let event = db
        .graph_page(
            request(
                entity("event"),
                RelationKind::Claim,
                Direction::Outgoing,
                12,
            ),
            None,
        )
        .unwrap()
        .value
        .unwrap();
    let relation = &event.relationships[0];
    assert_eq!(relation.id, claim("c3"));
    assert_eq!(relation.from, entity("event"));
    assert_eq!(relation.to, entity("place"));
    let Some(Node::Entity(place)) = event.neighbors.first() else {
        panic!("missing place")
    };
    let Some(Node::Entity(same)) = third.neighbors.first() else {
        panic!("missing distinct place")
    };
    assert_eq!(place.text, same.text);
    assert_ne!(place.key, same.key);
    let incoming = db
        .graph_page(
            request(
                entity("event"),
                RelationKind::Claim,
                Direction::Incoming,
                12,
            ),
            None,
        )
        .unwrap()
        .value
        .unwrap();
    assert_eq!(
        incoming
            .relationships
            .iter()
            .map(|r| r.id.clone())
            .collect::<Vec<_>>(),
        [claim("c1"), claim("c2")]
    );

    let next = db
        .graph_page(
            request(
                media("m"),
                RelationKind::ObservedNext,
                Direction::Outgoing,
                12,
            ),
            None,
        )
        .unwrap()
        .value
        .unwrap();
    assert_eq!(next.neighbors.len(), 1);
    assert_eq!(next.relationships.len(), 2);
    assert_eq!(next.relationships[0].to, media("n"));
    assert!(matches!(
        &next.relationships[0].details,
        RelationDetails::ObservedNext {
            step: Some(3),
            seen_ms: Some(123),
            ..
        }
    ));
    assert_ne!(next.relationships[0].id, next.relationships[1].id);
    let reverse = db
        .graph_page(
            request(
                media("n"),
                RelationKind::ObservedNext,
                Direction::Incoming,
                12,
            ),
            None,
        )
        .unwrap()
        .value
        .unwrap();
    assert_eq!(next.relationships, reverse.relationships);
    let gap = db
        .graph_page(
            request(
                media("n"),
                RelationKind::ObservedNext,
                Direction::Outgoing,
                12,
            ),
            None,
        )
        .unwrap()
        .value
        .unwrap();
    assert!(gap.relationships.is_empty());
    // An observed link needs both of its account's copies. Account b's link
    // stays when only account a moved the item.
    fixture.query("MATCH (c:AGRCopy {key: 'n:a'}) SET c.historical = true");
    let observed = |db: &Browse| {
        let focus = request(
            media("m"),
            RelationKind::ObservedNext,
            Direction::Outgoing,
            12,
        );
        db.graph_page(focus, None).unwrap().value.unwrap()
    };
    let current = observed(&db);
    assert_eq!(current.relationships.len(), 1);
    let kept = &current.relationships[0].id;
    let moved = next.relationships.iter().find(|r| r.id != *kept).unwrap();
    let mut shown = fixture.browse(5);
    shown.historical = true;
    assert_eq!(observed(&shown).relationships, next.relationships);
    for (db, relation, found) in [
        (&db, kept, true),
        (&db, &moved.id, false),
        (&shown, &moved.id, true),
    ] {
        let evidence = db
            .graph_evidence(relation, EvidenceGroup::Citations, None)
            .unwrap();
        assert_eq!(evidence.value.flatten().is_some(), found);
    }
    // 'h' is historical, so a link to it shows only with the filter on.
    fixture.query("MATCH (h:AGRMedia {id: 'h'}) CREATE (:AGRCopy {key: 'h:a', account_id: 'a', media_id: 'h', historical: true})-[:AGR_COPY_OF]->(h)");
    let focus = request(
        media("n"),
        RelationKind::ObservedNext,
        Direction::Outgoing,
        12,
    );
    for (db, links) in [(&db, 0), (&shown, 1)] {
        let page = db.graph_page(focus.clone(), None).unwrap().value.unwrap();
        assert_eq!(page.relationships.len(), links);
    }
    fixture.query("MATCH (c:AGRCopy {key: 'h:a'}) DETACH DELETE c");
    fixture.query("MATCH (c:AGRCopy) REMOVE c.historical");
    assert!(matches!(
        gap.focus,
        Some(Node::Media(MediaNode {
            analysis: AnalysisState::AwaitingDescription,
            ..
        }))
    ));
    let missing = db
        .graph_page(
            request(
                media("missing"),
                RelationKind::Claim,
                Direction::Outgoing,
                12,
            ),
            None,
        )
        .unwrap()
        .value
        .unwrap();
    assert!(missing.focus.is_none());
    assert!(missing.relationships.is_empty());
    assert_eq!(db.revision().unwrap(), revision);
    fixture.query("MATCH (l:AGRLibrary {key:'library'}) SET l.revision = l.revision + 1");
    assert!(db.graph_page(out, Some(cursor)).unwrap().value.is_none());
    assert!(
        db.graph_evidence(&claim("c1"), EvidenceGroup::History, Some(history_cursor))
            .unwrap()
            .value
            .is_none()
    );

    fixture.query("MATCH (m:AGRMedia {id:'n'}), (subject:AGRClaimValue {key:'same'}), (value:AGRClaimValue {key:'place'})
        UNWIND range(0,25) AS i
        CREATE (c:AGRClaim {id:'high-'+right('00'+toString(i),2), effective:true, origin:'ai', predicate:'took_place_at'})
        CREATE (c)-[:AGR_CLAIM_OF]->(m), (c)-[:AGR_CLAIM_SUBJECT]->(subject), (c)-[:AGR_CLAIM_VALUE]->(value)");
    let high_degree = request(
        entity("same"),
        RelationKind::Claim,
        Direction::Outgoing,
        usize::MAX,
    );
    let first = db
        .graph_page(high_degree.clone(), None)
        .unwrap()
        .value
        .unwrap();
    assert_eq!(first.relationships.len(), agr_domain::graph::MAX_PAGE_SIZE);
    assert_eq!(first.neighbors.len(), 1);
    let tail = db
        .graph_page(high_degree, first.next.as_ref())
        .unwrap()
        .value
        .unwrap();
    assert_eq!(
        tail.relationships
            .iter()
            .map(|r| r.id.clone())
            .collect::<Vec<_>>(),
        [claim("high-24"), claim("high-25")]
    );
    assert!(tail.next.is_none());

    // The merge leaves the viewer occurrences attached to the retained media.
    // The old canonical focus must disappear and same-media Next edges are suppressed.
    fixture.query(
        "MATCH (kept:AGRMedia {id:'m'}), (merged:AGRMedia {id:'n'})
         MATCH (source:AGRSource)-[ownership:AGR_SOURCE_OF]->(merged)
         MERGE (source)-[:AGR_SOURCE_OF]->(kept)
         DELETE ownership
         WITH DISTINCT merged
         DETACH DELETE merged
         WITH count(*) AS merged
         MATCH (l:AGRLibrary {key:'library'}) SET l.revision = l.revision + merged",
    );
    let merged = db
        .graph_availability(media("n"), Filters::default(), None)
        .unwrap()
        .value
        .unwrap();
    assert!(merged.node.is_none());
    let kept = db
        .graph_page(
            request(
                media("m"),
                RelationKind::ObservedNext,
                Direction::Outgoing,
                12,
            ),
            None,
        )
        .unwrap()
        .value
        .unwrap();
    assert!(kept.focus.is_some());
    assert!(kept.relationships.is_empty());

    fixture.query(
        "MATCH (m:AGRMedia {id:'m'})
         DETACH DELETE m
         WITH count(*) AS removed
         MATCH (l:AGRLibrary {key:'library'}) SET l.revision = l.revision + removed",
    );
    let removed = db
        .graph_availability(media("m"), Filters::default(), None)
        .unwrap()
        .value
        .unwrap();
    assert!(removed.node.is_none());
    let removed_evidence = db
        .graph_evidence(&claim("c1"), EvidenceGroup::Citations, None)
        .unwrap()
        .value
        .unwrap();
    assert!(removed_evidence.is_none());
    assert_eq!(db.graph_coverage().unwrap().value.unwrap().total, 0);
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance"]
fn disposable_neo4j_expands_concepts() {
    use agr_domain::graph::{EvidenceGroup, EvidenceItems};
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    fixture.query("DROP INDEX agr_photo_vector_dinov2");
    fixture.query(
        "CREATE (:AGRAccount {id:'a', address:'a@example.invalid'})
         WITH 1 AS seed UNWIND [
            {id:'p1', found:[['depicts','thing','Oak'], ['depicts','thing','maple'], ['has_theme','theme','sky']]},
            {id:'p2', found:[['depicts','thing','fern']]},
            {id:'p3', found:[['depicts','thing','oak','rejected'], ['taken_during','event','oak'], ['depicts','people','people']]},
            {id:'p4', old:true, found:[['depicts','thing','rose']]},
            {id:'p5', found:[['depicts','thing','oak'], ['depicts','people','Mina']]}
         ] AS item
         CREATE (m:AGRMedia {id:item.id, filename:item.id, kind:'photo', historical:coalesce(item.old, false)})
         CREATE (:AGRCopy {key:item.id + ':a', account_id:'a', media_id:item.id, historical:coalesce(item.old, false)})
             -[:AGR_COPY_OF]->(m)
         WITH m, item UNWIND item.found AS f
         CREATE (c:AGRClaim {id:item.id + '-' + f[2] + ':' + f[1], media_id:item.id, predicate:f[0], origin:'ai', effective:true,
             rejected:f[3] = 'rejected'})-[:AGR_CLAIM_OF]->(m)
         CREATE (c)-[:AGR_CLAIM_VALUE]->(:AGRClaimValue {key:c.id, kind:f[1], text:f[2]})
         CREATE (c)-[:AGR_CITES {version:c.id, field:'description', start:0, end:3, quote:f[2]}]->(m)",
    );
    fixture.query(
        "UNWIND [['oak','tree'], ['maple','tree'], ['fern','plant'], ['rose','flower'], ['heron','bird']] AS row
         CREATE (:AGRConceptLabel {label:row[0], concept:row[1], origin:'ai'})",
    );
    fixture.label_values();
    let db = fixture.browse(5);
    let concept = |id: &str| NodeId::Concept(id.into());
    let name = |id: &NodeId| match id {
        NodeId::Media(id) | NodeId::Entity(id) => id.clone(),
        NodeId::Concept(id) => format!("#{id}"),
    };
    let show = |db: &Browse, focus: &NodeId, direction| {
        let request = request(focus.clone(), RelationKind::Concept, direction, 2);
        let mut lines = vec![];
        let mut cursor = None;
        loop {
            let page = db.graph_page(request.clone(), cursor.as_ref());
            let page = page.unwrap().value.unwrap();
            assert_eq!(page.focus.unwrap().id(), *focus);
            for line in &page.relationships {
                let RelationDetails::Concept { label } = &line.details else {
                    panic!("not a concept line")
                };
                let label = label.as_deref().unwrap_or("");
                lines.push(
                    format!("{} {} {label}", name(&line.from), name(&line.to))
                        .trim_end()
                        .to_owned(),
                );
            }
            let ends: BTreeSet<_> = page.neighbors.iter().map(Node::id).collect();
            assert!(page.relationships.iter().all(|line| {
                line.from == *focus && ends.contains(&line.to) || ends.contains(&line.from)
            }));
            cursor = page.next;
            if cursor.is_none() {
                return lines;
            }
        }
    };
    let (up, down) = (Direction::Outgoing, Direction::Incoming);
    let oak = entity("p1-Oak:thing");
    assert_eq!(show(&db, &oak, up), ["p1-Oak:thing #tree"]);
    assert_eq!(
        show(&db, &entity("p3-people:people"), up),
        ["p3-people:people #people"]
    );
    for other in ["p1-sky:theme", "p3-oak:event", "p5-Mina:people"] {
        assert!(show(&db, &entity(other), up).is_empty(), "{other}");
    }
    assert!(show(&db, &media("p1"), up).is_empty());
    assert_eq!(show(&db, &concept("tree"), up), ["#tree #plant"]);
    assert!(show(&db, &concept("plant"), up).is_empty());
    // Flowers have only a historical item. A photo with two labels has one line.
    let plants = [
        "#tree #plant",
        "p1 #plant maple",
        "p2 #plant fern",
        "p5 #plant oak",
    ];
    assert_eq!(show(&db, &concept("plant"), down), plants);
    assert_eq!(
        show(&db, &concept("tree"), down),
        ["p1 #tree maple", "p5 #tree oak"]
    );
    assert_eq!(show(&db, &concept("people"), down), ["p3 #people people"]);
    let mut shown = fixture.browse(5);
    shown.historical = true;
    assert_eq!(
        show(&shown, &concept("plant"), down),
        [
            "#flower #plant",
            "#tree #plant",
            "p1 #plant maple",
            "p2 #plant fern",
            "p4 #plant rose",
            "p5 #plant oak"
        ]
    );
    // Reading items in order gives the same page as reading labels.
    let page = request(concept("plant"), RelationKind::Concept, down, 12);
    let read = |scan| {
        let statement = statement(&page, false, scan).unwrap();
        db.query(&statement, page_parameters(&page, None)).unwrap()
    };
    assert_eq!(read(true).len(), 4);
    assert_eq!(read(true), read(false));

    let available = |focus: NodeId, filters: Filters| {
        let read = db.graph_availability(focus, filters, None).unwrap();
        read.value.unwrap()
    };
    let groups = available(concept("tree"), Filters::default()).groups;
    let expected = [
        ((RelationKind::Concept, up), 1),
        ((RelationKind::Concept, down), 2),
    ];
    assert_eq!(groups, expected);
    let hidden = Filters {
        hide_concepts: true,
        ..Filters::default()
    };
    let filtered = available(concept("tree"), hidden);
    assert!(filtered.groups.is_empty() && filtered.hidden_relationships);

    let evidence = |from: NodeId, to: &str| {
        let id = RelationId::Concept {
            from,
            concept: to.into(),
        };
        let read = db.graph_evidence(&id, EvidenceGroup::Citations, None);
        let page = read.unwrap().value.unwrap()?;
        assert_eq!(page.relationship.id, id);
        assert_eq!(page.endpoints.len(), 2);
        Some(page)
    };
    let photo = evidence(media("p1"), "plant").unwrap();
    assert_eq!(photo.claim.unwrap().id, "p1-maple:thing");
    let EvidenceItems::Citations(citations) = photo.items else {
        panic!("missing citations")
    };
    assert_eq!(citations[0].quote, "maple");
    assert!(evidence(oak, "tree").unwrap().claim.is_none());
    assert!(evidence(concept("tree"), "plant").is_some());
    assert!(evidence(concept("tree"), "animal").is_none());
    assert!(evidence(media("p3"), "tree").is_none());
}

#[test]
#[ignore = "requires a disposable Neo4j instance and 100,000 synthetic items"]
fn disposable_neo4j_measures_graph_pages() {
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    fixture.query(
        "CREATE (:AGRAccount {id:'scale', address:'scale@example.invalid'}),
        (:AGRClaimValue {key:'shared', kind:'place', text:'Harbor'}),
        (:AGRClaimValue {key:'hidden', kind:'event', text:'Harbor'})",
    );
    for chunk in 0..20 {
        let first = 5000 * chunk;
        fixture.query(&format!(
            "MATCH (shared:AGRClaimValue {{key:'shared'}}), (hidden:AGRClaimValue {{key:'hidden'}})
             UNWIND range({first}, {}) AS i
             CREATE (m:AGRMedia {{id:'media-'+toString(i), kind:'photo', filename:'synthetic.jpg',
                 capture_ms:i, owner_title:'Harbor'}})
             CREATE (:AGRCopy {{key:m.id+':scale', account_id:'scale', media_id:m.id}})-[:AGR_COPY_OF]->(m)
             CREATE (:AGRSource {{key:'source-'+toString(i), kind:'viewer', account_id:'scale'}})-[:AGR_SOURCE_OF]->(m)
             CREATE (c:AGRClaim {{id:'claim-'+toString(i), effective:true, origin:'ai', predicate:'taken_at'}})
                   -[:AGR_CLAIM_OF]->(m),
                    (c)-[:AGR_CLAIM_VALUE]->(shared)
             WITH m, i, hidden, 'thing ' + toString(i % 20000) AS label
             CREATE (thing:AGRClaim {{id:'thing-'+toString(i), effective:true, origin:'ai', predicate:'depicts'}})-[:AGR_CLAIM_OF]->(m)
             CREATE (thing)-[:AGR_CLAIM_VALUE]->(:AGRClaimValue {{key:thing.id, kind:'thing', text:label, label:label}})
             MERGE (p:AGRConceptLabel {{label:label}})
             ON CREATE SET p.origin = 'ai', p.concept = CASE WHEN i % 2000 = 0 THEN 'art' WHEN i % 2 = 0 THEN 'tree' ELSE 'bird' END
             WITH m, i, hidden
             WHERE i % 2 = 0
             CREATE (hiddenClaim:AGRClaim {{id:'hidden-'+toString(i), effective:true, origin:'ai', predicate:'taken_during'}})
                   -[:AGR_CLAIM_OF]->(m),
                    (hiddenClaim)-[:AGR_CLAIM_VALUE]->(hidden)",
            first + 4999,
        ));
        fixture.query(&format!(
            "UNWIND range({first}, {}) AS i
             MATCH (a:AGRSource {{key:'source-'+toString(i)}}), (b:AGRSource {{key:'source-'+toString(i+1)}})
             CREATE (a)-[:AGR_NEXT {{step:i}}]->(b)",
            (first + 4999).min(99998),
        ));
    }
    let db = fixture.browse(1);
    let page_request = request(
        entity("shared"),
        RelationKind::Claim,
        Direction::Incoming,
        12,
    );
    let next_request = request(
        media("media-0"),
        RelationKind::ObservedNext,
        Direction::Outgoing,
        12,
    );
    for attempt in 0..4 {
        let start = std::time::Instant::now();
        let first = db
            .graph_page(page_request.clone(), None)
            .unwrap()
            .value
            .unwrap();
        let initial = start.elapsed();
        let start = std::time::Instant::now();
        let next = db
            .graph_page(page_request.clone(), first.next.as_ref())
            .unwrap()
            .value
            .unwrap();
        let continuation = start.elapsed();
        let start = std::time::Instant::now();
        let observation = db
            .graph_page(next_request.clone(), None)
            .unwrap()
            .value
            .unwrap();
        let observed = start.elapsed();
        assert_eq!(first.relationships.len(), 12);
        assert_eq!(next.relationships.len(), 12);
        assert!(
            first
                .relationships
                .iter()
                .all(|edge| !next.relationships.contains(edge))
        );
        assert_eq!(observation.relationships[0].to, media("media-1"));
        eprintln!(
            "graph trial {attempt}: entity first {initial:?}, continuation {continuation:?}, observed Next {observed:?}"
        );
    }
    // Many labels, ten labels, and none.
    for id in ["plant", "art", "car"] {
        let focus = NodeId::Concept(id.into());
        let request = request(
            focus.clone(),
            RelationKind::Concept,
            Direction::Incoming,
            12,
        );
        for attempt in 0..4 {
            let start = std::time::Instant::now();
            let first = db.graph_page(request.clone(), None).unwrap().value.unwrap();
            let initial = start.elapsed();
            assert_eq!(first.relationships.len(), if id == "car" { 0 } else { 12 });
            let start = std::time::Instant::now();
            if first.next.is_some() {
                db.graph_page(request.clone(), first.next.as_ref()).unwrap();
            }
            let continuation = start.elapsed();
            let start = std::time::Instant::now();
            db.graph_availability(focus.clone(), Filters::default(), None)
                .unwrap();
            eprintln!(
                "concept {id} {attempt}: first {initial:?}, continuation {continuation:?}, availability {:?}",
                start.elapsed()
            );
        }
    }
    let query = statement(&page_request, false, false).unwrap();
    let mut params = page_parameters(&page_request, None);
    params["historical"] = json!(false);
    let (plan, result_bytes) = fixture.with_store(|store| {
        let plan = store.profile_fixture(&query, params.clone());
        let rows = store.select(&query, params).unwrap();
        (plan, serde_json::to_vec(&rows).unwrap().len())
    });
    fn bounded(plan: &Value) -> bool {
        (plan["operatorType"]
            .as_str()
            .is_some_and(|name| name.starts_with("Top") || name.starts_with("Limit"))
            && plan["records"].as_u64() == Some(13))
            || plan["children"]
                .as_array()
                .is_some_and(|children| children.iter().any(bounded))
    }
    assert_eq!(plan["records"].as_u64(), Some(13));
    assert!(bounded(&plan));

    fn plan_counts(plan: &Value) -> (u64, u64) {
        let records = plan["records"].as_u64().unwrap_or_default();
        let hits = plan["dbHits"].as_u64().unwrap_or_default();
        plan["children"]
            .as_array()
            .into_iter()
            .flatten()
            .map(plan_counts)
            .fold((records, hits), |(most, total), (count, hits)| {
                (most.max(count), total + hits)
            })
    }
    let (peak_operator_rows, total_db_hits) = plan_counts(&plan);
    eprintln!(
        "claim page plan: at most {peak_operator_rows} rows from one operator, {total_db_hits} DB hits, {result_bytes} bytes of relationship values"
    );
}
