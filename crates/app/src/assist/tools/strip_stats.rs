//! The `strip_stats` tool: per-strip numbers and the masking matrix, from the same stem render
//! Check Mix does ([`atomik_render::strip_stats`]). Numbers only, aliases only.
//!
//! It is an analysis like the others (see `analysis.rs`): it runs on a worker over a copy of the
//! song, counts against the request's analyses, reads the song as the proposals see it and changes
//! nothing.
//!
//! # Result format
//!
//! ```text
//! MIX range=bars 25-40 master: I=-9.8 LUFS LRA=4.1 LU TP=-0.3 dBTP PLR=9.5 corr=0.82 width=0.41
//! STRIP t1 rms=-14.2 crest=15.1 width=0.20 corr=0.95 lowmono=-0.2dB bands(dB rel master): 40:+3 63:+5 100:+2 ... 10k:-1
//! STRIP t2 rms=-15.0 crest=8.3 width=0.05 corr=1.00 lowmono=0.0dB bands(dB rel master): 40:+1 ...
//! MASK t2<-t1 63-125Hz score=0.71 at bars 25-28,33-36
//! ```
//!
//! `rms` is dBFS over the stretches that are not silent, `crest` is peak over rms in dB, `width`
//! is 0 for mono and 1 for opposite polarity, `corr` is the left-right correlation, `lowmono` is
//! what a mono playback does to the low end (negative: it loses that much). Bands are the third
//! octaves the Masking Map reads (40 Hz to 16 kHz); a band the strip has no content in is left
//! out. In `MASK a<-b` the track after `<-` covers the one before it; `score` is 0 to 1. A track is
//! `tN`; an FX return is the alias of its effect.
//!
//! # Size
//!
//! The result stays within [`TOKEN_BUDGET`](crate::assist::summary::TOKEN_BUDGET) tokens (the
//! summary's budget, bytes / 4). A song with many strips gets its bands thinned to octaves; if
//! that is not enough the quietest strips are left out and the result says how many.

use super::analysis::{
    RangeArg, alias_schema, opt, parse, plan, range_schema, span_of, view, wrong,
};
use super::{AssistHost, Call, Plan, Tool};
use crate::assist::analysis::{Output, Spec, StripAnalysis};
use crate::assist::summary::TOKEN_BUDGET;
use atomik_dsp::masking::{BANDS, BandMap, PairScore, SILENT_DB, band_centre};
use atomik_model::DeviceKey;
use atomik_model::StemKind;
use atomik_render::loudness::LoudnessReport;
use atomik_render::strip_stats::{MAX_PAIRS, StripReport, StripRow};
use serde::Deserialize;
use serde_json::{Value, json};
use std::fmt::Write as _;

/// The most pairs listed when `top` is not given.
const DEFAULT_TOP: usize = 8;
/// The most strips a request may name.
const MAX_NAMED: usize = 48;
/// The most time ranges a MASK line lists.
const MAX_RANGES: usize = 4;

/// The names of the bands, as engineers write them.
const BAND_NAMES: [&str; BANDS] = [
    "40", "50", "63", "80", "100", "125", "160", "200", "250", "315", "400", "500", "630", "800",
    "1k", "1.25k", "1.6k", "2k", "2.5k", "3.15k", "4k", "5k", "6.3k", "8k", "10k", "12.5k", "16k",
];

/// The strip stats tool.
pub fn tools() -> Vec<Tool> {
    vec![Tool::analysis(
        "strip_stats",
        "Per-strip numbers for a range of bars, from the same render Check Mix does, and the masking matrix: one `MIX` line for the master (loudness, true peak, PLR, correlation, width), one `STRIP t1 rms=-14.2 crest=15.1 width=0.20 corr=0.95 lowmono=-0.2dB bands(dB rel master): 40:+3 63:+5 ...` line per track and FX return (level, crest factor = peak over level, stereo width 0 mono to 1 opposite polarity, left-right correlation, what a mono playback does to the low end, the strip's third-octave bands in dB against the master's in the same band, bands with no content left out), and `MASK t2<-t1 63-125Hz score=0.71 at bars 25-28,33-36` lines for the worst pairs (the track after `<-` covers the one before it; score 0 to 1; the bars where it happens). Use it for questions about balance, muddiness, width and low end (\"why is my low end muddy?\"). `tracks` limits the strips to those tracks and the pairs to those that involve one of them. The result is at most 3000 tokens: with many strips the bands thin to octaves, then the quietest strips are left out and the result says so. Pairs carry no finding ids: for a fix ask `masking`. Counts as one of the 8 analyses of a request.",
        "Read the strip stats",
        json!({
            "type": "object",
            "properties": {
                "range": range_schema(),
                "tracks": {
                    "type": "array",
                    "items": alias_schema("t", "a track (alias)"),
                    "minItems": 1,
                    "maxItems": MAX_NAMED,
                    "uniqueItems": true,
                    "description": "only these tracks' strips, and the pairs that involve one of them (all tracks and the FX returns when missing)"
                },
                "top": {"type": "integer", "minimum": 1, "maximum": MAX_PAIRS, "description": "how many pairs of the matrix to list (8 when missing)"}
            },
            "additionalProperties": false
        }),
        plan_strips,
        report_strips,
    )]
}

