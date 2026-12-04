//! The transport rules: a record for every request, the key never in a record, HTTPS except
//! this computer, the presets, the scripted provider.

mod common;

use atomik_ai::testing::{
    FakeProvider, FakeReply, Reply, fake_transport, last_user_contains, offers_tool,
};
use atomik_ai::{
    ChatProvider, ChatRequest, Flow, HttpError, HttpRequest, KeyStore, MemoryKeyStore, Message,
    Outcome, PRESETS, PriceTable, ProviderConfig, ProviderError, ProviderKind, StopReason,
    StreamEvent, ToolDef, Usage, build_provider, key_id,
};
use common::{FAKE_KEY, anthropic, collect, openai, request};
use serde_json::json;
use std::sync::Arc;

fn meta() -> atomik_ai::ExchangeMeta {
    atomik_ai::ExchangeMeta {
        provider: "anthropic".into(),
        model: "m".into(),
        kinds: vec!["summary rev 7".into()],
    }
}

fn post(url: &str) -> HttpRequest {
    HttpRequest::post(
        url,
        vec![
            ("x-api-key".into(), FAKE_KEY.into()),
            ("content-type".into(), "application/json".into()),
        ],
        b"{\"k\":1}".to_vec(),
    )
}

#[test]
fn every_request_has_a_record_whatever_happens() {
    let (transport, http, sink) = fake_transport();
    http.push(FakeReply::json(200, "{}"));
    http.push(FakeReply::json(500, "boom"));
    http.push(FakeReply::failing(HttpError::Network("refused".into())));
    http.push(FakeReply::json(200, "{\"abandoned\":true}"));

    // Answered and finished.
    let sent = transport
        .send(&meta(), post("https://api.example.com/a"))
        .unwrap();
    sent.finish(Outcome::default());
    // Answered with an error status.
    let sent = transport
        .send(&meta(), post("https://api.example.com/b"))
        .unwrap();
    sent.finish(Outcome {
        error: Some("HTTP 500".into()),
        ..Outcome::default()
    });
    // No answer.
    assert!(
        transport
            .send(&meta(), post("https://api.example.com/c"))
            .is_err()
    );
    // Dropped half-read.
    drop(
        transport
            .send(&meta(), post("https://api.example.com/d"))
            .unwrap(),
    );
    // Refused before the client was asked (not an allowed address).
    assert!(
        transport
            .send(&meta(), post("http://api.example.com/e"))
            .is_err()
    );

    assert_eq!(
        http.count(),
        4,
        "the refused address never reached the client"
    );
    let records = sink.records();
    assert_eq!(records.len(), 5, "one record per request, refused ones too");
    assert!(records[0].error.is_none());
    assert_eq!(records[0].status, Some(200));
    assert_eq!(records[1].status, Some(500));
    assert!(records[2].status.is_none() && records[2].error.is_some());
    assert!(
        records[3]
            .error
            .as_deref()
            .unwrap()
            .contains("not read to its end")
    );
    assert!(records[4].error.is_some());
    for r in &records {
        assert_eq!(r.time_secs, 1_700_000_000);
        assert_eq!(r.provider, "anthropic");
        assert_eq!(r.kinds, vec!["summary rev 7".to_owned()]);
        assert_eq!(r.bytes_up, 7);
        assert_eq!(r.host, "api.example.com");
    }
}

#[test]
fn bytes_are_counted_both_ways_and_the_cost_is_kept() {
    let (transport, http, sink) = fake_transport();
    http.push(FakeReply::sse(&["data: 12345\n\n", "data: 6789\n\n"]));
    let mut sent = transport
        .send(&meta(), post("https://api.example.com/a"))
        .unwrap();
    let mut all = Vec::new();
    std::io::Read::read_to_end(&mut sent.body, &mut all).unwrap();
    sent.finish(Outcome {
        usage: Some(Usage {
            input_tokens: 1,
            ..Usage::default()
        }),
        cost_usd: Some(0.25),
        ..Outcome::default()
    });
    let r = &sink.records()[0];
    assert_eq!(r.bytes_down, all.len() as u64);
    assert_eq!(r.bytes_up, 7);
    assert_eq!(r.cost_usd, Some(0.25));
    assert_eq!(r.usage.unwrap().input_tokens, 1);
}

