//! The limits of one request and the gate that lets one request run at a time.
//!
//! A *request* is one thing the user asked the assistant (one message, one inline prompt). It
//! runs under a [`RequestBudget`], made once when it starts from the settings ([`RequestLimits`])
//! and from where its provider runs: tool calls, analyses, proposals, the ops and notes of a
//! proposal, and its time, which a provider on this computer does not have. The tool layer
//! counts what the model does and refuses a call at the budget; the worker that talks to the
//! model ends a request that goes on past it by more than a grace.
//! Across requests the [`RequestGate`] lets one run at a time per project and at most
//! [`RequestLimits::requests_per_minute`] start in any minute.
//!
//! There is no cost limit here: money is shown to the user, never used to stop a request.
//!
//! Nothing in this file reads a clock: the caller passes the time in milliseconds (any
//! monotonic origin), so the limits are testable and the file stays clear of the wall clock.

use std::collections::VecDeque;

/// The limits of a request (see the module documentation). Settable; the defaults are the
/// design's. The proposal store has hard caps of its own that a larger value cannot pass
/// ([`RequestLimits::clamped`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestLimits {
    /// Tool calls of one request, every tool counted.
    pub tool_calls: u32,
    /// Analyses (renders, measurements) of one request.
    pub analyses: u32,
    /// Proposals one request drafts.
    pub proposals: u32,
    /// Ops of one proposal.
    pub ops_per_proposal: u32,
    /// Notes one proposal writes.
    pub notes_per_proposal: u32,
    /// Wall time of one request, in milliseconds.
    pub wall_ms: u64,
    /// Requests that may start in any 60 seconds.
    pub requests_per_minute: u32,
}

impl Default for RequestLimits {
    fn default() -> Self {
        Self {
            tool_calls: 30,
            analyses: 8,
            proposals: crate::assist::MAX_PER_REQUEST as u32,
            ops_per_proposal: crate::assist::MAX_OPS as u32,
            notes_per_proposal: crate::assist::MAX_NOTES as u32,
            wall_ms: 5 * 60 * 1_000,
            requests_per_minute: 6,
        }
    }
}

impl RequestLimits {
    /// The limits with the proposal ones brought down to what the proposal store enforces
    /// whatever is set (a limit above the store's cap would promise what cannot happen).
    #[must_use]
    pub fn clamped(mut self) -> Self {
        self.proposals = self.proposals.min(crate::assist::MAX_PER_REQUEST as u32);
        self.ops_per_proposal = self.ops_per_proposal.min(crate::assist::MAX_OPS as u32);
        self.notes_per_proposal = self.notes_per_proposal.min(crate::assist::MAX_NOTES as u32);
        self
    }
}

/// How long a request may run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WallTime {
    /// So many milliseconds from its start.
    Limited(u64),
    /// No time limit: the provider runs on this computer. A slow model is watched by the
    /// transport, not timed, and the user's Stop ends the request.
    Untimed,
}

/// Time past the budget the worker tolerates before it ends a request, in milliseconds.
const GRACE_MS: u64 = 10_000;
/// Calls past the budget the worker tolerates (the model is told to stop at the budget; a model
/// that goes on anyway is ended).
const GRACE_CALLS: u32 = 3;

/// The limits one request runs under (see the module documentation). A plain value: the tool
/// layer keeps one in the running request, the worker a copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestBudget {
    wall: WallTime,
    tool_calls: u32,
    analyses: u32,
    proposals: u32,
    ops_per_proposal: u32,
    notes_per_proposal: u32,
}

impl RequestBudget {
    /// The budget of a request under `limits` (clamped to what the proposal store enforces);
    /// `local`: its provider runs on this computer, so it has no time limit.
    pub fn new(limits: &RequestLimits, local: bool) -> Self {
        let limits = limits.clone().clamped();
        Self {
            wall: if local {
                WallTime::Untimed
            } else {
                WallTime::Limited(limits.wall_ms)
            },
            tool_calls: limits.tool_calls,
            analyses: limits.analyses,
            proposals: limits.proposals,
            ops_per_proposal: limits.ops_per_proposal,
            notes_per_proposal: limits.notes_per_proposal,
        }
    }

