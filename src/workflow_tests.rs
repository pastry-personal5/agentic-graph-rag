//! Workflow integration tests that need native media decoding and a
//! disposable Neo4j instance.

mod import;
mod jobs;

use agr_ai::Service as Ai;
use agr_library::Writable;
use agr_workflows::Services;
use std::sync::Arc;

/// Services for a library opened by a test, with the native decoder.
pub(crate) fn services(library: Writable, ai: Option<Arc<Ai>>) -> Services {
    Services::new(library, ai, Arc::new(agr_media::NativeMedia))
}

/// What a test hands to a queue: an opened library without AI, or services.
pub(crate) trait IntoServices {
    fn into_services(self) -> Services;
}

impl IntoServices for &Arc<Writable> {
    fn into_services(self) -> Services {
        Services {
            library: self.clone(),
            ai: None,
            media: Arc::new(agr_media::NativeMedia),
        }
    }
}

impl IntoServices for &Services {
    fn into_services(self) -> Services {
        self.clone()
    }
}
