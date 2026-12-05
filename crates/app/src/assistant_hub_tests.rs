//! The hub: consent gating at the transport, "Test connection" on its own thread, the key never
//! written to a file, and what Apply keeps.

use super::*;
use atomik_ai::MemoryKeyStore;
use atomik_ai::testing::{FakeHttp, FakeReply};
use std::path::PathBuf;

const FAKE_KEY: &str = "sk-test-FAKE";

fn dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("atomik-assistant-hub-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn models_reply() -> FakeReply {
    FakeReply::json(
        200,
        r#"{"data":[{"id":"claude-opus-5-5","display_name":"Claude Opus 5.5"},{"id":"claude-sonnet-5-5","display_name":"Claude Sonnet 5.5"}]}"#,
    )
}

fn hub_with(tag: &str) -> (AssistantHub, Arc<FakeHttp>, PathBuf) {
    let d = dir(tag);
    let settings = d.join("settings.json");
    let mut hub = AssistantHub::new(Some(&settings));
    let http = Arc::new(FakeHttp::new());
    hub.set_http(Arc::clone(&http) as Arc<dyn HttpPost>);
    hub.set_keys(Arc::new(MemoryKeyStore::new()));
    (hub, http, d)
}

fn wait(hub: &mut AssistantHub) -> TestOutcome {
    for _ in 0..2000 {
        if let Some(done) = hub.poll_test() {
            return done;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the test did not finish");
}

fn anthropic() -> ProviderEntry {
    ProviderEntry::from_preset(ProviderKind::Anthropic)
}

#[test]
fn a_test_is_refused_until_the_host_is_agreed_to_and_sends_nothing() {
    let (mut hub, http, d) = hub_with("consent");
    http.push(models_reply());
    let entry = anthropic();
    assert!(!hub.consented_entry(&entry));
    assert_eq!(hub.start_test(&entry), Err(TestRefusal::NoConsent));
    assert_eq!(http.count(), 0, "nothing was sent");
    hub.grant(&entry).unwrap();
    hub.set_key(ProviderKind::Anthropic, FAKE_KEY).unwrap();
    assert!(hub.consented_entry(&entry));
    hub.start_test(&entry).unwrap();
    let done = wait(&mut hub);
    assert!(done.ok, "{done:?}");
    assert_eq!(http.count(), 1);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn the_gate_refuses_a_host_that_was_not_agreed_to_and_logs_the_refusal() {
    let (hub, http, d) = hub_with("gate");
    http.push(models_reply());
    // Straight through the transport, as a request path would do.
    let transport = hub.transport();
    let meta = atomik_ai::ExchangeMeta {
        provider: "anthropic".into(),
        model: "m".into(),
        kinds: vec!["messages: 1".into()],
    };
    let req = HttpRequest::get("https://api.anthropic.com/v1/models", Vec::new());
    assert!(transport.send(&meta, req).is_err());
    assert_eq!(http.count(), 0);
    let records = hub.send_log().unwrap().read_all();
    assert_eq!(records.len(), 1, "a refusal is in the log too");
    assert!(records[0].error.as_deref().unwrap_or("").contains("agreed"));
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn a_bad_address_and_a_second_test_are_refused() {
    let (mut hub, http, d) = hub_with("refuse");
    let mut entry = ProviderEntry::from_preset(ProviderKind::Custom);
    entry.base_url = "http://example.com/v1".into();
    assert!(matches!(
        hub.start_test(&entry),
        Err(TestRefusal::BadAddress(_))
    ));
    entry.base_url = "https://example.com/v1".into();
    hub.grant(&entry).unwrap();
    http.push(FakeReply::json(200, r#"{"data":[]}"#));
    hub.start_test(&entry).unwrap();
    assert!(hub.test_running());
    assert_eq!(hub.start_test(&entry), Err(TestRefusal::Busy));
    let _ = wait(&mut hub);
    assert!(!hub.test_running());
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn the_test_fills_the_picker_and_every_request_is_in_the_send_log() {
    let (mut hub, http, d) = hub_with("picker");
    let entry = anthropic();
    hub.grant(&entry).unwrap();
    hub.set_key(ProviderKind::Anthropic, FAKE_KEY).unwrap();
    http.push(models_reply());
    hub.start_test(&entry).unwrap();
    let done = wait(&mut hub);
    assert!(done.ok);
    assert_eq!(done.models.len(), 2);
    assert_eq!(done.models[0].id, "claude-opus-5-5");
    assert_eq!(done.summary, "Connected: 2 models found");
    let records = hub.send_log().unwrap().read_all();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].provider, "anthropic");
    assert!(records[0].kinds.iter().any(|k| k.contains("model list")));
    assert!(
        !records[0].request_text.contains("FAKE"),
        "the key is redacted"
    );
    // The request really carried the key.
    assert!(
        http.requests()[0]
            .headers
            .iter()
            .any(|(_, v)| v == FAKE_KEY)
    );
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn a_refused_key_says_so() {
    let (mut hub, http, d) = hub_with("auth");
    let entry = anthropic();
    hub.grant(&entry).unwrap();
    hub.set_key(ProviderKind::Anthropic, FAKE_KEY).unwrap();
    http.push(FakeReply::json(
        401,
        r#"{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}"#,
    ));
    hub.start_test(&entry).unwrap();
    let done = wait(&mut hub);
    assert!(!done.ok);
    assert_eq!(done.summary, "The provider refused the key: check it");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn a_local_server_is_tested_for_tool_calls() {
    let (mut hub, http, d) = hub_with("local");
    let mut entry = ProviderEntry::from_preset(ProviderKind::Ollama);
    entry.model = "llama3".into();
    hub.grant(&entry).unwrap();
    http.push(FakeReply::json(
        200,
        r#"{"object":"list","data":[{"id":"llama3"},{"id":"qwen"}]}"#,
    ));
    // The probe: a streamed answer that calls the echo tool.
    let call = r#"data: {"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"c1","type":"function","function":{"name":"echo","arguments":"{\"text\":\"ok\"}"}}]},"finish_reason":null}]}

data: {"choices":[{"index":0,"delta":{},"finish_reason":"tool_calls"}]}

data: {"choices":[],"usage":{"prompt_tokens":5,"completion_tokens":3}}

data: [DONE]

"#;
    http.push(FakeReply::sse(&[call]));
    hub.start_test(&entry).unwrap();
    let done = wait(&mut hub);
    assert!(done.ok, "{done:?}");
    assert_eq!(done.tools, Some(true));
    assert_eq!(done.models.len(), 2);
    assert_eq!(done.summary, "Connected: 2 models found");
    let _ = std::fs::remove_dir_all(d);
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
fn the_key_is_in_no_file_the_assistant_writes() {
    let (mut hub, http, d) = hub_with("scan");
    let mut entry = anthropic();
    entry.model = "claude-opus-5-5".into();
    let mut prefs = hub.prefs().clone();
    prefs.add_provider(ProviderKind::Anthropic);
    prefs.provider_mut(ProviderKind::Anthropic).unwrap().model = "claude-opus-5-5".into();
    prefs.enabled = true;
    prefs.set_price("claude-opus-5-5", 3.0, 15.0);
    hub.apply(prefs).unwrap();
    hub.grant(&entry).unwrap();
    hub.set_key(ProviderKind::Anthropic, FAKE_KEY).unwrap();
    assert!(hub.has_key(ProviderKind::Anthropic));
    http.push(models_reply());
    hub.start_test(&entry).unwrap();
    assert!(wait(&mut hub).ok);
    // A request that failed carries no key either.
    http.push(FakeReply::json(500, r#"{"error":{"message":"boom"}}"#));
    hub.start_test(&entry).unwrap();
    let _ = wait(&mut hub);
    hub.send_log()
        .unwrap()
        .export(&d.join("exported.json"))
        .unwrap();
    let mut files = Vec::new();
    files_under(&d, &mut files);
    assert!(files.len() >= 3, "{files:?}");
    for name in [
        "assistant.json",
        "assistant-send-log.jsonl",
        "exported.json",
    ] {
        assert!(files.iter().any(|f| f.ends_with(name)), "{name}");
    }
    for f in files {
        let bytes = std::fs::read(&f).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(!text.contains("FAKE"), "the key reached {}", f.display());
        assert!(!text.contains(FAKE_KEY), "the key reached {}", f.display());
    }
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn apply_keeps_the_agreements_and_the_dialog_cannot_add_one() {
    let (mut hub, _http, d) = hub_with("apply");
    let entry = anthropic();
    hub.grant(&entry).unwrap();
    let mut edited = AssistantPrefs::default();
    edited.add_provider(ProviderKind::Anthropic);
    edited.grant(ProviderKind::Anthropic);
    edited.consents.push(crate::assistant_prefs::ConsentEntry {
        provider: "anthropic".into(),
        host: "evil.example.com".into(),
    });
    edited.enabled = true;
    edited.send_log_days = 7;
    hub.apply(edited).unwrap();
    assert_eq!(hub.prefs().consents.len(), 1);
    assert_eq!(hub.prefs().consents[0].host, "api.anthropic.com");
    assert!(hub.ready());
    assert_eq!(hub.send_log().unwrap().retention().days, 7);
    // It was saved.
    let again = AssistantHub::new(Some(&d.join("settings.json")));
    assert!(again.ready());
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn changing_the_host_asks_again_and_no_leaves_it_off() {
    let (mut hub, _http, d) = hub_with("host");
    let mut edited = AssistantPrefs::default();
    edited.add_provider(ProviderKind::Custom);
    edited.provider_mut(ProviderKind::Custom).unwrap().base_url =
        "https://one.example.com/v1".into();
    edited.enabled = true;
    hub.apply(edited.clone()).unwrap();
    let entry = hub.prefs().provider(ProviderKind::Custom).unwrap().clone();
    assert!(!hub.ready());
    hub.grant(&entry).unwrap();
    assert!(hub.ready());
    edited.provider_mut(ProviderKind::Custom).unwrap().base_url =
        "https://two.example.com/v1".into();
    hub.apply(edited).unwrap();
    assert!(!hub.ready(), "another host is not agreed to");
    hub.turn_off().unwrap();
    assert!(!hub.prefs().enabled);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn clear_history_removes_the_folder() {
    let (hub, _http, d) = hub_with("history");
    let h = d.join(crate::assistant_prefs::HISTORY_DIR);
    std::fs::create_dir_all(&h).unwrap();
    std::fs::write(h.join("a.json"), "{}").unwrap();
    assert!(hub.clear_history());
    assert!(!h.exists());
    assert!(!hub.clear_history());
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn a_shell_without_a_network_client_cannot_send() {
    let mut hub = AssistantHub::new(None);
    let entry = anthropic();
    hub.grant(&entry).unwrap();
    hub.set_key(ProviderKind::Anthropic, FAKE_KEY).unwrap();
    hub.start_test(&entry).unwrap();
    let done = wait(&mut hub);
    assert!(!done.ok);
    assert!(done.summary.starts_with("Could not connect"));
}

#[test]
fn a_missing_key_is_said_before_anything_is_sent() {
    let (mut hub, http, d) = hub_with("nokey");
    let entry = anthropic();
    hub.grant(&entry).unwrap();
    http.push(models_reply());
    hub.start_test(&entry).unwrap();
    let done = wait(&mut hub);
    assert!(!done.ok);
    assert_eq!(done.summary, "No key is set: paste it above and save it");
    assert_eq!(http.count(), 0, "nothing left the program");
    let _ = std::fs::remove_dir_all(d);
}
