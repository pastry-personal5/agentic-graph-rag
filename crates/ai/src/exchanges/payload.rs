//! Serialize the connector's public inference contract without image bytes or
//! transport credentials. Text and structured values are copied losslessly.
use agr_domain::{ai::Profile, import::Digest, jobs::tasks::Call};
use alt_ai::{Event, Outcome, OutputMode, Part, ProviderOptions, Request};
use serde_json::{Value, json};

pub fn request(profile: &Profile, request: &Request, call: Option<&Call>, seconds: u64) -> Value {
    let messages: Vec<_> = request
        .messages
        .iter()
        .map(|message| {
            let parts: Vec<_> = message
                .parts
                .iter()
                .map(|part| match part {
                    Part::Text(text) => json!({"type":"text","text":text,"bytes":text.len(),"digest":Digest::of(text.as_bytes()).to_string()}),
                    Part::Image { media_type, bytes } => {
                        json!({"type":"image","media_type":media_type,
                "bytes":bytes.len(),"digest":Digest::of(bytes).to_string()})
                    }
                })
                .collect();
            json!({"role":format!("{:?}",message.role),"parts":parts})
        })
        .collect();
    let output = match &request.output {
        OutputMode::Text => json!({"type":"text"}),
        OutputMode::JsonSchema(schema) => json!({"type":"json_schema","schema":schema}),
    };
    let options = match &request.options {
        ProviderOptions::Default => json!({"type":"default"}),
        ProviderOptions::Claude(options) => {
            json!({"type":"claude","effort":options.reasoning_effort.map(|v|format!("{v:?}"))})
        }
        ProviderOptions::Codex(options) => {
            json!({"type":"codex","effort":options.reasoning_effort.map(|v|format!("{v:?}"))})
        }
        ProviderOptions::Ollama(options) => {
            json!({"type":"ollama","think":options.think,"effort":options.reasoning_effort.as_ref().map(|v|format!("{v:?}")),"prediction_limit":options.prediction_limit})
        }
        ProviderOptions::Omlx(options) => {
            json!({"type":"omlx","enable_thinking":options.enable_thinking,"effort":options.reasoning_effort.map(|v|format!("{v:?}"))})
        }
        ProviderOptions::OllamaLocal(options) => {
            json!({"type":"ollama_local","num_ctx":options.num_ctx,"keep_alive":options.keep_alive,"think":options.think,"effort":options.reasoning_effort.as_ref().map(|v|format!("{v:?}")),"prediction_limit":options.prediction_limit,"temperature":options.temperature})
        }
        ProviderOptions::OllamaWarmup(options) => {
            json!({"type":"ollama_warmup","num_ctx":options.num_ctx,"keep_alive":options.keep_alive})
        }
        _ => json!({"type":"unrecognized"}),
    };
    let provenance = match call {
        Some(Call::Analysis {
            signature,
            provider_version,
            evidence,
            pass,
            ..
        }) => {
            let (prompt, schema) = pass.versions();
            json!({"signature":signature,"provider_version":provider_version,"prompt_version":prompt,"schema_version":schema,"repair":matches!(pass, agr_domain::evidence::Pass::Repair { .. }),"evidence":evidence.iter().map(|f|json!({"media":f.media,"version":f.version,"field":f.field,"text":f.text,"offset":f.offset})).collect::<Vec<_>>()})
        }
        Some(Call::Photo {
            dimensions,
            conversion,
            preparation_version,
            provider_version,
            ..
        }) => {
            json!({"dimensions":dimensions,"conversion":conversion,"reused_original":conversion.is_none(),"provider_version":provider_version,"prompt_version":agr_domain::photo_text::PROMPT.version,"preparation_version":preparation_version,"schema_version":agr_domain::photo_text::SCHEMA_VERSION})
        }
        Some(Call::Frame {
            dimensions,
            ordinal,
            offset,
            preparation_version,
            sampling_version,
            provider_version,
            ..
        }) => {
            json!({"dimensions":dimensions,"ordinal":ordinal,"offset_value":offset.value,"offset_timescale":offset.timescale,"provider_version":provider_version,"prompt_version":agr_domain::video_text::PROMPT.version,"preparation_version":preparation_version,"sampling_version":sampling_version,"schema_version":agr_domain::video_text::SCHEMA_VERSION})
        }
        Some(Call::Review {
            request,
            signature,
            provider_version,
            feedback,
            ..
        }) => {
            json!({"signature":signature,"dimensions":request.dimensions,"offset":request.offset.map(|offset|[offset.value,i64::from(offset.timescale)]),"provider_version":provider_version,"prompt_version":agr_domain::review::PROMPT.version,"schema_version":agr_domain::review::SCHEMA_VERSION,"repair":feedback.is_some()})
        }
        Some(Call::Concepts {
            provider_version,
            repair,
            ..
        }) => {
            json!({"provider_version":provider_version,"prompt_version":agr_domain::concepts::PROMPT.version,"repair":repair})
        }
        _ => Value::Null,
    };
    json!({"version":1,"application_version":env!("CARGO_PKG_VERSION"),"connector_version":crate::CONNECTOR_VERSION,"profile":serde_json::from_str::<Value>(&crate::encode(profile)).ok(),
        "messages":messages,"requested_model":request.model,"output":output,"options":options,
        "limits":{"wall_time":request.limits.wall_time,"stop_wait":request.limits.stop_wait,"cleanup":request.limits.cleanup,"application_seconds":seconds},
        "provenance":provenance})
}

