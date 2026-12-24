//! Library integration tests that need the desktop stack: native media
//! decoding, the workflows and the job worker.

mod removal;
mod update;

use agr_library::{UpdateWriter, Writable};

/// The Update writer for a test library, with the native decoder.
pub(crate) fn writer(library: &Writable) -> UpdateWriter<'_> {
    UpdateWriter {
        library,
        media: &agr_media::NativeMedia,
    }
}

/// Workflow services without AI for a test library, with the native decoder.
pub(crate) fn services(library: &std::sync::Arc<Writable>) -> agr_workflows::Services {
    agr_workflows::Services {
        library: library.clone(),
        ai: None,
        photo_encoder: None,
        web: None,
        media: std::sync::Arc::new(agr_media::NativeMedia),
    }
}
