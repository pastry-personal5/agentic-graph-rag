//! Themes over effective findings, computed for each request.

use crate::{
    Failure,
    analysis::{DESCRIBED, SCOPE, WAITING},
    browse::{Browse, visible},
};
use agr_domain::themes::{
    Continuation, Items, Kind, List, Page, Request, Spelling, Theme, group, rank,
};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};

/// How long the app waits for one theme read. The owner's target is 4 seconds
/// for a list of 100,000 items and 1.25 seconds for the items of a theme.
const DEADLINE: Duration = Duration::from_secs(10);
/// A list returns every label and a theme every item ID, in one response.
pub(super) const RESPONSE_LIMIT: usize = 64 * 1024 * 1024;
/// Rows projected in one statement, whose response has the usual limit.
const ROWS: usize = 480;

/// Whether the finding `c` with the value `v` of the item `m` can name a theme.
pub(super) const FINDING: &str =
    "NOT coalesce(c.rejected, false) AND $findings[c.predicate] = v.kind
    AND m.kind IN ['photo', 'video']";

/// The findings `$findings` of items that the view shows, as `m`,
/// `spelling` and `label`.
pub(super) fn members(account: Option<&str>) -> String {
    // An item stays current while any copy is, so one account tests its copy.
    let shown = if account.is_some() {
        format!(
            "EXISTS {{ MATCH (copy:AGRCopy {{key: m.id + ':' + $account}})-[:AGR_COPY_OF]->(m) WHERE {} }}",
            visible("copy")
        )
    } else {
        visible("m")
    };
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

fn count_statement(account: Option<&str>) -> String {
    format!(
        "{} WITH m, $keys[label] AS key WHERE key IS NOT NULL
         WITH key, count(DISTINCT m) AS items
         RETURN [key, items] AS result",
        members(account)
    )
}

fn items_statement(account: Option<&str>) -> String {
    format!(
        "{} WITH m, label WHERE label IN $labels
         WITH DISTINCT m ORDER BY m.capture_ms IS NULL, m.capture_ms DESC, m.id
         RETURN collect(m.id) AS result",
        members(account)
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
        let deadline = Instant::now() + DEADLINE;
        let revision = self.revision()?;
        let accounts = self.accounts()?;
        let mut request = request.clone();
        request
            .account
            .take_if(|id| !accounts.iter().any(|account| account.id == *id));
        let account = request.account.as_deref();

        let found = self.query_until(
            &list_statement(account),
            params(account, request.kind),
            deadline,
        )?;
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
        if !inexact.is_empty() {
            self.count_items(&request, &mut inexact, deadline)?;
            themes.append(&mut inexact);
        }

        let counts = self.query(
            &format!(
                "MATCH (m:AGRMedia) WHERE {SCOPE}
                 WITH {DESCRIBED} AS described, {WAITING} AS waiting
                 RETURN [count(*), count(CASE WHEN described THEN 1 END),
                     count(CASE WHEN described AND waiting THEN 1 END)] AS result"
            ),
            json!({"account": account}),
        )?;
        let count = |at: usize| {
            counts
                .first()
                .and_then(|row| row[0][at].as_u64())
                .ok_or(Failure::Protocol)
        };
        let list = List {
            epoch: self.epoch(),
            revision,
            accounts,
            total: count(0)?,
            described: count(1)?,
            waiting: count(2)?,
            themes: rank(themes),
            request,
        };
        Ok(self.is_current(&list)?.then_some(list))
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

    /// Count the distinct items of themes that have several spellings.
    fn count_items(
        &self,
        request: &Request,
        themes: &mut [Theme],
        deadline: Instant,
    ) -> Result<(), Failure> {
        let keys: HashMap<&str, usize> = themes
            .iter()
            .enumerate()
            .flat_map(|(at, theme)| theme.labels.iter().map(move |label| (label.as_str(), at)))
            .collect();
        let mut params = params(request.account.as_deref(), request.kind);
        params["keys"] = json!(keys);
        let found = self.query_until(
            &count_statement(request.account.as_deref()),
            params,
            deadline,
        )?;
        for theme in themes.iter_mut() {
            theme.items = 0;
        }
        for row in found.iter().map(|row| &row[0]) {
            let theme = row[0].as_u64().and_then(|at| themes.get_mut(at as usize));
            theme.ok_or(Failure::Protocol)?.items = row[1].as_u64().ok_or(Failure::Protocol)?;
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

fn string(value: &Value) -> Result<String, Failure> {
    value.as_str().map(str::to_owned).ok_or(Failure::Protocol)
}

#[cfg(test)]
mod tests;
