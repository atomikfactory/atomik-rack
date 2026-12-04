//! The Claude adapter against hand-written streams (the documented event shapes), no network.

mod common;

use atomik_ai::testing::FakeReply;
use atomik_ai::{
    ChatProvider, ChatRequest, Flow, HttpError, Message, Part, ProviderError, ProviderKind,
    StopReason, StreamEvent, ToolDef, Usage,
};
use common::{FAKE_KEY, anthropic, body_of, collect, header, request};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const START: &str = "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"id\":\"msg_1\",\"type\":\"message\",\"role\":\"assistant\",\"content\":[],\"model\":\"claude-opus-5-5\",\"stop_reason\":null,\"usage\":{\"input_tokens\":25,\"cache_read_input_tokens\":10,\"cache_creation_input_tokens\":0,\"output_tokens\":1}}}\n\n";
const TEXT_START: &str = "event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\n: a comment line\n\nevent: ping\ndata: {\"type\": \"ping\"}\n\n";
const HELLO: &str = "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"Hel\"}}\n\nevent: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"lo\"}}\n\n";
const BLOCK_STOP: &str =
    "event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":0}\n\n";
const END_TURN: &str = "event: message_delta\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\",\"stop_sequence\":null},\"usage\":{\"output_tokens\":15}}\n\nevent: message_stop\ndata: {\"type\":\"message_stop\"}\n\n";

fn text_stream() -> FakeReply {
    FakeReply::sse(&[START, TEXT_START, HELLO, BLOCK_STOP, END_TURN])
        .header("request-id", "req_abc")
}

fn tool_def() -> ToolDef {
    ToolDef {
        name: "get_notes".into(),
        description: "Notes of a clip.".into(),
        input_schema: json!({"type":"object","properties":{"clip":{"type":"string"}},"required":["clip"],"additionalProperties":false}),
    }
}

#[test]
fn a_text_turn_streams_and_reports_usage_and_cost() {
    let mut rig = anthropic();
    rig.http.push(text_stream());
    let (turn, events) = collect(&mut rig.provider, &request("hi"));
    let turn = turn.unwrap();
    assert_eq!(turn.message.text(), "Hello");
    assert_eq!(turn.stop, StopReason::EndTurn);
    assert_eq!(turn.request_id.as_deref(), Some("req_abc"));
    let usage = turn.usage.unwrap();
    assert_eq!(
        usage,
        Usage {
            input_tokens: 25,
            cache_read_tokens: 10,
            cache_write_tokens: 0,
            output_tokens: 15
        }
    );
    assert_eq!(
        events,
        vec![
            StreamEvent::TextDelta("Hel".into()),
            StreamEvent::TextDelta("lo".into()),
            StreamEvent::Usage(usage),
            StreamEvent::Stop(StopReason::EndTurn),
        ]
    );
    let records = rig.sink.records();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].usage, Some(usage));
    let cost = records[0].cost_usd.unwrap();
    // 25 in at $4, 10 cached at $0.40, 15 out at $20, per million.
    assert!(
        (cost - (25.0 * 4.0 + 10.0 * 0.4 + 15.0 * 20.0) / 1e6).abs() < 1e-12,
        "{cost}"
    );
    assert_eq!(records[0].request_id.as_deref(), Some("req_abc"));
}

