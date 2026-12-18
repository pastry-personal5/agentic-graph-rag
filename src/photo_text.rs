//! Runs the original-photo title and description task through the shared dispatcher.
//! One request returns both texts.

use crate::{
    ai_backends::{self, CallTrace, Host, TaskSupport},
    app_log::AppLog,
    local_library::{Failure, Jobs, Writable},
    takeout_import::media::{self, PhotoFormat},
};
use agentic_graph_rag_core::{
    ai::{
        self, Backend, Effort, Grants, Kind, Preferences, Profile, Shape, Task, Unknown, WaitReason,
    },
    import::{Digest, Interruption},
    jobs::{
        Cancel, Claim, Outcome, StoreError,
        tasks::{
            Attempt, Call, Dispatcher, Lease, OriginalPhotoMetadata, Preparation, Provider, Reply,
            SystemClock,
        },
    },
};
use alt_ai::{Client, Diagnostic, Error, FinalStatus, OutputMode, Part, Request};
use serde_json::{Value, json};
use std::{
    io,
    path::PathBuf,
    sync::{Arc, Weak},
};
use tokio::runtime::Runtime;

use crate::prompts::PHOTO_TEXT as PROMPT;
const SCHEMA_VERSION: u64 = 3;
const PREPARATION_VERSION: u64 = 3;
const TITLE_LIMIT: usize = 160;
const DESCRIPTION_LIMIT: usize = 4000;
const MAX_REPLY_BYTES: usize = 64 * 1024;

pub(crate) struct Service {
    directory: PathBuf,
    pub(crate) places: Option<Arc<crate::local_library::geoapify::Service>>,
    host: Option<Host>,
    runtime: Runtime,
    client: Client,
    #[cfg(test)]
    fixture: Option<fn(&Call) -> Reply>,
}

impl Service {
    pub(crate) fn new(
        directory: PathBuf,
        config: PathBuf,
        log: Weak<AppLog>,
    ) -> io::Result<Arc<Self>> {
        let places = Arc::new(crate::local_library::geoapify::Service::new(
            directory.clone(),
            config.clone(),
        ));
        let host = Host::capture(&directory, config, log);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()?;
        let client = host.as_ref().map_or_else(Client::new, Host::client);
        Ok(Arc::new(Self {
            directory,
            places: Some(places),
            host,
            runtime,
            client,
            #[cfg(test)]
            fixture: None,
        }))
    }

    #[cfg(test)]
    pub(crate) fn with_fixture(
        directory: PathBuf,
        config: PathBuf,
        fixture: fn(&Call) -> Reply,
    ) -> Arc<Self> {
        let mut service = Self::new(directory, config, Weak::new()).unwrap();
        Arc::get_mut(&mut service).unwrap().places = None;
        Arc::get_mut(&mut service).unwrap().fixture = Some(fixture);
        service
    }

    fn support(&self, profile: &Profile) -> TaskSupport {
        #[cfg(test)]
        if self.fixture.is_some() {
            let formats = match profile.task {
                Task::PhotoDescription => PhotoFormat::ALL.to_vec(),
                _ => Vec::new(),
            };
            return TaskSupport {
                support: ai::Support::Supported,
                version: None,
                formats,
            };
        }
        let Some(host) = &self.host else {
            return TaskSupport::unknown(Unknown::InvalidProfile);
        };
        self.runtime
            .block_on(ai_backends::support_evidence(
                &self.client,
                host,
                &backend(profile),
                &profile.model,
                &[(profile.task, profile.effort)],
            ))
            .into_iter()
            .next()
            .map_or_else(
                || TaskSupport::unknown(Unknown::Unqualified),
                |(_, evidence)| evidence,
            )
    }

    /// Compute the setup snapshot without holding the library write lock.
    pub(crate) fn snapshot(&self) -> Option<String> {
        ai::dispatch_profile(
            None,
            &self.preferences(),
            Task::PhotoDescription,
            |profile| self.support(profile).support,
            ai::ENABLED_TASKS,
        )
        .ok()
        .map(|profile| encode(&profile))
    }

    pub(crate) fn analysis_snapshot(&self) -> Option<String> {
        self.analysis_profile().map(|profile| encode(&profile))
    }

