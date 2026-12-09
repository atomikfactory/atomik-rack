//! What the program remembers about the assistant: `assistant.json`, next to `settings.json`.
//!
//! ```json
//! { "enabled": true, "active": "anthropic",
//!   "providers": [ { "kind": "anthropic", "name": "Anthropic (Claude)",
//!                    "base_url": "https://api.anthropic.com", "model": "claude-opus-5-5" } ],
//!   "consents": [ { "provider": "anthropic", "host": "api.anthropic.com" } ],
//!   "prices": [], "anonymise_names": false, "run_while_playing": true,
//!   "history": "per_project", "send_log_days": 30, "send_log_mb": 50 }
//! ```
//!
//! The file never holds a key: keys live in the system's key store, or in memory for the run
//! ([`atomik_ai::default_key_store`]). The assistant is **off** until a provider is set up and the
//! user has agreed to what is sent to it: `enabled` is the switch, `active` the provider in use,
//! and `consents` the agreements, one per provider and host (a change of host asks again).
//! Loading is lenient: a missing or unreadable file, a missing field or a value this build does not
//! know is the default. Saving is atomic ([`crate::keymap_store::write_atomic`]) and canonical.
//! These are app preferences, not part of the project.

use atomik_ai::{ModelPrice, PriceTable, ProviderConfig, ProviderKind, check_url, parse_url};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The file name.
pub const ASSISTANT_FILE: &str = "assistant.json";
/// The folder of the chat histories (one file per project), next to the settings file.
pub const HISTORY_DIR: &str = "assistant-history";

/// The assistant's file next to a settings file.
pub fn assistant_path(settings_path: &Path) -> PathBuf {
    settings_path.with_file_name(ASSISTANT_FILE)
}

/// The folder of the chat histories next to a settings file.
pub fn history_dir(settings_path: &Path) -> PathBuf {
    settings_path.with_file_name(HISTORY_DIR)
}

/// The least and the most days the send log may keep.
pub const SEND_LOG_DAYS: (u32, u32) = (1, 365);
/// The least and the most megabytes the send log may take.
pub const SEND_LOG_MB: (u32, u32) = (1, 500);
/// The longest text a name, an address or a model is kept at, in characters.
const MAX_TEXT: usize = 200;

/// What the chat history of a project does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HistoryMode {
    /// Kept in the application's data, one history per project.
    #[default]
    PerProject,
    /// Nothing is kept: a conversation ends with the project or the program.
    KeepNone,
}

/// A provider the user set up (never the key).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderEntry {
    /// The kind (a preset).
    pub kind: ProviderKind,
    /// The name the user gave it.
    pub name: String,
    /// The address; empty means the preset's own.
    pub base_url: String,
    /// The model to use; empty until one is picked.
    pub model: String,
}

/// An agreement to send to a provider's host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsentEntry {
    /// The provider kind id.
    pub provider: String,
    /// The host agreed to.
    pub host: String,
}

/// What is saved.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AssistantPrefs {
    /// The assistant is on. Off: no worker, no network client, no pane.
    pub enabled: bool,
    /// The provider in use (a kind id); `None` until one is chosen.
    pub active: Option<ProviderKind>,
    /// The providers set up.
    pub providers: Vec<ProviderEntry>,
    /// The agreements made.
    pub consents: Vec<ConsentEntry>,
    /// Prices the user set, over the built-in table.
    pub prices: Vec<ModelPrice>,
    /// Tracks, devices and clips are sent as `Track 3`, `Synth 2` instead of their names.
    pub anonymise_names: bool,
    /// The assistant works while the song plays.
    pub run_while_playing: bool,
    /// What the chat history does.
    pub history: HistoryMode,
    /// Days the send log keeps.
    pub send_log_days: u32,
    /// Megabytes the send log takes at most.
    pub send_log_mb: u32,
    /// MCP clients the user connects (Claude Code) may work on the open song through the live
    /// endpoint ([`crate::live_mcp`]). Set only by Yes in the consent box, and it is that agreement.
    pub mcp_clients: bool,
}