    /// How long the request may run.
    pub fn wall(&self) -> WallTime {
        self.wall
    }

    /// Tool calls of the request.
    pub fn tool_calls(&self) -> u32 {
        self.tool_calls
    }

    /// Analyses of the request.
    pub fn analyses(&self) -> u32 {
        self.analyses
    }

    /// Proposals the request may draft.
    pub fn proposals(&self) -> u32 {
        self.proposals
    }

    /// Ops of one proposal (the proposal checks it).
    pub fn ops_per_proposal(&self) -> u32 {
        self.ops_per_proposal
    }

    /// Notes one proposal writes (the proposal and the generators check it).
    pub fn notes_per_proposal(&self) -> u32 {
        self.notes_per_proposal
    }

    /// Why a call of `kind` is refused after `elapsed_ms`, with `calls` and `analyses` already
    /// made; `None` lets it run.
    pub fn refuse_call(
        &self,
        kind: ToolKind,
        elapsed_ms: u64,
        calls: u32,
        analyses: u32,
    ) -> Option<String> {
        if let WallTime::Limited(ms) = self.wall
            && elapsed_ms > ms
        {
            return Some(format!(
                "this request has run for its time limit ({} seconds): stop and answer with what you have",
                ms / 1_000
            ));
        }
        if calls >= self.tool_calls {
            return Some(format!(
                "this request has used its {} tool calls: stop and answer with what you have",
                self.tool_calls
            ));
        }
        if kind == ToolKind::Analysis && analyses >= self.analyses {
            return Some(format!(
                "this request has used its {} analyses: stop analysing and answer",
                self.analyses
            ));
        }
        None
    }

    /// Whether a request that has run `elapsed_ms` is past its time and the grace: the limit it
    /// went past (`300 seconds`) when the worker should end it.
    pub fn time_overrun(&self, elapsed_ms: u64) -> Option<String> {
        match self.wall {
            WallTime::Limited(ms) if elapsed_ms > ms.saturating_add(GRACE_MS) => {
                Some(format!("{} seconds", ms / 1_000))
            }
            _ => None,
        }
    }

    /// Whether a model that asked for `calls` tool calls is past the budget and the grace: the
    /// limit it went past (`30 tool calls`) when the worker should end the request.
    pub fn calls_overrun(&self, calls: u32) -> Option<String> {
        (calls > self.tool_calls.saturating_add(GRACE_CALLS))
            .then(|| format!("{} tool calls", self.tool_calls))
    }
}

/// What a tool costs against the limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolKind {
    /// A cheap read of the song: answered on the UI thread within a frame.
    Read,
    /// An analysis on a worker (a render, a measurement): counted separately.
    Analysis,
    /// Drafts or revises a proposal.
    Proposal,
}

/// One running request: its id, when it began, and what it has used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestRun {
    /// `r7`.
    pub id: String,
    /// When it began, as the caller wrote it (a proposal's `created`).
    pub created: String,
    /// The budget it runs under.
    pub budget: RequestBudget,
    /// An explaining request: only the tools that explain may be called.
    pub explaining: bool,
    started_ms: u64,
    calls: u32,
    analyses: u32,
    proposals: u32,
}

impl RequestRun {
    /// A run of request `id` that began at `now_ms` under `budget`. Normally made by
    /// [`RequestGate::begin`].
    pub fn new(id: &str, created: &str, budget: RequestBudget, now_ms: u64) -> Self {
        Self {
            id: id.to_owned(),
            created: created.to_owned(),
            budget,
            explaining: false,
            started_ms: now_ms,
            calls: 0,
            analyses: 0,
            proposals: 0,
        }
    }

    /// Tool calls used so far.
    pub fn calls(&self) -> u32 {
        self.calls
    }

    /// Analyses used so far.
    pub fn analyses(&self) -> u32 {
        self.analyses
    }

    /// Proposals drafted so far.
    pub fn proposals(&self) -> u32 {
        self.proposals
    }

