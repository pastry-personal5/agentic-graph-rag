use super::{
    Failure,
    native::{Password, REQUEST_TIMEOUT, Transport},
    settings::Target,
};
use agentic_graph_rag_core::library::{
    Constraint, Decision, Graph, Inspection, Record, SCHEMA_VERSION, SERVER_VERSION, definitions_in,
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
const DEFINITIONS: [Definition; 55] = [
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

/// A lock waiter can follow a transaction abandoned for the server's 60-second
/// idle limit.
const LOCK_TIMEOUT: Duration = Duration::from_secs(75);
const STATEMENT_TIMEOUT: Duration = Duration::from_secs(30);

pub struct Store<'a> {
    target: &'a Target,
    transport: &'a Transport,
    password: &'a Password,
}

pub fn verify_authentication(target: &Target, transport: &Transport) -> Result<(), Failure> {
    let (status, response) = transport.post(
        &target.database,
        r#"{"statement":"RETURN 1 AS probe"}"#,
        None,
    )?;
    match status {
        401 => {
            let value: Value = serde_json::from_slice(&response).map_err(|_| Failure::Protocol)?;
            if value.pointer("/errors/0/code").and_then(Value::as_str)
                == Some("Neo.ClientError.Security.Unauthorized")
            {
                Ok(())
            } else {
                Err(Failure::Protocol)
            }
        }
        202 if parse_response(status, &response).is_ok() => Err(Failure::AuthenticationDisabled),
        _ => Err(Failure::Protocol),
    }
}

impl<'a> Store<'a> {
    pub fn new(target: &'a Target, transport: &'a Transport, password: &'a Password) -> Self {
        Self {
            target,
            transport,
            password,
        }
    }

    pub fn identify(&self) -> Result<String, Failure> {
        let version = self.query(
            "system",
            "CALL dbms.components() YIELD name, versions, edition WHERE name = 'Neo4j Kernel' RETURN versions[0], edition",
            json!({}),
            REQUEST_TIMEOUT,
        )?;
        verify_server_version(&version)?;
        let databases = self.query("system",
            "SHOW DATABASES YIELD name, type, currentStatus WHERE type = 'standard' RETURN name, currentStatus",
            json!({}), REQUEST_TIMEOUT)?;
        if databases.as_slice() != [vec![json!(self.target.database), json!("online")]] {
            return Err(Failure::Database);
        }
        let identity = self.read("CALL db.info() YIELD id, name RETURN id, name")?;
        match identity.as_slice() {
            [row] if row.len() == 2 && row[1] == self.target.database => row[0]
                .as_str()
                .filter(|id| !id.is_empty())
                .map(str::to_owned)
                .ok_or(Failure::Protocol),
            _ => Err(Failure::Database),
        }
    }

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
            || indexes
                .iter()
                .any(|row| !planned(row) && !default_lookup(row))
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
            vector_ready: false,
        })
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
                super::interrupt(super::Fault::PartialSchema)?;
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
            super::interrupt(super::Fault::CaptureBackfill)?;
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
            super::interrupt(super::Fault::ViewerCountBackfill)?;
            if visited < BATCH as u64 {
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
    pub fn lock(&self, id: &str) -> Result<Transaction<'_>, Failure> {
        self.lock_version(id, SCHEMA_VERSION)
    }

    /// Lock a library that an upgrade has not published yet.
    pub fn lock_version(&self, id: &str, version: u64) -> Result<Transaction<'_>, Failure> {
        let path = format!("/db/{}/query/v2/tx", self.target.database);
        let (status, response) =
            self.transport
                .request(c"POST", &path, "{}", Some(self.password), REQUEST_TIMEOUT)?;
        let value = accepted(status, &response)?;
        let transaction_id = value
            .pointer("/transaction/id")
            .and_then(Value::as_str)
            .filter(|id| {
                !id.is_empty()
                    && id.len() <= 128
                    && id
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
            })
            .ok_or(Failure::Protocol)?;
        let transaction = Transaction {
            store: self,
            path: format!("{path}/{transaction_id}"),
            finished: false,
        };
        // Writing the node takes its lock even when the value stays the same.
        let rows = transaction.run_for(
            "MATCH (l:AGRLibrary {key: 'library'}) SET l.revision = l.revision RETURN l.id, l.schema",
            json!({}),
            LOCK_TIMEOUT,
        )?;
        match rows.as_slice() {
            [row] if row[0] != json!(id) => Err(Failure::WrongLibrary),
            [row] if row[1] == json!(version) => Ok(transaction),
            [_] => Err(Failure::UpgradeRequired),
            _ => Err(Failure::WrongLibrary),
        }
    }

    pub fn select(&self, statement: &str, parameters: Value) -> Result<Vec<Vec<Value>>, Failure> {
        self.query(
            &self.target.database,
            statement,
            parameters,
            STATEMENT_TIMEOUT,
        )
    }

    #[cfg(test)]
    pub fn fixture_query(&self, statement: &str) -> Result<Vec<Vec<Value>>, Failure> {
        self.read(statement)
    }

    #[cfg(test)]
    pub fn profile_fixture(&self, statement: &str, parameters: Value) -> Value {
        let request = json!({
            "statement": format!("PROFILE {statement}"),
            "parameters": parameters,
        });
        let (status, response) = self
            .transport
            .post(
                &self.target.database,
                &request.to_string(),
                Some(self.password),
            )
            .unwrap();
        let mut response = accepted(status, &response).unwrap();
        response["profiledQueryPlan"].take()
    }

    #[cfg(test)]
    pub fn install_first_fixture_constraint(&self) -> Result<(), Failure> {
        self.read(&DEFINITIONS[0].statement()).map(|_| ())
    }

    /// Build the library that an earlier version created.
    #[cfg(test)]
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
    #[cfg(test)]
    pub fn install_partial_upgrade_fixture(&self, version: u64) -> Result<(), Failure> {
        self.read(&DEFINITIONS[definitions_in(version).unwrap()].statement())
            .map(|_| ())
    }

    fn read(&self, statement: &str) -> Result<Vec<Vec<Value>>, Failure> {
        self.query(&self.target.database, statement, json!({}), REQUEST_TIMEOUT)
    }

    fn query(
        &self,
        database: &str,
        statement: &str,
        parameters: Value,
        timeout: Duration,
    ) -> Result<Vec<Vec<Value>>, Failure> {
        let body = json!({ "statement": statement, "parameters": parameters }).to_string();
        let path = format!("/db/{database}/query/v2");
        let (status, response) =
            self.transport
                .request(c"POST", &path, &body, Some(self.password), timeout)?;
        parse_response(status, &response)
    }
}

