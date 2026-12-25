use super::{Failure, REQUEST_TIMEOUT, STATEMENT_TIMEOUT, Store};
use crate::{Fault, interrupt};
use agr_domain::library::{
    Constraint, Decision, Graph, Inspection, Record, SCHEMA_VERSION, definitions_in,
};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    thread,
    time::{Duration, Instant},
};

struct Definition {
    name: &'static str,
    label: &'static str,
    properties: &'static [&'static str],
    unique: bool,
}

const fn unique(
    name: &'static str,
    label: &'static str,
    properties: &'static [&'static str],
) -> Definition {
    Definition {
        name,
        label,
        properties,
        unique: true,
    }
}

const fn index(
    name: &'static str,
    label: &'static str,
    properties: &'static [&'static str],
) -> Definition {
    Definition {
        name,
        label,
        properties,
        unique: false,
    }
}

/// In the order that schema versions added them. See `definitions_in`.
const DEFINITIONS: [Definition; 84] = [
    unique("agr_library_key", "AGRLibrary", &["key"]),
    unique("agr_library_id", "AGRLibrary", &["id"]),
    unique("agr_account_id", "AGRAccount", &["id"]),
    unique("agr_account_key", "AGRAccount", &["key"]),
    unique("agr_import_id", "AGRImport", &["id"]),
    unique("agr_import_request", "AGRImport", &["request_id"]),
    unique("agr_media_id", "AGRMedia", &["id"]),
    unique("agr_source_key", "AGRSource", &["key"]),
    unique("agr_observation_key", "AGRObservation", &["key"]),
    unique("agr_issue_key", "AGRIssue", &["key"]),
    unique("agr_receipt_key", "AGRReceipt", &["key"]),
    // Several records can hold the same bytes, so this lookup is not unique.
    index("agr_media_digest", "AGRMedia", &["account_id", "digest"]),
    index("agr_media_capture", "AGRMedia", &["capture_ms", "id"]),
    index(
        "agr_media_account_capture",
        "AGRMedia",
        &["account_id", "capture_ms", "id"],
    ),
    index(
        "agr_issue_position",
        "AGRIssue",
        &["import_id", "position", "key"],
    ),
    unique("agr_job_id", "AGRJob", &["id"]),
    index("agr_job_queue", "AGRJob", &["state", "sequence"]),
    index("agr_job_history", "AGRJob", &["kind", "created_ms", "id"]),
    index("agr_media_unknown", "AGRMedia", &["capture_unknown", "id"]),
    index(
        "agr_media_account_unknown",
        "AGRMedia",
        &["account_id", "capture_unknown", "id"],
    ),
    // A copy says that one account holds an item. Version 5 moved the account
    // there, so the media indexes that start with `account_id` hold nothing.
    unique("agr_copy_key", "AGRCopy", &["key"]),
    index(
        "agr_copy_capture",
        "AGRCopy",
        &["account_id", "capture_ms", "media_id"],
    ),
    index(
        "agr_copy_unknown",
        "AGRCopy",
        &["account_id", "capture_unknown", "media_id"],
    ),
    index("agr_media_bytes", "AGRMedia", &["digest"]),
    index(
        "agr_source_export",
        "AGRSource",
        &["account_id", "fingerprint"],
    ),
    index(
        "agr_source_viewer_item",
        "AGRSource",
        &["account_id", "viewer_item"],
    ),
    index("agr_source_match_utc", "AGRSource", &["match_utc"]),
    index("agr_source_match_local", "AGRSource", &["match_local"]),
    index(
        "agr_viewer_heads",
        "AGRSource",
        &["account_id", "viewer_head", "key"],
    ),
    index(
        "agr_viewer_unverified",
        "AGRSource",
        &["account_id", "viewer_unverified", "key"],
    ),
    index(
        "agr_copy_viewer_count",
        "AGRCopy",
        &["account_id", "viewer_count", "media_id"],
    ),
    index(
        "agr_viewer_pending",
        "AGRSource",
        &["account_id", "viewer_pending", "key"],
    ),
    index("agr_update_visits", "AGRReceipt", &["job_id", "step"]),
    unique("agr_removal_id", "AGRRemoval", &["id"]),
    index("agr_removal_history", "AGRRemoval", &["removed_ms", "id"]),
    unique("agr_removal_marker_key", "AGRRemovalMarker", &["key"]),
    index("agr_job_occurrence", "AGRJob", &["update_occurrence"]),
    index("agr_receipt_occurrence", "AGRReceipt", &["occurrence"]),
    index("agr_issue_media", "AGRIssue", &["media_id"]),
    index("agr_media_thumbnail", "AGRMedia", &["thumbnail"]),
    // Version 8 adds AI tasks and their attempts.
    unique("agr_task_key", "AGRTask", &["key"]),
    unique("agr_attempt_id", "AGRAttempt", &["id"]),
    index("agr_task_job", "AGRTask", &["job_id", "state"]),
    index("agr_task_item", "AGRTask", &["item"]),
    index("agr_attempt_task", "AGRAttempt", &["task"]),
    unique("agr_generated_text_id", "AGRGeneratedText", &["id"]),
    unique(
        "agr_analysis_work_key",
        "AGRAnalysisWork",
        &["job_id", "item"],
    ),
    index("agr_analysis_work_item", "AGRAnalysisWork", &["item"]),
    index(
        "agr_analysis_work_order",
        "AGRAnalysisWork",
        &["job_id", "position"],
    ),
    unique("agr_claim_id", "AGRClaim", &["id"]),
    unique("agr_claim_value_key", "AGRClaimValue", &["key"]),
    index("agr_claim_media", "AGRClaim", &["media_id"]),
    unique("agr_place_work_key", "AGRPlaceWork", &["key"]),
    index(
        "agr_place_work_job",
        "AGRPlaceWork",
        &["job_id", "position"],
    ),
    unique(
        "agr_place_cache_removal_key",
        "AGRPlaceCacheRemoval",
        &["key"],
    ),
    // Version 12 adds sampled video frames, keyed by canonical video,
    // rendition, sampling version, exact offset and window.
    unique("agr_video_frame_key", "AGRVideoFrame", &["key"]),
    index("agr_video_frame_media", "AGRVideoFrame", &["media_id"]),
    unique(
        "agr_photo_embedding_dinov2_media",
        "AGRPhotoEmbeddingDinov2",
        &["media_id"],
    ),
    unique(
        "agr_index_work_entry",
        "AGRIndexWork",
        &["job_id", "media_id"],
    ),
    index(
        "agr_index_work_state",
        "AGRIndexWork",
        &["job_id", "state", "media_id"],
    ),
    unique("agr_owner_edit_id", "AGROwnerEdit", &["id"]),
    index("agr_owner_edit_media", "AGROwnerEdit", &["media_id"]),
    unique("agr_correction_merge_key", "AGRCorrectionMerge", &["key"]),
    unique("agr_question_attempt_id", "AGRQuestionAttempt", &["id"]),
    unique("agr_answer_cache_key", "AGRAnswerCache", &["key"]),
    unique("agr_transfer_key", "AGRTransfer", &["key"]),
    index("agr_transfer_source", "AGRTransfer", &["source_media"]),
    index(
        "agr_transfer_destination",
        "AGRTransfer",
        &["destination_media"],
    ),
    index("agr_video_frame_preview", "AGRVideoFrame", &["preview"]),
    index("agr_task_preview", "AGRTask", &["preview"]),
    unique("agr_review_work_key", "AGRReviewWork", &["job_id", "item"]),
    index("agr_review_work_item", "AGRReviewWork", &["item"]),
    index(
        "agr_review_work_order",
        "AGRReviewWork",
        &["job_id", "state", "position"],
    ),
    unique("agr_review_change_id", "AGRReviewChange", &["id"]),
    index(
        "agr_review_change_job",
        "AGRReviewChange",
        &["job_id", "sequence"],
    ),
    index("agr_review_change_item", "AGRReviewChange", &["item"]),
    unique("agr_web_lookup_key", "AGRWebLookup", &["key"]),
    index("agr_web_lookup_expiry", "AGRWebLookup", &["expires_ms"]),
    unique("agr_web_finding_key", "AGRWebFinding", &["key"]),
    // Version 19 finds values by label, and saves the concept of each label.
    index("agr_claim_value_label", "AGRClaimValue", &["label"]),
    unique("agr_concept_label", "AGRConceptLabel", &["label"]),
    index("agr_concept_label_concept", "AGRConceptLabel", &["concept"]),
    unique(
        "agr_concept_work_label",
        "AGRConceptWork",
        &["label", "job_id"],
    ),
    index(
        "agr_concept_work_batch",
        "AGRConceptWork",
        &["job_id", "batch"],
    ),
];

