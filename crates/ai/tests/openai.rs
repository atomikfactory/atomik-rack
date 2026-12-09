//! The OpenAI-compatible adapter against hand-written streams, no network.

mod common;

use atomik_ai::testing::FakeReply;
use atomik_ai::{
    ChatProvider, ChatRequest, Message, Part, ProviderError, ProviderKind, Role, StopReason,
    StreamEvent, ToolDef, Usage,
};
use common::{FAKE_KEY, body_of, collect, header, openai, request};
use serde_json::{Value, json};

const OPENAI: &str = "https://api.openai.com/v1";
const OLLAMA: &str = "http://localhost:11434/v1";

fn chunk(v: Value) -> String {
    format!("data: {v}\n\n")
}

fn text_chunks() -> Vec<String> {
    vec![
        chunk(
            json!({"id":"chatcmpl-1","choices":[{"index":0,"delta":{"role":"assistant","content":""},"finish_reason":null}]}),
        ),
        chunk(
            json!({"id":"chatcmpl-1","choices":[{"index":0,"delta":{"content":"Hel"},"finish_reason":null}]}),
        ),
        chunk(
            json!({"id":"chatcmpl-1","choices":[{"index":0,"delta":{"content":"lo"},"finish_reason":null}]}),
        ),
        chunk(json!({"id":"chatcmpl-1","choices":[{"index":0,"delta":{},"finish_reason":"stop"}]})),
        chunk(
            json!({"id":"chatcmpl-1","choices":[],"usage":{"prompt_tokens":30,"completion_tokens":7,"total_tokens":37,"prompt_tokens_details":{"cached_tokens":10}}}),
        ),
        "data: [DONE]\n\n".to_owned(),
    ]
}

fn sse(chunks: &[String]) -> FakeReply {
    let refs: Vec<&str> = chunks.iter().map(String::as_str).collect();
    FakeReply::sse(&refs)
}

fn tool_def() -> ToolDef {
    ToolDef {
        name: "get_notes".into(),
        description: "Notes of a clip.".into(),
        input_schema: json!({"type":"object","properties":{"clip":{"type":"string"}},"required":["clip"],"additionalProperties":false}),
    }
}

#[test]
fn a_text_turn_streams_with_usage_from_the_last_chunk() {
    let mut rig = openai(ProviderKind::OpenAi, OPENAI, true);
    rig.http
        .push(sse(&text_chunks()).header("x-request-id", "req_oa1"));
    let (turn, events) = collect(&mut rig.provider, &request("hi"));
    let turn = turn.unwrap();
    assert_eq!(turn.message.text(), "Hello");
    assert_eq!(turn.stop, StopReason::EndTurn);
    assert_eq!(turn.request_id.as_deref(), Some("req_oa1"));
    // 10 of the 30 prompt tokens came from the cache.
    let usage = Usage {
        input_tokens: 20,
        cache_read_tokens: 10,
        cache_write_tokens: 0,
        output_tokens: 7,
    };
    assert_eq!(turn.usage, Some(usage));
    assert_eq!(
        events,
        vec![
            StreamEvent::TextDelta("Hel".into()),
            StreamEvent::TextDelta("lo".into()),
            StreamEvent::Usage(usage),
            StreamEvent::Stop(StopReason::EndTurn),
        ]
    );
    let sent = &rig.http.requests()[0];
    assert_eq!(sent.url, "https://api.openai.com/v1/chat/completions");
    assert_eq!(header(sent, "authorization"), Some("Bearer sk-test-FAKE"));
    let body = body_of(&rig.http, 0);
    assert_eq!(body["stream"], true);
    assert_eq!(body["stream_options"], json!({"include_usage": true}));
    assert_eq!(body["max_completion_tokens"], 16000);
    assert!(body.get("max_tokens").is_none());
    // An unknown model is tokens only.
    assert_eq!(rig.sink.records()[0].cost_usd, None);
    assert!(rig.sink.records()[0].usage.is_some());
}

