//! Indexed, side-effect-free reads against a verified library.

use super::{Connection, Failure, Writable, settings};
use agr_domain::media::Offset;
use agr_domain::similarity::{Input, matches_verified_thumbnail};
use agr_domain::{
    browse::{
        AccountOption, Cursor, CursorOrder, DateCount, DateNode, Details, Direction, Finding,
        Located, Page, Position, Row, Selection, SelectionBase, ThumbnailRef,
    },
    import::{self, AccountValues, Observation, Origin, Place, Summary},
    library::SCHEMA_VERSION,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeSet, HashMap},
    fs::{self, File},
    io::{ErrorKind, Read},
    os::unix::fs::OpenOptionsExt,
    path::Path,
    sync::Arc,
};

pub const PAGE_SIZE: usize = 48;

/// The accounts that hold item `m`, in no particular order.
const ACCOUNTS: &str = "accounts: COLLECT {
    MATCH (m)<-[:AGR_COPY_OF]-(held:AGRCopy)
    MATCH (a:AGRAccount {id: held.account_id})
    RETURN a {.id, .address, .imported, historical: coalesce(held.historical, false)}
}";

/// Whether readers show `node`, which is an item or one account's copy of it.
/// Every view uses this rule. A view of one account tests its copy, because an
/// item stays current while any account's copy is. `Browse::guarded` binds the
/// parameter.
pub(super) fn visible(node: &str) -> String {
    format!("($historical OR NOT coalesce({node}.historical, false))")
}

pub(super) const TITLE: &str = "title: coalesce(m.owner_title, head(COLLECT {
    MATCH (g:AGRGeneratedText {id: m.current_title_id}) RETURN g.text
}))";
pub(super) const DESCRIPTION: &str = "description: coalesce(m.owner_description, head(COLLECT {
    MATCH (g:AGRGeneratedText {id: m.current_description_id}) RETURN g.text
}))";
/// Effective findings and any supporting frames of the current rendition.
const FINDINGS: &str = "findings: COLLECT {
    MATCH (m)<-[:AGR_CLAIM_OF]-(c:AGRClaim {effective: true})-[:AGR_CLAIM_VALUE]->(v:AGRClaimValue)
    RETURN [c.predicate, coalesce(v.owner_name, v.text), COLLECT {
        MATCH (c)-[:AGR_SUPPORTED_BY]->(f:AGRVideoFrame {media_id: m.id, rendition: m.described_input})
        RETURN [f.offset_value, f.offset_timescale]
    }, c.origin = 'owner', coalesce(c.rejected, false), COLLECT {
        MATCH (c)<-[:AGR_COMPETES_WITH]-(r:AGRClaim)-[:AGR_CLAIM_VALUE]->(value:AGRClaimValue)
        WITH value.kind AS kind, toLower(value.text) AS key, min(value.text) AS label
        RETURN label ORDER BY kind, key LIMIT 24
    }, COLLECT {
        MATCH (c)<-[:AGR_UNRESOLVED_WITH]-(:AGRClaim)-[:AGR_CLAIM_VALUE]->(value:AGRClaimValue)
        RETURN DISTINCT value.text AS label ORDER BY label LIMIT 24
    }, c.change, c.restores IS NOT NULL, head(COLLECT {
        MATCH (c)-[:AGR_CLAIM_SUBJECT]->(subject:AGRClaimValue) RETURN coalesce(subject.owner_name, subject.text)
    }), COLLECT { {WEB_CITED} }] AS finding ORDER BY c.predicate, v.text
}";

/// What `read_row` expects for item `m`.
pub(super) fn row_fields() -> String {
    format!(
        "m {{.id, .filename, .kind, .capture_ms, .local_time,
            .thumbnail, .thumbnail_recipe, .thumbnail_bytes, .historical, {TITLE}, {ACCOUNTS}}}"
    )
}

pub struct Browse {
    pub(super) binding: Arc<Writable>,
    pub(super) session: u64,
    pub(super) vector_observation: std::sync::Mutex<(Option<crate::neo4j::VectorIndexState>, u64)>,
    /// Capture-order reads return only items in these date tree nodes.
    pub filter: Option<DateFilter>,
    /// Whether reads include the records that confirmed moves left behind.
    pub historical: bool,
}

/// Selected capture date tree nodes and the time zone that dates items
/// without a local capture time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DateFilter {
    pub nodes: Vec<DateNode>,
    pub zone: String,
}

/// An item's capture date as `YYYY-MM-DD`: its local capture time, else its
/// instant in `$zone`.
pub(super) fn date(m: &str) -> String {
    format!(
        "coalesce(left({m}.local_time, 10), CASE WHEN {m}.capture_ms IS NULL THEN null
            ELSE toString(date(datetime({{epochMillis: {m}.capture_ms, timezone: $zone}}))) END)"
    )
}

/// Whether any node of `$nodes` shows an item. An account's node shows the
/// item only while that account's own copy is visible.
fn in_nodes(m: &str) -> String {
    let (date, item, copy) = (date(m), visible(m), visible("c"));
    format!(
        "ANY(node IN $nodes WHERE
            CASE WHEN node.account IS NULL THEN {item}
                ELSE node.account IN [({m})<-[:AGR_COPY_OF]-(c:AGRCopy) WHERE {copy} | c.account_id] END
            AND CASE WHEN node.unknown THEN {date} IS NULL
                ELSE node.prefix = '' OR {date} STARTS WITH node.prefix END)"
    )
}

impl DateFilter {
    fn params(&self, params: &mut Value) {
        params["zone"] = json!(self.zone);
        params["nodes"] = self
            .nodes
            .iter()
            .map(|node| json!({"account": node.account, "prefix": node.prefix(), "unknown": node.unknown}))
            .collect();
    }
}

pub struct Observed<T> {
    /// Compare notices against the revision at which the work began.
    pub baseline: u64,
    pub started: u64,
    pub observed: u64,
    pub value: T,
}

impl Connection {
    pub fn open_for_browse(&self, library: &str, session: u64) -> Result<Browse, Failure> {
        self.open_browse(Some(library), session)
    }

    pub fn open_bound_for_browse(&self, session: u64) -> Result<Browse, Failure> {
        self.open_browse(None, session)
    }

    fn open_browse(&self, library: Option<&str>, session: u64) -> Result<Browse, Failure> {
        let (binding, opened) = self.attach(false)?;
        if library.is_some_and(|library| binding.library_id != library) {
            return Err(Failure::WrongLibrary);
        }
        if opened.upgrade_required || binding.upgrade_intent()?.is_some() {
            return Err(Failure::UpgradeRequired);
        }
        Ok(Browse {
            binding: Arc::new(binding),
            session,
            vector_observation: std::sync::Mutex::default(),
            filter: None,
            historical: false,
        })
    }
}