fn plan_strips(host: &mut dyn AssistHost, _: &Call<'_>, args: &Value) -> Result<Plan, String> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct A {
        #[serde(default)]
        range: Option<RangeArg>,
        #[serde(default)]
        tracks: Option<Vec<String>>,
        #[serde(default)]
        top: Option<usize>,
    }
    let a: A = parse(args)?;
    if a.top.is_some_and(|t| !(1..=MAX_PAIRS).contains(&t)) {
        return Err(format!("top must be 1 to {MAX_PAIRS}"));
    }
    host.sync_aliases();
    let mut tracks: Vec<DeviceKey> = Vec::new();
    for alias in a.tracks.iter().flatten() {
        let track = host
            .aliases()
            .track(alias)
            .map_err(|e| e.to_string())?
            .clone();
        let (rack, _) = host.base();
        let channel = rack
            .console
            .channel_of(&track)
            .map(|c| c.channel.clone())
            .ok_or_else(|| format!("`{alias}` has no mixer channel to measure"))?;
        tracks.push(channel);
    }
    let span = span_of(host, a.range)?;
    plan(
        Spec::StripStats {
            span,
            tracks,
            top: a.top.unwrap_or(DEFAULT_TOP),
        },
        args,
    )
}

/// How much of the spectrum a STRIP line carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Detail {
    /// Every third-octave band that has content.
    Full,
    /// One band in three (the octaves).
    Octaves,
    /// No bands.
    None,
}

/// A dB value as the lines write it: `+3`, `-1`, `0`.
fn signed(db: f32) -> String {
    let r = db.round() as i32;
    if r == 0 {
        "0".to_owned()
    } else {
        format!("{r:+}")
    }
}

fn bands_text(row: &StripRow, detail: Detail) -> String {
    let step = match detail {
        Detail::Full => 1,
        Detail::Octaves => 3,
        Detail::None => return String::new(),
    };
    let cells: Vec<String> = (0..BANDS)
        .step_by(step)
        .filter(|&b| row.bands[b] > SILENT_DB)
        .map(|b| format!("{}:{}", BAND_NAMES[b], signed(row.bands[b])))
        .collect();
    if cells.is_empty() {
        " bands(dB rel master): -".to_owned()
    } else {
        format!(" bands(dB rel master): {}", cells.join(" "))
    }
}

/// The STRIP line of a strip named `name`.
fn strip_line(name: &str, row: &StripRow, detail: Detail) -> String {
    let kind = if row.kind == StemKind::Return {
        " return"
    } else {
        ""
    };
    if !row.audible() {
        return format!("STRIP {name}{kind} silent\n");
    }
    let lost = if row.low_lost_db < 0.05 {
        0.0
    } else {
        -row.low_lost_db
    };
    format!(
        "STRIP {name}{kind} rms={:.1} crest={:.1} width={:.2} corr={:.2} lowmono={lost:.1}dB{}\n",
        row.rms_db,
        row.crest_db,
        row.width,
        row.correlation,
        bands_text(row, detail)
    )
}

/// The MIX line.
fn mix_line(range: &str, master: Option<&StripRow>, loud: Option<&LoudnessReport>) -> String {
    let Some(m) = master else {
        return format!("MIX range={range} master: none (the song has no master)\n");
    };
    let l = loud.copied().unwrap_or_default();
    let plr = l.true_peak_dbtp.zip(l.integrated_lufs).map(|(p, i)| p - i);
    format!(
        "MIX range={range} master: I={} LUFS LRA={} LU TP={} dBTP PLR={} corr={:.2} width={:.2}\n",
        opt(l.integrated_lufs, 1),
        opt(l.range_lu, 1),
        opt(l.true_peak_dbtp, 1),
        opt(plr, 1),
        m.correlation,
        m.width
    )
}

