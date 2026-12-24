//! One item of an import at a time, for the Activity Details window.
use super::{Failure, ImportActivity, ImportText};
use crate::{Writable, browse::Browse};
use agr_domain::{
    browse::{Details, Located},
    import::{Digest, Original},
};
use serde_json::{Value, json};
use std::sync::Arc;

/// Which item to read. Items are named by their saved description.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    Latest,
    At(String),
    /// The item described just before or after another one.
    Previous(String),
    Next(String),
}

#[derive(Default)]
pub struct ImportItem {
    pub activity: ImportActivity,
    pub details: Option<Details>,
    /// The photo's file in its export. `None` for a video.
    pub original: Option<Original>,
    /// How the text was generated. `None` without a text.
    pub origin: Option<TextOrigin>,
    pub previous: bool,
    pub next: bool,
}

pub struct TextOrigin {
    pub created_ms: u64,
    /// The backend kind's code.
    pub backend: String,
    pub model: String,
    /// One per request that produced the text.
    pub attempts: Vec<String>,
}

/// The items described in this job, other than `$at`. A saved description has
/// its finished task's key, and tasks are indexed by job.
const OTHERS: &str = "MATCH (at:AGRGeneratedText {id: $at, job_id: $job})
     MATCH (t:AGRTask {job_id: $job, state: 'done'})
     WHERE t.parent IS NULL AND t.category IN ['photo_description', 'video_description']
     MATCH (d:AGRGeneratedText {id: t.key}) WHERE d.id <> at.id
     WITH d, d.created_ms < at.created_ms OR d.created_ms = at.created_ms AND d.id < at.id AS earlier";

impl Writable {
    /// Read an item of an import. A removed one is replaced by the newest.
    pub fn import_item(self: &Arc<Self>, job: &str, step: &Step) -> Result<ImportItem, Failure> {
        let found = match step {
            Step::Latest => None,
            Step::At(id) => {
                let sides = self.others(job, id, "RETURN DISTINCT earlier")?;
                Some((
                    id.clone(),
                    sides.contains(&json!(true)),
                    sides.contains(&json!(false)),
                ))
            }
            // The second one tells whether there is another step.
            Step::Previous(id) => {
                let ids = self.others(
                    job,
                    id,
                    "WHERE earlier RETURN d.id ORDER BY d.created_ms DESC, d.id DESC LIMIT 2",
                )?;
                ids.first()
                    .and_then(Value::as_str)
                    .map(|id| (id.to_owned(), ids.len() > 1, true))
            }
            Step::Next(id) => {
                let ids = self.others(
                    job,
                    id,
                    "WHERE NOT earlier RETURN d.id ORDER BY d.created_ms, d.id LIMIT 2",
                )?;
                ids.first()
                    .and_then(Value::as_str)
                    .map(|id| (id.to_owned(), true, ids.len() > 1))
            }
        };
        if let Some((id, previous, next)) = found
            && let Some(item) = self.described_item(job, &id)?
        {
            return Ok(ImportItem {
                previous,
                next,
                ..item
            });
        }
        // Nothing lies beyond the first or last item, so stay there.
        if let Step::Previous(id) | Step::Next(id) = step {
            return self.import_item(job, &Step::At(id.clone()));
        }
        let activity = self.import_activity(job)?;
        if let Some(text) = &activity.text
            && let Some(item) = self.described_item(job, &text.id)?
        {
            return Ok(ImportItem {
                previous: !self
                    .others(job, &text.id, "RETURN d.id LIMIT 1")?
                    .is_empty(),
                ..item
            });
        }
        Ok(ImportItem {
            details: self.item_details(&activity)?,
            original: self.original(&activity)?,
            activity,
            ..ImportItem::default()
        })
    }

    fn others(&self, job: &str, id: &str, choose: &str) -> Result<Vec<Value>, Failure> {
        let rows = self
            .store()
            .select(&format!("{OTHERS} {choose}"), json!({"job": job, "at": id}))?;
        Ok(rows.into_iter().flatten().collect())
    }

