//! The OpenAI-compatible adapter: `/chat/completions` of OpenAI itself and of the local servers
//! (Ollama, LM Studio, llama.cpp) and any other address that speaks the same API.

use crate::attach::model_takes_audio;
use crate::common::{
    Emitter, RetryPolicy, Step, args_text, check_cancel, fetch_json, kinds_for, parse_args,
    pump_sse, read_status_error, with_retry,
};
use crate::cost::PriceTable;
use crate::error::ProviderError;
use crate::http::{HttpRequest, check_url, is_local_host, join_url};
use crate::keys::KeyStore;
use crate::message::{
    Capabilities, ChatRequest, ChatTurn, Flow, Message, Part, Role, StopReason, StreamEvent,
    ToolDef, Usage,
};
use crate::provider::{ChatProvider, ModelInfo, Preset, ProviderInfo, ProviderKind};
use crate::sendlog::{ExchangeMeta, Outcome, Transport};
use crate::sse::SseEvent;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;

/// What "Test connection" found out about a server.
#[derive(Debug, Clone, PartialEq)]
pub struct ProbeReport {
    /// What the server can do; the provider uses it from now on.
    pub capabilities: Capabilities,
    /// How many models the server listed (`None`: it has no list, or the list failed).
    pub models_listed: Option<usize>,
    /// The models the server listed, for the picker (empty when it listed none).
    pub models: Vec<ModelInfo>,
    /// Plain notes for the settings ("this server does not stream tool calls").
    pub notes: Vec<String>,
}

/// An OpenAI-compatible provider.
pub struct OpenAiProvider {
    info: ProviderInfo,
    preset: Preset,
    transport: Transport,
    keys: Arc<dyn KeyStore>,
    key_id: String,
    base_url: String,
    caps: Capabilities,
    prices: PriceTable,
    retry: RetryPolicy,
}

impl std::fmt::Debug for OpenAiProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpenAiProvider")
            .field("info", &self.info)
            .field("caps", &self.caps)
            .finish_non_exhaustive()
    }
}

impl OpenAiProvider {
    /// A provider of `kind` (any kind but Anthropic) for `base_url`, whose key is the entry
    /// `key_id` of `keys`. The address must be HTTPS or this computer.
    pub fn new(
        kind: ProviderKind,
        transport: Transport,
        keys: Arc<dyn KeyStore>,
        key_id: impl Into<String>,
        base_url: impl Into<String>,
        model: impl Into<String>,
    ) -> Result<Self, ProviderError> {
        let preset = *kind.preset();
        if kind == ProviderKind::Anthropic {
            return Err(ProviderError::Protocol(
                "Anthropic does not use the OpenAI-compatible API".into(),
            ));
        }
        let base_url = base_url.into();
        let parsed = check_url(&base_url)?;
        let is_local = is_local_host(&parsed.host);
        let model: String = model.into();
        Ok(Self {
            info: ProviderInfo {
                kind,
                display_name: preset.display_name.to_owned(),
                host: parsed.host,
                is_local,
                model: model.clone(),
            },
            preset,
            transport,
            keys,
            key_id: key_id.into(),
            base_url,
            // Until "Test connection" says otherwise: tool calls stream, usage is reported.
            caps: Capabilities {
                tools: true,
                streaming_tools: true,
                image_in: kind == ProviderKind::OpenAi,
                audio_in: model_takes_audio(&model),
                prompt_cache: false,
                usage_in_stream: true,
            },
            prices: PriceTable::builtin(),
            retry: RetryPolicy::default(),
        })
    }

    /// Replaces the price table (the settings' overrides).
    pub fn set_prices(&mut self, prices: PriceTable) {
        self.prices = prices;
    }

    /// Replaces the retry pause (tests).
    pub fn set_retry(&mut self, retry: RetryPolicy) {
        self.retry = retry;
    }

    /// Sets what the server can do (from an earlier probe, kept in the settings).
    pub fn set_capabilities(&mut self, caps: Capabilities) {
        self.caps = caps;
    }

