//! `measure_proposal`: the numbers of a song before and after a proposal.
//!
//! The song is rendered twice offline, on a copy of it as it is and on a copy with the proposal's
//! items applied ([`atomik_render::measure`], on a worker: see
//! [`AppCore::assist_start_measure`](crate::app_core::AppCore::assist_start_measure)), over the
//! range of bars the model asked for. [`deltas`] puts the two readings side by side:
//!
//! * the master: integrated loudness, true peak, loudness range, correlation, width and the 31
//!   band levels;
//! * the strips the proposal touches (a track it changes, a device it adds or sets, the strip a
//!   device sits on): level, peak and the 31 band levels;
//! * the masking score of every pair of channels that has a touched channel in it
//!   ([`atomik_dsp::masking`], scored over the range, 0 to 1).
//!
//! The model gets [`Deltas::text`]; the proposal's card shows [`Deltas::card_lines`]. The model
//! never hears the audio, and no song is changed: both renders are of copies.
//!
//! The delta computation is a pure function of two [`Measurement`]s: a per-strip analysis that
//! reads the same numbers for the whole song can feed it as well.

use super::text::quote;
use atomik_dsp::masking::{BANDS, SILENT_DB, band_label, rank_pairs};
use atomik_dsp::spectrum::{BAND_COUNT, BAND_LABELS};
use atomik_model::DeviceKey;
use atomik_render::measure::{Measurement, StripReading};
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// The most strips a result details.
pub const MAX_STRIPS: usize = 8;
/// The most masking pairs a result lists.
pub const MAX_PAIRS: usize = 6;
/// The longest range, in seconds of song, one measurement renders (twice).
pub const MAX_SECONDS: f64 = 180.0;

/// What `measure_proposal` asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeasureQuery {
    /// The proposal (`p3`).
    pub proposal: String,
    /// The items to apply on the copy (their dependencies come with them); `None`: every item
    /// that is not in the song yet.
    pub items: Option<Vec<String>>,
    /// The first bar of the range, from 1.
    pub from_bar: u32,
    /// The last bar of the range, included.
    pub to_bar: u32,
}

/// A number before and after. `None` is a signal with nothing in it (silence) or a strip that is
/// not in that version of the song.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Change {
    /// Before the proposal.
    pub before: Option<f32>,
    /// After it.
    pub after: Option<f32>,
}

impl Change {
    /// A pair of numbers.
    pub fn new(before: Option<f32>, after: Option<f32>) -> Self {
        Self { before, after }
    }

    /// The difference, when both exist.
    pub fn delta(&self) -> Option<f32> {
        Some(self.after? - self.before?)
    }

    /// Whether the number moved by at least `step`, or appeared or went.
    pub fn moved(&self, step: f32) -> bool {
        match (self.before, self.after) {
            (Some(a), Some(b)) => (b - a).abs() >= step,
            (None, None) => false,
            _ => true,
        }
    }
}

/// The master over the range.
#[derive(Debug, Clone, PartialEq)]
pub struct MasterDeltas {
    /// Integrated loudness, LUFS.
    pub loudness: Change,
    /// True peak, dBTP.
    pub true_peak: Change,
    /// Loudness range, LU.
    pub range: Change,
    /// Correlation of left and right, -1 to 1.
    pub correlation: Change,
    /// Width, 0 to 1.
    pub width: Change,
    /// The 31 band levels, dB.
    pub bands: Vec<Change>,
}

/// One touched strip over the range.
#[derive(Debug, Clone, PartialEq)]
pub struct StripDeltas {
    /// The alias the model uses for it (`t2` for a track's channel).
    pub label: String,
    /// Its name.
    pub name: String,
    /// Level, dBFS RMS.
    pub level: Change,
    /// Peak, dBFS.
    pub peak: Change,
    /// The 31 band levels, dB.
    pub bands: Vec<Change>,
}

/// The masking score of one pair of channels.
#[derive(Debug, Clone, PartialEq)]
pub struct MaskDelta {
    /// The alias of the channel that is covered.
    pub masked: String,
    /// The alias of the channel that covers it.
    pub masker: String,
    /// The band where the clash is worst, as `63 Hz`.
    pub band: String,
    /// The score before, 0 to 1.
    pub before: f32,
    /// The score after, 0 to 1.
    pub after: f32,
}

