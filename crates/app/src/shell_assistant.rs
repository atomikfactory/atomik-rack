//! The assistant in the shell: the hub, the consent question, the send log view, and what the
//! Assistant tab of the Settings dialog asks for.
//!
//! Nothing here sends anything by itself. "Test connection" is the one request the shell can start
//! (on its own thread, through the consent gate and into the send log), and it asks the consent
//! question first when the user has not agreed to send to the provider's host. Applying the
//! Settings dialog with the assistant on and no agreement yet asks the same question, so the first
//! use of a provider is always preceded by it. The request path of the conversation (built later)
//! asks [`Shell::assistant_may_send`] before it sends a thing.

use super::*;
use crate::assistant_hub::{AssistantHub, TestOutcome, TestRefusal};
use crate::assistant_prefs::AssistantPrefs;
use crate::assistant_tab::{AssistantAction, AssistantEnv};
use crate::consent_dialog::{ConsentDialog, ConsentOutcome, ConsentThen};
use crate::sendlog_view::{SendLogOutcome, SendLogView};
use atomik_ai::ProviderKind;

impl<B: AudioBackend> Shell<B> {
    /// The assistant's preferences, key store, send log and totals.
    pub fn assistant(&self) -> &AssistantHub {
        &self.assistant
    }

    /// The hub, to install a network client and a key store (the application window) or a fake
    /// one (tests).
    pub fn assistant_mut(&mut self) -> &mut AssistantHub {
        &mut self.assistant
    }

    /// The question the request path of the assistant asks before it sends: the assistant is on
    /// and the user agreed to send to the provider in use. It asks the consent question and says
    /// no when the agreement is missing.
    pub fn assistant_may_send(&mut self) -> bool {
        if self.assistant.ready() {
            return true;
        }
        if self.assistant.prefs().enabled
            && let Some(entry) = self.assistant.prefs().active_provider().cloned()
            && !self.assistant.consented(entry.kind)
        {
            self.ask_consent(entry, false);
        }
        false
    }

    /// The consent dialog, while it shows.
    pub fn consent_dialog(&self) -> Option<&ConsentDialog> {
        self.consent.as_ref()
    }

    /// The send log view, while it shows.
    pub fn send_log_view(&self) -> Option<&SendLogView> {
        self.send_log_view.as_ref()
    }

    /// Help > Assistant Send Log.
    pub(super) fn open_send_log(&mut self) {
        let records = self
            .assistant
            .send_log()
            .map(|log| log.read_all())
            .unwrap_or_default();
        self.send_log_view = Some(SendLogView::new(records));
        self.close_menubars();
        self.repaint = true;
    }

    /// What the Assistant tab shows about the world around its draft.
    pub(super) fn assistant_env(&self) -> AssistantEnv {
        let hub = &self.assistant;
        AssistantEnv {
            key_note: hub.key_note().to_owned(),
            keys: atomik_ai::PRESETS
                .iter()
                .map(|p| p.kind)
                .filter(|k| hub.has_key(*k))
                .collect(),
            consents: hub
                .prefs()
                .consents
                .iter()
                .filter_map(|c| Some((ProviderKind::from_id(&c.provider)?, c.host.clone())))
                .collect(),
            session: hub.totals().session(),
            month: hub.totals().month(),
            testing: hub.test_running(),
            mcp_status: self.live_mcp_status().to_owned(),
            mcp_command: self.live_mcp_command(),
        }
    }

    /// Hands the open dialog's Assistant tab the world as it is now.
    pub(super) fn refresh_assistant_tab(&mut self) {
        let env = self.assistant_env();
        if let Some(tab) = self.dialog.as_mut().and_then(|d| d.assistant_tab_mut()) {
            tab.set_env(env);
        }
        self.repaint = true;
    }

    fn assistant_message(&mut self, text: impl Into<String>) {
        let text = text.into();
        if let Some(tab) = self.dialog.as_mut().and_then(|d| d.assistant_tab_mut()) {
            tab.set_message(text);
        }
    }