#[test]
fn the_request_has_the_documented_shape() {
    let mut rig = anthropic();
    rig.http.push(text_stream());
    let mut req = request("hi");
    req.system = "You are the assistant.".into();
    req.tools = vec![tool_def()];
    collect(&mut rig.provider, &req).0.unwrap();
    let sent = &rig.http.requests()[0];
    assert_eq!(sent.url, "https://api.anthropic.com/v1/messages");
    assert_eq!(header(sent, "x-api-key"), Some(FAKE_KEY));
    assert_eq!(header(sent, "anthropic-version"), Some("2026-10-21"));
    assert_eq!(header(sent, "content-type"), Some("application/json"));
    let body = body_of(&rig.http, 0);
    assert_eq!(body["model"], "claude-opus-5-5");
    assert_eq!(body["stream"], true);
    assert_eq!(body["max_tokens"], 16000);
    assert_eq!(body["output_config"]["effort"], "medium");
    assert_eq!(body["tool_choice"], json!({"type": "auto"}));
    assert_eq!(body["tools"][0]["strict"], true);
    assert_eq!(body["tools"][0]["name"], "get_notes");
    assert_eq!(body["system"][0]["text"], "You are the assistant.");
    assert_eq!(
        body["system"][0]["cache_control"],
        json!({"type": "ephemeral"})
    );
    assert_eq!(body["messages"][0]["role"], "user");
    assert_eq!(body["messages"][0]["content"][0]["text"], "hi");
    for banned in ["temperature", "top_p", "top_k", "thinking"] {
        assert!(body.get(banned).is_none(), "{banned} must not be sent");
    }
}

#[test]
fn without_a_system_prompt_the_last_tool_carries_the_cache_breakpoint() {
    let mut rig = anthropic();
    rig.http.push(text_stream());
    let mut req = request("hi");
    req.tools = vec![tool_def()];
    collect(&mut rig.provider, &req).0.unwrap();
    let body = body_of(&rig.http, 0);
    assert!(body.get("system").is_none());
    assert_eq!(
        body["tools"][0]["cache_control"],
        json!({"type": "ephemeral"})
    );
}

#[test]
fn a_request_without_tools_sends_no_tool_choice() {
    let mut rig = anthropic();
    rig.http.push(text_stream());
    collect(&mut rig.provider, &request("hi")).0.unwrap();
    let body = body_of(&rig.http, 0);
    assert!(body.get("tools").is_none());
    assert!(body.get("tool_choice").is_none());
}

fn tool_stream(chunks_cut_at: Option<usize>) -> FakeReply {
    let all = [
        START.to_owned(),
        "event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\n".to_owned(),
        "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"Let me look.\"}}\n\n".to_owned(),
        BLOCK_STOP.to_owned(),
        "event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":1,\"content_block\":{\"type\":\"tool_use\",\"id\":\"toolu_01\",\"name\":\"get_notes\",\"input\":{}}}\n\n".to_owned(),
        "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"\"}}\n\n".to_owned(),
        "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"{\\\"cl\"}}\n\n".to_owned(),
        "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"ip\\\": \\\"c2\"}}\n\n".to_owned(),
        "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"1\\\"}\"}}\n\n".to_owned(),
        "event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":1}\n\n".to_owned(),
        "event: message_delta\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"tool_use\",\"stop_sequence\":null},\"usage\":{\"output_tokens\":40}}\n\nevent: message_stop\ndata: {\"type\":\"message_stop\"}\n\n".to_owned(),
    ];
    match chunks_cut_at {
        None => {
            let refs: Vec<&str> = all.iter().map(String::as_str).collect();
            FakeReply::sse(&refs)
        }
        Some(n) => {
            // The same bytes in chunks of `n` bytes: cuts fall inside lines and events.
            let joined: String = all.concat();
            let bytes = joined.as_bytes();
            let owned: Vec<String> = bytes
                .chunks(n)
                .map(|c| String::from_utf8_lossy(c).into_owned())
                .collect();
            let refs: Vec<&str> = owned.iter().map(String::as_str).collect();
            FakeReply::sse(&refs)
        }
    }
}

