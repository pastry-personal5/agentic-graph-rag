//! Themes over effective findings, computed for each request.

use crate::{
    Failure,
    analysis::{DESCRIBED, SCOPE, WAITING},
    browse::{Browse, visible},
};
use agr_domain::themes::{
    Continuation, Items, Kind, List, PEOPLE, Page, Request, Spelling, Theme, concept_key, group,
    nest, rank,
};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::{Duration, Instant},
};

/// How long the app waits for a theme list. The limit is 16 seconds for a list
/// of 100,000 items.
const LIST_DEADLINE: Duration = Duration::from_secs(20);
/// How long the app waits for the items of a theme. The limit is 1.25 seconds.
pub(super) const DEADLINE: Duration = Duration::from_secs(10);
/// A list returns every label and a theme every item ID, in one response.
pub(super) const RESPONSE_LIMIT: usize = 64 * 1024 * 1024;
/// Rows projected in one statement, whose response has the usual limit.
const ROWS: usize = 480;

/// How many statements count a list at once. Each covers its own items, so
/// their counts add up. More parts, or a split of the list itself, can run a
/// server with a 512 MB heap out of memory.
const PARTS: usize = 2;

/// Whether the finding `c` with the value `v` of the item `m` can name a theme.
pub(super) const FINDING: &str =
    "NOT coalesce(c.rejected, false) AND $findings[c.predicate] = v.kind
    AND m.kind IN ['photo', 'video']";

/// Whether the finding shows unnamed people, whom Analyze calls “people”. A
/// named or renamed person has another label.
pub(super) const UNNAMED: &str = "NOT coalesce(c.rejected, false) AND c.predicate = 'depicts'
    AND v.kind = 'people' AND v.label = 'people' AND m.kind IN ['photo', 'video']";

/// Whether the view shows the item `m`.
fn shown(account: Option<&str>) -> String {
    // An item stays current while any copy is, so one account tests its copy.
    if account.is_some() {
        format!(
            "EXISTS {{ MATCH (copy:AGRCopy {{key: m.id + ':' + $account}})-[:AGR_COPY_OF]->(m) WHERE {} }}",
            visible("copy")
        )
    } else {
        visible("m")
    }
}

/// The findings `$findings` of items that the view shows, as `m`,
/// `spelling` and `label`.
pub(super) fn members(account: Option<&str>) -> String {
    let shown = shown(account);
    format!(
        "MATCH (m:AGRMedia)<-[:AGR_CLAIM_OF]-(c:AGRClaim {{effective: true}})-[:AGR_CLAIM_VALUE]->(v:AGRClaimValue)
         WHERE {FINDING} AND {shown}
         WITH m, coalesce(v.owner_name, v.text) AS spelling, v.label AS label"
    )
}

/// One row for each spelling. Collecting them would exceed the memory that Neo4j gives a transaction in a large library.
fn list_statement(account: Option<&str>) -> String {
    format!(
        "{} WITH label, spelling, count(DISTINCT m) AS items
         RETURN [label, CASE WHEN spelling <> label THEN spelling END, items] AS result",
        members(account)
    )
}

/// Items of each key in the group that `$keys` gives a label, or that `$people`
/// gives unnamed people. Each item removes its own repeats, because holding
/// every pair of an item and a key would need too much memory.
fn count_statement(account: Option<&str>) -> String {
    format!(
        "MATCH (m:AGRMedia) WHERE id(m) % $parts = $part AND m.kind IN ['photo', 'video'] AND {}
         CALL (m) {{
             MATCH (m)<-[:AGR_CLAIM_OF]-(c:AGRClaim {{effective: true}})-[:AGR_CLAIM_VALUE]->(v:AGRClaimValue)
             WHERE {FINDING} OR {UNNAMED}
             UNWIND CASE v.kind WHEN 'people' THEN $people ELSE $groups[$keys[v.label]] END AS key
             RETURN DISTINCT key
         }}
         WITH key, count(*) AS items
         RETURN [key, items] AS result",
        shown(account)
    )
}

fn items_statement(account: Option<&str>) -> String {
    format!(
        "MATCH (m:AGRMedia)<-[:AGR_CLAIM_OF]-(c:AGRClaim {{effective: true}})-[:AGR_CLAIM_VALUE]->(v:AGRClaimValue)
         WHERE ({FINDING} AND v.label IN $labels OR $people AND {UNNAMED}) AND {}
         WITH DISTINCT m ORDER BY m.capture_ms IS NULL, m.capture_ms DESC, m.id
         RETURN collect(m.id) AS result",
        shown(account)
    )
}