#[test]
fn local_servers_use_max_tokens_send_no_key_and_cost_nothing() {
    let mut rig = openai(ProviderKind::Ollama, OLLAMA, false);
    rig.http.push(sse(&text_chunks()));
    let mut req = request("hi");
    req.tools = vec![tool_def()];
    collect(&mut rig.provider, &req).0.unwrap();
    let sent = &rig.http.requests()[0];
    assert_eq!(sent.url, "http://localhost:11434/v1/chat/completions");
    assert_eq!(header(sent, "authorization"), None);
    let body = body_of(&rig.http, 0);
    assert_eq!(body["max_tokens"], 16000);
    assert!(body["tools"][0]["function"].get("strict").is_none());
    assert_eq!(body["tools"][0]["type"], "function");
    assert_eq!(body["tool_choice"], "auto");
    let record = &rig.sink.records()[0];
    assert!(record.local);
    assert_eq!(record.cost_usd, Some(0.0));
}

#[test]
fn a_local_server_still_gets_a_key_when_one_is_set() {
    let mut rig = openai(ProviderKind::LmStudio, "http://localhost:1234/v1", true);
    rig.http.push(sse(&text_chunks()));
    collect(&mut rig.provider, &request("hi")).0.unwrap();
    assert_eq!(
        header(&rig.http.requests()[0], "authorization"),
        Some("Bearer sk-test-FAKE")
    );
}

#[test]
fn the_openai_preset_needs_a_key_and_sends_strict_tools() {
    let mut rig = openai(ProviderKind::OpenAi, OPENAI, false);
    let (r, _) = collect(&mut rig.provider, &request("hi"));
    assert!(matches!(r, Err(ProviderError::Auth(_))));
    assert_eq!(rig.http.count(), 0);

    let mut rig = openai(ProviderKind::OpenAi, OPENAI, true);
    rig.http.push(sse(&text_chunks()));
    let mut req = request("hi");
    req.tools = vec![tool_def()];
    collect(&mut rig.provider, &req).0.unwrap();
    assert_eq!(
        body_of(&rig.http, 0)["tools"][0]["function"]["strict"],
        true
    );
}

fn fragment_chunks() -> Vec<String> {
    vec![
        chunk(
            json!({"choices":[{"index":0,"delta":{"role":"assistant","content":null,"tool_calls":[{"index":0,"id":"call_a","type":"function","function":{"name":"get_notes","arguments":""}}]},"finish_reason":null}]}),
        ),
        chunk(
            json!({"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"function":{"arguments":"{\"cl"}}]},"finish_reason":null}]}),
        ),
        // The second call starts before the first one is complete.
        chunk(
            json!({"choices":[{"index":0,"delta":{"tool_calls":[{"index":1,"id":"call_b","type":"function","function":{"name":"get_notes","arguments":"{\"clip\":"}}]},"finish_reason":null}]}),
        ),
        chunk(
            json!({"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"function":{"arguments":"ip\":\"c1\"}"}}]},"finish_reason":null}]}),
        ),
        chunk(
            json!({"choices":[{"index":0,"delta":{"tool_calls":[{"index":1,"function":{"arguments":" \"c2\"}"}}]},"finish_reason":null}]}),
        ),
        chunk(json!({"choices":[{"index":0,"delta":{},"finish_reason":"tool_calls"}]})),
        chunk(json!({"choices":[],"usage":{"prompt_tokens":50,"completion_tokens":20}})),
        "data: [DONE]\n\n".to_owned(),
    ]
}

