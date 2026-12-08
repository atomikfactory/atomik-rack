//! The fixes the findings of the analyses offer, as `apply_fix` reaches them.
//!
//! An analysis tool lists its findings under ids (`f3`). For every finding that has a fix, the
//! findings store ([`super::Findings`], the one id space) keeps what the fix needs
//! ([`FindingFix`]) under that id, in a [`FindingFixes`] table that lives and dies with the
//! conversation. The op compiler reads the table through
//! [`FindingSource`]: it asks for the fix of an id on the song as the earlier ops left it, and
//! [`crate::fix_batch::fix_batch`] builds it, with the code the finding's button runs.

use crate::fix_batch::{FindingFix, fix_batch};
use atomik_device_sdk::Registry;
use atomik_model::RackDoc;
use atomik_model::assist_compile::{FindingSource, FixPlan};
use atomik_model::assist_ops::FixOptions;
use std::collections::BTreeMap;

/// The fix of every finding the analysis tools have listed, by finding id.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FindingFixes {
    by_id: BTreeMap<String, FindingFix>,
}

impl FindingFixes {
    /// Remembers what finding `id` fixes (a finding listed again under the same id replaces it).
    pub fn set(&mut self, id: impl Into<String>, fix: FindingFix) {
        self.by_id.insert(id.into(), fix);
    }

    /// Forgets the fix of finding `id` (it was found again with none).
    pub fn remove(&mut self, id: &str) {
        self.by_id.remove(id);
    }

    /// What finding `id` fixes.
    pub fn get(&self, id: &str) -> Option<&FindingFix> {
        self.by_id.get(id)
    }

    /// How many findings have a fix.
    pub fn len(&self) -> usize {
        self.by_id.len()
    }

    /// Whether no finding has a fix.
    pub fn is_empty(&self) -> bool {
        self.by_id.is_empty()
    }

    /// Forgets every finding (a new analysis starts, or the project changed).
    pub fn clear(&mut self) {
        self.by_id.clear();
    }
}

/// The compiler's view of the table.
pub(crate) struct AssistFindings<'a> {
    pub(crate) fixes: &'a FindingFixes,
}

impl FindingSource for AssistFindings<'_> {
    fn fix(
        &self,
        id: &str,
        doc: &RackDoc,
        registry: &Registry,
        options: FixOptions,
    ) -> Result<FixPlan, String> {
        let finding = self.fixes.get(id).ok_or_else(|| {
            format!(
                "`{id}` is not a finding with a fix: run an analysis (the mix check, the masking map or the kick and bass check) and use the ids it lists"
            )
        })?;
        if options.band.is_some() && !matches!(finding, FindingFix::Masking { .. }) {
            return Err(format!(
                "`{id}` takes no options: only a masking finding takes a `band`"
            ));
        }
        let batch = fix_batch(doc, registry, finding, options.band.map(|b| b as usize))
            .map_err(|e| format!("the fix of `{id}` cannot be applied: {e}"))?;
        Ok(FixPlan {
            commands: batch.commands,
            message: batch.message,
            destructive: false,
        })
    }
}
