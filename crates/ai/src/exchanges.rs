//! Private, independently expiring AI requests, responses and workflow events.
pub mod figures;
pub(crate) mod payload;

use agr_domain::exchanges::{Context, Sink};
use agr_platform::{
    app_log::{AppLog, Level},
    files::{private_directory, private_file},
};
use rusqlite::{
    Connection, OpenFlags, OptionalExtension, Transaction, TransactionBehavior, params,
};
use serde_json::{Value, json};
use std::{
    fs::{self, OpenOptions},
    io::ErrorKind,
    os::unix::fs::OpenOptionsExt,
    path::PathBuf,
    sync::{Arc, Mutex, Weak, mpsc},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

#[derive(Default)]
pub struct Filter<'a> {
    pub identity: Option<&'a str>,
    pub stage: Option<&'a str>,
    pub kind: Option<&'a str>,
    pub backend: Option<&'a str>,
    pub outcome: Option<&'a str>,
    pub since: Option<i64>,
    pub until: Option<i64>,
    pub after: Option<(i64, &'a str)>,
    pub payloads: bool,
}

pub const FILE: &str = "ai-exchanges.sqlite3";
pub const RETENTION_MS: i64 = 168 * 60 * 60 * 1000;
const SCHEMA: &str = "
CREATE TABLE clock (id INTEGER PRIMARY KEY CHECK(id=1), observed INTEGER NOT NULL) STRICT;
INSERT INTO clock VALUES (1,0);
CREATE TABLE records (
    library TEXT NOT NULL, id TEXT NOT NULL, run TEXT NOT NULL, attempt TEXT,
    stage TEXT NOT NULL, job TEXT, item TEXT, kind TEXT NOT NULL,
    captured INTEGER NOT NULL, expires INTEGER NOT NULL, payload TEXT NOT NULL,
    PRIMARY KEY(library,id)
) STRICT;
CREATE INDEX records_expiry ON records(expires);
CREATE INDEX records_run ON records(library,run,captured,id);
CREATE INDEX records_attempt ON records(library,attempt);
CREATE INDEX records_job_item ON records(library,job,item,captured,id);
CREATE INDEX records_stage ON records(library,stage,kind,captured,id);
CREATE TABLE dependencies (
    library TEXT NOT NULL, record TEXT NOT NULL, media TEXT NOT NULL,
    PRIMARY KEY(library,record,media),
    FOREIGN KEY(library,record) REFERENCES records(library,id) ON DELETE CASCADE
) STRICT;
CREATE INDEX dependencies_media ON dependencies(library,media,record);
CREATE TABLE invocations (library TEXT NOT NULL, id TEXT NOT NULL, expires INTEGER NOT NULL, PRIMARY KEY(library,id)) STRICT;
CREATE TABLE runs (
    library TEXT NOT NULL, run TEXT NOT NULL, captured INTEGER NOT NULL, expires INTEGER NOT NULL,
    removed INTEGER NOT NULL DEFAULT 0, PRIMARY KEY(library,run)
) STRICT;
CREATE TABLE removals (library TEXT NOT NULL, media TEXT NOT NULL, removed INTEGER NOT NULL,
    PRIMARY KEY(library,media)) STRICT;
CREATE TABLE feedback (
    library TEXT NOT NULL, id TEXT NOT NULL, target TEXT NOT NULL, alternative TEXT,
    captured INTEGER NOT NULL, expires INTEGER NOT NULL, payload TEXT NOT NULL,
    PRIMARY KEY(library,id),
    FOREIGN KEY(library,target) REFERENCES records(library,id) ON DELETE CASCADE,
    FOREIGN KEY(library,alternative) REFERENCES records(library,id) ON DELETE CASCADE
) STRICT;
CREATE INDEX feedback_expiry ON feedback(expires);
";

fn unavailable() -> rusqlite::Error {
    rusqlite::Error::InvalidQuery
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

pub struct Store {
    directory: PathBuf,
    log: Weak<AppLog>,
    clock: fn() -> i64,
    gate: Mutex<()>,
    delivery: Option<mpsc::SyncSender<Delivery>>,
    gaps: Mutex<Vec<(Exchange, String, String)>>,
}

struct Delivery {
    store: Arc<Store>,
    context: Context,
    key: String,
    kind: &'static str,
    payload: Value,
}

#[derive(Clone)]
pub struct Exchange {
    context: Context,
    pub id: String,
    expires: i64,
}

impl Store {
    pub fn start(directory: PathBuf, log: Weak<AppLog>) -> Arc<Self> {
        Self::start_with(directory, log, now_ms, Duration::from_secs(60))
    }

    fn start_with(
        directory: PathBuf,
        log: Weak<AppLog>,
        clock: fn() -> i64,
        interval: Duration,
    ) -> Arc<Self> {
        let (send, receive) = mpsc::sync_channel::<Delivery>(64);
        let store = Arc::new(Self {
            directory,
            log,
            clock,
            gate: Mutex::new(()),
            delivery: Some(send),
            gaps: Mutex::new(Vec::new()),
        });
        if store.maintain().is_err() {
            store.gap();
        }
        let weak = Arc::downgrade(&store);
        let _ = thread::Builder::new()
            .name("ai-exchange-retention".into())
            .spawn(move || {
                let mut maintained = std::time::Instant::now();
                loop {
                    match receive.recv_timeout(interval) {
                        Ok(delivery) => {
                            if delivery
                                .store
                                .record(
                                    &delivery.context,
                                    &delivery.key,
                                    delivery.kind,
                                    &delivery.payload,
                                )
                                .is_err()
                            {
                                delivery.store.gap();
                            }
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                    }
                    if maintained.elapsed() >= interval {
                        let Some(store) = weak.upgrade() else { break };
                        if store.maintain().is_err() {
                            store.gap();
                        }
                        maintained = std::time::Instant::now();
                    }
                }
            });
        store
    }

    pub fn local(directory: PathBuf) -> Self {
        Self {
            directory,
            log: Weak::new(),
            clock: now_ms,
            gate: Mutex::new(()),
            delivery: None,
            gaps: Mutex::new(Vec::new()),
        }
    }

    fn open(&self) -> rusqlite::Result<Connection> {
        private_directory(&self.directory).map_err(|_| unavailable())?;
        let path = self.directory.join(FILE);
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
        {
            Ok(_) => (),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => (),
            Err(_) => return Err(unavailable()),
        }
        if !private_file(&path) {
            return Err(unavailable());
        }
        for suffix in ["-journal", "-wal", "-shm"] {
            let sidecar = self.directory.join(format!("{FILE}{suffix}"));
            match fs::symlink_metadata(&sidecar) {
                Err(error) if error.kind() == ErrorKind::NotFound => (),
                Ok(_) if private_file(&sidecar) => (),
                _ => return Err(unavailable()),
            }
        }
        let mut db = Connection::open_with_flags(
            path,
            OpenFlags::default() - OpenFlags::SQLITE_OPEN_CREATE,
        )?;
        db.busy_timeout(Duration::from_secs(2))?;
        let version: i64 = db.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if version > 1 {
            return Err(unavailable());
        }
        // Rollback journaling avoids WAL snapshot retention; transactions are short.
        db.execute_batch("PRAGMA journal_mode=DELETE; PRAGMA secure_delete=ON; PRAGMA foreign_keys=ON; PRAGMA synchronous=FULL; PRAGMA fullfsync=ON;")?;
        if version == 0 {
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let current: i64 = tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
            if current == 0 {
                tx.execute_batch(SCHEMA)?;
                tx.pragma_update(None, "user_version", 1)?;
            } else if current != 1 {
                return Err(unavailable());
            }
            tx.commit()?;
        }
        Ok(db)
    }

    /// Open the log beside recording, without its lock. `None` when there is none.
    fn open_to_read(&self) -> rusqlite::Result<Option<Connection>> {
        let path = self.directory.join(FILE);
        if !path.exists() {
            return Ok(None);
        }
        if !private_file(&path) {
            return Err(unavailable());
        }
        let db = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        db.busy_timeout(Duration::from_millis(250))?;
        let version: i64 = db.pragma_query_value(None, "user_version", |row| row.get(0))?;
        match version {
            0 => Ok(None),
            1 => Ok(Some(db)),
            _ => Err(unavailable()),
        }
    }

    fn write<T>(
        &self,
        f: impl FnOnce(&Transaction<'_>, i64) -> rusqlite::Result<T>,
    ) -> rusqlite::Result<T> {
        let _guard = self.gate.lock().map_err(|_| unavailable())?;
        let mut db = self.open()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "UPDATE clock SET observed=max(observed,?1) WHERE id=1",
            [(self.clock)()],
        )?;
        let now: i64 = tx.query_row("SELECT observed FROM clock WHERE id=1", [], |row| {
            row.get(0)
        })?;
        let value = f(&tx, now)?;
        tx.commit()?;
        Ok(value)
    }

    pub fn maintain(&self) -> rusqlite::Result<()> {
        self.flush_gaps();
        loop {
            let count = self.write(|tx, now| {
                tx.execute("DELETE FROM feedback WHERE expires<=?1", [now])?;
                tx.execute("DELETE FROM records WHERE rowid IN (SELECT rowid FROM records WHERE expires<=?1 LIMIT 256)", [now])
            })?;
            if count < 256 {
                return Ok(());
            }
        }
    }

    pub fn ready(&self) -> bool {
        let ready = self.maintain().is_ok();
        if !ready {
            self.gap();
        }
        ready
    }

    pub fn gap(&self) {
        if let Some(log) = self.log.upgrade() {
            log.record(Level::Error, "ai_exchange", "capture_unavailable");
        }
    }

    pub fn begin(&self, context: &Context, request: &Value) -> rusqlite::Result<Exchange> {
        let attempt = context.attempt.as_ref().ok_or_else(unavailable)?;
        let id = format!("exchange:{attempt}");
        self.write(|tx, now| {
            tx.execute(
                "INSERT OR IGNORE INTO runs(library,run,captured,expires) VALUES (?1,?2,?3,?4)",
                params![context.library, context.run, now, now + RETENTION_MS],
            )?;
            if tx.execute(
                "INSERT OR IGNORE INTO invocations VALUES (?1,?2,?3)",
                params![context.library, id, now + RETENTION_MS],
            )? == 0
            {
                return Ok(None);
            }
            let exchange = Exchange {
                context: context.clone(),
                id: id.clone(),
                expires: now + RETENTION_MS,
            };
            let mut request = request.clone();
            let mut media = context.media.clone();
            media.extend(context.item.iter().cloned());
            media.sort();
            media.dedup();
            request["context"] = json!({"binding":context.binding,"media":media});
            Ok(insert(tx, &exchange, &id, "request", &request, now)?.then_some(exchange))
        })?
        .ok_or_else(unavailable)
    }

    fn append_once(
        &self,
        exchange: &Exchange,
        key: &str,
        kind: &str,
        payload: &Value,
    ) -> rusqlite::Result<bool> {
        self.write(|tx, now| {
            if !tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM records WHERE library=?1 AND id=?2 AND expires>?3)",
                params![exchange.context.library, exchange.id, now],
                |r| r.get::<_, bool>(0),
            )? {
                return Ok(false);
            }
            let id = format!("{}:{key}", exchange.id);
            if insert(tx, exchange, &id, kind, payload, now)? {
                return Ok(true);
            }
            tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM records WHERE library=?1 AND id=?2 AND expires>?3)",
                params![exchange.context.library, id, now],
                |r| r.get(0),
            )
        })
    }

    pub fn append(&self, exchange: &Exchange, key: &str, kind: &str, payload: &Value) -> bool {
        if let Ok(saved) = self.append_once(exchange, key, kind, payload) {
            return saved;
        }
        if let Ok(saved) = self.append_once(exchange, key, kind, payload) {
            return saved;
        }
        self.gap();
        if let Ok(mut gaps) = self.gaps.lock()
            && gaps.len() < 256
        {
            gaps.push((exchange.clone(), key.into(), kind.into()));
        }
        false
    }

    fn flush_gaps(&self) {
        let Ok(mut pending) = self.gaps.lock() else {
            return;
        };
        let gaps = std::mem::take(&mut *pending);
        drop(pending);
        for (exchange, key, kind) in gaps {
            if self
                .append_once(
                    &exchange,
                    &format!("gap:{key}"),
                    "capture_gap",
                    &json!({"missing_key":key,"kind":kind}),
                )
                .is_err()
                && let Ok(mut pending) = self.gaps.lock()
                && pending.len() < 256
            {
                pending.push((exchange, key, kind));
            }
        }
    }

    pub fn record_async(
        self: &Arc<Self>,
        context: Context,
        key: String,
        kind: &'static str,
        payload: Value,
    ) {
        let Some(send) = &self.delivery else { return };
        if send
            .try_send(Delivery {
                store: self.clone(),
                context,
                key,
                kind,
                payload,
            })
            .is_err()
        {
            self.gap();
        }
    }

    pub fn record(
        &self,
        context: &Context,
        key: &str,
        kind: &str,
        payload: &Value,
    ) -> rusqlite::Result<()> {
        self.write(|tx, now| {
            let id = format!("event:{}:{key}", context.run);
            tx.execute(
                "INSERT OR IGNORE INTO runs(library,run,captured,expires) VALUES (?1,?2,?3,?4)",
                params![context.library, context.run, now, now + RETENTION_MS],
            )?;
            let run_expiry: i64 = tx.query_row(
                "SELECT expires FROM runs WHERE library=?1 AND run=?2",
                params![context.library, context.run],
                |r| r.get(0),
            )?;
            let mut expires = if let Some(attempt) = &context.attempt {
                let requested: Option<i64> = tx
                    .query_row(
                        "SELECT expires FROM records WHERE library=?1 AND id=?2",
                        params![context.library, format!("exchange:{attempt}")],
                        |r| r.get(0),
                    )
                    .optional()?;
                requested.unwrap_or(run_expiry).min(now + RETENTION_MS)
            } else {
                run_expiry
            };
            if let Some(sources) = context.binding["source_attempts"].as_array() {
                for source in sources.iter().filter_map(Value::as_str) {
                    let prior: Option<i64> = tx
                        .query_row(
                            "SELECT expires FROM invocations WHERE library=?1 AND id=?2",
                            params![context.library, format!("exchange:{source}")],
                            |r| r.get(0),
                        )
                        .optional()?;
                    if let Some(prior) = prior {
                        expires = expires.min(prior);
                    }
                }
            }
            let exchange = Exchange {
                context: context.clone(),
                id: String::new(),
                expires,
            };
            insert(tx, &exchange, &id, kind, payload, now)?;
            Ok(())
        })
    }

    pub fn remove_media(&self, library: &str, item: &str, removed_ms: u64) -> rusqlite::Result<()> {
        self.write(|tx, _| {
            let removed_ms=i64::try_from(removed_ms).map_err(|_|unavailable())?;
            let already:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM removals WHERE library=?1 AND media=?2 AND removed>=?3)",params![library,item,removed_ms],|r|r.get(0))?;
            if already { return Ok(()); }
            tx.execute("INSERT INTO removals VALUES (?1,?2,?3) ON CONFLICT(library,media) DO UPDATE SET removed=max(removed,excluded.removed)",params![library,item,removed_ms])?;
            tx.execute("UPDATE runs SET removed=1 WHERE library=?1 AND run IN (SELECT r.run FROM records r JOIN dependencies d ON r.library=d.library AND r.id=d.record WHERE d.library=?1 AND d.media=?2)",params![library,item])?;
            tx.execute("DELETE FROM records WHERE library=?1 AND run IN (SELECT run FROM runs WHERE library=?1 AND removed=1)",[library])?;
            Ok(())
        })
    }

    pub fn health(&self) -> rusqlite::Result<Value> {
        self.maintain()?;
        self.write(|tx, now| {
            let (records,payload_bytes,gaps):(i64,i64,i64)=tx.query_row("SELECT count(*),coalesce(sum(length(CAST(payload AS BLOB))),0),coalesce(sum(kind='capture_gap'),0) FROM records WHERE expires>?1",[now],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
            let pending:i64=tx.query_row("SELECT count(*) FROM records r WHERE r.kind='request' AND r.expires>?1 AND NOT EXISTS (SELECT 1 FROM records t WHERE t.library=r.library AND t.id=r.id||':terminal')",[now],|r|r.get(0))?;
            let bytes=fs::metadata(self.directory.join(FILE)).map_err(|_|unavailable())?.len();
            Ok(json!({"version":1,"records":records,"payload_bytes":payload_bytes,"database_bytes":bytes,
                "capture_gaps":gaps,"pending_or_interrupted":pending,"retention_hours":168}))
        })
    }

    /// Metadata-only by default. The caller reconciles the library's removal
    /// receipts before requesting payloads.
    pub fn inspect(
        &self,
        library: &str,
        run: Option<&str>,
        after: Option<(i64, &str)>,
        payloads: bool,
    ) -> rusqlite::Result<Vec<Value>> {
        self.inspect_filtered(
            library,
            &Filter {
                identity: run,
                after,
                payloads,
                ..Filter::default()
            },
        )
    }

    pub fn inspect_filtered(
        &self,
        library: &str,
        filter: &Filter<'_>,
    ) -> rusqlite::Result<Vec<Value>> {
        self.maintain()?;
        self.write(|tx, now| {
            let (time,id)=filter.after.unwrap_or((0,""));
            let mut statement=tx.prepare(
                "SELECT r.id,r.run,r.attempt,r.stage,r.job,r.item,r.kind,r.captured,r.expires,
                   CASE WHEN ?6 THEN r.payload ELSE NULL END,
                   json_extract(request.payload,'$.profile.kind'),
                   json_extract(terminal.payload,'$.status'),
                   CASE WHEN request.id IS NULL THEN NULL WHEN terminal.id IS NULL AND EXISTS (SELECT 1 FROM records e WHERE e.library=r.library AND e.id='event:'||r.run||':settlement:'||r.attempt) THEN 'missing_terminal' WHEN terminal.id IS NULL THEN 'pending_or_interrupted' ELSE terminal.kind END
                 FROM records r LEFT JOIN records request ON request.library=r.library AND request.id='exchange:'||r.attempt
                 LEFT JOIN records terminal ON terminal.library=r.library AND terminal.id='exchange:'||r.attempt||':terminal'
                 WHERE r.library=?1 AND (?2 IS NULL OR r.run=?2 OR r.job=?2 OR r.item=?2 OR r.attempt=?2 OR r.id=?2)
                 AND r.expires>?3 AND (r.captured,r.id)>(?4,?5)
                 AND (?7 IS NULL OR r.stage=?7) AND (?8 IS NULL OR r.kind=?8)
                 AND (?9 IS NULL OR json_extract(request.payload,'$.profile.kind')=?9)
                 AND (?10 IS NULL OR json_extract(terminal.payload,'$.status')=?10)
                 AND (?11 IS NULL OR r.captured>=?11) AND (?12 IS NULL OR r.captured<?12)
                 ORDER BY r.captured,r.id LIMIT 200")?;
            statement.query_map(params![library,filter.identity,now,time,id,filter.payloads,filter.stage,filter.kind,filter.backend,filter.outcome,filter.since,filter.until], |row| {
                let payload: Option<String> = row.get(9)?;
                Ok(json!({"id":row.get::<_,String>(0)?,"run":row.get::<_,String>(1)?,"attempt":row.get::<_,Option<String>>(2)?,"stage":row.get::<_,String>(3)?,"job":row.get::<_,Option<String>>(4)?,"item":row.get::<_,Option<String>>(5)?,"kind":row.get::<_,String>(6)?,"captured":row.get::<_,i64>(7)?,"expires":row.get::<_,i64>(8)?,"payload":payload.and_then(|s|serde_json::from_str::<Value>(&s).ok()),"backend":row.get::<_,Option<String>>(10)?,"provider_status":row.get::<_,Option<String>>(11)?,"capture_state":row.get::<_,Option<String>>(12)?}))
            })?.collect()
        })
    }

    pub fn feedback(
        &self,
        library: &str,
        target: &str,
        alternative: Option<&str>,
        payload: &Value,
    ) -> rusqlite::Result<String> {
        let kind = payload["kind"].as_str().ok_or_else(unavailable)?;
        if !matches!(kind, "rating" | "correction" | "preference" | "retract")
            || payload["source"] != "human"
            || (kind == "preference") != alternative.is_some()
        {
            return Err(unavailable());
        }
        self.write(|tx, now| {
            let lookup=|id:&str| tx.query_row("SELECT expires,payload,stage,kind FROM records WHERE library=?1 AND id=?2 AND expires>?3",params![library,id,now],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?))).optional();
            let (mut expires,input,stage,target_kind)=lookup(target)?.ok_or_else(unavailable)?;
            if let Some(other)=alternative {
                let (expiry,compared,other_stage,other_kind)=lookup(other)?.ok_or_else(unavailable)?;
                let input:Value=serde_json::from_str(&input).map_err(|_|unavailable())?;
                let compared:Value=serde_json::from_str(&compared).map_err(|_|unavailable())?;
                if other==target || stage!=other_stage || target_kind!="request" || other_kind!="request"
                    || input["messages"]!=compared["messages"] || input["output"]!=compared["output"] || input["context"]!=compared["context"] || input["provenance"]["signature"]!=compared["provenance"]["signature"] || input["profile"]["read_files"]!=compared["profile"]["read_files"] || input["profile"]["run_commands"]!=compared["profile"]["run_commands"] {
                    return Err(unavailable());
                }
                for request in [target,other] {
                    let complete:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM records WHERE library=?1 AND id=?2 AND kind='response' AND expires>?3 AND json_extract(payload,'$.status')='Completed')",params![library,format!("{request}:terminal"),now],|r|r.get(0))?;
                    if !complete { return Err(unavailable()); }
                }
                expires=expires.min(expiry);
            }
            if let Some(previous)=payload["supersedes"].as_str() {
                let expiry:i64=tx.query_row("SELECT expires FROM feedback WHERE library=?1 AND id=?2 AND target=?3 AND expires>?4",params![library,previous,target,now],|r|r.get(0))?;
                expires=expires.min(expiry);
            } else if kind=="retract" { return Err(unavailable()); }
            let id=agr_platform::new_id().map_err(|_|unavailable())?;
            tx.execute("INSERT INTO feedback VALUES (?1,?2,?3,?4,?5,?6,?7)",params![library,id,target,alternative,now,expires,payload.to_string()])?;
            Ok(id)
        })
    }

    /// Recent inference examples with source identities, response and labels.
    /// Image inputs require external reconstruction verified against their digest.
    pub fn examples(
        &self,
        library: &str,
        identity: Option<&str>,
        after: Option<(i64, &str)>,
    ) -> rusqlite::Result<Vec<Value>> {
        let requests = self.inspect_filtered(
            library,
            &Filter {
                identity,
                kind: Some("request"),
                after,
                payloads: true,
                ..Filter::default()
            },
        )?;
        self.write(|tx,now| {
            let mut output=Vec::new();
            for request in requests {
                let Some(id)=request["id"].as_str() else { continue };
                let response:Option<String>=tx.query_row("SELECT payload FROM records WHERE library=?1 AND id=?2 AND kind='response' AND expires>?3",params![library,format!("{id}:terminal"),now],|r|r.get(0)).optional()?;
                let response=response.and_then(|text|serde_json::from_str::<Value>(&text).ok());
                let images=request["payload"]["messages"].as_array().is_some_and(|messages|messages.iter().any(|message|message["parts"].as_array().is_some_and(|parts|parts.iter().any(|part|part["type"]=="image"))));
                let complete=response.as_ref().is_some_and(|response|response["status"]=="Completed");
                let labels=read_labels(tx,library,id,now)?;
                let mut preferences=Vec::new();
                for label in &labels {
                    if label["active"]!=true || label["feedback"]["kind"]!="preference" || label["target"]!=id {continue;}
                    let Some(other)=label["alternative"].as_str() else {continue};
                    let other_response:Option<String>=tx.query_row("SELECT payload FROM records WHERE library=?1 AND id=?2 AND kind='response' AND expires>?3",params![library,format!("{other}:terminal"),now],|r|r.get(0)).optional()?;
                    if let Some(other_response)=other_response.and_then(|text|serde_json::from_str::<Value>(&text).ok()) {
                        preferences.push(json!({"prompt":request["payload"]["messages"],"chosen":response,"rejected":other_response,
                            "chosen_request":id,"rejected_request":other,"label":label["id"],"expires":label["expires"],
                            "image_reconstruction_required":images}));
                    }
                }
                // Recheck request visibility inside this transaction before returning it.
                let present:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM records WHERE library=?1 AND id=?2 AND expires>?3)",params![library,id,now],|r|r.get(0))?;
                if present {
                    let mut events=tx.prepare("SELECT id,kind,payload,expires FROM records WHERE library=?1 AND run=?2 AND expires>?3 AND kind NOT IN ('request','response','stream') ORDER BY captured,id")?;
                    let events=events.query_map(params![library,request["run"].as_str(),now],|row|{
                        let data:String=row.get(2)?;
                        Ok(json!({"id":row.get::<_,String>(0)?,"kind":row.get::<_,String>(1)?,"payload":serde_json::from_str::<Value>(&data).ok(),"expires":row.get::<_,i64>(3)?}))
                    })?.collect::<rusqlite::Result<Vec<_>>>()?;
                    output.push(json!({"version":1,"request":request,"response":response,"feedback":labels,"preference_pairs":preferences,"workflow_events":events,
                        "complete_response":complete,"image_reconstruction_required":images,"text_example_eligible":complete&&!images,
                        "behavior_log_probabilities":null}));
                }
            }
            Ok(output)
        })
    }

    pub fn labels(&self, library: &str, target: &str) -> rusqlite::Result<Vec<Value>> {
        self.write(|tx, now| read_labels(tx, library, target, now))
    }
}