pub(super) fn params(account: Option<&str>, kind: Kind) -> Value {
    let findings: HashMap<_, _> = kind.findings().iter().copied().collect();
    json!({"account": account, "findings": findings})
}

impl Browse {
    /// Every theme of the account and kind. `None` means that the library
    /// changed during the read, which isn't repeated.
    pub fn themes(&self, request: &Request) -> Result<Option<List>, Failure> {
        let deadline = Instant::now() + LIST_DEADLINE;
        let revision = self.revision()?;
        let accounts = self.accounts()?;
        let mut request = request.clone();
        request
            .account
            .take_if(|id| !accounts.iter().any(|account| account.id == *id));
        let account = request.account.as_deref();

        let list = list_statement(account);
        // Neither of the other reads needs the list, which takes the longest.
        let (found, placements, counts) = std::thread::scope(|threads| {
            let placements = threads.spawn(|| self.placements(deadline));
            let counts = threads.spawn(|| self.coverage(account));
            let found = self.query_until(&list, params(account, request.kind), deadline);
            (found, placements.join(), counts.join())
        });
        let (found, placements) = (found?, placements.map_err(|_| Failure::Unavailable)??);
        let [total, described, waiting] = counts.map_err(|_| Failure::Unavailable)??;
        let spellings = found
            .iter()
            .map(|row| {
                let row = &row[0];
                let label = string(&row[0])?;
                Ok(Spelling {
                    text: row[1].as_str().unwrap_or(&label).to_owned(),
                    label,
                    items: row[2].as_u64().ok_or(Failure::Protocol)?,
                })
            })
            .collect::<Result<_, Failure>>()?;
        let (mut themes, mut inexact) = group(spellings);
        let repeated: HashSet<_> = inexact.iter().map(|theme| theme.key.clone()).collect();
        themes.append(&mut inexact);
        let labels = themes.iter().flat_map(|theme| &theme.labels);
        let unplaced = labels.filter(|label| !placements.contains_key(*label));
        let unplaced = unplaced.count() as u64;
        let concepts = nest(&mut themes, &placements);
        // Only these can hold an item twice.
        let (mut counted, mut themes): (Vec<_>, Vec<_>) = themes
            .into_iter()
            .partition(|theme| repeated.contains(&theme.key));
        counted.extend(concepts);
        self.count_items(&request, &mut counted, deadline)?;
        themes.append(&mut counted);

        let list = List {
            epoch: self.epoch(),
            revision,
            accounts,
            total,
            described,
            waiting,
            unplaced,
            themes: rank(themes),
            request,
        };
        Ok(self.is_current(&list)?.then_some(list))
    }

    /// Items in the account, those with a description, and the described ones
    /// that wait for analysis.
    fn coverage(&self, account: Option<&str>) -> Result<[u64; 3], Failure> {
        let rows = self.query(
            &format!(
                "MATCH (m:AGRMedia) WHERE {SCOPE}
                 WITH {DESCRIBED} AS described, {WAITING} AS waiting
                 RETURN [count(*), count(CASE WHEN described THEN 1 END),
                     count(CASE WHEN described AND waiting THEN 1 END)] AS result"
            ),
            json!({"account": account}),
        )?;
        let counts = rows.first().ok_or(Failure::Protocol)?[0].clone();
        serde_json::from_value(counts).map_err(|_| Failure::Protocol)
    }

    /// Whether the list still answers this view.
    fn is_current(&self, list: &List) -> Result<bool, Failure> {
        Ok(list.epoch == self.epoch() && list.revision == self.revision()?)
    }

    /// The first `take` items of a theme in `list`. `None` means that the
    /// caller needs a new list, because this one is old or lacks the theme.
    pub fn theme_items(
        &self,
        list: &Arc<List>,
        key: &str,
        take: usize,
    ) -> Result<Option<Page>, Failure> {
        let Some(theme) = list.theme(key) else {
            return Ok(None);
        };
        if !self.is_current(list)? {
            return Ok(None);
        }
        let mut params = params(list.request.account.as_deref(), list.request.kind);
        params["labels"] = json!(theme.labels);
        params["people"] = json!(holds_people(theme, list.request.kind));
        let found = self.query_until(
            &items_statement(list.request.account.as_deref()),
            params,
            Instant::now() + DEADLINE,
        )?;
        let items = Items {
            list: list.clone(),
            key: key.to_owned(),
            ids: found
                .first()
                .and_then(|row| row[0].as_array())
                .ok_or(Failure::Protocol)?
                .iter()
                .map(string)
                .collect::<Result<_, _>>()?,
        };
        self.theme_page(Arc::new(items), 0, take)
    }

