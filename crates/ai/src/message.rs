//! The neutral conversation model: what every provider adapter reads and writes.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// The default limit of the tokens one model turn may write.
pub const DEFAULT_MAX_TOKENS: u32 = 16_000;

/// Who wrote a message. A tool's answer travels in a user message (as a [`Part::ToolResult`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// The user, or the program on the user's behalf (tool results, the song summary).
    User,
    /// The model.
    Assistant,
}

/// A picture sent to a model that reads images.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImagePart {
    /// The media type, for example `image/png`.
    pub media_type: String,
    /// The bytes in base64.
    pub data_base64: String,
}

/// A sound clip sent to a model that hears audio.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioPart {
    /// The container, as the providers name it (`wav`).
    pub format: String,
    /// The bytes in base64.
    pub data_base64: String,
}

/// One piece of a message.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    /// Plain text.
    Text(String),
    /// The model asks for a tool. `args` is the parsed JSON object; when the model wrote
    /// arguments that are not valid JSON (a stream cut short, a weak local model), it is the raw
    /// text as a JSON string, so the tool layer rejects it with a message the model can read.
    ToolCall {
        /// The call's identifier, echoed by its result.
        id: String,
        /// The tool's name.
        name: String,
        /// The arguments.
        args: Value,
    },
    /// The answer to a tool call.
    ToolResult {
        /// The identifier of the call this answers.
        id: String,
        /// The answer, as text.
        content: String,
        /// Whether the call failed (the model sees the text as an error).
        is_error: bool,
    },
    /// A picture.
    Image(ImagePart),
    /// A sound clip. Providers without audio input ignore it; the program never builds one for
    /// them (it sends a spectrogram picture instead).
    Audio(AudioPart),
    /// A block of one provider that must be sent back to that provider unchanged (Claude's
    /// thinking blocks). Other providers ignore it.
    Opaque {
        /// The provider id the block belongs to (see [`crate::ProviderKind::id`]).
        provider: String,
        /// The block.
        json: Value,
    },
}

/// One message of the conversation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Message {
    /// The author.
    pub role: Role,
    /// The content, in order.
    pub parts: Vec<Part>,
}

impl Message {
    /// A user message of plain text.
    pub fn user_text(text: impl Into<String>) -> Self {
        Self {
            role: Role::User,
            parts: vec![Part::Text(text.into())],
        }
    }

    /// An assistant message of plain text.
    pub fn assistant_text(text: impl Into<String>) -> Self {
        Self {
            role: Role::Assistant,
            parts: vec![Part::Text(text.into())],
        }
    }

    /// A user message carrying the results of tool calls, as `(call id, content, is_error)`.
    pub fn tool_results(results: impl IntoIterator<Item = (String, String, bool)>) -> Self {
        Self {
            role: Role::User,
            parts: results
                .into_iter()
                .map(|(id, content, is_error)| Part::ToolResult {
                    id,
                    content,
                    is_error,
                })
                .collect(),
        }
    }

    /// The text parts joined.
    pub fn text(&self) -> String {
        let mut out = String::new();
        for part in &self.parts {
            if let Part::Text(t) = part {
                out.push_str(t);
            }
        }
        out
    }

    /// Whether the message carries a picture or a sound clip.
    pub fn has_attachment(&self) -> bool {
        self.parts
            .iter()
            .any(|p| matches!(p, Part::Image(_) | Part::Audio(_)))
    }

    /// The tool calls of the message, as `(id, name, args)`.
    pub fn tool_calls(&self) -> impl Iterator<Item = (&str, &str, &Value)> {
        self.parts.iter().filter_map(|p| match p {
            Part::ToolCall { id, name, args } => Some((id.as_str(), name.as_str(), args)),
            _ => None,
        })
    }
}

/// A tool the model may call: a name, what it does, and the JSON Schema of its arguments.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolDef {
    /// The tool's name.
    pub name: String,
    /// What it does, for the model.
    pub description: String,
    /// The JSON Schema of the arguments (an object schema).
    pub input_schema: Value,
}

/// How hard the model should think.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Effort {
    /// Quick answers.
    Low,
    /// The default.
    #[default]
    Medium,
    /// Slow, careful answers.
    High,
}