#[test]
fn a_tool_call_is_assembled_from_split_partial_json() {
    for cut in [None, Some(1), Some(7), Some(64)] {
        let mut rig = anthropic();
        rig.http.push(tool_stream(cut));
        let mut req = request("what are the notes of c21");
        req.tools = vec![tool_def()];
        let (turn, events) = collect(&mut rig.provider, &req);
        let turn = turn.unwrap();
        assert_eq!(turn.stop, StopReason::ToolUse, "cut {cut:?}");
        let calls: Vec<_> = turn.message.tool_calls().collect();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, "toolu_01");
        assert_eq!(calls[0].1, "get_notes");
        assert_eq!(calls[0].2, &json!({"clip": "c21"}));
        assert_eq!(turn.message.text(), "Let me look.");
        // The events: start, the pieces, end, in order.
        let start = events
            .iter()
            .position(|e| matches!(e, StreamEvent::ToolCallStart { .. }))
            .unwrap();
        let end = events
            .iter()
            .position(|e| matches!(e, StreamEvent::ToolCallEnd { .. }))
            .unwrap();
        assert!(start < end);
        let args: String = events
            .iter()
            .filter_map(|e| match e {
                StreamEvent::ToolArgsDelta { json, .. } => Some(json.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(args, "{\"clip\": \"c21\"}");
    }
}

#[test]
fn thinking_blocks_are_kept_and_sent_back_unchanged() {
    let thinking = [
        START,
        "event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"thinking\",\"thinking\":\"\",\"signature\":\"\"}}\n\n",
        "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"thinking_delta\",\"thinking\":\"Plan: \"}}\n\n",
        "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"thinking_delta\",\"thinking\":\"bass.\"}}\n\n",
        "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"signature_delta\",\"signature\":\"EqQBsig\"}}\n\n",
        BLOCK_STOP,
        "event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":1,\"content_block\":{\"type\":\"redacted_thinking\",\"data\":\"opaque\"}}\n\n",
        "event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":1}\n\n",
        "event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":2,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\n",
        "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":2,\"delta\":{\"type\":\"text_delta\",\"text\":\"Done.\"}}\n\n",
        "event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":2}\n\n",
        END_TURN,
    ];
    let mut rig = anthropic();
    rig.http.push(FakeReply::sse(&thinking));
    rig.http.push(text_stream());
    let (turn, events) = collect(&mut rig.provider, &request("hi"));
    let turn = turn.unwrap();
    // Thinking is not shown as text.
    assert!(
        events
            .iter()
            .all(|e| !matches!(e, StreamEvent::TextDelta(t) if t.contains("Plan")))
    );
    assert_eq!(turn.message.text(), "Done.");
    assert!(matches!(
        &turn.message.parts[0],
        Part::Opaque { provider, json } if provider == "anthropic"
            && json == &json!({"type":"thinking","thinking":"Plan: bass.","signature":"EqQBsig"})
    ));
    let mut second = request("hi");
    second.messages.push(turn.message.clone());
    second.messages.push(Message::user_text("and now?"));
    collect(&mut rig.provider, &second).0.unwrap();
    let body = body_of(&rig.http, 1);
    let content = &body["messages"][1]["content"];
    assert_eq!(
        content[0],
        json!({"type":"thinking","thinking":"Plan: bass.","signature":"EqQBsig"})
    );
    assert_eq!(
        content[1],
        json!({"type":"redacted_thinking","data":"opaque"})
    );
    assert_eq!(content[2], json!({"type":"text","text":"Done."}));
}

#[test]
fn tool_results_go_back_first_in_one_user_message_and_errors_are_marked() {
    let mut rig = anthropic();
    rig.http.push(text_stream());
    let mut req = request("hi");
    req.messages.push(Message {
        role: atomik_ai::Role::Assistant,
        parts: vec![
            Part::ToolCall {
                id: "t1".into(),
                name: "get_notes".into(),
                args: json!({"clip": "c1"}),
            },
            Part::ToolCall {
                id: "t2".into(),
                name: "get_notes".into(),
                args: Value::String("{not json".into()),
            },
        ],
    });
    let mut results = Message::tool_results([
        ("t1".to_owned(), "9.1.1 A1 2 100".to_owned(), false),
        (
            "t2".to_owned(),
            "arguments were not valid JSON".to_owned(),
            true,
        ),
    ]);
    results.parts.insert(0, Part::Text("summary rev 5".into()));
    req.messages.push(results);
    collect(&mut rig.provider, &req).0.unwrap();
    let body = body_of(&rig.http, 0);
    let assistant = &body["messages"][1]["content"];
    assert_eq!(assistant[0]["input"], json!({"clip": "c1"}));
    // Arguments that were not JSON go back as an empty object (the API wants an object).
    assert_eq!(assistant[1]["input"], json!({}));
    let user = &body["messages"][2]["content"];
    assert_eq!(user[0]["type"], "tool_result");
    assert_eq!(user[0]["tool_use_id"], "t1");
    assert!(user[0].get("is_error").is_none());
    assert_eq!(user[1]["is_error"], true);
    assert_eq!(user[2]["type"], "text");
}

