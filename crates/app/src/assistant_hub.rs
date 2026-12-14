//! The application's side of the assistant that exists before any conversation does: the
//! preferences, the key store, the send log, the cost totals, and "Test connection".
//!
//! A shell has one [`AssistantHub`]. A shell that is not the application window (a test, the MCP
//! session) has no network client: its hub talks through [`OfflinePost`] and keeps keys in memory.
//! The application window installs the real client and the system's key store
//! ([`AssistantHub::install_system`]).
//!
//! Everything that leaves the program goes through a [`ConsentGate`]: a request to a host the user
//! has not agreed to is refused before it is made, whatever asked for it, and the refusal is in the
//! send log like any other request. "Test connection" is the only request built here; it runs on
//! its own thread and never on the interface thread.

use crate::assist::agent::ProviderMaker;
use crate::assistant_prefs::{AssistantPrefs, ProviderEntry, assistant_path, history_dir};
use atomik_ai::{
    ApiStyle, ChatProvider, CostTotals, FanOutSink, FileSendLog, HttpError, HttpPost, HttpRequest,
    HttpResponse, KeyStore, KeyStoreChoice, MemoryKeyStore, OpenAiProvider, ProviderError,
    ProviderKind, Retention, SEND_LOG_FILE, SendLogSink, TOTALS_FILE, Transport, build_provider,
    key_id, parse_url,
};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex};

/// The client of a shell that cannot reach the network.
#[derive(Debug, Default, Clone, Copy)]
pub struct OfflinePost;

impl HttpPost for OfflinePost {
    fn send(&self, _request: &HttpRequest) -> Result<HttpResponse, HttpError> {
        Err(HttpError::Network(
            "this window has no network connection".into(),
        ))
    }
}

/// A client that only sends to the hosts the user agreed to.
pub struct ConsentGate {
    inner: Arc<dyn HttpPost>,
    allowed: Arc<Mutex<BTreeSet<String>>>,
}

impl std::fmt::Debug for ConsentGate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConsentGate").finish_non_exhaustive()
    }
}

impl HttpPost for ConsentGate {
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, HttpError> {
        let host = parse_url(&request.url)
            .map(|p| p.host.to_ascii_lowercase())
            .unwrap_or_default();
        let agreed = self
            .allowed
            .lock()
            .is_ok_and(|allowed| allowed.contains(&host));
        if !agreed {
            return Err(HttpError::Network(format!(
                "nothing is sent to {host}: you have not agreed to it"
            )));
        }
        self.inner.send(request)
    }
}

/// A model of the provider's list, for the picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelRow {
    /// The id to send.
    pub id: String,
    /// The name to show.
    pub name: String,
}

/// What a test of a connection found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestOutcome {
    /// The provider tested.
    pub kind: ProviderKind,
    /// The connection works.
    pub ok: bool,
    /// What to say, in words (`{n}` already filled in).
    pub summary: String,
    /// The models the provider listed (empty when it listed none).
    pub models: Vec<ModelRow>,
    /// Whether the server calls tools (OpenAI-compatible servers only; `None`: not tested).
    pub tools: Option<bool>,
}

/// Why a test could not start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TestRefusal {
    /// A test is running.
    Busy,
    /// The user has not agreed to send to this provider's host.
    NoConsent,
    /// The address cannot be used.
    BadAddress(&'static str),
}

struct TestJob {
    rx: Receiver<TestOutcome>,
}

/// The assistant's preferences and what stands behind them.
pub struct AssistantHub {
    prefs: AssistantPrefs,
    path: Option<PathBuf>,
    history: Option<PathBuf>,
    keys: Arc<dyn KeyStore>,
    key_note: &'static str,
    key_persistent: bool,
    http: Arc<dyn HttpPost>,
    allowed: Arc<Mutex<BTreeSet<String>>>,
    send_log: Option<Arc<FileSendLog>>,
    totals: Arc<CostTotals>,
    test: Option<TestJob>,
    /// A provider that stands in for the real one (tests and the QA session): nothing leaves.
    stand_in: Option<ProviderMaker>,
    /// What the stand-in provider takes.
    stand_in_caps: atomik_ai::Capabilities,
}