impl Browse {
    /// Read through a library that is already open for writing.
    pub(super) fn of(binding: Arc<Writable>) -> Self {
        Self {
            binding,
            session: 0,
            vector_observation: std::sync::Mutex::default(),
            filter: None,
            historical: false,
        }
    }

    pub fn library_id(&self) -> &str {
        &self.binding.library_id
    }

    pub fn with_exchange_removals<T>(&self, read: impl FnOnce() -> T) -> Result<T, Failure> {
        self.binding.with_exchange_removals(read)
    }

    /// What cursors bind besides their own scope: the session and the
    /// historical filter. Changing either restarts paging.
    pub(super) fn epoch(&self) -> u64 {
        self.session * 2 + u64::from(self.historical)
    }

    pub fn root(&self) -> &Path {
        self.binding.browse_assets()
    }

    pub fn revision(&self) -> Result<u64, Failure> {
        let rows = self.binding.store().select(
            "CALL db.info() YIELD id WHERE id = $database
             MATCH (l:AGRLibrary {key: 'library', id: $library, schema: $schema})
             RETURN l.revision",
            json!({
                "database": self.binding.database_id(),
                "library": self.binding.library_id,
                "schema": SCHEMA_VERSION,
            }),
        )?;
        match rows.as_slice() {
            [row] => row[0].as_u64().ok_or(Failure::Protocol),
            _ => Err(Failure::WrongLibrary),
        }
    }

    pub fn consistent<T>(
        &self,
        read: impl Fn(&Self) -> Result<T, Failure>,
    ) -> Result<Observed<T>, Failure> {
        let baseline = self.revision()?;
        let mut started = baseline;
        for _ in 0..2 {
            let value = read(self)?;
            let observed = self.revision()?;
            if started == observed {
                return Ok(Observed {
                    baseline,
                    started,
                    observed,
                    value,
                });
            }
            started = observed;
        }
        let value = read(self)?;
        let observed = self.revision()?;
        Ok(Observed {
            baseline,
            started,
            observed,
            value,
        })
    }

    pub(super) fn query(
        &self,
        statement: &str,
        mut params: Value,
    ) -> Result<Vec<Vec<Value>>, Failure> {
        let statement = self.guarded(statement, &mut params);
        self.binding.store().select(&statement, params)
    }

    /// The rows of these items that still exist, in this order.
    pub(super) fn rows(&self, ids: &[&String]) -> Result<Vec<Row>, Failure> {
        self.query(
            &format!(
                "UNWIND range(0,size($ids)-1) AS position
                 WITH position, $ids[position] AS media
                 MATCH (m:AGRMedia {{id:media}})
                 RETURN {} AS result ORDER BY position",
                row_fields()
            ),
            json!({"ids": ids}),
        )?
        .iter()
        .map(|row| read_row(&row[0]))
        .collect()
    }

    pub(super) fn guarded(&self, statement: &str, params: &mut Value) -> String {
        params["library"] = json!(self.binding.library_id);
        params["schema"] = json!(SCHEMA_VERSION);
        params["database"] = json!(self.binding.database_id());
        params["historical"] = json!(self.historical);
        // Graph and database identity are checked in the same statement as the
        // read. The surrounding revision reads catch an invalidated binding.
        format!(
            "CALL db.info() YIELD id WHERE id = $database
                 MATCH (:AGRLibrary {{key: 'library', id: $library, schema: $schema}})
                 CALL () {{ {statement} }} RETURN result",
        )
    }

    pub fn accounts(&self) -> Result<Vec<AccountOption>, Failure> {
        let rows = self.query(
            "MATCH (a:AGRAccount)
             WHERE EXISTS {
                 MATCH (c:AGRCopy) WHERE c.account_id = a.id
             }
             RETURN a {.id, .address, .imported} AS result",
            json!({}),
        )?;
        accounts(rows.iter().map(|row| &row[0]))
    }

    pub fn page(&self, scope: Option<&str>, cursor: Option<&Cursor>) -> Result<Page, Failure> {
        let (direction, position) = match cursor {
            Some(cursor)
                if cursor.library_id == self.binding.library_id
                    && cursor.epoch == self.epoch()
                    && cursor.account_id.as_deref() == scope =>
            {
                if cursor.order != CursorOrder::Capture {
                    return Err(Failure::Protocol);
                }
                (cursor.direction, Some(&cursor.position))
            }
            Some(_) => return Err(Failure::Protocol),
            None => (Direction::Earlier, None),
        };
        let mut rows = self.seek(scope, direction, position, PAGE_SIZE + 1)?;
        let more = rows.len() > PAGE_SIZE;
        rows.truncate(PAGE_SIZE);
        if direction == Direction::Later {
            rows.reverse();
        }
        // A live cursor can find an empty edge after a removal. Keep the other
        // retained edge in the controller instead of manufacturing a new key.
        let (later, earlier) = match direction {
            Direction::Earlier => (position.is_some(), more),
            Direction::Later => (more, true),
        };
        Ok(self.make_page(scope, rows, later, earlier))
    }

    pub fn around(&self, scope: Option<&str>, id: &str) -> Result<Located<Page>, Failure> {
        Ok(match self.find_row(scope, id)? {
            Located::Found(row) => {
                Located::Found(self.around_position(scope, &row.position, Some(row.clone()))?)
            }
            Located::Hidden => Located::Hidden,
            Located::OutsideAccount => Located::OutsideAccount,
            Located::Missing => Located::Missing,
        })
    }

    pub fn around_position(
        &self,
        scope: Option<&str>,
        position: &Position,
        center: Option<Row>,
    ) -> Result<Page, Failure> {
        let mut newer = self.seek(scope, Direction::Later, Some(position), PAGE_SIZE / 2 + 1)?;
        let later = newer.len() > PAGE_SIZE / 2;
        newer.truncate(PAGE_SIZE / 2);
        newer.reverse();
        newer.extend(center);
        let room = PAGE_SIZE - newer.len();
        let mut older = self.seek(scope, Direction::Earlier, Some(position), room + 1)?;
        let earlier = older.len() > room;
        older.truncate(room);
        newer.append(&mut older);
        Ok(self.make_page(scope, newer, later, earlier))
    }

    fn make_page(&self, scope: Option<&str>, rows: Vec<Row>, later: bool, earlier: bool) -> Page {
        let cursor = |direction, row: &Row| Cursor {
            library_id: self.binding.library_id.clone(),
            epoch: self.epoch(),
            account_id: scope.map(str::to_owned),
            direction,
            position: row.position.clone(),
            order: CursorOrder::Capture,
        };
        Page {
            later: rows
                .first()
                .filter(|_| later)
                .map(|row| cursor(Direction::Later, row)),
            earlier: rows
                .last()
                .filter(|_| earlier)
                .map(|row| cursor(Direction::Earlier, row)),
            rows,
        }
    }

