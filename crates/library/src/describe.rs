//! Plan and atomically publish photo and video titles and descriptions.
use super::{
    Failure, analysis,
    jobs::{self, Jobs},
    neo4j::Transaction,
    tasks::running,
    writes,
};
use agr_domain::{
    ai::Task,
    jobs::{
        Claim, Job, StoreError,
        tasks::{self, Attempt, Lease},
    },
    media::{Offset, SAMPLING_VERSION},
    video_text,
};
use serde_json::{Value, json};

/// Libraries from before the combined request can hold separate title tasks.
/// Remove them, and send again an unfinished photo whose description waits
/// staged for its title. A kept description-only result could not publish, so
/// it is dropped too. Replays find nothing left to change.
// shortcut: scans every task and attempt on each app start; drop once no such library remains.
pub(super) fn retire_title_tasks(transaction: &Transaction<'_>) -> Result<(), StoreError> {
    transaction.run(
        "MATCH (t:AGRTask {category: 'photo_description', state: 'done'}) WHERE t.photo_stage IS NOT NULL
         OPTIONAL MATCH (a:AGRAttempt {id: t.photo_stage})
         SET t.state = 'ready' REMOVE t.photo_stage, a.result",
        json!({}),
    )?;
    transaction.run(
        "MATCH (a:AGRAttempt) WHERE a.task ENDS WITH '|photo_description'
             AND a.result IS NOT NULL AND NOT a.result CONTAINS '\"title\"'
         REMOVE a.result",
        json!({}),
    )?;
    transaction.run(
        "MATCH (t:AGRTask) WHERE t.category IN ['photo_title', 'video_title']
         OPTIONAL MATCH (a:AGRAttempt {task: t.key})
         REMOVE a.result
         WITH DISTINCT t DETACH DELETE t",
        json!({}),
    )?;
    Ok(())
}

/// Bind the combined photo text task to the verified original at the source commit.
pub(super) fn plan_photos(
    transaction: &Transaction<'_>,
    claim: &Claim,
    photos: &[Value],
) -> Result<(), Failure> {
    if photos.is_empty() {
        return Ok(());
    }
    transaction.run(
        "UNWIND $photos AS photo
         MATCH (src:AGRSource {key: photo.source})-[:AGR_SOURCE_OF]->(m:AGRMedia {kind: 'photo'})
         WITH m, photo ORDER BY photo.position
         WITH m, head(collect(photo)) AS photo
         SET m.photo_input = photo.digest
         WITH m, photo
         WHERE (m.described_input IS NULL OR m.described_input <> photo.digest)
         MERGE (t:AGRTask {key: $job + '|' + m.id + '|photo_description'})
         ON CREATE SET t.job_id = $job, t.item = m.id, t.category = 'photo_description', t.state = 'ready',
             t.attempts = 0, t.photo_revision = photo.digest, t.photo_source = photo.source,
             t.photo_position = photo.position",
        json!({"job": claim.job_id, "photos": photos}),
    )?;
    Ok(())
}