/// Everything one measurement found.
#[derive(Debug, Clone, PartialEq)]
pub struct Deltas {
    /// The proposal (`p3`).
    pub proposal: String,
    /// The items that were applied on the copy.
    pub items: Vec<String>,
    /// The first bar of the range.
    pub from_bar: u32,
    /// The last bar of the range, included.
    pub to_bar: u32,
    /// Third-party plugins that were replaced by their stand-ins.
    pub stand_ins: usize,
    /// The master, when the song has one.
    pub master: Option<MasterDeltas>,
    /// The touched strips.
    pub strips: Vec<StripDeltas>,
    /// The masking of the pairs that have a touched channel (the worst first).
    pub masking: Vec<MaskDelta>,
    /// Touched strips that were left out of `strips` (more than [`MAX_STRIPS`]).
    pub strips_left_out: usize,
}

/// A touched strip, named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StripId {
    /// The strip's key.
    pub key: DeviceKey,
    /// The alias the model uses for it.
    pub label: String,
    /// Its name.
    pub name: String,
}

/// What a measurement is about.
#[derive(Debug, Clone, PartialEq)]
pub struct Subject {
    /// The proposal.
    pub proposal: String,
    /// The items applied.
    pub items: Vec<String>,
    /// The first bar.
    pub from_bar: u32,
    /// The last bar, included.
    pub to_bar: u32,
    /// The touched strips, at most [`MAX_STRIPS`].
    pub strips: Vec<StripId>,
    /// How many more were touched.
    pub strips_left_out: usize,
    /// The touched strips that are channels (their masking pairs are scored).
    pub channels: Vec<DeviceKey>,
    /// The alias of every strip of either version of the song, for the pairs' partners.
    pub labels: BTreeMap<DeviceKey, String>,
    /// Third-party plugins replaced by stand-ins.
    pub stand_ins: usize,
}

fn db(value: f32) -> Option<f32> {
    (value > SILENT_DB + 0.5 && value.is_finite()).then_some(value)
}

fn bands_of(before: Option<&StripReading>, after: Option<&StripReading>) -> Vec<Change> {
    let at = |r: Option<&StripReading>, i: usize| {
        r.and_then(|r| r.bands.as_ref()).and_then(|b| db(b[i]))
    };
    (0..BAND_COUNT)
        .map(|i| Change::new(at(before, i), at(after, i)))
        .collect()
}

/// The score of the pair `a`, `b` in a measurement and the band where it is worst, 0 for no clash
/// (and for a channel the measurement has no map of).
fn pair_score(m: &Measurement, a: &DeviceKey, b: &DeviceKey) -> Option<(f32, usize, bool)> {
    let map = |k: &DeviceKey| m.strip(k).and_then(|s| s.map.as_ref());
    let (x, y) = (map(a)?, map(b)?);
    Some(rank_pairs(&[x, y], 1).first().map_or((0.0, 0, false), |p| {
        (p.score / 100.0, p.worst, p.masker == 0)
    }))
}