fn read_labels(
    tx: &Transaction<'_>,
    library: &str,
    target: &str,
    now: i64,
) -> rusqlite::Result<Vec<Value>> {
    let mut statement=tx.prepare("SELECT f.id,f.target,f.alternative,f.captured,f.expires,f.payload,
        NOT EXISTS (SELECT 1 FROM feedback newer WHERE newer.library=f.library AND newer.expires>?3 AND json_extract(newer.payload,'$.supersedes')=f.id)
        AND json_extract(f.payload,'$.kind')<>'retract'
        FROM feedback f WHERE f.library=?1 AND (f.target=?2 OR f.alternative=?2) AND f.expires>?3 ORDER BY f.captured,f.id")?;
    statement.query_map(params![library,target,now],|r|{
        let payload:String=r.get(5)?;
        Ok(json!({"id":r.get::<_,String>(0)?,"target":r.get::<_,String>(1)?,"alternative":r.get::<_,Option<String>>(2)?,
            "captured":r.get::<_,i64>(3)?,"expires":r.get::<_,i64>(4)?,"feedback":serde_json::from_str::<Value>(&payload).ok(),"active":r.get::<_,bool>(6)?}))
    })?.collect()
}

fn insert(
    tx: &Transaction<'_>,
    exchange: &Exchange,
    id: &str,
    kind: &str,
    payload: &Value,
    now: i64,
) -> rusqlite::Result<bool> {
    if exchange.expires <= now {
        return Ok(false);
    }
    let c = &exchange.context;
    if tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM runs WHERE library=?1 AND run=?2 AND removed=1)",
        params![c.library, c.run],
        |r| r.get::<_, bool>(0),
    )? {
        return Ok(false);
    }
    for media in c.media.iter().chain(c.item.iter()) {
        if tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM removals WHERE library=?1 AND media=?2)",
            params![c.library, media],
            |r| r.get::<_, bool>(0),
        )? {
            tx.execute(
                "UPDATE runs SET removed=1 WHERE library=?1 AND run=?2",
                params![c.library, c.run],
            )?;
            tx.execute(
                "DELETE FROM records WHERE library=?1 AND run=?2",
                params![c.library, c.run],
            )?;
            return Ok(false);
        }
    }
    let changed=tx.execute("INSERT INTO records VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11) ON CONFLICT(library,id) DO NOTHING",params![c.library,id,c.run,c.attempt,c.stage,c.job,c.item,kind,now,exchange.expires,payload.to_string()])?;
    if changed > 0 {
        if let Some(attempt) = &c.attempt {
            tx.execute("INSERT OR IGNORE INTO dependencies SELECT library,?2,media FROM dependencies WHERE library=?1 AND record=?3",
                params![c.library,id,format!("exchange:{attempt}")])?;
        }
        for media in c.media.iter().chain(c.item.iter()) {
            tx.execute(
                "INSERT OR IGNORE INTO dependencies VALUES (?1,?2,?3)",
                params![c.library, id, media],
            )?;
        }
    }
    Ok(changed > 0)
}

