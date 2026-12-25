//! On-demand evidence resolved against its saved, owner-verified sources.

use super::*;
use agr_domain::graph::{
    Citation, ClaimRecord, EvidenceCursor, EvidenceGroup, EvidenceItems, EvidencePage, PAGE_SIZE,
};

const CLAIM_RECORD: &str = "c {.id, .predicate, .origin, .effective, .rejected,
    .provisional, .job_id, .attempt, .model, .prompt_version, .change, .created_ms, restored: c.restores IS NOT NULL, value: coalesce(v.owner_name, v.text)}";

impl Browse {
    /// The inner None indicates a missing relationship. The outer None invalidates the read.
    pub fn graph_evidence(
        &self,
        id: &RelationId,
        group: EvidenceGroup,
        cursor: Option<&EvidenceCursor>,
    ) -> Result<Observed<Option<Option<EvidencePage>>>, Failure> {
        let read = self.consistent(|db| {
            let revision = db.revision()?;
            if cursor.is_some_and(|cursor| {
                &cursor.relation != id
                    || cursor.group != group
                    || cursor.library != db.binding.library_id
                    || cursor.epoch != db.epoch()
                    || cursor.revision != revision
            }) {
                return Ok(None);
            }
            Ok(Some(db.read_graph_evidence(id, group, cursor, revision)?))
        })?;
        let read = stable(read);
        Ok(Observed {
            baseline: read.baseline,
            started: read.started,
            observed: read.observed,
            value: read.value.flatten(),
        })
    }

