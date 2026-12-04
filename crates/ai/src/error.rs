//! Why a request to a provider did not give an answer.

use std::time::Duration;

/// A failed request. The first few are the ones a user can act on.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ProviderError {
    /// The key was refused, or none is set (HTTP 401 and 403).
    #[error("the key was refused or is missing: {0}")]
    Auth(String),
    /// Too many requests (HTTP 429); `retry_after` is what the provider asked for.
    #[error("rate limited: {message}")]
    RateLimit {
        /// How long the provider asks to wait.
        retry_after: Option<Duration>,
        /// The provider's words.
        message: String,
    },
    /// The provider is overloaded or failed (HTTP 5xx, 529, or an overload error in the stream)
    /// and the one retry did not help.
    #[error("the provider is overloaded or failing ({status}): {message}")]
    Overloaded {
        /// The status code (or 529 for an overload event in a stream).
        status: u16,
        /// The provider's words.
        message: String,
    },
    /// The request was refused as wrong (HTTP 400, 404, 413, 422): a bug of the program or a
    /// model that does not exist. The request id is for the provider's support.
    #[error("the provider rejected the request: {message}")]
    BadRequest {
        /// The provider's words.
        message: String,
        /// The provider's identifier of the request.
        request_id: Option<String>,
    },
    /// The model declined to answer.
    #[error("the model declined: {0}")]
    Refusal(String),
    /// No answer could be had: offline, unreachable, a bad certificate, a dead connection.
    #[error("network: {0}")]
    Network(String),
    /// The stream ended before the answer was complete.
    #[error("the answer was cut short")]
    Truncated,
    /// The provider sent something this program does not understand.
    #[error("unexpected answer: {0}")]
    Protocol(String),
    /// The address is neither HTTPS nor on this computer.
    #[error("the address must be HTTPS (plain http only for this computer): {0}")]
    InsecureAddress(String),
    /// A request or an answer went over its size limit.
    #[error("too large: {0}")]
    TooLarge(String),
    /// The user stopped the request.
    #[error("cancelled")]
    Cancelled,
}
