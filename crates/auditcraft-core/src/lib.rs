#![forbid(unsafe_code)]

pub mod bus;
pub mod dag;
pub mod model;
pub mod skills;
pub mod store;

use std::path::PathBuf;
use thiserror::Error;

pub const MAX_IDENTIFIER_LEN: usize = 256;
pub const MAX_PAYLOAD_BYTES: usize = 1024 * 1024;
pub const MAX_QUERY_LIMIT: usize = 5000;
pub const LOOP_THRESHOLD: u32 = 3;

#[derive(Debug, Error)]
pub enum AuditError {
    #[error("invalid input: {0}")]
    InvalidInput(String),

    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),

    #[error("serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

pub type AuditResult<T> = Result<T, AuditError>;

/// Resolve default SQLite ledger path (`%LOCALAPPDATA%/AuditCraft/auditcraft.db` on Windows).
pub fn default_db_path() -> PathBuf {
    if let Ok(explicit) = std::env::var("AUDITCRAFT_DB") {
        let trimmed = explicit.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        let mut p = PathBuf::from(local_app_data);
        p.push("AuditCraft");
        p.push("auditcraft.db");
        return p;
    }
    if let Ok(home) = std::env::var("HOME") {
        let mut p = PathBuf::from(home);
        p.push(".local");
        p.push("share");
        p.push("auditcraft");
        p.push("auditcraft.db");
        return p;
    }
    PathBuf::from("auditcraft.db")
}