    fn seek(
        &self,
        scope: Option<&str>,
        direction: Direction,
        from: Option<&Position>,
        limit: usize,
    ) -> Result<Vec<Row>, Failure> {
        use Segment::{Dated, DifferentInstant, SameInstant, Unknown};
        let segments = match (direction, from) {
            (Direction::Earlier, None) => &[Dated, Unknown][..],
            (Direction::Later, None) => &[Unknown, Dated],
            (
                Direction::Earlier,
                Some(Position {
                    instant_ms: Some(_),
                    ..
                }),
            ) => &[SameInstant, DifferentInstant, Unknown],
            (
                Direction::Later,
                Some(Position {
                    instant_ms: Some(_),
                    ..
                }),
            ) => &[SameInstant, DifferentInstant],
            (Direction::Earlier, Some(_)) => &[Unknown],
            (Direction::Later, Some(_)) => &[Unknown, Dated],
        };
        let mut rows = Vec::with_capacity(limit);
        for segment in segments {
            let remaining = limit - rows.len();
            if remaining == 0 {
                break;
            }
            let bound = from.filter(|key| key.instant_ms.is_none() || *segment != Unknown);
            let statement = segment.statement(
                scope.is_some(),
                direction,
                bound.is_some(),
                self.filter.is_some(),
            );
            let mut params = json!({
                "account": scope,
                "instant": from.and_then(|from| from.instant_ms),
                "after": bound.map(|key| key.id.as_str()),
                "limit": remaining,
            });
            if let Some(filter) = &self.filter {
                filter.params(&mut params);
            }
            let mut found = self
                .query(&statement, params)?
                .iter()
                .map(|value| read_row(&value[0]))
                .collect::<Result<Vec<_>, _>>()?;
            found.sort_unstable_by(|a, b| match direction {
                Direction::Earlier => b.position.cmp(&a.position),
                Direction::Later => a.position.cmp(&b.position),
            });
            rows.append(&mut found);
        }
        Ok(rows)
    }

    pub fn find_row(&self, scope: Option<&str>, id: &str) -> Result<Located<Row>, Failure> {
        let rows = self.query(
            &format!(
                "MATCH (m:AGRMedia {{id: $id}}) RETURN {} AS result",
                row_fields()
            ),
            json!({"id": id}),
        )?;
        Ok(match locate(rows, scope, read_row)? {
            Located::Found(row) if !self.historical && row.historical_in(scope) => Located::Hidden,
            located => located,
        })
    }

    /// An open item after the view changed. One that the date filter leaves
    /// out is still in the library, so it is hidden and not missing.
    pub fn find_shown(&self, scope: Option<&str>, id: &str) -> Result<Located<Row>, Failure> {
        Ok(match self.find_row(scope, id)? {
            Located::Found(_) if !self.in_filter(id)? => Located::Hidden,
            located => located,
        })
    }

    /// Details open for a hidden item too, so a link to it can explain itself.
    pub fn details(&self, scope: Option<&str>, id: &str) -> Result<Located<Details>, Failure> {
        let rows = self.query(
            &format!("MATCH (m:AGRMedia {{id: $id}}) RETURN m {{.*, {TITLE}, {DESCRIPTION}, {}, {ACCOUNTS}}} AS result",
                FINDINGS.replace("{WEB_CITED}", crate::web::CITED)),
            json!({"id": id}),
        )?;
        locate(rows, scope, |value| {
            let row = read_row(value)?;
            let origin = || -> Result<_, Failure> {
                if value["owner_capture"].is_string()
                    || row.position.instant_ms.is_none() && row.local_time.is_none()
                {
                    return Ok(None);
                }
                let viewer_key = if row.position.instant_ms.is_some() {
                    "viewer_capture"
                } else {
                    "viewer_local"
                };
                if value[viewer_key].is_string() {
                    return Ok(Some((Origin::Viewer, None)));
                }
                let summary =
                    Summary::from_json(value["summary"].as_str().ok_or(Failure::Protocol)?)
                        .ok_or(Failure::Protocol)?;
                let Some((source, origin)) =
                    summary.capture_origin(row.position.instant_ms.is_some())
                else {
                    return Ok(None);
                };
                let observations = self.query(
                    "MATCH (s:AGRSource {key: $source})-[:AGR_SOURCE_OF]->(:AGRMedia {id: $id})
                     MATCH (:AGRObservation {key: $observation})-[:AGR_OBSERVED_IN]->(s)
                     RETURN CASE WHEN $sidecar THEN s.sidecar_locator ELSE s.path END AS result",
                    json!({
                        "id": id, "source": source, "sidecar": origin == Origin::Sidecar,
                        "observation": format!("{source}:{}", origin.code()),
                    }),
                )?;
                Ok(Some((
                    origin,
                    observations
                        .first()
                        .and_then(|entry| optional_string(&entry[0])),
                )))
            };
            let (capture_origin, capture_source) =
                origin()?.map_or((None, None), |(origin, path)| (Some(origin), path));
            let account_values = if row.accounts.len() > 1 {
                let seen = self.query(
                    &format!("MATCH (m:AGRMedia {{id: $id}}) {OBSERVED} AS result"),
                    json!({"id": id}),
                )?;
                account_values(&seen)?.remove(id).unwrap_or_default()
            } else {
                vec![]
            };
            Ok(Details {
                row,
                account_values,
                capture_origin,
                owner_capture: optional_string(&value["owner_capture"]),
                owner_title: value["owner_title"].is_string(),
                owner_description: value["owner_description"].is_string(),
                owner_place: value["owner_place"].is_string(),
                capture_source,
                caption: optional_string(&value["caption"]),
                description: optional_string(&value["description"]),
                description_revision: optional_string(&value["current_description_id"]),
                capture_place: if let Some(place) = optional_string(&value["owner_place"]) {
                    Some(place)
                } else if value["capture_place_revision"] == value["place_input"] {
                    optional_string(&value["capture_place"])
                } else {
                    None
                },
                capture_place_attribution: value["owner_place"]
                    .is_null()
                    .then(|| optional_string(&value["capture_place_attribution"]))
                    .flatten(),
                location: value["latitude"]
                    .as_f64()
                    .zip(value["longitude"].as_f64())
                    .and_then(|(lat, lon)| Place::new(lat, lon, value["altitude"].as_f64())),
                location_from_viewer: value["viewer_location"] == true,
                format: optional_string(&value["format"]),
                dimensions: value["width"].as_u64().zip(value["height"].as_u64()),
                duration_ms: value["duration_ms"].as_i64(),
                poster_ms: value["thumbnail_frame_ms"].as_i64(),
                findings: findings(&value["findings"])?,
                transfers: self.transfer_history(id)?,
                returns: self.transfer_returns(&[id.to_owned()])?,
            })
        })
    }

