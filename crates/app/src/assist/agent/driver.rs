//! The conversation policy of one request: [`TurnDriver`] runs it a **turn** at a time.
//!
//! A turn is one round trip to the model: the history goes out and the model answers with text,
//! tool calls, or both. The driver owns the provider, the history and the budget of one request;
//! it knows nothing of threads. It is stepped, and each step runs one turn and says what it needs
//! next: the results of the tool calls the model made ([`Step::NeedResults`]) or nothing, because
//! the request ended ([`Step::Ended`], with [`FromWorker::Finished`] already emitted).
//!
//! The driver alone decides how a request ends ([`EndKind`]) and what history is kept: the
//! conversation up to the last complete point, the last place where every tool call has its
//! result, so a stopped or failed request never leaves a call without its answer. Two adapters
//! run it ([`super::runner`]): the `atomik-assist` thread (the application) and the interface
//! thread itself (tests and the QA server, where a step happens on the spot).

use super::ends::EndKind;
use super::trim::trim_history;
use super::worker::{FromWorker, Job};
use atomik_ai::{
    ChatProvider, ChatRequest, ChatTurn, Flow, Message, Part, ProviderError, StopReason,
    StreamEvent,
};
use std::sync::Arc;
use std::sync::atomic::Ordering;

/// What the driver needs after a step.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Step {
    /// The model called these tools (the ids, in the order of the calls; each was emitted as a
    /// [`FromWorker::ToolCall`]): give their results to [`TurnDriver::tool_results`].
    NeedResults(Vec<String>),
    /// The request ended and [`FromWorker::Finished`] was emitted: there is nothing more to do.
    Ended,
}

/// One request, a turn at a time.
pub(crate) struct TurnDriver {
    job: Job,
    /// The conversation: the user's turn first, then what each turn added.
    messages: Vec<Message>,
    /// Made on the first step (it reads the key there).
    provider: Option<Box<dyn ChatProvider>>,
    /// The time of the first turn, for the wall-time limit.
    started: u64,
    /// The tool calls the model made so far.
    calls_made: u32,
    /// How much of `messages` is the last complete point (a call has its result).
    complete: usize,
    /// The calls of the last turn that have no result yet.
    awaiting: Vec<String>,
    ended: bool,
}

impl TurnDriver {
    /// A driver for `job`; nothing runs until the first [`Self::step`].
    pub(crate) fn new(mut job: Job) -> Self {
        let messages = std::mem::take(&mut job.messages);
        let complete = messages.len();
        Self {
            job,
            messages,
            provider: None,
            started: 0,
            calls_made: 0,
            complete,
            awaiting: Vec::new(),
            ended: false,
        }
    }

    /// The request's id (`r7`).
    pub(crate) fn request(&self) -> &str {
        &self.job.request
    }

    /// Whether Stop was pressed.
    pub(crate) fn cancelled(&self) -> bool {
        self.job.cancel.load(Ordering::Relaxed)
    }