impl Jobs {
    #[cfg(any(test, feature = "test-support"))]
    pub fn fixture_plan_photos(&self, claim: &Claim, photos: &[Value]) -> Result<(), StoreError> {
        self.write(|transaction| {
            running(transaction, &claim.job_id, claim.generation)?;
            plan_photos(transaction, claim, photos)?;
            Ok(())
        })
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn fixture_plan_videos(&self, claim: &Claim, videos: &[Value]) -> Result<(), StoreError> {
        self.write(|transaction| {
            running(transaction, &claim.job_id, claim.generation)?;
            plan_videos(transaction, claim, videos)?;
            Ok(())
        })
    }

    pub fn photo_position(&self, lease: &Lease) -> Result<Option<u64>, StoreError> {
        self.write(|transaction| {
            let rows = transaction.run(
                "MATCH (t:AGRTask {key: $key, lease: $generation, state: 'leased'})
                 RETURN t.photo_position",
                json!({"key": lease.task.key(), "generation": lease.generation}),
            )?;
            Ok(rows.first().and_then(|row| row[0].as_u64()))
        })
    }

    pub fn pending_photos(&self, claim: &Claim) -> Result<bool, StoreError> {
        self.write(|transaction| {
            running(transaction, &claim.job_id, claim.generation)?;
            let rows = transaction.run(
                "MATCH (t:AGRTask {job_id: $job}) WHERE t.photo_revision IS NOT NULL
                 AND t.state IN ['ready','waiting','leased'] RETURN t.key LIMIT 1",
                json!({"job": claim.job_id}),
            )?;
            Ok(!rows.is_empty())
        })
    }
}

pub(super) fn stage_photo(
    transaction: &Transaction<'_>,
    job: &Job,
    lease: &Lease,
    attempt: &Attempt,
) -> Result<Option<Value>, Failure> {
    transaction.run(
        "MATCH (t:AGRTask {key: $key})
         SET t.state = 'done', t.lease = null, t.photo_stage = $attempt",
        json!({"key": lease.task.key(), "attempt": attempt.id}),
    )?;
    let rows = transaction.run(
        "MATCH (t:AGRTask {job_id: $job, item: $item, state: 'done', photo_revision: $digest})
         MATCH (a:AGRAttempt {id: t.photo_stage, task: t.key, revision: $digest, settled: 'used'})
         WHERE a.result IS NOT NULL RETURN t.key, a.result, a.id, t.photo_source",
        json!({"job": job.id, "item": lease.task.item, "digest": lease.revision}),
    )?;
    let [row] = rows.as_slice() else {
        return Ok(None);
    };
    let key = row[0].as_str().ok_or(Failure::Protocol)?;
    let value: Value = serde_json::from_str(row[1].as_str().ok_or(Failure::Protocol)?)
        .map_err(|_| Failure::Protocol)?;
    let mut value = value.as_object().cloned().ok_or(Failure::Protocol)?;
    let title = value.remove("title").ok_or(Failure::Protocol)?;
    let description = value.remove("description").ok_or(Failure::Protocol)?;
    value.insert("attempt_id".into(), row[2].clone());
    value.insert("source_key".into(), row[3].clone());
    value.insert("job_id".into(), json!(job.id));
    value.insert("source_digest".into(), json!(lease.revision));
    value.insert("created_ms".into(), json!(jobs::now_ms()));
    // The description keeps the task key as its ID, and the title the key the
    // separate title task had.
    let title_id = format!("{}|{}|photo_title", job.id, lease.task.item);
    let texts = [
        (title_id.as_str(), "photo_title", title),
        (key, "photo_description", description),
    ]
    .map(|(id, kind, text)| {
        let mut value = value.clone();
        value.extend([
            ("id".into(), json!(id)),
            ("kind".into(), json!(kind)),
            ("text".into(), text),
        ]);
        value
    });
    analysis::invalidate(transaction, &lease.task.item)?;
    transaction.run(
        "MATCH (m:AGRMedia {id: $item})
         UNWIND $texts AS text
         MERGE (g:AGRGeneratedText {id: text.id})
         ON CREATE SET g += text
         MERGE (g)-[:AGR_TEXT_OF]->(m)
         WITH m, collect(g) AS texts
         SET m.current_title_id = head([g IN texts WHERE g.kind = 'photo_title' | g.id]),
             m.current_description_id = head([g IN texts WHERE g.kind = 'photo_description' | g.id]),
             m.described_input = $digest
         WITH m
         MATCH (t:AGRTask {job_id: $job, item: m.id}) MATCH (a:AGRAttempt {id: t.photo_stage})
         REMOVE a.result, t.photo_stage",
        json!({"item": lease.task.item, "digest": lease.revision, "job": job.id, "texts": texts}),
    )?;
    transaction.run(
        "MATCH (j:AGRJob|AGRUpdateSession {id: $job})
         SET j.calls_described = coalesce(j.calls_described, 0) + 1, j.latest_description = $description",
        json!({"job": job.id, "description": key}),
    )?;
    writes::advance_visible(transaction)?;
    Ok(Some(
        json!({"texts":texts,"media":lease.task.item,"source_attempts":[attempt.id],"revision":lease.revision}),
    ))
}

pub(super) fn photo_superseded(
    transaction: &Transaction<'_>,
    lease: &Lease,
) -> Result<bool, Failure> {
    let rows = transaction.run(
        "MATCH (t:AGRTask {key: $key}) WHERE t.photo_revision IS NOT NULL
         OPTIONAL MATCH (m:AGRMedia {id: t.item})
         WITH t, m
         WHERE m.photo_input IS NULL OR m.photo_input <> t.photo_revision
            OR m.described_input = t.photo_revision
         RETURN t.key",
        json!({"key": lease.task.key()}),
    )?;
    Ok(!rows.is_empty())
}

pub(super) fn retire_photo(
    transaction: &Transaction<'_>,
    lease: &Lease,
    state: &str,
) -> Result<(), Failure> {
    transaction.run(
        "MATCH (t:AGRTask {job_id: $job, item: $item, photo_revision: $revision})
         SET t.state = $state, t.lease = null, t.wait = null
         REMOVE t.photo_stage
         WITH t MATCH (a:AGRAttempt {task: t.key}) REMOVE a.result",
        json!({"job": lease.task.job_id, "item": lease.task.item, "revision": lease.revision, "state": state}),
    )?;
    Ok(())
}

/// Bind each verified video's Describe task at the source commit. The video
/// stays `sampling` until its opening is sampled and its frames are planned.
pub(super) fn plan_videos(
    transaction: &Transaction<'_>,
    claim: &Claim,
    videos: &[Value],
) -> Result<(), Failure> {
    if videos.is_empty() {
        return Ok(());
    }
    // `photo_input` is the verified Describe input of either kind.
    let changed = transaction.run(
        "UNWIND $videos AS video
         MATCH (:AGRSource {key: video.source})-[:AGR_SOURCE_OF]->(m:AGRMedia {kind: 'video'})
         WITH m, video ORDER BY video.position
         WITH m, head(collect(video)) AS video
         WHERE (m.current_description_id IS NOT NULL AND coalesce(m.described_input, '') <> video.digest)
            OR (m.described_input IS NOT NULL AND (m.current_title_id IS NULL OR m.current_description_id IS NULL))
         REMOVE m.current_title_id, m.current_description_id, m.analyzed_description_id, m.described_input
         RETURN m.id",
        json!({"videos": videos}),
    )?;
    for row in changed {
        analysis::invalidate(transaction, row[0].as_str().ok_or(Failure::Protocol)?)?;
    }
    transaction.run(
        "UNWIND $videos AS video
         MATCH (src:AGRSource {key: video.source})-[:AGR_SOURCE_OF]->(m:AGRMedia {kind: 'video'})
         WITH m, video ORDER BY video.position
         WITH m, head(collect(video)) AS video
         SET m.photo_input = video.digest
         WITH m, video
         WHERE (m.described_input IS NULL OR m.described_input <> video.digest
                OR m.current_title_id IS NULL OR m.current_description_id IS NULL)
         MERGE (t:AGRTask {key: $job + '|' + m.id + '|video_description'})
         ON CREATE SET t.job_id = $job, t.item = m.id, t.category = 'video_description', t.state = 'sampling',
             t.attempts = 0, t.photo_revision = video.digest, t.photo_source = video.source,
             t.photo_position = video.position, t.original_capture_date = video.capture_date",
        json!({"job": claim.job_id, "videos": videos}),
    )?;
    Ok(())
}

/// One planned frame of a video manifest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlannedFrame {
    pub ordinal: u32,
    pub offset: Offset,
    /// The prepared PNG's digest.
    pub digest: String,
    pub dimensions: [usize; 2],
}

