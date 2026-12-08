//! Inline requests on the app core: what a click on the song asks the assistant.
//!
//! [`AppCore::assist_inline`] resolves the target at the click (to aliases and bars, never raw keys)
//! and builds the request: the preset's fixed words with the target, the context lines and the
//! anchor ([`crate::assist::inline`]). The agent loop is the shell's, so the request is started
//! by [`AssistAgent::start`](crate::assist::agent::AssistAgent::start) with that value inside its
//! [`StartRequest`](crate::assist::agent::StartRequest): the same gate, consent, limits and send
//! log as a message of the pane. Once the request has an id the core remembers its ask, target
//! and anchor ([`AppCore::assist_inline_begin`]); every proposal the request drafts carries them
//! ([`ProposalEntry::inline`](crate::assist::ProposalEntry)), and the answer is found by the
//! request ([`AppCore::assist_inline_context`]).

use super::*;
use crate::assist::inline::{self, InlineAnchor, InlineAsk, InlineContext, InlineRequest};
use crate::assist::tools::AssistHost;
use crate::assist::{InlinePreset, InlineTarget};

impl<S: EngineSink> AppCore<S> {
    /// The presets that make sense for `target` (empty when it is no longer in the song).
    pub fn assist_inline_presets(&mut self, target: &InlineTarget) -> Vec<InlinePreset> {
        AssistHost::sync_aliases(self);
        inline::which_presets(self.document.doc(), &self.assist.aliases, target)
    }

    /// The request of an inline ask: resolves `target` now and builds the words of the turn.
    /// Nothing is sent and nothing starts; the song does not change.
    ///
    /// # Errors
    /// A sentence: the target is gone, the preset does not fit it, or a typed line is empty.
    pub fn assist_inline(
        &mut self,
        target: &InlineTarget,
        ask: InlineAsk,
        anchor: InlineAnchor,
    ) -> Result<InlineRequest, String> {
        AssistHost::sync_aliases(self);
        inline::build(
            self.document.doc(),
            &self.assist.aliases,
            target,
            ask,
            anchor,
        )
    }

    /// Records the ask, target and anchor of the request `request` that just began (and marks
    /// it read-only when it only explains).
    pub fn assist_inline_begin(&mut self, request: &str, inline: &InlineRequest) {
        self.assist.inline.insert(
            request.to_owned(),
            InlineContext {
                request: request.to_owned(),
                ask: inline.ask.clone(),
                target: inline.target.clone(),
                anchor: inline.anchor,
            },
        );
        if let Some(run) = self.assist.run.as_mut()
            && run.id == request
        {
            run.explain_only = inline.explains_only();
        }
    }

    /// The inline context of request `request` (`None` for a request of the pane).
    pub fn assist_inline_context(&self, request: &str) -> Option<&InlineContext> {
        self.assist.inline.get(request)
    }

    /// Where the card of proposal `id` appears: the anchor of the inline request that drafted it.
    pub fn assist_proposal_anchor(&self, id: &str) -> Option<InlineAnchor> {
        self.assist
            .proposal(id)
            .and_then(|e| e.inline.as_ref())
            .map(|c| c.anchor)
    }
}
