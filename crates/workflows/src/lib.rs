//! The job workflows: Import, Describe, Analyze and Remove dispatch. They
//! combine the library, Takeout source, AI and media ports, and link no Qt.

pub mod analyze;
pub mod ask;
pub mod concepts;
pub mod describe;
pub mod import;
mod index;
pub mod review;
pub mod runner;
pub mod services;
pub mod statistics;

pub use runner::Runner;
pub use services::Services;

#[cfg(test)]
mod tests;
