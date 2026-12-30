//! Error type. Every message raised through it stays free of secret values.

use std::fmt;

/// User-facing error (exit code 2). Messages never include `.env` values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvSyncError(pub String);

impl EnvSyncError {
    pub fn new(message: impl Into<String>) -> Self {
        EnvSyncError(message.into())
    }
}

impl fmt::Display for EnvSyncError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for EnvSyncError {}
