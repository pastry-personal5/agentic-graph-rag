use super::*;
use agr_domain::graph::{
    AnalysisState, ClaimRecord, EvidenceItems, RelationDetails, SimilarityStatus,
};
use serde_json::{Value, json};

pub(super) fn node_key(id: &NodeId) -> String {
    match id {
        NodeId::Media(id) => format!("media:{id}"),
        NodeId::Entity(id) => format!("entity:{id}"),
        NodeId::Concept(id) => format!("concept:{id}"),
    }
}

pub(super) fn edge_key(id: &RelationId) -> String {
    match id {
        RelationId::Similarity {
            first,
            second,
            profile,
        } => json!(["similarity", profile, first, second]).to_string(),
        RelationId::Claim(id) => format!("claim:{id}"),
        RelationId::ObservedNext {
            account,
            from_source,
            to_source,
        } => json!([account, from_source, to_source]).to_string(),
        RelationId::Concept { from, concept } => {
            json!(["concept", node_key(from), concept]).to_string()
        }
    }
}

pub(super) fn lane_key(lane: &Lane) -> String {
    match lane {
        Lane::Root => "root".into(),
        Lane::List => "list".into(),
        Lane::Coverage => "coverage".into(),
        Lane::Evidence(lane) => lane.key().into(),
        Lane::Expand(id) => node_key(id),
    }
}

fn node_value(node: &Node, epoch: u64, preferred: &str) -> Value {
    let key = node_key(&node.id());
    match node {
        Node::Media(media) => json!({
            "key": key, "media": media.position.id, "kind": media.kind, "title": media.title,
            "time": media.local_time,
            "historical": !media.accounts.is_empty() && media.accounts.iter().all(|account| account.historical),
            "account": media.accounts.iter().find(|account| account.id == preferred)
                .or_else(|| media.accounts.first()).map(|account| &account.id),
            "image": crate::browse_images::source(epoch, media.thumbnail.as_ref()),
            "analysis": match media.analysis {
                AnalysisState::AwaitingDescription => "description",
                AnalysisState::AwaitingAnalysis => "analysis",
                AnalysisState::Analyzed => "analyzed",
            },
        }),
        Node::Entity(entity) => json!({
            "key": key, "kind": entity.kind, "title": entity.text, "context": entity.identity_context, "ownerName":entity.owner_name
        }),
        Node::Concept(concept) => json!({"key": key, "kind": "concept", "title": concept.name}),
    }
}

fn relationship_value(relation: &Relationship) -> Value {
    let key = edge_key(&relation.id);
    let from = node_key(&relation.from);
    let to = node_key(&relation.to);
    match &relation.details {
        RelationDetails::Similarity {
            score_millionths,
            profile,
            first_thumbnail,
            second_thumbnail,
            recipe,
        } => json!({
            "key":key, "from":from, "to":to, "kind":"similarity", "score":*score_millionths as f64 / 1_000_000.0,
            "profile":profile, "firstThumbnail":first_thumbnail, "secondThumbnail":second_thumbnail, "recipe":recipe,
        }),
        RelationDetails::Claim {
            owner,
            predicate,
            origin,
            provisional,
            competing,
        } => json!({
            "key": key, "from": from, "to": to, "kind": predicate, "origin": origin,
            "provisional": provisional, "competing": competing, "owner": owner,
        }),
        RelationDetails::ObservedNext { job, step, seen_ms } => {
            let RelationId::ObservedNext { account, .. } = &relation.id else {
                unreachable!()
            };
            json!({"key": key, "from": from, "to": to, "kind": "next", "account": account,
                "job": job, "step": step, "seen": seen_ms})
        }
        RelationDetails::Concept { label } => {
            json!({"key": key, "from": from, "to": to, "kind": "concept", "label": label})
        }
    }
}

fn claim_value(claim: &ClaimRecord) -> Value {
    json!({"id": claim.id, "key": edge_key(&RelationId::Claim(claim.id.clone())), "kind": claim.predicate,
        "value": claim.value, "origin": claim.origin, "effective": claim.effective,
        "rejected": claim.rejected, "restored": claim.restored, "change": claim.change, "provisional": claim.provisional,
        "job": claim.job, "attempt": claim.attempt, "model": claim.model,
        "prompt": claim.prompt_version, "created": claim.created_ms,
        "support": claim.support, "unresolved": claim.unresolved})
}

