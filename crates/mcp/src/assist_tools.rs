//! `session_assist`: runs the assistant on the headless session with a scripted model and returns
//! what it did, so the Assistant pane and its proposal cards can be checked with `session_texts`
//! and `session_screenshot`.
//!
//! No network is involved and no provider is needed: a scripted model (the fake of
//! `atomik_ai::testing`) answers each request in turn, and the real agent loop, tool registry and
//! proposal store run on the session's project. The assistant is switched on for the session and
//! its pane is shown, so the next `session_texts` or `session_screenshot` shows the conversation
//! and the cards. `session_command` with `view.detach_assistant` detaches the pane into a window
//! of its own like any other.
//!
//! A live smoke test against a real provider exists only behind the environment variable
//! `ATOMIK_ASSIST_LIVE_KEY` (see `docs/TESTING.md`) and never runs in CI.

use crate::rpc::{Server, Tool};
use crate::tool::{Args, ToolOutput, definition};
use atomik_ai::testing::{FakeProvider, Reply};
use atomik_ai::{ProviderError, StopReason, Usage};
use atomik_app::assist::agent::{AssistAgent, EndKind, Entry, ProviderMaker};
use atomik_app::assist::tools::{ToolKind, ToolRegistry};
use atomik_app::session::SystemBackend;
use atomik_app::shell::Shell;
use serde_json::{Value, json};
use std::time::Duration;

/// The assistant tool.
pub const TOOLS: &[Tool] = &[Tool {
    name: "session_assist",
    definition: assist_def,
    run: assist,
}];

/// The assistant's tools as the description lists them, from its registry: the tools, then the
/// analyses.
fn tool_names() -> String {
    let registry = ToolRegistry::new();
    let quoted = |analysis: bool| {
        registry
            .tools()
            .iter()
            .filter(|t| (t.kind == ToolKind::Analysis) == analysis)
            .map(|t| format!("`{}`", t.name))
            .collect::<Vec<_>>()
            .join(", ")
    };
    format!("{}, and the analyses {}", quoted(false), quoted(true))
}

fn assist_def() -> Value {
    definition(
        "session_assist",
        &format!(
            "Runs the assistant on the session's project with a scripted model and returns what happened: the conversation, and the proposal cards (id, title, summary, status, items, the `doc_compare` diff lines, the numbers `measured` before and after when the script measured it, what it touches, whether it is destructive). `message` is what the user types. `script` is the model's answers, one object per model turn, in order: `text` (what it writes), `tool_calls` (a list of `{{name, args}}` for the tools {tools}), `usage` (`{{input, output}}` tokens), and `stop` (`max_tokens` or `refusal`) or `error` (`auth`, `rate_limit`, `offline`, `overloaded`) to make the request end that way. With no `script` the model answers `Understood.` The assistant is switched on for the session and its pane is shown: `session_texts` and `session_screenshot` then show the conversation and the cards. Cards can be acted on with `action` `preview`, `accept`, `reject`, `reopen` or `end_preview` and `proposal` (the card's id), `items` (the item ids to keep checked; default all). Nothing is sent anywhere. Returns `unmet`, the turns of the script the loop did not use.",
            tools = tool_names()
        ),
        &[
            (
                "message",
                "string",
                "What the user types (omit to only act on a card).",
            ),
            ("script", "array", "The model's answers, one per turn."),
            (
                "action",
                "string",
                "preview, accept, reject, reopen or end_preview, on `proposal`.",
            ),
            (
                "proposal",
                "string",
                "The proposal id for `action` (p1, p2, ...).",
            ),
            (
                "items",
                "array",
                "The item ids to keep checked for preview or accept.",
            ),
        ],
        &[],
    )
}

fn usage_of(v: &Value) -> Option<Usage> {
    let o = v.as_object()?;
    Some(Usage {
        input_tokens: o.get("input").and_then(Value::as_u64).unwrap_or(0),
        output_tokens: o.get("output").and_then(Value::as_u64).unwrap_or(0),
        ..Usage::default()
    })
}

fn reply_of(step: &Value) -> Result<Reply, String> {
    let o = step
        .as_object()
        .ok_or("each script step must be an object")?;
    if let Some(e) = o.get("error").and_then(Value::as_str) {
        return Ok(Reply::error(match e {
            "auth" => ProviderError::Auth("the key was refused".into()),
            "rate_limit" => ProviderError::RateLimit {
                retry_after: Some(Duration::from_secs(20)),
                message: "slow down".into(),
            },
            "offline" => ProviderError::Network("no connection".into()),
            "overloaded" => ProviderError::Overloaded {
                status: 529,
                message: "overloaded".into(),
            },
            other => {
                return Err(format!(
                    "`{other}` is not an error: auth, rate_limit, offline or overloaded"
                ));
            }
        }));
    }
    let mut reply: Option<Reply> = None;
    let text = o.get("text").and_then(Value::as_str);
    if let Some(t) = text {
        reply = Some(Reply::text(t));
    }
    for call in o
        .get("tool_calls")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice)
    {
        let name = call
            .get("name")
            .and_then(Value::as_str)
            .ok_or("a tool call needs a `name`")?;
        let args = call.get("args").cloned().unwrap_or_else(|| json!({}));
        reply = Some(match reply {
            Some(r) => r.and_tool_call(name, args),
            None => Reply::tool_call(name, args),
        });
    }
    let mut reply = reply.unwrap_or_else(|| Reply::text(""));
    if let Some(u) = o.get("usage").and_then(usage_of) {
        reply = reply.with_usage(u);
    }
    match o.get("stop").and_then(Value::as_str) {
        None => {}
        Some("max_tokens") => reply = reply.with_stop(StopReason::MaxTokens),
        Some("refusal") => reply = reply.with_stop(StopReason::Refusal),
        Some(other) => return Err(format!("`{other}` is not a stop: max_tokens or refusal")),
    }
    Ok(reply)
}

