//! Warped audio clips: rendering a [`WarpJob`] into a buffer the engine plays like any asset.
//!
//! A warped clip does not play its asset: the engine reads a **rendered buffer** that holds the
//! clip's whole span (the stretch and the pitch shift of [`atomik_dsp::stretch`] through the
//! clip's time map), so the audio thread does nothing new, it plays a [`SongAsset::Memory`]
//! like any other. [`render_warp`] makes one buffer; [`render_warps`] makes every buffer a
//! document needs, which is what a bounce does before it builds the song (so a bounce never
//! plays a clip dry and never depends on timing, and the same project always gives the same
//! bits). The app renders the same jobs on a background worker and builds the song from what
//! is ready ([`crate::project::song_input_with_warps`]); a clip whose buffer is not ready plays
//! its asset in real time until the worker is done.
//!
//! A clip's pitch edits (the Vocal mode of the audio clip editor) are part of its job: the render
//! applies them to the asset span first ([`atomik_dsp::stretch::psola`]), then the time map, so a
//! clip with edits is rendered even with warp off (through the 1:1 map).
//!
//! A [`WarpStore`] maps [`WarpJob::key`] to the finished buffer.

use atomik_dsp::stretch::psola::{NoteShift, shift_notes};
use atomik_dsp::stretch::{StretchMode, StretchParams, TimeMap, pitch_ratio_for_cents, stretch};
use atomik_engine::SongAsset;
use atomik_model::{RackDoc, WarpJob, WarpMode};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Finished warp buffers by [`WarpJob::key`].
pub type WarpStore = BTreeMap<u64, SongAsset>;

/// The pool key of a warp buffer in `SongInput::assets` bookkeeping.
pub fn pool_key(key: u64) -> String {
    format!("warp:{key:016x}")
}

/// Frames a buffer of `job` holds, per channel pair, as 4-byte floats: what the app counts
/// against its cache budget.
pub fn job_bytes(job: &WarpJob, channels: u16) -> u64 {
    job.frames * u64::from(channels.clamp(1, 2)) * 4
}

fn stretch_mode(mode: WarpMode) -> StretchMode {
    match mode {
        WarpMode::Repitch => StretchMode::Repitch,
        WarpMode::Beats => StretchMode::Beats,
        WarpMode::Tonal => StretchMode::Tonal,
    }
}

/// Reads the frames `[first, end)` of `asset` (one or two channels), zero padded past the
/// asset's end.
fn read_span(asset: &SongAsset, first: u64, end: u64) -> Vec<Vec<f32>> {
    let want = (end - first) as usize;
    let channels = usize::from(asset.channels().clamp(1, 2));
    let mut out: Vec<Vec<f32>> = (0..channels).map(|_| vec![0.0; want]).collect();
    match asset {
        SongAsset::Memory { data, frames, .. } => {
            let hi = end.min(*frames);
            if hi > first {
                let n = (hi - first) as usize;
                for (o, ch) in out.iter_mut().zip(data.iter()) {
                    o[..n].copy_from_slice(&ch[first as usize..hi as usize]);
                }
            }
        }
        SongAsset::Stream { frames, source, .. } => {
            let hi = end.min(*frames);
            if hi > first {
                // The reader fills one `Vec` per channel of the asset; the first two are used.
                let n = (hi - first) as usize;
                let mut buf: Vec<Vec<f32>> = (0..asset.channels()).map(|_| vec![0.0; n]).collect();
                let got = source.read(first, &mut buf).min(n);
                for (o, b) in out.iter_mut().zip(&buf) {
                    o[..got].copy_from_slice(&b[..got]);
                }
            }
        }
    }
    out
}

/// Renders the buffer of `job` from `asset`: `job.frames` frames, as many channels as the
/// asset has up to two. `None` when `cancel` returned true (nothing is kept).
///
/// Only the span of the asset the time map reads (plus a margin) is loaded, so a streamed asset
/// is read once through its source and a long asset costs only what the clip uses.
pub fn render_warp(
    job: &WarpJob,
    asset: &SongAsset,
    cancel: &dyn Fn() -> bool,
) -> Option<SongAsset> {
    let frames = usize::try_from(job.frames).ok()?;
    let (first, end) = job.source_span();
    let end = end.min(asset.frames().max(first));
    let mut source = read_span(asset, first, end);
    if !job.pitch.is_empty() {
        // The pitch edits are pinned to the asset: applied to the span before the time map, so
        // the stretch then runs on the corrected audio.
        let shifts: Vec<NoteShift> = job
            .pitch
            .iter()
            .filter(|e| e.src_end > first && e.src_start < end)
            .map(|e| NoteShift {
                start: e.src_start.saturating_sub(first),
                end: e.src_end.min(end) - first,
                shift_cents: e.shift_cents,
                drift: f32::from(e.drift) / 100.0,
                vibrato_keep: e.vibrato_keep,
            })
            .collect();
        let refs: Vec<&[f32]> = source.iter().map(Vec::as_slice).collect();
        source = shift_notes(&refs, job.sample_rate, &shifts, cancel)?;
    }
    let channels = source.len();
    let knots: Vec<(f64, f64)> = job
        .knots
        .iter()
        .map(|&(out, src)| (out, src - first as f64))
        .collect();
    let rendered = match TimeMap::new(&knots) {
        Some(map) if !source.is_empty() && frames > 0 => {
            let refs: Vec<&[f32]> = source.iter().map(Vec::as_slice).collect();
            let params = StretchParams {
                keep_formants: job.keep_formants,
                formant_ratio: pitch_ratio_for_cents(job.formant_cents),
                link_stereo: job.link_stereo,
                ..StretchParams::new(
                    stretch_mode(job.mode),
                    pitch_ratio_for_cents(job.transpose_cents),
                    job.sample_rate,
                )
            };
            stretch(&refs, &map, frames, &params, cancel)?
        }
        _ => vec![vec![0.0; frames]; channels.max(1)],
    };
    let mut rendered = rendered;
    if job.reverse {
        // A reversed clip plays the stretched span backwards: turn the buffer around once here
        // so the engine reads it forward like any other.
        for channel in &mut rendered {
            channel.reverse();
        }
    }
    let data: Arc<[Vec<f32>]> = rendered.into();
    Some(SongAsset::memory(data))
}

/// Renders every warp job of `doc` (see [`atomik_model::warp_jobs`]) whose asset is in `assets`. A job whose
/// asset is missing is left out (its clip plays what a missing asset plays: nothing). Blocks
/// until all are done: the bounce path.
pub fn render_warps(doc: &RackDoc, assets: &BTreeMap<String, SongAsset>) -> WarpStore {
    render_warps_with(doc, &doc.ara, assets)
}

/// [`render_warps`] for the ARA data `ara` in place of the document's (see
/// [`crate::ara_live::AraLive::overlay`]); `assets` then holds the live buffers too.
pub fn render_warps_with(
    doc: &RackDoc,
    ara: &atomik_model::AraDoc,
    assets: &BTreeMap<String, SongAsset>,
) -> WarpStore {
    let mut store = WarpStore::new();
    for (key, job) in atomik_model::warp_jobs_with(doc, ara) {
        let Some(asset) = assets.get(&job.asset) else {
            continue;
        };
        if let Some(buffer) = render_warp(&job, asset, &|| false) {
            store.insert(key, buffer);
        }
    }
    store
}