    fn headers(&self) -> Result<Vec<(String, String)>, ProviderError> {
        let key = self
            .keys
            .get(&self.key_id)
            .map_err(|e| ProviderError::Auth(e.to_string()))?
            .filter(|k| !k.is_empty());
        let mut headers = vec![("content-type".to_owned(), "application/json".to_owned())];
        match key {
            Some(k) => headers.push(("authorization".into(), format!("Bearer {}", k.expose()))),
            None if self.preset.key_required => {
                return Err(ProviderError::Auth(
                    "no key is set for this provider".into(),
                ));
            }
            None => {}
        }
        Ok(headers)
    }

    fn meta(&self, model: &str, kinds: Vec<String>) -> ExchangeMeta {
        ExchangeMeta {
            provider: self.info.kind.id().to_owned(),
            model: model.to_owned(),
            kinds,
        }
    }

    fn body(&self, req: &ChatRequest, model: &str, stream: bool) -> Value {
        build_body(req, model, &self.preset, stream, self.caps.tools)
    }

    /// The address with /v1 added, when it lacks it and the model list answers there.
    fn address_with_v1(&self) -> Option<String> {
        let base = self.base_url.trim_end_matches('/');
        if base.ends_with("/v1") {
            return None;
        }
        let fixed = join_url(base, "v1");
        let request = HttpRequest::get(join_url(&fixed, "models"), self.headers().ok()?);
        let meta = self.meta("", vec!["model list".into()]);
        let doc = fetch_json(&self.transport, &meta, request, |_| Outcome::default()).ok()?;
        doc.get("data").and_then(Value::as_array).map(|_| fixed)
    }

    /// "Test connection": lists the models, then finds out how tool calls work on this server
    /// with a tiny request (streaming first, then not streaming). The result is applied to this
    /// provider and returned for the settings to keep.
    pub fn probe(&mut self, model: &str) -> Result<ProbeReport, ProviderError> {
        let mut notes = Vec::new();
        let (models, models_listed) = match self.list_models() {
            Ok(list) => {
                let n = list.len();
                (list, Some(n))
            }
            Err(
                e @ (ProviderError::Auth(_)
                | ProviderError::Network(_)
                | ProviderError::InsecureAddress(_)),
            ) => {
                return Err(e);
            }
            Err(e) => {
                // A server of this family answers under /v1: an address without it reaches
                // nothing, and every request after this one would fail the same way.
                if let Some(fixed) = self.address_with_v1() {
                    return Err(ProviderError::BadRequest {
                        message: format!("nothing answers at this address: use {fixed}"),
                        request_id: None,
                    });
                }
                notes.push(format!("the server has no usable model list ({e})"));
                (Vec::new(), None)
            }
        };
        if model.is_empty() {
            return Err(ProviderError::BadRequest {
                message: "choose a model first".into(),
                request_id: None,
            });
        }
        let mut caps = Capabilities {
            tools: false,
            streaming_tools: false,
            image_in: self.caps.image_in,
            audio_in: model_takes_audio(model),
            prompt_cache: false,
            usage_in_stream: false,
        };
        let mut req = ChatRequest::new(model);
        req.max_tokens = 256;
        req.messages = vec![Message::user_text(
            "Call the echo tool with the text ok. Do not answer in words.",
        )];
        req.tools = vec![ToolDef {
            name: "echo".into(),
            description: "Returns its text.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {"text": {"type": "string"}},
                "required": ["text"],
                "additionalProperties": false,
            }),
        }];
        req.content_kinds = vec!["connection test".into()];
        let had_tool =
            |turn: &ChatTurn| turn.message.tool_calls().any(|(_, name, _)| name == "echo");

        self.caps.tools = true;
        self.caps.streaming_tools = true;
        match self.send(&req, &mut |_| Flow::Continue) {
            Ok(turn) => {
                caps.usage_in_stream = turn.usage.is_some();
                if had_tool(&turn) {
                    caps.tools = true;
                    caps.streaming_tools = true;
                } else {
                    // No call in the stream: some servers only support tools without streaming.
                    self.caps.streaming_tools = false;
                    match self.send(&req, &mut |_| Flow::Continue) {
                        Ok(t) if had_tool(&t) => {
                            caps.tools = true;
                            notes.push(
                                "this server does not stream tool calls: tool turns are sent without streaming"
                                    .into(),
                            );
                        }
                        Ok(_) => notes.push(
                            "this model did not call the test tool: it may not support tools"
                                .into(),
                        ),
                        Err(ProviderError::BadRequest { message, .. }) => {
                            notes.push(format!("the server refused tools: {message}"));
                        }
                        Err(e) => return Err(e),
                    }
                }
            }
            Err(ProviderError::BadRequest { message, .. }) => {
                notes.push(format!("the server refused tools: {message}"));
            }
            Err(e) => return Err(e),
        }
        if caps.tools && !caps.usage_in_stream {
            notes
                .push("this server does not report token counts: the cost shows as unknown".into());
        }
        if !caps.tools {
            notes.push("the assistant needs a model that supports tool calling".into());
        }
        self.caps = caps;
        Ok(ProbeReport {
            capabilities: caps,
            models_listed,
            models,
            notes,
        })
    }
}