#[test]
fn tool_call_fragments_are_assembled_by_index_and_arguments_are_parsed() {
    // The same bytes whole and cut into 1, 5 and 40 byte chunks.
    let whole: String = fragment_chunks().concat();
    for size in [whole.len(), 1, 5, 40] {
        let pieces: Vec<String> = whole
            .as_bytes()
            .chunks(size)
            .map(|c| String::from_utf8_lossy(c).into_owned())
            .collect();
        let mut rig = openai(ProviderKind::Ollama, OLLAMA, false);
        rig.http.push(sse(&pieces));
        let mut req = request("notes of c1 and c2");
        req.tools = vec![tool_def()];
        let (turn, events) = collect(&mut rig.provider, &req);
        let turn = turn.unwrap();
        assert_eq!(turn.stop, StopReason::ToolUse, "size {size}");
        let calls: Vec<_> = turn.message.tool_calls().collect();
        assert_eq!(calls.len(), 2);
        assert_eq!((calls[0].0, calls[0].1), ("call_a", "get_notes"));
        assert_eq!(calls[0].2, &json!({"clip": "c1"}));
        assert_eq!((calls[1].0, calls[1].1), ("call_b", "get_notes"));
        assert_eq!(calls[1].2, &json!({"clip": "c2"}));
        let starts = events
            .iter()
            .filter(|e| matches!(e, StreamEvent::ToolCallStart { .. }))
            .count();
        let ends = events
            .iter()
            .filter(|e| matches!(e, StreamEvent::ToolCallEnd { .. }))
            .count();
        assert_eq!((starts, ends), (2, 2));
        let a: String = events
            .iter()
            .filter_map(|e| match e {
                StreamEvent::ToolArgsDelta { id, json } if id == "call_a" => Some(json.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(a, "{\"clip\":\"c1\"}");
    }
}

#[test]
fn arguments_that_are_not_json_reach_the_tool_layer_as_raw_text() {
    let chunks = vec![
        chunk(
            json!({"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"call_x","type":"function","function":{"name":"get_notes","arguments":"{\"clip\": c1"}}]},"finish_reason":null}]}),
        ),
        chunk(json!({"choices":[{"index":0,"delta":{},"finish_reason":"tool_calls"}]})),
        "data: [DONE]\n\n".to_owned(),
    ];
    let mut rig = openai(ProviderKind::Ollama, OLLAMA, false);
    rig.http.push(sse(&chunks));
    let (turn, _) = collect(&mut rig.provider, &request("hi"));
    let turn = turn.unwrap();
    let calls: Vec<_> = turn.message.tool_calls().collect();
    assert_eq!(calls[0].2, &Value::String("{\"clip\": c1".into()));
}

#[test]
fn a_server_that_says_stop_while_calling_tools_is_a_tool_turn() {
    let chunks = vec![
        chunk(
            json!({"choices":[{"index":0,"delta":{"tool_calls":[{"id":"call_o","type":"function","function":{"name":"get_notes","arguments":"{\"clip\":\"c1\"}"}}]},"finish_reason":null}]}),
        ),
        chunk(json!({"choices":[{"index":0,"delta":{},"finish_reason":"stop"}]})),
        "data: [DONE]\n\n".to_owned(),
    ];
    let mut rig = openai(ProviderKind::Ollama, OLLAMA, false);
    rig.http.push(sse(&chunks));
    let (turn, _) = collect(&mut rig.provider, &request("hi"));
    let turn = turn.unwrap();
    assert_eq!(turn.stop, StopReason::ToolUse);
    assert_eq!(turn.message.tool_calls().count(), 1);
}

#[test]
fn missing_usage_is_unknown_not_zero() {
    let chunks: Vec<String> = text_chunks()
        .into_iter()
        .filter(|c| !c.contains("usage"))
        .collect();
    let mut rig = openai(ProviderKind::OpenAi, OPENAI, true);
    rig.http.push(sse(&chunks));
    let (turn, events) = collect(&mut rig.provider, &request("hi"));
    assert_eq!(turn.unwrap().usage, None);
    assert!(events.iter().all(|e| !matches!(e, StreamEvent::Usage(_))));
    let record = &rig.sink.records()[0];
    assert_eq!(record.usage, None);
    assert_eq!(record.cost_usd, None);
}

#[test]
fn the_stream_may_end_without_done_once_the_reason_is_known() {
    let chunks: Vec<String> = text_chunks().into_iter().take(4).collect();
    let mut rig = openai(ProviderKind::Ollama, OLLAMA, false);
    rig.http.push(sse(&chunks));
    let (turn, _) = collect(&mut rig.provider, &request("hi"));
    assert_eq!(turn.unwrap().message.text(), "Hello");
}

#[test]
fn a_stream_without_a_reason_is_truncated() {
    let chunks: Vec<String> = text_chunks().into_iter().take(3).collect();
    let mut rig = openai(ProviderKind::Ollama, OLLAMA, false);
    rig.http.push(sse(&chunks));
    let (turn, events) = collect(&mut rig.provider, &request("hi"));
    assert_eq!(turn.unwrap_err(), ProviderError::Truncated);
    assert_eq!(events.len(), 2);
}

