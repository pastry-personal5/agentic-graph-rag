//! Keyset paging over verified viewer occurrences and unverified account copies.

use super::{
    Failure,
    browse::{Browse, PAGE_SIZE, read_row, row_fields, visible},
};
use agr_domain::browse::{
    Cursor, CursorOrder, Direction, Page, Row, Selection, SelectionBase, ViewerPosition, ViewerRow,
};
use serde_json::{Value, json};

const HEAD: &str = "MATCH (s:AGRSource {account_id: $account}) WHERE s.viewer_head IS NOT NULL";

/// How many occurrences one read takes while it crosses a hidden run. Moving a
/// whole account leaves one run as long as the account.
const HIDDEN_BATCH: usize = 512;

/// An occurrence `s` whose copy in this account is visible.
const SHOWN: &str = "($historical OR NOT EXISTS {
    MATCH (s)-[:AGR_SOURCE_OF]->(:AGRMedia)<-[:AGR_COPY_OF]-(:AGRCopy {account_id: $account, historical: true})
})";

impl Browse {
    pub fn viewer_preview(&self, account: &str, item: &str) -> Result<Option<Row>, Failure> {
        let key = agr_domain::update::source_key(account, item);
        self.query(
            &format!(
                "MATCH (:AGRSource {{key: $key, kind: 'viewer', account_id: $account}})-[:AGR_SOURCE_OF]->(m:AGRMedia)
                 RETURN {} AS result",
                row_fields()
            ),
            json!({"key": key, "account": account}),
        )?
        .first()
        .map(|row| read_row(&row[0]))
        .transpose()
    }

    /// A stale continuation carries no data. The controller reloads around its
    /// selected occurrence or the media that the occurrence represented.
    pub fn viewer_page(
        &self,
        account: &str,
        cursor: Option<&Cursor>,
    ) -> Result<Option<Page>, Failure> {
        let revision = self.revision()?;
        let (direction, after) = match cursor {
            Some(Cursor {
                library_id,
                epoch,
                account_id,
                direction,
                order:
                    CursorOrder::Viewer {
                        revision: seen,
                        position,
                    },
                ..
            }) if library_id == &self.binding.library_id
                && *epoch == self.epoch()
                && account_id.as_deref() == Some(account) =>
            {
                if *seen != revision {
                    return Ok(None);
                }
                (*direction, Some(position))
            }
            Some(_) => return Err(Failure::Protocol),
            None => (Direction::Earlier, None),
        };
        let mut rows = self.viewer_rows(account, direction, after, PAGE_SIZE + 1)?;
        let more = rows.len() > PAGE_SIZE;
        rows.truncate(PAGE_SIZE);
        let (later, earlier) = match direction {
            Direction::Earlier => (after.is_some(), more),
            Direction::Later => {
                rows.reverse();
                (more, true)
            }
        };
        if cursor.is_some() && self.revision()? != revision {
            return Ok(None);
        }
        Ok(Some(
            self.viewer_make_page(account, revision, rows, later, earlier),
        ))
    }

