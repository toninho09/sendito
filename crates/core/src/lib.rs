//! Core model for Sendito: requests, variables, resolution and scripts.
//!
//! Nothing in this crate touches the network, the terminal or the file system
//! (except reading file contents referenced by bodies at resolution time).

pub mod complete;
pub mod condition;
pub mod destination;
pub mod fingerprint;
pub mod funcs;
pub mod graphql;
pub mod inherit;
pub mod jq;
pub mod json_schema;
pub mod lua_script;
pub mod model;
pub mod resolve;
pub mod schema;
pub mod script;
pub mod template;
pub mod vars;
mod xpath;
pub use xpath::check_xpath;

pub use complete::FieldNode;
pub use model::*;
pub use vars::{Scope, VarValue};
