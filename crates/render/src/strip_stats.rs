//! Per-strip stats and the masking matrix: what the assistant's `strip_stats` tool reads.
//!
//! It is one extension of the mix check, not a second pipeline. [`render_strips`] runs the stem
//! passes the mix check runs ([`crate::mixcheck::render_check`], without the device feeds) and
//! keeps, as each pass ends, what [`atomik_dsp::mixcheck::measure`] read from the strip (level,
//! peak, crest factor, correlation, width, low end lost in mono) and its band map; the master's
//! stem is also measured for loudness. [`strip_report`] is a pure function of those numbers.
//!
//! # The report
//!
//! * **Strips.** One row per channel, then per FX return ([`StripRow`]). Level and crest factor are
//!   those of the blocks that are not silent; correlation and width are the phase meter's
//!   definitions over the whole range; low-mono is what the strip's low end (under
//!   [`atomik_dsp::mixcheck::LOW_HZ`]) loses when summed to mono (zero or negative dB).
//! * **Bands.** The mean level of each of the [`BANDS`] third-octave bands of the strip's band map
//!   minus the master's, dB. A band the strip has no content in ([`ACTIVE_DB`] and under) is
//!   [`SILENT_DB`], never a difference of two noise floors.
//! * **Matrix.** [`rank_pairs`] over the channels' band maps: the worst [`MAX_PAIRS`] pairs, each
//!   with its score in every band and its time ranges, the same ranking the Masking Map shows.

use crate::RenderError;
use crate::export::ExportSpan;
use crate::loudness::LoudnessReport;
use crate::mixcheck::{Measured, Plan, Rendered, render_check_with};
use crate::plugin_pass::RenderControl;
use crate::project::{PluginBounce, ProjectOptions};
use atomik_device_sdk::Registry;
use atomik_dsp::masking::{ACTIVE_DB, BANDS, PairScore, SILENT_DB, rank_pairs};
use atomik_model::{DeviceKey, RackDoc, StemKind};
use std::path::Path;

/// The pairs the matrix keeps.
pub const MAX_PAIRS: usize = 24;

/// What one strip measured.
#[derive(Debug, Clone, PartialEq)]
pub struct StripRow {
    /// The strip's device (the channel, the return's effect or the master).
    pub key: DeviceKey,
    /// What the strip is.
    pub kind: StemKind,
    /// The level over the blocks that are not silent, dBFS RMS ([`SILENT_DB`] when all are).
    pub rms_db: f32,
    /// The highest sample, dBFS.
    pub peak_db: f32,
    /// Peak over level, dB (0 for a silent strip).
    pub crest_db: f32,
    /// Side against mid: 0 mono, 0.5 unrelated, 1 opposite polarity.
    pub width: f32,
    /// Left-right correlation, -1 to 1.
    pub correlation: f32,
    /// What a mono playback loses of the low end, dB (zero or positive).
    pub low_lost_db: f32,
    /// The mean level of each band minus the master's, dB ([`SILENT_DB`] where the strip has no
    /// content).
    pub bands: [f32; BANDS],
}

impl StripRow {
    /// Whether the strip made any sound in the range.
    pub fn audible(&self) -> bool {
        self.rms_db > SILENT_DB
    }
}

/// What the per-strip pass found.
#[derive(Debug, Clone, PartialEq)]
pub struct StripReport {
    /// The master, when the song has one.
    pub master: Option<StripRow>,
    /// Its loudness over the range.
    pub loudness: Option<LoudnessReport>,
    /// The channels, then the FX returns.
    pub strips: Vec<StripRow>,
    /// The worst pairs of channels, highest score first (indices into `strips`).
    pub pairs: Vec<PairScore>,
}

fn row(m: &Measured, master: Option<&[f32; BANDS]>) -> StripRow {
    let mean = m.map.mean(&[]);
    let bands = std::array::from_fn(|b| match master {
        Some(r) if mean[b] > ACTIVE_DB && r[b] > SILENT_DB => mean[b] - r[b],
        _ => SILENT_DB,
    });
    StripRow {
        key: m.source.key.clone(),
        kind: m.source.kind,
        rms_db: m.stats.rms_db,
        peak_db: m.stats.peak_db(),
        crest_db: m.stats.crest_db(),
        width: m.stats.stereo.width(),
        correlation: m.stats.stereo.correlation(),
        low_lost_db: m.stats.lows.lost_db(),
        bands,
    }
}

/// The report of a render of the strips (see the module docs).
pub fn strip_report(rendered: &Rendered, loudness: Option<LoudnessReport>) -> StripReport {
    let master_map = rendered
        .signals
        .iter()
        .find(|m| m.source.kind == StemKind::Master)
        .map(|m| m.map.mean(&[]));
    let master = rendered
        .signals
        .iter()
        .find(|m| m.source.kind == StemKind::Master)
        .map(|m| row(m, master_map.as_ref()));
    let strips: Vec<StripRow> = rendered
        .signals
        .iter()
        .filter(|m| matches!(m.source.kind, StemKind::Channel | StemKind::Return))
        .map(|m| row(m, master_map.as_ref()))
        .collect();
    // The channels come first in the plan, so an index of the matrix is an index of `strips`.
    let maps: Vec<_> = rendered
        .signals
        .iter()
        .filter(|m| m.source.kind == StemKind::Channel)
        .map(|m| &m.map)
        .collect();
    StripReport {
        master,
        loudness,
        strips,
        pairs: rank_pairs(&maps, MAX_PAIRS),
    }
}

/// Renders `plan` (the strips only: see [`Plan::without_probes`]) over `span`, measures each strip
/// in the pass of its stem and returns the report. A stopped render returns `None`.
/// `bundle_root` is the folder the project's audio lives in, as for a bounce.
///
/// # Errors
/// The span is out of range or the bounce of the document fails.
pub fn render_strips(
    doc: &RackDoc,
    registry: &Registry,
    root: (&ProjectOptions, Option<&Path>),
    plugins: &mut PluginBounce<'_>,
    target: (&Plan, ExportSpan),
    control: RenderControl<'_>,
) -> Result<Option<StripReport>, RenderError> {
    let (plan, span) = target;
    let plan = plan.clone().without_probes();
    Ok(
        render_check_with(doc, registry, root, plugins, (&plan, span), control, true)?
            .map(|(rendered, loudness)| strip_report(&rendered, loudness)),
    )
}