/// A video whose opening still needs sampling, or whose frames still need input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VideoWork {
    pub item: String,
    pub revision: String,
    pub position: u64,
    /// The frame manifest, once written.
    pub frames: Vec<PlannedFrame>,
    pub preparation_version: Option<u64>,
    pub sampling_version: Option<u32>,
}

pub(super) fn describe_problem(
    transaction: &Transaction<'_>,
    job: &str,
    item: &str,
    category: Task,
    position: u64,
) -> Result<(), Failure> {
    // Photo keys predate the category; a video Problem is keyed by it.
    let (key, code) = match category {
        Task::VideoDescription => (
            format!("describe:{job}:{item}:{}", category.id()),
            "video_description_failed",
        ),
        _ => (format!("describe:{job}:{item}"), "photo_description_failed"),
    };
    transaction.run(
        "OPTIONAL MATCH (session:AGRImport {request_id: $job})
         MERGE (i:AGRIssue {key: $key})
         SET i.code = $code, i.import_id = coalesce(session.id, $job),
             i.media_id = $item, i.position = $position",
        json!({"key": key, "code": code, "job": job, "item": item, "position": position}),
    )?;
    Ok(())
}

pub(super) fn frames(row: &Value) -> Option<Vec<PlannedFrame>> {
    row.as_array()?
        .iter()
        .map(|frame| {
            let number = |key: &str| frame.get(key)?.as_i64();
            Some(PlannedFrame {
                ordinal: u32::try_from(number("frame")?).ok()?,
                offset: Offset::new(number("value")?, i32::try_from(number("timescale")?).ok()?)?,
                digest: frame.get("digest")?.as_str()?.to_owned(),
                dimensions: [
                    usize::try_from(number("width")?).ok()?,
                    usize::try_from(number("height")?).ok()?,
                ],
            })
        })
        .collect()
}

