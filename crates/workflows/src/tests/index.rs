use super::services;
use crate::Runner;
use agr_domain::{
    corrections::{Change, Command},
    graph::{
        Direction, EvidenceGroup, Filters, NodeId, RelationDetails, RelationKind,
        Request as GraphRequest,
    },
    import::{Account, Digest},
    jobs::{Cancel, Event, JobStore, Outcome, Payload, Request, State},
    media::THUMBNAIL_RECIPE,
    similarity::{Cutoff, DIMENSIONS, Embedding, EncodeError, PhotoEncoder},
};
use agr_library::{
    Jobs, Writable,
    import_fixture::{FixtureLibrary, fixture_connection},
    similarity::SimilarResult,
};
use std::{fs, os::unix::fs::PermissionsExt, sync::Arc};

struct Encoder;
impl PhotoEncoder for Encoder {
    fn prepare(&self) -> Result<(), EncodeError> {
        Ok(())
    }

    fn encode(&self, thumbnail: &[u8]) -> Result<Embedding, EncodeError> {
        assert_eq!(thumbnail, b"recorded thumbnail");
        let mut values = [0.0; DIMENSIONS];
        values[0] = 1.0;
        Ok(Embedding::normalize(values).unwrap())
    }
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance"]
fn disposable_neo4j_indexes_and_retrieves_photos() {
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    let library = fixture.open("app").unwrap();
    let input = b"recorded thumbnail";
    let digest = Digest::of(input).to_string();
    let path = library.root().join(Writable::thumbnail_reference(&digest));
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, input).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    fixture.query(&format!(
        "CREATE (:AGRAccount {{id:'a', address:'index@example.invalid'}})
         WITH 1 AS seed UNWIND ['anchor','near','shared'] AS id
         CREATE (m:AGRMedia {{id:id, kind:'photo', filename:id,
             thumbnail:'{digest}', thumbnail_recipe:{THUMBNAIL_RECIPE}, thumbnail_bytes:{}}})
         CREATE (:AGRCopy {{key:id + ':a', account_id:'a', media_id:id}})-[:AGR_COPY_OF]->(m)",
        input.len(),
    ));
    fixture.query(
        "CREATE (:AGRAccount {id:'b', address:'other@example.invalid'})
         WITH 1 AS seed MATCH (m:AGRMedia {id:'shared'})
         CREATE (:AGRCopy {key:'shared:b', account_id:'b', media_id:'shared'})-[:AGR_COPY_OF]->(m)",
    );
    let mut services = services(library, None);
    let store = Jobs(services.library.clone());
    let request = Request {
        id: "synthetic-index".into(),
        account: Account::new("index@example.invalid").unwrap(),
        payload: Payload::Index {
            account_id: Some("a".into()),
        },
        limit: 0,
    };
    assert_eq!(
        services.library.index_coverage(Some("a")).unwrap().eligible,
        3
    );
    assert_eq!(
        store.add(&request).unwrap().id,
        store.add(&request).unwrap().id
    );
    let claimed = store.claim().unwrap().unwrap();
    assert_eq!(claimed.analysis.unwrap().total, 3);
    let blocked = agr_domain::jobs::JobRunner::run(
        &Runner(services.clone()),
        &claimed,
        &Cancel::default(),
        &|_, _| {},
    );
    assert_eq!(blocked, Outcome::IndexModelUnavailable);

    let stopped = store
        .apply(
            &claimed.id,
            claimed.generation,
            &Event::Interrupt(agr_domain::jobs::Reason::IndexModel),
        )
        .unwrap();
    store
        .apply(&claimed.id, stopped.generation, &Event::Resume)
        .unwrap();
    let claimed = store.claim().unwrap().unwrap();
    services.photo_encoder = Some(Arc::new(Encoder));
    assert_eq!(
        agr_domain::jobs::JobRunner::run(
            &Runner(services.clone()),
            &claimed,
            &Cancel::default(),
            &|_, _| {}
        ),
        Outcome::Finished
    );
    let saved = store.job(&claimed.id).unwrap().unwrap();
    assert_eq!(saved.state, State::Done);
    assert_eq!(saved.analysis.unwrap().succeeded, 3);
    assert_eq!(saved.calls.used, 0);
    assert_eq!(
        services.library.index_coverage(Some("a")).unwrap().indexed,
        3
    );

