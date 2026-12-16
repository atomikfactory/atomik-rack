//! What runs a request's [`TurnDriver`]: the seam between the agent loop and the conversation.
//!
//! * [`Runner::Thread`] is the application: the `atomik-assist` thread ([`Worker`]) steps the
//!   driver and the agent loop talks to it over channels. The interface never waits for it.
//! * [`Runner::Inline`] has no thread: [`Runner::drive`] steps the driver on the interface thread,
//!   one turn per call, and the tool results of the agent loop go straight into it. A scripted
//!   model answers at once, so tests and the QA server need no sleeping and no timing.
//!
//! Either way the agent loop sees the same [`FromWorker`] messages and gives results back the same
//! way, so the rest of it does not know which one runs.

use super::driver::{Step, TurnDriver};
use super::worker::{FromWorker, Job, ToWorker, Worker};
use std::sync::mpsc::Sender;

/// The request a driver runs inline, and what it waits for.
#[derive(Default)]
pub(super) struct InlineRun {
    driver: Option<TurnDriver>,
    /// The calls of the last turn.
    awaiting: Vec<String>,
    /// The results of them that came in, (`id`, text, failed).
    got: Vec<(String, String, bool)>,
}

/// How requests are run.
pub(super) enum Runner {
    /// On the `atomik-assist` thread, started with the first request.
    Thread(Option<Worker>),
    /// On the interface thread, a turn per [`Runner::drive`].
    Inline(Box<InlineRun>),
}

impl Runner {
    /// The runner of the application: a thread.
    pub(super) fn thread() -> Self {
        Self::Thread(None)
    }

    /// The runner of tests and the QA server: no thread.
    pub(super) fn inline() -> Self {
        Self::Inline(Box::default())
    }

    /// Whether requests run on the interface thread.
    pub(super) fn is_inline(&self) -> bool {
        matches!(self, Self::Inline(_))
    }

    /// Whether a worker thread exists and lives (an inline runner has none).
    pub(super) fn running(&self) -> bool {
        matches!(self, Self::Thread(Some(w)) if w.alive())
    }

    /// Makes sure the runner can take a request; false when its thread could not start.
    pub(super) fn ensure(&mut self, out: &Sender<FromWorker>) -> bool {
        match self {
            Self::Thread(slot) => {
                if !slot.as_ref().is_some_and(Worker::alive) {
                    *slot = Some(Worker::spawn(out.clone()));
                }
                slot.as_ref().is_some_and(Worker::alive)
            }
            Self::Inline(_) => true,
        }
    }

    /// Hands a request over; false when it could not be (the thread is gone).
    pub(super) fn start(&mut self, job: Job) -> bool {
        match self {
            Self::Thread(slot) => slot
                .as_ref()
                .is_some_and(|w| w.send(ToWorker::Start(Box::new(job)))),
            Self::Inline(run) => {
                **run = InlineRun {
                    driver: Some(TurnDriver::new(job)),
                    ..InlineRun::default()
                };
                true
            }
        }
    }

    /// Once a frame: an inline runner runs the next turn when the results of the last one are
    /// all in (what it says goes to `out`). A thread has nothing to do here.
    pub(super) fn drive(&mut self, out: &Sender<FromWorker>) {
        let Self::Inline(run) = self else {
            return;
        };
        let Some(driver) = run.driver.as_mut() else {
            return;
        };
        if !run.awaiting.is_empty() {
            if run.got.len() < run.awaiting.len() {
                return;
            }
            driver.tool_results(std::mem::take(&mut run.got));
            run.awaiting.clear();
        }
        match driver.step(&mut |m| {
            let _ = out.send(m);
        }) {
            Step::NeedResults(ids) => run.awaiting = ids,
            Step::Ended => run.driver = None,
        }
    }

    /// The result of a tool call, for the request `request`.
    pub(super) fn deliver(&mut self, request: &str, id: &str, content: String, is_error: bool) {
        match self {
            Self::Thread(slot) => {
                if let Some(w) = slot {
                    let _ = w.send(ToWorker::ToolResult {
                        request: request.to_owned(),
                        id: id.to_owned(),
                        content,
                        is_error,
                    });
                }
            }
            Self::Inline(run) => {
                let wanted = run.driver.as_ref().is_some_and(|d| d.request() == request)
                    && run.awaiting.iter().any(|a| a == id)
                    && !run.got.iter().any(|g| g.0 == id);
                if wanted {
                    run.got.push((id.to_owned(), content, is_error));
                }
            }
        }
    }

    /// Stop was pressed (the request's cancel flag is set): an inline runner ends its request on
    /// the spot, so what it kept is in `out` before this returns. A thread notices the flag on
    /// its own and answers later.
    pub(super) fn stop(&mut self, out: &Sender<FromWorker>) {
        if let Self::Inline(run) = self
            && let Some(mut driver) = run.driver.take()
        {
            // A round whose calls all ran is finished: it is kept.
            if !run.awaiting.is_empty() && run.got.len() == run.awaiting.len() {
                driver.tool_results(std::mem::take(&mut run.got));
            }
            **run = InlineRun::default();
            driver.stop(&mut |m| {
                let _ = out.send(m);
            });
        }
    }

    /// Ends the thread, if any, and waits for it.
    pub(super) fn shutdown(&mut self) {
        match self {
            Self::Thread(slot) => {
                if let Some(mut w) = slot.take() {
                    w.shutdown();
                }
            }
            Self::Inline(run) => **run = InlineRun::default(),
        }
    }
}
