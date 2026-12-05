//! Shared helpers of the provider tests: a provider over a fake transport.

#![allow(dead_code)]

use atomik_ai::testing::{FakeHttp, MemorySink, fake_transport};
use atomik_ai::{
    AnthropicProvider, ChatProvider, ChatRequest, ChatTurn, Flow, KeyStore, MemoryKeyStore,
    Message, OpenAiProvider, ProviderError, ProviderKind, RetryPolicy, StreamEvent,
};
use std::sync::Arc;

pub const FAKE_KEY: &str = "sk-test-FAKE";

pub struct Rig<P> {
    pub provider: P,
    pub http: Arc<FakeHttp>,
    pub sink: Arc<MemorySink>,
}

pub fn anthropic() -> Rig<AnthropicProvider> {
    let (transport, http, sink) = fake_transport();
    let keys = Arc::new(MemoryKeyStore::new());
    keys.set("provider:anthropic", FAKE_KEY).unwrap();
    let mut provider = AnthropicProvider::new(
        transport,
        keys,
        "provider:anthropic",
        "https://api.anthropic.com",
        "claude-opus-5-5",
    )
    .unwrap();
    provider.set_retry(RetryPolicy::immediate());
    Rig {
        provider,
        http,
        sink,
    }
}

pub fn openai(kind: ProviderKind, base_url: &str, with_key: bool) -> Rig<OpenAiProvider> {
    let (transport, http, sink) = fake_transport();
    let keys = Arc::new(MemoryKeyStore::new());
    if with_key {
        keys.set("provider:key", FAKE_KEY).unwrap();
    }
    let mut provider = OpenAiProvider::new(
        kind,
        transport,
        keys,
        "provider:key",
        base_url,
        "some-model",
    )
    .unwrap();
    provider.set_retry(RetryPolicy::immediate());
    Rig {
        provider,
        http,
        sink,
    }
}

pub fn request(text: &str) -> ChatRequest {
    let mut r = ChatRequest::new("");
    r.messages = vec![Message::user_text(text)];
    r
}

pub fn collect(
    p: &mut dyn ChatProvider,
    req: &ChatRequest,
) -> (Result<ChatTurn, ProviderError>, Vec<StreamEvent>) {
    let mut events = Vec::new();
    let r = p.send(req, &mut |e| {
        events.push(e);
        Flow::Continue
    });
    (r, events)
}

pub fn body_of(http: &FakeHttp, n: usize) -> serde_json::Value {
    serde_json::from_slice(&http.requests()[n].body).unwrap()
}

pub fn header<'a>(req: &'a atomik_ai::HttpRequest, name: &str) -> Option<&'a str> {
    atomik_ai::header_value(&req.headers, name)
}