/// `63-125Hz`, `2-4kHz`, `800Hz-1.6kHz`, `100Hz`: the bands a pair clashes in.
fn zone_text(pair: &PairScore) -> String {
    let zone = pair.zone();
    let first = zone.iter().position(|z| *z).unwrap_or(pair.worst);
    let last = zone.iter().rposition(|z| *z).unwrap_or(pair.worst);
    let unit = |b: usize| {
        if band_centre(b) >= 1_000.0 {
            "kHz"
        } else {
            "Hz"
        }
    };
    let num = |b: usize| BAND_NAMES[b].trim_end_matches('k').to_owned();
    if first == last {
        format!("{}{}", num(first), unit(first))
    } else if unit(first) == unit(last) {
        format!("{}-{}{}", num(first), num(last), unit(last))
    } else {
        format!("{}{}-{}{}", num(first), unit(first), num(last), unit(last))
    }
}

/// The MASK line of a pair.
fn mask_line(
    v: &super::analysis::View,
    report: &StripReport,
    (from_frame, end_tick): (u64, i64),
    p: &PairScore,
) -> String {
    let mut bars: Vec<String> = Vec::new();
    let clock = v.rack.song.frame_clock(v.rack.sample_rate);
    for &(a, b) in p.ranges.iter().take(MAX_RANGES) {
        let tick = |block: usize| {
            // The last block reads past the range by up to a hop: it ends with the range.
            clock
                .tick_at(from_frame + BandMap::block_start(block))
                .clamp(0, end_tick)
        };
        bars.push(
            v.bars(tick(a), tick(b).max(tick(a) + 1))
                .replace("bars ", "")
                .replace("bar ", ""),
        );
    }
    let more = p.ranges.len().saturating_sub(MAX_RANGES);
    format!(
        "MASK {}<-{} {} score={:.2} at bars {}{}\n",
        v.strip(&report.strips[p.masked].key),
        v.strip(&report.strips[p.masker].key),
        zone_text(p),
        p.score / 100.0,
        if bars.is_empty() {
            "-".to_owned()
        } else {
            bars.join(",")
        },
        if more > 0 {
            format!(" (+{more} more)")
        } else {
            String::new()
        }
    )
}

fn report_strips(host: &mut dyn AssistHost, plan: &Plan, out: Output) -> Result<String, String> {
    let (
        Output::Strips(StripAnalysis {
            from_frame, report, ..
        }),
        Spec::StripStats { span, tracks, top },
    ) = (out, &plan.spec)
    else {
        return Err(wrong("strip_stats"));
    };
    let v = view(host);
    let listed = |row: &StripRow| tracks.is_empty() || tracks.contains(&row.key);
    let shown: Vec<&StripRow> = report.strips.iter().filter(|r| listed(r)).collect();
    let pairs: Vec<&PairScore> = report
        .pairs
        .iter()
        .filter(|p| {
            tracks.is_empty()
                || tracks.contains(&report.strips[p.masker].key)
                || tracks.contains(&report.strips[p.masked].key)
        })
        .take(*top)
        .collect();
    let mut tail = String::new();
    for p in &pairs {
        tail.push_str(&mask_line(&v, &report, (from_frame, span.end), p));
    }
    if pairs.is_empty() {
        tail.push_str("NO MASKING: no track covers another in this range\n");
    }
    if let Some(note) = v.stand_in_note() {
        tail.push_str(&note);
        tail.push('\n');
    }
    let head = mix_line(
        &span.label(),
        report.master.as_ref(),
        report.loudness.as_ref(),
    );
    let text = fit(
        &head,
        &tail,
        &shown
            .iter()
            .map(|r| (v.strip(&r.key), *r))
            .collect::<Vec<_>>(),
        TOKEN_BUDGET * 4,
    );
    Ok(text)
}

