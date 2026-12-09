//! The agent loop on the interface thread: [`AssistAgent`] starts a request, feeds the worker,
//! runs the tool calls the worker sends, and keeps the conversation.
//!
//! The worker (`worker.rs`) does the network. This side does everything that touches the song,
//! because the tools read it: once a frame, [`AssistAgent::poll`] runs the pending tool calls
//! inside a time budget ([`FRAME_BUDGET_US`]; a call that does not fit waits for the next frame,
//! and at least one call runs each frame so a request always moves) and hands the results back.
//! The interface never waits for the worker.
//!
//! Each request starts from a user action ([`AssistAgent::start`]): one at a time per project,
//! six a minute (the [`crate::assist::tools::RequestGate`] of the app core). Stop
//! ([`AssistAgent::stop`]) takes effect at once on this side: the line is written, the gate is
//! open again and anything the worker still says about the request is ignored.

use super::chat::{Chat, ChatStore, Entry};
use super::clock::AssistClock;
use super::ends::EndKind;
use super::prompt::{activity_label, system_prompt, tool_defs, user_turn};
use super::trim::strip_attachments;
use super::worker::{FromWorker, Job, ProviderMaker, ToWorker, Worker};
use crate::app_core::AppCore;
use crate::assist::audio::Attachment;
use crate::assist::summary::selection_line;
use crate::assist::tools::{AssistHost, Begun, PendingCall, ToolRegistry, ToolResult};
use crate::assist::{Detail, SummaryOptions};
use crate::assist::{EXPLAIN_TOOLS, InlineRequest};
use crate::sink::EngineSink;
use atomik_ai::{Effort, Part, PriceTable};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};

/// The time the tool calls of one frame may take, in microseconds.
pub const FRAME_BUDGET_US: u64 = 2_000;

/// What a request needs from the user's side.
pub struct StartRequest {
    /// What the user wrote.
    pub text: String,
    /// Makes the provider (on the worker).
    pub maker: ProviderMaker,
    /// The model (empty: the provider's own).
    pub model: String,
    /// How hard to think.
    pub effort: Effort,
    /// The prices, to show the cost.
    pub prices: PriceTable,
    /// Whether what the user has selected goes with the song summary (the chip is on).
    pub include_selection: bool,
    /// The bars the user's time range covers, when that chip is on (first and last bar).
    pub time_range: Option<(u32, u32)>,
    /// The time, as the proposals write it (`2026-12-05T10:00:00Z`).
    pub created: String,
    /// The language of the interface (`en` or `fr`): the language of the answer, and what the
    /// manual tools search in when the model does not say.
    pub language: String,
    /// The audio (or its spectrogram) the user switched on for this one request. It rides in this
    /// request's messages only and is never kept in the conversation.
    pub attachment: Option<Attachment>,
    /// The click that started it, when it came from the song and not from the pane: its words
    /// replace `text`, its lines join the context, and the request is read-only when it explains.
    pub inline: Option<InlineRequest>,
}

struct Call {
    id: String,
    name: String,
    args: String,
}

/// An analysis a worker is running for a call.
struct Waiting {
    call: Call,
    pending: PendingCall,
    /// The proposals there were when it began.
    before: usize,
}

struct Active {
    request: String,
    cancel: Arc<AtomicBool>,
    calls: VecDeque<Call>,
    /// The analyses that run on workers; each is polled once a frame.
    waiting: Vec<Waiting>,
    streaming: bool,
    /// The conversation as it was when the request began, user turn included.
    base: Vec<atomik_ai::Message>,
    input: u64,
    output: u64,
    cost: Option<f64>,
    unpriced: bool,
    any_usage: bool,
    local: bool,
}

/// The agent loop of one program run.
pub struct AssistAgent {
    registry: ToolRegistry,
    chat: Chat,
    store: ChatStore,
    project: Option<PathBuf>,
    keep_history: bool,
    worker: Option<Worker>,
    tx: Sender<FromWorker>,
    rx: Receiver<FromWorker>,
    active: Option<Active>,
    clock: AssistClock,
}

impl std::fmt::Debug for AssistAgent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AssistAgent")
            .field("busy", &self.active.is_some())
            .finish_non_exhaustive()
    }
}

impl AssistAgent {
    /// An agent with no conversation and no worker. `history` is the folder of the saved
    /// conversations (`None`: none are kept).
    pub fn new(history: Option<PathBuf>) -> Self {
        let (tx, rx) = channel();
        Self {
            registry: ToolRegistry::new(),
            chat: Chat::default(),
            store: ChatStore::new(history),
            project: None,
            keep_history: true,
            worker: None,
            tx,
            rx,
            active: None,
            clock: AssistClock::start(),
        }
    }