    /// What the Assistant tab asked for at once.
    pub(super) fn assistant_action(&mut self, action: AssistantAction) -> Vec<ShellRequest> {
        match action {
            AssistantAction::SetKey(kind, secret) => {
                match self.assistant.set_key(kind, secret.expose()) {
                    Ok(()) => self.assistant_message("Key stored"),
                    Err(e) => self.assistant_message(format!("The key could not be stored: {e}")),
                }
                self.refresh_assistant_tab();
            }
            AssistantAction::RemoveKey(kind) => {
                match self.assistant.remove_key(kind) {
                    Ok(()) => self.assistant_message("Key removed"),
                    Err(e) => self.assistant_message(format!("The key could not be removed: {e}")),
                }
                self.refresh_assistant_tab();
            }
            AssistantAction::TakeBack(kind) => {
                if let Err(e) = self.assistant.revoke(kind) {
                    self.notify(format!("The assistant's settings were not saved: {e}"));
                }
                self.refresh_assistant_tab();
            }
            AssistantAction::ClearHistory => {
                if self.assistant.clear_history() {
                    self.notify("Chat history cleared");
                } else {
                    self.notify("There is no chat history to clear");
                }
            }
            AssistantAction::ClearSendLog => {
                match self.assistant.send_log().map(|log| log.clear()) {
                    Some(Ok(())) => self.notify("Send log cleared"),
                    Some(Err(e)) => self.notify(format!("The send log could not be cleared: {e}")),
                    None => {}
                }
            }
            AssistantAction::Test(entry) => self.assistant_test(entry),
            AssistantAction::McpClients(true) => {
                self.consent = Some(ConsentDialog::mcp_clients());
                self.repaint = true;
            }
            AssistantAction::McpClients(false) => {
                if let Err(e) = self.assistant.set_mcp_clients(false) {
                    self.notify(format!("The assistant's settings were not saved: {e}"));
                }
                self.refresh_assistant_tab();
            }
            AssistantAction::CopyMcpCommand => {
                let command = self.live_mcp_command();
                if !command.is_empty() {
                    atomik_ui::clipboard::write(&command);
                    self.assistant_message("Command copied");
                }
            }
        }
        Vec::new()
    }

    /// "Test connection": asks the consent question first when it has not been answered.
    fn assistant_test(&mut self, entry: crate::assistant_prefs::ProviderEntry) {
        if !self.assistant.consented_entry(&entry) && entry.address_problem().is_none() {
            self.ask_consent(entry, true);
            return;
        }
        self.start_assistant_test(&entry);
    }

    fn start_assistant_test(&mut self, entry: &crate::assistant_prefs::ProviderEntry) {
        match self.assistant.start_test(entry) {
            Ok(()) => {}
            Err(TestRefusal::Busy) => self.assistant_message("A test is already running"),
            Err(TestRefusal::NoConsent) => {
                self.assistant_message("Nothing was sent: you have not agreed to it yet");
            }
            Err(TestRefusal::BadAddress(why)) => self.assistant_message(why),
        }
        self.refresh_assistant_tab();
    }

    /// Opens the consent dialog for `entry`.
    pub(super) fn ask_consent(
        &mut self,
        entry: crate::assistant_prefs::ProviderEntry,
        then_test: bool,
    ) {
        let then = if then_test {
            ConsentThen::Test(entry.clone())
        } else {
            ConsentThen::Nothing
        };
        let key_where = self.assistant.key_note();
        self.consent = Some(ConsentDialog::new(entry, key_where, then));
        self.repaint = true;
    }

    /// An event for the consent dialog: `Some` when it took the event (it is modal).
    pub(super) fn consent_event(&mut self, event: &UiEvent) -> Option<Vec<ShellRequest>> {
        let size = self.size();
        let outcome = self.consent.as_mut()?.handle(event, size);
        self.repaint = true;
        match outcome {
            ConsentOutcome::Open => {}
            ConsentOutcome::Yes => {
                if let Some(d) = self.consent.take() {
                    let Some(entry) = d.entry().cloned() else {
                        // The MCP clients question.
                        if let Err(e) = self.assistant.set_mcp_clients(true) {
                            self.notify(format!("The assistant's settings were not saved: {e}"));
                        }
                        if let Some(tab) = self.dialog.as_mut().and_then(|d| d.assistant_tab_mut())
                        {
                            tab.set_mcp_clients(true);
                        }
                        self.refresh_assistant_tab();
                        return Some(Vec::new());
                    };
                    if let Err(e) = self.assistant.grant(&entry) {
                        self.notify(format!("The assistant's settings were not saved: {e}"));
                    }
                    let host = entry.host();
                    if let Some(tab) = self.dialog.as_mut().and_then(|d| d.assistant_tab_mut()) {
                        tab.note_consent(entry.kind, host);
                    }
                    if let ConsentThen::Test(e) = d.then() {
                        self.start_assistant_test(&e.clone());
                    }
                    self.refresh_assistant_tab();
                }
            }
            ConsentOutcome::No => {
                if self
                    .consent
                    .take()
                    .is_some_and(|d| *d.then() == ConsentThen::McpClients)
                {
                    if let Some(tab) = self.dialog.as_mut().and_then(|d| d.assistant_tab_mut()) {
                        tab.set_mcp_clients(false);
                    }
                    self.notify("No MCP client can connect");
                    return Some(Vec::new());
                }
                if let Err(e) = self.assistant.turn_off() {
                    self.notify(format!("The assistant's settings were not saved: {e}"));
                }
                if let Some(tab) = self.dialog.as_mut().and_then(|d| d.assistant_tab_mut()) {
                    tab.switch_off();
                }
                self.notify("The assistant stays off");
            }
        }
        Some(Vec::new())
    }