/// What a request needs to know about the provider in use.
pub struct ProviderSetup {
    /// Makes the provider (on the worker).
    pub maker: ProviderMaker,
    /// The model to ask for.
    pub model: String,
    /// How hard to think.
    pub effort: atomik_ai::Effort,
    /// The prices to show the cost with.
    pub prices: atomik_ai::PriceTable,
    /// What the provider takes (pictures, audio): decides what "Include audio" can send.
    pub capabilities: atomik_ai::Capabilities,
    /// The provider runs on this computer: its requests have no wall-time limit (a slow local
    /// model is watched, not timed; the user's Stop ends it).
    pub local: bool,
}

impl std::fmt::Debug for AssistantHub {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AssistantHub")
            .field("prefs", &self.prefs)
            .finish_non_exhaustive()
    }
}

impl AssistantHub {
    /// The hub of a program whose settings file is `settings_path` (`None`: nothing is read or
    /// written). It starts with keys in memory and no network client.
    pub fn new(settings_path: Option<&Path>) -> Self {
        let path = settings_path.map(assistant_path);
        let history = settings_path.map(history_dir);
        let prefs = path
            .as_deref()
            .map(AssistantPrefs::load)
            .unwrap_or_default();
        let send_log = settings_path.map(|s| {
            Arc::new(FileSendLog::open(
                s.with_file_name(SEND_LOG_FILE),
                retention_of(&prefs),
            ))
        });
        let totals = Arc::new(CostTotals::open(
            settings_path.map(|s| s.with_file_name(TOTALS_FILE)),
        ));
        let mut hub = Self {
            prefs,
            path,
            history,
            keys: Arc::new(MemoryKeyStore::new()),
            key_note: atomik_ai::NOTE_MEMORY,
            key_persistent: false,
            http: Arc::new(OfflinePost),
            allowed: Arc::new(Mutex::new(BTreeSet::new())),
            send_log,
            totals,
            test: None,
            stand_in: None,
            stand_in_caps: atomik_ai::Capabilities::default(),
        };
        hub.sync_allowed();
        hub
    }

    /// Installs the network client and the key store of the application window.
    pub fn install_system(&mut self, http: Arc<dyn HttpPost>, keys: KeyStoreChoice) {
        self.http = http;
        self.keys = keys.store;
        self.key_persistent = keys.persistent;
        self.key_note = keys.note;
    }

    /// Installs a client (tests).
    pub fn set_http(&mut self, http: Arc<dyn HttpPost>) {
        self.http = http;
    }

    /// Installs a key store (tests).
    pub fn set_keys(&mut self, keys: Arc<dyn KeyStore>) {
        self.keys = keys;
    }

    /// The preferences.
    pub fn prefs(&self) -> &AssistantPrefs {
        &self.prefs
    }

