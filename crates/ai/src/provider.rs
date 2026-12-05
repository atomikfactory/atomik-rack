//! The provider trait, what describes a provider, and the presets.

use crate::error::ProviderError;
use crate::message::{Capabilities, ChatRequest, ChatTurn, Effort, Flow, StreamEvent};
use serde::{Deserialize, Serialize};

/// The default Claude model.
pub const DEFAULT_CLAUDE_MODEL: &str = "claude-opus-5-5";
/// The default effort.
pub const DEFAULT_EFFORT: Effort = Effort::Medium;

/// The kinds of provider the user can set up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    /// Claude, through Anthropic's own API.
    Anthropic,
    /// OpenAI's API.
    OpenAi,
    /// Ollama on this computer.
    Ollama,
    /// LM Studio on this computer.
    LmStudio,
    /// A llama.cpp server (`llama-server`), on the user's port.
    LlamaCpp,
    /// Any other OpenAI-compatible address (other clouds, routers, servers).
    Custom,
}

/// Which wire format a provider speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApiStyle {
    /// Anthropic's Messages API.
    Anthropic,
    /// The OpenAI-compatible chat completions API.
    OpenAiCompatible,
}

/// A preset: what the settings fill in when the user picks a kind. Plain data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Preset {
    /// The kind.
    pub kind: ProviderKind,
    /// The name shown in the settings.
    pub display_name: &'static str,
    /// The wire format.
    pub api: ApiStyle,
    /// The address the settings start with (the user may change it unless `fixed_address`).
    pub default_base_url: &'static str,
    /// The address cannot be edited.
    pub fixed_address: bool,
    /// A key is needed (a local server needs none).
    pub key_required: bool,
    /// The model the settings start with; empty means the user picks from the provider's list.
    pub default_model: &'static str,
    /// Whether `strict` is sent with the tools (servers that ignore it or reject it get none).
    pub strict_tools: bool,
    /// Whether the token limit is `max_completion_tokens` (OpenAI) rather than `max_tokens`.
    pub max_completion_tokens: bool,
}

/// The six presets, in the order the settings list them. None is selected by default.
pub const PRESETS: [Preset; 6] = [
    Preset {
        kind: ProviderKind::Anthropic,
        display_name: "Anthropic (Claude)",
        api: ApiStyle::Anthropic,
        default_base_url: "https://api.anthropic.com",
        fixed_address: true,
        key_required: true,
        default_model: DEFAULT_CLAUDE_MODEL,
        strict_tools: true,
        max_completion_tokens: false,
    },
    Preset {
        kind: ProviderKind::OpenAi,
        display_name: "OpenAI",
        api: ApiStyle::OpenAiCompatible,
        default_base_url: "https://api.openai.com/v1",
        fixed_address: true,
        key_required: true,
        default_model: "",
        strict_tools: true,
        max_completion_tokens: true,
    },
    Preset {
        kind: ProviderKind::Ollama,
        display_name: "Ollama (this computer)",
        api: ApiStyle::OpenAiCompatible,
        default_base_url: "http://localhost:11434/v1",
        fixed_address: false,
        key_required: false,
        default_model: "",
        strict_tools: false,
        max_completion_tokens: false,
    },
    Preset {
        kind: ProviderKind::LmStudio,
        display_name: "LM Studio (this computer)",
        api: ApiStyle::OpenAiCompatible,
        default_base_url: "http://localhost:1234/v1",
        fixed_address: false,
        key_required: false,
        default_model: "",
        strict_tools: false,
        max_completion_tokens: false,
    },
    Preset {
        kind: ProviderKind::LlamaCpp,
        display_name: "llama.cpp server (this computer)",
        api: ApiStyle::OpenAiCompatible,
        default_base_url: "http://localhost:8080/v1",
        fixed_address: false,
        key_required: false,
        default_model: "",
        strict_tools: false,
        max_completion_tokens: false,
    },
    Preset {
        kind: ProviderKind::Custom,
        display_name: "Custom (OpenAI-compatible)",
        api: ApiStyle::OpenAiCompatible,
        default_base_url: "",
        fixed_address: false,
        key_required: false,
        default_model: "",
        strict_tools: false,
        max_completion_tokens: false,
    },
];

impl ProviderKind {
    /// The stable id (settings, key names, the send log).
    pub fn id(self) -> &'static str {
        match self {
            Self::Anthropic => "anthropic",
            Self::OpenAi => "openai",
            Self::Ollama => "ollama",
            Self::LmStudio => "lm_studio",
            Self::LlamaCpp => "llama_cpp",
            Self::Custom => "custom",
        }
    }

    /// The kind with this id.
    pub fn from_id(id: &str) -> Option<Self> {
        PRESETS.iter().map(|p| p.kind).find(|k| k.id() == id)
    }

    /// The preset of this kind.
    pub fn preset(self) -> &'static Preset {
        PRESETS
            .iter()
            .find(|p| p.kind == self)
            .unwrap_or(&PRESETS[5])
    }
}

/// What a provider is, for the settings, the consent dialog and the log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderInfo {
    /// The kind.
    pub kind: ProviderKind,
    /// The name shown to the user.
    pub display_name: String,
    /// The host requests go to.
    pub host: String,
    /// Whether the host is this computer.
    pub is_local: bool,
    /// The model used when a request names none.
    pub model: String,
}

/// A model a provider offers, for the picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelInfo {
    /// The id to send.
    pub id: String,
    /// The name to show.
    pub display_name: String,
    /// The context window in tokens, when the provider says.
    pub context_window: Option<u64>,
    /// The largest answer in tokens, when the provider says.
    pub max_output: Option<u64>,
}

/// A chat model behind some address. Blocking, on the assistant's worker thread: there is no
/// async runtime.
pub trait ChatProvider: Send {
    /// What this provider is.
    fn info(&self) -> &ProviderInfo;
    /// What it can do.
    fn capabilities(&self) -> Capabilities;
    /// The models it offers.
    fn list_models(&mut self) -> Result<Vec<ModelInfo>, ProviderError>;
    /// Asks for one turn. `on` gets the events as they arrive and may stop the request by
    /// returning [`Flow::Stop`].
    fn send(
        &mut self,
        req: &ChatRequest,
        on: &mut dyn FnMut(StreamEvent) -> Flow,
    ) -> Result<ChatTurn, ProviderError>;
}
