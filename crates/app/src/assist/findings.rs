//! The findings of the assistant's analyses, with ids the conversation can name.
//!
//! `check_mix`, `masking` and `kick_bass` report findings the program can fix with a button
//! (a trim, a cut, a polarity flip). Each gets an id for the conversation, `f1`, `f2`, ...,
//! and the store keeps what the existing fix needs: the mix check's [`Fix`], the masking pair
//! with its two channels, the kick and bass tracks with the fix that was tried. The model names
//! a finding by its id (the `apply_fix` op of a proposal); the compiler asks the store.
//!
//! The store is also the one table `apply_fix` reads: every finding whose kind has a fix keeps
//! the [`FindingFix`] the fix buttons build from ([`FindingKind::fix`]), under its id, in the
//! [`FindingFixes`] it holds. One store, one id space: an analysis registers a finding and its fix
//! in the same call.
//!
//! An id is stable for the conversation: the same finding found again (the same kind, strip
//! and fix) keeps its id and gets the fresh numbers, so a second `check_mix` does not make the
//! model's earlier `f2` point at something else. The store belongs to one project and is
//! forgotten with the rest of the assistant's state when another project opens.

use super::FindingFixes;
use crate::fix_batch::{FindingFix, MaskSide};
use crate::kick_bass::{Fix as KickBassFix, Setup};
use crate::masking_worker::MaskTrack;
use atomik_dsp::masking::PairScore;
use atomik_render::mixcheck::{Finding as MixFinding, Kind as MixKind};
use std::collections::BTreeMap;

/// What a finding is, with what its fix needs.
#[derive(Debug, Clone, PartialEq)]
pub enum FindingKind {
    /// A finding of the mix check, with its one-click fix and the tool that works on it.
    MixCheck {
        /// The finding as the check made it.
        finding: MixFinding,
    },
    /// A pair of channels that cover each other (the masking map), de-masked in `band`.
    Masking {
        /// The pair as the analysis ranked it.
        pair: Box<PairScore>,
        /// The channel that covers.
        masker: MaskTrack,
        /// The channel that is covered.
        masked: MaskTrack,
        /// The band the fix cuts in (the worst one of the pair).
        band: usize,
    },
    /// A fix of the kick and bass check, proven by a render.
    KickBass {
        /// The two tracks.
        setup: Setup,
        /// The fix.
        fix: KickBassFix,
        /// What the fix gains, dB (the overall delta after minus before; the headroom a helper
        /// gains for the peaks-evening one).
        gain_db: f32,
        /// The sample rate of the analysis (the fix labels its delay by it).
        rate: u32,
        /// This is the helper that evens out the peaks of the bass, not a fix of the check.
        helper: bool,
    },
}

impl FindingKind {
    /// What the fix of this finding needs, as the fix buttons build it: the mix check's own fix
    /// (the peaks finding's is the Clipper on the master), the de-masking cut of a pair, the
    /// kick and bass fix. `None` for a finding with no fix.
    pub fn fix(&self) -> Option<FindingFix> {
        match self {
            FindingKind::MixCheck { finding } => match (&finding.fix, finding.kind) {
                (Some(fix), _) => Some(FindingFix::MixCheck(fix.clone())),
                (None, MixKind::Peaks) => Some(FindingFix::MasterClipper {
                    peak_db: finding.value,
                }),
                (None, _) => None,
            },
            FindingKind::Masking {
                pair,
                masker,
                masked,
                ..
            } => Some(FindingFix::Masking {
                covered: MaskSide {
                    channel: masked.channel.clone(),
                    name: masked.name.clone(),
                },
                covering: MaskSide {
                    channel: masker.channel.clone(),
                    name: masker.name.clone(),
                },
                pair: pair.clone(),
            }),
            FindingKind::KickBass { setup, fix, .. } => Some(FindingFix::KickBass {
                setup: setup.clone(),
                fix: fix.clone(),
            }),
        }
    }
}

/// One stored finding.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredFinding {
    /// `f1`.
    pub id: String,
    /// The revision of the song the analysis read: a fix on a later revision may be stale.
    pub revision: u64,
    /// What it is.
    pub kind: FindingKind,
}

/// The findings of a conversation.
#[derive(Debug, Clone, Default)]
pub struct Findings {
    items: Vec<StoredFinding>,
    /// The identity of a finding -> its id, so the same one keeps it.
    ids: BTreeMap<String, String>,
    next: u32,
    /// What each finding with a fix fixes, by id: the table `apply_fix` reads.
    fixes: FindingFixes,
}

impl Findings {
    /// Stores `kind` found on song revision `revision` and returns its id. A finding with the
    /// same identity as a stored one replaces it and keeps its id.
    pub fn add(&mut self, revision: u64, kind: FindingKind) -> String {
        let identity = identity_of(&kind);
        let fix = kind.fix();
        if let Some(id) = self.ids.get(&identity).cloned()
            && let Some(slot) = self.items.iter_mut().find(|f| f.id == id)
        {
            slot.revision = revision;
            slot.kind = kind;
            self.set_or_clear_fix(&id, fix);
            return id;
        }
        self.next += 1;
        let id = format!("f{}", self.next);
        self.ids.insert(identity, id.clone());
        self.set_or_clear_fix(&id, fix);
        self.items.push(StoredFinding {
            id: id.clone(),
            revision,
            kind,
        });
        id
    }