    fixture.query("CALL db.awaitIndexes(30)");
    let reader = fixture.browse(5);
    let cutoff = Cutoff::new(0.25).unwrap();
    let SimilarResult::Page(first) = reader
        .similar_photos("anchor", Some("a"), cutoff, 1, None)
        .unwrap()
    else {
        panic!("expected first photo similarity page");
    };
    assert_eq!(first.rows[0].row.position.id, "near");
    assert_eq!(first.rows[0].score, 1.0);
    let next = first.next.as_ref().unwrap();
    let SimilarResult::Page(second) = reader
        .similar_photos("anchor", Some("a"), cutoff, 1, Some(next))
        .unwrap()
    else {
        panic!("expected continuation");
    };
    assert_eq!(second.rows[0].row.position.id, "shared");
    assert!(second.next.is_none());
    let SimilarResult::Page(filtered) = reader
        .similar_photos("anchor", Some("b"), cutoff, 48, None)
        .unwrap()
    else {
        panic!("expected account-scoped similarity");
    };
    assert_eq!(filtered.rows.len(), 1);
    assert_eq!(filtered.rows[0].row.position.id, "shared");
    // Account a moved its copy of the shared photo to b.
    fixture.query("MATCH (c:AGRCopy {key:'shared:a'}) SET c.historical=true");
    let mut shown = fixture.browse(5);
    shown.historical = true;
    let found = |db: &agr_library::browse::Browse, scope| {
        let SimilarResult::Page(page) = db
            .similar_photos("anchor", scope, cutoff, 48, None)
            .unwrap()
        else {
            panic!("expected similarity with historical copies");
        };
        page.rows
            .into_iter()
            .map(|found| found.row.position.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(found(&reader, Some("a")), ["near"]);
    assert_eq!(found(&reader, None), ["near", "shared"]);
    assert_eq!(found(&shown, Some("a")), ["near", "shared"]);
    assert!(matches!(
        shown
            .similar_photos("anchor", Some("a"), cutoff, 1, Some(next))
            .unwrap(),
        SimilarResult::Restart
    ));
    let indexed = |scope| services.library.index_coverage(scope).unwrap().indexed;
    assert_eq!((indexed(Some("a")), indexed(None)), (2, 3));
    fixture.query("MATCH (c:AGRCopy) REMOVE c.historical");
    let graph = |focus: &str| GraphRequest {
        focus: NodeId::Media(focus.into()),
        kind: RelationKind::Similarity,
        direction: Direction::Outgoing,
        size: 1,
        filters: Filters::default(),
        root: None,
    };
    let forward = reader
        .graph_page(graph("anchor"), None)
        .unwrap()
        .value
        .unwrap();
    let returned = reader
        .graph_page(graph("near"), None)
        .unwrap()
        .value
        .unwrap();
    assert_eq!(forward.relationships[0].id, returned.relationships[0].id);
    let evidence = reader
        .graph_evidence(&forward.relationships[0].id, EvidenceGroup::Citations, None)
        .unwrap()
        .value
        .flatten()
        .unwrap();
    assert_eq!(evidence.endpoints.len(), 2);
    assert!(matches!(evidence.relationship.details,
        RelationDetails::Similarity { score_millionths:1_000_000, first_thumbnail, second_thumbnail, .. }
        if first_thumbnail == digest && second_thumbnail == digest));
    assert!(forward.next.is_some());
    fixture.query("DROP INDEX agr_photo_vector_dinov2");
    assert!(matches!(
        reader
            .similar_photos("anchor", Some("a"), cutoff, 1, Some(next))
            .unwrap(),
        SimilarResult::Restart
    ));
    assert!(
        reader
            .graph_page(graph("anchor"), forward.next.as_ref())
            .unwrap()
            .value
            .is_none()
    );
    assert!(matches!(
        reader
            .similar_photos("anchor", None, cutoff, 48, None)
            .unwrap(),
        SimilarResult::Unavailable(agr_domain::similarity::Unavailable::IndexUnavailable)
    ));
    fixture_connection(&fixture.root.join("app"))
        .rebuild_similarity_index()
        .unwrap();
    fixture.query("CALL db.awaitIndexes(30)");
    assert!(matches!(
        reader
            .similar_photos("anchor", None, cutoff, 48, None)
            .unwrap(),
        SimilarResult::Page(_)
    ));
    assert!(matches!(
        reader
            .similar_photos("anchor", Some("a"), cutoff, 1, Some(next))
            .unwrap(),
        SimilarResult::Restart
    ));
    services
        .library
        .fixture_rebuild_failed_photo_index()
        .unwrap();
    fixture.query("CALL db.awaitIndexes(30)");
    assert!(matches!(
        reader
            .similar_photos("anchor", None, cutoff, 48, None)
            .unwrap(),
        SimilarResult::Page(_)
    ));
    let SimilarResult::Page(before_change) = reader
        .similar_photos("anchor", Some("a"), cutoff, 1, None)
        .unwrap()
    else {
        panic!("expected restarted page");
    };
    let next = before_change.next.as_ref().unwrap();
    let near = reader.correction("near").unwrap().unwrap();
    services
        .library
        .correct(&Command {
            library: services.library.library_id.clone(),
            media: near.media,
            key: "similarity-metadata-correction".into(),
            revision: near.revision,
            changes: vec![Change::Title("Corrected neighbor".into())],
        })
        .unwrap();
    assert!(matches!(
        reader
            .similar_photos("anchor", Some("a"), cutoff, 1, Some(next))
            .unwrap(),
        SimilarResult::Restart
    ));
    let SimilarResult::Page(corrected) = reader
        .similar_photos("anchor", Some("a"), cutoff, 1, None)
        .unwrap()
    else {
        panic!("expected similarity results after a metadata correction");
    };
    assert_eq!(
        corrected.rows[0].row.title.as_deref(),
        Some("Corrected neighbor")
    );
    assert_eq!(corrected.rows[0].score, before_change.rows[0].score);

    fixture.query("MATCH (e:AGRPhotoEmbeddingDinov2 {media_id:'anchor'}) SET e.profile='obsolete'");
    assert!(matches!(
        reader
            .similar_photos("anchor", None, cutoff, 48, None)
            .unwrap(),
        SimilarResult::Unavailable(agr_domain::similarity::Unavailable::AnchorUnindexed)
    ));
    fixture.query("MATCH (e:AGRPhotoEmbeddingDinov2 {media_id:'near'}) SET e.thumbnail='stale'");
    assert_eq!(services.library.index_coverage(None).unwrap().indexed, 1);
    let SimilarResult::Page(empty) = reader
        .similar_photos("shared", None, cutoff, 48, None)
        .unwrap()
    else {
        panic!("expected exact empty scope");
    };
    assert!(empty.rows.is_empty());
    assert_eq!(empty.ranking, agr_domain::similarity::Ranking::Exact);

    // An overlapping queued job freezes only the work still eligible when it
    // actually starts. Recover a leased item after an app restart, retaining
    // the committed first item, and reject late results from its old run.
    fixture.query("MATCH (e:AGRPhotoEmbeddingDinov2) DETACH DELETE e");
    let mut retry = request.clone();
    retry.id = "recover-index".into();
    let mut overlap = request.clone();
    overlap.id = "overlap-index".into();
    overlap.payload = Payload::Index { account_id: None };
    store.add(&retry).unwrap();
    store.add(&overlap).unwrap();
    let claimed = store.claim().unwrap().unwrap();
    assert_eq!(claimed.id, retry.id);
    let claim = claimed.claim();
    let first = services.library.claim_index_work(&claim).unwrap().unwrap();
    let vector = Encoder.encode(input).unwrap();
    agr_library::FAULT.set(Some(agr_library::Fault::CommitReplyLost));
    services
        .library
        .settle_index_work(
            &claim,
            &first,
            agr_library::similarity::IndexResult::Indexed(Box::new(vector.clone())),
        )
        .unwrap();
    // A retry of the same settled entry is idempotent.
    services
        .library
        .settle_index_work(
            &claim,
            &first,
            agr_library::similarity::IndexResult::Indexed(Box::new(vector.clone())),
        )
        .unwrap();
    let second = services.library.claim_index_work(&claim).unwrap().unwrap();
    assert_ne!(first.media_id, second.media_id);
    store.recover(true).unwrap();
    let stopped = store.job(&retry.id).unwrap().unwrap();
    assert_eq!(stopped.state, State::Stopped);
    assert_eq!(stopped.analysis.unwrap().succeeded, 1);
    assert!(
        services
            .library
            .settle_index_work(
                &claim,
                &second,
                agr_library::similarity::IndexResult::Indexed(Box::new(vector))
            )
            .is_err()
    );
    let queued = store.job(&overlap.id).unwrap().unwrap();
    if queued.state == State::Stopped {
        store
            .apply(&queued.id, queued.generation, &Event::Resume)
            .unwrap();
    }
    let claimed = store.claim().unwrap().unwrap();
    assert_eq!(claimed.id, overlap.id);
    assert_eq!(claimed.analysis.unwrap().total, 2);
    assert_eq!(
        agr_domain::jobs::JobRunner::run(
            &Runner(services.clone()),
            &claimed,
            &Cancel::default(),
            &|_, _| {}
        ),
        Outcome::Finished
    );
    let stopped = store.job(&retry.id).unwrap().unwrap();
    store
        .apply(&stopped.id, stopped.generation, &Event::Resume)
        .unwrap();
    let claimed = store.claim().unwrap().unwrap();
    assert_eq!(claimed.id, retry.id);
    assert_eq!(
        agr_domain::jobs::JobRunner::run(
            &Runner(services.clone()),
            &claimed,
            &Cancel::default(),
            &|_, _| {}
        ),
        Outcome::Finished
    );
    let saved = store.job(&retry.id).unwrap().unwrap();
    assert_eq!(saved.analysis.unwrap().succeeded, 1);
    assert_eq!(saved.analysis.unwrap().skipped, 2);
    assert_eq!(services.library.index_coverage(None).unwrap().eligible, 0);

    let absent = Digest::of(b"absent thumbnail").to_string();
    fixture.query(&format!("CREATE (m:AGRMedia {{id:'missing', kind:'photo', filename:'synthetic', thumbnail:'{absent}', thumbnail_recipe:{THUMBNAIL_RECIPE}, thumbnail_bytes:16}}) CREATE (:AGRCopy {{key:'missing:a', account_id:'a', media_id:'missing'}})-[:AGR_COPY_OF]->(m)"));
    retry.id = "cancel-index".into();
    store.add(&retry).unwrap();
    let claimed = store.claim().unwrap().unwrap();
    assert_eq!(claimed.analysis.unwrap().total, 1);
    let claim = claimed.claim();
    let pending = services.library.claim_index_work(&claim).unwrap().unwrap();
    store
        .apply(&claimed.id, claimed.generation, &Event::Cancel)
        .unwrap();
    assert!(
        services
            .library
            .settle_index_work(&claim, &pending, agr_library::similarity::IndexResult::Skip)
            .is_err()
    );
    assert_eq!(
        store.job(&retry.id).unwrap().unwrap().state,
        State::Canceled
    );
    retry.id = "missing-thumbnail-index".into();
    store.add(&retry).unwrap();
    let claimed = store.claim().unwrap().unwrap();
    assert_eq!(
        agr_domain::jobs::JobRunner::run(
            &Runner(services.clone()),
            &claimed,
            &Cancel::default(),
            &|_, _| {}
        ),
        Outcome::Finished
    );
    assert_eq!(
        store
            .job(&retry.id)
            .unwrap()
            .unwrap()
            .analysis
            .unwrap()
            .failed,
        1
    );
    assert_eq!(
        services.library.index_coverage(None).unwrap().unavailable,
        1
    );
    let failures = store.index_failures().unwrap();
    assert_eq!(failures.len(), 1);
    assert_eq!(failures[0].1, 1);
    assert_eq!(failures[0].0.as_ref().unwrap().id, retry.id);

    // Local removal deletes the vector and fences the frozen work for the
    // retired canonical ID. The same bytes under a new ID need fresh indexing.
    use agr_domain::removal::{AllowReimport, RemovalStore, Remove};
    let library = &services.library;
    let removed = library
        .remove(&Remove {
            command_id: "remove-indexed".into(),
            library_id: library.library_id.clone(),
            media_id: "near".into(),
            revision: reader.revision().unwrap(),
        })
        .unwrap();
    assert_eq!(
        fixture.query("MATCH (e:AGRPhotoEmbeddingDinov2 {media_id:'near'}) RETURN count(e)"),
        [[serde_json::json!(0)]]
    );
    library
        .allow_reimport(&AllowReimport {
            command_id: "allow-indexed".into(),
            library_id: library.library_id.clone(),
            group_id: removed.group_id,
        })
        .unwrap();
    fixture.query(&format!("CREATE (m:AGRMedia {{id:'replacement', kind:'photo', filename:'synthetic', thumbnail:'{digest}', thumbnail_recipe:{THUMBNAIL_RECIPE}, thumbnail_bytes:{}}}) CREATE (:AGRCopy {{key:'replacement:a', account_id:'a', media_id:'replacement'}})-[:AGR_COPY_OF]->(m)", input.len()));
    retry.id = "remove-leased-index".into();
    store.add(&retry).unwrap();
    let claimed = store.claim().unwrap().unwrap();
    let claim = claimed.claim();
    let pending = library.claim_index_work(&claim).unwrap().unwrap();
    assert_eq!(pending.media_id, "replacement");
    library
        .remove(&Remove {
            command_id: "remove-leased".into(),
            library_id: library.library_id.clone(),
            media_id: pending.media_id.clone(),
            revision: reader.revision().unwrap(),
        })
        .unwrap();
    library
        .settle_index_work(
            &claim,
            &pending,
            agr_library::similarity::IndexResult::Indexed(Box::new(Encoder.encode(input).unwrap())),
        )
        .unwrap();
    library.finish_index(&claim).unwrap();
    assert_eq!(
        store
            .job(&retry.id)
            .unwrap()
            .unwrap()
            .analysis
            .unwrap()
            .skipped,
        1
    );
    assert_eq!(
        fixture.query("MATCH (e:AGRPhotoEmbeddingDinov2 {media_id:'replacement'}) RETURN count(e)"),
        [[serde_json::json!(0)]]
    );

    // A foreground Update can commit a new photo while Index is running.
    // The new thumbnail waits for a later Index job, outside the frozen set.
    use agr_domain::update::{
        Details, Image, PreparedStep, Request as UpdateRequest, UpdateStore, VerifiedItem,
    };
    fixture.query("MATCH (a:AGRAccount {id:'a'}) SET a.key=a.address,a.imported=true");
    fixture.query("MATCH (e:AGRPhotoEmbeddingDinov2 {media_id:'anchor'}) DETACH DELETE e");
    retry.id = "index-with-update".into();
    store.add(&retry).unwrap();
    let claimed = store.claim().unwrap().unwrap();
    let frozen = claimed.analysis.unwrap().total;
    assert_eq!(frozen, 1);
    let claim = claimed.claim();
    let pending = library.claim_index_work(&claim).unwrap().unwrap();
    let _playback = library.lock_playback().unwrap();
    let (update, _) = store
        .begin_update(
            Request {
                id: "parallel-update".into(),
                account: request.account.clone(),
                payload: Payload::Update {
                    account_id: "a".into(),
                    start_item: "new-photo".into(),
                    follow_up: None,
                },
                limit: 0,
            },
            None,
            15,
        )
        .unwrap();
    let update_claim = update.claim();
    let cancel = Cancel::default();
    let item = VerifiedItem {
        account_id: "a".into(),
        item_id: "new-photo".into(),
        kind: Some(agr_domain::viewer::Kind::Photo),
        document: 1,
        route: 1,
    };
    let checkpoint = super::writer(library)
        .commit(
            &UpdateRequest {
                claim: &update_claim,
                step: 1,
                cancel: &cancel,
            },
            PreparedStep {
                previous: None,
                item: &item,
                details: Some(Details {
                    filename: Some("new.jpg".into()),
                    ..Details::default()
                }),
                image: Image::StoredPhoto(agr_takeout::testing::jpeg(318).into()),
                suppression_revision: library.suppression_revision().unwrap(),
                suppression_only: false,
            },
        )
        .unwrap();
    assert_eq!(
        store
            .job(&retry.id)
            .unwrap()
            .unwrap()
            .analysis
            .unwrap()
            .total,
        frozen
    );
    library
        .settle_index_work(
            &claim,
            &pending,
            agr_library::similarity::IndexResult::Indexed(Box::new(Encoder.encode(input).unwrap())),
        )
        .unwrap();
    library.finish_index(&claim).unwrap();
    super::writer(library)
        .finish(
            &UpdateRequest {
                claim: &update_claim,
                step: 2,
                cancel: &cancel,
            },
            &checkpoint,
        )
        .unwrap();
    assert_eq!(library.index_coverage(Some("a")).unwrap().eligible, 1);

    // Ambiguous/private-file access failures stop the job and retain the
    // reference. A model-specific failure retains it too, with a retryable
    // Problem linked to the responsible Index history entry.
    let new_photo = fixture.query("MATCH (:AGRSource {viewer_item:'new-photo'})-[:AGR_SOURCE_OF]->(m:AGRMedia) RETURN m.id,m.thumbnail");
    let media_id = new_photo[0][0].as_str().unwrap();
    let thumbnail = new_photo[0][1].as_str().unwrap();
    let asset = library
        .root()
        .join(Writable::thumbnail_reference(thumbnail));
    retry.id = "storage-index".into();
    store.add(&retry).unwrap();
    let claimed = store.claim().unwrap().unwrap();
    fs::set_permissions(&asset, fs::Permissions::from_mode(0o644)).unwrap();
    let blocked = agr_domain::jobs::JobRunner::run(
        &Runner(services.clone()),
        &claimed,
        &Cancel::default(),
        &|_, _| {},
    );
    fs::set_permissions(&asset, fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(blocked, Outcome::Storage);
    assert_eq!(library.index_coverage(Some("a")).unwrap().eligible, 1);
    let stopped = store
        .apply(
            &claimed.id,
            claimed.generation,
            &Event::Interrupt(agr_domain::jobs::Reason::Storage),
        )
        .unwrap();
    store
        .apply(&stopped.id, stopped.generation, &Event::Resume)
        .unwrap();
    let claimed = store.claim().unwrap().unwrap();
    let claim = claimed.claim();
    let pending = library.claim_index_work(&claim).unwrap().unwrap();
    assert_eq!(pending.media_id, media_id);
    library
        .settle_index_work(
            &claim,
            &pending,
            agr_library::similarity::IndexResult::InferenceFailed,
        )
        .unwrap();
    library.finish_index(&claim).unwrap();
    assert_eq!(library.index_coverage(Some("a")).unwrap().eligible, 1);
    assert!(
        store
            .index_failures()
            .unwrap()
            .iter()
            .any(|(job, count)| job.as_ref().is_some_and(|job| job.id == retry.id) && *count == 1)
    );
    let failed_id = retry.id.clone();
    retry.id = "retry-inference".into();
    store.add(&retry).unwrap();
    let claimed = store.claim().unwrap().unwrap();
    let claim = claimed.claim();
    let pending = library.claim_index_work(&claim).unwrap().unwrap();
    library
        .settle_index_work(
            &claim,
            &pending,
            agr_library::similarity::IndexResult::Indexed(Box::new(Encoder.encode(input).unwrap())),
        )
        .unwrap();
    library.finish_index(&claim).unwrap();
    assert!(
        !store
            .index_failures()
            .unwrap()
            .iter()
            .any(|(job, _)| job.as_ref().is_some_and(|job| job.id == failed_id))
    );

    // The live canonical merge path moves a compatible vector, transfers an
    // unfinished entry when the kept record has no equivalent work, and
    // invalidates the previous lease.
    fixture.query(&format!("CREATE (:AGRAccount {{id:'c',key:'merge@example.invalid',address:'merge@example.invalid'}}) WITH 1 AS seed UNWIND ['merge-source','lease-source'] AS id CREATE (m:AGRMedia {{id:id,kind:'photo',filename:id,thumbnail:'{digest}',thumbnail_recipe:{THUMBNAIL_RECIPE},thumbnail_bytes:{size}}}) CREATE (:AGRCopy {{key:id+':c',account_id:'c',media_id:id,viewer_count:0}})-[:AGR_COPY_OF]->(m)",size=input.len()));
    fixture.query("UNWIND ['merge-kept','lease-kept'] AS id CREATE (m:AGRMedia {id:id,kind:'photo',filename:id}) CREATE (:AGRCopy {key:id+':c',account_id:'c',media_id:id,viewer_count:0})-[:AGR_COPY_OF]->(m)");
    fixture.query("MATCH (a:AGRPhotoEmbeddingDinov2 {media_id:'anchor'}),(m:AGRMedia {id:'merge-source'}) CREATE (e:AGRPhotoEmbeddingDinov2)-[:AGR_EMBEDDING_OF]->(m) SET e=a{.*, media_id:m.id}");
    fixture.query("CREATE (:AGRIssue {key:'index:merge-source',media_id:'merge-source',job_id:'synthetic-index',code:'index_failed',resolved:false})");
    library
        .fixture_merge_viewer_media("merge-source", "merge-kept")
        .unwrap();
    assert_eq!(fixture.query("MATCH (e:AGRPhotoEmbeddingDinov2)-[:AGR_EMBEDDING_OF]->(m:AGRMedia {id:'merge-kept'}) RETURN e.media_id"), [[serde_json::json!("merge-kept")]]);
    assert_eq!(
        fixture.query("MATCH (i:AGRIssue {key:'index:merge-kept'}) RETURN i.resolved"),
        [[serde_json::json!(true)]]
    );
    retry.id = "merge-index".into();
    retry.payload = Payload::Index {
        account_id: Some("c".into()),
    };
    retry.account = Account::new("merge@example.invalid").unwrap();
    store.add(&retry).unwrap();
    let claimed = store.claim().unwrap().unwrap();
    let claim = claimed.claim();
    assert_eq!(claimed.analysis.unwrap().total, 1);
    let pending = library.claim_index_work(&claim).unwrap().unwrap();
    assert_eq!(pending.media_id, "lease-source");
    library
        .fixture_merge_viewer_media("lease-source", "lease-kept")
        .unwrap();
    library
        .settle_index_work(
            &claim,
            &pending,
            agr_library::similarity::IndexResult::Indexed(Box::new(Encoder.encode(input).unwrap())),
        )
        .unwrap();
    let rebound = library.claim_index_work(&claim).unwrap().unwrap();
    assert_eq!(rebound.media_id, "lease-kept");
    library
        .settle_index_work(
            &claim,
            &rebound,
            agr_library::similarity::IndexResult::Indexed(Box::new(Encoder.encode(input).unwrap())),
        )
        .unwrap();
    library.finish_index(&claim).unwrap();
    assert_eq!(library.index_coverage(Some("c")).unwrap().indexed, 2);
    // Startup asset recovery clears the missing shared thumbnail and all
    // associated vectors atomically. Valid unrelated vectors are preserved.
    fs::remove_file(&path).unwrap();
    assert!(library.recover().unwrap() > 0);
    assert_eq!(
        fixture.query(&format!(
            "MATCH (e:AGRPhotoEmbeddingDinov2 {{thumbnail:'{digest}'}}) RETURN count(e)"
        )),
        [[serde_json::json!(0)]]
    );
    assert_eq!(library.index_coverage(Some("c")).unwrap().unavailable, 2);
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance and 100,000 synthetic photos"]
fn disposable_neo4j_scales_similarity_reader() {
    use agr_domain::similarity::Ranking;
    use std::{collections::HashSet, time::Instant};

    let fixture = FixtureLibrary::new();
    fixture.initialize();
    // Isolate population from ingest timings and build the index afterwards.
    fixture.query("DROP INDEX agr_photo_vector_dinov2 IF EXISTS");
    let inserted = Instant::now();
    for batch in 0..100 {
        let start = batch * 1000;
        let end = start + 999;
        fixture.query(&format!(
            "UNWIND range({start},{end}) AS i
             WITH i, [d IN range(1,384) |
                 sin((i % 96 + 1) * d * 0.137) + 0.28 * sin((i + 23) * d * 0.01173)] AS x
             WITH i, x, sqrt(reduce(total = 0.0, v IN x | total + v * v)) AS norm
             CREATE (m:AGRMedia {{id:toString(i), kind:'photo', filename:'synthetic',
                                  thumbnail:'synthetic', thumbnail_recipe:1, thumbnail_bytes:1}})
             CREATE (:AGRPhotoEmbeddingDinov2 {{media_id:m.id, current:true, thumbnail:m.thumbnail,
                    recipe:1, bytes:1, values:[v IN x | v / norm], profile:'{profile}', artifact:'{artifact}', dimensions:384, metric:'cosine' }})-[:AGR_EMBEDDING_OF]->(m)
             FOREACH (_ IN CASE WHEN i % 10 = 0 THEN [1] ELSE [] END |
               CREATE (:AGRCopy {{key:m.id + ':tenth', media_id:m.id, account_id:'tenth'}})-[:AGR_COPY_OF]->(m))
             FOREACH (_ IN CASE WHEN i % 100 = 0 THEN [1] ELSE [] END |
               CREATE (:AGRCopy {{key:m.id + ':percent', media_id:m.id, account_id:'percent'}})-[:AGR_COPY_OF]->(m))
             FOREACH (_ IN CASE WHEN i % 997 = 0 THEN [1] ELSE [] END |
               CREATE (:AGRCopy {{key:m.id + ':sparse', media_id:m.id, account_id:'sparse'}})-[:AGR_COPY_OF]->(m))
             FOREACH (_ IN CASE WHEN i % 96 < 15 THEN [1] ELSE [] END |
               CREATE (:AGRCopy {{key:m.id + ':correlated', media_id:m.id, account_id:'correlated'}})-[:AGR_COPY_OF]->(m))",
            profile = agr_domain::similarity::PROFILE,
            artifact = agr_domain::similarity::ARTIFACT_DIGEST,
        ));
    }
    let insertion = inserted.elapsed();
    let build = Instant::now();
    fixture.query(
        "CYPHER 25 CREATE VECTOR INDEX agr_photo_vector_dinov2 FOR (e:AGRPhotoEmbeddingDinov2)
         ON e.values WITH [e.current] OPTIONS {indexConfig:{`vector.dimensions`:384,
         `vector.similarity_function`:'cosine', `vector.quantization.type`:'binary',
         `vector.default_search_expansion_factor`:3.0, `vector.hnsw.m`:16, `vector.hnsw.ef_construction`:100}}",
    );
    loop {
        let rows = fixture.query(
            "SHOW INDEXES YIELD name, state WHERE name = 'agr_photo_vector_dinov2' RETURN state",
        );
        match rows[0][0].as_str() {
            Some("ONLINE") => break,
            Some("POPULATING") if build.elapsed() < std::time::Duration::from_secs(180) => {
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
            state => panic!("vector index did not become online: {state:?}"),
        }
    }
    println!(
        "100,000 synthetic photos loaded in {insertion:?}; index built in {:?}",
        build.elapsed()
    );
    fn bytes(path: &std::path::Path) -> u64 {
        std::fs::read_dir(path)
            .unwrap()
            .map(|entry| {
                let entry = entry.unwrap();
                let metadata = entry.metadata().unwrap();
                if metadata.is_dir() {
                    bytes(&entry.path())
                } else {
                    metadata.len()
                }
            })
            .sum()
    }
    let database = fixture.root.join("data/databases/neo4j");
    println!(
        "database bytes {}; schema index bytes {}",
        bytes(&database),
        bytes(&database.join("schema/index"))
    );
    let db = fixture.browse(55);
    let cutoff = Cutoff::new(-1.0).unwrap();
    let percentile = |values: &mut [std::time::Duration]| {
        values.sort_unstable();
        values[(values.len() * 95).div_ceil(100) - 1]
    };
    for scope in [None, Some("tenth"), Some("percent"), Some("sparse")] {
        let mut recall48 = vec![];
        let mut recall240 = vec![];
        let mut first_times = vec![];
        let mut next_times = vec![];
        let mut cold = None;
        for trial in 0..31 {
            let anchor = (trial * 2777 % 100_000).to_string();
            let started = Instant::now();
            let SimilarResult::Page(mut page) =
                db.similar_photos(&anchor, scope, cutoff, 48, None).unwrap()
            else {
                panic!("similarity lookup failed for {anchor} in {scope:?}");
            };
            let first_elapsed = started.elapsed();
            assert_eq!(
                page.ranking,
                if scope.is_none() {
                    Ranking::Approximate
                } else {
                    Ranking::Exact
                }
            );
            let mut actual = Vec::new();
            loop {
                actual.extend(page.rows.into_iter().map(|item| item.row.position.id));
                let Some(cursor) = page.next else {
                    break;
                };
                let started = Instant::now();
                let SimilarResult::Page(next) = db
                    .similar_photos(&anchor, scope, cutoff, 48, Some(&cursor))
                    .unwrap()
                else {
                    panic!("similarity continuation failed for {anchor} in {scope:?}");
                };
                if trial > 0 {
                    next_times.push(started.elapsed());
                }
                page = next;
            }
            if trial == 0 {
                cold = Some(first_elapsed);
                continue;
            }
            first_times.push(first_elapsed);
            let graph_filter = scope.map_or_else(String::new, |scope| {
                format!(
                    "AND EXISTS {{ MATCH (m)<-[:AGR_COPY_OF]-(:AGRCopy {{account_id:'{scope}'}}) }}"
                )
            });
            let expected = fixture.query(&format!(
                "MATCH (a:AGRPhotoEmbeddingDinov2 {{media_id:'{anchor}'}})
                 MATCH (e:AGRPhotoEmbeddingDinov2)-[:AGR_EMBEDDING_OF]->(m:AGRMedia)
                 WHERE m.id <> a.media_id {graph_filter}
                 WITH m.id AS id, vector.similarity.cosine(e.values,a.values) AS score
                 RETURN id ORDER BY score DESC,id LIMIT 240"
            ));
            let recall = |count| {
                let truth = expected
                    .iter()
                    .take(count)
                    .map(|row| row[0].as_str().unwrap())
                    .collect::<HashSet<_>>();
                actual
                    .iter()
                    .take(count)
                    .filter(|id| truth.contains(id.as_str()))
                    .count() as f64
                    / truth.len() as f64
            };
            recall48.push(recall(48));
            recall240.push(recall(240));
        }
        let mean = |values: &[f64]| values.iter().sum::<f64>() / values.len() as f64;
        let first = percentile(&mut first_times);
        let next = percentile(&mut next_times);
        println!(
            "{scope:?}: recall@48 {:.4} (min {:.4}), recall@240 {:.4} (min {:.4}), cold first {cold:?}, warm p95 first {first:?}, next {next:?}",
            mean(&recall48),
            recall48.iter().copied().reduce(f64::min).unwrap(),
            mean(&recall240),
            recall240.iter().copied().reduce(f64::min).unwrap()
        );
        assert!(mean(&recall48) >= 0.95 && mean(&recall240) >= 0.95);
        assert!(first <= std::time::Duration::from_secs(1));
        assert!(next <= std::time::Duration::from_secs(1));
    }
    // No approximate hit is not proof of exact exhaustion. A bounded,
    // correlated account over the initial scan limit can fall back to exact.
    let cutoff = Cutoff::new(1.0).unwrap();
    for (scope, ranking) in [
        (None, Ranking::Approximate),
        (Some("correlated"), Ranking::Exact),
    ] {
        let started = Instant::now();
        let SimilarResult::Page(page) = db.similar_photos("0", scope, cutoff, 48, None).unwrap()
        else {
            panic!("empty ranking failed");
        };
        assert!(page.rows.is_empty());
        assert_eq!(page.ranking, ranking);
        println!(
            "{scope:?}: empty ranking {ranking:?}, elapsed {:?}",
            started.elapsed()
        );
    }
}
