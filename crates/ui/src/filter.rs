//! jq expression filtering of JSON response bodies (display only).
//!
//! The implementation lives in `sendito-core`, so the CLI watch uses the same
//! jq rules as the response viewer.

pub use sendito_core::jq::apply;
