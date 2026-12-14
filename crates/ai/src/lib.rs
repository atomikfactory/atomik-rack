//! The assistant's way to a model: the neutral message model, the providers (Claude and any
//! OpenAI-compatible address, local or not), streaming, the cost of a request and the record
//! of everything sent.
//!
//! The assistant is off until the user sets up a provider and agrees to what is sent. When it
//! runs, a request is one POST per model turn to the address the user configured, over HTTPS
//! (plain `http` only to this computer), with a generic User-Agent, no redirect and no cookie.
//! Nothing here depends on the application: the window and the tool layer are the application's;
//! the key store and the send log are behind [`KeyStore`] and [`SendLogSink`] (the system's own key store
//! and the send log file are here too: [`default_key_store`], [`FileSendLog`], [`CostTotals`]).
//!
//! The crate is shaped like `atomik-update` and `atomik-download`: everything that touches the
//! network goes through a trait ([`HttpPost`]), the real client is one small type
//! ([`UreqPost`]), and tests use the fakes of [`testing`] and never reach the network. The
//! adapters can only send through a [`Transport`], which writes a [`SendLogRecord`] for every
//! request, so nothing is sent without a record.
//!
//! There is no async runtime: [`ChatProvider::send`] blocks on the assistant's worker thread
//! and reports the answer as it streams in.

#![warn(missing_docs)]

mod anthropic;
mod attach;
mod common;
mod cost;
mod error;
mod factory;
mod http;
mod keys;
mod message;
mod openai;
mod os_keys;
mod provider;
mod sendlog;
mod sendlog_file;
mod sse;
pub mod testing;
mod totals;

pub use anthropic::{ANTHROPIC_VERSION, AnthropicProvider, OPAQUE_PROVIDER};
pub use attach::{base64_encode, default_capabilities, model_takes_audio, png_part, wav_part};
pub use common::RetryPolicy;
pub use cost::{ModelPrice, PRICES_AS_OF, PriceTable};
pub use error::ProviderError;
pub use factory::{ProviderConfig, build_provider, key_id};
pub use http::{
    CONNECT_TIMEOUT, CancelFlag, HEAD_TIMEOUT, HttpError, HttpPost, HttpRequest, HttpResponse,
    IDLE_TIMEOUT, LOCAL_WATCH_EVERY, MAX_REQUEST, MAX_REQUEST_ATTACHMENT, MAX_RESPONSE, Method,
    ParsedUrl, USER_AGENT, UreqPost, check_url, header_value, is_local_host, is_local_url,
    join_url, parse_url,
};
pub use keys::{KeyError, KeyStore, MemoryKeyStore, Secret};
pub use message::{
    AudioPart, Capabilities, ChatRequest, ChatTurn, DEFAULT_MAX_TOKENS, Effort, Flow, ImagePart,
    Message, Part, Role, StopReason, StreamEvent, ToolDef, Usage,
};
pub use openai::{OpenAiProvider, ProbeReport};
pub use os_keys::{
    KeyStoreChoice, KeyringStore, NOTE_MEMORY, NOTE_SYSTEM, SERVICE, default_key_store,
};
pub use provider::{
    ApiStyle, ChatProvider, DEFAULT_CLAUDE_MODEL, DEFAULT_EFFORT, ModelInfo, PRESETS, Preset,
    ProviderInfo, ProviderKind,
};
pub use sendlog::{
    ExchangeMeta, Outcome, REDACTED, SendLogRecord, SendLogSink, Sent, Transport, redact_request,
    unix_seconds,
};
pub use sendlog_file::{
    DEFAULT_RETENTION, FanOutSink, FileSendLog, Retention, SEND_LOG_FILE, read_records,
    write_atomic,
};
pub use sse::{SseEvent, SseParser};
pub use totals::{CostTotals, TOTALS_FILE, Totals, month_of};