pub fn outcome(answer: &Outcome) -> Value {
    json!({"version":1,"operation_id":answer.operation_id,"provider":format!("{:?}",answer.provider),
        "connector":format!("{:?}",answer.connector),"profile_revision":answer.profile_revision,
        "requested_model":answer.requested_model,"effective_model":answer.effective_model,
        "text":answer.text,"structured":answer.structured,"status":format!("{:?}",answer.status),
        "provider_status":answer.provider_status.map(|status|format!("{status:?}")),
        "diagnostics":answer.diagnostics.iter().map(|d|format!("{d:?}")).collect::<Vec<_>>(),
        "event_overflow":answer.diagnostics.contains(&alt_ai::Diagnostic::EventOverflow),
        "usage":{"input_tokens":answer.usage.input_tokens,"output_tokens":answer.usage.output_tokens},
        "timings":{"total":answer.timings.total,"preparation":answer.timings.preparation,"queue":answer.timings.queue,
        "startup":answer.timings.startup,"first_protocol_event":answer.timings.first_protocol_event,
        "first_text":answer.timings.first_text,"turn":answer.timings.turn,"finalization":answer.timings.finalization,
        "reconciliation":answer.timings.reconciliation,"cleanup":answer.timings.cleanup,
        "longest_wait":answer.timings.longest_wait.map(|wait|json!({"elapsed":wait.elapsed,"since":format!("{:?}",wait.since)}))},
        "provider_timings":answer.provider_timings.map(|timing|json!({"total":timing.total,"model_load":timing.model_load,"prompt_evaluation":timing.prompt_evaluation,"generation":timing.generation})),
    })
}

pub fn event(event: &Event) -> Value {
    match event {
        Event::Text(text) => json!({"type":"text","text":text}),
        Event::Progress => json!({"type":"progress"}),
        Event::Tool { name, status } => {
            json!({"type":"tool","name":name,"status":format!("{status:?}")})
        }
        _ => json!({"type":"unrecognized"}),
    }
}

pub fn limits(profile: &alt_ai::Profile) -> Value {
    let l = &profile.limits;
    let budget =
        |budget: &alt_ai::TimeBudget| json!({"default":budget.default,"ceiling":budget.ceiling});
    json!({"request_bytes":l.request_bytes,"record_bytes":l.record_bytes,"wire_bytes":l.wire_bytes,
        "result_bytes":l.result_bytes,"stderr_bytes":l.stderr_bytes,"event_count":l.event_count,"event_bytes":l.event_bytes,
        "queued":l.queued,"active":l.active,"queue_wait":l.queue_wait,"startup":l.startup,"no_progress":l.no_progress,
        "wall_time":budget(&l.wall_time),"stop_wait":budget(&l.stop_wait),"cleanup":budget(&l.cleanup)})
}