    /// Uses another clock (tests).
    pub fn set_clock(&mut self, clock: AssistClock) {
        self.clock = clock;
    }

    /// The clock the limits read.
    pub fn clock(&self) -> AssistClock {
        self.clock
    }

    /// The tools the model may call.
    pub fn registry(&self) -> &ToolRegistry {
        &self.registry
    }

    /// Whether the worker thread exists (it starts with the first request and ends with
    /// [`Self::shutdown`]).
    pub fn worker_running(&self) -> bool {
        self.worker.as_ref().is_some_and(Worker::alive)
    }

    /// Whether a request is running.
    pub fn busy(&self) -> bool {
        self.active.is_some()
    }

    /// The conversation.
    pub fn chat(&self) -> &Chat {
        &self.chat
    }

    /// Sets whether conversations are kept per project (the setting).
    pub fn set_keep_history(&mut self, keep: bool) {
        if self.keep_history && !keep {
            // Forget what is on disk for this project, then keep nothing.
            if let Some(p) = &self.project {
                let _ = self.store.save(p, &Chat::default());
            }
        }
        self.keep_history = keep;
    }

    /// The project changed (`None`: an untitled song). The conversation of the old one is saved
    /// and the new one's is read; a request that was running is stopped.
    pub fn set_project<S: EngineSink>(&mut self, core: &mut AppCore<S>, project: Option<PathBuf>) {
        if self.project == project {
            return;
        }
        self.stop(core);
        self.save();
        let moved_from_untitled = self.project.is_none() && project.is_some();
        self.project = project;
        // An untitled song that was just saved keeps its conversation under its new name.
        if moved_from_untitled && !self.chat.is_empty() {
            self.save();
            return;
        }
        self.chat = match (&self.project, self.keep_history) {
            (Some(p), true) => self.store.load(p).unwrap_or_default(),
            _ => Chat::default(),
        };
        self.chat.touch();
    }

    fn save(&self) {
        if !self.keep_history {
            return;
        }
        if let Some(p) = &self.project
            && let Err(e) = self.store.save(p, &self.chat)
        {
            log::warn!("the assistant's conversation could not be saved: {e}");
        }
    }

    /// Writes what an MCP client did ([`crate::live_mcp`]) in the conversation: a quiet line, and
    /// the cards of the proposals it drafted (id and title). The model of the pane never sees it.
    pub fn note_external(&mut self, activity: Option<&str>, cards: &[(String, String)]) {
        if let Some(label) = activity {
            self.chat.push_activity(label);
        }
        for (proposal, title) in cards {
            self.chat.push(Entry::Card {
                proposal: proposal.clone(),
                title: title.clone(),
            });
        }
        self.save();
    }

    /// Adds a question and an answer the program wrote itself to the conversation (the manual's
    /// hits while no provider is set up). Nothing is sent anywhere and the model never sees it.
    pub fn push_local(&mut self, question: String, answer: String) {
        self.chat.push(Entry::User(question));
        self.chat.push(Entry::Assistant(answer));
        self.save();
    }

    /// Clears the conversation (and its saved copy).
    pub fn clear_history<S: EngineSink>(&mut self, core: &mut AppCore<S>) {
        self.stop(core);
        self.chat.clear();
        if let Some(p) = &self.project {
            let _ = self.store.save(p, &Chat::default());
        }
    }

    fn ensure_worker(&mut self) -> bool {
        if self.worker_running() {
            return true;
        }
        self.worker = Some(Worker::spawn(self.tx.clone()));
        self.worker_running()
    }

