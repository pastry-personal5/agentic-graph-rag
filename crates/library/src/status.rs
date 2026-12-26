//! Committed local coverage, aggregated once per canonical item and account.

use crate::{Failure, analysis, browse::Browse, similarity};
use agr_domain::{
    media::{THUMBNAIL_BYTES, THUMBNAIL_RECIPE},
    status::{AccountCoverage, AggregateRow, Counts, Snapshot},
};
use serde_json::json;
use std::collections::HashMap;

impl Browse {
    /// Call under the revision-consistent read fence. Results are independent
    /// of Browse's current account, date filter, and selection.
    pub fn status_coverage(&self) -> Result<Snapshot, Failure> {
        let embedding = similarity::current_embedding("m", "e");
        let evidence = analysis::DESCRIBED;
        let waiting = analysis::WAITING;
        let thumbnail = similarity::COMPATIBLE_THUMBNAIL;
        let rows = self.query(
            &format!(
                "CALL () {{
                     MATCH (m:AGRMedia) RETURN m, 0 AS pending_flag
                     UNION ALL
                     MATCH (w:AGRPlaceWork)
                     MATCH (m:AGRMedia {{id:w.item,place_input:w.revision}})
                     RETURN m, 1 AS pending_flag
                 }}
                 WITH m, max(pending_flag) > 0 AS pending
                 WHERE m.kind IN ['photo','video'] AND NOT coalesce(m.historical,false)
                 WITH m, pending, coalesce({evidence},false) AS evidence,
                    coalesce({waiting},false) AS analysis_waiting,
                    coalesce({thumbnail},false) AS thumbnail,
                    m.kind = 'photo' AS photo,
                    EXISTS {{ MATCH (m)<-[:AGR_EMBEDDING_OF]-(e:AGRPhotoEmbeddingDinov2)
                        WHERE {embedding} }} AS embedding,
                    coalesce(m.owner_title, head(COLLECT {{
                        MATCH (g:AGRGeneratedText {{id:m.current_title_id}}) RETURN g.text
                    }}), '') AS title,
                    coalesce(m.owner_description, head(COLLECT {{
                        MATCH (g:AGRGeneratedText {{id:m.current_description_id}}) RETURN g.text
                    }}), '') AS description,
                    coalesce(m.owner_place, CASE WHEN m.capture_place_revision = m.place_input
                        THEN m.capture_place END, '') AS place,
                    COLLECT {{
                        MATCH (m)<-[:AGR_COPY_OF]-(c:AGRCopy)
                        WHERE c.account_id IS NOT NULL AND NOT coalesce(c.historical,false)
                        RETURN DISTINCT c.account_id
                    }} AS accounts
                 WITH m, evidence, analysis_waiting, thumbnail, photo, accounts,
                    photo AND embedding AS indexed,
                    trim(title) <> '' AND trim(description) <> '' AND (photo OR evidence) AS texts,
                    CASE WHEN trim(place) <> '' THEN 'saved'
                         WHEN pending THEN 'pending'
                         WHEN m.place_input IS NOT NULL AND m.capture_place_revision = m.place_input THEN 'unavailable'
                         WHEN m.place_input IS NOT NULL AND m.capture_place_skipped_input = m.place_input THEN 'skipped'
                         ELSE 'unknown' END AS place_state,
                    evidence AND NOT analysis_waiting AS analyzed
                 WITH m, photo, indexed, texts, place_state, analyzed, accounts, thumbnail,
                    evidence AND analysis_waiting AS analysis_eligible,
                    texts AND place_state IN ['saved','unavailable','skipped'] AS described,
                    COUNT {{
                        MATCH (m)<-[:AGR_CLAIM_OF]-(c:AGRClaim {{effective:true}})-[:AGR_CLAIM_VALUE]->(v:AGRClaimValue)
                        WHERE c.origin IN ['ai','review'] AND NOT coalesce(c.rejected,false)
                        OPTIONAL MATCH (c)-[:AGR_CLAIM_SUBJECT]->(subject:AGRClaimValue)
                        RETURN DISTINCT subject.key,c.predicate,v.key
                    }} AS analysis_triples,
                    COUNT {{
                        MATCH (m)<-[:AGR_CLAIM_OF]-(c:AGRClaim {{effective:true}})-[:AGR_CLAIM_VALUE]->(v:AGRClaimValue)
                        WHERE c.origin IN ['ai','review'] AND NOT coalesce(c.rejected,false)
                            AND EXISTS {{ (c)-[:AGR_CITES_WEB]->() }}
                        OPTIONAL MATCH (c)-[:AGR_CLAIM_SUBJECT]->(subject:AGRClaimValue)
                        RETURN DISTINCT subject.key,c.predicate,v.key
                    }} AS web_triples,
                    analyzed AND NOT EXISTS {{
                        MATCH (m)<-[:AGR_CLAIM_OF]-(c:AGRClaim {{effective:true}})-[:AGR_CLAIM_VALUE]->(:AGRClaimValue)
                        WHERE NOT coalesce(c.rejected,false)
                    }} AS zero_triples
                 UNWIND accounts + [null] AS account
                 WITH account, photo, indexed, texts, place_state, analyzed, thumbnail,
                    analysis_eligible, described, zero_triples, analysis_triples, web_triples,
                    EXISTS {{ MATCH (m)<-[:AGR_SOURCE_OF]-(s:AGRSource)
                        WHERE (account IS NULL OR s.account_id = account) AND coalesce(s.kind,'takeout') = 'takeout' }} AS imported,
                    EXISTS {{ MATCH (m)<-[:AGR_SOURCE_OF]-(s:AGRSource)
                        WHERE (account IS NULL OR s.account_id = account) AND s.kind = 'viewer' }} AS updated
                 WITH account, count(*) AS total,
                     count(CASE WHEN photo THEN 1 END) AS photos,
                     count(CASE WHEN NOT described OR NOT analyzed OR (photo AND NOT indexed) THEN 1 END) AS waiting,
                     count(CASE WHEN described THEN 1 END) AS described,
                     count(CASE WHEN analyzed THEN 1 END) AS analyzed,
                     sum(analysis_triples) AS analysis_triples,
                     sum(web_triples) AS web_triples,
                     count(CASE WHEN indexed THEN 1 END) AS indexed,
                     count(CASE WHEN NOT texts THEN 1 END) AS missing_text,
                     count(CASE WHEN place_state = 'saved' THEN 1 END) AS saved_place,
                     count(CASE WHEN place_state = 'unavailable' THEN 1 END) AS unavailable_place,
                     count(CASE WHEN place_state = 'skipped' THEN 1 END) AS skipped_place,
                     count(CASE WHEN place_state = 'pending' THEN 1 END) AS pending_place,
                     count(CASE WHEN place_state = 'unknown' THEN 1 END) AS unknown_place,
                     count(CASE WHEN analysis_eligible THEN 1 END) AS analysis_eligible,
                     count(CASE WHEN zero_triples THEN 1 END) AS zero_triples,
                     count(CASE WHEN photo AND NOT indexed AND thumbnail THEN 1 END) AS index_eligible,
                     count(CASE WHEN imported AND NOT updated THEN 1 END) AS import_only,
                     count(CASE WHEN updated AND NOT imported THEN 1 END) AS update_only,
                     count(CASE WHEN imported AND updated THEN 1 END) AS both,
                     count(CASE WHEN NOT imported AND NOT updated THEN 1 END) AS unknown_source
                 RETURN {{account:account, counts:{{
                     total:total, photos:photos, waiting:waiting, described:described, analyzed:analyzed, analysis_triples:analysis_triples, web_search_triples:web_triples, indexed:indexed, missing_text:missing_text, saved_place:saved_place, unavailable_place:unavailable_place, skipped_place:skipped_place, pending_place:pending_place, unknown_place:unknown_place, analysis_eligible:analysis_eligible, zero_triples:zero_triples, index_eligible:index_eligible, import_only:import_only, update_only:update_only, both:both, unknown_source:unknown_source
                 }}}} AS result"
            ),
            json!({"recipe":THUMBNAIL_RECIPE,"max_bytes":THUMBNAIL_BYTES}),
        )?;
        let mut unique = Counts::default();
        let mut by_account = HashMap::new();
        for row in rows {
            let row: AggregateRow =
                serde_json::from_value(row[0].clone()).map_err(|_| Failure::Protocol)?;
            if let Some(account) = row.account {
                by_account.insert(account, row.counts);
            } else {
                unique = row.counts;
            }
        }
        for row in self.query(
            "MATCH (a:AGRSource {kind:'viewer'})-[r:AGR_NEXT]->(b:AGRSource {kind:'viewer'})
             WHERE a.account_id = b.account_id
             WITH a.account_id AS account, count(r) AS transitions
             RETURN [account, transitions] AS result",
            json!({}),
        )? {
            let (account, transitions): (String, u64) =
                serde_json::from_value(row[0].clone()).map_err(|_| Failure::Protocol)?;
            by_account.entry(account).or_default().next_transitions = transitions;
        }
        let accounts = self.query(
            "MATCH (a:AGRAccount)
             OPTIONAL MATCH (i:AGRImport {account_id:a.id})
             WHERE i.inventory_revision IS NOT NULL AND i.inventory_photos IS NOT NULL
                 AND i.inventory_videos IS NOT NULL AND i.inventory_other IS NOT NULL
                 AND i.inventory_scanned_ms IS NOT NULL
             WITH a,i ORDER BY i.inventory_revision DESC,i.id DESC
             WITH a,head(collect(i)) AS latest
             RETURN a {.id,.address,imported:coalesce(a.imported,false),counts:$empty,
                 takeout:CASE WHEN latest IS NULL THEN null ELSE {
                     counts:{photos:latest.inventory_photos,videos:latest.inventory_videos,other:latest.inventory_other},
                     scanned_ms:latest.inventory_scanned_ms
                 } END} AS result ORDER BY a.address,a.id",
            json!({"empty":Counts::default()}),
        )?;
        let accounts = accounts
            .into_iter()
            .map(|row| {
                let mut account: AccountCoverage =
                    serde_json::from_value(row[0].clone()).map_err(|_| Failure::Protocol)?;
                account.counts = by_account.remove(&account.id).unwrap_or_default();
                Ok(account)
            })
            .collect::<Result<Vec<_>, Failure>>()?;
        unique.next_transitions = accounts
            .iter()
            .map(|account| account.counts.next_transitions)
            .sum();
        Ok(Snapshot { unique, accounts })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import_fixture::FixtureLibrary;
    use agr_domain::similarity::{ARTIFACT_DIGEST, DIMENSIONS, PROFILE};

    #[test]
    #[ignore = "requires a fresh disposable Neo4j instance"]
    fn disposable_neo4j_reads_status_coverage() {
        let fixture = FixtureLibrary::new();
        fixture.initialize();
        let empty = fixture.browse(1).status_coverage().unwrap();
        assert_eq!(empty.unique, Counts::default());
        assert!(empty.accounts.is_empty());

        fixture.query(
            "CREATE (:AGRAccount {id:'a',key:'a',address:'a@example.invalid',imported:true}),
                    (:AGRAccount {id:'b',key:'b',address:'b@example.invalid',imported:true}),
                    (:AGRAccount {id:'empty',key:'empty',address:'empty@example.invalid'})
             WITH 1 AS seed
             UNWIND [
                {id:'shared',kind:'photo',accounts:['a','b'],texts:true,place:'settled',analyzed:true},
                {id:'pending',kind:'photo',accounts:['a'],texts:true,place:'pending',analyzed:true},
                {id:'old-video',kind:'video',accounts:['a'],texts:false,place:'unknown',analyzed:false},
                {id:'video',kind:'video',accounts:['b'],texts:true,place:'skipped',analyzed:true},
                {id:'bare',kind:'photo',accounts:['b'],texts:false,place:'unknown',analyzed:false}
             ] AS item
             CREATE (m:AGRMedia {id:item.id,kind:item.kind,photo_input:item.id,place_input:item.id})
             FOREACH (_ IN CASE WHEN item.texts THEN [1] ELSE [] END |
                SET m.current_title_id=item.id+'-title', m.current_description_id=item.id+'-desc',
                    m.owner_title='Title',m.owner_description='Description',m.described_input=item.id)
             FOREACH (_ IN CASE WHEN item.analyzed THEN [1] ELSE [] END |
                SET m.analyzed_description_id=m.current_description_id)
             FOREACH (_ IN CASE WHEN item.place='settled' THEN [1] ELSE [] END |
                SET m.capture_place_revision=item.id)
             FOREACH (_ IN CASE WHEN item.place='skipped' THEN [1] ELSE [] END |
                SET m.capture_place_skipped_input=item.id)
             FOREACH (_ IN CASE WHEN item.place='pending' THEN [1] ELSE [] END |
                CREATE (:AGRPlaceWork {key:'pending',job_id:'test',item:m.id,revision:m.place_input}))
             FOREACH (account IN item.accounts |
                CREATE (:AGRCopy {key:item.id+':'+account,account_id:account,media_id:m.id})-[:AGR_COPY_OF]->(m))
             RETURN count(m)",
        );
        fixture.query(
            "MATCH (m:AGRMedia {id:'video'})
             CREATE (t:AGRGeneratedText {id:m.current_title_id,source_digest:m.photo_input})-[:AGR_TEXT_OF]->(m),
                    (d:AGRGeneratedText {id:m.current_description_id,source_digest:m.photo_input,frames:1})-[:AGR_TEXT_OF]->(m),
                    (d)-[:AGR_OBSERVES]->(:AGRVideoFrame {key:'video-frame', media_id:m.id,rendition:m.photo_input})",
        );
        fixture.query(&format!(
            "MATCH (m:AGRMedia) WHERE m.kind='photo'
             SET m.thumbnail=repeat('a',64),m.thumbnail_bytes=10,m.thumbnail_recipe={THUMBNAIL_RECIPE}
             WITH m WHERE m.id IN ['pending','bare']
             CREATE (:AGRPhotoEmbeddingDinov2 {{media_id:m.id, current:true, thumbnail:m.thumbnail,
                 bytes:m.thumbnail_bytes,recipe:m.thumbnail_recipe,profile:'{PROFILE}',artifact:'{ARTIFACT_DIGEST}',
                 dimensions:{DIMENSIONS},metric:'cosine'}})-[:AGR_EMBEDDING_OF]->(m)"
        ).replace("repeat('a',64)", &format!("'{}'", "a".repeat(64))));
        fixture.query(
            "MATCH (m:AGRMedia {id:'shared'})
             CREATE (:AGRSource {key:'shared-a',account_id:'a',kind:'takeout'})-[:AGR_SOURCE_OF]->(m),
                    (:AGRSource {key:'shared-b',account_id:'b',kind:'viewer'})-[:AGR_SOURCE_OF]->(m),
                    (:AGRSource {key:'shared-a-viewer',account_id:'a',kind:'viewer'})-[:AGR_SOURCE_OF]->(m)"
        );
        fixture.query(
            "MATCH (a:AGRSource {key:'shared-a-viewer'}), (b:AGRSource {key:'shared-b'}),
                   (m:AGRMedia {id:'shared'})
             CREATE (a2:AGRSource {key:'shared-a-second',account_id:'a',kind:'viewer'})-[:AGR_SOURCE_OF]->(m),
                    (b2:AGRSource {key:'shared-b-second',account_id:'b',kind:'viewer'})-[:AGR_SOURCE_OF]->(m),
                    (b3:AGRSource {key:'shared-b-third',account_id:'b',kind:'viewer'})-[:AGR_SOURCE_OF]->(m),
                    (a)-[:AGR_NEXT]->(a2), (b)-[:AGR_NEXT]->(b2), (b2)-[:AGR_NEXT]->(b3),
                    (b)-[:AGR_NEXT_PAST]->(b3), (a2)-[:AGR_NEXT_PENDING]->(a)",
        );
        fixture.query(
            "CREATE (:AGRMedia {id:'historical',kind:'photo',historical:true})
             WITH 1 AS seed
             MATCH (m:AGRMedia) WHERE m.id IN ['video','pending','historical']
             CREATE (:AGRClaim {id:m.id+'-claim',effective:true,origin:'ai',predicate:'depicts'})-[:AGR_CLAIM_OF]->(m)
             WITH m MATCH (c:AGRClaim {id:m.id+'-claim'})
             CREATE (c)-[:AGR_CLAIM_VALUE]->(:AGRClaimValue {key:m.id+'-value'})",
        );
        fixture.query(
            "CREATE (:AGRImport {id:'old',account_id:'a',inventory_revision:1,
                inventory_photos:90,inventory_videos:10,inventory_other:0,inventory_scanned_ms:100}),
             (:AGRImport {id:'latest',account_id:'a',inventory_revision:2,
                inventory_photos:7,inventory_videos:3,inventory_other:1,inventory_scanned_ms:200}),
             (:AGRImport {id:'legacy',account_id:'b',total:20})"
        );
        let snapshot = fixture.browse(2).status_coverage().unwrap();
        assert_eq!(
            snapshot.accounts[0].takeout.unwrap().counts,
            agr_domain::import::TakeoutFileCounts {
                photos: 7,
                videos: 3,
                other: 1,
            }
        );
        assert_eq!(snapshot.accounts[0].takeout.unwrap().scanned_ms, 200);
        assert!(snapshot.accounts[1].takeout.is_none());
        assert!(snapshot.accounts[2].takeout.is_none());
        let tuple = |c: &Counts| {
            (
                c.total,
                c.waiting,
                c.described,
                c.analyzed,
                c.indexed,
                c.photos,
            )
        };
        assert_eq!(tuple(&snapshot.unique), (5, 4, 2, 3, 2, 3));
        assert_eq!(tuple(&snapshot.accounts[0].counts), (3, 3, 1, 2, 1, 2));
        assert_eq!(tuple(&snapshot.accounts[1].counts), (3, 2, 2, 2, 1, 2));
        assert_eq!(snapshot.accounts[2].counts, Counts::default());
        assert_eq!(snapshot.unique.next_transitions, 3);
        assert_eq!(snapshot.accounts[0].counts.next_transitions, 1);
        assert_eq!(snapshot.accounts[1].counts.next_transitions, 2);
        assert_eq!(snapshot.accounts[0].counts.both, 1);
        assert_eq!(snapshot.accounts[1].counts.update_only, 1);
        assert_eq!(snapshot.unique.zero_triples, 1);
        assert_eq!(snapshot.unique.analysis_triples, 2);
        assert_eq!(snapshot.accounts[0].counts.analysis_triples, 1);
        assert_eq!(snapshot.accounts[1].counts.analysis_triples, 1);
        assert_eq!(snapshot.unique.web_search_triples, 0);
        assert_eq!(snapshot.unique.skipped_place, 1);
        assert_eq!(snapshot.unique.pending_place, 1);
        assert_eq!(snapshot.unique.index_eligible, 1);
        let assert_estimates = |snapshot: &Snapshot| {
            let library = std::sync::Arc::new(fixture.open("app").unwrap());
            let jobs = crate::Jobs(library.clone());
            for account in &snapshot.accounts {
                assert_eq!(
                    jobs.analysis_estimate(Some(&account.id)).unwrap()["waiting"],
                    json!(account.counts.analysis_eligible)
                );
                assert_eq!(
                    library.index_coverage(Some(&account.id)).unwrap().eligible,
                    account.counts.index_eligible
                );
            }
        };
        assert_estimates(&snapshot);

        // A revision changes each independent eligibility predicate without
        // changing membership. A stale video rendition loses its text and
        // analysis, an edited description reopens Analyze, and an incompatible
        // thumbnail invalidates a previously current embedding.
        fixture.query(
            "MATCH (m:AGRMedia)
             WHERE m.id IN ['video','pending','bare','old-video']
             FOREACH (_ IN CASE WHEN m.id = 'video' THEN [1] ELSE [] END |
                 SET m.photo_input='replacement-video',m.place_input='replacement-place')
             FOREACH (_ IN CASE WHEN m.id = 'pending' THEN [1] ELSE [] END |
                 SET m.current_description_id='updated-description',m.owner_place='Owner place')
             FOREACH (_ IN CASE WHEN m.id = 'bare' THEN [1] ELSE [] END |
                 REMOVE m.thumbnail_recipe)
             FOREACH (_ IN CASE WHEN m.id = 'old-video' THEN [1] ELSE [] END |
                 SET m.capture_place='Legacy place without input evidence')
             WITH count(m) AS changed
             MATCH (l:AGRLibrary) SET l.revision=l.revision+1",
        );
        let changed = fixture.browse(2).status_coverage().unwrap();
        assert_eq!(tuple(&changed.unique), (5, 5, 2, 1, 1, 3));
        assert_eq!(changed.unique.missing_text, 3);
        assert_eq!(changed.unique.saved_place, 1);
        assert_eq!(changed.unique.unavailable_place, 1);
        assert_eq!(changed.unique.unknown_place, 3);
        assert_eq!(changed.unique.skipped_place, 0);
        assert_eq!(changed.unique.pending_place, 0);
        assert_eq!(changed.unique.analysis_eligible, 1);
        assert_eq!(changed.unique.index_eligible, 1);
        assert_estimates(&changed);
        fixture.query(&format!(
            "MATCH (m:AGRMedia)
             WHERE m.id IN ['video','pending','bare']
             FOREACH (_ IN CASE WHEN m.id = 'video' THEN [1] ELSE [] END |
                 SET m.photo_input=m.id,m.place_input=m.id)
             FOREACH (_ IN CASE WHEN m.id = 'pending' THEN [1] ELSE [] END |
                 SET m.current_description_id=m.analyzed_description_id REMOVE m.owner_place)
             FOREACH (_ IN CASE WHEN m.id = 'bare' THEN [1] ELSE [] END |
                 SET m.thumbnail_recipe={THUMBNAIL_RECIPE})
             WITH count(m) AS changed
             MATCH (l:AGRLibrary) SET l.revision=l.revision+1"
        ));
        // Several claim records can describe one logical triple. Review fixes
        // contribute. Owner, retired and rejected findings do not contribute to Analyze totals.
        fixture.query(
            "MATCH (m:AGRMedia {id:'shared'})
             CREATE (v:AGRClaimValue {key:'shared-finding'}),
                    (other:AGRClaimValue {key:'shared-other'}),
                    (subject:AGRClaimValue {key:'shared-subject'})
             WITH m,v,other,subject
             UNWIND [
                 {id:'new-one',origin:'ai',effective:true,rejected:false},
                 {id:'new-duplicate',origin:'ai',effective:true,rejected:false},
                 {id:'new-entity-subject',origin:'ai',effective:true,rejected:false},
                 {id:'old',origin:'ai',effective:false,rejected:false},
                 {id:'rejected',origin:'ai',effective:true,rejected:true},
                 {id:'review',origin:'review',effective:true,rejected:false},
                 {id:'review-removed',origin:'review',effective:true,rejected:true},
                 {id:'owner',origin:'owner',effective:true,rejected:false}
             ] AS finding
             CREATE (c:AGRClaim {id:finding.id,origin:finding.origin,effective:finding.effective,
                     rejected:finding.rejected,predicate:'depicts'})-[:AGR_CLAIM_OF]->(m)
             WITH c,finding,subject,CASE WHEN finding.id STARTS WITH 'new-' THEN v ELSE other END AS value
             CREATE (c)-[:AGR_CLAIM_VALUE]->(value)
             FOREACH (_ IN CASE WHEN finding.id = 'new-entity-subject' THEN [1] ELSE [] END |
                 CREATE (c)-[:AGR_CLAIM_SUBJECT]->(subject))"
        );
        let with_shared = fixture.browse(3).status_coverage().unwrap();
        assert_eq!(
            with_shared.unique.analysis_triples, 5,
            "review fixes count, removals do not"
        );
        assert_eq!(with_shared.accounts[0].counts.analysis_triples, 4);
        assert_eq!(with_shared.accounts[1].counts.analysis_triples, 4);
        assert_eq!(with_shared.accounts[2].counts.analysis_triples, 0);

        // An identical file that moved counts only where it is current.
        fixture
            .query("MATCH (c:AGRCopy {media_id:'shared', account_id: 'a'}) SET c.historical=true");
        let moved = fixture.browse(3).status_coverage().unwrap();
        assert_eq!(moved.unique, with_shared.unique);
        assert_eq!(
            moved.accounts[0].counts.total + 1,
            with_shared.accounts[0].counts.total
        );
        assert_eq!(moved.accounts[0].counts.next_transitions, 1);
        assert_eq!(moved.accounts[1].counts, with_shared.accounts[1].counts);
        fixture.query("MATCH (c:AGRCopy) REMOVE c.historical");

        let reader = fixture.browse(3);
        let changed = std::cell::Cell::new(false);
        let current = reader
            .consistent(|db| {
                let counts = db.status_coverage()?;
                if !changed.replace(true) {
                    fixture.query(
                        "MATCH (m:AGRMedia {id:'shared'}) SET m.historical=true
                         WITH m
                         MATCH (a:AGRSource {key:'shared-a-viewer'})-[edge:AGR_NEXT]->(b:AGRSource)
                         CREATE (a)-[:AGR_NEXT_PAST]->(b)
                         DELETE edge
                         WITH m MATCH (l:AGRLibrary) SET l.revision=l.revision+1",
                    );
                }
                Ok(counts)
            })
            .unwrap();
        assert_eq!(current.started, current.observed);
        assert!(current.started > current.baseline);
        assert_eq!(tuple(&current.value.unique), (4, 3, 1, 2, 2, 2));
        assert_eq!(current.value.unique.analysis_triples, 2);
        assert_eq!(current.value.unique.next_transitions, 2);
        assert_eq!(current.value.accounts[0].counts.next_transitions, 0);
        assert_eq!(current.value.accounts[1].counts.next_transitions, 2);

        let changed_during_read = std::cell::Cell::new(0);
        let unsettled = reader
            .consistent(|db| {
                let counts = db.status_coverage()?;
                changed_during_read.set(changed_during_read.get() + 1);
                fixture.query("MATCH (l:AGRLibrary) SET l.revision=l.revision+1");
                Ok(counts)
            })
            .unwrap();
        assert_eq!(changed_during_read.get(), 3);
        assert!(unsettled.observed > unsettled.started);
    }
    #[test]
    #[ignore = "requires a fresh disposable Neo4j instance and target-size synthetic corpus"]
    fn disposable_neo4j_measures_status_coverage() {
        let fixture = FixtureLibrary::new();
        fixture.initialize();
        fixture.query(
            "UNWIND range(0,4) AS i
             CREATE (:AGRAccount {id:toString(i),key:toString(i),address:toString(i)+'@example.invalid'})
             RETURN count(*)"
        );
        let reader = fixture.browse(1);
        for batch in 0..101 {
            fixture.query(&format!(
                "UNWIND range({start},{end}) AS i
                 CREATE (m:AGRMedia {{id:toString(i),kind:CASE WHEN i % 101 = 100 THEN 'video' ELSE 'photo' END,
                     photo_input:toString(i),place_input:toString(i)}})
                 FOREACH (_ IN CASE WHEN i % 3 = 0 THEN [1] ELSE [] END |
                    SET m.owner_title='Title',m.owner_description='Description',
                        m.current_description_id=m.id+'-desc',m.capture_place_revision=m.place_input)
                 FOREACH (_ IN CASE WHEN i % 6 = 0 THEN [1] ELSE [] END |
                    SET m.analyzed_description_id=m.current_description_id)
                 FOREACH (n IN CASE WHEN i % 6 = 0 AND m.kind = 'photo' THEN [0, 1] ELSE [] END |
                    CREATE (c:AGRClaim {{id:m.id+':'+toString(n),origin:'ai',effective:true,predicate:'depicts'}})
                        -[:AGR_CLAIM_OF]->(m)
                    CREATE (c)-[:AGR_CLAIM_VALUE]->(:AGRClaimValue {{key:m.id+':'+toString(n)}}))
                 FOREACH (_ IN CASE WHEN i % 20 = 0 THEN [1] ELSE [] END |
                    CREATE (:AGRPlaceWork {{key:m.id,job_id:'scale',item:m.id,revision:m.place_input}}))
                 WITH m,i
                 UNWIND CASE WHEN i % 10 = 0 THEN [toString(i % 5),toString((i+1) % 5)]
                             ELSE [toString(i % 5)] END AS account
                 CREATE (:AGRCopy {{key:m.id+':'+account,media_id:m.id,account_id:account}})-[:AGR_COPY_OF]->(m),
                        (:AGRSource {{key:m.id+':'+account,account_id:account,kind:'takeout'}})-[:AGR_SOURCE_OF]->(m)
                 RETURN count(*)", start=batch*1000,end=batch*1000+999
            ));

            let items = (batch + 1) * 1_000;
            if [10_000, 50_000, 101_000].contains(&items) {
                for label in ["first", "repeat"] {
                    let start = std::time::Instant::now();
                    let observed = reader.consistent(|db| db.status_coverage()).unwrap();
                    assert_eq!(observed.started, observed.observed);
                    assert_eq!(observed.value.unique.total, items);
                    assert_eq!(observed.value.unique.photos, items - items / 101);
                    let memberships: u64 = observed
                        .value
                        .accounts
                        .iter()
                        .map(|row| row.counts.total)
                        .sum();
                    assert_eq!(memberships, items + items / 10);
                    let triples = observed.value.unique.analysis_triples;
                    assert!(triples > 0);
                    eprintln!(
                        "Status {label}: {} ms, {items} items, {memberships} memberships, {triples} Analyze triples",
                        start.elapsed().as_millis()
                    );
                }
            }
        }
        // Deliberately commit a visible write within the first read's fence.
        let begin = std::time::Instant::now();
        let write_time = std::cell::Cell::new(None);
        let observed = reader
            .consistent(|db| {
                let value = db.status_coverage()?;
                if write_time.get().is_none() {
                    let write = std::time::Instant::now();
                    fixture.query(
                        "MATCH (m:AGRMedia {id:'0'}) SET m.historical=true
                    WITH m MATCH (l:AGRLibrary) SET l.revision=l.revision+1",
                    );
                    write_time.set(Some(write.elapsed()));
                }
                Ok(value)
            })
            .unwrap();
        assert_eq!(observed.started, observed.observed);
        assert!(observed.started > observed.baseline);
        assert_eq!(observed.value.unique.total, 100_999);
        eprintln!(
            "Status retried read: {} ms including a {} ms write",
            begin.elapsed().as_millis(),
            write_time.get().unwrap().as_millis()
        );
    }
}