    /// Where the keys are kept, in words.
    pub fn key_note(&self) -> &'static str {
        self.key_note
    }

    /// Whether keys survive the end of the program.
    pub fn keys_persist(&self) -> bool {
        self.key_persistent
    }

    /// The cost totals.
    pub fn totals(&self) -> &Arc<CostTotals> {
        &self.totals
    }

    /// The send log file, when this program has a data folder.
    pub fn send_log(&self) -> Option<&Arc<FileSendLog>> {
        self.send_log.as_ref()
    }

    /// The question the request path asks before anything is sent: did the user agree to send to
    /// this provider's host?
    pub fn consented(&self, kind: ProviderKind) -> bool {
        self.prefs.consented(kind)
    }

    /// Whether the assistant may run (on, a provider in use, agreed to; or a stand-in provider is
    /// installed and the assistant is on).
    pub fn ready(&self) -> bool {
        self.prefs.ready() || (self.stand_in.is_some() && self.prefs.enabled)
    }

    /// The folder of the saved chat histories, when this program has a data folder.
    pub fn history_folder(&self) -> Option<&Path> {
        self.history.as_deref()
    }

    /// Installs a provider that stands in for the real one (a scripted model of a test or of the
    /// QA session). Nothing is sent anywhere while it is installed, so no agreement is asked.
    pub fn set_stand_in(&mut self, maker: Option<ProviderMaker>) {
        self.stand_in = maker;
    }

    /// Sets what the stand-in provider takes (tests and the QA session): by default nothing but
    /// text.
    pub fn set_stand_in_capabilities(&mut self, caps: atomik_ai::Capabilities) {
        self.stand_in_caps = caps;
    }

    /// Whether a stand-in provider is installed.
    pub fn has_stand_in(&self) -> bool {
        self.stand_in.is_some()
    }

    /// Turns the assistant on without a provider, for a test or the QA session.
    pub fn force_enabled(&mut self, on: bool) {
        self.prefs.enabled = on;
    }

    /// What a request needs: how to make the provider in use, the model, the effort and the
    /// prices. The provider is built on the worker, through the consent gate and the send log.
    ///
    /// # Errors
    /// A sentence for the user: no provider is set up.
    pub fn provider_setup(&self) -> Result<ProviderSetup, String> {
        if let Some(maker) = &self.stand_in {
            return Ok(ProviderSetup {
                maker: Arc::clone(maker),
                model: "fake-model".to_owned(),
                effort: atomik_ai::DEFAULT_EFFORT,
                prices: atomik_ai::PriceTable::builtin(),
                capabilities: self.stand_in_caps,
                local: false,
            });
        }
        let entry = self
            .prefs
            .active_provider()
            .cloned()
            .ok_or_else(|| "No provider is set up".to_owned())?;
        let config = entry.config();
        let local = atomik_ai::parse_url(&config.effective_base_url())
            .is_ok_and(|u| atomik_ai::is_local_host(&u.host));
        let transport = self.transport();
        let keys = Arc::clone(&self.keys);
        let prices = self.prefs.price_table();
        let maker_prices = prices.clone();
        let maker: ProviderMaker = Arc::new(move || {
            build_provider(
                &config,
                transport.clone(),
                Arc::clone(&keys),
                maker_prices.clone(),
            )
            .map_err(|e| e.to_string())
        });
        Ok(ProviderSetup {
            maker,
            capabilities: atomik_ai::default_capabilities(entry.kind, &entry.model),
            model: entry.model.clone(),
            effort: atomik_ai::DEFAULT_EFFORT,
            prices,
            local,
        })
    }

    /// Whether a key is stored for `kind`.
    pub fn has_key(&self, kind: ProviderKind) -> bool {
        self.keys
            .get(&key_id(kind))
            .ok()
            .flatten()
            .is_some_and(|k| !k.is_empty())
    }

    /// Stores the key of `kind`. The key goes to the key store and nowhere else.
    ///
    /// # Errors
    /// The key store refused (in words, without the key).
    pub fn set_key(&self, kind: ProviderKind, key: &str) -> Result<(), String> {
        self.keys
            .set(&key_id(kind), key.trim())
            .map_err(|e| e.to_string())
    }

    /// Forgets the key of `kind`.
    ///
    /// # Errors
    /// The key store refused.
    pub fn remove_key(&self, kind: ProviderKind) -> Result<(), String> {
        self.keys.delete(&key_id(kind)).map_err(|e| e.to_string())
    }

    /// Hosts the gate lets through: those of the agreements that still hold.
    fn sync_allowed(&mut self) {
        let hosts: BTreeSet<String> = self
            .prefs
            .consents
            .iter()
            .map(|c| c.host.to_ascii_lowercase())
            .collect();
        if let Ok(mut allowed) = self.allowed.lock() {
            *allowed = hosts;
        }
    }

    /// Takes the preferences the Settings dialog edited. The agreements are not the dialog's to
    /// change (they are made in the consent dialog), so the ones in force stay; the rest is
    /// brought into range, kept in the file and applied (the retention of the send log).
    ///
    /// # Errors
    /// The file could not be written (the preferences are used anyway).
    pub fn apply(&mut self, mut edited: AssistantPrefs) -> Result<(), String> {
        edited.consents = self.prefs.consents.clone();
        // An agreement, changed only by the consent box (see `set_mcp_clients`).
        edited.mcp_clients = self.prefs.mcp_clients;
        let edited = edited.sanitized();
        // A provider the user removed takes its key with it.
        for gone in self
            .prefs
            .providers
            .iter()
            .map(|p| p.kind)
            .filter(|k| edited.provider(*k).is_none())
        {
            let _ = self.keys.delete(&key_id(gone));
        }
        self.prefs = edited;
        self.sync_allowed();
        if let Some(log) = &self.send_log {
            log.set_retention(retention_of(&self.prefs));
        }
        self.save()
    }

    /// Records the agreement to send to the host of `entry`.
    ///
    /// # Errors
    /// The file could not be written (the agreement holds for this run anyway).
    pub fn grant(&mut self, entry: &ProviderEntry) -> Result<(), String> {
        let host = entry.host();
        if host.is_empty() {
            return Ok(());
        }
        self.prefs
            .consents
            .retain(|c| c.provider != entry.kind.id());
        self.prefs
            .consents
            .push(crate::assistant_prefs::ConsentEntry {
                provider: entry.kind.id().to_owned(),
                host,
            });
        self.sync_allowed();
        self.save()
    }

    /// Takes the agreement for `kind` back.
    ///
    /// # Errors
    /// The file could not be written (the agreement is gone for this run anyway).
    pub fn revoke(&mut self, kind: ProviderKind) -> Result<(), String> {
        self.prefs.revoke(kind);
        self.sync_allowed();
        self.save()
    }

    /// Lets MCP clients work on the open song, or stops them (the agreement of the consent box,
    /// or the switch going off), and saves at once.
    ///
    /// # Errors
    /// The file could not be written.
    pub fn set_mcp_clients(&mut self, on: bool) -> Result<(), String> {
        self.prefs.mcp_clients = on;
        self.save()
    }

    /// Turns the assistant off (the answer No to the consent dialog leaves it so).
    ///
    /// # Errors
    /// The file could not be written.
    pub fn turn_off(&mut self) -> Result<(), String> {
        self.prefs.enabled = false;
        self.save()
    }

    fn save(&self) -> Result<(), String> {
        match &self.path {
            Some(p) => self.prefs.save(p),
            None => Ok(()),
        }
    }

    /// Whether the user agreed to send to the host of `entry` (the entry being edited may not be
    /// saved yet).
    pub fn consented_entry(&self, entry: &ProviderEntry) -> bool {
        let host = entry.host();
        !host.is_empty()
            && entry.address_problem().is_none()
            && self
                .prefs
                .consents
                .iter()
                .any(|c| c.provider == entry.kind.id() && c.host.eq_ignore_ascii_case(&host))
    }

    /// The transport every request of the assistant goes through: the gate, and a record in the
    /// send log and the cost totals for each request.
    fn transport(&self) -> Transport {
        let mut sinks: Vec<Arc<dyn SendLogSink>> = Vec::new();
        if let Some(log) = &self.send_log {
            sinks.push(Arc::clone(log) as Arc<dyn SendLogSink>);
        }
        sinks.push(Arc::clone(&self.totals) as Arc<dyn SendLogSink>);
        let gate = ConsentGate {
            inner: Arc::clone(&self.http),
            allowed: Arc::clone(&self.allowed),
        };
        Transport::new(Arc::new(gate), Arc::new(FanOutSink::new(sinks)))
    }

    /// Starts "Test connection" for `entry` on its own thread.
    ///
    /// # Errors
    /// [`TestRefusal`]: a test is running, the user has not agreed to send to the host, or the
    /// address is not usable. Nothing is sent in any of those cases.
    pub fn start_test(&mut self, entry: &ProviderEntry) -> Result<(), TestRefusal> {
        if self.test.is_some() {
            return Err(TestRefusal::Busy);
        }
        if let Some(why) = entry.address_problem() {
            return Err(TestRefusal::BadAddress(why));
        }
        if !self.consented_entry(entry) {
            return Err(TestRefusal::NoConsent);
        }
        let (tx, rx) = channel();
        let entry = entry.clone();
        let transport = self.transport();
        let keys = Arc::clone(&self.keys);
        let prices = self.prefs.price_table();
        let spawned = std::thread::Builder::new()
            .name("atomik-assist-test".into())
            .spawn(move || {
                let _ = tx.send(run_test(&entry, transport, keys, prices));
            });
        match spawned {
            Ok(_) => {
                self.test = Some(TestJob { rx });
                Ok(())
            }
            Err(_) => Err(TestRefusal::Busy),
        }
    }

    /// Whether a test is running.
    pub fn test_running(&self) -> bool {
        self.test.is_some()
    }

    /// The result of the test, once it is done.
    pub fn poll_test(&mut self) -> Option<TestOutcome> {
        let job = self.test.as_ref()?;
        match job.rx.try_recv() {
            Ok(outcome) => {
                self.test = None;
                Some(outcome)
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                self.test = None;
                None
            }
        }
    }

    /// Deletes the saved chat histories. Returns whether there was anything to delete.
    pub fn clear_history(&self) -> bool {
        self.history
            .as_ref()
            .is_some_and(|dir| std::fs::remove_dir_all(dir).is_ok())
    }
}