#[test]
fn the_key_reaches_the_server_but_no_record() {
    let mut rig = anthropic();
    let stream = FakeReply::sse(&[
        "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"usage\":{\"input_tokens\":1,\"output_tokens\":1}}}\n\n",
        "event: message_delta\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"},\"usage\":{\"output_tokens\":2}}\n\nevent: message_stop\ndata: {\"type\":\"message_stop\"}\n\n",
    ]);
    rig.http.push(stream);
    let mut req = request("hello");
    // A user who pastes the key into the chat: it must not reach the log either.
    req.messages
        .push(Message::user_text(format!("my key is {FAKE_KEY}")));
    collect(&mut rig.provider, &req).0.unwrap();

    let real = &rig.http.requests()[0];
    assert!(
        real.headers
            .iter()
            .any(|(k, v)| k == "x-api-key" && v == FAKE_KEY)
    );

    for record in rig.sink.records() {
        let as_json = serde_json::to_string(&record).unwrap();
        assert!(
            !as_json.contains("FAKE"),
            "the key is in a record: {as_json}"
        );
        assert!(
            record
                .request_text
                .contains("x-api-key: \u{2022}\u{2022}\u{2022}\u{2022}")
        );
        assert!(
            record
                .request_text
                .contains("\"model\":\"claude-opus-5-5\"")
        );
        assert!(!format!("{record:?}").contains("FAKE"));
    }
}

#[test]
fn the_bearer_key_of_the_compatible_adapter_is_redacted_too() {
    let mut rig = openai(ProviderKind::OpenAi, "https://api.openai.com/v1", true);
    rig.http
        .push(FakeReply::json(401, "{\"error\":{\"message\":\"no\"}}"));
    let _ = collect(&mut rig.provider, &request("hi"));
    let text = &rig.sink.records()[0].request_text;
    assert!(
        text.contains("authorization: Bearer \u{2022}\u{2022}\u{2022}\u{2022}"),
        "{text}"
    );
    assert!(!text.contains("FAKE"));
}

#[test]
fn plain_http_is_allowed_only_for_this_computer() {
    // Providers cannot be made for another plain address...
    for (kind, url) in [
        (ProviderKind::Ollama, "http://192.168.1.20:11434/v1"),
        (ProviderKind::Custom, "http://example.com/v1"),
        (ProviderKind::LmStudio, "http://localhost.evil.com/v1"),
    ] {
        let (t, _, _) = fake_transport();
        let keys: Arc<dyn KeyStore> = Arc::new(MemoryKeyStore::new());
        let r = atomik_ai::OpenAiProvider::new(kind, t, keys, "k", url, "m");
        assert!(matches!(r, Err(ProviderError::InsecureAddress(_))), "{url}");
    }
    // ...and the three names of this computer work.
    for url in [
        "http://localhost:1234/v1",
        "http://127.0.0.1:11434/v1",
        "http://[::1]:8080/v1",
        "https://example.com/v1",
    ] {
        let (t, _, _) = fake_transport();
        let keys: Arc<dyn KeyStore> = Arc::new(MemoryKeyStore::new());
        assert!(
            atomik_ai::OpenAiProvider::new(ProviderKind::Custom, t, keys, "k", url, "m").is_ok(),
            "{url}"
        );
    }
    // The transport refuses too, whatever the caller built.
    let (transport, http, sink) = fake_transport();
    let r = transport.send(&meta(), post("http://example.com/x"));
    assert!(matches!(r, Err(HttpError::Insecure(_))));
    assert_eq!(http.count(), 0);
    assert_eq!(sink.len(), 1);
}

#[test]
fn a_local_provider_is_labelled_this_computer_in_the_log() {
    let mut rig = openai(ProviderKind::Ollama, "http://localhost:11434/v1", false);
    rig.http.push(FakeReply::json(200, "{\"data\":[]}"));
    rig.provider.list_models().unwrap();
    let r = &rig.sink.records()[0];
    assert!(r.local);
    assert_eq!(r.host, "localhost");
    assert_eq!(r.provider, "ollama");
}

#[test]
fn the_requests_carry_the_content_kinds() {
    let mut rig = anthropic();
    rig.http.push(FakeReply::json(500, "x"));
    rig.http.push(FakeReply::json(500, "x"));
    let mut req = request("hi");
    req.content_kinds = vec!["summary rev 18342".into(), "notes of c21".into()];
    req.tools = vec![ToolDef {
        name: "t".into(),
        description: "d".into(),
        input_schema: json!({"type": "object"}),
    }];
    let _ = collect(&mut rig.provider, &req);
    let kinds = &rig.sink.records()[0].kinds;
    assert!(kinds.contains(&"summary rev 18342".to_owned()));
    assert!(kinds.contains(&"notes of c21".to_owned()));
    assert!(kinds.contains(&"messages: 1".to_owned()));
    assert!(kinds.contains(&"tool definitions: 1".to_owned()));
}

#[test]
fn the_presets_are_the_six_and_none_is_preselected() {
    let ids: Vec<_> = PRESETS.iter().map(|p| p.kind.id()).collect();
    assert_eq!(
        ids,
        [
            "anthropic",
            "openai",
            "ollama",
            "lm_studio",
            "llama_cpp",
            "custom"
        ]
    );
    assert_eq!(
        ProviderKind::Ollama.preset().default_base_url,
        "http://localhost:11434/v1"
    );
    assert_eq!(
        ProviderKind::LmStudio.preset().default_base_url,
        "http://localhost:1234/v1"
    );
    assert_eq!(
        ProviderKind::OpenAi.preset().default_base_url,
        "https://api.openai.com/v1"
    );
    assert_eq!(
        ProviderKind::Anthropic.preset().default_model,
        "claude-opus-5-5"
    );
    for p in &PRESETS {
        assert_eq!(ProviderKind::from_id(p.kind.id()), Some(p.kind));
        // Every default address obeys the address rule.
        if !p.default_base_url.is_empty() {
            assert!(atomik_ai::check_url(p.default_base_url).is_ok());
        }
    }
}