    /// Counts a tool call of `kind` at `now_ms`, or says which limit stops it.
    ///
    /// # Errors
    /// A sentence for the model: the call is not made.
    pub fn begin_call(&mut self, kind: ToolKind, now_ms: u64) -> Result<(), String> {
        let elapsed = now_ms.saturating_sub(self.started_ms);
        if let Some(why) = self
            .budget
            .refuse_call(kind, elapsed, self.calls, self.analyses)
        {
            return Err(why);
        }
        self.calls += 1;
        if kind == ToolKind::Analysis {
            self.analyses += 1;
        }
        Ok(())
    }

    /// A proposal was drafted (revising one does not count). The proposal tool refuses a new
    /// draft once [`RequestBudget::proposals`] are drafted.
    pub fn proposal_drafted(&mut self) {
        self.proposals += 1;
    }
}

/// Lets one request run at a time and at most so many a minute (see the module documentation).
#[derive(Debug, Default)]
pub struct RequestGate {
    active: bool,
    starts: VecDeque<u64>,
    next: u32,
}

impl RequestGate {
    /// Whether a request is running.
    pub fn busy(&self) -> bool {
        self.active
    }

    /// Starts a request at `now_ms`, under the budget of `limits`; `local`: its provider runs on
    /// this computer.
    ///
    /// # Errors
    /// A sentence for the user: a request is running, or the minute's allowance is used up.
    pub fn begin(
        &mut self,
        limits: &RequestLimits,
        local: bool,
        created: &str,
        now_ms: u64,
    ) -> Result<RequestRun, String> {
        if self.active {
            return Err("a request is already running for this project".to_owned());
        }
        while self
            .starts
            .front()
            .is_some_and(|t| now_ms.saturating_sub(*t) >= 60_000)
        {
            self.starts.pop_front();
        }
        let allowed = limits.requests_per_minute as usize;
        if self.starts.len() >= allowed {
            let wait = self
                .starts
                .front()
                .map_or(0, |t| 60_000u64.saturating_sub(now_ms.saturating_sub(*t)));
            return Err(format!(
                "{allowed} requests a minute is the limit: try again in {} seconds",
                wait.div_ceil(1_000).max(1)
            ));
        }
        self.next += 1;
        self.starts.push_back(now_ms);
        self.active = true;
        Ok(RequestRun::new(
            &format!("r{}", self.next),
            created,
            RequestBudget::new(limits, local),
            now_ms,
        ))
    }