    /// The row to center on, or the gap in its place when the row is hidden.
    pub fn viewer_anchor(
        &self,
        account: &str,
        row_id: Option<&str>,
        media: Option<&str>,
    ) -> Result<Option<Row>, Failure> {
        let row_id = row_id.map(|id| id.strip_prefix("g:").unwrap_or(id));
        let occurrence = row_id.and_then(|id| id.strip_prefix("v:"));
        let media = media.or_else(|| row_id.and_then(|id| id.strip_prefix("m:")));
        let statement = |start| {
            format!(
            "{start}
             OPTIONAL MATCH p = (head:AGRSource)-[:AGR_NEXT*0..]->(s)
             WHERE head.viewer_head IS NOT NULL
             WITH m, s, head, length(p) AS depth
             ORDER BY head IS NULL, head.viewer_head DESC, head.key ASC, depth ASC, s.key DESC LIMIT 1
             RETURN [s.key, head.key, head.viewer_head, {}] AS result", row_fields()
        )
        };
        let mut rows = vec![];
        if let Some(key) = occurrence {
            rows = self.query(&statement(
                "MATCH (s:AGRSource {key: $key, kind: 'viewer', account_id: $account})-[:AGR_SOURCE_OF]->(m:AGRMedia)"
            ), json!({"account": account, "key": key}))?;
        }
        if rows.is_empty()
            && let Some(media) = media
        {
            rows = self.query(&statement(
                "MATCH (s:AGRSource {kind: 'viewer', account_id: $account})-[:AGR_SOURCE_OF]->(m:AGRMedia {id: $media})"
            ), json!({"account": account, "media": media}))?;
            if rows.is_empty() {
                return self.query(
                    &format!("MATCH (:AGRCopy {{account_id: $account, key: $media + ':' + $account, viewer_count: 0}})-[:AGR_COPY_OF]->(m:AGRMedia)
                         RETURN [m.id, {}] AS result", row_fields()),
                    json!({"account": account, "media": media}),
                )?.first().map(|row| self.flat_row(account, &row[0], Flat::Takeout)).transpose();
            }
        }
        rows.first()
            .map(|row| {
                let data = &row[0];
                let key = string(&data[0])?;
                let position = match data[1].as_str() {
                    Some(head) => ViewerPosition::Linked {
                        head: head.into(),
                        head_ms: number(&data[2])?,
                        occurrence: key,
                    },
                    None => ViewerPosition::Isolated(key),
                };
                self.viewer_row(account, &data[3], position)
            })
            .transpose()
    }

    pub fn viewer_around(&self, account: &str, row: Row) -> Result<Page, Failure> {
        let revision = self.revision()?;
        let position = &row.viewer.as_ref().ok_or(Failure::Protocol)?.position;
        let mut newer =
            self.viewer_rows(account, Direction::Later, Some(position), PAGE_SIZE / 2 + 1)?;
        let later = newer.len() > PAGE_SIZE / 2;
        newer.truncate(PAGE_SIZE / 2);
        newer.reverse();
        let room = PAGE_SIZE - newer.len() - 1;
        let mut older = self.viewer_rows(account, Direction::Earlier, Some(position), room + 1)?;
        let earlier = older.len() > room;
        older.truncate(room);
        // A gap in the center joins the hidden rows on both sides of it.
        // Outside a chain, a hidden item leaves no gap.
        let linked = matches!(position, ViewerPosition::Linked { .. });
        let center = Some(row).filter(|row| linked || !row.is_gap());
        for row in center.into_iter().chain(older) {
            push_row(&mut newer, row, Direction::Earlier);
        }
        Ok(self.viewer_make_page(account, revision, newer, later, earlier))
    }

    pub fn viewer_count(&self, account: &str, selection: &Selection) -> Result<u64, Failure> {
        let all = selection.base == SelectionBase::All;
        let includes = |state| {
            selection
                .overrides
                .iter()
                .filter_map(|(key, &included)| (included == state).then_some(key))
                .collect::<Vec<_>>()
        };
        let mut explicit = includes(!all);
        if let SelectionBase::Single(id) = &selection.base
            && !selection.overrides.contains_key(id)
        {
            explicit.push(id);
        }
        let occurrences: Vec<_> = explicit
            .iter()
            .filter_map(|key| key.strip_prefix("v:"))
            .collect();
        let media: Vec<_> = explicit
            .iter()
            .filter_map(|key| key.strip_prefix("m:"))
            .collect();
        let copy = visible("c");
        let result = self.query(
            &format!("RETURN (CASE WHEN $all THEN
                COUNT {{ MATCH (s:AGRSource {{kind: 'viewer', account_id: $account}}) WHERE {SHOWN} }}
                + COUNT {{ MATCH (c:AGRCopy {{account_id: $account, viewer_count: 0}}) WHERE {copy} }}
                ELSE 0 END) +
              (CASE WHEN $all THEN -1 ELSE 1 END) * (
                COUNT {{ MATCH (s:AGRSource {{kind: 'viewer', account_id: $account}}) WHERE s.key IN $occurrences AND {SHOWN} }}
                + COUNT {{ MATCH (c:AGRCopy {{account_id: $account, viewer_count: 0}}) WHERE c.media_id IN $media AND {copy} }}
              ) AS result"),
            json!({"account": account, "all": all, "occurrences": occurrences, "media": media}),
        )?;
        number(&result.first().ok_or(Failure::Protocol)?[0])
    }

    /// The items behind selected Google Photos rows, as media IDs. An item
    /// stays selected while any of its rows is.
    pub fn viewer_resolve(
        &self,
        account: &str,
        selection: &Selection,
    ) -> Result<Vec<String>, Failure> {
        let all = selection.base == SelectionBase::All;
        let mut explicit: Vec<_> = selection
            .overrides
            .iter()
            .filter_map(|(key, &included)| (included != all).then_some(key))
            .collect();
        if let SelectionBase::Single(id) = &selection.base
            && !selection.overrides.contains_key(id)
        {
            explicit.push(id);
        }
        let occurrences: Vec<_> = explicit
            .iter()
            .filter_map(|key| key.strip_prefix("v:"))
            .collect();
        let media: Vec<_> = explicit
            .iter()
            .filter_map(|key| key.strip_prefix("m:"))
            .collect();
        let rows = self.query(
            &format!("CALL () {{
                 MATCH (s:AGRSource {{kind: 'viewer', account_id: $account}})-[:AGR_SOURCE_OF]->(m:AGRMedia)
                 WHERE (s.key IN $occurrences) <> $all AND {SHOWN} RETURN m.id AS id
                 UNION
                 MATCH (c:AGRCopy {{account_id: $account, viewer_count: 0}})
                 WHERE (c.media_id IN $media) <> $all AND {} RETURN c.media_id AS id
             }}
             RETURN collect(DISTINCT id) AS result", visible("c")),
            json!({"account": account, "all": all, "occurrences": occurrences, "media": media}),
        )?;
        let mut ids = rows
            .first()
            .and_then(|row| row[0].as_array())
            .ok_or(Failure::Protocol)?
            .iter()
            .map(string)
            .collect::<Result<Vec<_>, _>>()?;
        ids.sort_unstable();
        Ok(ids)
    }