    pub(crate) fn analysis_metered(&self) -> Option<bool> {
        self.analysis_profile()
            .map(|profile| profile.kind.spec().metered)
    }

    fn analysis_profile(&self) -> Option<Profile> {
        ai::dispatch_profile(
            None,
            &self.preferences(),
            Task::BuildTriples,
            |profile| self.support(profile).support,
            ai::ENABLED_TASKS,
        )
        .ok()
    }

    pub(crate) fn analyze(
        &self,
        store: &Jobs,
        claim: &Claim,
        cancel: &Cancel,
        settled: impl Fn(),
    ) -> Option<Outcome> {
        let preferences = self.preferences();
        let unavailable = WaitReason::Unknown(Unknown::ObservationFailed);
        // Qualify once per run. A stopped job refreshes the frozen assignment on resume.
        let resolved = std::sync::OnceLock::new();
        let resolver = |task| {
            resolved
                .get_or_init(|| {
                    let frozen = store
                        .photo_profile(claim, task, None)
                        .map_err(|_| unavailable)?;
                    let profile = frozen
                        .as_deref()
                        .map(|frozen| decode(frozen).ok_or(unavailable))
                        .transpose()?;
                    let version = std::cell::RefCell::new(None);
                    let profile = ai::dispatch_profile(
                        profile.as_ref(),
                        &preferences,
                        task,
                        |profile| {
                            let evidence = self.support(profile);
                            *version.borrow_mut() = evidence.version;
                            evidence.support
                        },
                        ai::ENABLED_TASKS,
                    )?;
                    let saved = store
                        .photo_profile(claim, task, Some(&encode(&profile)))
                        .map_err(|_| unavailable)?;
                    if saved.as_deref().and_then(decode).as_ref() != Some(&profile) {
                        return Err(unavailable);
                    }
                    Ok((profile, version.into_inner()))
                })
                .as_ref()
                .map(|(profile, _)| profile.clone())
                .map_err(|reason| *reason)
        };
        Dispatcher {
            store,
            provider: &RunProvider {
                service: self,
                cancel,
            },
            clock: &SystemClock,
            profile: &resolver,
            default_limit: preferences.call_limit,
            throttle: preferences.throttle,
            cancel,
        }
        .run_reporting(
            claim,
            |lease, profile| {
                let Some(input) = store.analysis_input(lease)? else {
                    return Ok(Preparation::Fail);
                };
                Ok(Preparation::Send(Call::Analysis {
                    profile,
                    prompt: crate::analysis::prompt(&input.fields, input.feedback.as_ref()),
                    signature: input.signature,
                    provider_version: resolved
                        .get()
                        .and_then(|result| result.as_ref().ok())
                        .and_then(|(_, version)| version.clone()),
                }))
            },
            settled,
        )
    }

    fn preferences(&self) -> Preferences {
        ai_backends::load(&self.directory).0
    }

