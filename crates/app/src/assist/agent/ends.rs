//! How a request ends, and the plain words the pane says about it.
//!
//! A request ends on a final answer, a limit, Stop or an error. Each is shown plainly and none of
//! them is a dialog: a line in the conversation, with the one thing to do about it when there is
//! one ("check the key", "continue?").

use atomik_ai::ProviderError;
use serde::{Deserialize, Serialize};

/// How a request ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EndKind {
    /// The model gave its final answer.
    Done,
    /// The user stopped it.
    Stopped,
    /// A limit of the request was reached (the text says which).
    Limit(String),
    /// The provider refused the key.
    Auth,
    /// Too many requests; the provider's retry-after in seconds, when it gave one.
    RateLimit(Option<u64>),
    /// No connection to the provider.
    Offline,
    /// The model declined.
    Refusal,
    /// The answer hit the token limit: the user may ask to continue.
    MaxTokens,
    /// The provider is overloaded or failing.
    Overloaded,
    /// Anything else (the provider's words).
    Failed(String),
}

impl EndKind {
    /// The end that a failed request amounts to.
    pub fn from_error(e: &ProviderError) -> Self {
        match e {
            ProviderError::Cancelled => Self::Stopped,
            ProviderError::Auth(_) => Self::Auth,
            ProviderError::RateLimit { retry_after, .. } => {
                Self::RateLimit(retry_after.map(|d| d.as_secs().max(1)))
            }
            ProviderError::Network(_) | ProviderError::InsecureAddress(_) => Self::Offline,
            ProviderError::Overloaded { .. } => Self::Overloaded,
            ProviderError::Refusal(_) => Self::Refusal,
            ProviderError::Truncated => Self::Failed("the answer was cut short".to_owned()),
            other => Self::Failed(other.to_string()),
        }
    }

    /// Whether the line is worth showing (a final answer needs none).
    pub fn shows(&self) -> bool {
        !matches!(self, Self::Done)
    }

    /// Whether the pane offers "Continue".
    pub fn can_continue(&self) -> bool {
        matches!(self, Self::MaxTokens)
    }

    /// Whether the failure is of the connection or the provider, so that asking again may work.
    pub fn is_error(&self) -> bool {
        !matches!(
            self,
            Self::Done | Self::Stopped | Self::MaxTokens | Self::Limit(_)
        )
    }
}