    fn viewer_make_page(
        &self,
        account: &str,
        revision: u64,
        rows: Vec<Row>,
        later: bool,
        earlier: bool,
    ) -> Page {
        let cursor = |row: &Row, direction| {
            row.viewer.as_ref().map(|viewer| Cursor {
                epoch: self.epoch(),
                library_id: self.binding.library_id.clone(),
                account_id: Some(account.into()),
                direction,
                position: row.position.clone(),
                order: CursorOrder::Viewer {
                    revision,
                    position: match &viewer.gap {
                        Some(gap) if direction == Direction::Earlier => gap.end.clone(),
                        _ => viewer.position.clone(),
                    },
                },
            })
        };
        Page {
            later: rows
                .first()
                .filter(|_| later)
                .and_then(|row| cursor(row, Direction::Later)),
            earlier: rows
                .last()
                .filter(|_| earlier)
                .and_then(|row| cursor(row, Direction::Earlier)),
            rows,
        }
    }

    /// Up to `limit` rows, with each run of hidden occurrences as one gap. Only
    /// the last row can be a gap that continues, so callers ask for one more
    /// row than they show.
    fn viewer_rows(
        &self,
        account: &str,
        direction: Direction,
        after: Option<&ViewerPosition>,
        limit: usize,
    ) -> Result<Vec<Row>, Failure> {
        let mut rows = Vec::with_capacity(limit);
        let mut after = after.cloned();
        let mut batch = limit;
        loop {
            let read = self.viewer_seek(account, direction, after.as_ref(), batch)?;
            let ended = read.len() < batch;
            if let Some(viewer) = read.last().and_then(|row| row.viewer.as_ref()) {
                after = Some(viewer.position.clone());
            }
            for row in read {
                push_row(&mut rows, row, direction);
            }
            if ended || rows.len() >= limit {
                rows.truncate(limit);
                return Ok(rows);
            }
            batch = if rows.last().is_some_and(Row::is_gap) {
                HIDDEN_BATCH
            } else {
                limit
            };
        }
    }

