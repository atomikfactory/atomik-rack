//! The graph an ARA plugin is told about, built from the document.
//!
//! [`build`] is pure: the song's audio clips that carry an ARA edit of one plugin become a
//! [`GraphSpec`] (see `atomik_plugin_ara::graph`): one region sequence per audio track that holds
//! such a clip, one audio source per source asset, one audio modification per edit and one
//! playback region per clip. The app compares the graph with the one the plugin holds and sends
//! the difference (`atomik_plugin_ara::plan`), so nothing here talks to a plugin.
//!
//! * **Identity.** A region is the clip's id, a modification the edit's id and a source the
//!   edit's persistent source number, so the ids survive a save and a load, a move to another
//!   track and an undo. A sequence is named by a stable hash of its track's device key.
//! * **Times.** A region starts in the modification where the clip's source span starts and is as
//!   long as that span, one to one with the song (a stretched clip is not stretched by the
//!   plugin); it starts in the song where the clip does. A looped clip is one region, its first
//!   repetition. All of it in frames at the project rate.
//! * **Undo.** An edit that only the undo history holds (a detach, a deleted clip) is still in
//!   the graph, deactivated: the plugin keeps what it holds for it, and an undo makes it active
//!   again with no region of its own to make first. Once the history lets go it is not in the
//!   graph any more and the plugin destroys it.
//! * **The song's time.** The musical context is the song's tempo and meter map ([`SongTempo`]),
//!   long enough for the last ARA clip and then some, in whole minutes so that moving a clip
//!   does not change it.

use atomik_core::{MeterTable, PPQ, TempoTable};
use atomik_device_sdk::PluginRef;
use atomik_model::ara::{AraEdit, AraEditId, clip_source_span};
use atomik_model::{ClipContent, DeviceKey, RackDoc};
use atomik_plugin_ara::{
    BarPoint, GraphSpec, ModificationId, ModificationSpec, RegionId, RegionSpec, SequenceId,
    SequenceSpec, SourceId, SourceSpec, TempoLookup, musical_context,
};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// How far the musical context reaches past the last ARA clip, rounded up to whole multiples of
/// this many seconds.
const CONTEXT_STEP_SECONDS: u64 = 60;

/// The song's tempo and meter maps as the host core's [`TempoLookup`].
pub(super) struct SongTempo {
    table: TempoTable,
    bars: Vec<BarPoint>,
    rate: f64,
}

impl SongTempo {
    /// The lookup of `doc`'s song.
    pub(super) fn of(doc: &RackDoc) -> Self {
        let meter: MeterTable = doc.song.meter_table();
        let bars = meter
            .segments()
            .iter()
            .map(|s| BarPoint {
                quarter: s.tick as f64 / PPQ as f64,
                numerator: u32::from(s.num),
                denominator: u32::from(s.den),
            })
            .collect();
        Self {
            table: doc.song.tempo_table(),
            bars,
            rate: f64::from(doc.sample_rate),
        }
    }
}

impl TempoLookup for SongTempo {
    fn quarter_at(&self, frame: f64) -> f64 {
        self.table.map().tick(frame, self.rate) / PPQ as f64
    }

    fn frame_at(&self, quarter: f64) -> f64 {
        self.table.map().frame(quarter * PPQ as f64, self.rate)
    }

    fn bpm_at(&self, frame: f64) -> f64 {
        let map = self.table.map();
        map.bpm(map.tick(frame, self.rate))
    }

    fn knots(&self) -> Vec<f64> {
        let map = self.table.map();
        let mut knots = Vec::new();
        for seg in self.table.segments() {
            knots.push(map.frame(seg.tick as f64, self.rate));
            if seg.end_tick != i64::MAX && (seg.end_bpm - seg.bpm).abs() > 0.0 {
                knots.push(map.frame(seg.end_tick as f64, self.rate));
            }
        }
        knots
    }

    fn bars(&self) -> Vec<BarPoint> {
        self.bars.clone()
    }
}

/// What [`build`] reads besides the document.
pub(super) struct GraphInput<'a> {
    /// The document.
    pub(super) doc: &'a RackDoc,
    /// The plugin whose graph it is.
    pub(super) plugin: &'a PluginRef,
    /// The edits that only the undo history holds, by id.
    pub(super) held: &'a BTreeMap<AraEditId, AraEdit>,
    /// The document's name, for the plugin.
    pub(super) name: &'a str,
    /// Where the file of an asset is.
    pub(super) path_of: &'a dyn Fn(&str) -> PathBuf,
}

/// The id of the region sequence of a track: a stable hash of its device key, so that the id
/// follows the track through a move and an undo.
pub(super) fn sequence_id(track: &DeviceKey) -> SequenceId {
    // FNV-1a over the key's bytes.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in track.0.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    SequenceId(hash)
}

/// The persistent id of a source: the plugin finds its data for it again after a save.
fn source_name(source: u64) -> String {
    format!("s{source}")
}

/// The persistent id of a modification.
fn modification_name(edit: AraEditId) -> String {
    format!("m{}", edit.0)
}