#[test]
fn an_error_inside_the_stream_is_mapped() {
    let chunks = vec![chunk(
        json!({"error":{"message":"The server had an error","type":"server_error"}}),
    )];
    let mut rig = openai(ProviderKind::Ollama, OLLAMA, false);
    rig.http.push(sse(&chunks));
    rig.http.push(sse(&text_chunks()));
    // Nothing delivered yet: one retry, which works.
    let (turn, _) = collect(&mut rig.provider, &request("hi"));
    assert_eq!(turn.unwrap().message.text(), "Hello");
    assert_eq!(rig.http.count(), 2);

    let bad = vec![chunk(
        json!({"error":{"message":"context length exceeded","type":"invalid_request_error","code":"context_length_exceeded"}}),
    )];
    let mut rig = openai(ProviderKind::Ollama, OLLAMA, false);
    rig.http.push(sse(&bad));
    let (turn, _) = collect(&mut rig.provider, &request("hi"));
    assert!(matches!(turn, Err(ProviderError::BadRequest { .. })));
}

#[test]
fn a_refusal_and_a_content_filter_are_refusals() {
    let chunks = vec![
        chunk(
            json!({"choices":[{"index":0,"delta":{"refusal":"I can't help with that."},"finish_reason":null}]}),
        ),
        chunk(json!({"choices":[{"index":0,"delta":{},"finish_reason":"stop"}]})),
        "data: [DONE]\n\n".to_owned(),
    ];
    let mut rig = openai(ProviderKind::OpenAi, OPENAI, true);
    rig.http.push(sse(&chunks));
    let (turn, _) = collect(&mut rig.provider, &request("hi"));
    assert_eq!(
        turn.unwrap_err(),
        ProviderError::Refusal("I can't help with that.".into())
    );

    let filtered = vec![
        chunk(json!({"choices":[{"index":0,"delta":{},"finish_reason":"content_filter"}]})),
        "data: [DONE]\n\n".to_owned(),
    ];
    let mut rig = openai(ProviderKind::OpenAi, OPENAI, true);
    rig.http.push(sse(&filtered));
    let (turn, events) = collect(&mut rig.provider, &request("hi"));
    assert!(matches!(turn, Err(ProviderError::Refusal(_))));
    assert!(events.contains(&StreamEvent::Stop(StopReason::Refusal)));
}

#[test]
fn length_is_max_tokens() {
    let chunks = vec![
        chunk(json!({"choices":[{"index":0,"delta":{"content":"cut"},"finish_reason":"length"}]})),
        "data: [DONE]\n\n".to_owned(),
    ];
    let mut rig = openai(ProviderKind::Ollama, OLLAMA, false);
    rig.http.push(sse(&chunks));
    let (turn, _) = collect(&mut rig.provider, &request("hi"));
    assert_eq!(turn.unwrap().stop, StopReason::MaxTokens);
}

#[test]
fn status_errors_map_to_what_the_user_can_do() {
    let mut rig = openai(ProviderKind::OpenAi, OPENAI, true);
    rig.http.push(FakeReply::json(
        401,
        "{\"error\":{\"message\":\"Incorrect API key\",\"type\":\"invalid_request_error\"}}",
    ));
    let (r, _) = collect(&mut rig.provider, &request("hi"));
    assert!(matches!(r, Err(ProviderError::Auth(m)) if m.contains("Incorrect")));
    assert_eq!(rig.http.count(), 1);

    let mut rig = openai(ProviderKind::OpenAi, OPENAI, true);
    rig.http.push(
        FakeReply::json(429, "{\"error\":{\"message\":\"Rate limit\"}}").header("retry-after", "7"),
    );
    let (r, _) = collect(&mut rig.provider, &request("hi"));
    assert!(matches!(
        r,
        Err(ProviderError::RateLimit { retry_after: Some(d), .. }) if d.as_secs() == 7
    ));

    let mut rig = openai(ProviderKind::OpenAi, OPENAI, true);
    rig.http.push(FakeReply::json(503, "overloaded"));
    rig.http.push(sse(&text_chunks()));
    let (r, _) = collect(&mut rig.provider, &request("hi"));
    assert_eq!(r.unwrap().message.text(), "Hello");
    assert_eq!(rig.http.count(), 2);
}

