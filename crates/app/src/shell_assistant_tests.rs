//! The assistant in the shell: the question before sending (over the Settings dialog too), the
//! test of a connection through it, the send log view and its export, and that the key is in no
//! file. Every request goes to a fake client: no test reaches the network.

use super::*;
use crate::assistant_prefs::{AssistantPrefs, ProviderEntry};
use crate::session::NullBackend;
use atomik_ai::testing::{FakeHttp, FakeReply};
use atomik_ai::{HttpPost, ProviderKind};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

pub(super) const FAKE_KEY: &str = "sk-test-FAKE";

pub(super) struct Config(pub(super) PathBuf);

impl Config {
    pub(super) fn new() -> Self {
        static N: AtomicU64 = AtomicU64::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("atomik-shell-assistant-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    pub(super) fn shell(&self, http: &Arc<FakeHttp>) -> Shell<NullBackend> {
        let session = LiveSession::new(NullBackend, AudioSettings::default(), false);
        let mut s = Shell::new(
            AppCore::new(session),
            ShellOptions {
                os: Some(atomik_ui::keymap::Os::Windows),
                profile: None,
                in_window_menu: true,
                settings_path: Some(self.0.join("settings.json")),
                ui_state_path: None,
                library_path: None,
                library_root: Some(self.0.join("Library")),
            },
        );
        s.handle(&UiEvent::ScaleChanged(1.0));
        s.handle(&UiEvent::Resize(Size::new(1000.0, 800.0)));
        s.assistant_mut()
            .set_http(Arc::clone(http) as Arc<dyn HttpPost>);
        // A key is stored for Claude: a test without one sends nothing at all.
        s.assistant()
            .set_key(ProviderKind::Anthropic, FAKE_KEY)
            .unwrap();
        s
    }
}

impl Drop for Config {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn settle(s: &mut Shell<NullBackend>) {
    for _ in 0..10_000 {
        s.frame();
        if !s.assistant().test_running() {
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    panic!("the test did not finish");
}

pub(super) fn click(s: &mut Shell<NullBackend>, at: Point) -> Vec<ShellRequest> {
    s.handle(&UiEvent::PointerDown {
        pos: at,
        button: PointerButton::Primary,
        modifiers: Modifiers::NONE,
        clicks: 1,
    })
}

fn escape(s: &mut Shell<NullBackend>) -> Vec<ShellRequest> {
    s.handle(&UiEvent::Key {
        key: Key::Escape,
        modifiers: Modifiers::NONE,
        pressed: true,
    })
}

pub(super) fn size() -> Size {
    Size::new(1000.0, 800.0)
}

fn models() -> FakeReply {
    FakeReply::json(
        200,
        r#"{"data":[{"id":"claude-opus-5-5","display_name":"Claude Opus 5.5"}]}"#,
    )
}

pub(super) fn claude() -> ProviderEntry {
    ProviderEntry::from_preset(ProviderKind::Anthropic)
}

pub(super) fn prefs_with_claude() -> AssistantPrefs {
    let mut p = AssistantPrefs::default();
    p.add_provider(ProviderKind::Anthropic);
    p.enabled = true;
    p
}

fn files_under(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            files_under(&p, out);
        } else {
            out.push(p);
        }
    }
}

#[test]
fn settings_has_the_assistant_page_last_and_it_starts_off() {
    let cfg = Config::new();
    let mut s = cfg.shell(&Arc::new(FakeHttp::new()));
    s.execute(AppCommand::AudioSettings);
    assert!(s.dialog_open());
    let tabs = crate::settings_dialog::Tab::ALL;
    assert_eq!(tabs[tabs.len() - 1], crate::settings_dialog::Tab::Assistant);
    let tab = s.dialog().unwrap().assistant_tab().unwrap();
    assert!(!tab.prefs().enabled);
    assert!(
        tab.prefs().providers.is_empty(),
        "none is chosen for the user"
    );
    assert!(!s.assistant().ready());
}

#[test]
fn a_test_asks_the_question_first_and_sends_nothing_until_yes() {
    let cfg = Config::new();
    let http = Arc::new(FakeHttp::new());
    http.push(models());
    let mut s = cfg.shell(&http);
    // Claude is set up (saved) but not agreed to.
    let mut set_up = AssistantPrefs::default();
    set_up.add_provider(ProviderKind::Anthropic);
    s.assistant_mut().apply(set_up).unwrap();
    s.execute(AppCommand::AudioSettings);
    s.assistant_action(crate::assistant_tab::AssistantAction::Test(claude()));
    // The question shows over the Settings dialog, and nothing was sent.
    assert!(s.consent_dialog().is_some() && s.dialog_open());
    assert_eq!(http.count(), 0);
    assert!(!s.assistant().consented(ProviderKind::Anthropic));
    let yes = s.consent_dialog().unwrap().yes_button(size()).center();
    click(&mut s, yes);
    assert!(s.consent_dialog().is_none());
    settle(&mut s);
    assert_eq!(http.count(), 1, "the test ran after the Yes");
    // The agreement is kept for the provider and host, in the file.
    let prefs = AssistantPrefs::load(&cfg.0.join("assistant.json"));
    assert!(prefs.consents.iter().any(|c| c.host == "api.anthropic.com"));
    // The answer reached the page: the picker has the model.
    let tab = s.dialog().unwrap().assistant_tab().unwrap();
    assert!(tab.models().iter().any(|m| m.id == "claude-opus-5-5"));
    // The request is in the send log.
    let log = s.assistant().send_log().unwrap().read_all();
    assert_eq!(log.len(), 1);
    assert_eq!(log[0].provider, "anthropic");
}

#[test]
fn no_leaves_the_assistant_off_and_sends_nothing() {
    let cfg = Config::new();
    let http = Arc::new(FakeHttp::new());
    let mut s = cfg.shell(&http);
    s.assistant_mut().apply(prefs_with_claude()).unwrap();
    assert!(s.assistant().prefs().enabled && !s.assistant().ready());
    assert!(!s.assistant_may_send(), "no agreement: no request");
    // Asking is what opens the question.
    assert!(s.consent_dialog().is_some());
    let no = s.consent_dialog().unwrap().no_button(size()).center();
    click(&mut s, no);
    assert!(s.consent_dialog().is_none());
    assert!(!s.assistant().prefs().enabled);
    assert!(!s.assistant_may_send());
    assert!(s.consent_dialog().is_none(), "off: it does not ask again");
    assert_eq!(http.count(), 0);
}

#[test]
fn the_request_path_may_send_only_after_the_agreement() {
    let cfg = Config::new();
    let http = Arc::new(FakeHttp::new());
    let mut s = cfg.shell(&http);
    s.assistant_mut().apply(prefs_with_claude()).unwrap();
    assert!(!s.assistant_may_send());
    let yes = s.consent_dialog().unwrap().yes_button(size()).center();
    click(&mut s, yes);
    assert!(s.assistant_may_send());
    assert!(s.assistant().ready());
    // A change of host asks again.
    let mut moved = AssistantPrefs::default();
    moved.add_provider(ProviderKind::Custom);
    moved.provider_mut(ProviderKind::Custom).unwrap().base_url =
        "https://one.example.com/v1".into();
    moved.enabled = true;
    s.assistant_mut().apply(moved.clone()).unwrap();
    assert!(!s.assistant_may_send());
    let yes = s.consent_dialog().unwrap().yes_button(size()).center();
    click(&mut s, yes);
    assert!(s.assistant_may_send());
    moved.provider_mut(ProviderKind::Custom).unwrap().base_url =
        "https://two.example.com/v1".into();
    s.assistant_mut().apply(moved).unwrap();
    assert!(!s.assistant_may_send(), "another host is not agreed to");
}

#[test]
fn applying_the_dialog_with_the_assistant_on_asks_the_question() {
    let cfg = Config::new();
    let mut s = cfg.shell(&Arc::new(FakeHttp::new()));
    s.apply_assistant(Some(prefs_with_claude()));
    let d = s.consent_dialog().expect("the first use asks");
    assert_eq!(d.entry().unwrap().kind, ProviderKind::Anthropic);
    // Esc answers No and leaves the assistant off.
    escape(&mut s);
    assert!(s.consent_dialog().is_none() && !s.assistant().prefs().enabled);
    // An assistant that is off asks nothing.
    s.apply_assistant(Some(AssistantPrefs::default()));
    assert!(s.consent_dialog().is_none());
}

#[test]
fn the_question_is_modal_over_the_settings_dialog() {
    let cfg = Config::new();
    let mut s = cfg.shell(&Arc::new(FakeHttp::new()));
    s.execute(AppCommand::AudioSettings);
    s.assistant_action(crate::assistant_tab::AssistantAction::Test(claude()));
    assert!(s.consent_dialog().is_some());
    // Esc goes to the question (No), not to the dialog behind it.
    escape(&mut s);
    assert!(s.consent_dialog().is_none());
    assert!(s.dialog_open(), "the Settings dialog is still open");
}

#[test]
fn a_key_is_stored_in_the_key_store_and_in_no_file() {
    let cfg = Config::new();
    let http = Arc::new(FakeHttp::new());
    http.push(models());
    let mut s = cfg.shell(&http);
    s.execute(AppCommand::AudioSettings);
    s.assistant_action(crate::assistant_tab::AssistantAction::SetKey(
        ProviderKind::Anthropic,
        atomik_ai::Secret::new(FAKE_KEY),
    ));
    assert!(s.assistant().has_key(ProviderKind::Anthropic));
    s.assistant_mut().apply(prefs_with_claude()).unwrap();
    s.assistant_mut().grant(&claude()).unwrap();
    s.assistant_action(crate::assistant_tab::AssistantAction::Test(claude()));
    settle(&mut s);
    assert_eq!(http.count(), 1);
    // The request carried the key; nothing written holds it.
    assert!(
        http.requests()[0]
            .headers
            .iter()
            .any(|(_, v)| v == FAKE_KEY)
    );
    let mut files = Vec::new();
    files_under(&cfg.0, &mut files);
    assert!(files.iter().any(|f| f.ends_with("assistant.json")));
    assert!(
        files
            .iter()
            .any(|f| f.ends_with("assistant-send-log.jsonl"))
    );
    for f in files {
        let text = String::from_utf8_lossy(&std::fs::read(&f).unwrap()).into_owned();
        assert!(!text.contains("FAKE"), "the key reached {}", f.display());
    }
    // Forgetting it.
    s.assistant_action(crate::assistant_tab::AssistantAction::RemoveKey(
        ProviderKind::Anthropic,
    ));
    assert!(!s.assistant().has_key(ProviderKind::Anthropic));
}

#[test]
fn help_opens_the_send_log_and_export_asks_for_a_file() {
    let cfg = Config::new();
    let http = Arc::new(FakeHttp::new());
    http.push(models());
    let mut s = cfg.shell(&http);
    s.assistant_mut().grant(&claude()).unwrap();
    s.assistant_action(crate::assistant_tab::AssistantAction::Test(claude()));
    settle(&mut s);
    s.execute(AppCommand::AssistantSendLog);
    let v = s.send_log_view().expect("the view is open");
    assert_eq!(v.rows().len(), 1);
    assert!(s.modal_open());
    // Select the row: the request shows, key hidden.
    let row = Point::new(
        s.send_log_view().unwrap().rect(size()).x0 + 80.0,
        s.send_log_view().unwrap().rect(size()).y0 + 52.0 + 24.0 + 11.0,
    );
    click(&mut s, row);
    assert!(s.send_log_view().unwrap().selected().is_some());
    // Export asks the platform for a file, then writes the records.
    let export = s.send_log_view().unwrap().export_button(size()).center();
    assert_eq!(click(&mut s, export), vec![ShellRequest::PickExportSendLog]);
    let dest = cfg.0.join("out.json");
    s.export_send_log_to(&dest);
    let text = std::fs::read_to_string(&dest).unwrap();
    assert!(text.contains("api.anthropic.com") && !text.contains("FAKE"));
    // Clear empties it, Esc closes it.
    let clear = s.send_log_view().unwrap().clear_button(size()).center();
    click(&mut s, clear);
    assert!(s.send_log_view().unwrap().rows().is_empty());
    assert!(s.assistant().send_log().unwrap().read_all().is_empty());
    escape(&mut s);
    assert!(s.send_log_view().is_none());
}

#[test]
fn the_help_menu_lists_the_send_log() {
    let cfg = Config::new();
    let s = cfg.shell(&Arc::new(FakeHttp::new()));
    let _ = s;
    assert_eq!(
        AppCommand::AssistantSendLog.command_id(),
        Some(("help.assistant_send_log", None))
    );
    assert_eq!(
        AppCommand::from_command("help.assistant_send_log", None),
        Some(AppCommand::AssistantSendLog)
    );
}

#[test]
fn a_fresh_shell_without_a_client_cannot_send() {
    let cfg = Config::new();
    let session = LiveSession::new(NullBackend, AudioSettings::default(), false);
    let mut s = Shell::new(
        AppCore::new(session),
        ShellOptions {
            os: Some(atomik_ui::keymap::Os::Windows),
            profile: None,
            in_window_menu: true,
            settings_path: Some(cfg.0.join("settings.json")),
            ui_state_path: None,
            library_path: None,
            library_root: Some(cfg.0.join("Library")),
        },
    );
    s.assistant()
        .set_key(ProviderKind::Anthropic, FAKE_KEY)
        .unwrap();
    s.assistant_mut().grant(&claude()).unwrap();
    s.assistant_action(crate::assistant_tab::AssistantAction::Test(claude()));
    settle(&mut s);
    let log = s.assistant().send_log().unwrap().read_all();
    assert_eq!(log.len(), 1);
    assert!(
        log[0]
            .error
            .as_deref()
            .is_some_and(|e| e.contains("no network"))
    );
}
