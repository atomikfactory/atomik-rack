//! The `atomik-assist` worker: the network and the conversation.
//!
//! One thread, started with the first request of a run and ended when the assistant is turned
//! off. It owns nothing of the song. A request arrives as a [`Job`]; the worker asks the provider
//! for a turn, streams the text back, and for each tool call sends a [`FromWorker::ToolCall`] to
//! the interface thread and waits for the answer ([`ToWorker::ToolResult`]): the tools run there,
//! once a frame, under a time budget. The interface never blocks on this thread.
//!
//! The loop ends on a final answer, a limit, Stop (the `cancel` flag, checked between chunks and
//! while waiting for a tool), or an error.

use super::clock::AssistClock;
use super::ends::EndKind;
use super::trim::trim_history;
use atomik_ai::{
    ChatProvider, ChatRequest, Effort, Flow, Message, Part, PriceTable, ProviderError, StopReason,
    StreamEvent, ToolDef, Usage,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

/// Builds the provider on the worker (reads the key there, never on the interface thread).
pub type ProviderMaker = Arc<dyn Fn() -> Result<Box<dyn ChatProvider>, String> + Send + Sync>;

/// How long the worker waits for a tool result before it looks at the cancel flag again.
const WAIT: Duration = Duration::from_millis(25);
/// Calls past the limit the loop tolerates (the model is told to stop at the limit; a model that
/// goes on anyway is ended).
const GRACE_CALLS: u32 = 3;

/// One request for the worker.
pub struct Job {
    /// `r7`.
    pub request: String,
    /// Makes the provider.
    pub maker: ProviderMaker,
    /// The fixed system prompt.
    pub system: String,
    /// The tools on offer.
    pub tools: Vec<ToolDef>,
    /// The model (empty: the provider's own).
    pub model: String,
    /// How hard to think.
    pub effort: Effort,
    /// The conversation, ending with the user's turn.
    pub messages: Vec<Message>,
    /// What the request carries, for the send log.
    pub content_kinds: Vec<String>,
    /// The prices, to show the cost of each turn.
    pub prices: PriceTable,
    /// Set to stop the request.
    pub cancel: Arc<AtomicBool>,
    /// The request's tool-call limit and wall-time limit.
    pub tool_calls: u32,
    /// Wall time in milliseconds.
    pub wall_ms: u64,
    /// The clock the wall time is read on.
    pub clock: AssistClock,
}

/// What the interface thread tells the worker.
pub enum ToWorker {
    /// Begin a request.
    Start(Box<Job>),
    /// The answer to a tool call.
    ToolResult {
        /// The request.
        request: String,
        /// The call.
        id: String,
        /// The text.
        content: String,
        /// Whether the call failed.
        is_error: bool,
    },
    /// Leave.
    Shutdown,
}

/// What the worker tells the interface thread.
#[derive(Debug)]
pub enum FromWorker {
    /// More text of the answer.
    Text {
        /// The request.
        request: String,
        /// The words.
        text: String,
    },
    /// The model calls a tool.
    ToolCall {
        /// The request.
        request: String,
        /// The call's id.
        id: String,
        /// The tool.
        name: String,
        /// The arguments as text (valid JSON, or what the model wrote).
        args: String,
    },
    /// A turn finished: its tokens and cost.
    Turn {
        /// The request.
        request: String,
        /// The tokens, when the provider said.
        usage: Option<Usage>,
        /// The cost of the turn, when the model has a price.
        cost: Option<f64>,
        /// The provider is this computer.
        local: bool,
    },
    /// The request ended.
    Finished {
        /// The request.
        request: String,
        /// How.
        end: EndKind,
        /// The conversation as it stands (consistent: no tool call without its result).
        messages: Vec<Message>,
    },
}

/// The handle of the running worker.
pub struct Worker {
    tx: Sender<ToWorker>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl Worker {
    /// Starts the thread; its messages arrive on `out`.
    pub fn spawn(out: Sender<FromWorker>) -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        let handle = std::thread::Builder::new()
            .name("atomik-assist".into())
            .spawn(move || serve(&rx, &out))
            .ok();
        Self { tx, handle }
    }

    /// Whether the thread is alive.
    pub fn alive(&self) -> bool {
        self.handle.as_ref().is_some_and(|h| !h.is_finished())
    }

    /// Sends a message; false when the thread is gone.
    pub fn send(&self, m: ToWorker) -> bool {
        self.tx.send(m).is_ok()
    }

    /// Asks the thread to leave and waits for it (it never waits long: a request in flight is
    /// cancelled by its flag first).
    pub fn shutdown(&mut self) {
        let _ = self.tx.send(ToWorker::Shutdown);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        if self.handle.is_some() {
            self.shutdown();
        }
    }
}

fn serve(rx: &Receiver<ToWorker>, out: &Sender<FromWorker>) {
    let mut queued: Option<Box<Job>> = None;
    loop {
        let job = match queued.take() {
            Some(j) => j,
            None => match rx.recv() {
                Ok(ToWorker::Start(j)) => j,
                Ok(ToWorker::ToolResult { .. }) => continue,
                Ok(ToWorker::Shutdown) | Err(_) => return,
            },
        };
        match run_job(&job, rx, out, &mut queued) {
            Flow::Continue => {}
            Flow::Stop => return,
        }
    }
}

/// What a wait for tool results found.
enum Wait {
    Got(Vec<(String, String, bool)>),
    Stopped,
    Leave,
}

fn wait_for_results(
    job: &Job,
    ids: &[String],
    rx: &Receiver<ToWorker>,
    queued: &mut Option<Box<Job>>,
) -> Wait {
    let mut got: Vec<(String, String, bool)> = Vec::new();
    while got.len() < ids.len() {
        if job.cancel.load(Ordering::Relaxed) {
            return Wait::Stopped;
        }
        match rx.recv_timeout(WAIT) {
            Ok(ToWorker::ToolResult {
                request,
                id,
                content,
                is_error,
            }) => {
                if request == job.request && ids.contains(&id) && !got.iter().any(|g| g.0 == id) {
                    got.push((id, content, is_error));
                }
            }
            Ok(ToWorker::Start(next)) => {
                // A new request waits for this one to end (it was stopped).
                *queued = Some(next);
            }
            Ok(ToWorker::Shutdown) | Err(RecvTimeoutError::Disconnected) => return Wait::Leave,
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
    // In the order of the calls.
    got.sort_by_key(|g| ids.iter().position(|i| *i == g.0));
    Wait::Got(got)
}

/// Runs one request. Returns [`Flow::Stop`] when the worker should leave.
fn run_job(
    job: &Job,
    rx: &Receiver<ToWorker>,
    out: &Sender<FromWorker>,
    queued: &mut Option<Box<Job>>,
) -> Flow {
    let finish = |end: EndKind, messages: Vec<Message>| {
        let _ = out.send(FromWorker::Finished {
            request: job.request.clone(),
            end,
            messages,
        });
    };
    let mut messages = job.messages.clone();
    let mut provider = match (job.maker)() {
        Ok(p) => p,
        Err(e) => {
            finish(EndKind::Failed(e), messages);
            return Flow::Continue;
        }
    };
    let caps = provider.capabilities();
    let info = provider.info().clone();
    let started = job.clock.now_ms();
    let mut calls_made: u32 = 0;
    // The conversation up to its last consistent point (a call has its result).
    let mut consistent = messages.len();
    loop {
        if job.cancel.load(Ordering::Relaxed) {
            messages.truncate(consistent);
            finish(EndKind::Stopped, messages);
            return Flow::Continue;
        }
        if job.wall_ms != u64::MAX
            && job.clock.now_ms().saturating_sub(started) > job.wall_ms.saturating_add(10_000)
        {
            messages.truncate(consistent);
            finish(
                EndKind::Limit(format!("{} seconds", job.wall_ms / 1_000)),
                messages,
            );
            return Flow::Continue;
        }
        let mut req = ChatRequest::new(job.model.clone());
        req.system.clone_from(&job.system);
        req.messages = trim_history(&messages);
        if caps.tools {
            req.tools.clone_from(&job.tools);
        }
        req.effort = job.effort;
        req.content_kinds.clone_from(&job.content_kinds);
        req.cancel = Some(Arc::clone(&job.cancel));
        let result = provider.send(&req, &mut |event| {
            if let StreamEvent::TextDelta(text) = event {
                let _ = out.send(FromWorker::Text {
                    request: job.request.clone(),
                    text,
                });
            }
            if job.cancel.load(Ordering::Relaxed) {
                Flow::Stop
            } else {
                Flow::Continue
            }
        });
        let turn = match result {
            Ok(t) => t,
            Err(ProviderError::Cancelled) => {
                messages.truncate(consistent);
                finish(EndKind::Stopped, messages);
                return Flow::Continue;
            }
            Err(e) => {
                messages.truncate(consistent);
                finish(EndKind::from_error(&e), messages);
                return Flow::Continue;
            }
        };
        let cost = turn.usage.as_ref().and_then(|u| {
            job.prices
                .cost(&info.model_or(&job.model), u, info.is_local)
        });
        let _ = out.send(FromWorker::Turn {
            request: job.request.clone(),
            usage: turn.usage,
            cost,
            local: info.is_local,
        });
        let wanted: Vec<(String, String, String)> = turn
            .message
            .parts
            .iter()
            .filter_map(|p| match p {
                Part::ToolCall { id, name, args } => Some((
                    id.clone(),
                    name.clone(),
                    match args {
                        serde_json::Value::String(raw) => raw.clone(),
                        other => other.to_string(),
                    },
                )),
                _ => None,
            })
            .collect();
        messages.push(turn.message);
        match turn.stop {
            StopReason::MaxTokens => {
                if wanted.is_empty() {
                    finish(EndKind::MaxTokens, messages);
                } else {
                    messages.truncate(consistent);
                    finish(EndKind::MaxTokens, messages);
                }
                return Flow::Continue;
            }
            StopReason::Refusal => {
                finish(EndKind::Refusal, messages);
                return Flow::Continue;
            }
            _ => {}
        }
        if wanted.is_empty() {
            finish(EndKind::Done, messages);
            return Flow::Continue;
        }
        calls_made += u32::try_from(wanted.len()).unwrap_or(u32::MAX);
        if calls_made > job.tool_calls.saturating_add(GRACE_CALLS) {
            messages.pop();
            finish(
                EndKind::Limit(format!("{} tool calls", job.tool_calls)),
                messages,
            );
            return Flow::Continue;
        }
        let ids: Vec<String> = wanted.iter().map(|w| w.0.clone()).collect();
        for (id, name, args) in wanted {
            let _ = out.send(FromWorker::ToolCall {
                request: job.request.clone(),
                id,
                name,
                args,
            });
        }
        match wait_for_results(job, &ids, rx, queued) {
            Wait::Got(results) => {
                messages.push(Message::tool_results(results));
                consistent = messages.len();
            }
            Wait::Stopped => {
                messages.truncate(consistent);
                finish(EndKind::Stopped, messages);
                return Flow::Continue;
            }
            Wait::Leave => return Flow::Stop,
        }
    }
}

trait ModelOr {
    fn model_or(&self, fallback: &str) -> String;
}

impl ModelOr for atomik_ai::ProviderInfo {
    fn model_or(&self, fallback: &str) -> String {
        if fallback.is_empty() {
            self.model.clone()
        } else {
            fallback.to_owned()
        }
    }
}
