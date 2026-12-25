//! Qualified AI profiles and the common provider request lifecycle.
use crate::{
    backends::{self as ai_backends, CallTrace, Host, TaskSupport},
    exchanges::{self, payload},
    preferences,
};
use agr_domain::{
    ai::{
        self, Backend, Effort, Grants, Kind, Preferences, Profile, ProfileSnapshots, Shape, Task,
        Unknown,
    },
    concepts, evidence,
    exchanges::{Context, Sink},
    import::Digest,
    jobs::{
        Cancel,
        tasks::{Attempt, Call, Lease, Provider, Reply},
    },
    media::PhotoFormat,
    photo_text::{self, PROMPT, SCHEMA_VERSION},
    review, video_text,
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
    pub exchanges: Arc<exchanges::Store>,
    #[cfg(any(test, feature = "test-support"))]
    fixture: Option<fn(&Call) -> Reply>,
}

impl Service {
    pub fn new(directory: PathBuf, config: PathBuf, log: Weak<AppLog>) -> io::Result<Arc<Self>> {
        let host = Host::capture(&directory, config, log.clone());
        let exchanges = exchanges::Store::start(directory.clone(), log);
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
            exchanges,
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
                &[(
                    profile.task,
                    effective_effort(profile),
                    profile.effort_explicit == Some(true),
                )],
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

    pub fn provider<'a>(&'a self, library: &'a str, cancel: &'a Cancel) -> impl Provider + 'a {
        RunProvider {
            service: self,
            library,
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

    fn video_snapshot(&self) -> Option<String> {
        self.qualified(Task::VideoDescription)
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

    fn review_snapshot(&self) -> Option<String> {
        self.qualified(Task::ReviewTriples)
            .map(|profile| encode(&profile))
    }

    fn review_metered(&self) -> Option<bool> {
        self.qualified(Task::ReviewTriples)
            .map(|profile| profile.kind.spec().metered)
    }

    fn concepts_snapshot(&self) -> Option<String> {
        self.qualified(Task::PlaceConcepts)
            .map(|profile| encode(&profile))
    }

    fn concepts_metered(&self) -> Option<bool> {
        self.qualified(Task::PlaceConcepts)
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

pub(crate) fn effective_effort(profile: &Profile) -> Option<Effort> {
    if profile.kind == Kind::Ollama && profile.effort_explicit != Some(true) {
        None
    } else {
        profile.effort.clone()
    }
}

pub fn encode(profile: &Profile) -> String {
    let mut value = json!({
        "task": profile.task.id(), "backend": profile.backend, "revision": profile.revision,
        "kind": profile.kind.code(), "home": profile.profile_home, "endpoint": profile.endpoint,
        "think": profile.think, "model": profile.model, "effort": profile.effort.as_ref().map(Effort::code),
        "read_files": profile.grants.read_files, "run_commands": profile.grants.run_commands,
    });
    if let Some(explicit) = profile.effort_explicit {
        value["version"] = json!(1);
        value["effort_explicit"] = json!(explicit);
    }
    value.to_string()
}

pub fn decode(value: &str) -> Option<Profile> {
    let value: Value = serde_json::from_str(value).ok()?;
    let text = |key: &str| value[key].as_str().map(str::to_owned);
    let effort_explicit = match value.get("version") {
        None => None,
        Some(version) if version.as_u64() == Some(1) => Some(value["effort_explicit"].as_bool()?),
        _ => return None,
    };
    let effort = match &value["effort"] {
        Value::Null => None,
        Value::String(code) => Some(Effort::parse(code)?),
        _ => return None,
    };
    Some(Profile {
        task: Task::parse(value["task"].as_str()?)?,
        backend: text("backend")?,
        revision: value["revision"].as_u64()?,
        kind: Kind::parse(value["kind"].as_str()?)?,
        profile_home: text("home")?,
        endpoint: text("endpoint")?,
        think: value["think"].as_bool()?,
        model: text("model")?,
        effort,
        effort_explicit,
        grants: Grants {
            read_files: value["read_files"].as_bool()?,
            run_commands: value["run_commands"].as_bool()?,
        },
    })
}

struct RunProvider<'a> {
    service: &'a Service,
    library: &'a str,
    cancel: &'a Cancel,
}

impl RunProvider<'_> {
    fn context(&self, lease: &Lease, attempt: Option<&str>) -> Context {
        Context {
            library: self.library.into(),
            // Removing an item closes every run that sent its text. A review or
            // batch goes on without it, so each attempt is its own run.
            run: match attempt {
                Some(attempt)
                    if matches!(
                        lease.task.category,
                        Task::ReviewTriples | Task::PlaceConcepts
                    ) =>
                {
                    attempt.into()
                }
                _ => lease.task.key(),
            },
            attempt: attempt.map(str::to_owned),
            stage: lease.task.category.id().into(),
            job: Some(lease.task.job_id.clone()),
            item: Some(lease.task.item.clone()),
            media: Vec::new(),
            binding: json!({"revision":lease.revision,"generation":lease.generation}),
        }
    }
}

impl Provider for RunProvider<'_> {
    fn send(&self, attempt: &Attempt, call: &Call) -> Reply {
        let context = Context {
            library: self.library.into(),
            run: attempt.task.clone(),
            attempt: Some(attempt.id.clone()),
            stage: "task".into(),
            job: Some(attempt.job_id.clone()),
            item: attempt.task.split('|').nth(1).map(str::to_owned),
            media: Vec::new(),
            binding: json!({"revision":attempt.revision}),
        };
        self.service.send(&context, call, self.cancel).0
    }

    fn send_leased(&self, lease: &Lease, attempt: &Attempt, call: &Call) -> (Reply, Option<u64>) {
        if self.cancel.is_set() {
            return (Reply::Unsent, None);
        }
        let mut context = self.context(lease, Some(&attempt.id));
        if let Call::Analysis { evidence, pass, .. } = call {
            context.media = evidence.iter().map(|field| field.media.clone()).collect();
            context.stage = pass.stage().into();
        }
        if let Call::Review { request, .. } = call {
            context.media = request
                .inputs
                .iter()
                .map(|input| input.media.clone())
                .collect();
        }
        if let Call::Concepts { media, .. } = call {
            context.media = media.clone();
        }
        self.service.send(&context, call, self.cancel)
    }

    fn ready(&self) -> bool {
        self.service.exchanges.ready()
    }
    fn decision(&self, lease: &Lease, attempt: Option<&str>, stage: &str) {
        let context = self.context(lease, attempt);
        let (key, kind) = match (attempt, stage) {
            (Some(id), "used" | "used_without_result" | "released") => {
                (format!("settlement:{id}"), "settlement")
            }
            _ => (
                format!(
                    "{}:{}:{}",
                    lease.generation,
                    attempt.unwrap_or("local"),
                    stage
                ),
                stage,
            ),
        };
        self.service.exchanges.event(
            &context,
            &key,
            kind,
            &json!({
                "state":stage,"generation":lease.generation,"revision":lease.revision,"attempt":attempt
            }),
        );
    }

    fn slept(&self, lease: &Lease, attempt: &str, time: std::time::Duration) {
        self.service.exchanges.event(
            &self.context(lease, Some(attempt)),
            &format!("slept:{attempt}"),
            "slept",
            &json!({"ms": time.as_millis() as u64}),
        );
    }
}

impl Service {
    fn send(&self, context: &Context, call: &Call, cancel: &Cancel) -> (Reply, Option<u64>) {
        let host = self.host.as_ref();
        if let Call::Analysis {
            profile,
            prompt,
            signature,
            pass,
            provider_version,
            ..
        } = call
        {
            let Some(Shape::Text { schema }) = profile.task.shape(profile.kind) else {
                return (Reply::UnsentPermanent, None);
            };
            let backend = backend(profile);
            let mut request = Request::text(prompt);
            request.options = ai_backends::task_options(
                &backend,
                &profile.model,
                effective_effort(profile),
                profile.task,
            );
            if schema {
                request.output = OutputMode::JsonSchema(pass.schema());
            }
            return self.request(host, profile, request, cancel, 120, (context,call), |answer| {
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
                    "provider_version": provider_version, "connector_version": crate::CONNECTOR_VERSION}).to_string())
            });
        }
        if let Call::Concepts {
            profile,
            prompt,
            numbers,
            media,
            ..
        } = call
        {
            let Some(Shape::Text { schema }) = profile.task.shape(profile.kind) else {
                return (Reply::UnsentPermanent, None);
            };
            let mut request = Request::text(prompt);
            request.options = ai_backends::task_options(
                &backend(profile),
                &profile.model,
                effective_effort(profile),
                profile.task,
            );
            if schema {
                request.output = OutputMode::JsonSchema(concepts::schema());
            }
            // The library checks the reply, so it can ask for a repair.
            return self.request(
                host,
                profile,
                request,
                cancel,
                300,
                (context, call),
                |answer| {
                    let reply = if schema {
                        answer
                            .structured
                            .map(|value| value.to_string())
                            .unwrap_or_default()
                    } else {
                        answer.text
                    };
                    let reply = if reply.len() <= evidence::MAX_REPLY_BYTES {
                        &reply
                    } else {
                        ""
                    };
                    Reply::Answer(
                        json!({"reply": reply, "numbers": numbers, "media": media}).to_string(),
                    )
                },
            );
        }
        if let Call::Frame {
            profile,
            png,
            dimensions,
            ordinal,
            offset,
            preparation_version,
            sampling_version,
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
                *preparation_version,
                *sampling_version,
                provider_version,
                cancel,
                (context, call),
            );
        }
        if let Call::Review {
            profile,
            jpeg,
            request: item,
            feedback,
            signature,
            provider_version,
        } = call
        {
            let Some(Shape::Image { media_type, schema }) = profile.task.shape(profile.kind) else {
                return (Reply::UnsentPermanent, None);
            };
            let feedback = feedback
                .as_ref()
                .map(|(reply, problems)| (reply.as_str(), problems.as_slice()));
            let mut request = Request::text(review::prompt(item, feedback));
            request.messages[0].parts.push(Part::Image {
                media_type: media_type.into(),
                bytes: jpeg.clone(),
            });
            request.options = ai_backends::task_options(
                &backend(profile),
                &profile.model,
                effective_effort(profile),
                profile.task,
            );
            if schema {
                request.output = OutputMode::JsonSchema(review::schema());
            }
            let digest = Digest::of(jpeg).to_string();
            // The worker validates the reply, so it can ask for a repair.
            return self.request(
                host,
                profile,
                request,
                cancel,
                300,
                (context, call),
                |answer| {
                    let reply = if schema {
                        answer
                            .structured
                            .map(|value| value.to_string())
                            .unwrap_or_default()
                    } else {
                        answer.text
                    };
                    Reply::Answer(
                    json!({
                        "signature": signature,
                        "reply": if reply.len() <= evidence::MAX_REPLY_BYTES { &reply } else { "" },
                        "backend": profile.kind.code(),
                        "model": answer.effective_model.as_ref().unwrap_or(&profile.model),
                        "backend_revision": profile.revision,
                        "connector_version": crate::CONNECTOR_VERSION,
                        "provider_version": provider_version,
                        "prompt_version": review::PROMPT.version,
                        "schema_version": review::SCHEMA_VERSION,
                        "image_digest": digest, "mime": media_type,
                        "width": item.dimensions[0], "height": item.dimensions[1],
                    })
                    .to_string(),
                )
                },
            );
        }
        let Call::Photo {
            profile,
            bytes,
            media_type,
            dimensions,
            metadata,
            preparation_version,
            provider_version,
            conversion: _,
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
        request.options = ai_backends::task_options(
            &backend,
            &profile.model,
            effective_effort(profile),
            profile.task,
        );
        if schema {
            request.output = OutputMode::JsonSchema(photo_text::schema());
        }
        self.request(host, profile, request, cancel, 300, (context,call), |answer| {
            let Some((title, description)) = texts(&answer, schema) else {
                return Reply::Failed { retry: true };
            };
            let mut result = json!({
                "title": title, "description": description, "language": "en", "backend": profile.kind.code(),
                "model": answer.effective_model.as_ref().unwrap_or(&profile.model),
                "backend_revision": profile.revision, "connector_version": crate::CONNECTOR_VERSION,
                "prompt_version": PROMPT.version, "schema_version": SCHEMA_VERSION,
                "preparation_version": preparation_version, "image_digest": sent_digest, "mime": media_type,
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
        host: Option<&Host>,
        profile: &Profile,
        png: &[u8],
        dimensions: [usize; 2],
        ordinal: u32,
        offset: agr_domain::media::Offset,
        preparation_version: u64,
        sampling_version: u32,
        provider_version: &Option<String>,
        cancel: &Cancel,
        capture: (&Context, &Call),
    ) -> (Reply, Option<u64>) {
        let Some(Shape::Image { media_type, schema }) = profile.task.shape(profile.kind) else {
            return (Reply::UnsentPermanent, None);
        };
        let backend = backend(profile);
        let mut request = Request::text(video_text::prompt(offset));
        request.messages[0].parts.push(Part::Image {
            media_type: media_type.into(),
            bytes: png.to_vec(),
        });
        request.options = ai_backends::task_options(
            &backend,
            &profile.model,
            effective_effort(profile),
            profile.task,
        );
        if schema {
            request.output = OutputMode::JsonSchema(video_text::schema());
        }
        let digest = Digest::of(png).to_string();
        self.request(host, profile, request, cancel, 300, capture, |answer| {
            let reply = if schema { answer.structured.map(|value| value.to_string()).unwrap_or_default() } else { answer.text };
            let Some((title, observation)) = video_text::frame_texts(&reply) else {
                return Reply::Failed { retry: true };
            };
            Reply::Answer(
                json!({
                    "title": title, "observation": observation, "ordinal": ordinal,
                    "offset_value": offset.value, "offset_timescale": offset.timescale,
                    "language": "en", "backend": profile.kind.code(),
                    "model": answer.effective_model.as_ref().unwrap_or(&profile.model),
                    "backend_revision": profile.revision, "connector_version": crate::CONNECTOR_VERSION,
                    "provider_version": provider_version,
                    "prompt_version": video_text::PROMPT.version,
                    "schema_version": video_text::SCHEMA_VERSION,
                    "preparation_version": preparation_version,
                    "sampling_version": sampling_version,
                    "image_digest": digest, "mime": media_type,
                    "width": dimensions[0], "height": dimensions[1],
                })
                .to_string(),
            )
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn request(
        &self,
        host: Option<&Host>,
        profile: &Profile,
        request: Request,
        cancel: &Cancel,
        seconds: u64,
        capture: (&Context, &Call),
        response: impl FnOnce(alt_ai::Outcome) -> Reply,
    ) -> (Reply, Option<u64>) {
        let backend = backend(profile);
        let connector_profile =
            host.map(|host| host.task_profile(&backend, &profile.model, profile.task));
        let mut stored = payload::request(profile, &request, Some(capture.1), seconds);
        stored["connector_limits"] = connector_profile
            .as_ref()
            .map(payload::limits)
            .unwrap_or(Value::Null);
        let Ok(exchange) = self.exchanges.begin(capture.0, &stored) else {
            self.exchanges.gap();
            return (Reply::CaptureUnavailable, None);
        };
        #[cfg(any(test, feature = "test-support"))]
        if let Some(fixture) = self.fixture {
            let reply = fixture(capture.1);
            let data = match &reply {
                Reply::Answer(text) => json!({"mapped_reply":text}),
                other => json!({"mapped_status":format!("{other:?}")}),
            };
            self.exchanges
                .append(&exchange, "terminal", "fixture_response", &data);
            return (reply, None);
        }
        let (Some(host), Some(connector_profile)) = (host, connector_profile) else {
            self.exchanges.append(
                &exchange,
                "terminal",
                "rejection",
                &json!({"error":"host_unavailable"}),
            );
            return (Reply::UnsentPermanent, None);
        };
        if cancel.is_set() {
            self.exchanges.append(
                &exchange,
                "terminal",
                "rejection",
                &json!({"error":"cancelled_before_submission"}),
            );
            return (Reply::Unsent, None);
        }
        if !self.exchanges.append(
            &exchange,
            "submission",
            "submission_intent",
            &json!({"state":"may_have_sent"}),
        ) {
            return (Reply::CaptureUnavailable, None);
        }
        let mut call_id = None;
        let reply = self.runtime.block_on(async {
            let trace = CallTrace::inference(host, &backend, profile.task.id(), &request);
            call_id = trace.id();
            let operation = match self.client.run(connector_profile, request).await {
                Ok(operation) => operation,
                Err(error) => {
                    trace.rejected(&error);
                    self.exchanges.append(
                        &exchange,
                        "terminal",
                        "rejection",
                        &json!({"error":format!("{error:?}")}),
                    );
                    return if error == Error::QueueFull {
                        Reply::Unsent
                    } else {
                        Reply::UnsentPermanent
                    };
                }
            };
            let mut events = operation.events().ok();
            let mut stream = StreamCapture::new(&self.exchanges, &exchange);
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(seconds);
            let answer = loop {
                if let Some(events) = &mut events
                    && let Ok(Some(event)) =
                        tokio::time::timeout(std::time::Duration::from_millis(100), events.recv())
                            .await
                {
                    stream.push(&event);
                }
                match tokio::time::timeout(std::time::Duration::from_millis(10), operation.result())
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
            if let Some(events) = &mut events {
                while let Some(event) = events.recv().await {
                    stream.push(&event);
                }
            }
            stream.flush();
            self.exchanges.append(
                &exchange,
                "terminal",
                "response",
                &payload::outcome(&answer),
            );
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

/// Provisional events share their exchange's expiry and are distinct from the terminal text.
struct StreamCapture<'a> {
    store: &'a exchanges::Store,
    exchange: &'a exchanges::Exchange,
    sequence: usize,
    events: Vec<Value>,
    last_flush: std::time::Instant,
}
impl<'a> StreamCapture<'a> {
    fn new(store: &'a exchanges::Store, exchange: &'a exchanges::Exchange) -> Self {
        Self {
            store,
            exchange,
            sequence: 0,
            events: Vec::new(),
            last_flush: std::time::Instant::now(),
        }
    }
    fn push(&mut self, event: &alt_ai::Event) {
        self.events.push(payload::event(event));
        if self.events.len() >= 32 || self.last_flush.elapsed() >= std::time::Duration::from_secs(1)
        {
            self.flush();
        }
    }
    fn flush(&mut self) {
        if self.events.is_empty() {
            return;
        }
        self.store.append(
            self.exchange,
            &format!("stream:{:010}", self.sequence),
            "stream",
            &json!({"sequence":self.sequence,"events":self.events}),
        );
        self.sequence += self.events.len();
        self.events.clear();
        self.last_flush = std::time::Instant::now();
    }
}

/// The validated title and description of a reply.
fn texts(answer: &alt_ai::Outcome, schema: bool) -> Option<(String, String)> {
    photo_text::texts(answer.structured.as_ref(), &answer.text, schema)
}

impl Service {
    /// Ask uses the saved answer assignment with a fresh zero-grant invocation.
    pub fn question_profile(&self) -> Option<Profile> {
        self.question_support().map(|(profile, _)| profile)
    }

    fn question_support(&self) -> Option<(Profile, TaskSupport)> {
        let mut profile = ai::candidate(&self.preferences(), Task::Answer).ok()?;
        profile.grants = Grants::default();
        let support = self.support(&profile);
        (support.support == ai::Support::Supported).then_some((profile, support))
    }

    /// A question call has no job lease. The workflow records its durable
    /// question attempt before calling this method and settles the outcome.
    #[cfg(test)]
    pub fn question(
        &self,
        profile: &Profile,
        prompt: &str,
        stage: &str,
        cancel: &Cancel,
        seconds: u64,
        delta: impl FnMut(&str),
    ) -> Reply {
        self.question_traced(None, profile, prompt, stage, cancel, seconds, delta)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn question_traced(
        &self,
        context: Option<&Context>,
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
        let Some((current, support)) = self.question_support() else {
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
        request.options = ai_backends::task_options(
            &backend,
            &profile.model,
            effective_effort(profile),
            profile.task,
        );
        let structured = stage == "plan"
            && backend.kind.spec().schema
            && self.runtime.block_on(ai_backends::ask_schema_supported(
                &self.client,
                host,
                &backend,
                &profile.model,
                effective_effort(profile),
            ));
        if structured {
            request.output = OutputMode::JsonSchema(agr_domain::ask::plan_schema());
        }
        if cancel.is_set() {
            return Reply::Unsent;
        }
        let connector_profile = host.task_profile(&backend, &profile.model, profile.task);
        let mut stored = payload::request(profile, &request, None, seconds);
        stored["connector_limits"] = payload::limits(&connector_profile);
        stored["provenance"] = json!({"provider_version":support.version,
            "prompt_version":match stage {"plan"=>agr_domain::prompts::ASK_PLAN.version,"investigate"=>agr_domain::prompts::ASK_INVESTIGATE.version,_=>agr_domain::prompts::ASK_ANSWER.version},
            "schema_version":agr_domain::ask::SCHEMA_VERSION});
        let exchange = match context {
            Some(_) if !self.exchanges.ready() => return Reply::CaptureUnavailable,
            Some(context) => match self.exchanges.begin(context, &stored) {
                Ok(exchange) => Some(exchange),
                Err(_) => {
                    self.exchanges.gap();
                    return Reply::CaptureUnavailable;
                }
            },
            None => None,
        };
        if let Some(exchange) = &exchange {
            if cancel.is_set() {
                self.exchanges.append(
                    exchange,
                    "terminal",
                    "rejection",
                    &json!({"error":"cancelled_before_submission"}),
                );
                return Reply::Unsent;
            }
            if !self.exchanges.append(
                exchange,
                "submission",
                "submission_intent",
                &json!({"state":"may_have_sent"}),
            ) {
                return Reply::CaptureUnavailable;
            }
        }
        self.runtime.block_on(async {
            let trace = CallTrace::inference(host, &backend, profile.task.id(), &request);
            let operation = match self.client.run(connector_profile, request).await {
                Ok(operation) => operation,
                Err(error) => {
                    trace.rejected(&error);
                    if let Some(exchange) = &exchange {
                        self.exchanges.append(
                            exchange,
                            "terminal",
                            "rejection",
                            &json!({"error":format!("{error:?}")}),
                        );
                    }
                    return if error == Error::QueueFull {
                        Reply::Unsent
                    } else {
                        Reply::UnsentPermanent
                    };
                }
            };
            let mut events = operation.events().ok();
            let mut stream_capture = exchange
                .as_ref()
                .map(|exchange| StreamCapture::new(&self.exchanges, exchange));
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
                        Ok(Some(event)) => {
                            if let Some(capture) = &mut stream_capture {
                                capture.push(&event);
                            }
                            if let alt_ai::Event::Text(text) = event {
                                received = received.saturating_add(text.len());
                                if received <= agr_domain::ask::MAX_REPLY_BYTES {
                                    delta(&text);
                                }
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
            if let Some(capture) = &mut stream_capture {
                if let Some(events) = &mut events {
                    while let Some(event) = events.recv().await {
                        capture.push(&event);
                    }
                }
                capture.flush();
            }
            if let Some(exchange) = &exchange {
                self.exchanges
                    .append(exchange, "terminal", "response", &payload::outcome(&answer));
            }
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
mod review_tests;

#[cfg(test)]
mod profile_tests {
    use super::*;

    #[test]
    fn frozen_profiles_keep_their_text_and_reject_unknown_contracts() {
        let original = json!({
            "task": "photo_description", "backend": "local", "revision": 3,
            "kind": Kind::Omlx.code(), "home": "", "endpoint": "http://127.0.0.1:8196",
            "think": false, "model": "Qwen4-35B:preset", "effort": "high",
            "read_files": false, "run_commands": false,
        });
        let profile = decode(&original.to_string()).unwrap();
        assert_eq!(profile.effort_explicit, None);
        assert_eq!(encode(&profile), original.to_string());

        let mut current = original;
        current["version"] = json!(1);
        assert_eq!(decode(&current.to_string()), None, "missing explicit flag");
        current["effort_explicit"] = json!(true);
        let profile = decode(&current.to_string()).unwrap();
        assert_eq!(profile.effort_explicit, Some(true));
        assert_eq!(decode(&encode(&profile)), Some(profile));
        for (key, value) in [("version", json!(2)), ("effort", json!("loud"))] {
            let mut invalid = current.clone();
            invalid[key] = value;
            assert_eq!(decode(&invalid.to_string()), None, "{key}");
        }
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