// Installed on library open so development libraries already at schema 7 can
// move queued updates without republishing the base schema.
const UPDATE_DEFINITIONS: [Definition; 3] = [
    unique("agr_update_session_id", "AGRUpdateSession", &["id"]),
    index(
        "agr_update_session_occurrence",
        "AGRUpdateSession",
        &["update_occurrence"],
    ),
    index(
        "agr_update_session_history",
        "AGRUpdateSession",
        &["created_ms", "id"],
    ),
];

impl Definition {
    fn statement(&self) -> String {
        let Self { name, label, .. } = self;
        let properties = self
            .properties
            .iter()
            .map(|property| format!("n.{property}"))
            .collect::<Vec<_>>()
            .join(", ");
        if self.unique {
            format!(
                "CREATE CONSTRAINT {name} IF NOT EXISTS FOR (n:{label}) REQUIRE ({properties}) IS UNIQUE"
            )
        } else {
            format!("CREATE INDEX {name} IF NOT EXISTS FOR (n:{label}) ON ({properties})")
        }
    }

    fn state(&self, constraints: &[Vec<Value>], indexes: &[Vec<Value>]) -> Constraint {
        let named = |rows: &[Vec<Value>]| {
            rows.iter()
                .find(|row| row.first().is_some_and(|name| name == self.name))
                .cloned()
        };
        let exact = |row: &[Value]| {
            row[2] == "NODE" && row[3] == json!([self.label]) && row[4] == json!(self.properties)
        };
        let constraint = named(constraints);
        let Some(index) = named(indexes) else {
            return if constraint.is_none() {
                Constraint::Missing
            } else {
                Constraint::Invalid
            };
        };
        let constraint_matches = match constraint {
            Some(row) => {
                self.unique
                    && row.len() == 6
                    && (row[1] == "UNIQUENESS" || row[1] == "NODE_PROPERTY_UNIQUENESS")
                    && exact(&row)
                    && row[5] == self.name
            }
            None => !self.unique,
        };
        let owner = if self.unique {
            json!(self.name)
        } else {
            Value::Null
        };
        if !constraint_matches
            || index.len() != 7
            || index[1] != "RANGE"
            || !exact(&index)
            || index[5] != owner
        {
            return Constraint::Invalid;
        }
        match index[6].as_str() {
            Some("ONLINE") => Constraint::Online,
            Some("POPULATING") => Constraint::Building,
            _ => Constraint::Invalid,
        }
    }
}