fn tool_json(t: &ToolDef, strict: bool) -> Value {
    let mut f = json!({
        "name": t.name,
        "description": t.description,
        "parameters": t.input_schema,
    });
    if strict {
        f["strict"] = Value::Bool(true);
    }
    json!({"type": "function", "function": f})
}

/// The request body of a turn.
pub fn build_body(
    req: &ChatRequest,
    model: &str,
    preset: &Preset,
    stream: bool,
    with_tools: bool,
) -> Value {
    let mut body = json!({
        "model": model,
        "messages": messages_json(&req.system, &req.messages),
        "stream": stream,
    });
    if stream {
        body["stream_options"] = json!({"include_usage": true});
    }
    let limit = if preset.max_completion_tokens {
        "max_completion_tokens"
    } else {
        "max_tokens"
    };
    body[limit] = json!(req.max_tokens);
    if with_tools && !req.tools.is_empty() {
        body["tools"] = Value::Array(
            req.tools
                .iter()
                .map(|t| tool_json(t, preset.strict_tools))
                .collect(),
        );
        body["tool_choice"] = json!("auto");
    }
    body
}

fn messages_json(system: &str, messages: &[Message]) -> Vec<Value> {
    let mut out = Vec::new();
    if !system.is_empty() {
        out.push(json!({"role": "system", "content": system}));
    }
    for m in messages {
        match m.role {
            Role::User => {
                for p in &m.parts {
                    if let Part::ToolResult {
                        id,
                        content,
                        is_error,
                    } = p
                    {
                        let text = if *is_error {
                            format!("Error: {content}")
                        } else {
                            content.clone()
                        };
                        out.push(json!({"role": "tool", "tool_call_id": id, "content": text}));
                    }
                }
                let mut content: Vec<Value> = Vec::new();
                let mut has_image = false;
                for p in &m.parts {
                    match p {
                        Part::Text(t) if !t.is_empty() => {
                            content.push(json!({"type": "text", "text": t}));
                        }
                        Part::Audio(a) => {
                            has_image = true;
                            content.push(json!({
                                "type": "input_audio",
                                "input_audio": {"data": a.data_base64, "format": a.format},
                            }));
                        }
                        Part::Image(i) => {
                            has_image = true;
                            content.push(json!({
                                "type": "image_url",
                                "image_url": {"url": format!("data:{};base64,{}", i.media_type, i.data_base64)},
                            }));
                        }
                        _ => {}
                    }
                }
                if content.is_empty() {
                    continue;
                }
                if has_image {
                    out.push(json!({"role": "user", "content": content}));
                } else {
                    let joined: Vec<&str> = content
                        .iter()
                        .filter_map(|c| c.get("text").and_then(Value::as_str))
                        .collect();
                    out.push(json!({"role": "user", "content": joined.join("\n")}));
                }
            }
            Role::Assistant => {
                let text = m.text();
                let calls: Vec<Value> = m
                    .tool_calls()
                    .map(|(id, name, args)| {
                        json!({
                            "id": id,
                            "type": "function",
                            "function": {"name": name, "arguments": args_text(args)},
                        })
                    })
                    .collect();
                if text.is_empty() && calls.is_empty() {
                    continue;
                }
                let mut msg = json!({"role": "assistant"});
                msg["content"] = if text.is_empty() {
                    Value::Null
                } else {
                    Value::String(text)
                };
                if !calls.is_empty() {
                    msg["tool_calls"] = Value::Array(calls);
                }
                out.push(msg);
            }
        }
    }
    out
}

