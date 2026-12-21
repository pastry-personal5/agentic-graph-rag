//! Qualified AI profiles and the common provider request lifecycle.
use crate::{
    backends::{self as ai_backends, CallTrace, Host, TaskSupport},
    preferences,
};
use agr_domain::{
    ai::{
        self, Backend, Effort, Grants, Kind, Preferences, Profile, ProfileSnapshots, Shape, Task,
        Unknown,
    },
    evidence,
    import::Digest,
    jobs::{
        Cancel,
        tasks::{Attempt, Call, Provider, Reply},
    },
    media::PhotoFormat,
    photo_text::{self, PREPARATION_VERSION, PROMPT, SCHEMA_VERSION},
    video_text,
};
use agr_platform::app_log::AppLog;
use alt_ai::{Client, Diagnostic, Error, FinalStatus, OutputMode, Part, Request};
use serde_json::{Value, json};
use std::{
    io,
    path::PathBuf,
    sync::{Arc, Weak},
};
use tokio::runtime::Runtime;

pub struct Service {
    directory: PathBuf,
    host: Option<Host>,
    runtime: Runtime,
    client: Client,
    #[cfg(any(test, feature = "test-support"))]
    fixture: Option<fn(&Call) -> Reply>,
}

impl Service {
    pub fn new(directory: PathBuf, config: PathBuf, log: Weak<AppLog>) -> io::Result<Arc<Self>> {
        let host = Host::capture(&directory, config, log);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()?;
        let client = host.as_ref().map_or_else(Client::new, Host::client);
        Ok(Arc::new(Self {
            directory,
            host,
            runtime,
            client,
            #[cfg(any(test, feature = "test-support"))]
            fixture: None,
        }))
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn with_fixture(
        directory: PathBuf,
        config: PathBuf,
        fixture: fn(&Call) -> Reply,
    ) -> Arc<Self> {
        let mut service = Self::new(directory, config, Weak::new()).unwrap();
        Arc::get_mut(&mut service).unwrap().fixture = Some(fixture);
        service
    }

    pub fn support(&self, profile: &Profile) -> TaskSupport {
        #[cfg(any(test, feature = "test-support"))]
        if self.fixture.is_some() {
            let formats = match profile.task {
                Task::PhotoDescription => PhotoFormat::ALL.to_vec(),
                Task::VideoDescription => vec![PhotoFormat::Png],
                _ => Vec::new(),
            };
            return TaskSupport {
                support: agr_domain::ai::Support::Supported,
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

    pub fn preferences(&self) -> Preferences {
        preferences::load(&self.directory).0
    }

    pub fn provider<'a>(&'a self, cancel: &'a Cancel) -> impl Provider + 'a {
        RunProvider {
            service: self,
            cancel,
        }
    }

    /// The qualified profile for `task` under the current preferences.
    fn qualified(&self, task: Task) -> Option<Profile> {
        ai::dispatch_profile(
            None,
            &self.preferences(),
            task,
            |profile| self.support(profile).support,
            ai::ENABLED_TASKS,
        )
        .ok()
    }
}

// Computed without holding the library write lock.
impl ProfileSnapshots for Service {
    fn describe_snapshot(&self) -> Option<String> {
        self.qualified(Task::PhotoDescription)
            .map(|profile| encode(&profile))
    }

    fn analysis_snapshot(&self) -> Option<String> {
        self.qualified(Task::BuildTriples)
            .map(|profile| encode(&profile))
    }

    fn analysis_metered(&self) -> Option<bool> {
        self.qualified(Task::BuildTriples)
            .map(|profile| profile.kind.spec().metered)
    }
}

/// Normalize an encoded photo to a container the connector accepts.
pub fn accept_photo(format: PhotoFormat, bytes: Vec<u8>) -> Option<Vec<u8>> {
    let part = match format {
        PhotoFormat::Webp => alt_ai::Part::webp(bytes),
        PhotoFormat::Png => alt_ai::Part::png(bytes),
        PhotoFormat::Jpeg => alt_ai::Part::jpeg(bytes),
    };
    match part.ok()? {
        alt_ai::Part::Image { bytes, .. } => Some(bytes),
        _ => None,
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

pub fn encode(profile: &Profile) -> String {
    json!({
        "task": profile.task.id(), "backend": profile.backend, "revision": profile.revision,
        "kind": profile.kind.code(), "home": profile.profile_home, "endpoint": profile.endpoint,
        "think": profile.think, "model": profile.model, "effort": profile.effort.map(Effort::code),
        "read_files": profile.grants.read_files, "run_commands": profile.grants.run_commands,
    })
    .to_string()
}

pub fn decode(value: &str) -> Option<Profile> {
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

struct RunProvider<'a> {
    service: &'a Service,
    cancel: &'a Cancel,
}

impl Provider for RunProvider<'_> {
    fn send(&self, attempt: &Attempt, call: &Call) -> Reply {
        self.send_traced(attempt, call).0
    }

    fn send_traced(&self, _attempt: &Attempt, call: &Call) -> (Reply, Option<u64>) {
        if self.cancel.is_set() {
            return (Reply::Unsent, None);
        }
        self.service.send(call, self.cancel)
    }
}

impl Service {
    fn send(&self, call: &Call, cancel: &Cancel) -> (Reply, Option<u64>) {
        #[cfg(any(test, feature = "test-support"))]
        if let Some(fixture) = self.fixture {
            return (fixture(call), None);
        }
        let Some(host) = &self.host else {
            return (Reply::UnsentPermanent, None);
        };
        if let Call::Analysis {
            profile,
            prompt,
            signature,
            provider_version,
        } = call
        {
            let Some(Shape::Text { schema }) = profile.task.shape(profile.kind) else {
                return (Reply::UnsentPermanent, None);
            };
            let backend = backend(profile);
            let mut request = Request::text(prompt);
            request.options = ai_backends::task_options(&backend, profile.effort, profile.task);
            if schema {
                request.output = OutputMode::JsonSchema(evidence::schema());
            }
            return self.request(host, profile, request, cancel, 120, |answer| {
                let reply_source = if schema {
                    if answer.structured.is_some() { "structured" } else { "structured_missing" }
                } else {
                    "text"
                };
                let reply = if schema {
                    answer.structured.map(|value| value.to_string()).unwrap_or_default()
                } else {
                    answer.text
                };
                Reply::Answer(json!({"signature": signature, "reply": if reply.len() <= evidence::MAX_REPLY_BYTES { &reply } else { "" },
                    "reply_source": reply_source, "reply_bytes": reply.len(),
                    "backend": profile.kind.code(), "model": answer.effective_model.as_ref().unwrap_or(&profile.model),
                    "provider_version": provider_version}).to_string())
            });
        }
        if let Call::Frame {
            profile,
            png,
            dimensions,
            ordinal,
            offset,
            provider_version,
        } = call
        {
            return self.send_frame(
                host,
                profile,
                png,
                *dimensions,
                *ordinal,
                *offset,
                provider_version,
                cancel,
            );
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
            return (Reply::UnsentPermanent, None);
        };
        let Some(Shape::Image { schema, .. }) = profile.task.shape(profile.kind) else {
            return (Reply::UnsentPermanent, None);
        };
        let sent_digest = Digest::of(bytes).to_string();
        // Preparation already validated the container against the connector.
        let image = Part::Image {
            media_type: (*media_type).into(),
            bytes: bytes.clone(),
        };
        let backend = backend(profile);
        let mut request = Request::text(photo_text::prompt(metadata));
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

    /// One frame request: the prompt with the elapsed offset, then the PNG.
    /// The worker binds the reply to the frame it sent.
    #[allow(clippy::too_many_arguments)]
    fn send_frame(
        &self,
        host: &Host,
        profile: &Profile,
        png: &[u8],
        dimensions: [usize; 2],
        ordinal: u32,
        offset: agr_domain::media::Offset,
        provider_version: &Option<String>,
        cancel: &Cancel,
    ) -> (Reply, Option<u64>) {
        let Some(Shape::Image {
            media_type,
            schema: false,
        }) = profile.task.shape(profile.kind)
        else {
            return (Reply::UnsentPermanent, None);
        };
        let backend = backend(profile);
        let mut request = Request::text(video_text::prompt(offset));
        request.messages[0].parts.push(Part::Image {
            media_type: media_type.into(),
            bytes: png.to_vec(),
        });
        request.options = ai_backends::task_options(&backend, profile.effort, profile.task);
        let digest = Digest::of(png).to_string();
        self.request(host, profile, request, cancel, 300, |answer| {
            let Some((title, observation)) = video_text::frame_texts(&answer.text) else {
                return Reply::Failed { retry: true };
            };
            Reply::Answer(
                json!({
                    "title": title, "observation": observation, "ordinal": ordinal,
                    "offset_value": offset.value, "offset_timescale": offset.timescale,
                    "language": "en", "backend": profile.kind.code(),
                    "model": answer.effective_model.as_ref().unwrap_or(&profile.model),
                    "backend_revision": profile.revision, "connector_version": "5.4.0",
                    "provider_version": provider_version,
                    "prompt_version": video_text::PROMPT.version,
                    "schema_version": video_text::SCHEMA_VERSION,
                    "preparation_version": video_text::PREPARATION_VERSION,
                    "sampling_version": agr_domain::media::SAMPLING_VERSION,
                    "image_digest": digest, "mime": media_type,
                    "width": dimensions[0], "height": dimensions[1],
                })
                .to_string(),
            )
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
    ) -> (Reply, Option<u64>) {
        let mut call_id = None;
        let reply = self.runtime.block_on(async {
            let backend = backend(profile);
            let connector_profile = host.task_profile(&backend, &profile.model, profile.task);
            let trace = CallTrace::inference(host, &backend, profile.task.id(), &request);
            call_id = trace.id();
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
        });
        (reply, call_id)
    }
}

/// The validated title and description of a reply.
fn texts(answer: &alt_ai::Outcome, schema: bool) -> Option<(String, String)> {
    photo_text::texts(answer.structured.as_ref(), &answer.text, schema)
}

impl Service {
    /// Ask uses the saved answer assignment with a fresh zero-grant invocation.
    pub fn question_profile(&self) -> Option<Profile> {
        let mut profile = ai::candidate(&self.preferences(), Task::Answer).ok()?;
        profile.grants = Grants::default();
        (self.support(&profile).support == ai::Support::Supported).then_some(profile)
    }

    /// A question call has no job lease. The workflow records its durable
    /// question attempt before calling this method and settles the outcome.
    pub fn question(
        &self,
        profile: &Profile,
        prompt: &str,
        stage: &str,
        cancel: &Cancel,
        seconds: u64,
        mut delta: impl FnMut(&str),
    ) -> Reply {
        if cancel.is_set() || prompt.len() > agr_domain::ask::MAX_INPUT_BYTES {
            return Reply::Unsent;
        }
        let Some(current) = self.question_profile() else {
            return Reply::UnsentPermanent;
        };
        if encode(profile) != encode(&current) || profile.task != Task::Answer {
            return Reply::UnsentPermanent;
        }
        let Some(host) = &self.host else {
            return Reply::UnsentPermanent;
        };
        let backend = backend(profile);
        let mut request = Request::text(prompt);
        request.options = ai_backends::task_options(&backend, profile.effort, profile.task);
        let structured = stage == "plan"
            && backend.kind.spec().schema
            && self.runtime.block_on(ai_backends::ask_schema_supported(
                &self.client,
                host,
                &backend,
                &profile.model,
                profile.effort,
            ));
        if structured {
            request.output = OutputMode::JsonSchema(agr_domain::ask::plan_schema());
        }
        if cancel.is_set() {
            return Reply::Unsent;
        }
        self.runtime.block_on(async {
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
            let mut events = operation.events().ok();
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(seconds);
            let mut received = 0usize;
            let answer = loop {
                if cancel.is_set() || std::time::Instant::now() >= deadline {
                    operation.cancel().await;
                    break operation.result().await;
                }
                if let Some(stream) = &mut events {
                    match tokio::time::timeout(std::time::Duration::from_millis(100), stream.recv())
                        .await
                    {
                        Ok(Some(alt_ai::Event::Text(text))) => {
                            received = received.saturating_add(text.len());
                            if received <= agr_domain::ask::MAX_REPLY_BYTES {
                                delta(&text);
                            }
                        }
                        Ok(None) => events = None,
                        _ => {}
                    }
                }
                if let Ok(result) =
                    tokio::time::timeout(std::time::Duration::from_millis(10), operation.result())
                        .await
                {
                    break result;
                }
            };
            trace.outcome(&answer);
            match answer.status {
                FinalStatus::Completed => {
                    let text = if structured {
                        answer
                            .structured
                            .map(|value| value.to_string())
                            .unwrap_or_default()
                    } else {
                        answer.text
                    };
                    if text.len() <= agr_domain::ask::MAX_REPLY_BYTES {
                        Reply::Answer(text)
                    } else {
                        Reply::Failed { retry: false }
                    }
                }
                FinalStatus::Rejected
                    if answer.diagnostics.contains(&Diagnostic::QueueDeadline) =>
                {
                    Reply::Unsent
                }
                FinalStatus::Rejected => Reply::UnsentPermanent,
                FinalStatus::Refused => Reply::Failed { retry: false },
                _ => Reply::Unknown,
            }
        })
    }
}

#[cfg(test)]
mod ask_tests {
    use super::*;
    use agr_platform::testing::TempDirectory;

    #[test]
    fn answer_assignment_is_tools_off_and_removed_assignment_cannot_dispatch() {
        let directory = TempDirectory::new();
        let mut saved = Preferences::default();
        let mut backend = Backend::new("ask-fixture".into(), Kind::Codex);
        backend.alias = "ask-fixture".into();
        backend.grants = Grants::default().with_run_commands(true);
        saved.put_backend(backend.clone());
        saved.assign(Task::Answer, &backend.id);
        saved.set_model(Task::Answer, "fixture-model", None);
        preferences::save(&directory.0, &saved, preferences::FileState::Ready).unwrap();
        let service = Service::with_fixture(
            directory.0.clone(),
            directory.0.join("global_config.yaml"),
            |_| panic!("no model dispatch expected"),
        );
        let profile = service.question_profile().unwrap();
        assert_eq!(profile.grants, Grants::default());
        assert_eq!(
            service.preferences().backend(&backend.id).unwrap().grants,
            backend.grants
        );
        saved.remove_backend(&backend.id);
        preferences::save(&directory.0, &saved, preferences::FileState::Ready).unwrap();
        assert!(service.question_profile().is_none());
        assert!(matches!(
            service.question(
                &profile,
                "fixture question",
                "plan",
                &Cancel::default(),
                1,
                |_| {}
            ),
            Reply::UnsentPermanent
        ));
    }
}