    fn set_or_clear_fix(&mut self, id: &str, fix: Option<FindingFix>) {
        match fix {
            Some(fix) => self.fixes.set(id, fix),
            None => self.fixes.remove(id),
        }
    }

    /// Sets what finding `id` fixes directly, with no analysis behind it (the QA tools and the
    /// tests seed findings this way). A finding an analysis registers gets its fix from
    /// [`Self::add`].
    pub fn set_fix(&mut self, id: &str, fix: FindingFix) {
        // An id seeded by hand stays out of the way of the ids the analyses hand out next.
        if let Some(n) = id.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()) {
            self.next = self.next.max(n);
        }
        self.fixes.set(id, fix);
    }

    /// What each finding with a fix fixes, by id (the table `apply_fix` reads).
    pub fn fixes(&self) -> &FindingFixes {
        &self.fixes
    }

    /// The finding `id` (`f3`), if the conversation has one.
    pub fn finding(&self, id: &str) -> Option<&StoredFinding> {
        self.items.iter().find(|f| f.id == id)
    }

    /// Every finding, oldest first.
    pub fn all(&self) -> &[StoredFinding] {
        &self.items
    }

    /// How many findings are stored.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Whether none is stored.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

/// What makes two findings the same one across runs.
fn identity_of(kind: &FindingKind) -> String {
    match kind {
        FindingKind::MixCheck { finding } => format!(
            "mix|{:?}|{}|{}|{:?}",
            finding.kind,
            finding.channel.as_ref().map_or("", |c| c.0.as_str()),
            finding.track,
            finding.fix
        ),
        FindingKind::Masking { masker, masked, .. } => {
            format!("mask|{}|{}", masker.channel.0, masked.channel.0)
        }
        FindingKind::KickBass {
            setup, fix, helper, ..
        } => format!(
            "kb|{}|{}|{}|{helper}",
            setup.kick.0,
            setup.bass.0,
            fix_tag(fix)
        ),
    }
}

fn fix_tag(fix: &KickBassFix) -> u8 {
    match fix {
        KickBassFix::StartPhase { .. } => 1,
        KickBassFix::Polarity => 2,
        KickBassFix::Rotate { .. } => 3,
        KickBassFix::Delay { .. } => 4,
        KickBassFix::KickPitch { .. } => 5,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atomik_model::DeviceKey;
    use atomik_render::mixcheck::{Fix, Kind};

    fn mix(kind: Kind, channel: &str, value: f32) -> FindingKind {
        FindingKind::MixCheck {
            finding: MixFinding {
                kind,
                track: "Bass".to_owned(),
                channel: Some(DeviceKey(channel.to_owned())),
                measured: String::new(),
                value,
                why: "why",
                at: None,
                fix: Some(Fix::MonoLow {
                    channel: DeviceKey(channel.to_owned()),
                }),
                tool: None,
            },
        }
    }

    #[test]
    fn ids_count_up_and_a_finding_found_again_keeps_its_id_with_the_fresh_numbers() {
        let mut f = Findings::default();
        assert!(f.is_empty());
        assert_eq!(f.add(10, mix(Kind::Mono, "ch1", 4.0)), "f1");
        assert_eq!(f.add(10, mix(Kind::Mono, "ch2", 3.0)), "f2");
        assert_eq!(f.add(10, mix(Kind::LowMid, "ch1", 30.0)), "f3");
        // The same finding on a later run: the same id, the new revision and value.
        assert_eq!(f.add(12, mix(Kind::Mono, "ch1", 5.5)), "f1");
        assert_eq!(f.len(), 3);
        let stored = f.finding("f1").unwrap();
        assert_eq!(stored.revision, 12);
        assert!(
            matches!(&stored.kind, FindingKind::MixCheck { finding } if (finding.value - 5.5).abs() < 1e-6)
        );
        assert!(f.finding("f4").is_none());
        assert_eq!(
            f.all().iter().map(|x| x.id.as_str()).collect::<Vec<_>>(),
            ["f1", "f2", "f3"]
        );
    }

    #[test]
    fn a_kick_and_bass_fix_and_the_peaks_helper_are_two_findings() {
        let mut f = Findings::default();
        let setup = Setup {
            kick: DeviceKey("k".into()),
            bass: DeviceKey("b".into()),
        };
        let fix = |helper| FindingKind::KickBass {
            setup: setup.clone(),
            fix: KickBassFix::Rotate {
                degrees: 40.0,
                hz: 50.0,
            },
            gain_db: 1.0,
            rate: 48_000,
            helper,
        };
        let (a, b) = (f.add(1, fix(false)), f.add(1, fix(true)));
        assert_ne!(a, b);
        assert_eq!(f.add(2, fix(false)), a);
    }
}