    /// Runs one turn and says what is needed next. The text of the answer, the tokens and cost of
    /// the turn and each tool call go to `emit` as they come. Called again while the calls of the
    /// last turn have no results, it only repeats what is awaited.
    pub(crate) fn step(&mut self, emit: &mut dyn FnMut(FromWorker)) -> Step {
        if self.ended {
            return Step::Ended;
        }
        if !self.awaiting.is_empty() {
            return Step::NeedResults(self.awaiting.clone());
        }
        if self.provider.is_none() {
            match (self.job.maker)() {
                Ok(p) => {
                    self.provider = Some(p);
                    self.started = self.job.clock.now_ms();
                }
                Err(e) => return self.finish(emit, EndKind::Failed(e)),
            }
        }
        if self.cancelled() {
            return self.finish_at_complete(emit, EndKind::Stopped);
        }
        let elapsed = self.job.clock.now_ms().saturating_sub(self.started);
        if let Some(limit) = self.job.budget.time_overrun(elapsed) {
            return self.finish_at_complete(emit, EndKind::Limit(limit));
        }
        let turn = match self.send(emit) {
            Ok(t) => t,
            Err(ProviderError::Cancelled) => {
                return self.finish_at_complete(emit, EndKind::Stopped);
            }
            Err(e) => return self.finish_at_complete(emit, EndKind::from_error(&e)),
        };
        let Some(provider) = self.provider.as_ref() else {
            return self.finish(emit, EndKind::Failed("the provider is gone".to_owned()));
        };
        let info = provider.info();
        let model = if self.job.model.is_empty() {
            info.model.clone()
        } else {
            self.job.model.clone()
        };
        let cost = turn
            .usage
            .as_ref()
            .and_then(|u| self.job.prices.cost(&model, u, info.is_local));
        emit(FromWorker::Turn {
            request: self.job.request.clone(),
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
        self.messages.push(turn.message);
        match turn.stop {
            StopReason::MaxTokens => {
                // Calls cut short have no arguments worth running: back to the complete point.
                if wanted.is_empty() {
                    return self.finish(emit, EndKind::MaxTokens);
                }
                return self.finish_at_complete(emit, EndKind::MaxTokens);
            }
            StopReason::Refusal => return self.finish(emit, EndKind::Refusal),
            _ => {}
        }
        if wanted.is_empty() {
            return self.finish(emit, EndKind::Done);
        }
        self.calls_made = self
            .calls_made
            .saturating_add(u32::try_from(wanted.len()).unwrap_or(u32::MAX));
        if let Some(limit) = self.job.budget.calls_overrun(self.calls_made) {
            // The turn that asked for too many calls goes, its calls unanswered.
            self.messages.pop();
            return self.finish(emit, EndKind::Limit(limit));
        }
        self.awaiting = wanted.iter().map(|w| w.0.clone()).collect();
        for (id, name, args) in wanted {
            emit(FromWorker::ToolCall {
                request: self.job.request.clone(),
                id,
                name,
                args,
            });
        }
        Step::NeedResults(self.awaiting.clone())
    }

    /// Gives the results of the awaited calls (`id`, text, whether it failed), in any order: they
    /// go into the history in the order of the calls, and the next [`Self::step`] is the next
    /// turn.
    pub(crate) fn tool_results(&mut self, mut results: Vec<(String, String, bool)>) {
        let awaited = std::mem::take(&mut self.awaiting);
        results.sort_by_key(|r| awaited.iter().position(|i| *i == r.0));
        self.messages.push(Message::tool_results(results));
        self.complete = self.messages.len();
    }

    /// Ends the request as Stopped (Stop was pressed while its calls were awaited): the history
    /// goes back to the last complete point. Nothing happens when it already ended.
    pub(crate) fn stop(&mut self, emit: &mut dyn FnMut(FromWorker)) {
        if !self.ended {
            self.finish_at_complete(emit, EndKind::Stopped);
        }
    }

    /// Sends the history to the model, one turn.
    fn send(&mut self, emit: &mut dyn FnMut(FromWorker)) -> Result<ChatTurn, ProviderError> {
        let job = &self.job;
        let Some(provider) = self.provider.as_mut() else {
            return Err(ProviderError::Cancelled);
        };
        let mut req = ChatRequest::new(job.model.clone());
        req.system.clone_from(&job.system);
        req.messages = trim_history(&self.messages);
        if provider.capabilities().tools {
            req.tools.clone_from(&job.tools);
        }
        req.effort = job.effort;
        req.content_kinds.clone_from(&job.content_kinds);
        req.cancel = Some(Arc::clone(&job.cancel));
        provider.send(&req, &mut |event| {
            if let StreamEvent::TextDelta(text) = event {
                emit(FromWorker::Text {
                    request: job.request.clone(),
                    text,
                });
            }
            if job.cancel.load(Ordering::Relaxed) {
                Flow::Stop
            } else {
                Flow::Continue
            }
        })
    }

    /// Ends the request with the history as it stands.
    fn finish(&mut self, emit: &mut dyn FnMut(FromWorker), end: EndKind) -> Step {
        self.ended = true;
        self.awaiting.clear();
        emit(FromWorker::Finished {
            request: self.job.request.clone(),
            end,
            messages: std::mem::take(&mut self.messages),
        });
        Step::Ended
    }

    /// Ends the request with the history back at the last complete point.
    fn finish_at_complete(&mut self, emit: &mut dyn FnMut(FromWorker), end: EndKind) -> Step {
        self.messages.truncate(self.complete);
        self.finish(emit, end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assist::agent::AssistClock;
    use crate::assist::tools::{RequestBudget, RequestLimits};
    use atomik_ai::testing::{FakeProvider, Reply, maker_of};
    use atomik_ai::{Effort, PriceTable};
    use serde_json::json;
    use std::sync::atomic::AtomicBool;

    /// A job for `provider` with the user's turn "hello" and the default budget.
    fn job_with(maker: super::super::worker::ProviderMaker, limits: &RequestLimits) -> Job {
        Job {
            request: "r1".into(),
            maker,
            system: "system".into(),
            tools: Vec::new(),
            model: "fake-model".into(),
            effort: Effort::Medium,
            messages: vec![Message::user_text("hello")],
            content_kinds: Vec::new(),
            prices: PriceTable::builtin(),
            cancel: Arc::new(AtomicBool::new(false)),
            budget: RequestBudget::new(limits, false),
            clock: AssistClock::fixed(0),
        }
    }

    fn driver(provider: FakeProvider) -> TurnDriver {
        TurnDriver::new(job_with(maker_of(provider), &RequestLimits::default()))
    }

    /// What the driver said, to look at.
    #[derive(Default)]
    struct Said(Vec<FromWorker>);

    impl Said {
        fn step(&mut self, d: &mut TurnDriver) -> Step {
            d.step(&mut |m| self.0.push(m))
        }

        fn texts(&self) -> String {
            self.0
                .iter()
                .filter_map(|m| match m {
                    FromWorker::Text { text, .. } => Some(text.as_str()),
                    _ => None,
                })
                .collect()
        }

        fn calls(&self) -> usize {
            self.0
                .iter()
                .filter(|m| matches!(m, FromWorker::ToolCall { .. }))
                .count()
        }

        fn turns(&self) -> usize {
            self.0
                .iter()
                .filter(|m| matches!(m, FromWorker::Turn { .. }))
                .count()
        }

        /// How the request ended and the history it kept.
        fn finished(&self) -> (&EndKind, &[Message]) {
            match self.0.last() {
                Some(FromWorker::Finished { end, messages, .. }) => (end, messages),
                other => panic!("the request has not finished: {other:?}"),
            }
        }
    }

    fn result_of(id: &str) -> Vec<(String, String, bool)> {
        vec![(id.to_owned(), "ok".to_owned(), false)]
    }

    fn first_call(said: &Said) -> String {
        said.0
            .iter()
            .find_map(|m| match m {
                FromWorker::ToolCall { id, .. } => Some(id.clone()),
                _ => None,
            })
            .expect("a tool call was emitted")
    }

    #[test]
    fn a_turn_with_an_answer_ends_the_request() {
        let mut said = Said::default();
        let mut d = driver(FakeProvider::new().then(Reply::text("a bass line")));
        assert_eq!(said.step(&mut d), Step::Ended);
        assert_eq!(said.texts(), "a bass line");
        assert_eq!(said.turns(), 1);
        let (end, messages) = said.finished();
        assert_eq!(*end, EndKind::Done);
        assert_eq!(messages.len(), 2);
        // Stepping an ended request does nothing more.
        let before = said.0.len();
        assert_eq!(said.step(&mut d), Step::Ended);
        assert_eq!(said.0.len(), before);
    }

    #[test]
    fn a_tool_call_waits_for_its_result_and_the_next_turn_goes_on() {
        let mut said = Said::default();
        let provider = FakeProvider::new()
            .then(Reply::tool_call("song_summary", json!({})))
            .then(Reply::text("done"));
        let handle = provider.handle();
        let mut d = driver(provider);
        let Step::NeedResults(ids) = said.step(&mut d) else {
            panic!("the model called a tool");
        };
        assert_eq!(ids, [first_call(&said)]);
        assert_eq!(said.calls(), 1);
        // Asked again before the results come, it only repeats what it awaits.
        assert_eq!(said.step(&mut d), Step::NeedResults(ids.clone()));
        assert_eq!(said.calls(), 1);
        d.tool_results(result_of(&ids[0]));
        assert_eq!(said.step(&mut d), Step::Ended);
        let (end, messages) = said.finished();
        assert_eq!(*end, EndKind::Done);
        // The user's turn, the call, its result, the answer.
        assert_eq!(messages.len(), 4);
        // The second turn saw the result.
        let seen = handle.requests();
        assert_eq!(seen.len(), 2);
        assert!(matches!(
            &seen[1].messages.last().map(|m| &m.parts[0]),
            Some(Part::ToolResult { .. })
        ));
    }

    #[test]
    fn results_go_into_the_history_in_the_order_of_the_calls() {
        let mut said = Said::default();
        let provider = FakeProvider::new()
            .then(Reply::tool_call("a", json!({})).and_tool_call("b", json!({})))
            .then(Reply::text("done"));
        let mut d = driver(provider);
        let Step::NeedResults(ids) = said.step(&mut d) else {
            panic!("two calls");
        };
        let mut late_first = result_of(&ids[1]);
        late_first.extend(result_of(&ids[0]));
        d.tool_results(late_first);
        said.step(&mut d);
        let (_, messages) = said.finished();
        let order: Vec<&str> = messages[2]
            .parts
            .iter()
            .filter_map(|p| match p {
                Part::ToolResult { id, .. } => Some(id.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(order, [ids[0].as_str(), ids[1].as_str()]);
    }

    #[test]
    fn stop_keeps_the_rounds_that_finished_and_drops_the_open_one() {
        let mut said = Said::default();
        let provider = FakeProvider::new()
            .then(Reply::tool_call("song_summary", json!({})))
            .then(Reply::tool_call("selection", json!({})));
        let mut d = driver(provider);
        let Step::NeedResults(ids) = said.step(&mut d) else {
            panic!("a call");
        };
        d.tool_results(result_of(&ids[0]));
        assert!(matches!(said.step(&mut d), Step::NeedResults(_)));
        d.stop(&mut |m| said.0.push(m));
        let (end, messages) = said.finished();
        assert_eq!(*end, EndKind::Stopped);
        // The user's turn and the first round (call + result); the second call is gone.
        assert_eq!(messages.len(), 3);
        assert_eq!(messages[2].parts.len(), 1);
        assert!(matches!(messages[2].parts[0], Part::ToolResult { .. }));
    }

    #[test]
    fn stop_before_the_first_turn_keeps_the_users_turn() {
        let mut said = Said::default();
        let mut d = driver(FakeProvider::new().then(Reply::text("never")));
        d.job.cancel.store(true, Ordering::Relaxed);
        assert!(d.cancelled());
        assert_eq!(said.step(&mut d), Step::Ended);
        let (end, messages) = said.finished();
        assert_eq!(*end, EndKind::Stopped);
        assert_eq!(messages.len(), 1);
    }

    #[test]
    fn too_many_calls_end_the_request_and_the_unanswered_ones_go() {
        let mut said = Said::default();
        let limits = RequestLimits {
            tool_calls: 1,
            ..RequestLimits::default()
        };
        let mut reply = Reply::tool_call("selection", json!({}));
        for _ in 0..5 {
            reply = reply.and_tool_call("selection", json!({}));
        }
        let mut d = TurnDriver::new(job_with(maker_of(FakeProvider::new().then(reply)), &limits));
        assert_eq!(said.step(&mut d), Step::Ended);
        assert_eq!(said.calls(), 0, "no call is run once the limit is passed");
        let (end, messages) = said.finished();
        assert_eq!(*end, EndKind::Limit("1 tool calls".into()));
        assert_eq!(messages.len(), 1, "only the user's turn is left");
    }

    #[test]
    fn a_request_past_its_time_ends_at_the_next_turn() {
        let mut said = Said::default();
        let provider = FakeProvider::new()
            .then(Reply::tool_call("song_summary", json!({})))
            .then(Reply::text("late"));
        let mut d = driver(provider);
        let Step::NeedResults(ids) = said.step(&mut d) else {
            panic!("a call");
        };
        // Past the five minutes and the grace.
        d.job.clock = AssistClock::fixed(400_000);
        d.tool_results(result_of(&ids[0]));
        assert_eq!(said.step(&mut d), Step::Ended);
        let (end, messages) = said.finished();
        assert_eq!(*end, EndKind::Limit("300 seconds".into()));
        assert_eq!(messages.len(), 3, "the finished round is kept");
        assert_eq!(said.turns(), 1, "no second turn was sent");
    }

    #[test]
    fn a_cut_answer_keeps_its_words_but_not_calls_cut_short() {
        let mut said = Said::default();
        let mut d = driver(
            FakeProvider::new().then(Reply::text("and then").with_stop(StopReason::MaxTokens)),
        );
        assert_eq!(said.step(&mut d), Step::Ended);
        let (end, messages) = said.finished();
        assert_eq!(*end, EndKind::MaxTokens);
        assert_eq!(messages.len(), 2, "the words stay");

        let mut said = Said::default();
        let reply = Reply::text("let me look")
            .and_tool_call("song_summary", json!({}))
            .with_stop(StopReason::MaxTokens);
        let mut d = driver(FakeProvider::new().then(reply));
        assert_eq!(said.step(&mut d), Step::Ended);
        assert_eq!(said.calls(), 0);
        let (end, messages) = said.finished();
        assert_eq!(*end, EndKind::MaxTokens);
        assert_eq!(messages.len(), 1, "the turn with a call cut short goes");
    }

    #[test]
    fn a_refusal_keeps_what_the_model_said() {
        let mut said = Said::default();
        let mut d =
            driver(FakeProvider::new().then(Reply::text("no").with_stop(StopReason::Refusal)));
        assert_eq!(said.step(&mut d), Step::Ended);
        let (end, messages) = said.finished();
        assert_eq!(*end, EndKind::Refusal);
        assert_eq!(messages.len(), 2);
    }

    #[test]
    fn a_provider_that_cannot_be_made_fails_the_request() {
        let mut said = Said::default();
        let maker: super::super::worker::ProviderMaker =
            Arc::new(|| Err("no key is set".to_owned()));
        let mut d = TurnDriver::new(job_with(maker, &RequestLimits::default()));
        assert_eq!(said.step(&mut d), Step::Ended);
        let (end, messages) = said.finished();
        assert_eq!(*end, EndKind::Failed("no key is set".into()));
        assert_eq!(messages.len(), 1);
    }

    #[test]
    fn a_failing_provider_ends_the_request_at_the_complete_point() {
        let mut said = Said::default();
        let provider = FakeProvider::new()
            .then(Reply::tool_call("song_summary", json!({})))
            .then(Reply::error(ProviderError::Network("no route".into())));
        let mut d = driver(provider);
        let Step::NeedResults(ids) = said.step(&mut d) else {
            panic!("a call");
        };
        d.tool_results(result_of(&ids[0]));
        assert_eq!(said.step(&mut d), Step::Ended);
        let (end, messages) = said.finished();
        assert_eq!(*end, EndKind::Offline);
        assert_eq!(messages.len(), 3);
    }
}
