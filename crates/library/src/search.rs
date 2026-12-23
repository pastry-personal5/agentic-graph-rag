//! Text search over the current graph, with bounded page projection.

use crate::{
    Failure,
    browse::{Browse, DESCRIPTION, Observed, PAGE_SIZE, TITLE, read_row, row_fields, visible},
    corrections::PLACE,
};
use agr_domain::search::live::{Cursor, Page, Query, Rank};
use serde_json::json;

impl Browse {
    /// A missing value means the caller needs to restart at page one.
    pub fn search(
        &self,
        query: &Query,
        scope: Option<&str>,
        cursor: Option<&Cursor>,
    ) -> Result<Observed<Option<Page>>, Failure> {
        let read = self.consistent(|db| {
            let revision = db.revision()?;
            if cursor.is_some_and(|cursor| {
                &cursor.query != query
                    || cursor.account.as_deref() != scope
                    || cursor.library != db.binding.library_id
                    || cursor.epoch != db.epoch()
                    || cursor.revision != revision
            }) {
                return Ok(None);
            }
            let (rows, next) = if query.is_empty() {
                (vec![], None)
            } else {
                db.search_rows(query, scope, cursor, revision)?
            };
            Ok(Some(Page {
                rows,
                next,
                accounts: if cursor.is_none() {
                    db.accounts()?
                } else {
                    vec![]
                },
                revision,
            }))
        })?;
        if read.started == read.observed
            && read
                .value
                .as_ref()
                .is_none_or(|page| page.revision == read.observed)
        {
            Ok(read)
        } else {
            Ok(Observed {
                value: None,
                ..read
            })
        }
    }

    fn search_rows(
        &self,
        query: &Query,
        scope: Option<&str>,
        cursor: Option<&Cursor>,
        revision: u64,
    ) -> Result<(Vec<agr_domain::browse::Row>, Option<Cursor>), Failure> {
        let args = cursor.map(|cursor| {
            let after = &cursor.after;
            json!({"title": after.title, "description": after.description,
                   "capture": after.capture_ms, "id": after.id})
        });
        let terms: Vec<_> = query
            .terms()
            .map(|(han, forms)| pattern(han, &forms))
            .collect();
        let records = self.query(
            &statement(),
            json!({"terms": terms, "account": scope, "after": args, "limit": PAGE_SIZE + 1}),
        )?;
        let rows: Vec<_> = records
            .iter()
            .take(PAGE_SIZE)
            .map(|r| read_row(&r[0]["row"]))
            .collect::<Result<_, _>>()?;
        let next = if records.len() > PAGE_SIZE {
            let last = &records[PAGE_SIZE - 1][0];
            let position = &rows[PAGE_SIZE - 1].position;
            Some(Cursor {
                query: query.clone(),
                account: scope.map(str::to_owned),
                library: self.binding.library_id.clone(),
                epoch: self.epoch(),
                revision,
                after: Rank {
                    title: last["title"].as_u64().ok_or(Failure::Protocol)?,
                    description: last["description"].as_u64().ok_or(Failure::Protocol)?,
                    capture_ms: position.instant_ms,
                    id: position.id.clone(),
                },
            })
        } else {
            None
        };
        Ok((rows, next))
    }
}

fn statement() -> String {
    // Compute field scores once for the sort. Inspect secondary sources only
    // for terms still missing after title and description.
    format!(
        r"WITH reduce(terms = [], pattern IN $terms |
                  CASE WHEN normalize(pattern) IN terms THEN terms ELSE terms + normalize(pattern) END) AS terms
              MATCH (m:AGRMedia)
              WHERE {item} AND EXISTS {{
                    MATCH (m)<-[:AGR_COPY_OF]-(copy:AGRCopy)
                    WHERE ($account IS NULL OR copy.account_id = $account) AND {copy}
                }}
              WITH m, terms, {{ {TITLE}, {DESCRIPTION} }} AS saved
              WITH m, terms, normalize(coalesce(saved.title, '')) AS title,
                             normalize(coalesce(saved.description, '')) AS description
              WITH m, terms, [term IN terms WHERE title =~ term] AS titles,
                             [term IN terms WHERE description =~ term] AS descriptions
              WHERE all(term IN terms WHERE term IN titles OR term IN descriptions
                OR normalize({PLACE}) =~ term
                OR EXISTS {{
                    MATCH (m)<-[:AGR_SOURCE_OF]-(s:AGRSource)<-[:AGR_OBSERVED_IN]-(o:AGRObservation {{origin: 'sidecar'}})
                    WHERE ($account IS NULL OR s.account_id = $account)
                      AND EXISTS {{ MATCH (m)<-[:AGR_COPY_OF]-(copy:AGRCopy) WHERE copy.account_id = s.account_id }}
                      AND normalize(o.caption) =~ term
                }}
                OR EXISTS {{
                    MATCH (m)<-[:AGR_CLAIM_OF]-(c:AGRClaim {{effective: true}})-[:AGR_CLAIM_VALUE]->(v:AGRClaimValue)
                    WHERE NOT coalesce(c.rejected, false) AND normalize(coalesce(v.owner_name, v.text)) =~ term
                }})
              WITH m, size(titles) AS titleRank, size(descriptions) AS descriptionRank,
                   m.capture_ms AS capture, m.capture_ms IS NULL AS undated
              WHERE $after IS NULL OR titleRank < $after.title
                OR (titleRank = $after.title AND (descriptionRank < $after.description
                  OR (descriptionRank = $after.description AND (
                    ($after.capture IS NOT NULL AND (undated OR capture < $after.capture))
                    OR ((capture = $after.capture OR (undated AND $after.capture IS NULL)) AND m.id > $after.id)
                  ))))
              ORDER BY titleRank DESC, descriptionRank DESC, undated ASC, capture DESC, m.id ASC
              LIMIT $limit
              RETURN {{ row: {}, title: titleRank, description: descriptionRank }} AS result",
        row_fields(),
        item = visible("m"),
        copy = visible("copy"),
    )
}

fn pattern(han: bool, forms: &[String]) -> String {
    // Query terms contain letters, digits, and marks only. Quote each variant
    // as literal text as well, so future token rules cannot add regex syntax.
    let variants = forms
        .iter()
        .map(|word| format!(r"\Q{word}\E"))
        .collect::<Vec<_>>()
        .join("|");
    if han {
        format!(r"(?isu).*(?:{variants}).*")
    } else {
        // Adjacent Han text is a separator for a Latin or digit query.
        let word = r"[\p{L}\p{N}\p{M}&&[^\p{IsHan}]]";
        format!(r"(?isu).*(?<!{word})(?:{variants})(?!{word}).*")
    }
}

#[cfg(test)]
mod tests;