#[test]
fn a_529_is_retried_once_and_a_second_failure_is_reported() {
    let overloaded = || {
        FakeReply::json(
            529,
            "{\"type\":\"error\",\"error\":{\"type\":\"overloaded_error\",\"message\":\"Overloaded\"}}",
        )
    };
    let mut rig = anthropic();
    rig.http.push(overloaded());
    rig.http.push(text_stream());
    let (turn, _) = collect(&mut rig.provider, &request("hi"));
    assert_eq!(turn.unwrap().message.text(), "Hello");
    assert_eq!(rig.http.count(), 2);
    assert_eq!(rig.sink.len(), 2);

    let mut rig = anthropic();
    rig.http.push(overloaded());
    rig.http
        .push(FakeReply::json(500, "{\"error\":{\"message\":\"boom\"}}"));
    rig.http.push(text_stream());
    let (turn, _) = collect(&mut rig.provider, &request("hi"));
    assert!(matches!(
        turn,
        Err(ProviderError::Overloaded { status: 500, .. })
    ));
    assert_eq!(rig.http.count(), 2, "one retry, no more");
}

#[test]
fn an_overload_error_in_the_stream_is_retried_only_before_anything_was_delivered() {
    let err = "event: error\ndata: {\"type\":\"error\",\"error\":{\"type\":\"overloaded_error\",\"message\":\"Overloaded\"}}\n\n";
    // Nothing delivered yet: retried.
    let mut rig = anthropic();
    rig.http.push(FakeReply::sse(&[START, err]));
    rig.http.push(text_stream());
    let (turn, _) = collect(&mut rig.provider, &request("hi"));
    assert_eq!(turn.unwrap().message.text(), "Hello");
    assert_eq!(rig.http.count(), 2);
    // Text already delivered: not retried (the caller saw it).
    let mut rig = anthropic();
    rig.http
        .push(FakeReply::sse(&[START, TEXT_START, HELLO, err]));
    rig.http.push(text_stream());
    let (turn, events) = collect(&mut rig.provider, &request("hi"));
    assert!(matches!(
        turn,
        Err(ProviderError::Overloaded { status: 529, .. })
    ));
    assert_eq!(rig.http.count(), 1);
    assert!(!events.is_empty());
}

#[test]
fn status_errors_map_to_what_the_user_can_do() {
    let mut rig = anthropic();
    rig.http.push(FakeReply::json(
        401,
        "{\"type\":\"error\",\"error\":{\"type\":\"authentication_error\",\"message\":\"invalid x-api-key\"}}",
    ));
    let (turn, _) = collect(&mut rig.provider, &request("hi"));
    assert!(matches!(turn, Err(ProviderError::Auth(m)) if m.contains("invalid x-api-key")));
    assert_eq!(rig.http.count(), 1, "an auth error is not retried");

    let mut rig = anthropic();
    rig.http.push(
        FakeReply::json(429, "{\"error\":{\"message\":\"slow down\"}}").header("retry-after", "30"),
    );
    let (turn, _) = collect(&mut rig.provider, &request("hi"));
    match turn {
        Err(ProviderError::RateLimit {
            retry_after,
            message,
        }) => {
            assert_eq!(retry_after, Some(std::time::Duration::from_secs(30)));
            assert_eq!(message, "slow down");
        }
        other => panic!("{other:?}"),
    }

    let mut rig = anthropic();
    rig.http.push(
        FakeReply::json(
            400,
            "{\"type\":\"error\",\"error\":{\"type\":\"invalid_request_error\",\"message\":\"bad field\"}}",
        )
        .header("request-id", "req_bad1"),
    );
    let (turn, _) = collect(&mut rig.provider, &request("hi"));
    assert_eq!(
        turn.unwrap_err(),
        ProviderError::BadRequest {
            message: "bad field".into(),
            request_id: Some("req_bad1".into())
        }
    );
    let record = &rig.sink.records()[0];
    assert_eq!(record.status, Some(400));
    assert!(record.error.is_some());
    assert_eq!(record.request_id.as_deref(), Some("req_bad1"));
}