    fn read_graph_evidence(
        &self,
        id: &RelationId,
        group: EvidenceGroup,
        cursor: Option<&EvidenceCursor>,
        revision: u64,
    ) -> Result<Option<EvidencePage>, Failure> {
        if let RelationId::Similarity {
            first,
            second,
            profile,
        } = id
        {
            if profile != agr_domain::similarity::PROFILE {
                return Ok(None);
            }
            let first_current = crate::similarity::current_embedding("a", "x");
            let second_current = crate::similarity::current_embedding("b", "y");
            let rows = self.query(
                &format!("MATCH (a:AGRMedia {{id:$first}})<-[:AGR_EMBEDDING_OF]-(x:AGRPhotoEmbeddingDinov2),
                       (b:AGRMedia {{id:$second}})<-[:AGR_EMBEDDING_OF]-(y:AGRPhotoEmbeddingDinov2)
                 WHERE {first_current} AND {second_current}
                 RETURN {{score:vector.similarity.cosine(x.values,y.values),
                    first:x.thumbnail, second:y.thumbnail, recipe:x.recipe}} AS result"),
                json!({"first":first, "second":second}),
            )?;
            let Some(value) = rows.first().and_then(|row| row.first()) else {
                return Ok(None);
            };
            let from = NodeId::Media(first.clone());
            let to = NodeId::Media(second.clone());
            let endpoints = self
                .graph_nodes(&BTreeSet::from([from.clone(), to.clone()]))?
                .into_values()
                .collect();
            let score = value["score"].as_f64().ok_or(Failure::Protocol)?;
            return Ok(Some(EvidencePage {
                relationship: Relationship {
                    id: id.clone(),
                    from,
                    to,
                    details: RelationDetails::Similarity {
                        profile: profile.clone(),
                        score_millionths: ((2.0 * score - 1.0) * 1_000_000.0).round() as i64,
                        first_thumbnail: string(&value["first"])?,
                        second_thumbnail: string(&value["second"])?,
                        recipe: number(&value["recipe"])?,
                    },
                },
                endpoints,
                claim: None,
                items: EvidenceItems::Citations(vec![]),
                web: vec![],
                next: None,
                revision,
            }));
        }
        if let RelationId::Concept { from, concept } = id {
            return self.concept_evidence(id, from, concept, (group, cursor, revision));
        }
        let (kind, rows) = match id {
            RelationId::Similarity { .. } | RelationId::Concept { .. } => unreachable!(),
            RelationId::Claim(id) => (
                RelationKind::Claim,
                self.query(
                    &format!("MATCH (c:AGRClaim {{id: $id, effective: true}})-[:AGR_CLAIM_OF]->(m:AGRMedia)
                        MATCH (c)-[:AGR_CLAIM_VALUE]->(v:AGRClaimValue)
                        WHERE NOT coalesce(c.rejected, false) AND {}
                        OPTIONAL MATCH (c)-[:AGR_CLAIM_SUBJECT]->(subject:AGRClaimValue)
                        RETURN {{edge: {{namespace: 'entity', neighbor: v.key, key: c.id, other_key: '',
                            from_type: CASE WHEN subject IS NULL THEN 'media' ELSE 'entity' END,
                            from_id: coalesce(subject.key, m.id), to_type: 'entity', to_id: v.key,
                            owner: m.id, predicate: c.predicate, origin: c.origin,
                            provisional: coalesce(c.provisional, false),
                            competing: COUNT {{ MATCH (c)<-[link:AGR_COMPETES_WITH|AGR_UNRESOLVED_WITH]-(other:AGRClaim)
                              OPTIONAL MATCH (other)-[:AGR_CLAIM_VALUE]->(alternative:AGRClaimValue)
                              RETURN DISTINCT type(link), alternative.kind,
                                CASE WHEN alternative.shared THEN alternative.key
                                     ELSE toLower(coalesce(alternative.text, other.id)) END }}}},
                        claim: {CLAIM_RECORD}}} AS result LIMIT 1", visible("m")),
                    json!({"id": id}),
                )?,
            ),
            RelationId::ObservedNext { account, from_source, to_source } => (
                RelationKind::ObservedNext,
                self.query(
                    &format!("MATCH (m:AGRMedia)<-[:AGR_SOURCE_OF]-(a:AGRSource {{key: $from}})-[edge:AGR_NEXT]->
                            (b:AGRSource {{key: $to}})-[:AGR_SOURCE_OF]->(n:AGRMedia)
                     WHERE a.kind = 'viewer' AND b.kind = 'viewer' AND a.account_id = $account
                        AND b.account_id = $account AND m.id <> n.id
                        AND {}
                     RETURN {{edge: {{namespace: 'media', neighbor: n.id, key: a.key, other_key: b.key,
                        from_type: 'media', from_id: m.id, to_type: 'media', to_id: n.id,
                        account: a.account_id, job: edge.job_id, step: edge.step, seen_ms: edge.seen_ms}}}} AS result
                     LIMIT 1", observed_ends()),
                    json!({"account": account, "from": from_source, "to": to_source}),
                )?,
            ),
        };
        let Some(row) = rows.first() else {
            return Ok(None);
        };
        let (relationship, _) = read_relationship(&row[0]["edge"], kind)?;
        let mut ids = BTreeSet::from([relationship.from.clone(), relationship.to.clone()]);
        if let RelationDetails::Claim { owner, .. } = &relationship.details {
            ids.insert(NodeId::Media(owner.clone()));
        }
        let endpoints = self.graph_nodes(&ids)?.into_values().collect();
        let claim = row[0].get("claim").map(read_claim).transpose()?;
        let after = cursor.map_or("", |cursor| cursor.after.as_str());
        let (items, after) = match (id, group) {
            (RelationId::Claim(id), EvidenceGroup::Citations) => {
                let offset = after.parse().unwrap_or(0);
                let (citations, more) = self.graph_citations(id, offset)?;
                (
                    EvidenceItems::Citations(citations),
                    more.then(|| (offset + PAGE_SIZE).to_string()),
                )
            }
            (RelationId::Claim(id), group) => {
                let (claims, next) = self.graph_linked_claims(id, group, after)?;
                (EvidenceItems::Claims(claims), next)
            }
            _ => (EvidenceItems::Citations(vec![]), None),
        };
        let web = match id {
            RelationId::Claim(id) if group == EvidenceGroup::Citations && cursor.is_none() => {
                let rows = self.query(
                    &format!(
                        "MATCH (c:AGRClaim {{id: $id}}) RETURN COLLECT {{ {} }} AS result",
                        crate::web::CITED
                    ),
                    json!({"id": id}),
                )?;
                rows.first()
                    .map_or(Ok(vec![]), |row| crate::web::cited(&row[0]))?
            }
            _ => vec![],
        };
        Ok(Some(EvidencePage {
            relationship,
            endpoints,
            claim,
            items,
            web,
            next: after.map(|after| EvidenceCursor {
                relation: id.clone(),
                group,
                library: self.binding.library_id.clone(),
                epoch: self.epoch(),
                revision,
                after,
            }),
            revision,
        }))
    }

    /// A line from a photo or video has the evidence of its finding. The others
    /// come from a placement, which has none.
    fn concept_evidence(
        &self,
        id: &RelationId,
        from: &NodeId,
        concept: &str,
        (group, cursor, revision): (EvidenceGroup, Option<&EvidenceCursor>, u64),
    ) -> Result<Option<EvidencePage>, Failure> {
        let to = NodeId::Concept(concept.into());
        let relationship = |label| Relationship {
            id: id.clone(),
            from: from.clone(),
            to: to.clone(),
            details: RelationDetails::Concept { label },
        };
        let endpoints = self.graph_nodes(&BTreeSet::from([from.clone(), to.clone()]))?;
        if endpoints.len() < 2 {
            return Ok(None);
        }
        let endpoints: Vec<_> = endpoints.into_values().collect();
        if let NodeId::Media(media) = from {
            let mut params = concept_parameters(concept);
            params["media"] = json!(media);
            let rows = self.query(
                &format!(
                    "CALL () {{ {} }} RETURN [label, claim] AS result",
                    line("$media")
                ),
                params,
            )?;
            let Some(row) = rows.first() else {
                return Ok(None);
            };
            let claim = RelationId::Claim(string(&row[0][1])?);
            let page = self.read_graph_evidence(&claim, group, cursor, revision)?;
            return Ok(page.map(|page| EvidencePage {
                relationship: relationship(optional_string(&row[0][0])),
                endpoints,
                next: page.next.map(|next| EvidenceCursor {
                    relation: id.clone(),
                    ..next
                }),
                ..page
            }));
        }
        let request = Request {
            focus: from.clone(),
            kind: RelationKind::Concept,
            direction: Direction::Outgoing,
            size: 1,
            filters: Filters::default(),
            root: None,
        };
        let lines = self.graph_relationships(&request, None)?;
        if !lines.iter().any(|(line, _)| line.id == *id) {
            return Ok(None);
        }
        Ok(Some(EvidencePage {
            relationship: relationship(None),
            endpoints,
            claim: None,
            items: EvidenceItems::Citations(vec![]),
            web: vec![],
            next: None,
            revision,
        }))
    }

    pub(super) fn rejected_graph_decisions(
        &self,
        id: &str,
    ) -> Result<(Vec<ClaimRecord>, bool), Failure> {
        let rows = self.query(
            "MATCH (:AGRMedia {id: $id})<-[:AGR_CLAIM_OF]-(c:AGRClaim {effective:true, rejected:true})
             WHERE c.origin IN ['owner', 'review']
             WITH DISTINCT c ORDER BY c.id LIMIT $limit
             OPTIONAL MATCH (c)-[:AGR_CLAIM_VALUE]->(v:AGRClaimValue)
             RETURN c {.id, .predicate, .origin, .effective, .rejected, .provisional,
                       .job_id, .attempt, .model, .prompt_version, .change, .created_ms, restored: c.restores IS NOT NULL,
                       value:coalesce(v.owner_name,v.text), support: COLLECT {
                           MATCH (c)<-[:AGR_COMPETES_WITH|AGR_UNRESOLVED_WITH]-(other)-[cite:AGR_CITES]->()
                           RETURN DISTINCT cite.quote AS quote ORDER BY quote LIMIT 8
                       }} AS result
             ORDER BY c.id",
            json!({"id": id, "limit": PAGE_SIZE + 1}),
        )?;
        let decisions = rows
            .iter()
            .take(PAGE_SIZE)
            .map(|row| read_claim(&row[0]))
            .collect::<Result<_, _>>()?;
        Ok((decisions, rows.len() > PAGE_SIZE))
    }

    fn graph_linked_claims(
        &self,
        id: &str,
        group: EvidenceGroup,
        after: &str,
    ) -> Result<(Vec<ClaimRecord>, Option<String>), Failure> {
        let rows = match group {
            EvidenceGroup::History => self.query(
                &format!(
                    "MATCH (:AGRClaim {{id:$id}})-[:AGR_SUPERSEDES*1..]->(c:AGRClaim)-[:AGR_CLAIM_OF]->(m:AGRMedia)
                     WHERE c.id > $after AND {}
                     WITH DISTINCT c ORDER BY c.id LIMIT $limit
                     OPTIONAL MATCH (c)-[:AGR_CLAIM_VALUE]->(v:AGRClaimValue)
                     RETURN [{CLAIM_RECORD}, c.id] AS result ORDER BY c.id",
                    visible("m")
                ),
                json!({"id":id, "after":after, "limit":PAGE_SIZE + 1}),
            )?,
            EvidenceGroup::Competition => self.query(
                &"MATCH (:AGRClaim {id:$id})<-[link:AGR_COMPETES_WITH|AGR_UNRESOLVED_WITH]-
                       (claim:AGRClaim)-[:AGR_CLAIM_OF]->(m:AGRMedia)
                 WHERE {visible}
                 OPTIONAL MATCH (claim)-[:AGR_CLAIM_VALUE]->(v:AGRClaimValue)
                 WITH claim, v, type(link) AS relation
                 ORDER BY claim.id
                 WITH relation, coalesce(v.kind,'') AS kind,
                      CASE WHEN v.shared THEN v.key ELSE toLower(coalesce(v.text,claim.id)) END AS normalized,
                      head(collect(claim)) AS c, min(v.text) AS label
                 WITH c, relation, label, relation + '|' + kind + '|' + normalized AS key
                 WHERE key > $after
                 ORDER BY key LIMIT $limit
                 RETURN [c {.id, .predicate, .origin, .effective, .rejected, .provisional, .job_id,
                     .attempt, .model, .prompt_version, .change, .created_ms, restored: c.restores IS NOT NULL, value:label,
                     unresolved:relation = 'AGR_UNRESOLVED_WITH', support: COLLECT {
                         MATCH (anchor:AGRClaim {id:$id})<-[l:AGR_COMPETES_WITH|AGR_UNRESOLVED_WITH]-
                               (same:AGRClaim)-[cite:AGR_CITES]->()
                         MATCH (same)-[:AGR_CLAIM_VALUE]->(value:AGRClaimValue)
                         WHERE type(l) + '|' + value.kind + '|' +
                             CASE WHEN value.shared THEN value.key ELSE toLower(value.text) END = key
                         RETURN DISTINCT cite.quote AS quote ORDER BY quote LIMIT 8
                     }}, key] AS result ORDER BY key".replace("{visible}", &visible("m")),
                json!({"id":id, "after":after, "limit":PAGE_SIZE + 1}),
            )?,
            EvidenceGroup::Citations => return Err(Failure::Protocol),
        };
        let claims = rows
            .iter()
            .take(PAGE_SIZE)
            .map(|row| read_claim(&row[0][0]))
            .collect::<Result<Vec<_>, _>>()?;
        let next = rows
            .get(PAGE_SIZE - 1)
            .filter(|_| rows.len() > PAGE_SIZE)
            .map(|row| string(&row[0][1]))
            .transpose()?;
        Ok((claims, next))
    }

    fn graph_citations(&self, id: &str, offset: usize) -> Result<(Vec<Citation>, bool), Failure> {
        let rows = self.query(
            &"MATCH (c:AGRClaim {id: $id})-[cite:AGR_CITES]->(source:AGRMedia)
             WHERE {visible}
             WITH DISTINCT c, source, cite.version AS version, cite.field AS field,
                cite.start AS start, cite.end AS end, cite.quote AS quote
             ORDER BY source.id, version, field, start, end, quote SKIP $offset LIMIT $limit
             OPTIONAL MATCH (g:AGRGeneratedText {id: version})-[:AGR_TEXT_OF]->(source)
             OPTIONAL MATCH (edit:AGROwnerEdit {id:version})-[:AGR_EDIT_OF]->(source)
             OPTIONAL MATCH (candidate:AGRClaim {id: version})-[:AGR_CLAIM_OF]->(source)
             OPTIONAL MATCH (candidate)-[:AGR_CLAIM_VALUE]->(v:AGRClaimValue)
             OPTIONAL MATCH (o:AGRObservation {key: version})-[:AGR_OBSERVED_IN]->(:AGRSource)-[:AGR_SOURCE_OF]->(source)
             OPTIONAL MATCH (g)-[span:AGR_OBSERVES]->(frame:AGRVideoFrame {media_id: source.id})<-[:AGR_SUPPORTED_BY]-(c)
             WHERE field IN ['observation', 'review_observation'] AND span.start <= start AND end <= span.end
             WITH source, version, field, start, end, quote, g, v, o, edit, frame ORDER BY frame.key
             WITH source, version, field, start, end, quote, g, v, o, edit, head(collect(frame)) AS frame
             RETURN {media: source.id, version: version, field: field, start: start, end: end, quote: quote,
                text: CASE
                    WHEN field = 'owner' THEN edit.value
                    WHEN field = 'candidate' THEN v.text
                    WHEN field = 'capture_date' THEN coalesce(g.original_capture_date, substring(o.local_time, 0, 10))
                    WHEN field = 'title' AND g.kind = 'photo_title' THEN g.text
                    WHEN field = 'video_title' AND g.kind = 'video_title' THEN g.text
                    WHEN field IN ['description', 'nearby_description'] AND g.kind IN ['photo_description', 'video_description'] THEN g.text
                    WHEN field = 'observation' AND g.kind = 'video_description' AND frame IS NOT NULL THEN g.text
                    WHEN field = 'review_observation' AND g.kind = field THEN g.text
                END, offset: frame.offset_value, timescale: frame.offset_timescale} AS result
             ORDER BY source.id, version, field, start, end, quote".replace("{visible}", &visible("source")),
            json!({"id": id, "offset": offset, "limit": PAGE_SIZE + 1}),
        )?;
        let ids = rows
            .iter()
            .take(PAGE_SIZE)
            .map(|row| string(&row[0]["media"]).map(NodeId::Media))
            .collect::<Result<BTreeSet<_>, _>>()?;
        let nodes = self.graph_nodes(&ids)?;
        let citations = rows
            .iter()
            .take(PAGE_SIZE)
            .map(|row| read_citation(&row[0], &nodes))
            .collect::<Result<_, _>>()?;
        Ok((citations, rows.len() > PAGE_SIZE))
    }
}

fn read_claim(value: &Value) -> Result<ClaimRecord, Failure> {
    Ok(ClaimRecord {
        id: string(&value["id"])?,
        predicate: string(&value["predicate"])?,
        value: optional_string(&value["value"]),
        origin: string(&value["origin"])?,
        effective: value["effective"].as_bool().unwrap_or(false),
        rejected: value["rejected"].as_bool().unwrap_or(false),
        restored: value["restored"] == true,
        change: optional_string(&value["change"]),
        provisional: value["provisional"].as_bool().unwrap_or(false),
        job: optional_string(&value["job_id"]),
        attempt: optional_string(&value["attempt"]),
        model: optional_string(&value["model"]),
        prompt_version: optional_string(&value["prompt_version"]),
        created_ms: value["created_ms"].as_i64(),
        support: value["support"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
        unresolved: value["unresolved"] == true,
    })
}

fn read_citation(value: &Value, nodes: &BTreeMap<NodeId, Node>) -> Result<Citation, Failure> {
    let media = nodes
        .get(&NodeId::Media(string(&value["media"])?))
        .cloned()
        .ok_or(Failure::Protocol)?;
    let bound = |key: &str| {
        value[key]
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .ok_or(Failure::Protocol)
    };
    let start = bound("start")?;
    let end = bound("end")?;
    let quote = string(&value["quote"])?;
    let context = value["text"].as_str().and_then(|text| {
        if text.get(start..end)? != quote {
            return None;
        }
        let before: String = text[..start]
            .chars()
            .rev()
            .take(100)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let after = text[end..].chars().take(100).collect();
        Some((before, after))
    });
    let frame_time = context.as_ref().and_then(|_| {
        value["offset"]
            .as_i64()
            .zip(value["timescale"].as_u64().filter(|scale| *scale > 0))
    });
    Ok(Citation {
        media,
        version: string(&value["version"])?,
        field: string(&value["field"])?,
        start,
        end,
        quote,
        context,
        frame_time,
    })
}
