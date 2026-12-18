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