fn retention_of(prefs: &AssistantPrefs) -> Retention {
    Retention {
        days: prefs.send_log_days,
        max_bytes: u64::from(prefs.send_log_mb) * 1_000_000,
    }
}

fn failed(kind: ProviderKind, e: &ProviderError) -> TestOutcome {
    let summary = match e {
        ProviderError::Auth(m) if m.contains("no key is set") => {
            "No key is set: paste it above and save it".to_owned()
        }
        ProviderError::Auth(_) => "The provider refused the key: check it".to_owned(),
        ProviderError::Network(m) => format!("Could not connect: {m}"),
        other => format!("The test failed: {other}"),
    };
    TestOutcome {
        kind,
        ok: false,
        summary,
        models: Vec::new(),
        tools: None,
    }
}

/// What a test that listed `found` models says (English: the page puts it in the language).
fn connected(found: Option<usize>) -> String {
    match found {
        Some(1) => "Connected: 1 model found".to_owned(),
        Some(n) => format!("Connected: {n} models found"),
        None => "Connected: this server has no list of models".to_owned(),
    }
}

fn rows(models: Vec<atomik_ai::ModelInfo>) -> Vec<ModelRow> {
    models
        .into_iter()
        .map(|m| ModelRow {
            name: m.display_name,
            id: m.id,
        })
        .collect()
}