    pub(crate) fn run(
        &self,
        library: &Arc<Writable>,
        claim: &Claim,
        cancel: &Cancel,
        original: impl Fn(&Lease, &Profile, &[PhotoFormat]) -> Result<Preparation, StoreError> + Sync,
    ) -> Option<Outcome> {
        let store = Jobs(library.clone());
        match store.pending_photos(claim) {
            Ok(false) => return None,
            Ok(true) => {}
            Err(StoreError::Rejected) => {
                return Some(Outcome::Interrupted(Interruption::NotRunning));
            }
            Err(StoreError::Unavailable) => return Some(Outcome::LibraryLost),
        }
        let preferences = self.preferences();
        let unavailable = WaitReason::Unknown(Unknown::ObservationFailed);
        let evidence = std::sync::Mutex::new(std::collections::BTreeMap::new());
        let support = |profile: &Profile| {
            let observed = self.support(profile);
            let result = observed.support;
            evidence.lock().unwrap().insert(profile.task, observed);
            result
        };
        let resolver = |task| {
            let frozen = store
                .photo_profile(claim, task, None)
                .map_err(|_| unavailable)?;
            if let Some(frozen) = frozen {
                let profile = decode(&frozen).ok_or(unavailable)?;
                return ai::dispatch_profile(
                    Some(&profile),
                    &preferences,
                    task,
                    support,
                    ai::ENABLED_TASKS,
                );
            }
            let profile =
                ai::dispatch_profile(None, &preferences, task, support, ai::ENABLED_TASKS)?;
            let saved = store
                .photo_profile(claim, task, Some(&encode(&profile)))
                .map_err(|_| unavailable)?;
            let saved = saved.as_deref().and_then(decode).ok_or(unavailable)?;
            if saved == profile {
                Ok(saved)
            } else {
                ai::dispatch_profile(Some(&saved), &preferences, task, support, ai::ENABLED_TASKS)
            }
        };
        Dispatcher {
            store: &store,
            provider: &RunProvider {
                service: self,
                cancel,
            },
            clock: &SystemClock,
            profile: &resolver,
            default_limit: preferences.call_limit,
            throttle: preferences.throttle,
            cancel,
        }
        .run_prepared(claim, |lease, profile| {
            let (formats, version) = evidence
                .lock()
                .unwrap()
                .get(&profile.task)
                .map(|entry| (entry.formats.clone(), entry.version.clone()))
                .ok_or(StoreError::Unavailable)?;
            let mut prepared = original(lease, &profile, &formats)?;
            if let Preparation::Send(Call::Photo {
                provider_version, ..
            }) = &mut prepared
            {
                *provider_version = version;
            }
            Ok(prepared)
        })
    }
}

fn backend(profile: &Profile) -> Backend {
    Backend {
        id: profile.backend.clone(),
        alias: String::new(),
        kind: profile.kind,
        revision: profile.revision,
        profile_home: profile.profile_home.clone(),
        endpoint: profile.endpoint.clone(),
        think: profile.think,
        grants: profile.grants,
    }
}

fn encode(profile: &Profile) -> String {
    json!({
        "task": profile.task.id(), "backend": profile.backend, "revision": profile.revision,
        "kind": profile.kind.code(), "home": profile.profile_home, "endpoint": profile.endpoint,
        "think": profile.think, "model": profile.model, "effort": profile.effort.map(Effort::code),
        "read_files": profile.grants.read_files, "run_commands": profile.grants.run_commands,
    })
    .to_string()
}

fn decode(value: &str) -> Option<Profile> {
    let value: Value = serde_json::from_str(value).ok()?;
    let text = |key: &str| value[key].as_str().map(str::to_owned);
    Some(Profile {
        task: Task::parse(value["task"].as_str()?)?,
        backend: text("backend")?,
        revision: value["revision"].as_u64()?,
        kind: Kind::parse(value["kind"].as_str()?)?,
        profile_home: text("home")?,
        endpoint: text("endpoint")?,
        think: value["think"].as_bool()?,
        model: text("model")?,
        effort: value["effort"].as_str().and_then(Effort::parse),
        grants: Grants {
            read_files: value["read_files"].as_bool()?,
            run_commands: value["run_commands"].as_bool()?,
        },
    })
}

pub(crate) fn prepare(
    path: &std::path::Path,
    profile: &Profile,
    formats: &[PhotoFormat],
) -> Preparation {
    media::render_original(path, formats, profile.kind).map_or(Preparation::Fail, |photo| {
        Preparation::Send(Call::Photo {
            profile: profile.clone(),
            bytes: photo.bytes,
            media_type: photo.format.mime(),
            dimensions: photo.dimensions,
            metadata: Box::new(photo.metadata),
            provider_version: None,
        })
    })
}

fn prompt(metadata: &OriginalPhotoMetadata) -> String {
    let base = &PROMPT.template;
    match metadata.capture_date.as_deref() {
        Some(date) => {
            let note = &PROMPT.sections["capture_date"].template;
            format!(
                "{base}\n{}",
                crate::prompts::render(note, &[("date", date)])
            )
        }
        None => base.clone(),
    }
}

fn validated(text: &str, title: bool) -> Option<&str> {
    let text = text.trim();
    let limit = if title {
        TITLE_LIMIT
    } else {
        DESCRIPTION_LIMIT
    };
    if text.is_empty()
        || text.chars().count() > limit
        || (title && text.contains(['\u{2028}', '\u{2029}']))
        || text
            .chars()
            .any(|c| c.is_control() && (title || !matches!(c, '\n' | '\r' | '\t')))
    {
        return None;
    }
    Some(text)
}

