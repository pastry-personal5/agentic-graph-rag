//! Bounded read-only graph projection through the verified Browse binding.

use crate::{
    Failure,
    analysis::{DESCRIBED, WAITING},
    browse::{Browse, Observed, read_row, row_fields, visible},
    themes::{self, FINDING, UNNAMED},
};
use agr_domain::concepts;
use agr_domain::graph::{
    AnalysisState, Availability, Coverage, Cursor, Direction, EntityNode, Filters, GROUPS,
    MediaNode, Node, NodeId, Page, PagePosition, RelationDetails, RelationId, RelationKind,
    Relationship, Request, SimilarityStatus,
};
use agr_domain::themes::{Kind, PEOPLE};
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
        if request.kind == RelationKind::Similarity {
            return self.graph_similarity_page(request, cursor);
        }
        let read = self.consistent(|db| {
            let revision = db.revision()?;
            if cursor.is_some_and(|cursor| {
                cursor.request != request
                    || cursor.library != db.binding.library_id
                    || cursor.epoch != db.epoch()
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
                    epoch: db.epoch(),
                    revision,
                    after: rows.last().ok_or(Failure::Protocol)?.1.clone(),
                    similarity: None,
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
                similarity: None,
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

    pub fn graph_availability(
        &self,
        focus: NodeId,
        filters: Filters,
        root: Option<NodeId>,
    ) -> Result<Observed<Option<Availability>>, Failure> {
        let filters = filters.normalized();
        let read = self.consistent(|db| {
            let revision = db.revision()?;
            let node = db
                .graph_nodes(&BTreeSet::from([focus.clone()]))?
                .remove(&focus);
            let mut groups = if node.is_some() {
                db.available_groups(
                    &focus,
                    &filters,
                    root.as_ref(),
                    agr_domain::graph::PAGE_SIZE,
                )?
            } else {
                vec![]
            };
            let unfiltered = if node.is_some() && !filters.is_empty() {
                db.available_groups(&focus, &Filters::default(), root.as_ref(), 1)?
            } else {
                groups.clone()
            };
            let (rejected_decisions, more_rejected_decisions) = match &node {
                Some(Node::Media(media)) => db.rejected_graph_decisions(&media.position.id)?,
                _ => (vec![], false),
            };
            let similarity = match &node {
                Some(Node::Media(media)) if media.kind == "photo" && !filters.hide_similarity => {
                    use agr_domain::similarity::Unavailable::*;
                    Some(match db.similarity_anchor_status(&media.position.id) {
                        Ok(None) => SimilarityStatus::Ready,
                        Ok(Some(AnchorMissing | AnchorUnindexed)) => SimilarityStatus::Unindexed,
                        Ok(Some(IndexPopulating)) => SimilarityStatus::Populating,
                        Ok(Some(IndexUnavailable)) => SimilarityStatus::Unavailable,
                        Err(_) => SimilarityStatus::Failed,
                    })
                }
                _ => None,
            };
            if similarity == Some(SimilarityStatus::Ready) {
                groups.push((
                    (RelationKind::Similarity, Direction::Outgoing),
                    agr_domain::graph::PAGE_SIZE,
                ));
            }
            Ok(Availability {
                node,
                similarity,
                hidden_relationships: groups.is_empty() && !unfiltered.is_empty(),
                unfiltered_claims: unfiltered
                    .iter()
                    .any(|((kind, _), _)| *kind == RelationKind::Claim),
                groups,
                rejected_decisions,
                more_rejected_decisions,
                revision,
            })
        })?;
        Ok(stable(read))
    }

    fn available_groups(
        &self,
        focus: &NodeId,
        filters: &Filters,
        root: Option<&NodeId>,
        limit: usize,
    ) -> Result<Vec<(agr_domain::graph::Group, usize)>, Failure> {
        let mut branches = Vec::new();
        let mut parameters = json!({});
        let scan = self.many_labels(focus)?;
        for (index, (kind, direction)) in GROUPS.into_iter().enumerate() {
            let request = Request {
                focus: focus.clone(),
                kind,
                direction,
                size: 1,
                filters: filters.clone(),
                root: root.cloned(),
            };
            if let Some(statement) = statement(&request, true, scan) {
                // Scope each LIMIT to its availability group before combining the results.
                branches.push(format!(
                    "CALL () {{ {statement} }} RETURN {{group:{index}, count:count(result)}} AS result"
                ));
                parameters = page_parameters(&request, None);
            }
        }
        if branches.is_empty() {
            return Ok(vec![]);
        }
        parameters["limit"] = json!(limit);
        let mut groups = Vec::new();
        for row in self.query(&branches.join(" UNION ALL "), parameters)? {
            let row = row.first().ok_or(Failure::Protocol)?;
            let count = number(&row["count"])? as usize;
            if count > 0 {
                groups.push((number(&row["group"])? as usize, count));
            }
        }
        groups.sort_unstable();
        let groups = groups
            .into_iter()
            .map(|(index, count)| {
                GROUPS
                    .get(index)
                    .copied()
                    .map(|group| (group, count))
                    .ok_or(Failure::Protocol)
            })
            .collect::<Result<_, _>>()?;
        Ok(groups)
    }

    /// How much Analyze and Index have covered. They never read historical
    /// records, whatever the view shows.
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
                photo_index_coverage: db.similarity_coverage(None).ok().map(|coverage| (coverage.indexed, coverage.total)),
            })
        })?;
        Ok(Observed {
            baseline: read.baseline,
            started: read.started,
            observed: read.observed,
            value: (read.started == read.observed).then_some(read.value),
        })
    }

    fn graph_similarity_page(
        &self,
        request: Request,
        cursor: Option<&Cursor>,
    ) -> Result<Observed<Option<Page>>, Failure> {
        use crate::similarity::SimilarResult;
        use agr_domain::similarity::{Cutoff, DISPLAY_CUTOFF, PROFILE};
        let revision = self.revision()?;
        let empty = |similarity| Page {
            focus: None,
            neighbors: vec![],
            relationships: vec![],
            next: None,
            similarity,
            revision,
        };
        let reply = |value| Observed {
            baseline: revision,
            started: revision,
            observed: revision,
            value,
        };
        let NodeId::Media(anchor) = &request.focus else {
            return Ok(reply(Some(empty(None))));
        };
        if request.filters.hide_similarity || request.direction != Direction::Outgoing {
            return Ok(reply(Some(empty(None))));
        }
        if cursor.is_some_and(|c| {
            c.request != request
                || c.epoch != self.epoch()
                || c.library != self.binding.library_id
                || c.revision != revision
                || c.similarity.is_none()
        }) {
            return Ok(reply(None));
        }
        let cutoff = Cutoff::new(DISPLAY_CUTOFF).expect("raw cosine cutoff");
        let page = match self.similar_photos(
            anchor,
            None,
            cutoff,
            request.size,
            cursor.and_then(|c| c.similarity.as_ref()),
        ) {
            Ok(SimilarResult::Page(page)) if page.revision == revision => page,
            Ok(SimilarResult::Page(_) | SimilarResult::Restart) => return Ok(reply(None)),
            Ok(SimilarResult::Unavailable(reason)) => {
                use agr_domain::similarity::Unavailable::*;
                let status = match reason {
                    AnchorMissing | AnchorUnindexed => SimilarityStatus::Unindexed,
                    IndexPopulating => SimilarityStatus::Populating,
                    IndexUnavailable => SimilarityStatus::Unavailable,
                };
                return Ok(reply(Some(empty(Some(status)))));
            }
            Err(_) => return Ok(reply(Some(empty(Some(SimilarityStatus::Failed))))),
        };
        let mut ids = BTreeSet::from([request.focus.clone()]);
        ids.extend(
            page.rows
                .iter()
                .map(|item| NodeId::Media(item.row.position.id.clone())),
        );
        let mut nodes = self.graph_nodes(&ids)?;
        let focus = nodes.remove(&request.focus);
        let Some(Node::Media(source)) = &focus else {
            return Ok(reply(None));
        };
        let Some(source_thumbnail) = &source.thumbnail else {
            return Ok(reply(None));
        };
        let mut relationships = Vec::new();
        for item in &page.rows {
            let Some(thumbnail) = &item.row.thumbnail else {
                continue;
            };
            let id = &item.row.position.id;
            let (first, second, a, b) = if anchor < id {
                (anchor, id, source_thumbnail, thumbnail)
            } else {
                (id, anchor, thumbnail, source_thumbnail)
            };
            relationships.push(Relationship {
                id: RelationId::Similarity {
                    first: first.clone(),
                    second: second.clone(),
                    profile: PROFILE.into(),
                },
                from: NodeId::Media(first.clone()),
                to: NodeId::Media(second.clone()),
                details: RelationDetails::Similarity {
                    score_millionths: (item.score * 1_000_000.0).round() as i64,
                    profile: PROFILE.into(),
                    first_thumbnail: a.digest.clone(),
                    second_thumbnail: b.digest.clone(),
                    recipe: a.recipe,
                },
            });
        }
        if self.revision()? != revision {
            return Ok(reply(None));
        }
        let similarity = if relationships.is_empty() {
            if page.ranking == agr_domain::similarity::Ranking::Exact {
                SimilarityStatus::ExactEmpty
            } else {
                SimilarityStatus::ApproximateEmpty
            }
        } else {
            SimilarityStatus::Ready
        };
        Ok(reply(Some(Page {
            focus,
            similarity: Some(similarity),
            neighbors: nodes.into_values().collect(),
            relationships,
            next: page.next.map(|token| Cursor {
                request,
                library: self.binding.library_id.clone(),
                epoch: self.epoch(),
                revision,
                after: PagePosition {
                    namespace: String::new(),
                    neighbor: String::new(),
                    key: String::new(),
                    other_key: String::new(),
                },
                similarity: Some(token),
            }),
            revision,
        })))
    }

    fn graph_relationships(
        &self,
        request: &Request,
        cursor: Option<&Cursor>,
    ) -> Result<Vec<(Relationship, PagePosition)>, Failure> {
        let scan = self.many_labels(&request.focus)?;
        let Some(statement) = statement(request, false, scan) else {
            return Ok(vec![]);
        };
        self.query(&statement, page_parameters(request, cursor))?
            .iter()
            .map(|row| read_relationship(&row[0], request.kind))
            .collect()
    }

    /// Whether a concept holds so many labels that reading items in order finds
    /// a page sooner than reading the labels does.
    fn many_labels(&self, focus: &NodeId) -> Result<bool, Failure> {
        let NodeId::Concept(id) = focus else {
            return Ok(false);
        };
        let rows = self.query(
            "MATCH (p:AGRConceptLabel) WHERE p.concept IN $concepts RETURN count(*) AS result",
            json!({"concepts": below(id)}),
        )?;
        let labels = rows.first().map(|row| number(&row[0]));
        Ok(labels.ok_or(Failure::Protocol)?? > 1000)
    }

    fn graph_nodes(&self, ids: &BTreeSet<NodeId>) -> Result<BTreeMap<NodeId, Node>, Failure> {
        let media: Vec<_> = ids
            .iter()
            .filter_map(|id| match id {
                NodeId::Media(id) => Some(id),
                _ => None,
            })
            .collect();
        let entities: Vec<_> = ids
            .iter()
            .filter_map(|id| match id {
                NodeId::Entity(id) => Some(id),
                _ => None,
            })
            .collect();
        let mut nodes: BTreeMap<_, _> = ids
            .iter()
            .filter_map(|id| match id {
                NodeId::Concept(concept) => {
                    Some((id.clone(), Node::Concept(concepts::get(concept)?)))
                }
                _ => None,
            })
            .collect();
        if !media.is_empty() {
            let rows = self.query(
                &format!("MATCH (m:AGRMedia) WHERE m.id IN $ids AND {}
                    RETURN {{row: {}, state: CASE WHEN {DESCRIBED} THEN CASE WHEN {WAITING} THEN 'analysis' ELSE 'analyzed' END
                    ELSE 'description' END}} AS result", visible("m"), row_fields()),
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
                &format!("MATCH (v:AGRClaimValue) WHERE v.key IN $ids AND EXISTS {{
                    MATCH (v)<-[:AGR_CLAIM_VALUE|AGR_CLAIM_SUBJECT]-(c:AGRClaim {{effective: true}})-[:AGR_CLAIM_OF]->(m:AGRMedia)
                    WHERE NOT coalesce(c.rejected, false) AND {}
                    MATCH (c)-[:AGR_CLAIM_VALUE]->(:AGRClaimValue)
                }}
                RETURN v {{.key, .kind, text:coalesce(v.owner_name, v.text), owner_name:v.owner_name IS NOT NULL, .identity_context}} AS result", visible("m")),
                json!({"ids": entities}),
            )?;
            for row in rows {
                let value = &row[0];
                let node = Node::Entity(EntityNode {
                    key: string(&value["key"])?,
                    kind: string(&value["kind"])?,
                    text: string(&value["text"])?,
                    identity_context: optional_string(&value["identity_context"]),
                    owner_name: value["owner_name"] == true,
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

pub(super) fn stable<T>(read: Observed<T>) -> Observed<Option<T>> {
    Observed {
        baseline: read.baseline,
        started: read.started,
        observed: read.observed,
        value: (read.started == read.observed).then_some(read.value),
    }
}

/// An observed link between `m` and `n` belongs to the account of source `a`,
/// so it shows only while that account's copies at both ends do.
pub(super) fn observed_ends() -> String {
    let held = |media| {
        format!(
            "EXISTS {{ MATCH ({media})<-[:AGR_COPY_OF]-(copy:AGRCopy {{account_id: a.account_id}}) WHERE {} }}",
            visible("copy")
        )
    };
    format!(
        "{} AND {} AND {} AND {}",
        visible("m"),
        visible("n"),
        held("m"),
        held("n")
    )
}

fn page_parameters(request: &Request, cursor: Option<&Cursor>) -> Value {
    let focus = match &request.focus {
        NodeId::Media(id) | NodeId::Entity(id) | NodeId::Concept(id) => id,
    };
    let after = cursor.map(|cursor| {
        let after = &cursor.after;
        json!({"namespace": after.namespace, "neighbor": after.neighbor,
            "key": after.key, "other_key": after.other_key})
    });
    let root = match &request.root {
        Some(NodeId::Entity(id)) => Some(id),
        _ => None,
    };
    let after_media = cursor.filter(|cursor| cursor.after.namespace == "media");
    let mut params = concept_parameters(focus);
    params["focus"] = json!(focus);
    params["after"] = json!(after);
    params["after_media"] = json!(after_media.map_or("", |cursor| &cursor.after.neighbor));
    params["limit"] = json!(request.size + 1);
    params["predicates"] = json!(request.filters.predicates);
    params["categories"] = json!(request.filters.categories);
    params["root"] = json!(root);
    params
}

fn below(concept: &str) -> Vec<&'static str> {
    let below = concepts::below(concept).into_iter();
    below.map(|concept| concept.id).collect()
}

/// What `HELD`, `line` and the concept statements read. Every list is empty
/// when `focus` isn't a concept.
fn concept_parameters(focus: &str) -> Value {
    let children = concepts::all().iter();
    let children = children.filter(|concept| concept.parent == Some(focus));
    let narrower: Vec<_> = children
        .map(|concept| json!({"id": concept.id, "within": below(concept.id)}))
        .collect();
    let placeable = concepts::all().iter().filter(|concept| !concept.group);
    let mut params = themes::params(None, Kind::All);
    params["concepts"] = json!(below(focus));
    params["narrower"] = json!(narrower);
    params["broader"] = json!(concepts::get(focus).and_then(|concept| concept.parent));
    params["people"] = json!(focus == PEOPLE);
    params["placeable"] = json!(placeable.map(|concept| concept.id).collect::<Vec<_>>());
    params
}

/// Whether the finding `c` with the value `v` of the item `m` puts it in the
/// concept.
fn held() -> String {
    format!(
        "($people AND {UNNAMED} OR {FINDING} AND EXISTS {{
            MATCH (p:AGRConceptLabel {{label: v.label}}) WHERE p.concept IN $concepts }})"
    )
}

/// The finding that puts the item `$media` in the concept, first in label order.
fn line(media: &str) -> String {
    format!(
        "MATCH (m:AGRMedia {{id: {media}}})<-[:AGR_CLAIM_OF]-(c:AGRClaim {{effective: true}})-[:AGR_CLAIM_VALUE]->(v:AGRClaimValue)
         WHERE {} AND {}
         WITH c, v ORDER BY v.label, c.id LIMIT 1
         RETURN coalesce(v.owner_name, v.text) AS label, c.id AS claim",
        held(),
        visible("m")
    )
}

fn concept_statement(request: &Request, existence: bool, scan: bool) -> Option<String> {
    if request.filters.hide_concepts {
        return None;
    }
    let shown = visible("m");
    let (rows, line) = match (&request.focus, request.direction) {
        (NodeId::Media(_), _) | (NodeId::Entity(_), Direction::Incoming) => return None,
        (NodeId::Entity(_), Direction::Outgoing) => (
            "MATCH (v:AGRClaimValue {key: $focus}) WHERE v.kind IN ['theme', 'activity', 'thing']
             MATCH (p:AGRConceptLabel {label: v.label}) WHERE p.concept IN $placeable
             RETURN 'entity' AS from_type, $focus AS from_id, 'concept' AS namespace, p.concept AS neighbor
             UNION ALL
             MATCH (v:AGRClaimValue {key: $focus}) WHERE v.kind = 'people' AND v.label = 'people'
             RETURN 'entity' AS from_type, $focus AS from_id, 'concept' AS namespace, 'people' AS neighbor"
                .to_owned(),
            None,
        ),
        (NodeId::Concept(_), Direction::Outgoing) => (
            "WITH $broader AS broader WHERE broader IS NOT NULL
             RETURN 'concept' AS from_type, $focus AS from_id, 'concept' AS namespace, broader AS neighbor"
                .to_owned(),
            None,
        ),
        (NodeId::Concept(_), Direction::Incoming) => {
            let items = if scan {
                format!(
                    "MATCH (m:AGRMedia) WHERE m.id > $after_media AND {shown} AND EXISTS {{
                         MATCH (m)<-[:AGR_CLAIM_OF]-(c:AGRClaim {{effective: true}})-[:AGR_CLAIM_VALUE]->(v:AGRClaimValue)
                         WHERE {} }}",
                    held()
                )
            } else {
                format!(
                    "CALL () {{
                         MATCH (p:AGRConceptLabel) WHERE p.concept IN $concepts RETURN p.label AS label
                         UNION
                         WITH 'people' AS label WHERE $people RETURN label
                     }}
                     MATCH (v:AGRClaimValue {{label: label}})<-[:AGR_CLAIM_VALUE]-(c:AGRClaim {{effective: true}})-[:AGR_CLAIM_OF]->(m:AGRMedia)
                     WHERE m.id > $after_media AND {shown} AND {}",
                    held()
                )
            };
            (
                format!(
                    "UNWIND $narrower AS child WITH child WHERE EXISTS {{
                         MATCH (p:AGRConceptLabel) WHERE p.concept IN child.within
                         MATCH (v:AGRClaimValue {{label: p.label}})<-[:AGR_CLAIM_VALUE]-(c:AGRClaim {{effective: true}})-[:AGR_CLAIM_OF]->(m:AGRMedia)
                         WHERE {FINDING} AND {shown} }}
                     RETURN 'concept' AS from_type, child.id AS from_id, 'concept' AS namespace, child.id AS neighbor
                     UNION ALL
                     {items} WITH DISTINCT m.id AS id ORDER BY id LIMIT $limit
                     RETURN 'media' AS from_type, id AS from_id, 'media' AS namespace, id AS neighbor"
                ),
                Some(line("neighbor")),
            )
        }
    };
    if existence {
        return Some(format!(
            "CALL () {{ {rows} }} RETURN 1 AS result LIMIT $limit"
        ));
    }
    let to = match request.direction {
        Direction::Outgoing => "neighbor",
        Direction::Incoming => "$focus",
    };
    let line = line.map_or_else(
        || "WITH *, null AS label".to_owned(),
        |line| format!("OPTIONAL CALL (neighbor) {{ {line} }}"),
    );
    Some(format!(
        "CALL () {{ {rows} }}
         WITH from_type, from_id, namespace, neighbor, neighbor AS key, '' AS other_key
         {PAGE}
         {line}
         RETURN {{namespace: namespace, neighbor: neighbor, key: key, other_key: other_key,
             from_type: from_type, from_id: from_id, to_type: 'concept', to_id: {to}, label: label}} AS result
         ORDER BY namespace, neighbor"
    ))
}