#[test]
fn a_stream_that_ends_early_is_truncated() {
    let mut rig = anthropic();
    rig.http.push(FakeReply::sse(&[START, TEXT_START, HELLO]));
    let (turn, events) = collect(&mut rig.provider, &request("hi"));
    assert_eq!(turn.unwrap_err(), ProviderError::Truncated);
    assert_eq!(events.len(), 2, "what arrived was delivered");
    assert!(rig.sink.records()[0].error.is_some());
}

#[test]
fn a_connection_that_dies_mid_stream_is_a_network_error() {
    let mut rig = anthropic();
    rig.http.push(
        FakeReply::sse(&[START, TEXT_START, HELLO])
            .then_io_error(std::io::ErrorKind::ConnectionReset),
    );
    let (turn, _) = collect(&mut rig.provider, &request("hi"));
    assert!(matches!(turn, Err(ProviderError::Network(_))));
}

#[test]
fn a_refusal_is_reported_as_such() {
    let refusal = "event: message_delta\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"refusal\",\"stop_sequence\":null},\"usage\":{\"output_tokens\":3}}\n\nevent: message_stop\ndata: {\"type\":\"message_stop\"}\n\n";
    let mut rig = anthropic();
    rig.http.push(FakeReply::sse(&[START, refusal]));
    let (turn, events) = collect(&mut rig.provider, &request("hi"));
    assert!(matches!(turn, Err(ProviderError::Refusal(_))));
    assert!(events.contains(&StreamEvent::Stop(StopReason::Refusal)));
}

#[test]
fn max_tokens_with_a_cut_tool_call_keeps_the_raw_text_for_the_tool_layer_to_reject() {
    let cut = [
        START,
        "event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"tool_use\",\"id\":\"toolu_9\",\"name\":\"get_notes\",\"input\":{}}}\n\n",
        "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"{\\\"clip\\\": \\\"c2\"}}\n\n",
        "event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":0}\n\n",
        "event: message_delta\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"max_tokens\",\"stop_sequence\":null},\"usage\":{\"output_tokens\":16000}}\n\nevent: message_stop\ndata: {\"type\":\"message_stop\"}\n\n",
    ];
    let mut rig = anthropic();
    rig.http.push(FakeReply::sse(&cut));
    let (turn, _) = collect(&mut rig.provider, &request("hi"));
    let turn = turn.unwrap();
    assert_eq!(turn.stop, StopReason::MaxTokens);
    let calls: Vec<_> = turn.message.tool_calls().collect();
    assert_eq!(calls[0].2, &Value::String("{\"clip\": \"c2".into()));
}