    fn described_item(
        self: &Arc<Self>,
        job: &str,
        id: &str,
    ) -> Result<Option<ImportItem>, Failure> {
        let rows = self.store().select(
            &format!(
                "MATCH (d:AGRGeneratedText {{id: $id, job_id: $job}})-[:AGR_TEXT_OF]->(m:AGRMedia)
                 MATCH (title:AGRGeneratedText {{id: $job + '|' + m.id + '|' + m.kind + '_title'}})
                 RETURN {}, title.text, d.text, d.source_key, d.created_ms, d.backend, d.model,
                     CASE WHEN d.attempt_id IS NOT NULL THEN [d.attempt_id] ELSE COLLECT {{
                         MATCH (d)-[o:AGR_OBSERVES]->(f:AGRVideoFrame) RETURN o.attempt_id ORDER BY f.ordinal
                     }} END",
                crate::browse::row_fields()
            ),
            json!({"id": id, "job": job}),
        )?;
        let Some(row) = rows.first() else {
            return Ok(None);
        };
        let text = |index: usize| {
            row[index]
                .as_str()
                .map(str::to_owned)
                .ok_or(Failure::Protocol)
        };
        let activity = ImportActivity {
            photo: Some(crate::browse::read_row(&row[0])?),
            text: Some(ImportText {
                id: id.to_owned(),
                title: text(1)?,
                description: text(2)?,
            }),
            source_key: row[3].as_str().map(str::to_owned),
        };
        Ok(Some(ImportItem {
            details: self.item_details(&activity)?,
            original: self.original(&activity)?,
            activity,
            origin: Some(TextOrigin {
                created_ms: row[4].as_u64().ok_or(Failure::Protocol)?,
                backend: text(5)?,
                model: text(6)?,
                attempts: serde_json::from_value(row[7].clone()).map_err(|_| Failure::Protocol)?,
            }),
            previous: false,
            next: false,
        }))
    }

    fn original(&self, activity: &ImportActivity) -> Result<Option<Original>, Failure> {
        let (Some(photo), Some(key)) = (&activity.photo, &activity.source_key) else {
            return Ok(None);
        };
        if photo.kind != "photo" {
            return Ok(None);
        }
        let rows = self.store().select(
            "MATCH (s:AGRSource {key: $key}) RETURN s.path, s.locator, s.bytes, s.digest",
            json!({"key": key}),
        )?;
        Ok(rows.first().and_then(|row| {
            Some(Original {
                path: row[0].as_str()?.to_owned(),
                locator: row[1].as_str()?.to_owned(),
                bytes: row[2].as_u64()?,
                digest: Digest::parse(row[3].as_str()?)?,
            })
        }))
    }

