//! Scoped Ask query and question accounting. All Cypher is owned by the
//! adapter; provider strings only occur as bound parameter values.

use crate::{
    Failure,
    browse::{Browse, DESCRIPTION, Observed, TITLE, visible},
    corrections::PLACE,
};
use agr_domain::ask::{
    self, Answer, Citation, Coverage, Evidence, Fact, Media, Operation, Plan, Scope,
};
use serde_json::{Value, json};

fn held(media: &str) -> String {
    format!(
        "{} AND EXISTS {{
        MATCH ({media})<-[:AGR_COPY_OF]-(copy:AGRCopy)
        WHERE ($account IS NULL OR copy.account_id = $account) AND {} }}",
        visible(media),
        visible("copy")
    )
}

fn claim_scope(claim: &str, media: &str) -> String {
    let owner = held(media);
    let source = held("source");
    format!(
        "{claim}.effective = true AND NOT coalesce({claim}.rejected,false)
        AND {owner}
        AND EXISTS {{ MATCH ({claim})-[:AGR_CITES]->(:AGRMedia) }}
        AND NOT EXISTS {{ MATCH ({claim})-[citation:AGR_CITES]->(source:AGRMedia)
                         WHERE NOT ({source}) OR EXISTS {{
                            MATCH (:AGRObservation {{key:citation.version}})-[:AGR_OBSERVED_IN]->(observation_source:AGRSource)
                            WHERE $account IS NOT NULL AND observation_source.account_id <> $account
                         }} OR NOT EXISTS {{
                            OPTIONAL MATCH (g:AGRGeneratedText {{id:citation.version}})-[:AGR_TEXT_OF]->(source)
                            OPTIONAL MATCH (e:AGROwnerEdit {{id:citation.version}})-[:AGR_EDIT_OF]->(source)
                            OPTIONAL MATCH (candidate:AGRClaim {{id:citation.version}})-[:AGR_CLAIM_OF]->(source)
                            OPTIONAL MATCH (candidate)-[:AGR_CLAIM_VALUE]->(citation_value:AGRClaimValue)
                            OPTIONAL MATCH (o:AGRObservation {{key:citation.version}})-[:AGR_OBSERVED_IN]->(:AGRSource)-[:AGR_SOURCE_OF]->(source)
                            OPTIONAL MATCH (g)-[span:AGR_OBSERVES]->(frame:AGRVideoFrame {{media_id:source.id}})<-[:AGR_SUPPORTED_BY]-({claim})
                            WHERE citation.field IN ['observation','review_observation'] AND span.start<=citation.start AND citation.end<=span.end
                            WITH citation, CASE WHEN citation.field='owner' THEN e.value
                                WHEN citation.field='candidate' THEN citation_value.text
                                WHEN citation.field='capture_date' THEN coalesce(g.original_capture_date,substring(o.local_time,0,10))
                                WHEN citation.field='title' AND g.kind='photo_title' THEN g.text
                                WHEN citation.field='video_title' AND g.kind='video_title' THEN g.text
                                WHEN citation.field IN ['description','nearby_description'] AND g.kind IN ['photo_description','video_description'] THEN g.text
                                WHEN citation.field='observation' AND g.kind='video_description' AND frame.offset_timescale>0 THEN g.text
                                WHEN citation.field='review_observation' AND g.kind=citation.field
                                    AND (source.kind='photo' OR frame.offset_timescale>0) THEN g.text END AS text
                            WHERE text IS NOT NULL AND citation.start>=0 AND citation.end>citation.start
                                AND citation.quote<>'' AND text CONTAINS citation.quote
                            WITH citation,text,reduce(p={{bytes:0,idx:0,start:null,end:null}}, ch IN split(text,'') |
                                {{bytes:p.bytes+CASE WHEN ch < '\\u0080' THEN 1 WHEN ch < '\\u0800' THEN 2
                                    WHEN ch =~ '[\\\\x{{10000}}-\\\\x{{10FFFF}}]' THEN 4 ELSE 3 END,
                                  idx:p.idx+1,start:CASE WHEN p.bytes=citation.start THEN p.idx ELSE p.start END,
                                  end:CASE WHEN p.bytes=citation.end THEN p.idx ELSE p.end END}}) AS offset
                            WITH citation,text,offset.start AS start,
                                CASE WHEN offset.bytes=citation.end THEN offset.idx ELSE offset.end END AS end
                            WHERE start IS NOT NULL AND end IS NOT NULL AND substring(text,start,end-start)=citation.quote
                            RETURN 1
                         }} }}"
    )
}

fn media_projection(media: &str) -> String {
    format!(
        "{{id:{media}.id, kind:{media}.kind, capture_ms:{media}.capture_ms,
        date:coalesce(left({media}.local_time,10), CASE WHEN {media}.capture_ms IS NOT NULL
            THEN toString(date(datetime({{epochMillis:{media}.capture_ms,timezone:$zone}}))) END),
        thumbnail:{media}.thumbnail, recipe:{media}.thumbnail_recipe, bytes:{media}.thumbnail_bytes,
        historical:coalesce({media}.historical,false),
        title:coalesce({media}.owner_title,head(COLLECT {{
            MATCH (g:AGRGeneratedText {{id:{media}.current_title_id}}) RETURN g.text }}))}}"
    )
}

/// Match a complete recorded event-location path, including the claim owner’s
/// own event membership. Cross-item joins require confirmed shared event identity.
fn path_pattern() -> &'static str {
    "MATCH (m)<-[:AGR_CLAIM_OF]-(member:AGRClaim)-[:AGR_CLAIM_VALUE]->(event:AGRClaimValue {kind:'event'})
     MATCH (event)<-[:AGR_CLAIM_SUBJECT]-(c:AGRClaim)-[:AGR_CLAIM_VALUE]->(v:AGRClaimValue {kind:'place'})
     MATCH (c)-[:AGR_CLAIM_OF]->(owner:AGRMedia)
     MATCH (owner)<-[:AGR_CLAIM_OF]-(support:AGRClaim)-[:AGR_CLAIM_VALUE]->(event)"
}