/// An open graph transaction that holds the library's write lock. Dropping it
/// rolls it back.
pub struct Transaction<'a> {
    store: &'a Store<'a>,
    path: String,
    finished: bool,
}

impl Transaction<'_> {
    pub fn run(&self, statement: &str, parameters: Value) -> Result<Vec<Vec<Value>>, Failure> {
        self.run_for(statement, parameters, STATEMENT_TIMEOUT)
    }

    fn run_for(
        &self,
        statement: &str,
        parameters: Value,
        timeout: Duration,
    ) -> Result<Vec<Vec<Value>>, Failure> {
        let body = json!({ "statement": statement, "parameters": parameters }).to_string();
        let (status, response) = self.store.transport.request(
            c"POST",
            &self.path,
            &body,
            Some(self.store.password),
            timeout,
        )?;
        parse_response(status, &response)
    }

    /// An error leaves the outcome unknown. Resolve it through a receipt. The
    /// acknowledgment has no rows.
    pub fn commit(mut self) -> Result<(), Failure> {
        self.finished = true;
        let path = format!("{}/commit", self.path);
        let (status, response) = self.store.transport.request(
            c"POST",
            &path,
            "{}",
            Some(self.store.password),
            STATEMENT_TIMEOUT,
        )?;
        accepted(status, &response).map(|_| ())
    }
}

impl Drop for Transaction<'_> {
    fn drop(&mut self) {
        if !self.finished {
            // The server also rolls back an idle transaction by itself.
            let _ = self.store.transport.request(
                c"DELETE",
                &self.path,
                "",
                Some(self.store.password),
                REQUEST_TIMEOUT,
            );
        }
    }
}

fn verify_server_version(rows: &[Vec<Value>]) -> Result<(), Failure> {
    match rows {
        [row] if row.as_slice() == [SERVER_VERSION, "community"] => Ok(()),
        _ => Err(Failure::ServerVersion),
    }
}

/// Check the status and the errors that an accepted response can still carry.
fn accepted(status: u16, response: &[u8]) -> Result<Value, Failure> {
    if status == 401 {
        return Err(Failure::Credentials);
    }
    if status != 202 {
        return Err(Failure::Protocol);
    }
    let value: Value = serde_json::from_slice(response).map_err(|_| Failure::Protocol)?;
    if let Some(errors) = value.get("errors")
        && !errors.as_array().is_some_and(Vec::is_empty)
    {
        return Err(Failure::Query);
    }
    Ok(value)
}

fn parse_response(status: u16, response: &[u8]) -> Result<Vec<Vec<Value>>, Failure> {
    let value = accepted(status, response)?;
    let fields = value
        .pointer("/data/fields")
        .and_then(Value::as_array)
        .ok_or(Failure::Protocol)?;
    if !fields.iter().all(Value::is_string) {
        return Err(Failure::Protocol);
    }
    value
        .pointer("/data/values")
        .and_then(Value::as_array)
        .ok_or(Failure::Protocol)?
        .iter()
        .map(|row| {
            row.as_array()
                .filter(|row| row.len() == fields.len())
                .cloned()
                .ok_or(Failure::Protocol)
        })
        .collect()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requires_the_qualified_community_kernel() {
        assert_eq!(
            verify_server_version(&[vec![json!(SERVER_VERSION), json!("community")]]),
            Ok(())
        );
        assert_eq!(
            verify_server_version(&[vec![json!("2026.10.0"), json!("community")]]),
            Err(Failure::ServerVersion)
        );
        assert_eq!(
            verify_server_version(&[vec![json!(SERVER_VERSION), json!("enterprise")]]),
            Err(Failure::ServerVersion)
        );
    }

    #[test]
    fn validates_status_response_errors_and_row_shape() {
        let response = br#"{"data":{"fields":["id"],"values":[[1]]}}"#;
        assert_eq!(parse_response(202, response), Ok(vec![vec![json!(1)]]));
        assert_eq!(parse_response(302, response), Err(Failure::Protocol));
        assert_eq!(parse_response(401, response), Err(Failure::Credentials));
        assert_eq!(
            parse_response(202, br#"{"errors":[{"message":"private"}]}"#),
            Err(Failure::Query)
        );
        assert_eq!(
            parse_response(202, br#"{"data":{"fields":["id"],"values":[[]]}}"#),
            Err(Failure::Protocol)
        );
    }
}
