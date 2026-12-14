//! The Claude adapter: Anthropic's Messages API with streaming and tools.

use crate::common::{
    Emitter, RetryPolicy, Step, check_cancel, fetch_json, kinds_for, parse_args, pump_sse,
    read_status_error, with_retry,
};
use crate::cost::PriceTable;
use crate::error::ProviderError;
use crate::http::{HttpRequest, check_url, is_local_host, join_url};
use crate::keys::KeyStore;
use crate::message::{
    Capabilities, ChatRequest, ChatTurn, Flow, Message, Part, Role, StopReason, StreamEvent, Usage,
};
use crate::provider::{ChatProvider, ModelInfo, ProviderInfo, ProviderKind};
use crate::sendlog::{ExchangeMeta, Outcome, Transport};
use crate::sse::SseEvent;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;

/// The API version header the adapter is written for.
pub const ANTHROPIC_VERSION: &str = "2026-10-21";

/// The id the adapter gives to blocks it asks to be sent back unchanged.
pub const OPAQUE_PROVIDER: &str = "anthropic";

/// Claude, through Anthropic's API.
pub struct AnthropicProvider {
    info: ProviderInfo,
    transport: Transport,
    keys: Arc<dyn KeyStore>,
    key_id: String,
    base_url: String,
    prices: PriceTable,
    retry: RetryPolicy,
}

impl std::fmt::Debug for AnthropicProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AnthropicProvider")
            .field("info", &self.info)
            .finish_non_exhaustive()
    }
}