/// The validated title and description of a reply. Text replies may wrap the
/// object in a code fence.
fn texts(answer: &alt_ai::Outcome, schema: bool) -> Option<(String, String)> {
    let fields = if schema {
        serde_json::from_value(answer.structured.clone()?).ok()?
    } else {
        parse_photo_reply(&answer.text)?
    };
    Some((
        validated(&fields.title, true)?.to_owned(),
        validated(&fields.description, false)?.to_owned(),
    ))
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct PhotoTexts {
    title: String,
    description: String,
}

fn parse_photo_reply(reply: &str) -> Option<PhotoTexts> {
    if reply.len() > MAX_REPLY_BYTES {
        return None;
    }
    let reply = reply.trim();
    let json = if reply.starts_with("```") {
        let (opening, rest) = reply.split_once('\n')?;
        let (content, closing) = rest.rsplit_once('\n')?;
        if !matches!(opening.trim_end(), "```" | "```json") || closing.trim() != "```" {
            return None;
        }
        content
    } else {
        reply
    };
    serde_json::from_str(json).ok()
}

struct RunProvider<'a> {
    service: &'a Service,
    cancel: &'a Cancel,
}

impl Provider for RunProvider<'_> {
    fn send(&self, _attempt: &Attempt, call: &Call) -> Reply {
        if self.cancel.is_set() {
            return Reply::Unsent;
        }
        self.service.send(call, self.cancel)
    }
}

impl Service {
    fn send(&self, call: &Call, cancel: &Cancel) -> Reply {
        #[cfg(test)]
        if let Some(fixture) = self.fixture {
            return fixture(call);
        }
        let Some(host) = &self.host else {
            return Reply::UnsentPermanent;
        };
        if let Call::Analysis {
            profile,
            prompt,
            signature,
            provider_version,
        } = call
        {
            let Some(Shape::Text { schema }) = profile.task.shape(profile.kind) else {
                return Reply::UnsentPermanent;
            };
            let backend = backend(profile);
            let mut request = Request::text(prompt);
            request.options = ai_backends::task_options(&backend, profile.effort, profile.task);
            if schema {
                request.output = OutputMode::JsonSchema(crate::analysis::schema());
            }
            return self.request(host, profile, request, cancel, 120, |answer| {
                let reply = if schema {
                    answer.structured.map(|value| value.to_string()).unwrap_or_default()
                } else {
                    answer.text
                };
                Reply::Answer(json!({"signature": signature, "reply": if reply.len() <= crate::analysis::MAX_REPLY_BYTES { &reply } else { "" },
                    "backend": profile.kind.code(), "model": answer.effective_model.as_ref().unwrap_or(&profile.model),
                    "provider_version": provider_version}).to_string())
            });
        }
        let Call::Photo {
            profile,
            bytes,
            media_type,
            dimensions,
            metadata,
            provider_version,
        } = call
        else {
            return Reply::UnsentPermanent;
        };
        let Some(Shape::Image { schema, .. }) = profile.task.shape(profile.kind) else {
            return Reply::UnsentPermanent;
        };
        let sent_digest = Digest::of(bytes).to_string();
        // Preparation already validated the container against the connector.
        let image = Part::Image {
            media_type: (*media_type).into(),
            bytes: bytes.clone(),
        };
        let backend = backend(profile);
        let mut request = Request::text(prompt(metadata));
        request.messages[0].parts.push(image);
        request.options = ai_backends::task_options(&backend, profile.effort, profile.task);
        if schema {
            request.output = OutputMode::JsonSchema(json!({
                "type": "object",
                "properties": { "title": { "type": "string" }, "description": { "type": "string" } },
                "required": ["title", "description"], "additionalProperties": false
            }));
        }
        self.request(host, profile, request, cancel, 300, |answer| {
            let Some((title, description)) = texts(&answer, schema) else {
                return Reply::Failed { retry: true };
            };
            let mut result = json!({
                "title": title, "description": description, "language": "en", "backend": profile.kind.code(),
                "model": answer.effective_model.as_ref().unwrap_or(&profile.model),
                "backend_revision": profile.revision, "connector_version": "5.4.0",
                "prompt_version": PROMPT.version, "schema_version": SCHEMA_VERSION,
                "preparation_version": PREPARATION_VERSION, "image_digest": sent_digest, "mime": media_type,
                "width": dimensions[0], "height": dimensions[1],
                "original_format": metadata.format, "original_capture_date": metadata.capture_date,
                "original_capture_ms": metadata.capture_ms,
                "original_capture_local_time": metadata.capture_local_time,
                "original_camera_latitude": metadata.camera_place.map(|place| place.latitude),
                "original_camera_longitude": metadata.camera_place.map(|place| place.longitude),
                "original_camera_altitude": metadata.camera_place.and_then(|place| place.altitude),
            });
            if let Some(version) = provider_version {
                result["provider_version"] = json!(version);
            }
            Reply::Answer(result.to_string())
        })
    }