#[test]
fn history_with_tool_calls_and_results_is_converted() {
    let mut rig = openai(ProviderKind::Ollama, OLLAMA, false);
    rig.http.push(sse(&text_chunks()));
    let mut req = request("hi");
    req.system = "System text".into();
    req.messages.push(Message {
        role: Role::Assistant,
        parts: vec![
            Part::Text("Looking".into()),
            Part::ToolCall {
                id: "call_a".into(),
                name: "get_notes".into(),
                args: json!({"clip": "c1"}),
            },
            Part::Opaque {
                provider: "anthropic".into(),
                json: json!({"type": "thinking"}),
            },
        ],
    });
    req.messages.push(Message::tool_results([(
        "call_a".to_owned(),
        "nothing".to_owned(),
        true,
    )]));
    collect(&mut rig.provider, &req).0.unwrap();
    let body = body_of(&rig.http, 0);
    let m = body["messages"].as_array().unwrap();
    assert_eq!(m[0], json!({"role": "system", "content": "System text"}));
    assert_eq!(m[1], json!({"role": "user", "content": "hi"}));
    assert_eq!(m[2]["role"], "assistant");
    assert_eq!(m[2]["content"], "Looking");
    assert_eq!(m[2]["tool_calls"][0]["id"], "call_a");
    assert_eq!(
        m[2]["tool_calls"][0]["function"]["arguments"],
        "{\"clip\":\"c1\"}"
    );
    assert_eq!(m[3]["role"], "tool");
    assert_eq!(m[3]["tool_call_id"], "call_a");
    assert_eq!(m[3]["content"], "Error: nothing");
    assert_eq!(m.len(), 4, "the Claude-only block is dropped");
}

fn models_reply() -> FakeReply {
    FakeReply::json(
        200,
        "{\"object\":\"list\",\"data\":[{\"id\":\"llama3\"},{\"id\":\"qwen\"}]}",
    )
}

#[test]
fn the_model_list_fills_the_picker() {
    let mut rig = openai(ProviderKind::Ollama, OLLAMA, false);
    rig.http.push(models_reply());
    let models = rig.provider.list_models().unwrap();
    assert_eq!(
        models.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
        ["llama3", "qwen"]
    );
    assert_eq!(
        rig.http.requests()[0].url,
        "http://localhost:11434/v1/models"
    );
}

#[test]
fn test_connection_finds_streaming_tool_calls() {
    let mut rig = openai(ProviderKind::Ollama, OLLAMA, false);
    rig.http.push(models_reply());
    rig.http.push(sse(&fragment_chunks_for_echo()));
    let report = rig.provider.probe("llama3").unwrap();
    assert!(report.capabilities.tools && report.capabilities.streaming_tools);
    assert!(report.capabilities.usage_in_stream);
    assert_eq!(report.models_listed, Some(2));
    assert_eq!(
        report
            .models
            .iter()
            .map(|m| m.id.as_str())
            .collect::<Vec<_>>(),
        ["llama3", "qwen"]
    );
    assert_eq!(rig.sink.len(), 2, "the probe is logged too");
}

fn fragment_chunks_for_echo() -> Vec<String> {
    vec![
        chunk(
            json!({"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"c1","type":"function","function":{"name":"echo","arguments":"{\"text\":\"ok\"}"}}]},"finish_reason":null}]}),
        ),
        chunk(json!({"choices":[{"index":0,"delta":{},"finish_reason":"tool_calls"}]})),
        chunk(json!({"choices":[],"usage":{"prompt_tokens":5,"completion_tokens":5}})),
        "data: [DONE]\n\n".to_owned(),
    ]
}