impl Jobs {
    /// The job's current videos that still need sampled input, in inventory
    /// order: those awaiting sampling, and those with unsent frames.
    pub fn video_work(&self, claim: &Claim) -> Result<Vec<VideoWork>, StoreError> {
        self.write(|transaction| {
            running(transaction, &claim.job_id, claim.generation)?;
            let rows = transaction.run(
                "MATCH (t:AGRTask {job_id: $job, category: 'video_description'})
                 WHERE t.parent IS NULL AND t.state IN ['sampling', 'framed']
                 MATCH (m:AGRMedia {id: t.item, photo_input: t.photo_revision})
                 WHERE m.described_input IS NULL OR m.described_input <> t.photo_revision
                 WITH t, COLLECT {
                     MATCH (f:AGRTask {parent: t.key}) WITH f ORDER BY f.frame
                     RETURN {frame: f.frame, value: f.offset_value, timescale: f.offset_timescale,
                         digest: f.frame_digest, width: f.width, height: f.height, state: f.state}
                 } AS frames
                 WHERE t.state = 'sampling' OR any(f IN frames WHERE f.state IN ['ready', 'leased', 'waiting'])
                 RETURN t.item, t.photo_revision, t.photo_position, frames, t.preparation_version, t.sampling_version
                 ORDER BY t.photo_position, t.key",
                json!({"job": claim.job_id}),
            )?;
            rows.iter()
                .map(|row| {
                    Some(VideoWork {
                        item: row[0].as_str()?.to_owned(),
                        revision: row[1].as_str()?.to_owned(),
                        position: row[2].as_u64()?,
                        frames: frames(&row[3])?,
                        preparation_version: row[4].as_u64(),
                        sampling_version: row[5].as_u64().and_then(|value| u32::try_from(value).ok()),
                    })
                })
                .collect::<Option<_>>()
                .ok_or(StoreError::Unavailable)
        })
    }