impl AnthropicProvider {
    /// A provider for `base_url` (normally `https://api.anthropic.com`) whose key is the entry
    /// `key_id` of `keys`. The address must be HTTPS (or this computer).
    pub fn new(
        transport: Transport,
        keys: Arc<dyn KeyStore>,
        key_id: impl Into<String>,
        base_url: impl Into<String>,
        model: impl Into<String>,
    ) -> Result<Self, ProviderError> {
        let base_url = base_url.into();
        let parsed = check_url(&base_url)?;
        Ok(Self {
            info: ProviderInfo {
                kind: ProviderKind::Anthropic,
                display_name: ProviderKind::Anthropic.preset().display_name.to_owned(),
                is_local: is_local_host(&parsed.host),
                host: parsed.host,
                model: model.into(),
            },
            transport,
            keys,
            key_id: key_id.into(),
            base_url,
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

    fn headers(&self) -> Result<Vec<(String, String)>, ProviderError> {
        let key = self
            .keys
            .get(&self.key_id)
            .map_err(|e| ProviderError::Auth(e.to_string()))?
            .filter(|k| !k.is_empty())
            .ok_or_else(|| ProviderError::Auth("no key is set for this provider".into()))?;
        Ok(vec![
            ("x-api-key".into(), key.expose().to_owned()),
            ("anthropic-version".into(), ANTHROPIC_VERSION.into()),
            ("content-type".into(), "application/json".into()),
        ])
    }

    fn meta(&self, model: &str, kinds: Vec<String>) -> ExchangeMeta {
        ExchangeMeta {
            provider: ProviderKind::Anthropic.id().to_owned(),
            model: model.to_owned(),
            kinds,
        }
    }
}

/// The request body of a turn.
pub fn build_body(req: &ChatRequest, model: &str) -> Value {
    let mut body = json!({
        "model": model,
        "max_tokens": req.max_tokens,
        "stream": true,
        "messages": messages_json(&req.messages),
        "output_config": { "effort": req.effort.as_str() },
    });
    let mut tools: Vec<Value> = req
        .tools
        .iter()
        .map(|t| {
            json!({
                "name": t.name,
                "description": t.description,
                "input_schema": t.input_schema,
                "strict": true,
            })
        })
        .collect();
    if !req.system.is_empty() {
        // The breakpoint after the tools and the system prompt: the stable prefix is cached.
        body["system"] = json!([{
            "type": "text",
            "text": req.system,
            "cache_control": { "type": "ephemeral" },
        }]);
    } else if let Some(last) = tools.last_mut() {
        last["cache_control"] = json!({ "type": "ephemeral" });
    }
    if !tools.is_empty() {
        body["tools"] = Value::Array(tools);
        body["tool_choice"] = json!({ "type": "auto" });
    }
    body
}

fn messages_json(messages: &[Message]) -> Vec<Value> {
    let mut out = Vec::new();
    for m in messages {
        let mut blocks: Vec<Value> = Vec::new();
        // Tool results lead the user message that carries them.
        let ordered = m
            .parts
            .iter()
            .filter(|p| matches!(p, Part::ToolResult { .. }))
            .chain(
                m.parts
                    .iter()
                    .filter(|p| !matches!(p, Part::ToolResult { .. })),
            );
        for part in ordered {
            match part {
                Part::Text(t) if !t.is_empty() => blocks.push(json!({"type": "text", "text": t})),
                Part::Text(_) => {}
                Part::ToolCall { id, name, args } => {
                    let input = if args.is_object() {
                        args.clone()
                    } else {
                        json!({})
                    };
                    blocks
                        .push(json!({"type": "tool_use", "id": id, "name": name, "input": input}));
                }
                Part::ToolResult {
                    id,
                    content,
                    is_error,
                } => {
                    let mut b =
                        json!({"type": "tool_result", "tool_use_id": id, "content": content});
                    if *is_error {
                        b["is_error"] = Value::Bool(true);
                    }
                    blocks.push(b);
                }
                Part::Image(i) => blocks.push(json!({
                    "type": "image",
                    "source": {"type": "base64", "media_type": i.media_type, "data": i.data_base64},
                })),
                // Claude takes no audio: the program sends it a spectrogram picture instead.
                Part::Audio(_) => {}
                Part::Opaque { provider, json } if provider == OPAQUE_PROVIDER => {
                    blocks.push(json.clone());
                }
                Part::Opaque { .. } => {}
            }
        }
        if blocks.is_empty() {
            continue;
        }
        let role = match m.role {
            Role::User => "user",
            Role::Assistant => "assistant",
        };
        out.push(json!({"role": role, "content": blocks}));
    }
    out
}

enum Block {
    Text(String),
    Tool {
        id: String,
        name: String,
        json: String,
    },
    Thinking {
        thinking: String,
        signature: String,
    },
    Raw(Value),
}

#[derive(Default)]
struct StreamState {
    blocks: BTreeMap<u64, Block>,
    stop: Option<StopReason>,
    usage: Usage,
    saw_usage: bool,
    done: bool,
}

fn stop_reason(s: &str) -> StopReason {
    match s {
        "end_turn" => StopReason::EndTurn,
        "tool_use" => StopReason::ToolUse,
        "max_tokens" => StopReason::MaxTokens,
        "refusal" => StopReason::Refusal,
        other => StopReason::Other(other.to_owned()),
    }
}

fn read_usage(v: &Value, into: &mut Usage) -> bool {
    let mut any = false;
    let mut take = |key: &str, slot: &mut u64, keep_nonzero: bool| {
        if let Some(n) = v.get(key).and_then(Value::as_u64) {
            if !keep_nonzero || n > 0 {
                *slot = n;
            }
            any = true;
        }
    };
    take("input_tokens", &mut into.input_tokens, true);
    take("cache_read_input_tokens", &mut into.cache_read_tokens, true);
    take(
        "cache_creation_input_tokens",
        &mut into.cache_write_tokens,
        true,
    );
    take("output_tokens", &mut into.output_tokens, false);
    any
}

fn stream_error(v: &Value, request_id: Option<String>) -> ProviderError {
    let kind = v
        .pointer("/error/type")
        .and_then(Value::as_str)
        .unwrap_or("");
    let message = v
        .pointer("/error/message")
        .and_then(Value::as_str)
        .unwrap_or("the provider reported an error")
        .to_owned();
    match kind {
        "overloaded_error" => ProviderError::Overloaded {
            status: 529,
            message,
        },
        "api_error" => ProviderError::Overloaded {
            status: 500,
            message,
        },
        "rate_limit_error" => ProviderError::RateLimit {
            retry_after: None,
            message,
        },
        "authentication_error" | "permission_error" => ProviderError::Auth(message),
        "invalid_request_error" | "not_found_error" | "request_too_large" => {
            ProviderError::BadRequest {
                message,
                request_id: request_id.or_else(|| {
                    v.get("request_id")
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                }),
            }
        }
        other => ProviderError::Protocol(format!("{other}: {message}")),
    }
}

impl StreamState {
    fn handle(
        &mut self,
        event: &SseEvent,
        request_id: &Option<String>,
        em: &mut Emitter<'_>,
    ) -> Result<Step, ProviderError> {
        let v: Value = match serde_json::from_str(&event.data) {
            Ok(v) => v,
            Err(_) if event.event.as_deref() == Some("ping") => return Ok(Step::Continue),
            Err(e) => {
                return Err(ProviderError::Protocol(format!(
                    "a stream event is not JSON: {e}"
                )));
            }
        };
        let kind = v
            .get("type")
            .and_then(Value::as_str)
            .or(event.event.as_deref())
            .unwrap_or("");
        let index = v.get("index").and_then(Value::as_u64).unwrap_or(0);
        match kind {
            "ping" => {}
            "error" => return Err(stream_error(&v, request_id.clone())),
            "message_start" => {
                if let Some(u) = v.pointer("/message/usage") {
                    self.saw_usage |= read_usage(u, &mut self.usage);
                }
            }
            "content_block_start" => {
                let block = v.get("content_block").cloned().unwrap_or(Value::Null);
                let text_of = |key: &str| {
                    block
                        .get(key)
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned()
                };
                match block.get("type").and_then(Value::as_str).unwrap_or("") {
                    "text" => {
                        let t = text_of("text");
                        if !t.is_empty() {
                            em.emit(StreamEvent::TextDelta(t.clone()))?;
                        }
                        self.blocks.insert(index, Block::Text(t));
                    }
                    "tool_use" => {
                        let (id, name) = (text_of("id"), text_of("name"));
                        em.emit(StreamEvent::ToolCallStart {
                            id: id.clone(),
                            name: name.clone(),
                        })?;
                        self.blocks.insert(
                            index,
                            Block::Tool {
                                id,
                                name,
                                json: String::new(),
                            },
                        );
                    }
                    "thinking" => {
                        self.blocks.insert(
                            index,
                            Block::Thinking {
                                thinking: text_of("thinking"),
                                signature: text_of("signature"),
                            },
                        );
                    }
                    _ => {
                        self.blocks.insert(index, Block::Raw(block));
                    }
                }
            }
            "content_block_delta" => {
                let delta = v.get("delta").cloned().unwrap_or(Value::Null);
                let field = |key: &str| delta.get(key).and_then(Value::as_str).map(str::to_owned);
                match (
                    delta.get("type").and_then(Value::as_str),
                    self.blocks.get_mut(&index),
                ) {
                    (Some("text_delta"), Some(Block::Text(t))) => {
                        if let Some(piece) = field("text") {
                            t.push_str(&piece);
                            em.emit(StreamEvent::TextDelta(piece))?;
                        }
                    }
                    (Some("input_json_delta"), Some(Block::Tool { id, json, .. })) => {
                        if let Some(piece) = field("partial_json") {
                            json.push_str(&piece);
                            em.emit(StreamEvent::ToolArgsDelta {
                                id: id.clone(),
                                json: piece,
                            })?;
                        }
                    }
                    (Some("thinking_delta"), Some(Block::Thinking { thinking, .. })) => {
                        thinking.push_str(&field("thinking").unwrap_or_default());
                    }
                    (Some("signature_delta"), Some(Block::Thinking { signature, .. })) => {
                        signature.push_str(&field("signature").unwrap_or_default());
                    }
                    _ => {}
                }
            }
            "content_block_stop" => {
                if let Some(Block::Tool { id, .. }) = self.blocks.get(&index) {
                    em.emit(StreamEvent::ToolCallEnd { id: id.clone() })?;
                }
            }
            "message_delta" => {
                if let Some(s) = v.pointer("/delta/stop_reason").and_then(Value::as_str) {
                    self.stop = Some(stop_reason(s));
                }
                if let Some(u) = v.get("usage") {
                    self.saw_usage |= read_usage(u, &mut self.usage);
                }
            }
            "message_stop" => {
                self.done = true;
                return Ok(Step::Done);
            }
            _ => {}
        }
        Ok(Step::Continue)
    }

    fn into_message(self) -> Message {
        let mut parts = Vec::new();
        for block in self.blocks.into_values() {
            match block {
                Block::Text(t) => {
                    if !t.is_empty() {
                        parts.push(Part::Text(t));
                    }
                }
                Block::Tool { id, name, json } => parts.push(Part::ToolCall {
                    id,
                    name,
                    args: parse_args(&json),
                }),
                Block::Thinking {
                    thinking,
                    signature,
                } => parts.push(Part::Opaque {
                    provider: OPAQUE_PROVIDER.into(),
                    json: json!({"type": "thinking", "thinking": thinking, "signature": signature}),
                }),
                Block::Raw(v) => parts.push(Part::Opaque {
                    provider: OPAQUE_PROVIDER.into(),
                    json: v,
                }),
            }
        }
        Message {
            role: Role::Assistant,
            parts,
        }
    }
}

impl ChatProvider for AnthropicProvider {
    fn info(&self) -> &ProviderInfo {
        &self.info
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            tools: true,
            streaming_tools: true,
            image_in: true,
            audio_in: false,
            prompt_cache: true,
            usage_in_stream: true,
        }
    }

    fn list_models(&mut self) -> Result<Vec<ModelInfo>, ProviderError> {
        let request = HttpRequest::get(
            format!("{}?limit=1000", join_url(&self.base_url, "v1/models")),
            self.headers()?,
        );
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
                    display_name: m
                        .get("display_name")
                        .and_then(Value::as_str)
                        .unwrap_or(&id)
                        .to_owned(),
                    context_window: m.get("max_input_tokens").and_then(Value::as_u64),
                    max_output: m.get("max_tokens").and_then(Value::as_u64),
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
        let body = serde_json::to_vec(&build_body(req, &model))
            .map_err(|e| ProviderError::Protocol(e.to_string()))?;
        let headers = self.headers()?;
        let url = join_url(&self.base_url, "v1/messages");
        let meta = self.meta(&model, kinds_for(req));
        let (transport, prices, local) = (&self.transport, &self.prices, self.info.is_local);
        let cancel = req.cancel.as_ref();
        with_retry(&self.retry, cancel, |delivered| {
            check_cancel(cancel)?;
            let mut sent = transport.send(
                &meta,
                HttpRequest::post(url.clone(), headers.clone(), body.clone())
                    .with_attachment_cap(req.has_attachment())
                    .with_cancel(cancel),
            )?;
            if !(200..300).contains(&sent.status) {
                let err = read_status_error(&mut sent);
                sent.finish(Outcome {
                    error: Some(err.to_string()),
                    ..Outcome::default()
                });
                return Err(err);
            }
            let request_id = sent.request_id();
            let mut state = StreamState::default();
            let mut em = Emitter::new(&mut *on);
            let finished = pump_sse(&mut sent.body, cancel, |event| {
                state.handle(&event, &request_id, &mut em)
            });
            let result = finished.and_then(|done| {
                if !done || !state.done {
                    return Err(ProviderError::Truncated);
                }
                let stop = state.stop.clone().ok_or(ProviderError::Truncated)?;
                let usage = state.saw_usage.then_some(state.usage);
                if let Some(u) = usage {
                    em.emit(StreamEvent::Usage(u))?;
                }
                em.emit(StreamEvent::Stop(stop.clone()))?;
                Ok((stop, usage))
            });
            *delivered = em.delivered;
            let usage = state.saw_usage.then_some(state.usage);
            let cost_usd = usage.and_then(|u| prices.cost(&model, &u, local));
            sent.finish(Outcome {
                request_id: None,
                usage,
                cost_usd,
                error: result.as_ref().err().map(ToString::to_string),
            });
            let (stop, usage) = result?;
            if stop == StopReason::Refusal {
                return Err(ProviderError::Refusal(
                    "the model declined to answer this request".into(),
                ));
            }
            Ok(ChatTurn {
                message: state.into_message(),
                stop,
                usage,
                request_id,
            })
        })
    }
}