    fn item_details(
        self: &Arc<Self>,
        activity: &ImportActivity,
    ) -> Result<Option<Details>, Failure> {
        let Some(photo) = &activity.photo else {
            return Ok(None);
        };
        match Browse::of(self.clone()).details(None, &photo.position.id)? {
            Located::Found(details) => Ok(Some(details)),
            _ => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import_fixture::FixtureLibrary;
    use std::time::Instant;

    /// Seeds `count` described photos, two at each time.
    fn seed(fixture: &FixtureLibrary, first: usize, count: usize) {
        fixture.query(&format!(
            "MERGE (j:AGRJob {{id: 'job'}}) SET j.kind = 'import', j.latest_description = null
             MERGE (:AGRImport {{id: 'import', request_id: 'job'}})
             WITH j UNWIND range({first}, {}) AS i
             WITH i, right('0000000' + toString(i), 7) AS name
             CREATE (m:AGRMedia {{id: 'm' + name, kind: 'photo', filename: name + '.jpg', summary: '{{}}'}})
             WITH i, m, 'job|' + m.id + '|photo_' AS key
             CREATE (:AGRSource {{key: 'source' + i, path: toString(i) + '.jpg',
                 locator: 'part/0/' + i, bytes: i, digest: '{}'}})
             CREATE (:AGRTask {{key: key + 'description', job_id: 'job', item: m.id,
                 category: 'photo_description', state: 'done'}})
             CREATE (:AGRGeneratedText {{id: key + 'title', job_id: 'job', text: 'Title ' + i}})-[:AGR_TEXT_OF]->(m)
             CREATE (d:AGRGeneratedText {{id: key + 'description', job_id: 'job', kind: 'photo_description',
                 text: 'Text ' + i, created_ms: i / 2, backend: 'omlx', model: 'model',
                 attempt_id: key + 'description#1', source_key: 'source' + i}})-[:AGR_TEXT_OF]->(m)
             RETURN count(d)",
            first + count - 1,
            "ab".repeat(32)
        ));
    }

    #[test]
    #[ignore = "requires a fresh disposable Neo4j instance"]
    fn disposable_neo4j_steps_through_import_items() {
        let fixture = FixtureLibrary::new();
        fixture.initialize();
        let library = Arc::new(fixture.open("app").unwrap());
        let read = |step: Step| {
            let item = library.import_item("job", &step).unwrap();
            let text = item.activity.text.as_ref();
            let title = text.map(|text| text.title.clone()).unwrap_or_default();
            (title, item.previous, item.next)
        };
        assert_eq!(read(Step::Latest), (String::new(), false, false));
        seed(&fixture, 0, 5);
        let id = |i: usize| format!("job|m{i:07}|photo_description");
        let title = |i: usize| format!("Title {i}");

        let item = library.import_item("job", &Step::Latest).unwrap();
        assert_eq!(item.activity.source_key.as_deref(), Some("source4"));
        assert_eq!(item.activity.photo.unwrap().position.id, "m0000004");
        assert!(item.details.is_some());
        let original = item.original.unwrap();
        assert_eq!(
            (
                original.path.as_str(),
                original.locator.as_str(),
                original.bytes
            ),
            ("4.jpg", "part/0/4", 4)
        );
        let origin = item.origin.unwrap();
        assert_eq!(origin.attempts, [format!("{}#1", id(4))]);
        assert_eq!(
            (origin.backend.as_str(), origin.model.as_str()),
            ("omlx", "model")
        );

        // Every item is visited once, including those saved at the same time.
        for at in (1..5).rev() {
            assert_eq!(read(Step::Previous(id(at))), (title(at - 1), at > 1, true));
        }
        for at in 0..4 {
            assert_eq!(read(Step::Next(id(at))), (title(at + 1), true, at < 3));
        }
        assert_eq!(read(Step::Previous(id(0))).0, title(0));
        assert_eq!(read(Step::Next(id(4))).0, title(4));
        // Another import's text is not this one's.
        fixture.query(
            "MATCH (d:AGRGeneratedText {text: 'Text 2'}) SET d.job_id = 'other' RETURN d.id",
        );
        assert_eq!(read(Step::At(id(2))).0, title(4));
        assert_eq!(read(Step::At(id(1))).0, title(1));
    }

    #[test]
    #[ignore = "requires a fresh disposable Neo4j instance"]
    fn disposable_neo4j_measures_import_items() {
        let fixture = FixtureLibrary::new();
        fixture.initialize();
        for first in (0..100_000).step_by(10_000) {
            seed(&fixture, first, 10_000);
        }
        fixture.query("CALL db.awaitIndexes(60)");
        let library = Arc::new(fixture.open("app").unwrap());
        let id = |i: usize| format!("job|m{i:07}|photo_description");
        for step in [
            Step::At(id(99_999)),
            Step::At(id(50_000)),
            Step::Previous(id(50_000)),
            Step::Next(id(3)),
            Step::Latest,
        ] {
            let times = [(); 5].map(|()| {
                let began = Instant::now();
                assert!(library.import_item("job", &step).unwrap().origin.is_some());
                began.elapsed()
            });
            println!(
                "{step:?}: first {:?}, then {:?}",
                times[0],
                times[1..].iter().min().unwrap()
            );
        }
    }
}