/// The graph of `input.plugin`'s edits. Empty (no context, no objects) when the plugin has no
/// edit in the document and none in the history.
pub(super) fn build(input: &GraphInput<'_>) -> GraphSpec {
    let doc = input.doc;
    let rate = doc.sample_rate;
    let mut g = GraphSpec {
        name: input.name.to_string(),
        ..GraphSpec::default()
    };

    // The edits: active ones first, then the ones only the history holds. A held edit whose
    // source number names another asset than an active edit's is left out (its id cannot be
    // used in this graph).
    let mut edits: Vec<(AraEditId, &AraEdit, bool)> = doc
        .ara
        .edits
        .iter()
        .filter(|(_, e)| &e.plugin == input.plugin)
        .map(|(id, e)| (*id, e, false))
        .collect();
    let active: Vec<(AraEditId, &AraEdit, bool)> = edits.clone();
    for (id, e) in input.held {
        if &e.plugin != input.plugin || doc.ara.edits.contains_key(id) {
            continue;
        }
        let clash = active
            .iter()
            .any(|(_, a, _)| a.source == e.source && a.asset != e.asset);
        if !clash {
            edits.push((*id, e, true));
        }
    }
    edits.retain(|(_, e, _)| doc.assets.contains_key(&e.asset));

    // The sources: one per source number. A source is deactivated when every edit of it is.
    for (_, e, dormant) in &edits {
        let id = SourceId(e.source);
        let Some(meta) = doc.assets.get(&e.asset) else {
            continue;
        };
        let spec = g.sources.entry(id).or_insert_with(|| SourceSpec {
            persistent: source_name(e.source),
            name: meta.original_name.clone(),
            path: (input.path_of)(&e.asset),
            frames: meta.frames,
            rate: meta.sample_rate,
            channels: meta.channels,
            dormant: true,
        });
        spec.dormant &= *dormant;
    }
    for (id, e, dormant) in &edits {
        g.modifications.insert(
            ModificationId(id.0),
            ModificationSpec {
                source: SourceId(e.source),
                persistent: modification_name(*id),
                name: e.name.clone().unwrap_or_else(|| format!("Edit {}", id.0)),
                clone_of: None,
                dormant: *dormant,
            },
        );
    }

    // The regions: the lane clips that point at an active edit of this plugin.
    let clock = doc.song.frame_clock(rate);
    let mut end_frame = 0u64;
    for (index, track) in doc.song.tracks.iter().enumerate() {
        let mut regions: Vec<(RegionId, RegionSpec)> = Vec::new();
        for lane in &track.lanes {
            for clip in &lane.clips {
                let ClipContent::Audio(audio) = &clip.content else {
                    continue;
                };
                let Some(edit_id) = audio.ara else { continue };
                let Some(edit) = doc.ara.edits.get(&edit_id) else {
                    continue;
                };
                if &edit.plugin != input.plugin {
                    continue;
                }
                let Some(meta) = doc.assets.get(&edit.asset) else {
                    continue;
                };
                let (lo, hi) = clip_source_span(&doc.song, rate, clip, audio);
                let mod_start = lo.min(meta.frames);
                let frames = hi.saturating_sub(lo).min(meta.frames - mod_start);
                if frames == 0 {
                    continue;
                }
                let play_start = clock.at(clip.start);
                end_frame = end_frame.max(play_start.saturating_add(frames));
                regions.push((
                    RegionId(clip.id.0),
                    RegionSpec {
                        modification: ModificationId(edit_id.0),
                        sequence: sequence_id(&track.device),
                        mod_start,
                        frames,
                        play_start,
                        name: clip
                            .name
                            .clone()
                            .unwrap_or_else(|| meta.original_name.clone()),
                        color: clip.color,
                    },
                ));
            }
        }
        if regions.is_empty() {
            continue;
        }
        let device = doc.resolve(&track.device);
        let id = sequence_id(&track.device);
        g.sequences.insert(
            id,
            SequenceSpec {
                name: device.map_or_else(|| track.device.0.clone(), |d| d.name.clone()),
                order: i32::try_from(index).unwrap_or(i32::MAX),
                color: device.and_then(|d| d.color),
            },
        );
        g.regions.extend(regions);
    }

    if !g.sequences.is_empty() {
        let step = u64::from(rate) * CONTEXT_STEP_SECONDS;
        let reach = end_frame.div_ceil(step.max(1)).max(1).saturating_mul(step);
        g.context = Some(musical_context(input.name, &SongTempo::of(doc), reach));
    }
    g
}

#[cfg(test)]
mod tests {
    use super::*;
    use atomik_core::PPQ;

    #[test]
    fn a_sequence_id_is_stable_and_differs_between_tracks() {
        let a = sequence_id(&DeviceKey("vocal".into()));
        assert_eq!(a, sequence_id(&DeviceKey("vocal".into())));
        assert_ne!(a, sequence_id(&DeviceKey("guitar".into())));
    }

    #[test]
    fn the_lookup_puts_a_quarter_where_the_song_does() {
        let doc = atomik_model::empty_doc();
        let lookup = SongTempo::of(&doc);
        // 120 BPM: a quarter note is half a second.
        let rate = f64::from(doc.sample_rate);
        assert!((lookup.frame_at(4.0) - 2.0 * rate).abs() < 0.01);
        assert!((lookup.quarter_at(2.0 * rate) - 4.0).abs() < 1e-9);
        assert!((lookup.bpm_at(0.0) - doc.tempo_bpm).abs() < 1e-9);
        assert_eq!(lookup.bars().len(), 1);
        assert_eq!(PPQ, 15_360);
    }
}
