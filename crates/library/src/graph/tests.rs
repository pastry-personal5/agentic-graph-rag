use super::*;
use crate::import_fixture::FixtureLibrary;

fn request(focus: NodeId, kind: RelationKind, direction: Direction, size: usize) -> Request {
    Request {
        focus,
        kind,
        direction,
        size,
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
    let revision = db.revision().unwrap();
    let coverage = db.graph_coverage().unwrap().value.unwrap();
    assert_eq!(
        coverage,
        Coverage {
            total: 2,
            described: 1,
            waiting: 1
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
}