fn path_scope(confirmed: bool) -> String {
    let membership = claim_scope("member", "m");
    let location = claim_scope("c", "owner");
    let supporting = claim_scope("support", "owner");
    let authority = if confirmed {
        "AND NOT coalesce(c.provisional,false) AND NOT coalesce(member.provisional,false) AND NOT coalesce(support.provisional,false)"
    } else {
        ""
    };
    format!("member.predicate='taken_during' AND support.predicate='taken_during' AND c.predicate='took_place_at'
        AND {membership} AND {location} AND {supporting} {authority}
        AND (m=owner OR (NOT coalesce(member.provisional,false) AND NOT coalesce(support.provisional,false)))")
}

/// Match a place or maker link with the item's own finding of what it is about.
/// A photo that shares only the thing has a link of its own.
fn link_match(confirmed: bool) -> String {
    let (link, shown) = (claim_scope("c", "m"), claim_scope("member", "m"));
    let authority = if confirmed {
        "AND NOT coalesce(c.provisional,false) AND NOT coalesce(member.provisional,false)"
    } else {
        ""
    };
    format!(
        "MATCH (m)<-[:AGR_CLAIM_OF]-(c:AGRClaim)-[:AGR_CLAIM_VALUE]->(v:AGRClaimValue)
         MATCH (c)-[:AGR_CLAIM_SUBJECT]->(subject:AGRClaimValue)<-[:AGR_CLAIM_VALUE]-(member:AGRClaim)
         WHERE {link} AND {shown} {authority} AND EXISTS {{ (member)-[:AGR_CLAIM_OF]->(m) }}
           AND [c.predicate,member.predicate,subject.kind] IN $about"
    )
}

/// Each link predicate with the findings that it can be about.
fn about() -> Value {
    let pairs = ["located_in", "made_by"].into_iter().flat_map(|link| {
        let subjects = agr_domain::corrections::subjects(link).iter();
        subjects.map(move |(predicate, kind)| [link, predicate, kind])
    });
    json!(pairs.collect::<Vec<_>>())
}

fn claim_match(confirmed: bool, path: bool) -> String {
    let value = "v.kind=f.kind AND normalize(toLower(coalesce(v.owner_name,v.text)))=normalize(toLower(f.value))";
    if path {
        return format!(
            "EXISTS {{ {} WHERE {} AND {value} }}",
            path_pattern(),
            path_scope(confirmed)
        );
    }
    let scoped = claim_scope("c", "m");
    let linked = link_match(confirmed);
    // A page often names the country too, as in "Paris, France".
    let within = "c.predicate='located_in' AND v.kind=f.kind AND normalize(toLower(coalesce(v.owner_name,v.text))) STARTS WITH normalize(toLower(f.value))+','";
    let authority = if confirmed {
        "AND NOT coalesce(c.provisional,false)"
    } else {
        ""
    };
    format!(
        "EXISTS {{ {linked} AND c.predicate=f.predicate AND ({value} OR {within}) }} OR EXISTS {{
        MATCH (m)<-[:AGR_CLAIM_OF]-(c:AGRClaim)-[:AGR_CLAIM_VALUE]->(v:AGRClaimValue)
        WHERE {scoped} {authority} AND c.predicate=f.predicate AND {value}
        AND NOT EXISTS {{ MATCH (c)-[:AGR_CLAIM_SUBJECT]->() }}
    }}"
    )
}

fn all_claims(plan: &Plan, confirmed: bool) -> String {
    let mut conditions = Vec::new();
    for (parameter, path) in [("direct_claims", false), ("path_claims", true)] {
        if plan
            .claims
            .iter()
            .any(|f| (f.predicate == "took_place_at") == path)
        {
            conditions.push(format!(
                "ALL(f IN ${parameter} WHERE ({}))",
                claim_match(confirmed, path)
            ));
        }
    }
    if conditions.is_empty() {
        "true".into()
    } else {
        conditions.join(" AND ")
    }
}