impl Default for AssistantPrefs {
    fn default() -> Self {
        Self {
            enabled: false,
            active: None,
            providers: Vec::new(),
            consents: Vec::new(),
            prices: Vec::new(),
            anonymise_names: false,
            run_while_playing: true,
            history: HistoryMode::PerProject,
            send_log_days: 30,
            send_log_mb: 50,
            mcp_clients: false,
        }
    }
}

/// `text` cut to [`MAX_TEXT`] characters with control characters dropped.
fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(MAX_TEXT)
        .collect::<String>()
        .trim()
        .to_owned()
}

impl ProviderEntry {
    /// A provider of `kind` with what its preset fills in.
    pub fn from_preset(kind: ProviderKind) -> Self {
        let p = kind.preset();
        Self {
            kind,
            name: p.display_name.to_owned(),
            base_url: p.default_base_url.to_owned(),
            model: p.default_model.to_owned(),
        }
    }

    /// What the provider factory builds from.
    pub fn config(&self) -> ProviderConfig {
        ProviderConfig {
            kind: self.kind,
            base_url: self.base_url.clone(),
            model: self.model.clone(),
        }
    }

    /// The address requests go to.
    pub fn effective_base_url(&self) -> String {
        self.config().effective_base_url()
    }

    /// The host requests go to; empty when the address is not one.
    pub fn host(&self) -> String {
        parse_url(&self.effective_base_url())
            .map(|p| p.host)
            .unwrap_or_default()
    }

    /// Whether the host is this computer.
    pub fn is_local(&self) -> bool {
        atomik_ai::is_local_host(&self.host())
    }

    /// Why the address cannot be used, in words (`None`: it can).
    pub fn address_problem(&self) -> Option<&'static str> {
        let url = self.effective_base_url();
        if url.is_empty() {
            return Some("Type the address of the server");
        }
        match check_url(&url) {
            Ok(_) => None,
            Err(atomik_ai::HttpError::Insecure(m)) if m.starts_with("plain http") => {
                Some("Only this computer may use plain http; every other address must be https")
            }
            Err(_) => Some("This is not an address the assistant can use"),
        }
    }
}

impl AssistantPrefs {
    /// The provider of `kind`, when it is set up.
    pub fn provider(&self, kind: ProviderKind) -> Option<&ProviderEntry> {
        self.providers.iter().find(|p| p.kind == kind)
    }

    /// The provider of `kind`, to edit.
    pub fn provider_mut(&mut self, kind: ProviderKind) -> Option<&mut ProviderEntry> {
        self.providers.iter_mut().find(|p| p.kind == kind)
    }

    /// The provider in use.
    pub fn active_provider(&self) -> Option<&ProviderEntry> {
        self.active.and_then(|k| self.provider(k))
    }

    /// Sets up a provider of `kind` (what its preset fills in). The first one becomes the one in
    /// use. Nothing is sent: the assistant stays off until the user agrees to what is sent.
    pub fn add_provider(&mut self, kind: ProviderKind) {
        if self.provider(kind).is_some() {
            return;
        }
        self.providers.push(ProviderEntry::from_preset(kind));
        if self.active.is_none() {
            self.active = Some(kind);
        }
    }

    /// Forgets the provider of `kind` and the agreement made for it.
    pub fn remove_provider(&mut self, kind: ProviderKind) {
        self.providers.retain(|p| p.kind != kind);
        self.consents.retain(|c| c.provider != kind.id());
        if self.active == Some(kind) {
            self.active = self.providers.first().map(|p| p.kind);
        }
        if self.active.is_none() {
            self.enabled = false;
        }
    }