    /// The next `take` items, or `None` as for `theme_items`.
    pub fn more_theme_items(
        &self,
        from: &Continuation,
        take: usize,
    ) -> Result<Option<Page>, Failure> {
        if !self.is_current(&from.items.list)? {
            return Ok(None);
        }
        self.theme_page(from.items.clone(), from.offset, take)
    }

    fn theme_page(
        &self,
        items: Arc<Items>,
        offset: usize,
        take: usize,
    ) -> Result<Option<Page>, Failure> {
        let end = (offset + take).min(items.ids.len());
        let ids: Vec<_> = items.ids[offset.min(end)..end].iter().collect();
        let mut rows = Vec::with_capacity(ids.len());
        for ids in ids.chunks(ROWS) {
            rows.append(&mut self.rows(ids)?);
        }
        if !self.is_current(&items.list)? {
            return Ok(None);
        }
        if rows.len() != ids.len() {
            return Err(Failure::Protocol);
        }
        Ok(Some(Page {
            rows,
            total: items.ids.len(),
            next: (end < items.ids.len()).then_some(Continuation { items, offset: end }),
        }))
    }

    /// Count the distinct items of each theme.
    fn count_items(
        &self,
        request: &Request,
        themes: &mut [Theme],
        deadline: Instant,
    ) -> Result<(), Failure> {
        let mut keys: HashMap<&str, Vec<usize>> = HashMap::new();
        for (at, theme) in themes.iter().enumerate() {
            for label in &theme.labels {
                keys.entry(label).or_default().push(at);
            }
        }
        let people = themes.iter().enumerate();
        let people = people.filter(|(_, theme)| holds_people(theme, request.kind));
        let people: Vec<_> = people.map(|(at, _)| at).collect();
        let mut params = params(request.account.as_deref(), request.kind);
        // Most labels share a few groups, so this sends much less.
        let mut groups: HashMap<Vec<usize>, usize> = HashMap::new();
        let keys: HashMap<_, _> = keys
            .into_iter()
            .map(|(label, keys)| {
                let next = groups.len();
                (label, *groups.entry(keys).or_insert(next))
            })
            .collect();
        let mut members: Vec<_> = groups.into_iter().collect();
        members.sort_unstable_by_key(|(_, at)| *at);
        let members: Vec<_> = members.into_iter().map(|(keys, _)| keys).collect();
        params["keys"] = json!(keys);
        params["groups"] = json!(members);
        params["people"] = json!(people);
        params["parts"] = json!(PARTS);
        let count = count_statement(request.account.as_deref());
        let found = std::thread::scope(|threads| {
            let parts = (0..PARTS).map(|_| params.clone());
            let reads = parts.enumerate().map(|(part, mut params)| {
                params["part"] = json!(part);
                let count = &count;
                threads.spawn(move || self.query_until(count, params, deadline))
            });
            let reads: Vec<_> = reads.collect();
            let found = reads.into_iter().map(|read| read.join());
            found
                .map(|rows| rows.map_err(|_| Failure::Unavailable)?)
                .collect::<Result<Vec<_>, _>>()
        })?;
        for theme in themes.iter_mut() {
            theme.items = 0;
        }
        for row in found.iter().flatten().map(|row| &row[0]) {
            let theme = row[0].as_u64().and_then(|at| themes.get_mut(at as usize));
            theme.ok_or(Failure::Protocol)?.items += row[1].as_u64().ok_or(Failure::Protocol)?;
        }
        Ok(())
    }

    pub(super) fn query_until(
        &self,
        statement: &str,
        mut params: Value,
        deadline: Instant,
    ) -> Result<Vec<Vec<Value>>, Failure> {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(Failure::Unavailable);
        }
        let statement = self.guarded(statement, &mut params);
        self.binding
            .store()
            .select_up_to(RESPONSE_LIMIT, &statement, params, remaining)
    }
}

/// Whether the theme also has the findings of unnamed people.
fn holds_people(theme: &Theme, kind: Kind) -> bool {
    kind == Kind::All && theme.key == concept_key(PEOPLE)
}

fn string(value: &Value) -> Result<String, Failure> {
    value.as_str().map(str::to_owned).ok_or(Failure::Protocol)
}

#[cfg(test)]
mod tests;