fn base(plan: &Plan) -> String {
    let scope = held("m");
    let media = media_projection("m");
    let matches = all_claims(plan, false);
    let confirmed = all_claims(plan, true);
    format!("MATCH (m:AGRMedia)
        WHERE {scope} AND m.kind IN ['photo','video']
          AND ($anchor IS NULL OR m.id = $anchor)
          AND ($kind IS NULL OR m.kind = $kind)
        WITH m, {media} AS media, {{ {TITLE}, {DESCRIPTION} }} AS saved, {PLACE} AS place
        WHERE ($from IS NULL OR media.date >= $from)
          AND ($until IS NULL OR media.date < $until)
          AND ($place IS NULL OR normalize(toLower(place)) = normalize(toLower($place)))
          AND ({matches})
          AND ($text IS NULL OR CASE $field
            WHEN 'title' THEN normalize(toLower(coalesce(saved.title,''))) CONTAINS normalize(toLower($text))
            WHEN 'description' THEN normalize(toLower(coalesce(saved.description,''))) CONTAINS normalize(toLower($text))
            ELSE (CASE WHEN $field = 'any_text' THEN
                normalize(toLower(coalesce(saved.title,''))) CONTAINS normalize(toLower($text)) OR
                normalize(toLower(coalesce(saved.description,''))) CONTAINS normalize(toLower($text)) ELSE false END)
                OR EXISTS {{
                MATCH (m)<-[:AGR_SOURCE_OF]-(s:AGRSource)<-[:AGR_OBSERVED_IN]-(o:AGRObservation {{origin:'sidecar'}})
                WHERE ($account IS NULL OR s.account_id=$account)
                AND EXISTS {{ MATCH (m)<-[:AGR_COPY_OF]-(copy:AGRCopy) WHERE copy.account_id=s.account_id }}
                AND normalize(toLower(coalesce(o.caption,''))) CONTAINS normalize(toLower($text))
            }} END)
        WITH m, media, NOT ({confirmed}) AS tentative")
}

fn params(plan: &Plan, scope: &Scope) -> Value {
    json!({
        "account":scope.account, "anchor":if plan.use_anchor {scope.anchor.as_deref()} else {None},
        "zone":scope.zone, "kind":plan.media_kind, "from":plan.from_date, "until":plan.until_date,
        "place":plan.place,
        "direct_claims":plan.claims.iter().filter(|f|f.predicate!="took_place_at").collect::<Vec<_>>(),
        "path_claims":plan.claims.iter().filter(|f|f.predicate=="took_place_at").collect::<Vec<_>>(),
        "about":about(),
        "field":plan.text.as_ref().map(|text| &text.field),
        "text":plan.text.as_ref().map(|text| &text.term),
    })
}

impl Browse {
    pub fn ask_anchor(&self, scope: &Scope) -> Result<bool, Failure> {
        let Some(anchor) = scope.anchor.as_deref() else {
            return Ok(false);
        };
        let rows = self.query(
            &format!(
                "MATCH (m:AGRMedia {{id:$anchor}}) WHERE {} RETURN m.id AS result",
                held("m")
            ),
            json!({"anchor":anchor,"account":scope.account}),
        )?;
        Ok(!rows.is_empty())
    }

    pub fn ask_page(
        &self,
        plan: &Plan,
        scope: &Scope,
        after: Option<&str>,
    ) -> Result<Observed<Evidence>, Failure> {
        if self.historical != scope.historical {
            return Err(Failure::Protocol);
        }
        self.consistent(|db| db.read_ask(plan, scope, after))
    }

    fn read_ask(
        &self,
        plan: &Plan,
        scope: &Scope,
        after: Option<&str>,
    ) -> Result<Evidence, Failure> {
        let revision = self.revision()?;
        let base = base(plan);
        let mut args = params(plan, scope);
        let counts = self.query(
            &format!(
                "{base}
             RETURN {{total:count(m), tentative:count(CASE WHEN tentative THEN 1 END),
                undated:count(CASE WHEN m.capture_ms IS NULL THEN 1 END),
                first:min(m.capture_ms), last:max(m.capture_ms)}} AS result"
            ),
            args.clone(),
        )?;
        let count = counts
            .first()
            .and_then(|r| r.first())
            .ok_or(Failure::Protocol)?;
        let missing = self.query(
            &format!("MATCH (m:AGRMedia) WHERE {} AND ($kind IS NULL OR m.kind=$kind)
             RETURN {{missing_description:count(CASE WHEN m.current_description_id IS NULL AND m.owner_description IS NULL THEN 1 END),
                 waiting_analysis:count(CASE WHEN m.current_description_id IS NULL OR
                    m.analyzed_description_id IS NULL OR m.current_description_id<>m.analyzed_description_id THEN 1 END)}} AS result", held("m")),
            args.clone(),
        )?;
        let missing = missing
            .first()
            .and_then(|r| r.first())
            .ok_or(Failure::Protocol)?;
        let excluded_undated = if plan.from_date.is_some() || plan.until_date.is_some() {
            let mut undated_args = args.clone();
            undated_args["from"] = Value::Null;
            undated_args["until"] = Value::Null;
            self.query(
                &format!("{base} WHERE media.date IS NULL RETURN count(m) AS result"),
                undated_args,
            )?
            .first()
            .and_then(|row| row.first())
            .and_then(Value::as_u64)
            .ok_or(Failure::Protocol)?
        } else {
            0
        };
        let coverage = Coverage {
            total: count["total"].as_u64().ok_or(Failure::Protocol)?,
            excluded_undated,
            tentative: count["tentative"].as_u64().ok_or(Failure::Protocol)?,
            undated: count["undated"].as_u64().ok_or(Failure::Protocol)?,
            missing_description: missing["missing_description"]
                .as_u64()
                .ok_or(Failure::Protocol)?,
            waiting_analysis: missing["waiting_analysis"]
                .as_u64()
                .ok_or(Failure::Protocol)?,
        };
        // Resolving an event by name must consider the complete scoped match
        // set. A second occurrence can lie beyond the first evidence page.
        let ambiguous_event = if plan.operation == Operation::Describe
            && !plan.use_anchor
            && matches!(
                plan.answer_predicate.as_deref(),
                Some("taken_during" | "took_place_at")
            ) {
            let scoped = claim_scope("member", "m");
            !self.query(&format!("{base}
                MATCH (m)<-[:AGR_CLAIM_OF]-(member:AGRClaim {{predicate:'taken_during'}})-[:AGR_CLAIM_VALUE]->(event:AGRClaimValue {{kind:'event'}})
                WHERE {scoped}
                WITH normalize(toLower(coalesce(event.owner_name,event.text))) AS label,count(DISTINCT event.key) AS occurrences
                WHERE occurrences>1 RETURN true AS result LIMIT 1"), args.clone())?.is_empty()
        } else {
            false
        };
        let extremum = match plan.operation {
            Operation::Earliest => count["first"].clone(),
            Operation::Latest => count["last"].clone(),
            _ => Value::Null,
        };
        args["extremum"] = extremum;
        args["after"] = json!(after);
        args["limit"] = json!(ask::PAGE_SIZE + 1);
        let rows = self.query(
            &format!(
                "{base} WHERE ($extremum IS NULL OR m.capture_ms=$extremum)
             AND ($after IS NULL OR m.id > $after)
             RETURN media AS result ORDER BY media.id LIMIT $limit"
            ),
            args,
        )?;
        let rows: Vec<Media> = rows
            .iter()
            .map(|r| ask::decode(&r[0]).map_err(|_| Failure::Protocol))
            .collect::<Result<_, _>>()?;
        let more = rows.len() > ask::PAGE_SIZE;
        let rows: Vec<_> = rows.into_iter().take(ask::PAGE_SIZE).collect();
        let facts = if plan.operation == Operation::Describe {
            self.ask_facts(&rows, scope, plan.answer_predicate.as_deref())?
        } else if plan.claims.is_empty() {
            Vec::new()
        } else {
            // Exact results supply matching media and the scoped query. Fetch
            // a bounded set of evidence for membership when a graph filter exists.
            // A link comes first, because the answer names what it is about.
            let link = plan.claims.iter().find(|f| ask::is_link(&f.predicate));
            self.ask_facts(
                &rows,
                scope,
                link.or(plan.claims.first()).map(|f| f.predicate.as_str()),
            )?
        };
        Ok(Evidence {
            revision,
            coverage,
            rows,
            facts,
            more,
            incomplete: false,
            ambiguous_event,
        })
    }

    /// Read direct facts and complete same-item event paths. Each path includes
    /// a separate membership record, even when only its place was requested.
    pub fn ask_facts(
        &self,
        media: &[Media],
        scope: &Scope,
        predicate: Option<&str>,
    ) -> Result<Vec<Fact>, Failure> {
        let scoped = claim_scope("c", "m");
        let args = json!({"media":media.iter().map(|m| &m.id).collect::<Vec<_>>(),
            "account":scope.account,"predicate":predicate,"limit":ask::MAX_FACTS,"about":about(),
            "types":agr_domain::evidence::PREDICATES});
        let mut facts: Vec<Fact> = Vec::new();
        if predicate.is_none_or(|p| p == "took_place_at") {
            let path = path_pattern();
            let path_scope = path_scope(false);
            let conflict_scope = claim_scope("alternative", "alternative_owner");
            let alternative_member = claim_scope("alternative_member", "alternative_owner");
            let rows=self.query(&format!("MATCH (m:AGRMedia) WHERE m.id IN $media
                {path} WHERE {path_scope}
                WITH m,member,event,c,v,owner,support ORDER BY m.id,member.id,c.id,support.id
                WITH c,m,head(collect({{member:member.id,event:event.key,owner:owner.id,
                    supporting:CASE WHEN support.id<>member.id THEN support.id END,
                    tentative:coalesce(member.provisional,false) OR coalesce(support.provisional,false)}})) AS link,v,event
                RETURN {{id:c.id,owner:link.owner,
                    subject_media:m.id,predicate:c.predicate,subject:link.event,entity:v.key,
                    value:coalesce(v.owner_name,v.text),origin:c.origin,
                    provisional:coalesce(c.provisional,false) OR link.tentative,
                    required:link.member,supporting_membership:link.supporting,citations:[],
                    conflicting:COUNT {{
                        MATCH (event)<-[:AGR_CLAIM_SUBJECT]-(alternative:AGRClaim)-[:AGR_CLAIM_VALUE]->(other:AGRClaimValue)
                        MATCH (alternative)-[:AGR_CLAIM_OF]->(alternative_owner:AGRMedia)
                        MATCH (alternative_owner)<-[:AGR_CLAIM_OF]-(alternative_member:AGRClaim)-[:AGR_CLAIM_VALUE]->(event)
                        WHERE alternative.predicate='took_place_at' AND alternative_member.predicate='taken_during'
                        AND {conflict_scope} AND {alternative_member}
                        RETURN DISTINCT normalize(toLower(coalesce(other.owner_name,other.text)))
                    }}>1}} AS result
                ORDER BY m.id,c.id LIMIT $limit"),args.clone())?;
            for row in rows {
                facts.push(ask::decode(&row[0]).map_err(|_| Failure::Protocol)?);
            }
        }
        if predicate.is_none_or(ask::is_link) {
            let linked = link_match(false);
            let rows = self.query(
                &format!("MATCH (m:AGRMedia) WHERE m.id IN $media
                 {linked} AND ($predicate IS NULL OR c.predicate=$predicate)
                 WITH m,c,v,subject,member ORDER BY m.id,c.id,member.id
                 WITH m,c,v,subject,head(collect(member)) AS member
                 RETURN {{id:c.id,owner:m.id,subject_media:m.id,predicate:c.predicate,subject:subject.key,
                    entity:v.key,value:coalesce(v.owner_name,v.text),origin:c.origin,
                    provisional:coalesce(c.provisional,false) OR coalesce(member.provisional,false),
                    required:member.id,citations:[],web:[page IN COLLECT {{ {cited} }} WHERE NOT page.note]}} AS result
                 ORDER BY m.id,c.id LIMIT $limit", cited = crate::web::CITED),
                args.clone(),
            )?;
            for row in rows {
                facts.push(ask::decode(&row[0]).map_err(|_| Failure::Protocol)?);
            }
        }
        let rows = self.query(
            &format!("MATCH (m:AGRMedia)<-[:AGR_CLAIM_OF]-(c:AGRClaim)-[:AGR_CLAIM_VALUE]->(v:AGRClaimValue)
             WHERE m.id IN $media AND {scoped}
               AND [c.predicate,v.kind] IN $types
               AND NOT EXISTS {{ MATCH (c)-[:AGR_CLAIM_SUBJECT]->() }}
               AND ($predicate IS NULL OR c.predicate=$predicate OR
                  ($predicate='took_place_at' AND c.predicate='taken_during'))
             RETURN {{id:c.id, owner:m.id, predicate:c.predicate, subject:null,
                 entity:v.key,value:coalesce(v.owner_name,v.text),origin:c.origin,
                 provisional:coalesce(c.provisional,false),required:null,citations:[]}} AS result
             ORDER BY CASE WHEN c.predicate=$predicate THEN 0 ELSE 1 END, m.id,c.id LIMIT $limit"),
            args,
        )?;
        for row in rows {
            if facts.len() < ask::MAX_FACTS {
                facts.push(ask::decode(&row[0]).map_err(|_| Failure::Protocol)?);
            }
        }
        // Keep complete paths even if the membership was beyond the packet cap.
        let missing: Vec<_> = facts
            .iter()
            .flat_map(|f| f.required.iter().chain(f.supporting_membership.iter()))
            .filter(|id| !facts.iter().any(|f| &f.id == *id))
            .cloned()
            .collect();
        if !missing.is_empty() {
            let rows = self.query(
                &format!("MATCH (m:AGRMedia)<-[:AGR_CLAIM_OF]-(c:AGRClaim)-[:AGR_CLAIM_VALUE]->(v:AGRClaimValue)
                 WHERE c.id IN $ids AND {scoped}
                 RETURN {{id:c.id,owner:m.id,predicate:c.predicate,subject:null,entity:v.key,
                    value:coalesce(v.owner_name,v.text),origin:c.origin,provisional:coalesce(c.provisional,false),
                    required:null,citations:[]}} AS result"),
                json!({"ids":missing,"account":scope.account}),
            )?;
            for row in rows {
                facts.push(ask::decode(&row[0]).map_err(|_| Failure::Protocol)?);
            }
        }
        for fact in &mut facts {
            fact.citations = self.ask_citations(&fact.id, scope)?;
        }
        facts.retain(|fact| !fact.citations.is_empty());
        // Saved text supplies a useful answer when Analyze has yet to run.
        if matches!(
            predicate,
            None | Some("title" | "description" | "caption" | "capture_place")
        ) && facts.len() < ask::MAX_FACTS
        {
            facts.extend(self.ask_saved_facts(
                media,
                scope,
                predicate.unwrap_or("description"),
                ask::MAX_FACTS - facts.len(),
            )?);
        }
        Ok(facts)
    }

    fn ask_citations(&self, claim: &str, scope: &Scope) -> Result<Vec<Citation>, Failure> {
        let scoped = claim_scope("c", "m");
        let media = media_projection("source");
        let rows = self.query(
            &format!("MATCH (c:AGRClaim {{id:$claim}})-[:AGR_CLAIM_OF]->(m:AGRMedia)
             WHERE {scoped}
             MATCH (c)-[cite:AGR_CITES]->(source:AGRMedia)
             OPTIONAL MATCH (g:AGRGeneratedText {{id:cite.version}})-[:AGR_TEXT_OF]->(source)
             OPTIONAL MATCH (e:AGROwnerEdit {{id:cite.version}})-[:AGR_EDIT_OF]->(source)
             OPTIONAL MATCH (candidate:AGRClaim {{id:cite.version}})-[:AGR_CLAIM_OF]->(source)
             OPTIONAL MATCH (candidate)-[:AGR_CLAIM_VALUE]->(v:AGRClaimValue)
             OPTIONAL MATCH (o:AGRObservation {{key:cite.version}})-[:AGR_OBSERVED_IN]->(:AGRSource)-[:AGR_SOURCE_OF]->(source)
             OPTIONAL MATCH (g)-[span:AGR_OBSERVES]->(frame:AGRVideoFrame {{media_id:source.id}})<-[:AGR_SUPPORTED_BY]-(c)
             WHERE cite.field IN ['observation','review_observation'] AND span.start<=cite.start AND cite.end<=span.end
             WITH source,cite,g,e,v,o,frame ORDER BY frame.key
             WITH source,cite,g,e,v,o,head(collect(frame)) AS frame
             RETURN {{media:{media},version:cite.version,field:cite.field,quote:cite.quote,start:cite.start,
                frame_key:frame.key,
                end:cite.end,frame_ms:CASE WHEN frame.offset_timescale>0 THEN toInteger(1000.0*frame.offset_value/frame.offset_timescale) END,
                source_text:CASE WHEN cite.field='owner' THEN e.value
                    WHEN cite.field='candidate' THEN v.text
                    WHEN cite.field='capture_date' THEN coalesce(g.original_capture_date,substring(o.local_time,0,10))
                    WHEN cite.field='title' AND g.kind='photo_title' THEN g.text
                    WHEN cite.field='video_title' AND g.kind='video_title' THEN g.text
                    WHEN cite.field IN ['description','nearby_description'] AND g.kind IN ['photo_description','video_description'] THEN g.text
                    WHEN cite.field='observation' AND g.kind='video_description' AND frame IS NOT NULL THEN g.text
                    WHEN cite.field='review_observation' AND g.kind=cite.field
                        AND (source.kind='photo' OR frame IS NOT NULL) THEN g.text END}} AS result
             ORDER BY cite.version,cite.start"),
            json!({"claim":claim,"account":scope.account,"zone":scope.zone}),
        )?;
        let mut citations = Vec::new();
        for row in rows {
            let value = &row[0];
            let cite: Citation = ask::decode(value).map_err(|_| Failure::Protocol)?;
            let Some(text) = value["source_text"].as_str() else {
                return Ok(vec![]);
            };
            let (Some(start), Some(end)) = (cite.start, cite.end) else {
                return Ok(vec![]);
            };
            if text.get(start as usize..end as usize) != Some(cite.quote.as_str()) {
                return Ok(vec![]);
            }
            if cite.field == "observation" && cite.frame_ms.is_none() {
                return Ok(vec![]);
            }
            citations.push(cite);
        }
        Ok(citations)
    }

    fn ask_saved_facts(
        &self,
        media: &[Media],
        scope: &Scope,
        field: &str,
        limit: usize,
    ) -> Result<Vec<Fact>, Failure> {
        let scope_match = held("m");
        let projection = media_projection("m");
        let source = match field {
            "caption" => "MATCH (m)<-[:AGR_SOURCE_OF]-(s:AGRSource)<-[:AGR_OBSERVED_IN]-(o:AGRObservation {origin:'sidecar'})
                WHERE ($account IS NULL OR s.account_id=$account)
                AND EXISTS { MATCH (m)<-[:AGR_COPY_OF]-(copy:AGRCopy) WHERE copy.account_id=s.account_id }
                WITH m,o.key AS version,o.caption AS text",
            "capture_place" => "WITH m,head(COLLECT {
                MATCH (e:AGROwnerEdit {kind:'place'})-[:AGR_EDIT_OF]->(m)
                WHERE e.value=m.owner_place RETURN e ORDER BY e.created_ms DESC,e.id DESC
                }) AS edit
                WITH m,coalesce(edit.id,m.capture_place_revision) AS version,
                    coalesce(edit.value,CASE WHEN m.capture_place_revision=m.place_input THEN m.capture_place END) AS text",
            _ => "OPTIONAL MATCH (g:AGRGeneratedText)-[:AGR_TEXT_OF]->(m)
                WHERE g.id=CASE $field WHEN 'title' THEN m.current_title_id ELSE m.current_description_id END
                WITH m,g,head(COLLECT { MATCH (e:AGROwnerEdit {kind:$field})-[:AGR_EDIT_OF]->(m)
                    WHERE e.value=CASE $field WHEN 'title' THEN m.owner_title ELSE m.owner_description END
                    RETURN e ORDER BY e.created_ms DESC,e.id DESC }) AS edit
                WITH m,coalesce(edit.id,g.id) AS version,coalesce(edit.value,g.text) AS text",
        };
        let rows = self.query(
            &format!("MATCH (m:AGRMedia) WHERE m.id IN $media AND {scope_match}
             {source}
             WHERE version IS NOT NULL AND text IS NOT NULL
             RETURN DISTINCT {{media:{projection},version:version,text:text}} AS result
             ORDER BY result.media.id,result.version LIMIT $limit"),
            json!({"media":media.iter().map(|m|&m.id).collect::<Vec<_>>(),"account":scope.account,"zone":scope.zone,"limit":limit,"field":field}),
        )?;
        let mut facts = Vec::new();
        for row in rows {
            let value = &row[0];
            let media: Media = ask::decode(&value["media"]).map_err(|_| Failure::Protocol)?;
            let version = value["version"]
                .as_str()
                .ok_or(Failure::Protocol)?
                .to_owned();
            let text = value["text"].as_str().ok_or(Failure::Protocol)?;
            let quote: String = text.chars().take(600).collect();
            facts.push(Fact {
                id: version.clone(),
                owner: media.id.clone(),
                predicate: field.into(),
                subject: None,
                entity: None,
                value: quote.clone(),
                origin: "saved_library_record".into(),
                provisional: false,
                required: None,
                subject_media: None,
                supporting_membership: None,
                conflicting: false,
                web: vec![],
                citations: vec![Citation {
                    media,
                    version,
                    field: field.into(),
                    start: Some(0),
                    end: Some(quote.len() as u64),
                    quote,
                    frame_ms: None,
                    frame_key: None,
                }],
            });
        }
        Ok(facts)
    }

    pub fn begin_question_attempt(&self, request: &str, stage: &str) -> Result<String, Failure> {
        let id = crate::new_id()?;
        let store = self.binding.store();
        let tx = store.lock(&self.binding.library_id)?;
        tx.run("CREATE (:AGRQuestionAttempt {id:$id,request:$request,stage:$stage,state:'dispatching',created_ms:$now})",
            json!({"id":id,"request":request,"stage":stage,"now":crate::jobs::now_ms()}))?;
        tx.commit()?;
        Ok(id)
    }

    pub fn settle_question_attempt(&self, id: &str, state: &str) -> Result<(), Failure> {
        let store = self.binding.store();
        let tx = store.lock(&self.binding.library_id)?;
        tx.run(
            "MATCH (a:AGRQuestionAttempt {id:$id,state:'dispatching'}) SET a.state=$state",
            json!({"id":id,"state":state}),
        )?;
        tx.commit()
    }

    pub fn reconcile_questions(&self) -> Result<(), Failure> {
        let store = self.binding.store();
        let tx = store.lock(&self.binding.library_id)?;
        tx.run(
            "MATCH (a:AGRQuestionAttempt {state:'dispatching'}) SET a.state='unknown'",
            json!({}),
        )?;
        tx.commit()
    }

    pub fn cached_answer(&self, key: &str, revision: u64) -> Result<Option<Answer>, Failure> {
        let rows = self.query(
            "MATCH (a:AGRAnswerCache {key:$key,revision:$revision}) RETURN a.answer AS result",
            json!({"key":key,"revision":revision}),
        )?;
        rows.first()
            .map(|row| {
                serde_json::from_str(row[0].as_str().ok_or(Failure::Protocol)?)
                    .map_err(|_| Failure::Protocol)
            })
            .transpose()
    }

    pub fn cache_answer(&self, key: &str, answer: &Answer) -> Result<(), Failure> {
        let serialized = serde_json::to_string(answer).map_err(|_| Failure::Protocol)?;
        if serialized.len() > 256 * 1024 {
            return Ok(());
        }
        let store = self.binding.store();
        let tx = store.lock(&self.binding.library_id)?;
        tx.run("MATCH (l:AGRLibrary {key:'library'}) WHERE l.revision=$revision
             MERGE (a:AGRAnswerCache {key:$key}) SET a.revision=$revision,a.answer=$answer,a.created_ms=$now",
            json!({"revision":answer.revision,"key":key,"answer":serialized,"now":crate::jobs::now_ms()}))?;
        tx.run(
            "MATCH (a:AGRAnswerCache) WITH a ORDER BY a.created_ms DESC,a.key SKIP 128 DELETE a",
            json!({}),
        )?;
        tx.commit()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import_fixture::FixtureLibrary;

    #[test]
    #[ignore = "requires a disposable Neo4j instance"]
    fn disposable_neo4j_queries_ask_with_scoped_evidence() {
        let fixture = FixtureLibrary::new();
        fixture.initialize();
        fixture.query("CREATE (a:AGRAccount {id:'a',key:'a',address:'a@example.invalid'}),
            (b:AGRAccount {id:'b',key:'b',address:'b@example.invalid'})
            WITH a,b UNWIND range(1,16) AS i
            CREATE (m:AGRMedia {id:'m'+toString(i),kind:'photo',capture_ms:i*1000,
                local_time:'2026-12-20T12:00:00',current_description_id:'d'+toString(i),analyzed_description_id:'d'+toString(i)})
            CREATE (:AGRCopy {key:m.id+':a',account_id:a.id,media_id:m.id})-[:AGR_COPY_OF]->(m)
            CREATE (g:AGRGeneratedText {id:m.current_description_id,kind:'photo_description',text:'kayak at Lake Blue'})-[:AGR_TEXT_OF]->(m)
            CREATE (v:AGRClaimValue {key:'v'+toString(i),kind:'thing',text:'kayak'})
            CREATE (c:AGRClaim {id:'c'+toString(i),predicate:'depicts',origin:'ai',effective:true,provisional:false})
            CREATE (c)-[:AGR_CLAIM_OF]->(m),(c)-[:AGR_CLAIM_VALUE]->(v),
                (c)-[:AGR_CITES {version:g.id,field:'description',start:0,end:5,quote:'kayak'}]->(m)");
        fixture.query("MATCH (m:AGRMedia {id:'m1'}),(a:AGRAccount {id:'a'}),(b:AGRAccount {id:'b'})
            CREATE (:AGRCopy {key:'m1:b',account_id:b.id,media_id:m.id})-[:AGR_COPY_OF]->(m)
            CREATE (n:AGRMedia {id:'other',kind:'photo',current_description_id:'other-text'})
            CREATE (:AGRCopy {key:'other:b',account_id:b.id,media_id:n.id})-[:AGR_COPY_OF]->(n)
            CREATE (:AGRGeneratedText {id:'other-text',text:'kayak',kind:'photo_description'})-[:AGR_TEXT_OF]->(n)
            WITH m,n MATCH (c:AGRClaim {id:'c1'})
            CREATE (c)-[:AGR_CITES {version:'other-text',field:'nearby_description',start:0,end:5,quote:'kayak'}]->(n)
            CREATE (event:AGRClaimValue {key:'event',kind:'event',text:'kayak outing'}),
                (place:AGRClaimValue {key:'place',kind:'place',text:'Lake Blue'}),
                (membership:AGRClaim {id:'member',effective:true,provisional:true,origin:'ai',predicate:'taken_during'}),
                (location:AGRClaim {id:'location',effective:true,provisional:true,origin:'ai',predicate:'took_place_at'})
            CREATE (membership)-[:AGR_CLAIM_OF]->(m),(membership)-[:AGR_CLAIM_VALUE]->(event),
                (membership)-[:AGR_CITES {version:'d1',field:'description',start:0,end:5,quote:'kayak'}]->(m),
                (location)-[:AGR_CLAIM_OF]->(m),(location)-[:AGR_CLAIM_SUBJECT]->(event),
                (location)-[:AGR_CLAIM_VALUE]->(place),
                (location)-[:AGR_CITES {version:'d1',field:'description',start:9,end:18,quote:'Lake Blue'}]->(m)");
        let db = fixture
            .connection("app")
            .open_for_browse(&fixture.open("app").unwrap().library_id, 1)
            .unwrap();
        let scope = Scope {
            account: Some("a".into()),
            anchor: None,
            zone: "UTC".into(),
            reference_date: "2026-12-20".into(),
            historical: false,
        };
        let plan=Plan::parse(r#"{"operation":"count","claims":[{"predicate":"depicts","kind":"thing","value":"kayak"}]}"#).unwrap();
        let first = db.ask_page(&plan, &scope, None).unwrap().value;
        assert_eq!(first.coverage.total, 15);
        assert_eq!(first.rows.len(), 12);
        assert!(first.more);
        assert!(!first.rows.iter().any(|m| m.id == "m1"));
        let tail = db
            .ask_page(&plan, &scope, Some(&first.rows.last().unwrap().id))
            .unwrap()
            .value;
        assert_eq!(tail.rows.len(), 3);
        let all = Scope {
            account: None,
            ..scope.clone()
        };
        assert_eq!(
            db.ask_page(&plan, &all, None).unwrap().value.coverage.total,
            16
        );
        // Placements change neither what Ask finds nor what it cites.
        let before = format!("{first:?}{tail:?}");
        fixture.query("CREATE (:AGRConceptLabel {label:'kayak', concept:'boat', origin:'ai'})");
        fixture.label_values();
        let first = db.ask_page(&plan, &scope, None).unwrap().value;
        let after = &first.rows.last().unwrap().id;
        let tail = db.ask_page(&plan, &scope, Some(after)).unwrap().value;
        assert_eq!(format!("{first:?}{tail:?}"), before);
        let boats = Plan::parse(r#"{"operation":"count","claims":[{"predicate":"depicts","kind":"thing","value":"boat"}]}"#).unwrap();
        assert_eq!(
            db.ask_page(&boats, &scope, None)
                .unwrap()
                .value
                .coverage
                .total,
            0
        );
        let mut latest = plan.clone();
        latest.operation = Operation::Latest;
        let most_recent = db.ask_page(&latest, &scope, None).unwrap().value;
        assert_eq!(most_recent.rows.len(), 1);
        assert_eq!(most_recent.rows[0].id, "m16");
        assert_eq!(most_recent.coverage.total, 15);

        fixture.query("MATCH (m:AGRMedia {id:'m1'})
            CREATE (m)<-[:AGR_SOURCE_OF]-(s:AGRSource {key:'private-caption', account_id:'b'})
                <-[:AGR_OBSERVED_IN]-(:AGRObservation {key:'caption',origin:'sidecar',caption:'private regatta'})");
        let caption =
            Plan::parse(r#"{"operation":"count","text":{"field":"caption","term":"regatta"}}"#)
                .unwrap();
        assert_eq!(
            db.ask_page(&caption, &scope, None)
                .unwrap()
                .value
                .coverage
                .total,
            0
        );
        assert_eq!(
            db.ask_page(&caption, &all, None)
                .unwrap()
                .value
                .coverage
                .total,
            1
        );
        let anchor = Scope {
            anchor: Some("m1".into()),
            ..scope.clone()
        };
        let question = Plan::parse(
            r#"{"operation":"describe","use_anchor":true,"answer_predicate":"took_place_at"}"#,
        )
        .unwrap();
        let evidence = db.ask_page(&question, &anchor, None).unwrap().value;
        let place = evidence
            .facts
            .iter()
            .position(|f| f.predicate == "took_place_at")
            .unwrap();
        let block = ask::block(&evidence.facts, place, Some("took_place_at")).unwrap();
        assert!(block.text.contains("Tentative"));
        assert_eq!(block.citations.len(), 2);
        let mut broken = evidence.facts.clone();
        broken.retain(|fact| fact.predicate != "taken_during");
        assert!(ask::block(&broken, 0, Some("took_place_at")).is_none());

        fixture.query("MATCH (n:AGRMedia {id:'other'}),(c:AGRClaim {id:'location'}),
                (membership:AGRClaim {id:'member'}),
                (m:AGRMedia {id:'m2'}),(event:AGRClaimValue {key:'event'})
            SET membership.provisional=false,c.provisional=false
            CREATE (c)-[:AGR_CITES {version:'other-text',field:'nearby_description',start:0,end:5,quote:'kayak'}]->(n)
            CREATE (new:AGRClaim {id:'member2',effective:true,provisional:false,origin:'owner',predicate:'taken_during'})
            CREATE (new)-[:AGR_CLAIM_OF]->(m),(new)-[:AGR_CLAIM_VALUE]->(event),
                (new)-[:AGR_CITES {version:'d2',field:'description',start:0,end:5,quote:'kayak'}]->(m)");
        let joined = Plan::parse(
            r#"{"operation":"count","claims":[{"predicate":"took_place_at","kind":"place","value":"Lake Blue"}]}"#,
        ).unwrap();
        assert_eq!(
            db.ask_page(&joined, &scope, None)
                .unwrap()
                .value
                .coverage
                .total,
            0
        );
        let shared = db.ask_page(&joined, &all, None).unwrap().value;
        assert_eq!(shared.coverage.total, 2);
        let cross_item = shared
            .facts
            .iter()
            .position(|fact| fact.subject_media.as_deref() == Some("m2"))
            .unwrap();
        assert!(
            ask::block(&shared.facts, cross_item, Some("took_place_at"))
                .unwrap()
                .citations
                .len()
                >= 3
        );

        fixture.query("CREATE (m:AGRMedia {id:'v',kind:'video',current_description_id:'video-text'})
            CREATE (:AGRCopy {key:'v:a',account_id:'a',media_id:m.id})-[:AGR_COPY_OF]->(m),
                (g:AGRGeneratedText {id:'video-text',kind:'video_description',text:'waves at dusk'})-[:AGR_TEXT_OF]->(m),
                (f:AGRVideoFrame {key:'frame',media_id:m.id,offset_value:7,offset_timescale:2}),
                (c:AGRClaim {id:'video-claim',effective:true,origin:'ai',predicate:'depicts'}),
                (v:AGRClaimValue {key:'waves',kind:'thing',text:'waves'})
            CREATE (g)-[:AGR_OBSERVES {start:0,end:13}]->(f),(c)-[:AGR_SUPPORTED_BY]->(f),
                (c)-[:AGR_CLAIM_OF]->(m),(c)-[:AGR_CLAIM_VALUE]->(v),
                (c)-[:AGR_CITES {version:g.id,field:'observation',start:0,end:5,quote:'waves'}]->(m)");
        let video = Scope {
            anchor: Some("v".into()),
            ..scope.clone()
        };
        let describe = Plan::parse(
            r#"{"operation":"describe","use_anchor":true,"answer_predicate":"depicts"}"#,
        )
        .unwrap();
        let video = db.ask_page(&describe, &video, None).unwrap().value;
        let cite = &video.facts[0].citations[0];
        assert_eq!(cite.version, "video-text");
        assert_eq!(cite.frame_key.as_deref(), Some("frame"));
        assert_eq!(cite.frame_ms, Some(3500));

        // A review cites what it saw: a frame of a video, or the photo itself.
        fixture.query("MATCH (m:AGRMedia {id:'v'}), (f:AGRVideoFrame {key:'frame'}), (p:AGRMedia {id:'m1'})
            CREATE (g:AGRGeneratedText {id:'video-seen',kind:'review_observation',text:'a heron wades'})-[:AGR_TEXT_OF]->(m),
                (g)-[:AGR_OBSERVES {field:'review_observation',start:0,end:13}]->(f),
                (c:AGRClaim {id:'video-fix',effective:true,origin:'review',predicate:'depicts'})-[:AGR_CLAIM_OF]->(m),
                (c)-[:AGR_SUPPORTED_BY]->(f),
                (c)-[:AGR_CLAIM_VALUE]->(:AGRClaimValue {key:'heron',kind:'thing',text:'heron'}),
                (c)-[:AGR_CITES {version:g.id,field:'review_observation',start:2,end:7,quote:'heron'}]->(m),
                (seen:AGRGeneratedText {id:'photo-seen',kind:'review_observation',text:'a stork stands'})-[:AGR_TEXT_OF]->(p),
                (d:AGRClaim {id:'photo-fix',effective:true,origin:'review',predicate:'depicts'})-[:AGR_CLAIM_OF]->(p),
                (d)-[:AGR_CLAIM_VALUE]->(:AGRClaimValue {key:'stork',kind:'thing',text:'stork'}),
                (d)-[:AGR_CITES {version:seen.id,field:'review_observation',start:2,end:7,quote:'stork'}]->(p)");
        for (value, version, frame) in [
            ("heron", "video-seen", Some(3500)),
            ("stork", "photo-seen", None),
        ] {
            let mut fixed = plan.clone();
            fixed.claims[0].value = value.into();
            let page = db.ask_page(&fixed, &scope, None).unwrap().value;
            assert_eq!(page.coverage.total, 1, "{value}");
            let cite = page
                .facts
                .iter()
                .flat_map(|fact| &fact.citations)
                .find(|cite| cite.version == version)
                .unwrap();
            assert_eq!((cite.quote.as_str(), cite.frame_ms), (value, frame));
        }
        fixture.query("MATCH (c:AGRClaim {origin:'review'}) DETACH DELETE c");

        fixture.query("MATCH (m:AGRMedia {id:'m3'})<-[:AGR_CLAIM_OF]-(prior:AGRClaim {id:'c3'}),
                (rejected:AGRClaim {id:'c4'})
            SET prior.effective=false, rejected.rejected=true
            CREATE (edit:AGROwnerEdit {id:'edit', media_id:m.id, value:'canoe'})-[:AGR_EDIT_OF]->(m),
                (fixed:AGRClaim {id:'fixed',predicate:'depicts',origin:'owner',effective:true})-[:AGR_CLAIM_OF]->(m),
                (value:AGRClaimValue {key:'canoe',kind:'thing',text:'canoe'}),
                (fixed)-[:AGR_CLAIM_VALUE]->(value),(prior)-[:AGR_COMPETES_WITH]->(fixed),
                (fixed)-[:AGR_CITES {version:edit.id,field:'owner',start:0,end:5,quote:'canoe'}]->(m)
            CREATE (undated:AGRMedia {id:'undated',kind:'photo',current_description_id:'empty-topics',analyzed_description_id:'empty-topics'}),
                (:AGRCopy {key:'undated:a',account_id:'a',media_id:undated.id})-[:AGR_COPY_OF]->(undated)");
        let mut corrected = plan.clone();
        corrected.claims[0].value = "canoe".into();
        assert_eq!(
            db.ask_page(&corrected, &scope, None)
                .unwrap()
                .value
                .coverage
                .total,
            1
        );
        assert_eq!(
            db.ask_page(&plan, &scope, None)
                .unwrap()
                .value
                .coverage
                .total,
            13
        );
        let photo_count = Plan::parse(r#"{"operation":"count","media_kind":"photo"}"#).unwrap();
        let photos = db.ask_page(&photo_count, &scope, None).unwrap().value;
        assert_eq!(photos.coverage.total, 17);
        assert_eq!(photos.coverage.undated, 1);
        assert_eq!(photos.coverage.waiting_analysis, 0);

        // Eligibility must be checked over the entire match set, not just the
        // projected page. UTF-8 evidence spans are byte offsets.
        fixture.query(
            "MATCH (g:AGRGeneratedText {id:'d5'}),(c:AGRClaim {id:'c5'})-[cite:AGR_CITES]->()
            SET g.text='🌊 café kayak',cite.start=11,cite.end=16,cite.quote='kayak'
            WITH c MATCH (:AGRClaim {id:'c6'})-[broken:AGR_CITES]->()
            SET broken.start=1,broken.end=6
            WITH c MATCH (:AGRClaim {id:'c7'})-[missing:AGR_CITES]->()
            SET missing.version='missing-version'",
        );
        let verified = db.ask_page(&plan, &scope, None).unwrap().value;
        assert_eq!(verified.coverage.total, 11);
        assert!(verified.rows.iter().any(|m| m.id == "m5"));
        assert!(!verified.rows.iter().any(|m| m.id == "m6" || m.id == "m7"));
        assert!(verified.facts.iter().any(|f| f.id == "c5"));

        fixture.query("MATCH (m:AGRMedia {id:'undated'})
            CREATE (g:AGRGeneratedText {id:'empty-topics',kind:'photo_description',text:'kayak outing'})-[:AGR_TEXT_OF]->(m),
                (event:AGRClaimValue {key:'different-event',kind:'event',text:'kayak outing'}),
                (member:AGRClaim {id:'different-member',effective:true,provisional:true,origin:'ai',predicate:'taken_during'})
            CREATE (member)-[:AGR_CLAIM_OF]->(m),(member)-[:AGR_CLAIM_VALUE]->(event),
                (member)-[:AGR_CITES {version:g.id,field:'description',start:0,end:5,quote:'kayak'}]->(m)");
        let named_event = Plan::parse(r#"{"operation":"describe","answer_predicate":"took_place_at","text":{"field":"description","term":"kayak"}}"#).unwrap();
        let event_matches = db.ask_page(&named_event, &scope, None).unwrap().value;
        assert!(event_matches.more);
        assert!(!event_matches.rows.iter().any(|media| media.id == "undated"));
        assert!(event_matches.ambiguous_event);

        // Both equal capture instants must be eligible for the latest page;
        // the existing historical reader default excludes older records.
        fixture.query("MATCH (m:AGRMedia {id:'m15'}),(n:AGRMedia {id:'m16'}),(old:AGRMedia {id:'m14'}) SET m.capture_ms=n.capture_ms,old.historical=true");
        let tied = db.ask_page(&latest, &scope, None).unwrap().value;
        assert_eq!(
            tied.rows
                .iter()
                .map(|media| media.id.as_str())
                .collect::<Vec<_>>(),
            vec!["m15", "m16"]
        );
        assert_eq!(tied.coverage.total, 10);
        // Account a moved an identical file to b, so only a's scope loses it.
        fixture.query("MATCH (m:AGRMedia {id:'m13'}) CREATE (:AGRCopy {key:'m13:b',account_id:'b',media_id:m.id})-[:AGR_COPY_OF]->(m)");
        let everywhere = db.ask_page(&latest, &all, None).unwrap().value.coverage;
        fixture.query("MATCH (c:AGRCopy {key:'m13:a'}) SET c.historical=true");
        let total = |db: &Browse, scope: &Scope| {
            db.ask_page(&latest, scope, None)
                .unwrap()
                .value
                .coverage
                .total
        };
        assert_eq!(total(&db, &scope), 9);
        assert_eq!(total(&db, &all), everywhere.total);
        let shown_scope = Scope {
            historical: true,
            ..scope.clone()
        };
        assert_eq!(
            db.ask_page(&latest, &shown_scope, None).err(),
            Some(Failure::Protocol)
        );
        let mut shown = fixture.browse(1);
        shown.historical = true;
        assert_eq!(total(&shown, &shown_scope), 11);
        fixture.query("MATCH (c:AGRCopy) REMOVE c.historical");

        let attempt = db.begin_question_attempt("request", "plan").unwrap();
        db.settle_question_attempt(&attempt, "answered").unwrap();
        assert_eq!(db.revision(), Ok(0));
        assert_eq!(
            fixture.query("MATCH (a:AGRQuestionAttempt) RETURN a.state"),
            vec![vec![json!("answered")]]
        );
        let answer = Answer {
            revision: 0,
            evidence,
            status: "complete".into(),
            ..Answer::default()
        };
        db.cache_answer("key", &answer).unwrap();
        assert_eq!(db.cached_answer("key", 0).unwrap(), Some(answer.clone()));
        let writable = fixture.open("app").unwrap();
        let store = writable.store();
        let tx = store.lock(&writable.library_id).unwrap();
        crate::writes::advance_visible(&tx).unwrap();
        tx.commit().unwrap();
        assert!(db.cached_answer("key", 0).unwrap().is_none());
        db.cache_answer("stale-insert", &answer).unwrap();
        assert!(db.cached_answer("stale-insert", 0).unwrap().is_none());
    }

    #[test]
    #[ignore = "requires a disposable Neo4j instance"]
    fn disposable_neo4j_asks_about_shown_places() {
        let fixture = FixtureLibrary::new();
        fixture.initialize();
        // `poster` shows a museum that is in Paris. `trip` was taken there.
        // `other` shows the same museum, but its link was replaced.
        fixture.query(
            "CREATE (:AGRAccount {id:'a',key:'a',address:'a@example.invalid'}),
                (orsay:AGRClaimValue {key:'orsay',kind:'thing',text:'Musée d’Orsay',shared:true})
             WITH orsay UNWIND ['poster','trip','other'] AS id
             CREATE (m:AGRMedia {id:id,kind:'photo',current_description_id:id+'-text',analyzed_description_id:id+'-text'}),
                (:AGRCopy {key:id+':a',account_id:'a',media_id:id})-[:AGR_COPY_OF]->(m),
                (:AGRGeneratedText {id:id+'-text',kind:'photo_description',text:'Musée d’Orsay'})-[:AGR_TEXT_OF]->(m)
             WITH orsay,m WHERE m.id <> 'trip'
             CREATE (c:AGRClaim {id:m.id+'-thing',media_id:m.id,predicate:'depicts',origin:'ai',effective:true})-[:AGR_CLAIM_OF]->(m),
                (c)-[:AGR_CLAIM_VALUE]->(orsay),
                (c)-[:AGR_CITES {version:m.id+'-text',field:'description',start:0,end:16,quote:'Musée d’Orsay'}]->(m)",
        );
        fixture.query("MATCH (m:AGRMedia {id:'trip'}) SET m.owner_place='Paris'");
        fixture.query(
            "MATCH (orsay:AGRClaimValue {key:'orsay'})
             UNWIND [['poster','located_in','place','Paris',true],['poster','made_by','thing','Gae Aulenti',true],
                     ['other','located_in','place','Paris',false]] AS row
             MATCH (m:AGRMedia {id:row[0]})
             CREATE (c:AGRClaim {id:row[0]+'-'+row[1],media_id:m.id,predicate:row[1],origin:'ai',effective:row[4],provisional:true})
                    -[:AGR_CLAIM_OF]->(m),
                (c)-[:AGR_CLAIM_VALUE]->(:AGRClaimValue {key:row[0]+row[1],kind:row[2],text:row[3]}),
                (c)-[:AGR_CLAIM_SUBJECT]->(orsay),
                (c)-[:AGR_CITES {version:m.id+'-text',field:'description',start:0,end:16,quote:'Musée d’Orsay'}]->(m),
                (c)-[:AGR_CITES_WEB {start:0,end:22,quote:'Musée d’Orsay in Paris'}]->
                    (:AGRWebFinding {key:c.id,service:'tavily',title:'Museums',address:'https://example.org/museums',
                        excerpt:'Musée d’Orsay in Paris',retrieved_ms:5})",
        );
        let db = fixture.browse(1);
        let scope = Scope {
            account: Some("a".into()),
            anchor: None,
            zone: "UTC".into(),
            reference_date: "2026-12-24".into(),
            historical: false,
        };
        let read = |plan: &str| {
            db.ask_page(&Plan::parse(plan).unwrap(), &scope, None)
                .unwrap()
                .value
        };
        let ids = |plan: &str| {
            let rows = read(plan).rows;
            rows.into_iter().map(|media| media.id).collect::<Vec<_>>()
        };
        let link = |predicate: &str, kind: &str, value: &str| {
            format!(
                r#"{{"operation":"list","claims":[{{"predicate":"{predicate}","kind":"{kind}","value":"{value}"}}]}}"#
            )
        };

        // Photos taken in Paris, then photos of things in Paris.
        assert_eq!(ids(r#"{"operation":"list","place":"Paris"}"#), ["trip"]);
        assert!(ids(&link("taken_at", "place", "Paris")).is_empty());
        assert_eq!(ids(&link("located_in", "place", "paris")), ["poster"]);
        // A page often names the country too.
        let place = "MATCH (v:AGRClaimValue {key:'posterlocated_in'}) SET v.text=";
        fixture.query(&format!("{place}'Paris, France'"));
        for (value, found) in [("paris", true), ("Paris, France", true), ("Par", false)] {
            let ids = ids(&link("located_in", "place", value));
            assert_eq!(ids.len(), usize::from(found), "{value}");
        }
        fixture.query(&format!("{place}'Paris'"));
        assert_eq!(ids(&link("made_by", "thing", "Gae Aulenti")), ["poster"]);
        assert_eq!(
            ids(&link("depicts", "thing", "Musée d’Orsay")),
            ["other", "poster"]
        );
        assert!(ids(&link("depicts", "thing", "Gae Aulenti")).is_empty());

        // The reason is the museum, with the page that places it.
        let found = read(&link("located_in", "place", "Paris"));
        assert_eq!(found.coverage.tentative, 1);
        let place = found
            .facts
            .iter()
            .position(|fact| fact.predicate == "located_in");
        let fact = &found.facts[place.unwrap()];
        assert_eq!(fact.web[0].address, "https://example.org/museums");
        let block = ask::block(&found.facts, place.unwrap(), Some("located_in")).unwrap();
        assert!(
            block.text.contains(
                "shows Musée d’Orsay, which is in Paris, according to “Museums” on example.org"
            ),
            "{}",
            block.text
        );
        let all = db.ask_facts(&found.rows, &scope, None).unwrap();
        let kinds: Vec<_> = all.iter().map(|fact| fact.predicate.as_str()).collect();
        assert_eq!(kinds, ["located_in", "made_by", "depicts", "description"]);

        // Without the museum there is no reason left.
        fixture.query("MATCH (c:AGRClaim {id:'poster-thing'}) SET c.rejected=true");
        assert!(ids(&link("located_in", "place", "Paris")).is_empty());
        assert!(
            db.ask_facts(&found.rows, &scope, Some("located_in"))
                .unwrap()
                .is_empty()
        );
    }
}