    /// Whether the user agreed to send to the provider of `kind` at the host it has now. This is
    /// the question the request path asks: no request is made while it is `false`. A change of
    /// the provider's address is a different host and asks again.
    pub fn consented(&self, kind: ProviderKind) -> bool {
        let Some(p) = self.provider(kind) else {
            return false;
        };
        let host = p.host();
        !host.is_empty()
            && p.address_problem().is_none()
            && self
                .consents
                .iter()
                .any(|c| c.provider == kind.id() && c.host.eq_ignore_ascii_case(&host))
    }

    /// Records the agreement for the provider of `kind` at its host.
    pub fn grant(&mut self, kind: ProviderKind) {
        let Some(host) = self.provider(kind).map(ProviderEntry::host) else {
            return;
        };
        if host.is_empty() {
            return;
        }
        self.consents.retain(|c| c.provider != kind.id());
        self.consents.push(ConsentEntry {
            provider: kind.id().to_owned(),
            host,
        });
    }

    /// Takes the agreement for `kind` back.
    pub fn revoke(&mut self, kind: ProviderKind) {
        self.consents.retain(|c| c.provider != kind.id());
    }

    /// Whether the assistant may run: on, with a provider in use that the user agreed to.
    pub fn ready(&self) -> bool {
        self.enabled && self.active.is_some_and(|k| self.consented(k))
    }

    /// The prices in force: the built-in table with the user's over it.
    pub fn price_table(&self) -> PriceTable {
        let mut table = PriceTable::builtin();
        for p in &self.prices {
            table.set(p.clone());
        }
        table
    }

    /// Sets the price of a model (input and output, dollars per million tokens); the cache
    /// columns follow the same multipliers as the built-in table.
    pub fn set_price(&mut self, model: &str, input: f64, output: f64) {
        let model = clean(model);
        if model.is_empty()
            || !input.is_finite()
            || !output.is_finite()
            || input < 0.0
            || output < 0.0
        {
            return;
        }
        self.prices.retain(|p| p.model != model);
        self.prices.push(ModelPrice {
            model,
            input,
            cache_read: input * 0.1,
            cache_write: input * 1.25,
            output,
            as_of: "set by you".to_owned(),
        });
    }

    /// Forgets the user's price of a model.
    pub fn clear_price(&mut self, model: &str) {
        self.prices.retain(|p| p.model != model);
    }

    /// The prefs with every value brought into range: one provider per kind, texts cleaned and cut,
    /// the one in use among the providers, an agreement only for a provider that exists at the
    /// host it names, the retention inside its limits.
    #[must_use]
    pub fn sanitized(mut self) -> Self {
        let mut seen = Vec::new();
        self.providers.retain(|p| {
            let fresh = !seen.contains(&p.kind);
            seen.push(p.kind);
            fresh
        });
        for p in &mut self.providers {
            p.name = clean(&p.name);
            if p.name.is_empty() {
                p.name = p.kind.preset().display_name.to_owned();
            }
            p.base_url = clean(&p.base_url);
            p.model = clean(&p.model);
        }
        if self.active.is_some_and(|k| self.provider(k).is_none()) {
            self.active = None;
        }
        if self.active.is_none() {
            self.active = self.providers.first().map(|p| p.kind);
        }
        if self.active.is_none() {
            self.enabled = false;
        }
        let providers = self.providers.clone();
        self.consents.retain(|c| {
            providers
                .iter()
                .any(|p| p.kind.id() == c.provider && p.host().eq_ignore_ascii_case(&c.host))
        });
        self.prices.retain(|p| {
            !p.model.is_empty()
                && [p.input, p.cache_read, p.cache_write, p.output]
                    .iter()
                    .all(|v| v.is_finite() && *v >= 0.0)
        });
        self.send_log_days = self.send_log_days.clamp(SEND_LOG_DAYS.0, SEND_LOG_DAYS.1);
        self.send_log_mb = self.send_log_mb.clamp(SEND_LOG_MB.0, SEND_LOG_MB.1);
        self
    }