    /// Persist the frame manifest before the first reservation. A replay
    /// reuses the same children.
    pub fn plan_frames(
        &self,
        claim: &Claim,
        video: &VideoWork,
        frames: &[PlannedFrame],
    ) -> Result<(), StoreError> {
        let parent = tasks::key(&claim.job_id, &video.item, Task::VideoDescription);
        let frames: Vec<_> = frames
            .iter()
            .map(|frame| {
                json!({"key": tasks::frame_key(&parent, frame.ordinal), "frame": frame.ordinal,
                    "value": frame.offset.value, "timescale": frame.offset.timescale,
                    "digest": frame.digest, "width": frame.dimensions[0], "height": frame.dimensions[1]})
            })
            .collect();
        self.write(|transaction| {
            running(transaction, &claim.job_id, claim.generation)?;
            transaction.run(
                "MATCH (p:AGRTask {key: $parent, state: 'sampling', photo_revision: $revision})
                 SET p.state = 'framed', p.frames = size($frames),
                     p.sampling_version = $sampling, p.preparation_version = $preparation
                 WITH p UNWIND $frames AS frame
                 MERGE (t:AGRTask {key: frame.key})
                 ON CREATE SET t.job_id = p.job_id, t.item = p.item, t.category = p.category,
                     t.state = 'ready', t.attempts = 0, t.parent = p.key, t.frame = frame.frame,
                     t.offset_value = frame.value, t.offset_timescale = frame.timescale,
                     t.frame_digest = frame.digest, t.width = frame.width, t.height = frame.height,
                     t.photo_revision = p.photo_revision, t.photo_source = p.photo_source,
                     t.photo_position = p.photo_position",
                json!({"parent": parent, "revision": video.revision, "frames": frames,
                    "sampling": SAMPLING_VERSION, "preparation": video_text::PREPARATION_VERSION}),
            )?;
            Ok(())
        })
    }

    /// Settle a video whose opening has no usable input: one Problem, no
    /// provider attempt, and the Browse item stays.
    pub fn video_unusable(&self, claim: &Claim, video: &VideoWork) -> Result<(), StoreError> {
        self.write(|transaction| {
            let mut job = running(transaction, &claim.job_id, claim.generation)?;
            let rows = transaction.run(
                "MATCH (t:AGRTask {job_id: $job, item: $item, category: 'video_description', photo_revision: $revision})
                 WHERE t.parent IS NULL AND t.state IN ['sampling', 'framed']
                 SET t.state = 'failed', t.lease = null
                 WITH t OPTIONAL MATCH (f:AGRTask {parent: t.key})
                 SET f.state = 'failed', f.lease = null, f.wait = null
                 REMOVE f.photo_stage
                 WITH t, f OPTIONAL MATCH (a:AGRAttempt {task: f.key})
                 REMOVE a.result
                 RETURN DISTINCT t.key",
                json!({"job": claim.job_id, "item": video.item, "revision": video.revision}),
            )?;
            if !rows.is_empty() {
                describe_problem(transaction, &claim.job_id, &video.item, Task::VideoDescription, video.position)?;
                job.calls.failed += 1;
                super::tasks::save_job(transaction, &job)?;
            }
            Ok(())
        })
    }

    /// The manifest entry of a leased frame.
    pub fn leased_frame(
        &self,
        lease: &Lease,
    ) -> Result<Option<(u64, PlannedFrame, u64, u32)>, StoreError> {
        self.write(|transaction| {
            let rows = transaction.run(
                "MATCH (t:AGRTask {key: $key, lease: $generation, state: 'leased'}) WHERE t.frame IS NOT NULL
                 MATCH (p:AGRTask {key: t.parent})
                 RETURN t.photo_position, [{frame: t.frame, value: t.offset_value, timescale: t.offset_timescale,
                     digest: t.frame_digest, width: t.width, height: t.height}], p.preparation_version, p.sampling_version",
                json!({"key": lease.task.key(), "generation": lease.generation}),
            )?;
            Ok(rows.first().and_then(|row| {
                Some((row[0].as_u64()?, frames(&row[1])?.pop()?, row[2].as_u64()?, u32::try_from(row[3].as_u64()?).ok()?))
            }))
        })
    }
}

