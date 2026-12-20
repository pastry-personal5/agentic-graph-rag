//! Correlates app-to-connector calls without retaining their payloads.

use super::{Backend, Host};
use alt_ai::{Error, Outcome, OutputMode, Part, Request};
use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::Instant,
};

static NEXT_CALL_ID: AtomicU64 = AtomicU64::new(1);

pub struct CallTrace<'a> {
    host: &'a Host,
    call: Option<(u64, Instant)>,
}

impl<'a> CallTrace<'a> {
    pub fn start(
        host: &'a Host,
        backend: &Backend,
        operation: &'static str,
        details: impl FnOnce() -> String,
    ) -> Self {
        let call = host
            .log
            .upgrade()
            .filter(|log| log.trace_enabled())
            .and_then(|log| {
                let id = NEXT_CALL_ID.fetch_add(1, Ordering::Relaxed);
                let mut fields = format!(
                    "call_id={id} operation={operation} backend={} revision={}",
                    backend.kind.code(),
                    backend.revision
                );
                let details = details();
                if !details.is_empty() {
                    fields.push(' ');
                    fields.push_str(&details);
                }
                log.record_ai_trace("request", fields)
                    .then(|| (id, Instant::now()))
            });
        Self { host, call }
    }

    pub fn id(&self) -> Option<u64> {
        self.call.map(|(id, _)| id)
    }

    pub fn inference(
        host: &'a Host,
        backend: &Backend,
        task: &'static str,
        request: &Request,
    ) -> Self {
        Self::start(host, backend, "inference", || {
            let mut text_bytes = 0;
            let mut image_count = 0;
            let mut image_bytes = 0;
            for part in request.messages.iter().flat_map(|message| &message.parts) {
                match part {
                    Part::Text(text) => text_bytes += text.len(),
                    Part::Image { bytes, .. } => {
                        image_count += 1;
                        image_bytes += bytes.len();
                    }
                }
            }
            let schema = matches!(request.output, OutputMode::JsonSchema(_));
            format!(
                "task={task} messages={} text_bytes={text_bytes} image_count={image_count} image_bytes={image_bytes} json_schema={schema}",
                request.messages.len()
            )
        })
    }

    pub fn outcome(&self, outcome: &Outcome) {
        self.finish(|| {
            format!(
                "status={:?} text_bytes={} structured={} diagnostics={:?}",
                outcome.status,
                outcome.text.len(),
                outcome.structured.is_some(),
                outcome.diagnostics,
            )
        });
    }

    pub fn rejected(&self, error: &Error) {
        self.finish(|| format!("status=error error={error:?}"));
    }

    pub fn finish_result<T>(&self, result: &Result<T, Error>, details: impl FnOnce(&T) -> String) {
        match result {
            Ok(value) => self.finish(|| format!("status=ok {}", details(value))),
            Err(error) => self.rejected(error),
        }
    }

    fn finish(&self, details: impl FnOnce() -> String) {
        if let Some((id, start)) = self.call
            && let Some(log) = self.host.log.upgrade()
        {
            log.record_ai_trace(
                "response",
                format!(
                    "call_id={id} elapsed_ms={} {}",
                    start.elapsed().as_millis(),
                    details()
                ),
            );
        }
    }
}