    /// Consecutive occurrences, with a gap for each hidden one in a chain.
    fn viewer_seek(
        &self,
        account: &str,
        direction: Direction,
        after: Option<&ViewerPosition>,
        limit: usize,
    ) -> Result<Vec<Row>, Failure> {
        use ViewerPosition::{Isolated, Linked, Takeout};
        let mut rows = Vec::with_capacity(limit);
        let linked = match after {
            Some(Linked {
                head,
                head_ms,
                occurrence,
            }) => {
                rows.extend(self.viewer_chain(
                    Chain {
                        account,
                        head,
                        head_ms: *head_ms,
                        start: occurrence,
                        exclusive: true,
                        direction,
                    },
                    limit,
                )?);
                Some((head.as_str(), *head_ms))
            }
            _ => None,
        };
        if direction == Direction::Earlier {
            if after.is_none() || linked.is_some() {
                self.viewer_segments(account, direction, linked, &mut rows, limit)?;
            }
            if !matches!(after, Some(Takeout(_))) {
                let bound = match after {
                    Some(Isolated(key)) => Some(key.as_str()),
                    _ => None,
                };
                rows.extend(self.viewer_flat(
                    account,
                    direction,
                    Flat::Isolated,
                    bound,
                    limit - rows.len(),
                )?);
            }
            let bound = match after {
                Some(Takeout(key)) => Some(key.as_str()),
                _ => None,
            };
            rows.extend(self.viewer_flat(
                account,
                direction,
                Flat::Takeout,
                bound,
                limit - rows.len(),
            )?);
        } else {
            if after.is_none() || matches!(after, Some(Takeout(_))) {
                let bound = match after {
                    Some(Takeout(key)) => Some(key.as_str()),
                    _ => None,
                };
                rows.extend(self.viewer_flat(
                    account,
                    direction,
                    Flat::Takeout,
                    bound,
                    limit - rows.len(),
                )?);
            }
            if linked.is_none() {
                let bound = match after {
                    Some(Isolated(key)) => Some(key.as_str()),
                    _ => None,
                };
                rows.extend(self.viewer_flat(
                    account,
                    direction,
                    Flat::Isolated,
                    bound,
                    limit - rows.len(),
                )?);
            }
            self.viewer_segments(account, direction, linked, &mut rows, limit)?;
        }
        Ok(rows)
    }

    fn viewer_segments(
        &self,
        account: &str,
        direction: Direction,
        after: Option<(&str, u64)>,
        rows: &mut Vec<Row>,
        limit: usize,
    ) -> Result<(), Failure> {
        if rows.len() >= limit {
            return Ok(());
        }
        let (predicate, order) = match direction {
            Direction::Earlier => (
                "s.viewer_head < $ms OR (s.viewer_head = $ms AND s.key > $key)",
                "s.viewer_head DESC, s.key ASC",
            ),
            Direction::Later => (
                "s.viewer_head > $ms OR (s.viewer_head = $ms AND s.key < $key)",
                "s.viewer_head ASC, s.key DESC",
            ),
        };
        let heads = self.query(
            &format!("{HEAD} AND ($key IS NULL OR {predicate}) WITH s ORDER BY {order} LIMIT $limit RETURN [s.key, s.viewer_head] AS result"),
            json!({"account": account, "key": after.map(|value| value.0), "ms": after.map(|value| value.1), "limit": limit - rows.len()}),
        )?;
        for row in heads {
            let head = row[0][0].as_str().ok_or(Failure::Protocol)?;
            let head_ms = number(&row[0][1])?;
            let tail;
            let start = if direction == Direction::Later {
                let ends = self.query(
                    "MATCH (:AGRSource {key: $head})-[:AGR_NEXT*0..]->(tip:AGRSource)
                     WHERE NOT (tip)-[:AGR_NEXT]->() RETURN tip.key AS result LIMIT 1",
                    json!({"head": head}),
                )?;
                tail = ends
                    .first()
                    .and_then(|row| row[0].as_str())
                    .ok_or(Failure::Protocol)?
                    .to_owned();
                &tail
            } else {
                head
            };
            rows.extend(self.viewer_chain(
                Chain {
                    account,
                    head,
                    head_ms,
                    start,
                    exclusive: false,
                    direction,
                },
                limit - rows.len(),
            )?);
            if rows.len() >= limit {
                break;
            }
        }
        Ok(())
    }

