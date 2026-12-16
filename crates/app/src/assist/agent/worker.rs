//! The `atomik-assist` worker: the network and the conversation.
//!
//! One thread, started with the first request of a run and ended when the assistant is turned
//! off. It owns nothing of the song. A request arrives as a [`Job`] and the worker is only the
//! thread around its [`TurnDriver`] (`driver.rs`, which holds the conversation policy): it steps
//! the driver, forwards what it says ([`FromWorker`]) and, for each tool call, waits for the
//! answer ([`ToWorker::ToolResult`]): the tools run on the interface thread, once a frame, under
//! a time budget. The interface never blocks on this thread.
//!
//! While it waits it looks at the cancel flag (Stop), a queued next request and Shutdown.

use super::clock::AssistClock;
use super::driver::{Step, TurnDriver};
use super::ends::EndKind;
use crate::assist::tools::RequestBudget;
use atomik_ai::{ChatProvider, Effort, Flow, Message, PriceTable, ToolDef, Usage};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

/// Builds the provider on the worker (reads the key there, never on the interface thread).
pub type ProviderMaker = Arc<dyn Fn() -> Result<Box<dyn ChatProvider>, String> + Send + Sync>;

/// How long the worker waits for a tool result before it looks at the cancel flag again.
const WAIT: Duration = Duration::from_millis(25);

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
    /// The request's budget, a copy of the one the tools count against: the driver ends a
    /// request that goes past it by more than its grace.
    pub budget: RequestBudget,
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
        /// The conversation as it stands (complete: no tool call without its result).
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
        match run_job(*job, rx, out, &mut queued) {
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

/// Waits for the results of `ids`, looking at the cancel flag between messages. When the request
/// is stopped, the results already sent still count: a round whose calls all ran is kept (the
/// driver then ends the request as stopped after it).
fn wait_for_results(
    driver: &TurnDriver,
    ids: &[String],
    rx: &Receiver<ToWorker>,
    queued: &mut Option<Box<Job>>,
) -> Wait {
    let mut got: Vec<(String, String, bool)> = Vec::new();
    // Takes one message; `Some` when the wait is over because the worker must leave.
    let mut take = |message: ToWorker, got: &mut Vec<(String, String, bool)>| match message {
        ToWorker::ToolResult {
            request,
            id,
            content,
            is_error,
        } => {
            if request == driver.request() && ids.contains(&id) && !got.iter().any(|g| g.0 == id) {
                got.push((id, content, is_error));
            }
            None
        }
        ToWorker::Start(next) => {
            // A new request waits for this one to end (it was stopped).
            *queued = Some(next);
            None
        }
        ToWorker::Shutdown => Some(Wait::Leave),
    };
    while got.len() < ids.len() {
        if driver.cancelled() {
            while got.len() < ids.len() {
                match rx.try_recv() {
                    Ok(message) => {
                        if let Some(leave) = take(message, &mut got) {
                            return leave;
                        }
                    }
                    Err(_) => return Wait::Stopped,
                }
            }
            break;
        }
        match rx.recv_timeout(WAIT) {
            Ok(message) => {
                if let Some(leave) = take(message, &mut got) {
                    return leave;
                }
            }
            Err(RecvTimeoutError::Disconnected) => return Wait::Leave,
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
    Wait::Got(got)
}

/// Runs one request: steps its driver, forwards what it says and feeds it the tool results as
/// they arrive. Returns [`Flow::Stop`] when the worker should leave.
fn run_job(
    job: Job,
    rx: &Receiver<ToWorker>,
    out: &Sender<FromWorker>,
    queued: &mut Option<Box<Job>>,
) -> Flow {
    let mut driver = TurnDriver::new(job);
    let mut emit = |m: FromWorker| {
        let _ = out.send(m);
    };
    loop {
        match driver.step(&mut emit) {
            Step::Ended => return Flow::Continue,
            Step::NeedResults(ids) => match wait_for_results(&driver, &ids, rx, queued) {
                Wait::Got(results) => driver.tool_results(results),
                Wait::Stopped => {
                    driver.stop(&mut emit);
                    return Flow::Continue;
                }
                Wait::Leave => return Flow::Stop,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assist::agent::AssistClock;
    use crate::assist::tools::RequestLimits;
    use atomik_ai::testing::{FakeProvider, maker_of};
    use atomik_ai::{Effort, Message, PriceTable};

    /// A driver for request "r1" whose request was already stopped.
    fn stopped_driver() -> TurnDriver {
        TurnDriver::new(Job {
            request: "r1".into(),
            maker: maker_of(FakeProvider::new()),
            system: String::new(),
            tools: Vec::new(),
            model: "fake-model".into(),
            effort: Effort::Medium,
            messages: vec![Message::user_text("hello")],
            content_kinds: Vec::new(),
            prices: PriceTable::builtin(),
            cancel: Arc::new(AtomicBool::new(true)),
            budget: RequestBudget::new(&RequestLimits::default(), false),
            clock: AssistClock::fixed(0),
        })
    }

    fn result(id: &str) -> ToWorker {
        ToWorker::ToolResult {
            request: "r1".into(),
            id: id.into(),
            content: "done".into(),
            is_error: false,
        }
    }

    #[test]
    fn a_stopped_wait_keeps_a_round_whose_results_were_all_sent() {
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(result("a")).unwrap();
        tx.send(result("b")).unwrap();
        let ids = vec!["a".to_owned(), "b".to_owned()];
        let mut queued = None;
        match wait_for_results(&stopped_driver(), &ids, &rx, &mut queued) {
            Wait::Got(got) => assert_eq!(got.len(), 2),
            _ => panic!("the answered round was dropped"),
        }
    }

    #[test]
    fn a_stopped_wait_drops_a_round_with_a_call_unanswered() {
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(result("a")).unwrap();
        let ids = vec!["a".to_owned(), "b".to_owned()];
        let mut queued = None;
        assert!(matches!(
            wait_for_results(&stopped_driver(), &ids, &rx, &mut queued),
            Wait::Stopped
        ));
    }
}