    pub fn count(&self, scope: Option<&str>, selection: &Selection) -> Result<u64, Failure> {
        let mut count = match &selection.base {
            SelectionBase::Explicit => 0,
            SelectionBase::Single(id) => self.shown(scope, &[id])?.len() as u64,
            SelectionBase::All => number(&self.base(scope, None, false)?)?,
            SelectionBase::Range { low, high } => {
                number(&self.base(scope, Some((low, high)), false)?)?
            }
        };
        // Overrides are looked up by unique ID. They never expand the scope.
        for ids in selection.overrides.keys().collect::<Vec<_>>().chunks(256) {
            for key in self.shown(scope, ids)? {
                match (
                    selection.includes_by_default(&key),
                    selection.contains(&key),
                ) {
                    (false, true) => count += 1,
                    (true, false) => count = count.saturating_sub(1),
                    _ => {}
                }
            }
        }
        Ok(count)
    }

    /// Which of these items the current view shows.
    fn shown(&self, scope: Option<&str>, ids: &[&String]) -> Result<Vec<Position>, Failure> {
        let mut params = json!({"ids": ids, "account": scope});
        let predicate = match (&self.filter, scope) {
            (Some(filter), None) => {
                filter.params(&mut params);
                in_nodes("m")
            }
            (_, None) => visible("m"),
            (_, Some(_)) => format!(
                "EXISTS {{ MATCH (copy:AGRCopy {{key: m.id + ':' + $account}})-[:AGR_COPY_OF]->(m) WHERE {} }}",
                visible("copy")
            ),
        };
        self.query(
            &format!(
                "UNWIND $ids AS requested MATCH (m:AGRMedia {{id: requested}}) WHERE {predicate}
                 RETURN {{id: m.id, instant: m.capture_ms}} AS result"
            ),
            params,
        )?
        .iter()
        .map(|row| {
            Ok(Position {
                id: string(&row[0]["id"])?,
                instant_ms: row[0]["instant"].as_i64(),
            })
        })
        .collect()
    }

    /// The items in a selection, as media IDs. An ID that the view no longer
    /// shows is dropped, so a hidden item can't be removed with the rest.
    pub fn resolve(
        &self,
        scope: Option<&str>,
        selection: &Selection,
    ) -> Result<Vec<String>, Failure> {
        let mut chosen: Vec<&String> = Vec::new();
        let mut ids: BTreeSet<String> = match &selection.base {
            SelectionBase::Explicit => BTreeSet::new(),
            SelectionBase::Single(id) => {
                chosen.push(id);
                BTreeSet::new()
            }
            SelectionBase::All => strings(&self.base(scope, None, true)?)?,
            SelectionBase::Range { low, high } => {
                strings(&self.base(scope, Some((low, high)), true)?)?
            }
        };
        chosen.extend(
            selection
                .overrides
                .iter()
                .filter_map(|(id, &included)| included.then_some(id)),
        );
        for chosen in chosen.chunks(256) {
            ids.extend(self.shown(scope, chosen)?.into_iter().map(|key| key.id));
        }
        ids.retain(|id| selection.overrides.get(id) != Some(&false));
        Ok(ids.into_iter().collect())
    }

    /// How many of these items also have a copy in an account outside
    /// `accounts`.
    pub fn held_elsewhere(&self, ids: &[String], accounts: &[String]) -> Result<u64, Failure> {
        let rows = self.query(
            "MATCH (c:AGRCopy) WHERE c.media_id IN $ids AND NOT c.account_id IN $accounts
             RETURN count(DISTINCT c.media_id) AS result",
            json!({"ids": ids, "accounts": accounts}),
        )?;
        number(&rows.first().ok_or(Failure::Protocol)?[0])
    }

    /// Whether the filter, if any, holds item `id`.
    pub fn in_filter(&self, id: &str) -> Result<bool, Failure> {
        let Some(filter) = &self.filter else {
            return Ok(true);
        };
        let mut params = json!({"id": id});
        filter.params(&mut params);
        let rows = self.query(
            &format!(
                "MATCH (m:AGRMedia {{id: $id}}) RETURN {} AS result",
                in_nodes("m")
            ),
            params,
        )?;
        Ok(rows.first().is_some_and(|row| row[0] == true))
    }

    /// Items with a copy in each account, and every item once, by capture
    /// date in `zone`.
    pub fn date_counts(&self, zone: &str) -> Result<Vec<DateCount>, Failure> {
        let rows = self.query(
            &format!(
                "MATCH (m:AGRMedia)
                 WITH m, {} AS date
                 UNWIND CASE WHEN {} THEN [null] ELSE [] END
                     + [(m)<-[:AGR_COPY_OF]-(c:AGRCopy) WHERE {} | c.account_id] AS account
                 WITH account, date, count(*) AS items
                 RETURN {{account: account, date: date, count: items}} AS result",
                date("m"),
                visible("m"),
                visible("c"),
            ),
            json!({"zone": zone}),
        )?;
        rows.iter()
            .map(|row| {
                let value = &row[0];
                Ok(DateCount {
                    account: optional_string(&value["account"]),
                    date: optional_string(&value["date"]),
                    count: number(&value["count"])?,
                })
            })
            .collect()
    }

