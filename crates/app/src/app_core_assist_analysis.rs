//! The assistant's analyses on the app core: starting one on a worker over a copy of the song,
//! and handing its answer to the tool that asked.
//!
//! [`AppCore::assist_analysis_start`] copies the song as the tools read it (never a preview),
//! builds the plugin machinery as a freeze does and starts `assist_analysis_worker.rs` on a
//! thread of its own: the interface thread only copies the document and formats the answer. The
//! run lives in the assistant's state until its answer is taken; ending the request (done,
//! stopped, failed) tells every run still going to stop. Nothing here touches the song, the undo
//! history or the Check Mix, Masking Map and other panels of the user: the assistant's runs are
//! its own. `measure_proposal` is one of these runs too: its spec starts the measure worker
//! (`app_core_assist_measure.rs`) instead, and it is polled, counted and stopped the same way.

use super::*;
use crate::assist::AnalysisSpec;
use crate::assist::analysis::Answer;
use crate::assist::tools::{AssistHost, Begun, PendingCall, ToolRegistry, ToolResult};
use crate::assist_analysis_worker::{Work, spawn};
use crate::freeze_worker::PluginEnv;

impl<S: EngineSink> AppCore<S> {
    /// Starts an analysis on a worker, over a copy of the song as the tools read it; returns the
    /// run's id.
    ///
    /// # Errors
    /// A sentence for the model: the audio to read is not there, or the worker could not start.
    pub(crate) fn assist_analysis_start(&mut self, spec: &AnalysisSpec) -> Result<u64, String> {
        if let AnalysisSpec::Measure(query) = spec {
            // Two renders of a compiled copy on the measure worker, kept as one of these runs.
            return self.assist_start_measure(query.clone());
        }
        let (base, _) = AssistHost::base(self);
        let doc = base.into_owned();
        let chords = match spec {
            AnalysisSpec::Chords { clip, span } => {
                Some(self.assist_chords_job(*clip, (span.start, span.end))?)
            }
            _ => None,
        };
        let work = Work {
            doc,
            bundle_root: self.bundle_root().map(Path::to_path_buf),
            plugins: PluginEnv {
                cache: self.plugins.cache.clone(),
                settings: self.plugins.settings.clone(),
                isolation: self.plugins.freeze_isolation.clone(),
            },
            spec: spec.clone(),
            chords,
        };
        let (answers, cancel) =
            spawn(work).map_err(|e| format!("the analysis could not start: {e}"))?;
        Ok(self.assist.analyses.add(answers, cancel))
    }

    /// The answer of run `id` if it is there.
    pub(crate) fn assist_analysis_poll(&mut self, id: u64) -> Option<Answer> {
        self.assist.analyses.poll(id)
    }

    /// Waits for the answer of run `id`.
    pub(crate) fn assist_analysis_wait(&mut self, id: u64) -> Answer {
        self.assist.analyses.wait(id)
    }

    /// How many analyses of the assistant are running.
    pub fn assist_analyses_running(&self) -> usize {
        self.assist.analyses.in_flight()
    }

    /// Starts the tool `name` for the running request, counting it against the limits: a plain
    /// tool answers at once, an analysis gives a pending call to poll with
    /// [`Self::assist_tool_poll`]. Without a running request the result is an error.
    pub fn assist_tool_begin(
        &mut self,
        tools: &ToolRegistry,
        name: &str,
        args: &str,
        now_ms: u64,
    ) -> Begun {
        let Some(mut run) = self.assist.run.take() else {
            return Begun::Done(ToolResult {
                is_error: true,
                content: "no request is running".to_owned(),
            });
        };
        let begun = tools.begin(self, &mut run, name, args, now_ms);
        // A request the tools ended (the app ended it while the call ran) stays ended.
        if self.assist.gate.busy() {
            self.assist.run = Some(run);
        }
        begun
    }

    /// The result of a started analysis once its worker has answered; `None` while it runs.
    pub fn assist_tool_poll(
        &mut self,
        tools: &ToolRegistry,
        pending: &PendingCall,
    ) -> Option<ToolResult> {
        tools.poll(self, pending)
    }
}