    fn request(
        &self,
        host: &Host,
        profile: &Profile,
        request: Request,
        cancel: &Cancel,
        seconds: u64,
        response: impl FnOnce(alt_ai::Outcome) -> Reply,
    ) -> Reply {
        self.runtime.block_on(async {
            let backend = backend(profile);
            let connector_profile = host.task_profile(&backend, &profile.model, profile.task);
            let trace = CallTrace::inference(host, &backend, profile.task.id(), &request);
            let operation = match self.client.run(connector_profile, request).await {
                Ok(operation) => operation,
                Err(error) => {
                    trace.rejected(&error);
                    return if error == Error::QueueFull {
                        Reply::Unsent
                    } else {
                        Reply::UnsentPermanent
                    };
                }
            };
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(seconds);
            let answer = loop {
                match tokio::time::timeout(
                    std::time::Duration::from_millis(150),
                    operation.result(),
                )
                .await
                {
                    Ok(answer) => break answer,
                    Err(_) if cancel.is_set() || std::time::Instant::now() >= deadline => {
                        operation.cancel().await;
                        break operation.result().await;
                    }
                    Err(_) => {}
                }
            };
            trace.outcome(&answer);
            match answer.status {
                FinalStatus::Completed => {}
                FinalStatus::Rejected
                    if answer.diagnostics.contains(&Diagnostic::QueueDeadline) =>
                {
                    return Reply::Unsent;
                }
                FinalStatus::Rejected => return Reply::UnsentPermanent,
                FinalStatus::Refused => return Reply::Failed { retry: false },
                _ => return Reply::Unknown,
            }
            response(answer)
        })
    }
}

pub(crate) fn write_original(
    library: &Writable,
    bytes: &[u8],
) -> Result<crate::local_library::Staged, Failure> {
    use std::io::Write;
    let mut staged = library.stage("image")?;
    staged.write_all(bytes).map_err(|_| Failure::Storage)?;
    Ok(staged)
}

