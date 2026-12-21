//! The AI provider adapter. It qualifies backends, stores the owner's AI
//! preferences and sends task calls through alt-ai.

pub mod backends;
pub mod exchanges;
pub mod execution;
pub mod preferences;

pub use execution::{Service, accept_photo, decode, encode};