    /// The count, or with `ids` the media IDs, of items in the scope, the
    /// filter and the range.
    fn base(
        &self,
        scope: Option<&str>,
        range: Option<(&Position, &Position)>,
        ids: bool,
    ) -> Result<Value, Failure> {
        // A copy carries the same capture time as its item.
        let (label, id, account) = if scope.is_some() {
            ("AGRCopy", "m.media_id", "m.account_id = $account")
        } else {
            ("AGRMedia", "m.id", "true")
        };
        let bounds = if range.is_some() {
            format!(
                "AND (
                ($loTime IS NULL AND (m.capture_ms IS NOT NULL OR {id} >= $loId)) OR
                ($loTime IS NOT NULL AND (m.capture_ms > $loTime OR
                    (m.capture_ms = $loTime AND {id} >= $loId)))
             ) AND (
                ($hiTime IS NULL AND m.capture_ms IS NULL AND {id} <= $hiId) OR
                ($hiTime IS NOT NULL AND (m.capture_ms IS NULL OR m.capture_ms < $hiTime OR
                    (m.capture_ms = $hiTime AND {id} <= $hiId)))
             )"
            )
        } else {
            String::new()
        };
        let dated = match (&self.filter, scope) {
            (Some(_), None) => in_nodes("m"),
            _ => visible("m"),
        };
        let result = if ids {
            format!("collect({id})")
        } else {
            "count(m)".to_owned()
        };
        let mut params = json!({
            "account": scope,
            "loTime": range.and_then(|(lo, _)| lo.instant_ms),
            "hiTime": range.and_then(|(_, hi)| hi.instant_ms),
            "loId": range.map(|(lo, _)| &lo.id),
            "hiId": range.map(|(_, hi)| &hi.id),
        });
        if let Some(filter) = &self.filter {
            filter.params(&mut params);
        }
        let rows = self.query(
            &format!(
                "MATCH (m:{label}) WHERE {account} {bounds} AND {dated} RETURN {result} AS result"
            ),
            params,
        )?;
        rows.first()
            .map(|row| row[0].clone())
            .ok_or(Failure::WrongLibrary)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Segment {
    Dated,
    SameInstant,
    DifferentInstant,
    Unknown,
}

impl Segment {
    fn statement(self, scoped: bool, direction: Direction, bound: bool, filtered: bool) -> String {
        let (cmp, order) = match direction {
            Direction::Earlier => ("<", "DESC"),
            Direction::Later => (">", "ASC"),
        };
        // One account pages its copies, which carry the item's capture time.
        let (label, key, item) = if scoped {
            (
                "AGRCopy",
                "media_id",
                "MATCH (n)-[:AGR_COPY_OF]->(m:AGRMedia)",
            )
        } else {
            ("AGRMedia", "id", "WITH n AS m")
        };
        let (time, id) = match self {
            Self::Dated => (
                "n.capture_ms IS NOT NULL".to_owned(),
                format!("n.{key} IS NOT NULL"),
            ),
            Self::SameInstant => (
                "n.capture_ms = $instant".to_owned(),
                format!("n.{key} {cmp} $after"),
            ),
            Self::DifferentInstant => (
                format!("n.capture_ms {cmp} $instant"),
                format!("n.{key} IS NOT NULL"),
            ),
            Self::Unknown => (
                "n.capture_unknown = true".to_owned(),
                if bound {
                    format!("n.{key} {cmp} $after")
                } else {
                    format!("n.{key} IS NOT NULL")
                },
            ),
        };
        let mut properties = Vec::with_capacity(3);
        let mut filter = Vec::with_capacity(3);
        if scoped {
            properties.push("account_id");
            filter.push("n.account_id = $account");
        }
        properties.push(if self == Self::Unknown {
            "capture_unknown"
        } else {
            "capture_ms"
        });
        properties.push(key);
        filter.extend([time.as_str(), id.as_str()]);
        // shortcut: the date test filters the index scan, so a page of old
        // dates reads every newer item first. Bound capture_ms by the nodes'
        // dates if large libraries make that slow.
        // Capture order filters all accounts only: account nodes do the
        // scoping.
        let shown = if filtered && !scoped {
            in_nodes("n")
        } else {
            visible("n")
        };
        filter.push(shown.as_str());
        let sort = properties
            .iter()
            .map(|name| format!("n.{name} {order}"))
            .collect::<Vec<_>>()
            .join(", ");
        // An unconstrained first page streams the dated index. Continuations
        // require seeks: a scan with a post-filter could consume a dense tie
        // before reaching the next instant.
        let seek = if self == Self::Dated && !scoped {
            ""
        } else {
            " SEEK"
        };
        format!(
            "MATCH (n:{label})
             USING RANGE INDEX{seek} n:{label}({})
             WHERE {}
             WITH n ORDER BY {sort} LIMIT $limit
             {item}
             RETURN {} AS result",
            properties.join(", "),
            filter.join(" AND "),
            row_fields(),
        )
    }
}

fn locate<T>(
    rows: Vec<Vec<Value>>,
    scope: Option<&str>,
    parse: impl FnOnce(&Value) -> Result<T, Failure>,
) -> Result<Located<T>, Failure> {
    let Some(row) = rows.first() else {
        return Ok(Located::Missing);
    };
    let holds = |id| {
        row[0]["accounts"]
            .as_array()
            .is_some_and(|accounts| accounts.iter().any(|account| account["id"] == id))
    };
    if scope.is_some_and(|id| !holds(id)) {
        return Ok(Located::OutsideAccount);
    }
    parse(&row[0]).map(Located::Found)
}

pub(super) fn read_row(value: &Value) -> Result<Row, Failure> {
    let thumbnail = || {
        Some(ThumbnailRef {
            digest: value["thumbnail"].as_str()?.to_owned(),
            recipe: value["thumbnail_recipe"].as_u64()?,
            bytes: value["thumbnail_bytes"].as_u64()?,
        })
    };
    Ok(Row {
        viewer: None,
        position: Position {
            id: string(&value["id"])?,
            instant_ms: value["capture_ms"].as_i64(),
        },
        accounts: accounts(
            value["accounts"]
                .as_array()
                .ok_or(Failure::Protocol)?
                .iter(),
        )?,
        filename: string(&value["filename"])?,
        title: optional_string(&value["title"]),
        kind: string(&value["kind"])?,
        local_time: optional_string(&value["local_time"]),
        thumbnail: thumbnail(),
        historical: value["historical"] == true,
    })
}

fn accounts<'a>(values: impl Iterator<Item = &'a Value>) -> Result<Vec<AccountOption>, Failure> {
    let mut accounts = values
        .map(|value| {
            Ok(AccountOption {
                id: string(&value["id"])?,
                address: string(&value["address"])?,
                imported: value["imported"].as_bool().unwrap_or_default(),
                historical: value["historical"] == true,
            })
        })
        .collect::<Result<Vec<_>, Failure>>()?;
    accounts.sort_unstable_by(|a, b| (&a.address, &a.id).cmp(&(&b.address, &b.id)));
    Ok(accounts)
}

/// Follows a match of items `m` and returns what each of their sources states.
pub(super) const OBSERVED: &str = "MATCH (m)<-[:AGR_SOURCE_OF]-(s:AGRSource)<-[:AGR_OBSERVED_IN]-(o:AGRObservation)
     WHERE o.origin <> 'viewer' OR o.key = s.viewer_observation
     MATCH (a:AGRAccount {id: s.account_id})
     WITH m, s, o, a ORDER BY o.observed_ms, s.key
     RETURN o {.origin, .instant_ms, .local_time, .caption, media: m.id, source: s.key, address: a.address}";

/// Group `OBSERVED` rows by item. Items whose accounts agree hold no values.
pub(super) fn account_values(
    rows: &[Vec<Value>],
) -> Result<HashMap<String, Vec<AccountValues>>, Failure> {
    let mut items: HashMap<String, Vec<(String, String, Vec<Observation>)>> = HashMap::new();
    for row in rows {
        let value = &row[0];
        let origin = match value["origin"].as_str() {
            Some("sidecar") => Origin::Sidecar,
            Some("embedded") => Origin::Embedded,
            Some("viewer") => Origin::Viewer,
            _ => return Err(Failure::Protocol),
        };
        items.entry(string(&value["media"])?).or_default().push((
            string(&value["address"])?,
            string(&value["source"])?,
            vec![Observation {
                instant_ms: value["instant_ms"].as_i64(),
                local_time: optional_string(&value["local_time"]),
                caption: optional_string(&value["caption"]),
                ..Observation::new(origin)
            }],
        ));
    }
    Ok(items
        .into_iter()
        .map(|(id, sources)| (id, import::account_values(&sources)))
        .collect())
}

