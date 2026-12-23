//! The AI provider adapter. It qualifies backends, stores the owner's AI
//! preferences and sends task calls through alt-ai.

pub mod backends;
pub mod exchanges;
pub mod execution;
pub mod preferences;

pub use execution::{Service, accept_photo, decode, encode};

/// Version of the alt-ai release pinned in this workspace.
pub const CONNECTOR_VERSION: &str = env!("AGR_ALT_AI_VERSION");
