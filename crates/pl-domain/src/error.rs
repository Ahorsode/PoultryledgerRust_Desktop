//! Errors a mutation can end with. Messages match what the web shows.

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum DomainError {
    /// Permission check failed.
    #[error("{message}")]
    Unauthorized { message: String },
    /// A form field is invalid; `field` names it for the UI.
    #[error("{message}")]
    Invalid { field: String, message: String },
    /// Anything else, with the web's user-facing message.
    #[error("{message}")]
    Failed { message: String },
}

impl DomainError {
    pub fn unauthorized(message: impl Into<String>) -> Self {
        Self::Unauthorized {
            message: message.into(),
        }
    }
    pub fn invalid(field: impl Into<String>, message: impl Into<String>) -> Self {
        Self::Invalid {
            field: field.into(),
            message: message.into(),
        }
    }
    pub fn failed(message: impl Into<String>) -> Self {
        Self::Failed {
            message: message.into(),
        }
    }
}
