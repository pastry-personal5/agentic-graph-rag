//! Reads Google Takeout exports: folder, ZIP and TGZ selections, their
//! inventory, sidecar matching and the bytes of each item. Nothing here writes
//! to the library.

mod compose;
pub mod source;
#[cfg(any(test, feature = "test-support"))]
pub mod testing;