/// The result within `budget` bytes: the strips with every band, else with the octaves only, else
/// with none, else the loudest strips that fit and a note of how many were left out.
fn fit(head: &str, tail: &str, strips: &[(String, &StripRow)], budget: usize) -> String {
    let build = |detail: Detail, keep: &[bool]| {
        let mut text = head.to_owned();
        for (name, row) in strips.iter().zip(keep).filter(|(_, k)| **k).map(|(s, _)| s) {
            text.push_str(&strip_line(name, row, detail));
        }
        text
    };
    let all = vec![true; strips.len()];
    for detail in [Detail::Full, Detail::Octaves, Detail::None] {
        let text = build(detail, &all);
        if text.len() + tail.len() <= budget {
            return text + tail;
        }
    }
    // Still too long: keep the loudest strips that fit, and say how many are not shown.
    let mut order: Vec<usize> = (0..strips.len()).collect();
    order.sort_by(|&a, &b| {
        strips[b]
            .1
            .rms_db
            .total_cmp(&strips[a].1.rms_db)
            .then(a.cmp(&b))
    });
    let note_room = 160;
    let mut room = budget.saturating_sub(head.len() + tail.len() + note_room);
    let mut keep = vec![false; strips.len()];
    for i in order {
        let line = strip_line(&strips[i].0, strips[i].1, Detail::None).len();
        if line > room {
            break;
        }
        room -= line;
        keep[i] = true;
    }
    let left_out = keep.iter().filter(|k| !**k).count();
    let mut text = build(Detail::None, &keep);
    let _ = writeln!(
        text,
        "NOTE {left_out} quieter strip(s) left out and the bands dropped to keep the result within {TOKEN_BUDGET} tokens: name the strips you want in `tracks`"
    );
    text + tail
}

#[cfg(test)]
mod tests {
    use super::*;
    use atomik_dsp::masking::band_of;

    fn row(rms: f32) -> StripRow {
        StripRow {
            key: DeviceKey("k".into()),
            kind: StemKind::Channel,
            rms_db: rms,
            peak_db: rms + 6.0,
            crest_db: 6.0,
            width: 0.2,
            correlation: 0.9,
            low_lost_db: 0.0,
            bands: [3.0; BANDS],
        }
    }

    #[test]
    fn the_band_names_are_the_third_octaves_of_the_map() {
        for (b, name) in BAND_NAMES.iter().enumerate() {
            let hz: f32 = match name.strip_suffix('k') {
                Some(k) => k.parse::<f32>().unwrap() * 1000.0,
                None => name.parse().unwrap(),
            };
            let centre = band_centre(b);
            assert!((hz / centre - 1.0).abs() < 0.04, "{name} vs {centre}");
            assert_eq!(band_of(hz), b);
        }
    }

    #[test]
    fn a_strip_line_has_the_documented_fields() {
        let mut r = row(-14.2);
        r.bands = [SILENT_DB; BANDS];
        r.bands[0] = 3.2;
        r.bands[2] = 4.6;
        r.low_lost_db = 0.2;
        let line = strip_line("t1", &r, Detail::Full);
        assert_eq!(
            line,
            "STRIP t1 rms=-14.2 crest=6.0 width=0.20 corr=0.90 lowmono=-0.2dB bands(dB rel master): 40:+3 63:+5\n"
        );
        assert_eq!(
            strip_line("t2", &row(SILENT_DB), Detail::Full),
            "STRIP t2 silent\n"
        );
        let octaves = strip_line("t1", &row(-10.0), Detail::Octaves);
        assert_eq!(
            octaves
                .split("master): ")
                .nth(1)
                .unwrap()
                .matches(':')
                .count(),
            9,
            "{octaves}"
        );
        assert!(!strip_line("t1", &row(-10.0), Detail::None).contains("bands"));
    }

    #[test]
    fn a_long_song_is_thinned_and_then_cut_to_the_budget() {
        let strips: Vec<(String, StripRow)> = (0..60)
            .map(|i| (format!("t{}", i + 1), row(-30.0 + i as f32 * 0.1)))
            .collect();
        let refs: Vec<(String, &StripRow)> = strips.iter().map(|(n, r)| (n.clone(), r)).collect();
        let head = "MIX range=bars 1-8 master: none\n";
        let tail = "MASK t2<-t1 63-125Hz score=0.71 at bars 1-2\n";
        let budget = TOKEN_BUDGET * 4;
        let few = fit(head, tail, &refs[..8], budget);
        assert!(few.contains("40:+3") && few.matches("STRIP").count() == 8);
        let many = fit(head, tail, &refs, budget);
        assert!(many.len() <= budget, "{}", many.len());
        assert_eq!(many.matches("STRIP").count(), 60, "thinned, not cut");
        assert!(!many.contains("40:+3 50:+3"), "the bands are octaves now");
        let tight = fit(head, tail, &refs, 1_500);
        assert!(tight.len() <= 1_500, "{}", tight.len());
        assert!(tight.contains("left out") && tight.ends_with(tail));
        assert!(
            tight.contains("STRIP t60 "),
            "the loudest strips are the ones kept: {tight}"
        );
    }
}