    /// Starts a request and returns its id (`r3`).
    ///
    /// # Errors
    /// A sentence for the user: a request is running, six began in the last minute, or the
    /// worker could not start.
    pub fn start<S: EngineSink>(
        &mut self,
        core: &mut AppCore<S>,
        req: StartRequest,
    ) -> Result<String, String> {
        if self.active.is_some() {
            return Err("A request is already running".to_owned());
        }
        let text = match &req.inline {
            Some(i) => i.text.clone(),
            None => req.text.trim().to_owned(),
        };
        if text.is_empty() {
            return Err("There is nothing to send".to_owned());
        }
        if !self.ensure_worker() {
            return Err("The assistant could not start".to_owned());
        }
        let now = self.clock.now_ms();
        let request = core.assist_begin_request(&req.created, now)?;
        if let Some(inline) = &req.inline {
            core.assist_inline_begin(&request, inline);
        }
        let opts = SummaryOptions {
            anonymise: core.assist_anonymise(),
            detail: Detail::Compact,
            tracks: None,
        };
        let summary = AssistHost::summary(core, &opts);
        let revision = AssistHost::base(core).1;
        let mut context: Vec<String> = Vec::new();
        core.set_assist_language(&req.language);
        context.push(format!(
            "INTERFACE LANGUAGE {}",
            if req.language == "fr" { "fr" } else { "en" }
        ));
        if req.include_selection {
            context.push(selection_line(
                AssistHost::aliases(core),
                &AssistHost::selection(core),
            ));
        }
        if let Some(inline) = &req.inline {
            context.extend(inline.context.iter().cloned());
        }
        if let Some((a, b)) = req.time_range {
            context.push(format!("TIME RANGE bars {a}-{b}"));
        }
        let selection = (!context.is_empty()).then(|| context.join("\n"));
        let mut messages = self.chat.messages.clone();
        let mut turn = user_turn(&summary, revision, selection.as_deref(), &text);
        let mut kinds = vec![format!("song summary rev {revision}")];
        if let Some(a) = &req.attachment {
            turn.parts.push(Part::Text(a.description()));
            turn.parts.push(a.part());
            kinds.push(a.log_kind());
        }
        messages.push(turn);
        let limits = core.assist_limits().clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let job = Job {
            request: request.clone(),
            maker: req.maker,
            system: system_prompt(),
            tools: {
                let mut defs = tool_defs(&self.registry);
                if req
                    .inline
                    .as_ref()
                    .is_some_and(InlineRequest::explains_only)
                {
                    defs.retain(|d| EXPLAIN_TOOLS.contains(&d.name.as_str()));
                }
                defs
            },
            model: req.model,
            effort: req.effort,
            messages: messages.clone(),
            content_kinds: {
                kinds.push(format!("messages: {}", messages.len()));
                kinds
            },
            prices: req.prices,
            cancel: Arc::clone(&cancel),
            tool_calls: limits.tool_calls,
            wall_ms: limits.wall_ms,
            clock: self.clock,
        };
        self.chat.push(Entry::User(text));
        // What is kept never holds the audio: it went with this request only.
        let mut kept = messages.clone();
        strip_attachments(&mut kept);
        self.chat.messages = kept.clone();
        let sent = self
            .worker
            .as_ref()
            .is_some_and(|w| w.send(ToWorker::Start(Box::new(job))));
        if !sent {
            core.assist_end_request();
            self.chat.push(Entry::End(EndKind::Failed(
                "the assistant could not start".to_owned(),
            )));
            return Err("The assistant could not start".to_owned());
        }
        self.active = Some(Active {
            request: request.clone(),
            cancel,
            calls: VecDeque::new(),
            waiting: Vec::new(),
            streaming: false,
            base: kept,
            input: 0,
            output: 0,
            cost: Some(0.0),
            unpriced: false,
            any_usage: false,
            local: false,
        });
        Ok(request)
    }

    /// Stops the running request at once. The words already written stay in the conversation;
    /// what the model had not finished is not kept.
    pub fn stop<S: EngineSink>(&mut self, core: &mut AppCore<S>) {
        let Some(active) = self.active.take() else {
            return;
        };
        active.cancel.store(true, Ordering::Relaxed);
        self.chat.messages = active.base;
        self.chat.push(Entry::End(EndKind::Stopped));
        core.assist_end_request();
        self.save();
    }

    /// Ends the worker (the assistant was turned off): a running request is stopped.
    pub fn shutdown<S: EngineSink>(&mut self, core: &mut AppCore<S>) {
        self.stop(core);
        if let Some(mut w) = self.worker.take() {
            w.shutdown();
        }
        while self.rx.try_recv().is_ok() {}
    }

    /// Once a frame: takes what the worker said and runs the pending tool calls inside the frame
    /// budget. Returns whether anything the pane shows changed.
    pub fn poll<S: EngineSink>(&mut self, core: &mut AppCore<S>) -> bool {
        self.poll_with_budget(core, FRAME_BUDGET_US)
    }

    /// [`Self::poll`] with another budget in microseconds (a test uses 0: one call a frame).
    pub fn poll_with_budget<S: EngineSink>(
        &mut self,
        core: &mut AppCore<S>,
        budget_us: u64,
    ) -> bool {
        let mut changed = false;
        while let Ok(event) = self.rx.try_recv() {
            changed |= self.on_event(core, event);
        }
        changed |= self.run_calls(core, budget_us);
        changed
    }