#[test]
fn cancel_stops_the_request_between_chunks() {
    // The receiver asks to stop at the first text.
    let mut rig = anthropic();
    rig.http.push(text_stream());
    let r = rig.provider.send(&request("hi"), &mut |e| {
        if matches!(e, StreamEvent::TextDelta(_)) {
            Flow::Stop
        } else {
            Flow::Continue
        }
    });
    assert_eq!(r.unwrap_err(), ProviderError::Cancelled);
    assert_eq!(rig.sink.len(), 1, "a stopped request still has its record");

    // The flag is set from outside while the stream is being read.
    let flag = Arc::new(AtomicBool::new(false));
    let mut req = request("hi");
    req.cancel = Some(Arc::clone(&flag));
    let mut rig = anthropic();
    rig.http.push(FakeReply::sse(&[
        START, TEXT_START, HELLO, BLOCK_STOP, END_TURN,
    ]));
    let setter = Arc::clone(&flag);
    let r = rig.provider.send(&req, &mut |e| {
        if matches!(e, StreamEvent::TextDelta(_)) {
            setter.store(true, Ordering::Relaxed);
        }
        Flow::Continue
    });
    assert_eq!(r.unwrap_err(), ProviderError::Cancelled);

    // Set before the request: nothing is sent at all.
    let mut rig = anthropic();
    let flag = Arc::new(AtomicBool::new(true));
    let mut req = request("hi");
    req.cancel = Some(flag);
    let (r, _) = collect(&mut rig.provider, &req);
    assert_eq!(r.unwrap_err(), ProviderError::Cancelled);
    assert_eq!(rig.http.count(), 0);
    assert_eq!(rig.sink.len(), 0);
}

#[test]
fn the_model_list_fills_the_picker() {
    let mut rig = anthropic();
    rig.http.push(FakeReply::json(
        200,
        "{\"data\":[{\"id\":\"claude-opus-5-5\",\"display_name\":\"Claude Opus 5.5\",\"max_input_tokens\":1000000,\"max_tokens\":128000},{\"id\":\"claude-sonnet-5-5\",\"display_name\":\"Claude Sonnet 5.5\"}],\"has_more\":false}",
    ));
    let models = rig.provider.list_models().unwrap();
    assert_eq!(models.len(), 2);
    assert_eq!(models[0].id, "claude-opus-5-5");
    assert_eq!(models[0].context_window, Some(1_000_000));
    assert_eq!(models[1].max_output, None);
    let sent = &rig.http.requests()[0];
    assert!(sent.url.starts_with("https://api.anthropic.com/v1/models"));
    assert_eq!(header(sent, "x-api-key"), Some(FAKE_KEY));
    assert_eq!(rig.sink.len(), 1);
}

#[test]
fn no_key_means_no_request() {
    let (transport, http, sink) = atomik_ai::testing::fake_transport();
    let keys = Arc::new(atomik_ai::MemoryKeyStore::new());
    let mut p = atomik_ai::AnthropicProvider::new(
        transport,
        keys,
        "provider:anthropic",
        "https://api.anthropic.com",
        "claude-opus-5-5",
    )
    .unwrap();
    let (r, _) = collect(&mut p, &request("hi"));
    assert!(matches!(r, Err(ProviderError::Auth(_))));
    assert_eq!(http.count(), 0);
    assert_eq!(sink.len(), 0);
}

#[test]
fn an_address_that_is_not_https_is_refused_when_the_provider_is_made() {
    let (transport, _, _) = atomik_ai::testing::fake_transport();
    let keys = Arc::new(atomik_ai::MemoryKeyStore::new());
    let r = atomik_ai::AnthropicProvider::new(
        transport,
        keys,
        "k",
        "http://api.example.com",
        "claude-opus-5-5",
    );
    assert!(matches!(r, Err(ProviderError::InsecureAddress(_))));
}

#[test]
fn a_network_failure_is_reported_and_logged() {
    let mut rig = anthropic();
    rig.http.push(FakeReply::failing(HttpError::Network(
        "connection refused".into(),
    )));
    let (r, _) = collect(&mut rig.provider, &ChatRequest::new("m"));
    assert!(matches!(r, Err(ProviderError::Network(_))));
    assert_eq!(rig.sink.len(), 1);
    assert_eq!(rig.sink.records()[0].status, None);
    let _ = ProviderKind::Anthropic;
}