#[derive(Default)]
struct ToolAcc {
    id: String,
    name: String,
    args: String,
    started: bool,
    ended: bool,
}

#[derive(Default)]
struct StreamState {
    text: String,
    refusal: String,
    tools: BTreeMap<u64, ToolAcc>,
    finish: Option<String>,
    usage: Option<Usage>,
}

fn read_usage(u: &Value) -> Option<Usage> {
    let prompt = u.get("prompt_tokens").and_then(Value::as_u64);
    let output = u.get("completion_tokens").and_then(Value::as_u64);
    if prompt.is_none() && output.is_none() {
        return None;
    }
    let cached = u
        .pointer("/prompt_tokens_details/cached_tokens")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let prompt = prompt.unwrap_or(0);
    Some(Usage {
        input_tokens: prompt.saturating_sub(cached),
        cache_read_tokens: cached.min(prompt),
        cache_write_tokens: 0,
        output_tokens: output.unwrap_or(0),
    })
}

fn stream_error(v: &Value) -> ProviderError {
    let e = &v["error"];
    let message = e
        .get("message")
        .and_then(Value::as_str)
        .or_else(|| e.as_str())
        .unwrap_or("the server reported an error")
        .to_owned();
    let kind = e.get("type").and_then(Value::as_str).unwrap_or("");
    let code = e.get("code").map(Value::to_string).unwrap_or_default();
    match (kind, code.as_str()) {
        ("rate_limit_error", _) | (_, "\"rate_limit_exceeded\"" | "429") => {
            ProviderError::RateLimit {
                retry_after: None,
                message,
            }
        }
        ("authentication_error" | "invalid_api_key", _) | (_, "\"invalid_api_key\"" | "401") => {
            ProviderError::Auth(message)
        }
        ("server_error" | "overloaded_error", _) | (_, "500" | "503" | "529") => {
            ProviderError::Overloaded {
                status: 500,
                message,
            }
        }
        _ => ProviderError::BadRequest {
            message,
            request_id: None,
        },
    }
}