/// Puts two measurements of the same range side by side (see the module docs).
pub fn deltas(before: &Measurement, after: &Measurement, subject: &Subject) -> Deltas {
    let master = match (before.master.as_ref(), after.master.as_ref()) {
        (None, None) => None,
        (b, a) => {
            let pick = |f: fn(&atomik_render::measure::MasterReading) -> Option<f32>| {
                Change::new(b.and_then(f), a.and_then(f))
            };
            Some(MasterDeltas {
                loudness: pick(|m| m.loudness.integrated_lufs),
                true_peak: pick(|m| m.loudness.true_peak_dbtp),
                range: pick(|m| m.loudness.range_lu),
                correlation: pick(|m| Some(m.correlation)),
                width: pick(|m| Some(m.width)),
                bands: bands_of(before.master_strip(), after.master_strip()),
            })
        }
    };
    let strips = subject
        .strips
        .iter()
        .map(|s| {
            let (b, a) = (before.strip(&s.key), after.strip(&s.key));
            StripDeltas {
                label: s.label.clone(),
                name: s.name.clone(),
                level: Change::new(b.and_then(|r| db(r.rms_db)), a.and_then(|r| db(r.rms_db))),
                peak: Change::new(b.and_then(|r| db(r.peak_db)), a.and_then(|r| db(r.peak_db))),
                bands: bands_of(b, a),
            }
        })
        .collect();
    // Every pair of channels with a touched channel in it, once.
    let mapped: Vec<&DeviceKey> = {
        let mut keys: Vec<&DeviceKey> = Vec::new();
        for m in [before, after] {
            for s in &m.strips {
                if s.map.is_some() && !keys.contains(&&s.source.key) {
                    keys.push(&s.source.key);
                }
            }
        }
        keys
    };
    let mut masking: Vec<(f32, MaskDelta)> = Vec::new();
    let mut seen: Vec<(&DeviceKey, &DeviceKey)> = Vec::new();
    for touched in subject.channels.iter().filter(|k| mapped.contains(k)) {
        for other in mapped.iter().filter(|k| **k != touched) {
            let key = if touched <= *other {
                (touched, *other)
            } else {
                (*other, touched)
            };
            if seen.contains(&key) {
                continue;
            }
            seen.push(key);
            let b = pair_score(before, key.0, key.1);
            let a = pair_score(after, key.0, key.1);
            let (bs, as_) = (b.map_or(0.0, |x| x.0), a.map_or(0.0, |x| x.0));
            let Some((score, worst, first_covers)) = (match (b, a) {
                (Some(b), Some(a)) => Some(if a.0 >= b.0 { a } else { b }),
                (Some(x), None) | (None, Some(x)) => Some(x),
                (None, None) => None,
            }) else {
                continue;
            };
            if score <= 0.0 {
                continue;
            }
            let name = |k: &DeviceKey| {
                subject
                    .labels
                    .get(k)
                    .cloned()
                    .unwrap_or_else(|| k.0.clone())
            };
            let (masker, masked) = if first_covers {
                (key.0, key.1)
            } else {
                (key.1, key.0)
            };
            masking.push((
                bs.max(as_),
                MaskDelta {
                    masked: name(masked),
                    masker: name(masker),
                    band: band_label(worst.min(BANDS - 1)),
                    before: bs,
                    after: as_,
                },
            ));
        }
    }
    masking.sort_by(|x, y| {
        y.0.total_cmp(&x.0)
            .then_with(|| (&x.1.masked, &x.1.masker).cmp(&(&y.1.masked, &y.1.masker)))
    });
    masking.truncate(MAX_PAIRS);
    Deltas {
        proposal: subject.proposal.clone(),
        items: subject.items.clone(),
        from_bar: subject.from_bar,
        to_bar: subject.to_bar,
        stand_ins: subject.stand_ins,
        master,
        strips,
        masking: masking.into_iter().map(|(_, m)| m).collect(),
        strips_left_out: subject.strips_left_out,
    }
}

fn num(v: Option<f32>, places: usize) -> String {
    v.map_or_else(|| "silent".to_owned(), |v| format!("{v:.places$}"))
}

fn arrow(c: &Change, places: usize) -> String {
    format!("{} -> {}", num(c.before, places), num(c.after, places))
}

fn signed(c: &Change) -> String {
    c.delta()
        .map_or_else(|| "n/a".to_owned(), |d| format!("{d:+.1}"))
}

fn band_changes(out: &mut String, bands: &[Change]) {
    let mut first = true;
    for (label, c) in BAND_LABELS.iter().zip(bands) {
        if c.before.is_none() && c.after.is_none() {
            continue;
        }
        if !first {
            out.push(' ');
        }
        first = false;
        let _ = write!(out, "{label}:{}", signed(c));
    }
    if first {
        out.push_str("none");
    }
}