    /// An event for the send log view: `Some` when it took the event (it is modal).
    pub(super) fn send_log_event(&mut self, event: &UiEvent) -> Option<Vec<ShellRequest>> {
        let size = self.size();
        let outcome = self.send_log_view.as_mut()?.handle(event, size);
        self.repaint = true;
        match outcome {
            SendLogOutcome::Open => {}
            SendLogOutcome::Close => self.send_log_view = None,
            SendLogOutcome::Clear => {
                let cleared = self.assistant.send_log().map(|log| log.clear());
                let records = self
                    .assistant
                    .send_log()
                    .map(|log| log.read_all())
                    .unwrap_or_default();
                if let Some(v) = &mut self.send_log_view {
                    v.set_records(records);
                    v.set_message(match cleared {
                        Some(Err(e)) => format!("The send log could not be cleared: {e}"),
                        _ => "The send log is empty".to_owned(),
                    });
                }
            }
            SendLogOutcome::Export => return Some(vec![ShellRequest::PickExportSendLog]),
        }
        Some(Vec::new())
    }

    /// Writes the send log to the file the user picked.
    pub fn export_send_log_to(&mut self, path: &Path) {
        let result = self
            .assistant
            .send_log()
            .map_or(Ok(0), |log| log.export(path));
        match result {
            Ok(n) => {
                let text = format!("{n} records written to {}", path.display());
                if let Some(v) = &mut self.send_log_view {
                    v.set_message(text);
                }
            }
            Err(e) => {
                log::error!("cannot write the send log to {}: {e}", path.display());
                self.notify(format!("Could not write the send log: {e}"));
            }
        }
        self.repaint = true;
    }

    /// Takes the assistant preferences the Settings dialog edited, and asks the consent question
    /// when the assistant is on and the provider in use has none yet.
    pub(super) fn apply_assistant(&mut self, prefs: Option<AssistantPrefs>) {
        let Some(prefs) = prefs else { return };
        if let Err(e) = self.assistant.apply(prefs) {
            self.notify(format!("The assistant's settings were not saved: {e}"));
        }
        if self.assistant.prefs().enabled
            && let Some(entry) = self.assistant.prefs().active_provider().cloned()
            && !self.assistant.consented(entry.kind)
            && entry.address_problem().is_none()
        {
            self.ask_consent(entry, false);
        }
    }

    /// Per frame: the result of a "Test connection", when it is in.
    pub(super) fn poll_assistant(&mut self) {
        if let Some(outcome) = self.assistant.poll_test() {
            self.show_test_outcome(&outcome);
        }
        self.drive_assistant();
        self.drive_live_mcp();
    }

    fn show_test_outcome(&mut self, outcome: &TestOutcome) {
        if let Some(tab) = self.dialog.as_mut().and_then(|d| d.assistant_tab_mut()) {
            tab.set_test(outcome);
        }
        self.refresh_assistant_tab();
    }

    /// Paints the consent dialog and the send log view over everything else.
    pub(super) fn paint_assistant_modals(&self, canvas: &mut dyn Canvas, theme: &atomik_ui::Theme) {
        if let Some(view) = &self.send_log_view {
            view.paint(canvas, theme, self.size());
        }
        if let Some(d) = &self.consent {
            d.paint(canvas, theme, self.size());
        }
    }
}