impl StreamState {
    /// Applies one chunk of a stream, or one whole non-streaming answer.
    fn apply(&mut self, v: &Value, em: &mut Emitter<'_>) -> Result<(), ProviderError> {
        if v.get("error").is_some_and(|e| !e.is_null()) {
            return Err(stream_error(v));
        }
        if let Some(u) = v.get("usage").filter(|u| !u.is_null())
            && let Some(usage) = read_usage(u)
        {
            self.usage = Some(usage);
        }
        let Some(choice) = v.pointer("/choices/0") else {
            return Ok(());
        };
        // A streamed chunk has `delta`; a whole answer has `message`.
        let delta = choice
            .get("delta")
            .filter(|d| !d.is_null())
            .or_else(|| choice.get("message"))
            .cloned()
            .unwrap_or(Value::Null);
        if let Some(t) = delta.get("content").and_then(Value::as_str)
            && !t.is_empty()
        {
            self.text.push_str(t);
            em.emit(StreamEvent::TextDelta(t.to_owned()))?;
        }
        if let Some(r) = delta.get("refusal").and_then(Value::as_str) {
            self.refusal.push_str(r);
        }
        if let Some(calls) = delta.get("tool_calls").and_then(Value::as_array) {
            for (position, call) in calls.iter().enumerate() {
                let index = call
                    .get("index")
                    .and_then(Value::as_u64)
                    .unwrap_or(position as u64);
                let acc = self.tools.entry(index).or_default();
                if !acc.started
                    && let Some(id) = call.get("id").and_then(Value::as_str)
                    && !id.is_empty()
                {
                    acc.id = id.to_owned();
                }
                let function = call.get("function");
                if !acc.started
                    && let Some(name) = function.and_then(|f| f.get("name")).and_then(Value::as_str)
                {
                    acc.name.push_str(name);
                }
                let piece = function
                    .and_then(|f| f.get("arguments"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                acc.args.push_str(piece);
                if !acc.started && !acc.name.is_empty() {
                    acc.started = true;
                    if acc.id.is_empty() {
                        acc.id = format!("call_{index}");
                    }
                    em.emit(StreamEvent::ToolCallStart {
                        id: acc.id.clone(),
                        name: acc.name.clone(),
                    })?;
                    if !acc.args.is_empty() {
                        em.emit(StreamEvent::ToolArgsDelta {
                            id: acc.id.clone(),
                            json: acc.args.clone(),
                        })?;
                    }
                } else if acc.started && !piece.is_empty() {
                    em.emit(StreamEvent::ToolArgsDelta {
                        id: acc.id.clone(),
                        json: piece.to_owned(),
                    })?;
                }
            }
        }
        if let Some(reason) = choice.get("finish_reason").and_then(Value::as_str) {
            self.finish = Some(reason.to_owned());
            self.end_tools(em)?;
        }
        Ok(())
    }

    fn end_tools(&mut self, em: &mut Emitter<'_>) -> Result<(), ProviderError> {
        for acc in self.tools.values_mut() {
            if acc.started && !acc.ended {
                acc.ended = true;
                em.emit(StreamEvent::ToolCallEnd { id: acc.id.clone() })?;
            }
        }
        Ok(())
    }

    fn handle(&mut self, event: &SseEvent, em: &mut Emitter<'_>) -> Result<Step, ProviderError> {
        let data = event.data.trim();
        if data == "[DONE]" {
            return Ok(Step::Done);
        }
        let v: Value = serde_json::from_str(data)
            .map_err(|e| ProviderError::Protocol(format!("a stream chunk is not JSON: {e}")))?;
        self.apply(&v, em)?;
        Ok(Step::Continue)
    }

    /// The stop reason, mapped. A server may say "stop" while it asks for tools (older Ollama):
    /// the calls win.
    fn stop(&self) -> Option<StopReason> {
        let has_calls = self.tools.values().any(|t| t.started);
        let reason = self.finish.as_deref().map(|r| match r {
            "stop" => StopReason::EndTurn,
            "tool_calls" | "function_call" => StopReason::ToolUse,
            "length" => StopReason::MaxTokens,
            "content_filter" => StopReason::Refusal,
            other => StopReason::Other(other.to_owned()),
        })?;
        Some(if reason == StopReason::EndTurn && has_calls {
            StopReason::ToolUse
        } else {
            reason
        })
    }

    fn into_message(self) -> Message {
        let mut parts = Vec::new();
        if !self.text.is_empty() {
            parts.push(Part::Text(self.text));
        }
        for acc in self.tools.into_values().filter(|t| t.started) {
            parts.push(Part::ToolCall {
                id: acc.id,
                name: acc.name,
                args: parse_args(&acc.args),
            });
        }
        Message {
            role: Role::Assistant,
            parts,
        }
    }
}

impl ChatProvider for OpenAiProvider {
    fn info(&self) -> &ProviderInfo {
        &self.info
    }

    fn capabilities(&self) -> Capabilities {
        self.caps
    }

    fn list_models(&mut self) -> Result<Vec<ModelInfo>, ProviderError> {
        let request = HttpRequest::get(join_url(&self.base_url, "models"), self.headers()?);
        let meta = self.meta("", vec!["model list".into()]);
        let doc = fetch_json(&self.transport, &meta, request, |_| Outcome::default())?;
        let list = doc
            .get("data")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        Ok(list
            .iter()
            .filter_map(|m| {
                let id = m.get("id").and_then(Value::as_str)?.to_owned();
                Some(ModelInfo {
                    display_name: id.clone(),
                    context_window: None,
                    max_output: None,
                    id,
                })
            })
            .collect())
    }

    fn send(
        &mut self,
        req: &ChatRequest,
        on: &mut dyn FnMut(StreamEvent) -> Flow,
    ) -> Result<ChatTurn, ProviderError> {
        let model = if req.model.is_empty() {
            self.info.model.clone()
        } else {
            req.model.clone()
        };
        // A server that does not stream tool calls gets a plain request for a tool turn.
        let stream = self.caps.streaming_tools || req.tools.is_empty() || !self.caps.tools;
        let body = serde_json::to_vec(&self.body(req, &model, stream))
            .map_err(|e| ProviderError::Protocol(e.to_string()))?;
        let headers = self.headers()?;
        let url = join_url(&self.base_url, "chat/completions");
        let meta = self.meta(&model, kinds_for(req));
        let (transport, prices, local) = (&self.transport, &self.prices, self.info.is_local);
        let cancel = req.cancel.as_ref();
        with_retry(&self.retry, cancel, |delivered| {
            check_cancel(cancel)?;
            let request = HttpRequest::post(url.clone(), headers.clone(), body.clone())
                .with_attachment_cap(req.has_attachment())
                .with_cancel(cancel);
            let mut state = StreamState::default();
            let mut em = Emitter::new(&mut *on);
            let (request_id, result) = if stream {
                let mut sent = transport.send(&meta, request)?;
                if !(200..300).contains(&sent.status) {
                    let err = read_status_error(&mut sent);
                    sent.finish(Outcome {
                        error: Some(err.to_string()),
                        ..Outcome::default()
                    });
                    return Err(err);
                }
                let request_id = sent.request_id();
                let finished = pump_sse(&mut sent.body, cancel, |event| {
                    state.handle(&event, &mut em)
                });
                let result = finished.and_then(|done| {
                    // The stream may end without `[DONE]` once the reason is known.
                    if done || state.finish.is_some() {
                        Ok(())
                    } else {
                        Err(ProviderError::Truncated)
                    }
                });
                let cost = state.usage.and_then(|u| prices.cost(&model, &u, local));
                sent.finish(Outcome {
                    request_id: None,
                    usage: state.usage,
                    cost_usd: cost,
                    error: result.as_ref().err().map(ToString::to_string),
                });
                (request_id, result)
            } else {
                let mut request_id = None;
                let doc = fetch_json(transport, &meta, request, |doc| {
                    let usage = doc.get("usage").and_then(read_usage);
                    Outcome {
                        request_id: None,
                        usage,
                        cost_usd: usage.and_then(|u| prices.cost(&model, &u, local)),
                        error: None,
                    }
                });
                let result = doc.and_then(|doc| {
                    request_id = doc.get("id").and_then(Value::as_str).map(str::to_owned);
                    state.apply(&doc, &mut em)
                });
                (request_id, result)
            };
            *delivered = em.delivered;
            result?;
            state.end_tools(&mut em)?;
            let stop = state.stop().unwrap_or_else(|| {
                if state.tools.values().any(|t| t.started) {
                    StopReason::ToolUse
                } else {
                    StopReason::EndTurn
                }
            });
            if let Some(u) = state.usage {
                em.emit(StreamEvent::Usage(u))?;
            }
            em.emit(StreamEvent::Stop(stop.clone()))?;
            if stop == StopReason::Refusal || !state.refusal.is_empty() {
                let words = if state.refusal.is_empty() {
                    "the content filter stopped the answer".to_owned()
                } else {
                    state.refusal.clone()
                };
                return Err(ProviderError::Refusal(words));
            }
            let usage = state.usage;
            Ok(ChatTurn {
                message: state.into_message(),
                stop,
                usage,
                request_id,
            })
        })
    }
}