#[test]
fn a_server_that_does_not_stream_tool_calls_gets_a_non_streaming_request_for_tool_turns() {
    let mut rig = openai(ProviderKind::LlamaCpp, "http://localhost:8080/v1", false);
    rig.http.push(models_reply());
    // The stream answers in words only...
    rig.http.push(sse(&text_chunks()));
    // ...the plain request carries the call.
    let whole = json!({
        "id": "chatcmpl-9",
        "choices": [{"index": 0, "message": {"role": "assistant", "content": null,
            "tool_calls": [{"id": "c9", "type": "function", "function": {"name": "echo", "arguments": "{\"text\":\"ok\"}"}}]},
            "finish_reason": "tool_calls"}],
        "usage": {"prompt_tokens": 9, "completion_tokens": 4}
    });
    rig.http.push(FakeReply::json(200, &whole.to_string()));
    let report = rig.provider.probe("m").unwrap();
    assert!(report.capabilities.tools);
    assert!(!report.capabilities.streaming_tools);
    assert!(
        report
            .notes
            .iter()
            .any(|n| n.contains("does not stream tool calls"))
    );
    assert_eq!(body_of(&rig.http, 2)["stream"], false);
    assert!(body_of(&rig.http, 2).get("stream_options").is_none());

    // From now on a tool turn is one plain request and its events are replayed.
    rig.http.push(FakeReply::json(200, &whole.to_string()));
    let mut req = ChatRequest::new("m");
    req.messages = vec![Message::user_text("go")];
    req.tools = vec![ToolDef {
        name: "echo".into(),
        description: "d".into(),
        input_schema: json!({"type": "object"}),
    }];
    let (turn, events) = collect(&mut rig.provider, &req);
    let turn = turn.unwrap();
    assert_eq!(turn.stop, StopReason::ToolUse);
    assert_eq!(
        turn.message.tool_calls().next().unwrap().2,
        &json!({"text": "ok"})
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(e, StreamEvent::ToolCallStart { .. }))
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(e, StreamEvent::ToolCallEnd { .. }))
    );
    assert_eq!(body_of(&rig.http, 3)["stream"], false);
    // A turn without tools still streams.
    rig.http.push(sse(&text_chunks()));
    collect(&mut rig.provider, &request("hi")).0.unwrap();
    assert_eq!(body_of(&rig.http, 4)["stream"], true);
}

#[test]
fn test_connection_says_when_a_model_cannot_use_tools() {
    let mut rig = openai(ProviderKind::Ollama, OLLAMA, false);
    rig.http.push(models_reply());
    rig.http.push(FakeReply::json(
        400,
        "{\"error\":{\"message\":\"registry.ollama.ai/library/x does not support tools\"}}",
    ));
    let report = rig.provider.probe("x").unwrap();
    assert!(!report.capabilities.tools);
    assert!(
        report
            .notes
            .iter()
            .any(|n| n.contains("does not support tools"))
    );
    assert!(
        report
            .notes
            .iter()
            .any(|n| n.contains("needs a model that supports tool calling"))
    );
}

#[test]
fn test_connection_reports_a_wrong_key_and_an_unreachable_server() {
    let mut rig = openai(ProviderKind::OpenAi, OPENAI, true);
    rig.http.push(FakeReply::json(
        401,
        "{\"error\":{\"message\":\"bad key\"}}",
    ));
    assert!(matches!(
        rig.provider.probe("m"),
        Err(ProviderError::Auth(_))
    ));

    let mut rig = openai(ProviderKind::Ollama, OLLAMA, false);
    rig.http
        .push(FakeReply::failing(atomik_ai::HttpError::Network(
            "refused".into(),
        )));
    assert!(matches!(
        rig.provider.probe("m"),
        Err(ProviderError::Network(_))
    ));
}

#[test]
fn the_probe_names_the_address_when_it_lacks_v1() {
    let mut rig = openai(ProviderKind::Ollama, "http://127.0.0.1:11434", false);
    rig.http.push(FakeReply::json(404, "404 page not found"));
    rig.http.push(models_reply());
    match rig.provider.probe("llama3") {
        Err(ProviderError::BadRequest { message, .. }) => {
            assert!(
                message.contains("use http://127.0.0.1:11434/v1"),
                "{message}"
            );
        }
        other => panic!("expected an address error, got {other:?}"),
    }
    let urls: Vec<String> = rig.http.requests().into_iter().map(|r| r.url).collect();
    assert_eq!(
        urls,
        [
            "http://127.0.0.1:11434/models",
            "http://127.0.0.1:11434/v1/models"
        ]
    );
}

#[test]
fn the_probe_says_so_when_the_server_reports_no_usage() {
    let mut rig = openai(ProviderKind::Ollama, OLLAMA, false);
    rig.http.push(models_reply());
    let chunks: Vec<String> = fragment_chunks_for_echo()
        .into_iter()
        .filter(|c| !c.contains("usage"))
        .collect();
    rig.http.push(sse(&chunks));
    let report = rig.provider.probe("m").unwrap();
    assert!(report.capabilities.tools);
    assert!(!report.capabilities.usage_in_stream);
    assert!(report.notes.iter().any(|n| n.contains("token counts")));
    let _ = FAKE_KEY;
}