    /// The text of the file.
    pub fn to_json(&self) -> String {
        let mut text = serde_json::to_string_pretty(self).unwrap_or_default();
        text.push('\n');
        text
    }

    /// Reads the prefs at `path`: the defaults when the file is missing or unusable.
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str::<Self>(&text).ok())
            .unwrap_or_default()
            .sanitized()
    }

    /// Writes the prefs to `path`.
    ///
    /// # Errors
    /// The file cannot be written.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        crate::keymap_store::write_atomic(path, &self.to_json())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "atomik-assistant-prefs-{tag}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_assistant_is_off_with_no_provider_chosen() {
        let p = AssistantPrefs::default();
        assert!(!p.enabled && p.active.is_none() && p.providers.is_empty());
        assert!(!p.ready());
        assert!(p.run_while_playing, "on by default");
        assert_eq!(p.history, HistoryMode::PerProject);
        assert_eq!((p.send_log_days, p.send_log_mb), (30, 50));
    }

    #[test]
    fn a_provider_starts_from_its_preset() {
        let mut p = AssistantPrefs::default();
        p.add_provider(ProviderKind::Anthropic);
        p.add_provider(ProviderKind::Ollama);
        p.add_provider(ProviderKind::Ollama);
        assert_eq!(p.providers.len(), 2);
        assert_eq!(
            p.active,
            Some(ProviderKind::Anthropic),
            "the first one is in use"
        );
        let a = p.provider(ProviderKind::Anthropic).unwrap();
        assert_eq!(a.base_url, "https://api.anthropic.com");
        assert_eq!(a.model, "claude-opus-5-5");
        let o = p.provider(ProviderKind::Ollama).unwrap();
        assert_eq!(o.base_url, "http://localhost:11434/v1");
        assert_eq!(o.model, "", "no model is chosen for the user");
        assert!(o.is_local() && !a.is_local());
    }

    #[test]
    fn nothing_runs_without_consent_and_a_change_of_host_asks_again() {
        let mut p = AssistantPrefs::default();
        p.add_provider(ProviderKind::Custom);
        p.provider_mut(ProviderKind::Custom).unwrap().base_url =
            "https://one.example.com/v1".into();
        p.enabled = true;
        assert!(!p.consented(ProviderKind::Custom));
        assert!(!p.ready(), "on, but nothing was agreed to");
        p.grant(ProviderKind::Custom);
        assert!(p.consented(ProviderKind::Custom));
        assert!(p.ready());
        // Another host is another agreement.
        p.provider_mut(ProviderKind::Custom).unwrap().base_url =
            "https://two.example.com/v1".into();
        assert!(!p.consented(ProviderKind::Custom));
        assert!(!p.ready());
        // The same host with another path is still the agreed one.
        p.provider_mut(ProviderKind::Custom).unwrap().base_url =
            "https://one.example.com/other".into();
        assert!(p.consented(ProviderKind::Custom));
        p.revoke(ProviderKind::Custom);
        assert!(!p.consented(ProviderKind::Custom));
    }

    #[test]
    fn plain_http_is_only_for_this_computer() {
        let mut e = ProviderEntry::from_preset(ProviderKind::Custom);
        assert!(e.address_problem().is_some(), "no address yet");
        e.base_url = "http://example.com/v1".into();
        assert!(e.address_problem().is_some());
        e.base_url = "https://example.com/v1".into();
        assert!(e.address_problem().is_none());
        e.base_url = "http://localhost:8080/v1".into();
        assert!(e.address_problem().is_none());
        e.base_url = "ftp://example.com".into();
        assert!(e.address_problem().is_some());
        // A provider with a bad address is never consented to.
        let mut p = AssistantPrefs::default();
        p.providers.push(ProviderEntry {
            base_url: "http://example.com/v1".into(),
            ..ProviderEntry::from_preset(ProviderKind::Custom)
        });
        p.consents.push(ConsentEntry {
            provider: "custom".into(),
            host: "example.com".into(),
        });
        assert!(!p.consented(ProviderKind::Custom));
    }

    #[test]
    fn removing_a_provider_forgets_its_agreement() {
        let mut p = AssistantPrefs::default();
        p.add_provider(ProviderKind::Anthropic);
        p.add_provider(ProviderKind::OpenAi);
        p.grant(ProviderKind::Anthropic);
        p.enabled = true;
        p.remove_provider(ProviderKind::Anthropic);
        assert!(p.consents.is_empty());
        assert_eq!(p.active, Some(ProviderKind::OpenAi));
        p.remove_provider(ProviderKind::OpenAi);
        assert!(p.active.is_none() && !p.enabled);
    }

    #[test]
    fn the_file_round_trips_and_never_holds_a_key() {
        let d = dir("roundtrip");
        let path = assistant_path(&d.join("settings.json"));
        assert_eq!(path.file_name().unwrap(), ASSISTANT_FILE);
        let mut p = AssistantPrefs::default();
        p.add_provider(ProviderKind::Anthropic);
        p.grant(ProviderKind::Anthropic);
        p.enabled = true;
        p.anonymise_names = true;
        p.run_while_playing = false;
        p.history = HistoryMode::KeepNone;
        p.send_log_days = 7;
        p.send_log_mb = 20;
        p.set_price("my-model", 1.5, 3.0);
        p.save(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.to_lowercase().contains("api_key") && !text.contains("sk-"));
        assert_eq!(AssistantPrefs::load(&path), p);
        // An unchanged value writes identical bytes.
        let again = AssistantPrefs::load(&path);
        again.save(&path).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_missing_or_damaged_file_is_the_defaults() {
        let d = dir("lenient");
        let path = d.join(ASSISTANT_FILE);
        assert_eq!(AssistantPrefs::load(&path), AssistantPrefs::default());
        std::fs::write(&path, "{ not json").unwrap();
        assert_eq!(AssistantPrefs::load(&path), AssistantPrefs::default());
        std::fs::write(
            &path,
            r#"{"enabled": true, "send_log_days": 99999, "future": 1}"#,
        )
        .unwrap();
        let p = AssistantPrefs::load(&path);
        // On with no provider is not on.
        assert!(!p.enabled);
        assert_eq!(p.send_log_days, 365);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn an_agreement_survives_only_for_the_host_it_names() {
        let p = AssistantPrefs {
            providers: vec![ProviderEntry::from_preset(ProviderKind::Anthropic)],
            consents: vec![
                ConsentEntry {
                    provider: "anthropic".into(),
                    host: "api.anthropic.com".into(),
                },
                ConsentEntry {
                    provider: "anthropic".into(),
                    host: "elsewhere.example.com".into(),
                },
                ConsentEntry {
                    provider: "openai".into(),
                    host: "api.openai.com".into(),
                },
            ],
            ..AssistantPrefs::default()
        }
        .sanitized();
        assert_eq!(p.consents.len(), 1);
        assert_eq!(p.consents[0].host, "api.anthropic.com");
    }

    #[test]
    fn the_price_table_has_the_users_price_over_the_built_in_one() {
        let mut p = AssistantPrefs::default();
        let table = p.price_table();
        assert!(table.get("claude-opus-5-5").is_some());
        p.set_price("claude-opus-5-5", 1.0, 2.0);
        let opus = p.price_table().get("claude-opus-5-5").cloned().unwrap();
        assert!((opus.input - 1.0).abs() < 1e-9 && (opus.output - 2.0).abs() < 1e-9);
        p.clear_price("claude-opus-5-5");
        assert!((p.price_table().get("claude-opus-5-5").unwrap().input - 4.0).abs() < 1e-9);
        p.set_price("bad", f64::NAN, 1.0);
        p.set_price("", 1.0, 1.0);
        assert!(p.prices.is_empty());
    }
}