impl Deltas {
    /// What the model reads: one line per number group, deltas and the before and after of what
    /// matters (see the tool's description).
    pub fn text(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(
            out,
            "MEASURED {} bars {}-{} items {}: an offline render of a copy of the song before and after the items; the song itself is unchanged and the user has heard nothing",
            self.proposal,
            self.from_bar,
            self.to_bar,
            self.items.join(",")
        );
        if self.stand_ins > 0 {
            let _ = writeln!(
                out,
                "NOTE {} third-party plugin(s) were replaced by silent or dry stand-ins in both renders: their sound is not in these numbers",
                self.stand_ins
            );
        }
        match &self.master {
            None => out.push_str("MASTER none: the song has no master section\n"),
            Some(m) => {
                let _ = writeln!(
                    out,
                    "MASTER I={} LUFS ({}) TP={} dBTP LRA={} LU corr={} width={}",
                    arrow(&m.loudness, 1),
                    signed(&m.loudness),
                    arrow(&m.true_peak, 1),
                    arrow(&m.range, 1),
                    arrow(&m.correlation, 2),
                    arrow(&m.width, 2),
                );
                out.push_str("MASTER bands dB change (Hz:change): ");
                band_changes(&mut out, &m.bands);
                out.push('\n');
            }
        }
        for s in &self.strips {
            let _ = writeln!(
                out,
                "STRIP {} {} rms={} dB ({}) peak={} dBFS",
                s.label,
                quote(&s.name),
                arrow(&s.level, 1),
                signed(&s.level),
                arrow(&s.peak, 1),
            );
            let _ = write!(out, "STRIP {} bands dB change (Hz:change): ", s.label);
            band_changes(&mut out, &s.bands);
            out.push('\n');
        }
        if self.strips_left_out > 0 {
            let _ = writeln!(
                out,
                "+{} more touched strips not detailed",
                self.strips_left_out
            );
        }
        if self.masking.is_empty() {
            out.push_str("MASK none: no pair with a touched channel masks (score under 0.02) before or after\n");
        }
        for p in &self.masking {
            let _ = writeln!(
                out,
                "MASK {}<-{} {} score {:.2} -> {:.2}",
                p.masked, p.masker, p.band, p.before, p.after
            );
        }
        out
    }

    /// The short lines of the proposal's card, in the language of the interface: the range, the
    /// master's loudness and peak when they moved, the strips whose level moved and the masking
    /// pairs. A card with nothing that moved says so.
    pub fn card_lines(&self) -> Vec<String> {
        use atomik_ui::i18n::{t, tf};
        let from = self.from_bar.to_string();
        let to = self.to_bar.to_string();
        let mut lines = vec![tf("bars {from}-{to}", &[("from", &from), ("to", &to)])];
        let mut moved = false;
        let pair = |c: &Change, places: usize| (num(c.before, places), num(c.after, places));
        if let Some(m) = &self.master {
            if m.loudness.moved(0.05) {
                moved = true;
                let (a, b) = pair(&m.loudness, 1);
                lines.push(tf(
                    "master {from} -> {to} LUFS",
                    &[("from", &a), ("to", &b)],
                ));
            }
            if m.true_peak.moved(0.05) {
                moved = true;
                let (a, b) = pair(&m.true_peak, 1);
                lines.push(tf(
                    "true peak {from} -> {to} dBTP",
                    &[("from", &a), ("to", &b)],
                ));
            }
            if m.width.moved(0.02) {
                moved = true;
                let (a, b) = pair(&m.width, 2);
                lines.push(tf("width {from} -> {to}", &[("from", &a), ("to", &b)]));
            }
        }
        for s in self.strips.iter().take(4) {
            if s.level.moved(0.05) {
                moved = true;
                let (a, b) = pair(&s.level, 1);
                lines.push(tf(
                    "level {strip} {from} -> {to} dB",
                    &[("strip", &s.label), ("from", &a), ("to", &b)],
                ));
            }
        }
        for p in self.masking.iter().take(4) {
            moved = true;
            let pair_name = format!("{}<-{}", p.masked, p.masker);
            lines.push(tf(
                "masking {pair} {from} -> {to}",
                &[
                    ("pair", &pair_name),
                    ("from", &format!("{:.2}", p.before)),
                    ("to", &format!("{:.2}", p.after)),
                ],
            ));
        }
        if !moved {
            lines.push(t("no change in the numbers").to_owned());
        }
        lines
    }
}