const VECTOR_INDEX: &str = "agr_photo_vector_dinov2";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum VectorIndexState {
    Missing,
    Populating,
    Online { id: u64, tracked_since: Option<i64> },
    Failed,
    Mismatched,
}

impl Store<'_> {
    pub fn inspect(&self) -> Result<Inspection, Failure> {
        let constraints = self.read(
            "SHOW CONSTRAINTS YIELD name, type, entityType, labelsOrTypes, properties, ownedIndex RETURN name, type, entityType, labelsOrTypes, properties, ownedIndex")?;
        let indexes = self.read(
            "SHOW INDEXES YIELD name, type, entityType, labelsOrTypes, properties, owningConstraint, state RETURN name, type, entityType, labelsOrTypes, properties, owningConstraint, state")?;
        let records = self.read(
            "MATCH (l:AGRLibrary) RETURN labels(l), l.key, l.id, l.schema, l.revision, size(keys(l)), l.suppression_revision LIMIT 2",
        )?;
        // Every app node has one label, so stored counts reveal other nodes
        // without a scan. A label from a later version is also unexpected.
        let versioned = match records.as_slice() {
            [row] => row.get(3).and_then(Value::as_u64).and_then(definitions_in),
            _ => None,
        };
        let labels = |definitions: usize| {
            let session_labels = if definitions >= definitions_in(6).unwrap_or(DEFINITIONS.len()) {
                &UPDATE_DEFINITIONS[..]
            } else {
                &[]
            };
            DEFINITIONS[..definitions]
                .iter()
                .chain(session_labels)
                .map(|definition| definition.label)
                .collect::<BTreeSet<_>>()
                .into_iter()
                .map(|label| format!("COUNT {{ (:{label}) }}"))
                .collect::<Vec<_>>()
                .join(" + ")
        };
        let recorded = labels(versioned.unwrap_or(DEFINITIONS.len()));
        let current = labels(DEFINITIONS.len());
        let counts = self.read(&format!(
            "RETURN COUNT {{ MATCH (n) }}, {recorded} AS recorded, COUNT {{ MATCH ()-->() }}, {current} AS current"
        ))?;
        let counts = match counts.as_slice() {
            [row] if row.len() == 4 => row
                .iter()
                .map(|count| count.as_u64().ok_or(Failure::Protocol))
                .collect::<Result<Vec<_>, _>>()?,
            _ => return Err(Failure::Protocol),
        };
        let identity_only = counts[0] == records.len() as u64 && counts[2] == 0;
        let graph = match records.as_slice() {
            [] if identity_only => Graph::Empty,
            [row]
                if row.len() == 7
                    && row[0] == json!(["AGRLibrary"])
                    && row[1] == "library"
                    && (row[3].as_u64().is_some_and(|schema| schema < 7) && row[5] == 4
                        || row[3].as_u64().is_some_and(|schema| schema >= 7)
                            && row[5] == 5
                            && row[6].is_u64()) =>
            {
                match (row[2].as_str(), row[3].as_u64(), row[4].as_u64()) {
                    (Some(id), Some(schema), Some(revision)) if valid_library_id(id) => {
                        Graph::Library(Record {
                            id: id.into(),
                            schema,
                            revision,
                        })
                    }
                    _ => Graph::Foreign,
                }
            }
            _ => Graph::Foreign,
        };
        let foreign_schema = constraints.iter().any(|row| !planned(row))
            || indexes.iter().any(|row| {
                !planned(row) && !default_lookup(row) && row.first() != Some(&json!(VECTOR_INDEX))
            })
            || UPDATE_DEFINITIONS
                .iter()
                .any(|definition| definition.state(&constraints, &indexes) == Constraint::Invalid);
        let unexpected = |known: u64| match &graph {
            Graph::Library(record) if record.schema > 1 => counts[0] != known,
            _ => !identity_only,
        };
        let (other_graph_data, upgrade_graph_data) = (unexpected(counts[1]), unexpected(counts[3]));
        Ok(Inspection {
            graph,
            definitions: DEFINITIONS
                .iter()
                .map(|definition| definition.state(&constraints, &indexes))
                .collect(),
            foreign_schema,
            other_graph_data,
            upgrade_graph_data,
            vector_ready: indexes
                .iter()
                .any(|row| row.first() == Some(&json!(VECTOR_INDEX)))
                && matches!(
                    self.photo_vector_state(),
                    Ok(VectorIndexState::Online { .. })
                ),
        })
    }

    pub(crate) fn photo_vector_state(&self) -> Result<VectorIndexState, Failure> {
        let rows = self.select(
            "SHOW INDEXES YIELD name, id, type, state, entityType, labelsOrTypes,
                 properties, indexProvider, options, trackedSince
             WHERE name = $name RETURN id, type, state, entityType, labelsOrTypes,
                 properties, indexProvider, options.indexConfig, trackedSince.epochMillis",
            json!({"name": VECTOR_INDEX}),
        )?;
        let [row] = rows.as_slice() else {
            return if rows.is_empty() {
                Ok(VectorIndexState::Missing)
            } else {
                Err(Failure::Protocol)
            };
        };
        let [
            id,
            kind,
            state,
            entity,
            labels,
            properties,
            provider,
            options,
            tracked_since,
        ] = row.as_slice()
        else {
            return Err(Failure::Protocol);
        };
        // Ownership is established by the exact name, schema and index configuration.
        if kind != "VECTOR"
            || entity != "NODE"
            || labels != &json!(["AGRPhotoEmbeddingDinov2"])
            || properties != &json!(["values", "current"])
            || provider != "vector-2026.08"
            || options["vector.dimensions"] != json!(agr_domain::similarity::DIMENSIONS)
            || !options["vector.similarity_function"]
                .as_str()
                .is_some_and(|metric| metric.eq_ignore_ascii_case("cosine"))
            || !options["vector.quantization.type"]
                .as_str()
                .is_some_and(|kind| kind.eq_ignore_ascii_case("binary"))
            || options["vector.default_search_expansion_factor"].as_f64() != Some(3.0)
            || options["vector.hnsw.m"] != 16
            || options["vector.hnsw.ef_construction"] != 100
        {
            return Ok(VectorIndexState::Mismatched);
        }
        match state.as_str() {
            Some("ONLINE") => Ok(VectorIndexState::Online {
                id: id.as_u64().ok_or(Failure::Protocol)?,
                tracked_since: tracked_since.as_i64(),
            }),
            Some("POPULATING") => Ok(VectorIndexState::Populating),
            Some("FAILED") => Ok(VectorIndexState::Failed),
            _ => Err(Failure::Protocol),
        }
    }

    pub(crate) fn ensure_photo_vector_index(&self, rebuild: bool) -> Result<(), Failure> {
        self.ensure_photo_vector_index_from(self.photo_vector_state()?, rebuild)
    }

    pub(crate) fn ensure_photo_vector_index_from(
        &self,
        state: VectorIndexState,
        rebuild: bool,
    ) -> Result<(), Failure> {
        match state {
            VectorIndexState::Missing => {}
            VectorIndexState::Failed if rebuild => {
                self.read("DROP INDEX agr_photo_vector_dinov2 IF EXISTS")?;
            }
            VectorIndexState::Failed | VectorIndexState::Mismatched => {
                return Err(Failure::RequiredIndex);
            }
            VectorIndexState::Populating | VectorIndexState::Online { .. } => return Ok(()),
        }
        self.read(
            "CYPHER 25 CREATE VECTOR INDEX agr_photo_vector_dinov2 IF NOT EXISTS
             FOR (e:AGRPhotoEmbeddingDinov2) ON e.values WITH [e.current]
             OPTIONS {indexConfig:{
                `vector.dimensions`:384, `vector.similarity_function`:'cosine',
                `vector.quantization.type`:'binary', `vector.default_search_expansion_factor`:3.0,
                `vector.hnsw.m`:16, `vector.hnsw.ef_construction`:100}}",
        )?;
        Ok(())
    }

    pub fn prepare_update_sessions(&self) -> Result<(), Failure> {
        for definition in &UPDATE_DEFINITIONS {
            self.select(&definition.statement(), json!({}))?;
        }
        Ok(())
    }

    /// Create the missing definitions and wait until all are online. `check`
    /// must still hold before each change.
    fn install(&self, check: impl Fn(&Inspection) -> Result<(), Failure>) -> Result<(), Failure> {
        for (index, definition) in DEFINITIONS.iter().enumerate() {
            let inspection = self.inspect()?;
            check(&inspection)?;
            if inspection.definitions[index] == Constraint::Missing {
                self.query(
                    &self.target.database,
                    &definition.statement(),
                    json!({}),
                    STATEMENT_TIMEOUT,
                )?;
                interrupt(Fault::PartialSchema)?;
            }
        }
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            let inspection = self.inspect()?;
            check(&inspection)?;
            if inspection.all(Constraint::Online) {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(Failure::RequiredIndex);
            }
            thread::sleep(Duration::from_millis(100));
        }
    }

    pub fn initialize(&self, id: &str) -> Result<(), Failure> {
        self.install(|inspection| {
            (inspection.decide(None, Some(id))? == Decision::Resume)
                .then_some(())
                .ok_or(Failure::Occupied)
        })?;
        let rows = self.query(&self.target.database,
            "WITH 1 AS guard WHERE NOT EXISTS { MATCH (n) } CREATE (l:AGRLibrary {key: 'library', id: $id, schema: $schema, revision: 0, suppression_revision: 0}) RETURN l.id",
            json!({"id": id, "schema": SCHEMA_VERSION}), REQUEST_TIMEOUT)?;
        if rows.as_slice() == [vec![json!(id)]] {
            Ok(())
        } else {
            Err(Failure::Occupied)
        }
    }

    /// Install the current definitions on an earlier library.
    pub fn install_upgrade(&self, id: &str) -> Result<(), Failure> {
        self.install(|inspection| Ok(inspection.check_upgrade(id, true).map(|_| ())?))
    }

    /// Replayable under the queue and library file locks. Each transaction
    /// visits at most one batch and seeks from the last unique media ID.
    pub fn backfill_capture_unknown(&self, id: &str, from: u64) -> Result<(), Failure> {
        const BATCH: u64 = 512;
        let mut after = String::new();
        loop {
            let rows = self.select(
                "MATCH (:AGRLibrary {key: 'library', id: $id, schema: $from})
                 CALL () {
                     MATCH (m:AGRMedia) USING RANGE INDEX SEEK m:AGRMedia(id)
                     WHERE m.id > $after
                     WITH m ORDER BY m.id LIMIT $limit
                     SET m.capture_unknown = CASE WHEN m.capture_ms IS NULL THEN true END
                     RETURN max(m.id) AS last, count(*) AS visited
                 }
                 RETURN last, visited",
                json!({"id": id, "from": from, "after": after, "limit": BATCH}),
            )?;
            let [row] = rows.as_slice() else {
                return Err(Failure::WrongLibrary);
            };
            let visited = row[1].as_u64().ok_or(Failure::Protocol)?;
            interrupt(Fault::CaptureBackfill)?;
            if visited < BATCH {
                return Ok(());
            }
            after = row[0].as_str().ok_or(Failure::Protocol)?.to_owned();
        }
    }

    /// Earlier versions have no viewer occurrences. Backfill only missing counts.
    pub fn backfill_viewer_count(&self, id: &str, from: u64) -> Result<(), Failure> {
        const BATCH: usize = 512;
        let mut after = String::new();
        loop {
            let rows = self.select(
                "MATCH (:AGRLibrary {key: 'library', id: $id, schema: $from})
                 CALL () {
                     MATCH (c:AGRCopy) USING RANGE INDEX SEEK c:AGRCopy(key)
                     WHERE c.key > $after
                     WITH c ORDER BY c.key LIMIT $limit
                     SET c.viewer_count = coalesce(c.viewer_count, 0)
                     RETURN max(c.key) AS last, count(*) AS visited
                 }
                 RETURN last, visited",
                json!({"id": id, "from": from, "after": after, "limit": BATCH}),
            )?;
            let [row] = rows.as_slice() else {
                return Err(Failure::WrongLibrary);
            };
            let visited = row[1].as_u64().ok_or(Failure::Protocol)?;
            interrupt(Fault::ViewerCountBackfill)?;
            if visited < BATCH as u64 {
                return Ok(());
            }
            after = row[0].as_str().ok_or(Failure::Protocol)?.to_owned();
        }
    }

    /// Version 12 binds capture places to a place input. Earlier places used
    /// the photo input, so copy it where none is set.
    pub fn backfill_place_input(&self, id: &str, from: u64) -> Result<(), Failure> {
        const BATCH: u64 = 512;
        let mut after = String::new();
        loop {
            let rows = self.select(
                "MATCH (:AGRLibrary {key: 'library', id: $id, schema: $from})
                 CALL () {
                     MATCH (m:AGRMedia) USING RANGE INDEX SEEK m:AGRMedia(id)
                     WHERE m.id > $after
                     WITH m ORDER BY m.id LIMIT $limit
                     SET m.place_input = coalesce(m.place_input, m.photo_input)
                     RETURN max(m.id) AS last, count(*) AS visited
                 }
                 RETURN last, visited",
                json!({"id": id, "from": from, "after": after, "limit": BATCH}),
            )?;
            let [row] = rows.as_slice() else {
                return Err(Failure::WrongLibrary);
            };
            let visited = row[1].as_u64().ok_or(Failure::Protocol)?;
            interrupt(Fault::PlaceInputBackfill)?;
            if visited < BATCH {
                return Ok(());
            }
            after = row[0].as_str().ok_or(Failure::Protocol)?.to_owned();
        }
    }

    /// Version 19 saves the label that groups findings on each value.
    pub fn backfill_labels(&self, id: &str, from: u64) -> Result<(), Failure> {
        const BATCH: u64 = 512;
        let mut after = String::new();
        loop {
            let rows = self.select(
                "MATCH (:AGRLibrary {key: 'library', id: $id, schema: $from})
                 CALL () {
                     MATCH (v:AGRClaimValue) USING RANGE INDEX SEEK v:AGRClaimValue(key)
                     WHERE v.key > $after
                     WITH v ORDER BY v.key LIMIT $limit
                     SET v.label = normalize(toLower(coalesce(v.owner_name, v.text)))
                     RETURN max(v.key) AS last, count(*) AS visited
                 }
                 RETURN last, visited",
                json!({"id": id, "from": from, "after": after, "limit": BATCH}),
            )?;
            let [row] = rows.as_slice() else {
                return Err(Failure::WrongLibrary);
            };
            let visited = row[1].as_u64().ok_or(Failure::Protocol)?;
            interrupt(Fault::LabelBackfill)?;
            if visited < BATCH {
                return Ok(());
            }
            after = row[0].as_str().ok_or(Failure::Protocol)?.to_owned();
        }
    }

    /// Publish the current version after its definitions are online.
    pub fn publish_upgrade(&self, id: &str, from: u64) -> Result<(), Failure> {
        let rows = self.query(&self.target.database,
            "MATCH (l:AGRLibrary {key: 'library', id: $id, schema: $from}) WHERE $from > 1 OR COUNT { MATCH (n) } = 1
             SET l.schema = $to, l.suppression_revision = coalesce(l.suppression_revision, 0) RETURN l.schema",
            json!({"id": id, "from": from, "to": SCHEMA_VERSION}), REQUEST_TIMEOUT)?;
        if rows.as_slice() == [vec![json!(SCHEMA_VERSION)]] {
            Ok(())
        } else {
            Err(Failure::Occupied)
        }
    }

    /// Begin a transaction and take the library's write lock. The transaction
    /// opens empty first so a waiter that times out can still be rolled back.
    #[cfg(any(test, feature = "test-support"))]
    pub fn install_first_fixture_constraint(&self) -> Result<(), Failure> {
        self.read(&DEFINITIONS[0].statement()).map(|_| ())
    }

    /// Build the library that an earlier version created.
    #[cfg(any(test, feature = "test-support"))]
    pub fn install_previous_fixture(&self, id: &str, version: u64) -> Result<(), Failure> {
        for definition in &DEFINITIONS[..definitions_in(version).unwrap()] {
            self.read(&definition.statement())?;
        }
        // Version 7 and later publish a suppression revision with the schema.
        let suppression = if version >= 7 {
            ", suppression_revision: 0"
        } else {
            ""
        };
        self.read(&format!(
            "CREATE (l:AGRLibrary {{key: 'library', id: '{id}', schema: {version}, revision: 0{suppression}}})"
        ))
        .map(|_| ())
    }

    /// Install one definition beyond the previous schema.
    #[cfg(any(test, feature = "test-support"))]
    pub fn install_partial_upgrade_fixture(&self, version: u64) -> Result<(), Failure> {
        self.read(&DEFINITIONS[definitions_in(version).unwrap()].statement())
            .map(|_| ())
    }
}

fn default_lookup(row: &[Value]) -> bool {
    row.len() == 7
        && row[1] == "LOOKUP"
        && row[3].is_null()
        && row[4].is_null()
        && row[5].is_null()
        && row[6] == "ONLINE"
        && ((row[0] == "index_460996c0" && row[2] == "NODE")
            || (row[0] == "index_1b9dcc97" && row[2] == "RELATIONSHIP"))
}

fn planned(row: &[Value]) -> bool {
    row.first().is_some_and(|name| {
        DEFINITIONS
            .iter()
            .chain(&UPDATE_DEFINITIONS)
            .any(|definition| name == definition.name)
    })
}

fn valid_library_id(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| {
            if [8, 13, 18, 23].contains(&i) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
}