/// Keep a frame's validated reply, and publish the video's pair atomically
/// once every frame in its manifest has one.
pub(super) fn stage_frame(
    transaction: &Transaction<'_>,
    job: &Job,
    lease: &Lease,
    attempt: &Attempt,
) -> Result<Option<Value>, Failure> {
    transaction.run(
        "MATCH (t:AGRTask {key: $key})
         SET t.state = 'done', t.lease = null, t.photo_stage = $attempt",
        json!({"key": lease.task.key(), "attempt": attempt.id}),
    )?;
    let parent = tasks::key(&job.id, &lease.task.item, Task::VideoDescription);
    let rows = transaction.run(
        "MATCH (p:AGRTask {key: $parent, state: 'framed', photo_revision: $digest})
         MATCH (t:AGRTask {parent: p.key})
         OPTIONAL MATCH (a:AGRAttempt {id: t.photo_stage, task: t.key, revision: $digest, settled: 'used'})
         WITH p, t, a ORDER BY t.frame
         WITH p, collect({frame: t.frame, value: t.offset_value, timescale: t.offset_timescale,
             digest: t.frame_digest, width: t.width, height: t.height,
             preview: t.preview, preview_bytes: t.preview_bytes, done: t.state = 'done',
             attempt: a.id, result: a.result}) AS frames
         RETURN p.frames, p.photo_source, frames, p.original_capture_date, p.preparation_version, p.sampling_version",
        json!({"parent": parent, "digest": lease.revision}),
    )?;
    let [row] = rows.as_slice() else {
        return Ok(None);
    };
    let frames = row[2].as_array().ok_or(Failure::Protocol)?;
    let expected = row[0].as_u64().ok_or(Failure::Protocol)?;
    let preparation = row[4].as_u64().ok_or(Failure::Protocol)?;
    let sampling = row[5].as_u64().ok_or(Failure::Protocol)?;
    if frames.len() as u64 != expected
        || !frames
            .iter()
            .all(|frame| frame["done"] == true && frame["result"].is_string())
    {
        return Ok(None);
    }
    let mut texts = Vec::with_capacity(frames.len());
    let mut results = Vec::with_capacity(frames.len());
    for frame in frames {
        let result: Value =
            serde_json::from_str(frame["result"].as_str().ok_or(Failure::Protocol)?)
                .map_err(|_| Failure::Protocol)?;
        let text = |key: &str| {
            result[key]
                .as_str()
                .map(str::to_owned)
                .ok_or(Failure::Protocol)
        };
        texts.push((text("title")?, text("observation")?));
        results.push(result);
    }
    let (title, description, spans) = video_text::assemble(&texts).ok_or(Failure::Protocol)?;
    let observations: Vec<_> = frames
        .iter()
        .zip(&results)
        .zip(&spans)
        .map(|((frame, result), span)| {
            json!({
                "frame": frame["frame"], "value": frame["value"], "timescale": frame["timescale"],
                "start": span.start, "end": span.end, "attempt": frame["attempt"],
                "image_digest": result.get("image_digest").cloned().unwrap_or(frame["digest"].clone()),
                "width": frame["width"], "height": frame["height"], "mime": "image/png",
                "preview": frame["preview"], "preview_bytes": frame["preview_bytes"],
                "title": result["title"], "connector_version": result["connector_version"], "provider_version": result["provider_version"], "preparation_version": preparation,
                "key": format!("{}|{}|{}|{}/{}|{}", lease.task.item, lease.revision, sampling,
                    frame["value"], frame["timescale"], frame["frame"]),
            })
        })
        .collect();
    let first = &results[0];
    let provenance = json!({
        "job_id": job.id, "source_key": row[1], "source_digest": lease.revision,
        "created_ms": jobs::now_ms(), "language": "en", "backend": first["backend"],
        "model": first["model"], "backend_revision": first["backend_revision"],
        "connector_version": first["connector_version"], "provider_version": first["provider_version"],
        "prompt_version": first["prompt_version"], "schema_version": first["schema_version"],
        "preparation_version": preparation, "sampling_version": sampling,
        "original_capture_date": row[3],
        "frames": frames.len(),
    });
    let text = |id: &str, kind: &str, text: &str| {
        let mut value = provenance.clone();
        value["id"] = json!(id);
        value["kind"] = json!(kind);
        value["text"] = json!(text);
        value
    };
    let mut texts = [
        text(
            &format!("{}|{}|video_title", job.id, lease.task.item),
            "video_title",
            &title,
        ),
        text(&parent, "video_description", &description),
    ];
    let versions: std::collections::BTreeSet<_> = results
        .iter()
        .filter_map(|result| result["connector_version"].as_str())
        .collect();
    let provider_versions: std::collections::BTreeSet<_> = results
        .iter()
        .filter_map(|result| result["provider_version"].as_str())
        .collect();
    texts[1]["connector_versions"] = json!(versions);
    texts[1]["provider_versions"] = json!(provider_versions);
    analysis::invalidate(transaction, &lease.task.item)?;
    transaction.run(
        "MATCH (m:AGRMedia {id: $item})
         UNWIND $texts AS text
         MERGE (g:AGRGeneratedText {id: text.id})
         ON CREATE SET g += text
         MERGE (g)-[:AGR_TEXT_OF]->(m)
         WITH m, collect(g) AS texts
         SET m.current_title_id = head([g IN texts WHERE g.kind = 'video_title' | g.id]),
             m.current_description_id = head([g IN texts WHERE g.kind = 'video_description' | g.id]),
             m.described_input = $digest
         WITH m
         MATCH (d:AGRGeneratedText {id: m.current_description_id})
         UNWIND $observations AS observation
         MERGE (f:AGRVideoFrame {key: observation.key})
         ON CREATE SET f.media_id = m.id, f.rendition = $digest, f.sampling_version = $sampling,
             f.offset_value = observation.value, f.offset_timescale = observation.timescale,
             f.ordinal = observation.frame
         SET f.preview = coalesce(observation.preview, f.preview),
             f.preview_bytes = coalesce(observation.preview_bytes, f.preview_bytes)
         MERGE (d)-[o:AGR_OBSERVES {field: 'observation_' + toString(observation.frame)}]->(f)
         SET o.start = observation.start, o.end = observation.end, o.attempt_id = observation.attempt,
             o.image_digest = observation.image_digest, o.width = observation.width,
             o.height = observation.height, o.mime = observation.mime, o.title = observation.title,
             o.connector_version = observation.connector_version, o.provider_version = observation.provider_version,
             o.preparation_version = observation.preparation_version",
        json!({"item": lease.task.item, "digest": lease.revision, "texts": texts,
            "observations": observations, "sampling": sampling}),
    )?;
    transaction.run(
        "MATCH (p:AGRTask {key: $parent}) SET p.state = 'done', p.lease = null
         WITH p MATCH (t:AGRTask {parent: p.key}) OPTIONAL MATCH (a:AGRAttempt {id: t.photo_stage})
         REMOVE a.result, t.photo_stage, t.preview, t.preview_bytes",
        json!({"parent": parent}),
    )?;
    transaction.run(
        "MATCH (j:AGRJob|AGRUpdateSession {id: $job})
         SET j.calls_described = coalesce(j.calls_described, 0) + 1, j.latest_description = $description",
        json!({"job": job.id, "description": parent}),
    )?;
    writes::advance_visible(transaction)?;
    Ok(Some(
        json!({"texts":texts,"observations":observations,"media":lease.task.item,"source_attempts":frames.iter().filter_map(|frame|frame["attempt"].as_str()).collect::<Vec<_>>(),"revision":lease.revision}),
    ))
}