#[test]
fn a_provider_is_built_from_a_config() {
    let (t, http, _) = fake_transport();
    let keys = Arc::new(MemoryKeyStore::new());
    keys.set(&key_id(ProviderKind::Anthropic), FAKE_KEY)
        .unwrap();
    let cfg = ProviderConfig {
        kind: ProviderKind::Anthropic,
        base_url: "https://elsewhere.example".into(),
        model: "claude-opus-5-5".into(),
    };
    // A fixed address is not editable.
    assert_eq!(cfg.effective_base_url(), "https://api.anthropic.com");
    let mut p = build_provider(&cfg, t, keys, PriceTable::builtin()).unwrap();
    assert_eq!(p.info().host, "api.anthropic.com");
    assert!(!p.info().is_local);
    http.push(FakeReply::json(200, "{\"data\":[]}"));
    p.list_models().unwrap();
    assert!(
        http.requests()[0]
            .url
            .starts_with("https://api.anthropic.com/")
    );

    let (t, _, _) = fake_transport();
    let bad = ProviderConfig {
        kind: ProviderKind::Custom,
        base_url: "http://example.com/v1".into(),
        model: String::new(),
    };
    assert!(matches!(
        build_provider(
            &bad,
            t,
            Arc::new(MemoryKeyStore::new()),
            PriceTable::empty()
        ),
        Err(ProviderError::InsecureAddress(_))
    ));
}

#[test]
fn the_fake_provider_follows_its_script() {
    let tool = ToolDef {
        name: "get_notes".into(),
        description: "d".into(),
        input_schema: json!({"type": "object"}),
    };
    let mut provider = FakeProvider::new()
        .expect_then(
            last_user_contains("bass"),
            Reply::tool_call("get_notes", json!({"clip": "c1"})).with_usage(Usage {
                input_tokens: 3,
                ..Usage::default()
            }),
        )
        .expect_then(offers_tool("get_notes"), Reply::text("Here you go."));
    let handle = provider.handle();
    assert_eq!(handle.remaining(), 2);

    let mut req = ChatRequest::new("m");
    req.messages = vec![Message::user_text("make a bass")];
    req.tools = vec![tool];
    let mut events = Vec::new();
    let turn = provider
        .send(&req, &mut |e| {
            events.push(e);
            Flow::Continue
        })
        .unwrap();
    assert_eq!(turn.stop, StopReason::ToolUse);
    let (id, name, args) = turn.message.tool_calls().next().unwrap();
    assert_eq!((name, args), ("get_notes", &json!({"clip": "c1"})));
    assert!(matches!(events[0], StreamEvent::ToolCallStart { .. }));
    let pieces: String = events
        .iter()
        .filter_map(|e| match e {
            StreamEvent::ToolArgsDelta { json, .. } => Some(json.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(pieces, "{\"clip\":\"c1\"}");

    req.messages.push(turn.message.clone());
    req.messages.push(Message::tool_results([(
        id.to_owned(),
        "ok".to_owned(),
        false,
    )]));
    let (turn, _) = collect(&mut provider, &req);
    assert_eq!(turn.unwrap().message.text(), "Here you go.");
    assert_eq!(handle.requests().len(), 2);
    assert_eq!(handle.remaining(), 0);
    assert!(handle.unmet().is_empty());

    // An exhausted script, a failed expectation and a cancel are reported.
    let (r, _) = collect(&mut provider, &req);
    assert!(matches!(r, Err(ProviderError::BadRequest { .. })));
    assert_eq!(handle.unmet().len(), 1);

    let mut strict = FakeProvider::new().expect_then(last_user_contains("never"), Reply::text("x"));
    let (r, _) = collect(&mut strict, &request("something else"));
    assert!(r.is_err());
    assert_eq!(strict.handle().unmet().len(), 1);

    let mut stopper = FakeProvider::new().then(Reply::text("one two three"));
    let r = stopper.send(&request("hi"), &mut |_| Flow::Stop);
    assert_eq!(r.unwrap_err(), ProviderError::Cancelled);
}

#[test]
fn the_fake_provider_can_fail_on_script() {
    let mut p = FakeProvider::new().then(Reply::error(ProviderError::Network("offline".into())));
    let (r, _) = collect(&mut p, &request("hi"));
    assert_eq!(r.unwrap_err(), ProviderError::Network("offline".into()));
}