pub(crate) fn describe_slide(
    library: &Arc<Writable>,
    viewer: &(impl agentic_graph_rag_core::update::ViewerSource + Sync + ?Sized),
    request: &agentic_graph_rag_core::update::Request<'_>,
    item: &agentic_graph_rag_core::update::VerifiedItem,
    original: Option<&[u8]>,
) -> Result<(), agentic_graph_rag_core::update::Stop> {
    use agentic_graph_rag_core::update::{STORED_PHOTO_LIMIT, Stop};

    let Some(service) = &library.photos else {
        return Ok(());
    };
    let reacquired = std::sync::OnceLock::new();
    let jobs = Jobs(library.clone());
    let outcome = library
        .retry_blocked_place(request.claim, request.cancel)
        .or_else(|| {
            service.run(
                library,
                request.claim,
                request.cancel,
                |lease, profile, formats| {
                    if jobs.photo_position(lease)? != Some(request.step) {
                        return Ok(Preparation::Fail);
                    }
                    let bytes = original.map_or_else(
                        || {
                            reacquired
                                .get_or_init(|| {
                                    viewer.verify(request, item)?.require_page(item)?;
                                    let bytes = viewer.download(request, item)?;
                                    viewer.verify(request, item)?.require_page(item)?;
                                    Ok(bytes)
                                })
                                .as_ref()
                                .map(Vec::as_slice)
                                .map_err(|reason: &Stop| *reason)
                        },
                        Ok,
                    );
                    let bytes = match bytes {
                        Ok(bytes) => bytes,
                        Err(Stop::Viewer(reason)) => {
                            return Ok(Preparation::Stop(Outcome::UpdateInterrupted(reason)));
                        }
                        Err(Stop::NotRunning) => {
                            return Ok(Preparation::Stop(Outcome::Interrupted(
                                Interruption::NotRunning,
                            )));
                        }
                        Err(Stop::Storage) => return Ok(Preparation::Stop(Outcome::Storage)),
                        Err(_) => return Ok(Preparation::Stop(Outcome::LibraryLost)),
                    };
                    if bytes.is_empty()
                        || bytes.len() > STORED_PHOTO_LIMIT
                        || Digest::of(bytes).to_string() != lease.revision
                    {
                        return Ok(Preparation::Fail);
                    }
                    let file = match write_original(library, bytes) {
                        Ok(file) => file,
                        Err(_) => return Ok(Preparation::Stop(Outcome::Storage)),
                    };
                    Ok(prepare(file.path(), profile, formats))
                },
            )
        });
    let outcome = match outcome {
        None | Some(Outcome::Finished) | Some(Outcome::Waiting(_) | Outcome::CallLimit) => library
            .settle_places(request.claim, request.cancel)
            .or(outcome),
        _ => outcome,
    };
    match outcome {
        None | Some(Outcome::Finished) => Ok(()),
        Some(Outcome::Interrupted(_)) => Err(Stop::NotRunning),
        Some(Outcome::UpdateInterrupted(reason)) => Err(Stop::Viewer(reason)),
        // Only a removal job reports a changing library.
        Some(Outcome::Storage | Outcome::LibraryChanged) => Err(Stop::Storage),
        Some(Outcome::LibraryLost) => Err(Stop::LibraryLost),
        Some(Outcome::CallLimit) => Err(Stop::CallLimit),
        Some(Outcome::Waiting(reason)) => Err(Stop::Waiting(reason)),
        Some(Outcome::Place(reason)) => Err(Stop::Place(reason)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn photo_prompts_use_the_capture_date_and_keep_coordinates_local() {
        let metadata = OriginalPhotoMetadata {
            capture_date: Some("2026-05-04".to_owned()),
            camera_place: agentic_graph_rag_core::import::Place::new(-33.5, 126.5, None),
            ..OriginalPhotoMetadata::default()
        };
        let message = prompt(&metadata);
        assert!(message.contains("2026-05-04"));
        assert!(!message.contains("126.5"));
        assert!(!message.contains("-33.5"));
        assert!(!prompt(&OriginalPhotoMetadata::default()).contains("records a capture date"));
    }

    #[test]
    fn validates_photo_text_before_staging() {
        assert_eq!(validated(" 海尔 (Haier) ", true), Some("海尔 (Haier)"));
        assert_eq!(validated("\n ", false), None);
        assert_eq!(validated("One title\nAnother title", true), None);
        assert_eq!(validated("One title\u{2028}Another title", true), None);
        assert_eq!(validated("Photo\0caption", false), None);
        assert_eq!(validated(&"字".repeat(DESCRIPTION_LIMIT + 1), false), None);
    }

    #[test]
    fn accepts_only_a_complete_photo_reply_object() {
        let object = r#"{"title":"Kayak","description":"A red kayak."}"#;
        for reply in [object.to_owned(), format!("```json\r\n{object}\r\n```")] {
            assert_eq!(parse_photo_reply(&reply).unwrap().title, "Kayak");
        }
        for reply in [
            format!("Here is the result: {object}"),
            format!("```json\n{object}"),
            format!("{object}\nHere is more text"),
            r#"{"title":"Kayak","title":"Canoe","description":"A red kayak."}"#.to_owned(),
            r#"{"title":"Kayak","description":"A red kayak.","extra":true}"#.to_owned(),
            format!("{object}{}", " ".repeat(MAX_REPLY_BYTES)),
        ] {
            assert!(parse_photo_reply(&reply).is_none());
        }
    }
}
