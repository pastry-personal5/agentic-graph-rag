//! Bounded read-only graph projection through the verified Browse binding.

use crate::{
    Failure,
    analysis::{DESCRIBED, WAITING},
    browse::{Browse, Observed, read_row, row_fields},
};
use agr_domain::graph::{
    AnalysisState, Coverage, Cursor, Direction, EntityNode, MediaNode, Node, NodeId, Page,
    PagePosition, RelationDetails, RelationId, RelationKind, Relationship, Request,
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

impl Browse {
    /// None indicates an invalidated cursor or a revision change during the read.
    pub fn graph_page(
        &self,
        request: Request,
        cursor: Option<&Cursor>,
    ) -> Result<Observed<Option<Page>>, Failure> {
        let request = request.bounded();
        let read = self.consistent(|db| {
            let revision = db.revision()?;
            if cursor.is_some_and(|cursor| {
                cursor.request != request
                    || cursor.library != db.binding.library_id
                    || cursor.session != db.session
                    || cursor.revision != revision
            }) {
                return Ok(None);
            }
            let mut rows = db.graph_relationships(&request, cursor)?;
            let next = if rows.len() > request.size {
                rows.truncate(request.size);
                Some(Cursor {
                    request: request.clone(),
                    library: db.binding.library_id.clone(),
                    session: db.session,
                    revision,
                    after: rows.last().ok_or(Failure::Protocol)?.1.clone(),
                })
            } else {
                None
            };
            let relationships: Vec<_> = rows.into_iter().map(|(relation, _)| relation).collect();
            let mut ids = BTreeSet::from([request.focus.clone()]);
            for relation in &relationships {
                ids.insert(relation.from.clone());
                ids.insert(relation.to.clone());
            }
            let mut nodes = db.graph_nodes(&ids)?;
            let focus = nodes.remove(&request.focus);
            Ok(Some(Page {
                focus,
                neighbors: nodes.into_values().collect(),
                relationships,
                next,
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

    pub fn graph_coverage(&self) -> Result<Observed<Option<Coverage>>, Failure> {
        let read = self.consistent(|db| {
            let rows = db.query(
                &format!("MATCH (m:AGRMedia) WHERE m.kind IN ['photo', 'video'] AND NOT coalesce(m.historical, false)
                    RETURN {{total: count(m), described: sum(CASE WHEN {DESCRIBED} THEN 1 ELSE 0 END),
                        waiting: sum(CASE WHEN {DESCRIBED} AND {WAITING} THEN 1 ELSE 0 END)}} AS result"),
                json!({}),
            )?;
            let value = rows.first().and_then(|row| row.first()).ok_or(Failure::Protocol)?;
            Ok(Coverage {
                total: number(&value["total"])?,
                described: number(&value["described"])?,
                waiting: number(&value["waiting"])?,
            })
        })?;
        Ok(Observed {
            baseline: read.baseline,
            started: read.started,
            observed: read.observed,
            value: (read.started == read.observed).then_some(read.value),
        })
    }

    fn graph_relationships(
        &self,
        request: &Request,
        cursor: Option<&Cursor>,
    ) -> Result<Vec<(Relationship, PagePosition)>, Failure> {
        let Some(statement) = statement(request) else {
            return Ok(vec![]);
        };
        let focus = match &request.focus {
            NodeId::Media(id) | NodeId::Entity(id) => id,
        };
        let after = cursor.map(|cursor| {
            let after = &cursor.after;
            json!({"namespace": after.namespace, "neighbor": after.neighbor,
                "key": after.key, "other_key": after.other_key})
        });
        self.query(
            &statement,
            json!({"focus": focus, "after": after, "limit": request.size + 1}),
        )?
        .iter()
        .map(|row| read_relationship(&row[0], request.kind))
        .collect()
    }

    fn graph_nodes(&self, ids: &BTreeSet<NodeId>) -> Result<BTreeMap<NodeId, Node>, Failure> {
        let media: Vec<_> = ids
            .iter()
            .filter_map(|id| match id {
                NodeId::Media(id) => Some(id),
                NodeId::Entity(_) => None,
            })
            .collect();
        let entities: Vec<_> = ids
            .iter()
            .filter_map(|id| match id {
                NodeId::Entity(id) => Some(id),
                NodeId::Media(_) => None,
            })
            .collect();
        let mut nodes = BTreeMap::new();
        if !media.is_empty() {
            let rows = self.query(
                &format!("MATCH (m:AGRMedia) WHERE m.id IN $ids AND NOT coalesce(m.historical, false)
                    RETURN {{row: {}, state: CASE WHEN {DESCRIBED} THEN CASE WHEN {WAITING} THEN 'analysis' ELSE 'analyzed' END
                    ELSE 'description' END}} AS result", row_fields()),
                json!({"ids": media}),
            )?;
            for row in rows {
                let value = &row[0];
                let saved = read_row(&value["row"])?;
                let analysis = match value["state"].as_str() {
                    Some("description") => AnalysisState::AwaitingDescription,
                    Some("analysis") => AnalysisState::AwaitingAnalysis,
                    Some("analyzed") => AnalysisState::Analyzed,
                    _ => return Err(Failure::Protocol),
                };
                let node = Node::Media(MediaNode {
                    position: saved.position,
                    kind: saved.kind,
                    title: saved.title,
                    local_time: saved.local_time,
                    accounts: saved.accounts,
                    thumbnail: saved.thumbnail,
                    analysis,
                });
                nodes.insert(node.id(), node);
            }
        }
        if !entities.is_empty() {
            let rows = self.query(
                "MATCH (v:AGRClaimValue) WHERE v.key IN $ids AND EXISTS {
                    MATCH (v)<-[:AGR_CLAIM_VALUE|AGR_CLAIM_SUBJECT]-(c:AGRClaim {effective: true})-[:AGR_CLAIM_OF]->(m:AGRMedia)
                    WHERE NOT coalesce(c.rejected, false) AND NOT coalesce(m.historical, false)
                    MATCH (c)-[:AGR_CLAIM_VALUE]->(:AGRClaimValue)
                }
                RETURN v {.key, .kind, .text, .identity_context} AS result",
                json!({"ids": entities}),
            )?;
            for row in rows {
                let value = &row[0];
                let node = Node::Entity(EntityNode {
                    key: string(&value["key"])?,
                    kind: string(&value["kind"])?,
                    text: string(&value["text"])?,
                    identity_context: optional_string(&value["identity_context"]),
                });
                nodes.insert(node.id(), node);
            }
        }
        Ok(nodes)
    }
}

// All statement fragments are chosen by typed enums, never by saved or user text.
const PAGE: &str = "WHERE $after IS NULL OR namespace > $after.namespace
    OR (namespace = $after.namespace AND (neighbor > $after.neighbor
    OR (neighbor = $after.neighbor AND (key > $after.key
    OR (key = $after.key AND other_key > $after.other_key)))))
    ORDER BY namespace, neighbor, key, other_key LIMIT $limit";

fn statement(request: &Request) -> Option<String> {
    match request.kind {
        RelationKind::Claim => {
            let (pattern, direction_filter, namespace, neighbor) = match (&request.focus, request.direction) {
                (NodeId::Media(_), Direction::Outgoing) => (
                    "MATCH (m:AGRMedia {id: $focus})<-[:AGR_CLAIM_OF]-(c:AGRClaim {effective: true})-[:AGR_CLAIM_VALUE]->(v:AGRClaimValue)",
                    "AND subject IS NULL", "'entity'", "v.key"),
                (NodeId::Entity(_), Direction::Outgoing) => (
                    "MATCH (:AGRClaimValue {key: $focus})<-[:AGR_CLAIM_SUBJECT]-(c:AGRClaim {effective: true})-[:AGR_CLAIM_OF]->(m:AGRMedia)
                     MATCH (c)-[:AGR_CLAIM_VALUE]->(v:AGRClaimValue)",
                    "", "'entity'", "v.key"),
                (NodeId::Entity(_), Direction::Incoming) => (
                    "MATCH (v:AGRClaimValue {key: $focus})<-[:AGR_CLAIM_VALUE]-(c:AGRClaim {effective: true})-[:AGR_CLAIM_OF]->(m:AGRMedia)",
                    "", "CASE WHEN subject IS NULL THEN 'media' ELSE 'entity' END", "coalesce(subject.key, m.id)"),
                (NodeId::Media(_), Direction::Incoming) => return None,
            };
            Some(format!("{pattern}
                OPTIONAL MATCH (c)-[:AGR_CLAIM_SUBJECT]->(subject:AGRClaimValue)
                WITH c, m, v, subject WHERE NOT coalesce(c.rejected, false) AND NOT coalesce(m.historical, false) {direction_filter}
                WITH DISTINCT c, m, v, subject, {namespace} AS namespace, {neighbor} AS neighbor, c.id AS key, '' AS other_key
                {PAGE}
                RETURN {{namespace: namespace, neighbor: neighbor, key: key, other_key: other_key,
                    from_type: CASE WHEN subject IS NULL THEN 'media' ELSE 'entity' END,
                    from_id: coalesce(subject.key, m.id), to_type: 'entity', to_id: v.key,
                    owner: m.id, predicate: c.predicate, origin: c.origin, provisional: coalesce(c.provisional, false),
                    competing: COUNT {{ MATCH (c)-[:AGR_COMPETES_WITH]-(other:AGRClaim) RETURN DISTINCT other.id }}}} AS result"))
        }
        RelationKind::ObservedNext => {
            if !matches!(request.focus, NodeId::Media(_)) {
                return None;
            }
            let (pattern, neighbor) = match request.direction {
                Direction::Outgoing => (
                    "MATCH (m:AGRMedia {id: $focus})<-[:AGR_SOURCE_OF]-(a:AGRSource)-[edge:AGR_NEXT]->(b:AGRSource)-[:AGR_SOURCE_OF]->(n:AGRMedia)",
                    "n.id",
                ),
                Direction::Incoming => (
                    "MATCH (n:AGRMedia {id: $focus})<-[:AGR_SOURCE_OF]-(b:AGRSource)<-[edge:AGR_NEXT]-(a:AGRSource)-[:AGR_SOURCE_OF]->(m:AGRMedia)",
                    "m.id",
                ),
            };
            Some(format!("{pattern}
                WHERE a.kind = 'viewer' AND b.kind = 'viewer' AND a.account_id = b.account_id AND m.id <> n.id
                  AND NOT coalesce(m.historical, false) AND NOT coalesce(n.historical, false)
                WITH DISTINCT a, b, m, n, edge, 'media' AS namespace, {neighbor} AS neighbor, a.key AS key, b.key AS other_key
                {PAGE}
                RETURN {{namespace: namespace, neighbor: neighbor, key: key, other_key: other_key,
                    from_type: 'media', from_id: m.id, to_type: 'media', to_id: n.id,
                    account: a.account_id, job: edge.job_id, step: edge.step, seen_ms: edge.seen_ms}} AS result"))
        }
    }
}

fn read_relationship(
    value: &Value,
    kind: RelationKind,
) -> Result<(Relationship, PagePosition), Failure> {
    let position = PagePosition {
        namespace: string(&value["namespace"])?,
        neighbor: string(&value["neighbor"])?,
        key: string(&value["key"])?,
        other_key: string(&value["other_key"])?,
    };
    let (id, details) = match kind {
        RelationKind::Claim => (
            RelationId::Claim(position.key.clone()),
            RelationDetails::Claim {
                owner: string(&value["owner"])?,
                predicate: string(&value["predicate"])?,
                origin: string(&value["origin"])?,
                provisional: value["provisional"].as_bool().ok_or(Failure::Protocol)?,
                competing: number(&value["competing"])?,
            },
        ),
        RelationKind::ObservedNext => (
            RelationId::ObservedNext {
                account: string(&value["account"])?,
                from_source: position.key.clone(),
                to_source: position.other_key.clone(),
            },
            RelationDetails::ObservedNext {
                job: optional_string(&value["job"]),
                step: value["step"].as_u64(),
                seen_ms: value["seen_ms"].as_i64(),
            },
        ),
    };
    Ok((
        Relationship {
            id,
            from: node_id(&value["from_type"], &value["from_id"])?,
            to: node_id(&value["to_type"], &value["to_id"])?,
            details,
        },
        position,
    ))
}

fn node_id(namespace: &Value, id: &Value) -> Result<NodeId, Failure> {
    let id = string(id)?;
    match namespace.as_str() {
        Some("media") => Ok(NodeId::Media(id)),
        Some("entity") => Ok(NodeId::Entity(id)),
        _ => Err(Failure::Protocol),
    }
}

fn string(value: &Value) -> Result<String, Failure> {
    optional_string(value).ok_or(Failure::Protocol)
}

fn optional_string(value: &Value) -> Option<String> {
    value.as_str().map(str::to_owned)
}

fn number(value: &Value) -> Result<u64, Failure> {
    value.as_u64().ok_or(Failure::Protocol)
}

#[cfg(test)]
mod tests;