/// "Test connection": lists the models, and for a server of the OpenAI family with a model
/// chosen, finds out whether it calls tools. Every request is in the send log.
fn run_test(
    entry: &ProviderEntry,
    transport: Transport,
    keys: Arc<dyn KeyStore>,
    prices: atomik_ai::PriceTable,
) -> TestOutcome {
    let kind = entry.kind;
    let config = entry.config();
    match kind.preset().api {
        ApiStyle::Anthropic => {
            let mut provider = match build_provider(&config, transport, keys, prices) {
                Ok(p) => p,
                Err(e) => return failed(kind, &e),
            };
            match provider.list_models() {
                Ok(models) => {
                    let models = rows(models);
                    TestOutcome {
                        kind,
                        ok: true,
                        summary: connected(Some(models.len())),
                        models,
                        tools: None,
                    }
                }
                Err(e) => failed(kind, &e),
            }
        }
        ApiStyle::OpenAiCompatible => {
            let mut provider = match OpenAiProvider::new(
                kind,
                transport,
                keys,
                key_id(kind),
                config.effective_base_url(),
                config.model.clone(),
            ) {
                Ok(p) => p,
                Err(e) => return failed(kind, &e),
            };
            provider.set_prices(prices);
            if config.model.is_empty() {
                // No model to try yet: the list is all there is to find out.
                return match provider.list_models() {
                    Ok(models) => {
                        let models = rows(models);
                        TestOutcome {
                            kind,
                            ok: true,
                            summary: connected(Some(models.len())),
                            models,
                            tools: None,
                        }
                    }
                    Err(
                        e @ (ProviderError::Auth(_)
                        | ProviderError::Network(_)
                        | ProviderError::InsecureAddress(_)),
                    ) => failed(kind, &e),
                    Err(_) => TestOutcome {
                        kind,
                        ok: true,
                        summary: connected(None),
                        models: Vec::new(),
                        tools: None,
                    },
                };
            }
            // The probe lists the models first and then tries a tool call.
            match provider.probe(&config.model) {
                Ok(report) => TestOutcome {
                    kind,
                    ok: true,
                    summary: connected(report.models_listed),
                    models: rows(report.models),
                    tools: Some(report.capabilities.tools),
                },
                Err(e) => failed(kind, &e),
            }
        }
    }
}

#[cfg(test)]
#[path = "assistant_hub_tests.rs"]
mod tests;