impl Effort {
    /// The word the providers use.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }
}

/// One model turn to ask for.
#[derive(Debug, Clone)]
pub struct ChatRequest {
    /// The fixed instructions (identical for every request, so providers can cache the prefix).
    pub system: String,
    /// The conversation so far.
    pub messages: Vec<Message>,
    /// The tools on offer (may be empty).
    pub tools: Vec<ToolDef>,
    /// The model id. Empty means the provider's own default.
    pub model: String,
    /// The limit of the tokens this turn may write.
    pub max_tokens: u32,
    /// How hard to think.
    pub effort: Effort,
    /// What the request carries, for the send log ("summary rev 18342", "notes of c21"). The
    /// adapters add the counts they can see themselves.
    pub content_kinds: Vec<String>,
    /// Set from another thread to cancel the request: checked between the chunks of the answer.
    pub cancel: Option<Arc<AtomicBool>>,
}

impl ChatRequest {
    /// Whether any message carries a picture or a sound clip: the one case the request cap is
    /// [`crate::MAX_REQUEST_ATTACHMENT`] rather than [`crate::MAX_REQUEST`].
    pub fn has_attachment(&self) -> bool {
        self.messages.iter().any(Message::has_attachment)
    }

    /// A request for `model` with no messages, no tools and the default limits.
    pub fn new(model: impl Into<String>) -> Self {
        Self {
            system: String::new(),
            messages: Vec::new(),
            tools: Vec::new(),
            model: model.into(),
            max_tokens: DEFAULT_MAX_TOKENS,
            effort: Effort::Medium,
            content_kinds: Vec::new(),
            cancel: None,
        }
    }
}

/// Why a turn ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StopReason {
    /// The model finished its answer.
    EndTurn,
    /// The model wants its tool calls answered.
    ToolUse,
    /// The turn hit the token limit (ask the user to continue).
    MaxTokens,
    /// The model declined.
    Refusal,
    /// A stop sequence matched, or the provider paused the turn, or said something else.
    Other(String),
}

/// Tokens a turn used. A provider that does not report them gives `None` where this is asked
/// for ("unknown"), never zeros.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Usage {
    /// Input tokens that were not read from the provider's cache.
    pub input_tokens: u64,
    /// Input tokens read from the cache.
    pub cache_read_tokens: u64,
    /// Input tokens written to the cache.
    pub cache_write_tokens: u64,
    /// Output tokens.
    pub output_tokens: u64,
}

/// A finished turn.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatTurn {
    /// What the model wrote (text, tool calls, opaque blocks), ready to append to the history.
    pub message: Message,
    /// Why it ended.
    pub stop: StopReason,
    /// The tokens used, or `None` when the provider did not say.
    pub usage: Option<Usage>,
    /// The provider's identifier of the request, for a bug report.
    pub request_id: Option<String>,
}

/// What a provider reports while an answer streams in.
#[derive(Debug, Clone, PartialEq)]
pub enum StreamEvent {
    /// More text.
    TextDelta(String),
    /// A tool call begins.
    ToolCallStart {
        /// The call's identifier.
        id: String,
        /// The tool's name.
        name: String,
    },
    /// A piece of the arguments (JSON text, not valid alone).
    ToolArgsDelta {
        /// The call's identifier.
        id: String,
        /// The piece.
        json: String,
    },
    /// The call is complete.
    ToolCallEnd {
        /// The call's identifier.
        id: String,
    },
    /// The tokens used (once, near the end).
    Usage(Usage),
    /// The turn ended.
    Stop(StopReason),
}

/// What the receiver of stream events wants next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flow {
    /// Keep going.
    Continue,
    /// Stop now: the request is cancelled and the connection dropped.
    Stop,
}

/// What the program can ask of a model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Capabilities {
    /// The model calls tools.
    pub tools: bool,
    /// Tool calls arrive in the stream (otherwise a tool turn is one non-streaming request).
    pub streaming_tools: bool,
    /// Images may be sent.
    pub image_in: bool,
    /// Audio may be sent.
    pub audio_in: bool,
    /// The provider caches the stable prefix of a request.
    pub prompt_cache: bool,
    /// The stream ends with the tokens used.
    pub usage_in_stream: bool,
}