    /// The request ended (answered, stopped, failed): another may start.
    pub fn end(&mut self) {
        self.active = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_are_the_designs() {
        let l = RequestLimits::default();
        assert_eq!(
            (
                l.tool_calls,
                l.analyses,
                l.proposals,
                l.ops_per_proposal,
                l.notes_per_proposal,
                l.wall_ms,
                l.requests_per_minute
            ),
            (30, 8, 5, 200, 4_000, 300_000, 6)
        );
    }

    #[test]
    fn a_request_stops_at_each_limit() {
        let limits = RequestLimits {
            tool_calls: 3,
            analyses: 1,
            proposals: 1,
            wall_ms: 1_000,
            ..RequestLimits::default()
        };
        let mut run = RequestRun::new("r1", "t", RequestBudget::new(&limits, false), 0);
        assert!(run.begin_call(ToolKind::Analysis, 0).is_ok());
        assert!(
            run.begin_call(ToolKind::Analysis, 0)
                .unwrap_err()
                .contains("analyses")
        );
        assert!(run.begin_call(ToolKind::Read, 0).is_ok());
        assert!(run.begin_call(ToolKind::Proposal, 0).is_ok());
        run.proposal_drafted();
        assert!(
            run.begin_call(ToolKind::Read, 0)
                .unwrap_err()
                .contains("3 tool calls")
        );
        let mut run = RequestRun::new("r2", "t", RequestBudget::new(&limits, false), 100);
        assert!(
            run.begin_call(ToolKind::Read, 1_200)
                .unwrap_err()
                .contains("time limit")
        );
        run.proposal_drafted();
        assert_eq!(run.proposals(), 1);
    }

    #[test]
    fn limits_above_the_stores_caps_are_brought_down() {
        let big = RequestLimits {
            proposals: 50,
            ops_per_proposal: 9_999,
            notes_per_proposal: 99_999,
            ..RequestLimits::default()
        }
        .clamped();
        assert_eq!(
            (big.proposals, big.ops_per_proposal, big.notes_per_proposal),
            (5, 200, 4_000)
        );
    }

    #[test]
    fn the_gate_lets_one_request_run_and_six_start_a_minute() {
        let limits = RequestLimits::default();
        let mut gate = RequestGate::default();
        let a = gate.begin(&limits, false, "t", 0).unwrap();
        assert_eq!(a.id, "r1");
        assert!(gate.busy());
        assert!(
            gate.begin(&limits, false, "t", 1)
                .unwrap_err()
                .contains("already running")
        );
        gate.end();
        for i in 1..6 {
            gate.begin(&limits, false, "t", i * 1_000).unwrap();
            gate.end();
        }
        let err = gate.begin(&limits, false, "t", 7_000).unwrap_err();
        assert!(err.contains("6 requests a minute"), "{err}");
        assert!(err.contains("53 seconds"), "{err}");
        // The first start leaves the window at 60 s.
        assert!(gate.begin(&limits, false, "t", 60_000).is_ok());
    }

    #[test]
    fn the_budget_refuses_at_its_limits_and_ends_past_the_grace() {
        let limits = RequestLimits {
            tool_calls: 4,
            analyses: 1,
            wall_ms: 1_000,
            ..RequestLimits::default()
        };
        let remote = RequestBudget::new(&limits, false);
        let local = RequestBudget::new(&limits, true);
        assert_eq!(remote.wall(), WallTime::Limited(1_000));
        assert_eq!(local.wall(), WallTime::Untimed);
        // (budget, kind, elapsed ms, calls made, analyses made) -> the refusal, if any.
        let cases = [
            (&remote, ToolKind::Read, 1_000, 3, 0, None),
            (
                &remote,
                ToolKind::Read,
                1_001,
                0,
                0,
                Some("time limit (1 seconds)"),
            ),
            (&local, ToolKind::Read, u64::MAX, 0, 0, None),
            (&remote, ToolKind::Read, 0, 4, 0, Some("its 4 tool calls")),
            (&local, ToolKind::Read, 0, 4, 0, Some("its 4 tool calls")),
            (&remote, ToolKind::Analysis, 0, 1, 0, None),
            (&remote, ToolKind::Analysis, 0, 1, 1, Some("its 1 analyses")),
            (&remote, ToolKind::Read, 0, 1, 1, None),
            (&remote, ToolKind::Proposal, 0, 3, 1, None),
        ];
        for (budget, kind, elapsed, calls, analyses, want) in cases {
            let got = budget.refuse_call(kind, elapsed, calls, analyses);
            match want {
                None => assert_eq!(got, None, "{kind:?} {elapsed} {calls} {analyses}"),
                Some(w) => assert!(
                    got.as_deref().is_some_and(|g| g.contains(w)),
                    "{kind:?} {elapsed} {calls} {analyses}: {got:?}"
                ),
            }
        }
        // The worker ends a request only past the grace: 10 s, 3 calls.
        assert_eq!(remote.time_overrun(11_000), None);
        assert_eq!(remote.time_overrun(11_001).as_deref(), Some("1 seconds"));
        assert_eq!(local.time_overrun(u64::MAX), None);
        assert_eq!(remote.calls_overrun(7), None);
        assert_eq!(remote.calls_overrun(8).as_deref(), Some("4 tool calls"));
        assert_eq!(local.calls_overrun(8).as_deref(), Some("4 tool calls"));
    }

    #[test]
    fn the_budget_carries_the_proposal_caps_clamped() {
        let b = RequestBudget::new(
            &RequestLimits {
                proposals: 50,
                ops_per_proposal: 9_999,
                notes_per_proposal: 99_999,
                ..RequestLimits::default()
            },
            false,
        );
        assert_eq!(
            (b.proposals(), b.ops_per_proposal(), b.notes_per_proposal()),
            (5, 200, 4_000)
        );
    }
}