impl GraphControllerRust {
    pub(super) fn register_assets(&mut self) {
        let Some(root) = self.assets_root.as_ref() else {
            return;
        };
        let epoch = *self
            .assets_epoch
            .get_or_insert_with(crate::browse_images::next_epoch);
        let (nodes, _) = self.focus.scene.visible(&self.filters);
        let evidence = self.evidence.values().flat_map(|item| &item.pages);
        let assets = nodes
            .iter()
            .filter_map(|id| self.focus.scene.nodes.get(id))
            .chain(self.rows.nodes.values())
            .chain(evidence.clone().flat_map(|page| &page.endpoints))
            .chain(
                evidence
                    .filter_map(|page| match &page.items {
                        EvidenceItems::Citations(citations) => Some(citations),
                        _ => None,
                    })
                    .flatten()
                    .map(|citation| &citation.media),
            )
            .filter_map(|node| match node {
                Node::Media(media) => media.thumbnail.as_ref(),
                _ => None,
            });
        crate::browse_images::register(epoch, Some(root), assets);
    }

    pub(super) fn project(&self) -> QString {
        let epoch = self.assets_epoch.unwrap_or(0);
        let node_json = |node: &Node| node_value(node, epoch, &self.focus.account);
        let (visible, edges) = self.focus.scene.visible(&self.filters);
        let positions = &self.focus.scene.positions[self.mode];
        let nodes: Vec<_> = visible
            .iter()
            .filter_map(|id| {
                let node = self.focus.scene.nodes.get(id)?;
                let position = positions.get(id)?;
                let mut value = node_json(node);
                value["x"] = json!(position[0]);
                value["y"] = json!(position[1]);
                value["expand"] = json!(
                    self.focus
                        .expansions
                        .get(id)
                        .is_none_or(|expansion| !expansion.paused && expansion.has_more())
                );
                value["collapse"] = json!(self.focus.scene.has_expansion(id));
                value["paused"] = json!(
                    self.focus
                        .expansions
                        .get(id)
                        .is_some_and(|branch| branch.paused)
                );
                Some(value)
            })
            .collect();
        let mut relationship_nodes = BTreeMap::new();
        for node in self
            .focus
            .scene
            .nodes
            .values()
            .chain(self.rows.nodes.values())
        {
            relationship_nodes.insert(node_key(&node.id()), node_json(node));
        }
        let project_edge = |edge: &Relationship| {
            let mut value = relationship_value(edge);
            if let RelationId::ObservedNext { account, .. } = &edge.id {
                let address = [&edge.from, &edge.to].into_iter().find_map(|id| {
                    match self
                        .focus
                        .scene
                        .nodes
                        .get(id)
                        .or_else(|| self.rows.nodes.get(id))
                    {
                        Some(Node::Media(media)) => media
                            .accounts
                            .iter()
                            .find(|entry| &entry.id == account)
                            .map(|entry| &entry.address),
                        _ => None,
                    }
                });
                value["accountAddress"] = json!(address);
            }
            value
        };
        let selected = self.focus.selected.as_ref().map(node_key);
        let selected_edge = self
            .focus
            .selected_edge
            .as_ref()
            .map(|edge| edge_key(&edge.id));
        let mut groups: Vec<_> = self
            .rows
            .groups
            .iter()
            .map(|(&group, value)| {
                json!({"key": group_key(group), "more": value.next.is_some(),
                "rows": value.relationships.iter().map(project_edge).collect::<Vec<_>>()})
            })
            .collect();
        if let Some(edge) = &self.focus.selected_edge
            && !self
                .rows
                .groups
                .values()
                .any(|group| group.relationships.iter().any(|row| row.id == edge.id))
        {
            groups.insert(0, json!({"key": "selected", "rows": [project_edge(edge)]}));
        }
        let similarity = self
            .rows
            .availability
            .as_ref()
            .and_then(|available| available.similarity)
            .map(|status| match status {
                SimilarityStatus::Ready
                    if groups.iter().any(|group| {
                        group["key"] == "similarity"
                            && group["rows"]
                                .as_array()
                                .is_some_and(|rows| !rows.is_empty())
                    }) =>
                {
                    "ready"
                }
                SimilarityStatus::Ready | SimilarityStatus::ApproximateEmpty => "empty",
                SimilarityStatus::ExactEmpty => "exactEmpty",
                SimilarityStatus::Unindexed => "unindexed",
                SimilarityStatus::Populating => "populating",
                SimilarityStatus::Unavailable => "unavailable",
                SimilarityStatus::Failed => "failed",
            });
        let mut evidence = serde_json::Map::new();
        for (&group, item) in &self.evidence {
            let mut rows = Vec::new();
            let mut header = Value::Null;
            let mut web = Vec::new();
            for page in &item.pages {
                if group == EvidenceLane::Citations && header.is_null() {
                    let preferred = match &page.relationship.id {
                        RelationId::ObservedNext { account, .. } => account,
                        _ => &self.focus.account,
                    };
                    header = json!({"relation": project_edge(&page.relationship),
                        "from": page.endpoints.iter().find(|node| node.id() == page.relationship.from).map(node_json),
                        "to": page.endpoints.iter().find(|node| node.id() == page.relationship.to).map(node_json),
                        "claim": page.claim.as_ref().map(claim_value),
                        "media": page.endpoints.iter().filter(|node| matches!(node, Node::Media(_)))
                            .map(|node| node_value(node, epoch, preferred)).collect::<Vec<_>>()});
                }
                web.extend(&page.web);
                match &page.items {
                    EvidenceItems::Claims(claims) => rows.extend(claims.iter().map(claim_value)),
                    EvidenceItems::Citations(citations) => rows.extend(citations.iter().map(|cite| {
                        json!({"media": node_json(&cite.media), "field": cite.field, "version": cite.version,
                            "quote": cite.quote, "context": cite.context, "start": cite.start, "end": cite.end,
                            "seconds": cite.frame_time.map(|(value, scale)| value as f64 / scale as f64)})
                    })),
                }
            }
            evidence.insert(
                group.key().into(),
                json!({"header": header, "rows": rows, "web": web, "more": item.next.is_some()}),
            );
        }
        let states: BTreeMap<_, _> = self
            .pending
            .iter()
            .map(|(lane, pending)| {
                (
                    lane_key(lane),
                    if pending.failed { "failed" } else { "loading" },
                )
            })
            .collect();
        QString::from(json!({
            "root": self.focus.scene.root.as_ref().map(node_key),
            "target": self.target.as_ref().map(node_key),
            "missing": self.missing, "evidenceMissing": self.evidence_missing,
            "selected": selected, "selectedEdge": selected_edge,
            "retainedNodes": self.focus.scene.nodes.len(), "nodes": nodes, "edges": edges.iter().map(|id| project_edge(&self.focus.scene.edges[id])).collect::<Vec<_>>(),
            "hiddenRelationships": self.rows.availability.as_ref().is_some_and(|known| known.hidden_relationships),
            "noFindings": self.rows.availability.as_ref().is_some_and(|known| !known.unfiltered_claims),
            "decisions": self.rows.availability.as_ref().map(|known| known.rejected_decisions.iter().map(claim_value).collect::<Vec<_>>()),
            "moreDecisions": self.rows.availability.as_ref().is_some_and(|known| known.more_rejected_decisions),
            "groups": groups, "similarity": similarity, "relationshipNodes": relationship_nodes, "evidence": evidence, "states": states,
            "back": self.can_cancel_focus_change() || !self.history.is_empty(), "total": self.coverage.map(|coverage| coverage.total),
            "waiting": self.coverage.map(|coverage| coverage.waiting),
            "photoIndexCoverage": self.coverage.and_then(|coverage| coverage.photo_index_coverage)
                .map(|(indexed,total)| json!({"indexed":indexed,"total":total})),
            "presentation": self.focus.presentation, "presentationEpoch": self.presentation_epoch,
            "filtered": !self.filters.is_empty(),
            "closed": self.undo.as_ref().map(|undo| undo.closed),
            "capacity": self.focus.expansions.values().any(|expansion| expansion.paused),
        }).to_string().as_str())
    }
}