fn string(value: &Value) -> Result<String, Failure> {
    optional_string(value).ok_or(Failure::Protocol)
}

fn optional_string(value: &Value) -> Option<String> {
    value.as_str().map(str::to_owned)
}

/// Read only verified, size-bounded JPEG bytes from the private library root.
/// Decode and dimension checks belong to the image loader.
pub fn thumbnail_bytes(root: &Path, asset: &ThumbnailRef) -> Option<Vec<u8>> {
    let input = Input::new(asset.clone())?;
    verified_thumbnail(root, &input).ok()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThumbnailFailure {
    Missing,
    Damaged,
    Unavailable,
}

/// Read a compatible thumbnail, distinguishing confirmed unusable assets
/// from I/O and path verification failures.
pub fn verified_thumbnail(root: &Path, input: &Input) -> Result<Vec<u8>, ThumbnailFailure> {
    let relative = Writable::thumbnail_reference(&input.thumbnail().digest);
    let file = root.join(&relative);
    if settings::verify_path(&file, true).is_err() {
        // A missing child is conclusive only under a verified parent.
        settings::verify_path(root, true).map_err(|_| ThumbnailFailure::Unavailable)?;
        let mut current = root.to_owned();
        for component in Path::new(&relative).components() {
            current.push(component);
            match fs::symlink_metadata(&current) {
                Err(error) if error.kind() == ErrorKind::NotFound => {
                    return Err(ThumbnailFailure::Missing);
                }
                Err(_) => return Err(ThumbnailFailure::Unavailable),
                Ok(_) => settings::verify_path(&current, true)
                    .map_err(|_| ThumbnailFailure::Unavailable)?,
            }
        }
        return Err(ThumbnailFailure::Unavailable);
    }
    if !settings::private_file(&file) {
        return Err(ThumbnailFailure::Unavailable);
    }
    let file = File::options()
        .read(true)
        .custom_flags(0x0100)
        .open(file)
        .map_err(|_| ThumbnailFailure::Unavailable)?;
    let expected = input.thumbnail().bytes;
    let mut bytes = Vec::with_capacity(expected as usize);
    file.take(expected + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| ThumbnailFailure::Unavailable)?;
    matches_verified_thumbnail(input, &bytes)
        .then_some(bytes)
        .ok_or(ThumbnailFailure::Damaged)
}

fn number(value: &Value) -> Result<u64, Failure> {
    value.as_u64().ok_or(Failure::Protocol)
}

fn strings(value: &Value) -> Result<BTreeSet<String>, Failure> {
    value
        .as_array()
        .ok_or(Failure::Protocol)?
        .iter()
        .map(string)
        .collect()
}

fn findings(value: &Value) -> Result<Vec<Finding>, Failure> {
    let rows = value.as_array().ok_or(Failure::Protocol)?;
    rows.iter()
        .map(|row| {
            let text = |i: usize| row[i].as_str().map(str::to_owned).ok_or(Failure::Protocol);
            let offsets = row[2]
                .as_array()
                .ok_or(Failure::Protocol)?
                .iter()
                .map(|at| {
                    let timescale = at[1].as_i64().and_then(|t| i32::try_from(t).ok());
                    at[0]
                        .as_i64()
                        .zip(timescale)
                        .and_then(|(value, timescale)| Offset::new(value, timescale))
                        .ok_or(Failure::Protocol)
                })
                .collect::<Result<_, _>>()?;
            let mut finding = Finding::new(text(0)?, text(1)?, offsets);
            finding.owner = row[3] == true;
            finding.rejected = row[4] == true;
            finding.competing = row[5]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect();
            finding.unresolved = row[6]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect();
            finding.change = optional_string(&row[7]);
            finding.restored = row[8] == true;
            finding.subject = optional_string(&row[9]);
            finding.web = crate::web::cited(&row[10])?;
            Ok(finding)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import_fixture::FixtureLibrary;

    #[test]
    #[ignore = "requires a fresh disposable Neo4j instance"]
    fn disposable_neo4j_browses_capture_time() {
        use agr_domain::import::{exif_time, quicktime_capture};

        let fixture = FixtureLibrary::new();
        fixture.initialize();
        let east = exif_time("1970:01:01 09:00:12", None, Some("+09:00")).0;
        let west = quicktime_capture("1969-12-31T19:00:12-05:00").0;
        assert_eq!((east, west), (Some(12000), Some(12000)));
        fixture.with_store(|store| store.select(
            "CREATE (a:AGRAccount {id: 'a', address: 'alpha@example.invalid', key: 'alpha'}),
                    (b:AGRAccount {id: 'b', address: 'beta@example.invalid', key: 'beta'}),
                    (:AGRAccount {id: 'empty', address: 'empty@example.invalid', key: 'empty'})
             WITH a, b
             UNWIND range(0, 199) AS i
             CREATE (m:AGRMedia {id: right('000' + toString(i), 3),
                 filename: toString(i) + '.jpg', digest: toString(i), kind: 'photo'})
             SET m.capture_ms = CASE WHEN i < 120 AND i % 2 = 0 THEN $east WHEN i < 120 THEN $west
                                     WHEN i < 132 THEN i * 1000 END,
                 m.capture_unknown = CASE WHEN i >= 132 THEN true END,
                 m.local_time = CASE i WHEN 198 THEN '2026-12-12' WHEN 197 THEN '2026-12-12T00:00:01.20' END,
                 m.kind = CASE i WHEN 50 THEN 'video' ELSE 'photo' END
             WITH i, m
             UNWIND CASE WHEN i % 3 = 0 THEN ['a', 'b'] WHEN i % 2 = 0 THEN ['a'] ELSE ['b'] END AS account
             CREATE (:AGRCopy {key: m.id + ':' + account, media_id: m.id, account_id: account,
                 capture_ms: m.capture_ms, capture_unknown: m.capture_unknown})-[:AGR_COPY_OF]->(m)",
            json!({"east": east, "west": west}),
        ).unwrap());
        fixture.query(
            "MATCH (m:AGRMedia {id: '050'})
             CREATE (:AGRSource {key: 'a1'})-[:AGR_SOURCE_OF]->(m),
                    (:AGRSource {key: 'a2'})-[:AGR_SOURCE_OF]->(m)",
        );
        let browse = fixture.browse(1);
        assert_eq!(browse.revision(), Ok(0));
        assert_eq!(
            browse
                .accounts()
                .unwrap()
                .into_iter()
                .map(|account| account.id)
                .collect::<Vec<_>>(),
            ["a", "b"],
        );

        // A filtered page still reads the capture index in order, without a
        // sort, though the date test may skip index rows.
        for (account, filtered) in [(None, false), (Some("a"), false), (None, true)] {
            for direction in [Direction::Earlier, Direction::Later] {
                for segment in [
                    Segment::Dated,
                    Segment::SameInstant,
                    Segment::DifferentInstant,
                    Segment::Unknown,
                ] {
                    let index = match (account, segment) {
                        (None, Segment::Unknown) => "agr_media_unknown",
                        (Some(_), Segment::Unknown) => "agr_copy_unknown",
                        (None, _) => "agr_media_capture",
                        (Some(_), _) => "agr_copy_capture",
                    };
                    let mut params = json!({
                        "account": account,
                        "limit": PAGE_SIZE + 1,
                        "instant": if segment == Segment::DifferentInstant && direction == Direction::Earlier {
                            130000
                        } else {
                            12000
                        },
                        "after": if segment == Segment::Unknown { "168" } else { "060" },
                    });
                    if filtered {
                        DateFilter {
                            nodes: vec![DateNode {
                                year: Some(1970),
                                ..DateNode::default()
                            }],
                            zone: "UTC".into(),
                        }
                        .params(&mut params);
                    }
                    let statement = browse.guarded(
                        &segment.statement(account.is_some(), direction, true, filtered),
                        &mut params,
                    );
                    let plan = browse.binding.store().profile_fixture(&statement, params);
                    let mut work = vec![&plan];
                    let mut index_usage = None;
                    while let Some(node) = work.pop() {
                        let operator = node["operatorType"].as_str().unwrap();
                        assert!(
                            !operator.contains("Sort") && !operator.contains("Top"),
                            "{segment:?} {direction:?} {index}: {operator}"
                        );
                        if node["arguments"]["UsedIndexes"]
                            .as_str()
                            .is_some_and(|used| used.contains(index))
                        {
                            index_usage = Some((operator, node["records"].as_u64().unwrap()));
                        }
                        work.extend(node["children"].as_array().unwrap());
                    }
                    let (operator, rows) = index_usage.expect("the page used its capture index");
                    if segment != Segment::Dated || account.is_some() {
                        assert!(
                            operator.contains("Seek"),
                            "{segment:?} {direction:?} {index}: {operator}"
                        );
                    }
                    assert!(
                        filtered || rows <= (PAGE_SIZE + 1) as u64,
                        "{segment:?} {direction:?} {index}: {rows}"
                    );
                    println!(
                        "{segment:?} {direction:?} {index} filtered={filtered}: {operator}, {rows} index rows"
                    );
                }
            }
        }

        for scope in [None, Some("a"), Some("b"), Some("empty")] {
            let expected = (0..200)
                .filter(|i| match scope {
                    Some("a") => i % 3 == 0 || i % 2 == 0,
                    Some("b") => i % 3 == 0 || i % 2 == 1,
                    Some(_) => false,
                    None => true,
                })
                .map(|i| Position {
                    instant_ms: match i {
                        0..120 => Some(12000),
                        120..132 => Some(i * 1000),
                        _ => None,
                    },
                    id: format!("{i:03}"),
                })
                .collect::<Vec<_>>();
            verify_traversal(&browse, scope, expected);
        }

        for scope in [None, Some("a"), Some("b")] {
            let Located::Found(shared) = browse.find_row(scope, "003").unwrap() else {
                panic!("shared item")
            };
            let addresses: Vec<_> = shared.accounts.iter().map(|a| a.address.as_str()).collect();
            assert_eq!(addresses, ["alpha@example.invalid", "beta@example.invalid"]);
            let one = Selection::single("003");
            assert_eq!(browse.count(scope, &one), Ok(1));
            let mut all = Selection {
                base: SelectionBase::All,
                ..Selection::default()
            };
            let before = browse.count(scope, &all).unwrap();
            all.toggle(&shared.position);
            assert_eq!(browse.count(scope, &all), Ok(before - 1));
        }

        let Located::Found(around) = browse.around(Some("a"), "050").unwrap() else {
            panic!("anchor")
        };
        let videos: Vec<_> = around
            .rows
            .iter()
            .filter(|item| item.kind == "video")
            .collect();
        assert_eq!(videos.len(), 1);
        assert_eq!(videos[0].position.id, "050");
        assert!(matches!(
            browse.around(Some("b"), "050").unwrap(),
            Located::OutsideAccount
        ));
        assert!(matches!(
            browse.around(None, "absent").unwrap(),
            Located::Missing
        ));
        assert_eq!(
            fixture
                .browse(2)
                .page(Some("a"), around.later.as_ref())
                .err(),
            Some(Failure::Protocol),
        );

        let Located::Found(local) = browse.find_row(None, "197").unwrap() else {
            panic!("local time")
        };
        let Located::Found(missing) = browse.find_row(None, "196").unwrap() else {
            panic!("missing time")
        };
        assert_eq!(local.local_time.as_deref(), Some("2026-12-12T00:00:01.20"));
        assert_eq!(missing.local_time, None);
        let mut selection = Selection {
            base: SelectionBase::All,
            ..Selection::default()
        };
        selection.toggle(&local.position);
        assert_eq!(browse.count(None, &selection), Ok(199));
        selection.range(
            local.position,
            around
                .rows
                .iter()
                .find(|row| row.position.id == "050")
                .unwrap()
                .position
                .clone(),
        );
        assert_eq!(browse.count(None, &selection), Ok(53));
        assert_eq!(browse.count(Some("a"), &selection), Ok(35));

        // The date tree counts each account's items and every item once, and
        // dates items without local time in the given zone.
        let held = |i: i64, account: Option<&str>| match account {
            Some("a") => i % 3 == 0 || i % 2 == 0,
            Some(_) => i % 3 == 0 || i % 2 == 1,
            None => true,
        };
        let expected_counts = |account: Option<&str>, dated: &str| {
            let count = |range: &mut dyn Iterator<Item = i64>| {
                range.filter(|&i| held(i, account)).count() as u64
            };
            let mut counts = vec![
                (dated.to_owned(), count(&mut (0..132))),
                ("2026-12-12".to_owned(), count(&mut (197..199))),
                (String::new(), count(&mut (132..197).chain(199..200))),
            ];
            counts.sort();
            counts
        };
        for (zone, dated) in [("UTC", "1970-01-01"), ("Pacific/Honolulu", "1969-12-31")] {
            let counts = browse.date_counts(zone).unwrap();
            for account in [None, Some("a"), Some("b")] {
                let mut found: Vec<_> = counts
                    .iter()
                    .filter(|entry| entry.account.as_deref() == account)
                    .map(|entry| (entry.date.clone().unwrap_or_default(), entry.count))
                    .collect();
                found.sort();
                assert_eq!(found, expected_counts(account, dated), "{zone} {account:?}");
            }
        }
        let node = |account: Option<&str>, year, month, day, unknown| DateNode {
            account: account.map(str::to_owned),
            year,
            month,
            day,
            unknown,
        };
        let all = Selection {
            base: SelectionBase::All,
            ..Selection::default()
        };
        let mut dated = fixture.browse(1);
        let mut filtered = |nodes: Vec<DateNode>, zone: &str| {
            dated.filter = Some(DateFilter {
                nodes,
                zone: zone.into(),
            });
            (
                dated.count(None, &all).unwrap(),
                dated.resolve(None, &all).unwrap(),
            )
        };
        let ids = |range: std::ops::Range<i64>, account: Option<&str>| {
            range
                .filter(|&i| held(i, account))
                .map(|i| format!("{i:03}"))
                .collect::<Vec<_>>()
        };
        // Items with only a local date sort among unknown times yet belong to
        // their day.
        assert_eq!(
            filtered(
                vec![node(None, Some(2026), Some(12), Some(12), false)],
                "UTC"
            ),
            (2, ids(197..199, None))
        );
        // Overlapping nodes count each item once.
        let day = node(Some("b"), Some(1970), Some(1), Some(1), false);
        let union = vec![day.clone(), node(None, Some(1970), None, None, false)];
        assert_eq!(filtered(union, "UTC"), (132, ids(0..132, None)));
        assert_eq!(
            filtered(vec![day.clone()], "UTC"),
            (ids(0..132, Some("b")).len() as u64, ids(0..132, Some("b")))
        );
        assert_eq!(filtered(vec![day.clone()], "Pacific/Honolulu").0, 0);
        assert_eq!(
            filtered(
                vec![node(None, Some(1969), None, None, false)],
                "Pacific/Honolulu"
            )
            .0,
            132
        );
        let unknown = ids(132..197, None)
            .into_iter()
            .chain(ids(199..200, None))
            .collect::<Vec<_>>();
        assert_eq!(
            filtered(vec![node(None, None, None, None, true)], "UTC"),
            (66, unknown)
        );
        assert_eq!(
            filtered(vec![node(Some("a"), None, None, None, false)], "UTC").1,
            ids(0..200, Some("a"))
        );
        // Pages of a filtered view keep capture order in both directions.
        dated.filter = Some(DateFilter {
            nodes: vec![day, node(None, None, None, None, true)],
            zone: "UTC".into(),
        });
        let expected = (0..200)
            .filter(|&i| (i < 132 && held(i, Some("b"))) || (132..197).contains(&i) || i == 199)
            .map(|i| Position {
                instant_ms: match i {
                    0..120 => Some(12000),
                    120..132 => Some(i * 1000),
                    _ => None,
                },
                id: format!("{i:03}"),
            })
            .collect();
        verify_traversal(&dated, None, expected);
        assert!(dated.in_filter("001").unwrap());
        assert!(!dated.in_filter("002").unwrap());
        // Selected items that also have a copy in an account outside the
        // selection.
        assert_eq!(
            browse.held_elsewhere(&["003".into(), "004".into(), "005".into()], &["a".into()]),
            Ok(2)
        );

        let read = browse.consistent(|db| db.page(None, None)).unwrap();
        assert_eq!(
            (read.started, read.observed, read.value.rows.len()),
            (0, 0, PAGE_SIZE)
        );
        let first = read.value;
        let cursor = first.earlier.as_ref().unwrap();
        let writer = fixture.open("app").unwrap();
        writer.fixture_delayed_commit(
            "CREATE (c:AGRAccount {id: 'c', address: 'new@example.invalid', key: 'new'})
             CREATE (:AGRCopy {key: 'new:c', media_id: 'new', account_id: 'c', capture_ms: 999000})
               -[:AGR_COPY_OF]->(:AGRMedia {id: 'new', digest: 'new', filename: 'new.jpg',
               kind: 'photo', capture_ms: 999000})
             CREATE (:AGRCopy {key: 'old:c', media_id: 'old', account_id: 'c', capture_ms: 1000})
               -[:AGR_COPY_OF]->(:AGRMedia {id: 'old', digest: 'old', filename: 'old.jpg',
               kind: 'photo', capture_ms: 1000})
             WITH c MATCH (l:AGRLibrary) SET l.revision = l.revision + 1",
            || {
                assert_eq!(browse.revision(), Ok(0));
                assert!(
                    !browse
                        .accounts()
                        .unwrap()
                        .iter()
                        .any(|account| account.id == "c")
                );
                assert!(matches!(
                    browse.find_row(None, "new").unwrap(),
                    Located::Missing
                ));
            },
        );
        assert_eq!(browse.revision(), Ok(1));
        assert!(
            browse
                .accounts()
                .unwrap()
                .iter()
                .any(|account| account.id == "c")
        );
        let mut after = Some(cursor.clone());
        let mut seen = Vec::new();
        while let Some(cursor) = after {
            let page = browse.page(None, Some(&cursor)).unwrap();
            seen.extend(page.rows.into_iter().map(|row| row.position.id));
            after = page.earlier;
        }
        assert!(seen.iter().any(|id| id == "old"));
        assert!(!seen.iter().any(|id| id == "new"));
        assert_eq!(browse.page(None, None).unwrap().rows[0].position.id, "new");
        fixture.query("MATCH (m:AGRMedia) WHERE m.capture_unknown SET m.capture_ms = 1 REMOVE m.capture_unknown");
        verify_traversal(&browse, None, positions(&fixture));
        fixture.query("MATCH (m:AGRMedia) REMOVE m.capture_ms SET m.capture_unknown = true");
        verify_traversal(&browse, None, positions(&fixture));
    }

    fn positions(fixture: &FixtureLibrary) -> Vec<Position> {
        fixture
            .query("MATCH (m:AGRMedia) RETURN m.id, m.capture_ms")
            .into_iter()
            .map(|row| Position {
                id: row[0].as_str().unwrap().to_owned(),
                instant_ms: row[1].as_i64(),
            })
            .collect()
    }

    fn verify_traversal(browse: &Browse, scope: Option<&str>, mut expected: Vec<Position>) {
        expected.sort_unstable_by(|a, b| b.cmp(a));
        let mut page = browse.page(scope, None).unwrap();
        assert!(page.later.is_none());
        let mut forward = Vec::new();
        loop {
            forward.extend(page.rows.iter().map(|row| row.position.clone()));
            let Some(cursor) = &page.earlier else { break };
            page = browse.page(scope, Some(cursor)).unwrap();
        }
        assert_eq!(forward, expected);
        let mut backward = Vec::new();
        loop {
            backward.extend(page.rows.iter().rev().map(|row| row.position.clone()));
            let Some(cursor) = &page.later else { break };
            page = browse.page(scope, Some(cursor)).unwrap();
        }
        expected.reverse();
        assert_eq!(backward, expected);
    }
}