fn entry_json(e: &Entry) -> Value {
    match e {
        Entry::User(t) => json!({"user": t}),
        Entry::Assistant(t) => json!({"assistant": t}),
        Entry::Activity(l) => json!({"activity": l}),
        Entry::Card { proposal, title } => json!({"card": proposal, "title": title}),
        Entry::Cost {
            input,
            output,
            cost,
            local,
        } => json!({"cost": {"input": input, "output": output, "usd": cost, "local": local}}),
        Entry::End(k) => json!({"end": end_json(k)}),
    }
}

fn end_json(k: &EndKind) -> Value {
    match k {
        EndKind::Done => json!("done"),
        EndKind::Stopped => json!("stopped"),
        EndKind::Limit(w) => json!({"limit": w}),
        EndKind::Auth => json!("auth"),
        EndKind::RateLimit(s) => json!({"rate_limit_s": s}),
        EndKind::Offline => json!("offline"),
        EndKind::Refusal => json!("refusal"),
        EndKind::MaxTokens => json!("max_tokens"),
        EndKind::Overloaded => json!("overloaded"),
        EndKind::Failed(w) => json!({"failed": w}),
    }
}

fn assist(server: &mut Server, args: &Args) -> Result<ToolOutput, String> {
    let steps: Vec<Value> = match args.0.get("script") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(a)) => a.clone(),
        Some(_) => return Err("argument `script` must be an array".into()),
    };
    let action = args.opt_str("action")?.map(str::to_owned);
    let proposal = args.opt_str("proposal")?.map(str::to_owned);
    let items: Option<Vec<String>> = match args.0.get("items") {
        None | Some(Value::Null) => None,
        Some(Value::Array(a)) => Some(
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect(),
        ),
        Some(_) => return Err("argument `items` must be an array".into()),
    };
    let message = args.opt_str("message")?.map(str::to_owned);
    let session = server.require_session()?;
    let shell = session.shell_mut();
    let mut script = FakeProvider::new();
    if steps.is_empty() {
        script = script.then(Reply::text("Understood."));
    }
    for step in &steps {
        script = script.then(reply_of(step)?);
    }
    let handle = script.handle();
    let maker: ProviderMaker = atomik_ai::testing::maker_of(script);
    shell.assistant_qa_inline();
    shell.assistant_qa_start(maker);
    if let Some(action) = action {
        let id = proposal.ok_or("`action` needs `proposal`")?;
        let result = {
            let core = shell.core_mut();
            match action.as_str() {
                "preview" => {
                    let chosen = items
                        .clone()
                        .unwrap_or_else(|| core.assist_checked_items(&id));
                    core.assist_preview(&id, Some(&chosen)).map(|_| ())
                }
                "accept" => {
                    let chosen = items
                        .clone()
                        .unwrap_or_else(|| core.assist_checked_items(&id));
                    core.assist_accept(&id, Some(&chosen)).map(|_| ())
                }
                "reject" => core.assist_reject(&id),
                "reopen" => core.assist_reopen(&id),
                "end_preview" => {
                    core.end_assist_preview();
                    Ok(())
                }
                other => {
                    return Err(format!(
                        "`{other}` is not an action: preview, accept, reject, reopen or end_preview"
                    ));
                }
            }
        };
        if let Err(e) = result {
            return Ok(ToolOutput::error(e.to_string()));
        }
    }
    if let Some(text) = message {
        shell.assistant_send(text);
        // The scripted model runs on this thread, a turn per step: a handful of steps. Only an
        // analysis or a measurement on its own worker thread is waited for.
        let mut steps = 0;
        let mut waits = 0;
        while shell.assistant_agent().busy() && steps < 2_000 && waits < 4_000 {
            shell.assistant_step();
            steps += 1;
            let core = shell.core();
            if core.assist_analyses_running() > 0 || core.assist_measuring() {
                waits += 1;
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        if shell.assistant_agent().busy() {
            return Ok(ToolOutput::error("the scripted request did not end"));
        }
    }
    shell.assistant_step();
    Ok(ToolOutput::json(&report(shell, &handle)))
}

fn report(shell: &mut Shell<SystemBackend>, handle: &atomik_ai::testing::FakeHandle) -> Value {
    let agent: &AssistAgent = shell.assistant_agent();
    let conversation: Vec<Value> = agent.chat().entries.iter().map(entry_json).collect();
    let core = shell.core();
    let cards: Vec<Value> = core
        .assist()
        .proposals()
        .iter()
        .map(|e| {
            let id = &e.proposal.id;
            let card = core.assist_card(id, &e.proposal.title);
            json!({
                "id": id,
                "title": e.proposal.title,
                "summary": e.proposal.summary,
                "status": format!("{:?}", e.status),
                "previewing": core.assist().previewing() == Some(id.as_str()),
                "destructive": e.proposal.destructive,
                "items": card.items.iter().map(|i| json!({
                    "id": i.id, "title": i.title, "destructive": i.destructive,
                    "checked": i.checked, "applied": i.applied,
                })).collect::<Vec<_>>(),
                "diff": e.diff,
                "measured": card.measured,
                "touches": {
                    "tracks": e.proposal.touches.tracks,
                    "devices": e.proposal.touches.devices,
                    "clips": e.proposal.touches.clips,
                },
                "rebased": e.note.is_some(),
                "blocked": card.blocked,
            })
        })
        .collect();
    json!({
        "conversation": conversation,
        "cards": cards,
        "unmet": handle.unmet(),
        "unused_turns": handle.remaining(),
        "undo_label": shell.undo_menu_label().map(|l| l.into_owned()),
    })
}