impl Sink for Store {
    fn event(&self, context: &Context, key: &str, kind: &str, payload: &Value) {
        if self.record(context, key, kind, payload).is_err() {
            self.gap();
        }
    }
    fn pending(&self, library: &str) -> Vec<String> {
        self.write(|tx,now| {
            let mut statement=tx.prepare(
                "SELECT r.attempt FROM records r
                 LEFT JOIN records settlement ON settlement.library=r.library
                   AND settlement.id='event:'||r.run||':settlement:'||r.attempt
                 WHERE r.library=?1 AND r.kind='request' AND r.expires>?2
                   AND (settlement.id IS NULL OR
                        (r.job IS NOT NULL AND json_extract(settlement.payload,'$.state')='used'
                         AND NOT EXISTS (SELECT 1 FROM records e WHERE e.library=r.library AND e.attempt=r.attempt
                           AND e.kind IN ('validation','description_published','publication_processed','publication_fenced','recovered_publication'))))
                 ORDER BY r.captured DESC LIMIT 1000")?;
            statement.query_map(params![library,now],|r|r.get(0))?.collect()
        }).unwrap_or_else(|_|{self.gap();Vec::new()})
    }

    fn settled(&self, library: &str, attempt: &str, state: &str, publication: Option<&str>) {
        let result=self.write(|tx,now| {
            let row=tx.query_row("SELECT run,stage,job,item,expires FROM records WHERE library=?1 AND id=?2 AND expires>?3",
                params![library,format!("exchange:{attempt}"),now],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,Option<String>>(2)?,r.get::<_,Option<String>>(3)?,r.get::<_,i64>(4)?))).optional()?;
            let Some((run,stage,job,item,expires))=row else {return Ok(())};
            let id=format!("event:{run}:settlement:{attempt}");
            let publication_id=format!("event:{run}:recovered_publication:{attempt}");
            let exchange=Exchange{context:Context{library:library.into(),run,attempt:Some(attempt.into()),stage,job,item,media:Vec::new(),binding:Value::Null},id:String::new(),expires};
            insert(tx,&exchange,&id,"settlement",&json!({"state":state,"source":"library_receipt"}),now)?;
            if let Some(publication)=publication {
                insert(tx,&exchange,&publication_id,"recovered_publication",
                    &json!({"state":publication,"source":"library_receipt","details_available":false}),now)?;
            }
            Ok(())
        });
        if result.is_err() {
            self.gap();
        }
    }

    fn correction(&self, library: &str, attempt: &str, key: &str, payload: &Value) {
        let result = self.write(|tx, now| {
            let target = format!("exchange:{attempt}");
            let expiry: Option<i64> = tx
                .query_row(
                    "SELECT expires FROM records WHERE library=?1 AND id=?2 AND expires>?3",
                    params![library, target, now],
                    |r| r.get(0),
                )
                .optional()?;
            if let Some(expiry) = expiry {
                tx.execute(
                    "INSERT OR IGNORE INTO feedback VALUES (?1,?2,?3,NULL,?4,?5,?6)",
                    params![
                        library,
                        key,
                        target,
                        now,
                        expiry,
                        json!({"source":"human","kind":"correction","change":payload}).to_string()
                    ],
                )?;
            }
            Ok(())
        });
        if result.is_err() {
            self.gap();
        }
    }

    fn remove(&self, library: &str, item: &str, removed_ms: u64) -> bool {
        let result = self.remove_media(library, item, removed_ms);
        if result.is_err() {
            self.gap();
        }
        result.is_ok()
    }
}

#[cfg(test)]
mod tests;
