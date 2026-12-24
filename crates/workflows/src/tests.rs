//! Workflow integration tests. Media decoding replays the native adapter's
//! recorded output, and the scenarios need a disposable Neo4j instance.

mod import;
mod index;

mod jobs;

use crate::Services;
use agr_ai::Service as Ai;
use agr_domain::media::{MediaDecoder, testing::RecordedMedia};
use agr_library::{UpdateWriter, Writable};
use std::sync::{Arc, LazyLock};

/// The recorded decoder shared by every test.
pub(crate) fn media() -> Arc<dyn MediaDecoder> {
    static MEDIA: LazyLock<Arc<RecordedMedia>> =
        LazyLock::new(|| Arc::new(RecordedMedia::new(agr_platform::testing::media_fixtures())));
    MEDIA.clone()
}

/// Services for a library opened by a test.
pub(crate) fn services(library: Writable, ai: Option<Arc<Ai>>) -> Services {
    Services::new(library, ai, media())
}

/// The Update store for a library, with the recorded decoder.
pub(crate) fn writer(library: &Writable) -> UpdateWriter<'_> {
    static MEDIA: LazyLock<RecordedMedia> =
        LazyLock::new(|| RecordedMedia::new(agr_platform::testing::media_fixtures()));
    UpdateWriter {
        library,
        media: &*MEDIA,
    }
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
            media: media(),
            photo_encoder: None,
            web: None,
        }
    }
}

impl IntoServices for &Services {
    fn into_services(self) -> Services {
        self.clone()
    }
}