/// `scan` reads the items of a concept in order, rather than from its labels.
fn statement(request: &Request, existence: bool, scan: bool) -> Option<String> {
    match request.kind {
        RelationKind::Similarity => None,
        RelationKind::Concept => concept_statement(request, existence, scan),
        RelationKind::Claim => {
            let (pattern, direction_filter, namespace, neighbor, category) = match (&request.focus, request.direction) {
                (NodeId::Media(_), Direction::Outgoing) => (
                    "MATCH (m:AGRMedia {id: $focus})<-[:AGR_CLAIM_OF]-(c:AGRClaim {effective: true})-[:AGR_CLAIM_VALUE]->(v:AGRClaimValue)",
                    "AND subject IS NULL", "'entity'", "v.key", "v.kind"),
                (NodeId::Entity(_), Direction::Outgoing) => (
                    "MATCH (:AGRClaimValue {key: $focus})<-[:AGR_CLAIM_SUBJECT]-(c:AGRClaim {effective: true})-[:AGR_CLAIM_OF]->(m:AGRMedia)
                     MATCH (c)-[:AGR_CLAIM_VALUE]->(v:AGRClaimValue)",
                    "", "'entity'", "v.key", "v.kind"),
                (NodeId::Entity(_), Direction::Incoming) => (
                    "MATCH (v:AGRClaimValue {key: $focus})<-[:AGR_CLAIM_VALUE]-(c:AGRClaim {effective: true})-[:AGR_CLAIM_OF]->(m:AGRMedia)",
                    "", "CASE WHEN subject IS NULL THEN 'media' ELSE 'entity' END", "coalesce(subject.key, m.id)", "subject.kind"),
                (NodeId::Media(_), Direction::Incoming) | (NodeId::Concept(_), _) => return None,
            };
            let shown = visible("m");
            let base = format!("{pattern}
                OPTIONAL MATCH (c)-[:AGR_CLAIM_SUBJECT]->(subject:AGRClaimValue)
                WITH c, m, v, subject WHERE NOT coalesce(c.rejected, false) AND {shown} {direction_filter}
                AND NOT c.predicate IN $predicates
                AND ({category} IS NULL OR NOT {category} IN $categories OR coalesce({neighbor} = $root, false))");
            if existence {
                return Some(format!("{base} RETURN 1 AS result LIMIT $limit"));
            }
            Some(format!("{base}
                WITH DISTINCT c, m, v, subject, {namespace} AS namespace, {neighbor} AS neighbor, c.id AS key, '' AS other_key
                {PAGE}
                RETURN {{namespace: namespace, neighbor: neighbor, key: key, other_key: other_key,
                    from_type: CASE WHEN subject IS NULL THEN 'media' ELSE 'entity' END,
                    from_id: coalesce(subject.key, m.id), to_type: 'entity', to_id: v.key,
                    owner: m.id, predicate: c.predicate, origin: c.origin, provisional: coalesce(c.provisional, false),
                    competing: COUNT {{ MATCH (c)<-[link:AGR_COMPETES_WITH|AGR_UNRESOLVED_WITH]-(other:AGRClaim)
                              OPTIONAL MATCH (other)-[:AGR_CLAIM_VALUE]->(alternative:AGRClaimValue)
                              RETURN DISTINCT type(link), alternative.kind,
                                CASE WHEN alternative.shared THEN alternative.key
                                     ELSE toLower(coalesce(alternative.text, other.id)) END }}}} AS result"))
        }
        RelationKind::ObservedNext => {
            if request.filters.hide_next || !matches!(request.focus, NodeId::Media(_)) {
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
            let base = format!("{pattern}
                WHERE a.kind = 'viewer' AND b.kind = 'viewer' AND a.account_id = b.account_id AND m.id <> n.id
                  AND {}", observed_ends());
            if existence {
                return Some(format!("{base} RETURN 1 AS result LIMIT $limit"));
            }
            Some(format!("{base}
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
        RelationKind::Similarity => return Err(Failure::Protocol),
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
        RelationKind::Concept => (
            RelationId::Concept {
                from: node_id(&value["from_type"], &value["from_id"])?,
                concept: string(&value["to_id"])?,
            },
            RelationDetails::Concept {
                label: optional_string(&value["label"]),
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
        Some("concept") => Ok(NodeId::Concept(id)),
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

mod evidence;