    fn on_event<S: EngineSink>(&mut self, core: &mut AppCore<S>, event: FromWorker) -> bool {
        let Some(active) = self.active.as_mut() else {
            return false;
        };
        match event {
            FromWorker::Text { request, text } if request == active.request => {
                self.chat.push_text(&text, active.streaming);
                active.streaming = true;
                true
            }
            FromWorker::ToolCall {
                request,
                id,
                name,
                args,
            } if request == active.request => {
                active.streaming = false;
                active.calls.push_back(Call { id, name, args });
                false
            }
            FromWorker::Turn {
                request,
                usage,
                cost,
                local,
                ..
            } if request == active.request => {
                active.local = local;
                if let Some(u) = usage {
                    active.any_usage = true;
                    active.input += u.input_tokens + u.cache_read_tokens + u.cache_write_tokens;
                    active.output += u.output_tokens;
                }
                match (active.cost, cost) {
                    (Some(sum), Some(c)) => active.cost = Some(sum + c),
                    _ => active.unpriced = true,
                }
                false
            }
            FromWorker::Finished {
                request,
                end,
                messages,
            } if request == active.request => {
                let done = self.active.take();
                if let Some(a) = done {
                    self.finish(core, a, end, messages);
                }
                true
            }
            // Something about a request that was stopped.
            _ => false,
        }
    }

    fn finish<S: EngineSink>(
        &mut self,
        core: &mut AppCore<S>,
        a: Active,
        end: EndKind,
        messages: Vec<atomik_ai::Message>,
    ) {
        let mut messages = messages;
        strip_attachments(&mut messages);
        self.chat.messages = messages;
        if a.any_usage {
            self.chat.push(Entry::Cost {
                input: a.input,
                output: a.output,
                cost: if a.unpriced { None } else { a.cost },
                local: a.local,
            });
        }
        if end.shows() {
            self.chat.push(Entry::End(end));
        }
        core.assist_end_request();
        self.save();
    }

    fn run_calls<S: EngineSink>(&mut self, core: &mut AppCore<S>, budget_us: u64) -> bool {
        let started = self.clock.now_us();
        let mut changed = self.poll_analyses(core);
        while let Some(active) = self.active.as_mut() {
            let Some(call) = active.calls.pop_front() else {
                break;
            };
            let request = active.request.clone();
            let before = core.assist().proposals().len();
            let begun =
                core.assist_tool_begin(&self.registry, &call.name, &call.args, self.clock.now_ms());
            match begun {
                Begun::Done(result) => self.deliver(core, &request, &call, before, result),
                Begun::Pending(pending) => {
                    // A worker runs it: the answer is collected in a later frame.
                    if let Some(active) = self.active.as_mut() {
                        active.waiting.push(Waiting {
                            call,
                            pending,
                            before,
                        });
                    }
                }
            }
            changed = true;
            if self.clock.now_us().saturating_sub(started) >= budget_us {
                break;
            }
        }
        changed
    }

    /// Collects the answers of the analyses that finished (the interface thread only formats
    /// them) and hands them to the worker.
    fn poll_analyses<S: EngineSink>(&mut self, core: &mut AppCore<S>) -> bool {
        let Some(active) = self.active.as_mut() else {
            return false;
        };
        let request = active.request.clone();
        let mut finished = Vec::new();
        let mut index = 0;
        while index < active.waiting.len() {
            match core.assist_tool_poll(&self.registry, &active.waiting[index].pending) {
                Some(result) => finished.push((active.waiting.remove(index), result)),
                None => index += 1,
            }
        }
        let changed = !finished.is_empty();
        for (w, result) in finished {
            self.deliver(core, &request, &w.call, w.before, result);
        }
        changed
    }

    /// Writes what a call did in the conversation and gives its result to the worker.
    fn deliver<S: EngineSink>(
        &mut self,
        core: &mut AppCore<S>,
        request: &str,
        call: &Call,
        before: usize,
        result: ToolResult,
    ) {
        if result.is_error {
            if matches!(call.name.as_str(), "propose" | "revise_proposal") {
                self.chat.push_activity("A proposal needs a fix");
            }
        } else {
            self.chat.push_activity(activity_label(&call.name));
        }
        let proposals = core.assist().proposals();
        for entry in proposals.iter().skip(before) {
            self.chat.push(Entry::Card {
                proposal: entry.proposal.id.clone(),
                title: entry.proposal.title.clone(),
            });
        }
        if let Some(w) = &self.worker {
            let _ = w.send(ToWorker::ToolResult {
                request: request.to_owned(),
                id: call.id.clone(),
                content: result.content,
                is_error: result.is_error,
            });
        }
    }
}

impl Drop for AssistAgent {
    fn drop(&mut self) {
        if let Some(a) = &self.active {
            a.cancel.store(true, Ordering::Relaxed);
        }
    }
}
