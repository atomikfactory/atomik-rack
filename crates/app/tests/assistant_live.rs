//! The live smoke test of the assistant: one small request to a real provider, to check that the
//! adapter, the transport and the send log work against the real service.
//!
//! It exists only behind the environment variable `ATOMIK_ASSIST_LIVE_KEY` (the key; never write
//! one in a file) and `#[ignore]`, so it never runs in CI and never runs by accident:
//!
//! ```text
//! ATOMIK_ASSIST_LIVE_KEY=... cargo test -p atomik-app --test assistant_live -- --ignored
//! ```
//!
//! `ATOMIK_ASSIST_LIVE_PROVIDER` picks `anthropic` (the default) or `openai`;
//! `ATOMIK_ASSIST_LIVE_MODEL` names the model (the default of the preset for Claude; required for
//! OpenAI). Without the key the test skips itself.

use atomik_ai::testing::MemorySink;
use atomik_ai::{
    ChatRequest, HttpPost, KeyStore, MemoryKeyStore, PriceTable, ProviderConfig, ProviderKind,
    SendLogSink, Transport, UreqPost, build_provider, key_id,
};
use std::sync::Arc;

#[test]
#[ignore = "needs a real key and the network: set ATOMIK_ASSIST_LIVE_KEY"]
fn a_real_provider_answers_one_small_request_and_it_is_in_the_send_log() {
    let Some(key) = std::env::var("ATOMIK_ASSIST_LIVE_KEY")
        .ok()
        .filter(|k| !k.trim().is_empty())
    else {
        eprintln!("skipped: ATOMIK_ASSIST_LIVE_KEY is not set");
        return;
    };
    let kind = match std::env::var("ATOMIK_ASSIST_LIVE_PROVIDER").as_deref() {
        Ok("openai") => ProviderKind::OpenAi,
        _ => ProviderKind::Anthropic,
    };
    let model = std::env::var("ATOMIK_ASSIST_LIVE_MODEL")
        .unwrap_or_else(|_| kind.preset().default_model.to_owned());
    let keys = Arc::new(MemoryKeyStore::new());
    keys.set(&key_id(kind), key.trim())
        .expect("the key is stored in memory");
    let sink = Arc::new(MemorySink::new());
    let transport = Transport::new(
        Arc::new(UreqPost::new()) as Arc<dyn HttpPost>,
        Arc::clone(&sink) as Arc<dyn SendLogSink>,
    );
    let config = ProviderConfig {
        kind,
        base_url: String::new(),
        model: model.clone(),
    };
    let mut provider = build_provider(&config, transport, keys, PriceTable::builtin())
        .expect("the provider is built");
    let mut req = ChatRequest::new(model);
    req.max_tokens = 64;
    req.messages.push(atomik_ai::Message::user_text(
        "Reply with the single word: ok",
    ));
    let mut streamed = String::new();
    let turn = provider
        .send(&req, &mut |e| {
            if let atomik_ai::StreamEvent::TextDelta(t) = e {
                streamed.push_str(&t);
            }
            atomik_ai::Flow::Continue
        })
        .expect("the provider answered");
    assert!(
        !turn.message.text().trim().is_empty(),
        "an answer came back"
    );
    assert_eq!(streamed, turn.message.text());
    let records = sink.records();
    assert_eq!(records.len(), 1, "the request is in the send log");
    assert!(records[0].status.is_some_and(|s| s == 200));
    assert!(
        !records[0].request_text.contains(key.trim()),
        "the key is not in the log"
    );
}
