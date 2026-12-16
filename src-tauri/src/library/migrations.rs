//! Database migrations module
//!
//! Migrations are embedded as strings in db.rs using include_str!()
//! This module exists to satisfy the module declaration in mod.rs

/// Re-export migration functions
pub use crate::library::db::run_migrations;
