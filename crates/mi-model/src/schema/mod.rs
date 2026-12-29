//! Persisted values shared by document validation, routing and editors.
pub mod actions;

pub mod legacy;

pub mod targets;
pub mod tokens;
pub const LIMIT: usize = 4 * 1024 * 1024;