    fn viewer_chain(&self, chain: Chain<'_>, limit: usize) -> Result<Vec<Row>, Failure> {
        if limit == 0 {
            return Ok(vec![]);
        }
        // Two depths keep two cached plans. Each covers its whole limit, so a
        // short read means the chain ended.
        let depth = if limit > PAGE_SIZE + 1 {
            HIDDEN_BATCH
        } else {
            PAGE_SIZE + 1
        };
        let path = match chain.direction {
            Direction::Earlier => format!("(a)-[:AGR_NEXT*0..{depth}]->(s)"),
            Direction::Later => format!("(a)<-[:AGR_NEXT*0..{depth}]-(s)"),
        };
        self.query(
            &format!("MATCH (a:AGRSource {{key: $key, account_id: $account}})
                MATCH p = {path} WHERE NOT $exclusive OR length(p) > 0
                WITH s, length(p) AS distance ORDER BY distance LIMIT $limit
                MATCH (s)-[:AGR_SOURCE_OF]->(m:AGRMedia)
                RETURN [s.key, {}] AS result ORDER BY distance", row_fields()),
            json!({"account": chain.account, "key": chain.start, "exclusive": chain.exclusive, "limit": limit}),
        )?.iter().map(|row| self.viewer_row(chain.account, &row[0][1], ViewerPosition::Linked {
            head: chain.head.to_owned(), head_ms: chain.head_ms, occurrence: string(&row[0][0])?,
        })).collect()
    }

    fn viewer_flat(
        &self,
        account: &str,
        direction: Direction,
        group: Flat,
        after: Option<&str>,
        limit: usize,
    ) -> Result<Vec<Row>, Failure> {
        if limit == 0 {
            return Ok(vec![]);
        }
        let (pattern, key) = match group {
            Flat::Isolated => (
                "MATCH (s:AGRSource {account_id: $account, viewer_unverified: true})",
                "s.key",
            ),
            Flat::Takeout => (
                "MATCH (s:AGRCopy {account_id: $account, viewer_count: 0})",
                "s.media_id",
            ),
        };
        let (relation, ordering) = match direction {
            Direction::Earlier => ("<", "DESC"),
            Direction::Later => (">", "ASC"),
        };
        // Without an observed position, a hidden item leaves no gap.
        let (link, shown) = match group {
            Flat::Isolated => ("AGR_SOURCE_OF", SHOWN.to_owned()),
            Flat::Takeout => ("AGR_COPY_OF", visible("s")),
        };
        self.query(
            &format!(
                "{pattern} WHERE {key} IS NOT NULL AND ($after IS NULL OR {key} {relation} $after) AND {shown}
                WITH s ORDER BY {key} {ordering} LIMIT $limit
                MATCH (s)-[:{link}]->(m:AGRMedia)
                RETURN [{key}, {}] AS result ORDER BY {key} {ordering}",
                row_fields()
            ),
            json!({"account": account, "after": after, "limit": limit}),
        )?
        .iter()
        .map(|row| self.flat_row(account, &row[0], group))
        .collect()
    }

    fn flat_row(&self, account: &str, value: &Value, group: Flat) -> Result<Row, Failure> {
        let key = string(&value[0])?;
        self.viewer_row(
            account,
            &value[1],
            match group {
                Flat::Isolated => ViewerPosition::Isolated(key),
                Flat::Takeout => ViewerPosition::Takeout(key),
            },
        )
    }

    fn viewer_row(
        &self,
        account: &str,
        value: &Value,
        position: ViewerPosition,
    ) -> Result<Row, Failure> {
        let mut row = read_row(value)?;
        if !self.historical && row.historical_in(Some(account)) {
            return Ok(Row::gap(position));
        }
        let media_id = std::mem::replace(&mut row.position.id, position.row_id());
        row.viewer = Some(ViewerRow {
            media_id,
            position,
            gap: None,
        });
        Ok(row)
    }
}

/// Add the next row read in `direction`, joining it to a gap that it extends.
fn push_row(rows: &mut Vec<Row>, row: Row, direction: Direction) {
    if let Some(last) = rows.last_mut() {
        let joined = match direction {
            Direction::Earlier => last.join_gap(&row),
            Direction::Later => row.join_gap(last),
        };
        if let Some(gap) = joined {
            *last = gap;
            return;
        }
    }
    rows.push(row);
}

struct Chain<'a> {
    account: &'a str,
    head: &'a str,
    head_ms: u64,
    start: &'a str,
    exclusive: bool,
    direction: Direction,
}

#[derive(Clone, Copy)]
enum Flat {
    Isolated,
    Takeout,
}

fn string(value: &Value) -> Result<String, Failure> {
    value.as_str().map(str::to_owned).ok_or(Failure::Protocol)
}

fn number(value: &Value) -> Result<u64, Failure> {
    value.as_u64().ok_or(Failure::Protocol)
}

#[cfg(test)]
mod tests;
