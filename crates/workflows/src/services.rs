//! The services that composition supplies to each workflow.

use agr_ai::execution as ai_execution;
use agr_domain::{ai::ProfileSnapshots, media::MediaDecoder, similarity::PhotoEncoder};
use agr_library::Writable;
use std::sync::Arc;

#[derive(Clone)]
pub struct Services {
    pub library: Arc<Writable>,
    /// `None` when no AI backend is configured.
    pub ai: Option<Arc<ai_execution::Service>>,
    pub media: Arc<dyn MediaDecoder>,
    pub photo_encoder: Option<Arc<dyn PhotoEncoder>>,
    /// `None` turns web search off.
    pub web: Option<Arc<agr_places::web::Client>>,
}

impl Services {
    /// Bind the AI service to the library, which freezes its profiles into new work.
    pub fn new(
        mut library: Writable,
        ai: Option<Arc<ai_execution::Service>>,
        media: Arc<dyn MediaDecoder>,
    ) -> Self {
        library.exchanges = ai
            .as_ref()
            .map(|ai| ai.exchanges.clone() as Arc<dyn agr_domain::exchanges::Sink>);
        let _ = library.reconcile_exchange_removals();
        library.ai = ai.clone().map(|ai| ai as Arc<dyn ProfileSnapshots>);
        Self {
            library: Arc::new(library),
            ai,
            media,
            photo_encoder: None,
            web: None,
        }
    }
}
