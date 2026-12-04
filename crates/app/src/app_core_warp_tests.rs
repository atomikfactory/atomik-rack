//! Warp in the app core: the buffer cache (a worker renders, the song is submitted again with the
//! buffer, stale buffers go) and the commands that read the samples. The fixtures are procedural
//! files in temporary folders.

use super::*;
use crate::import_warp::WarpImports;
use crate::sink::{RecordingSink, SinkCall};
use atomik_audio_file::{AudioData, write_wav_f32};
use atomik_core::PPQ;
use atomik_model::{
    AudioClipContent, ClipContent, StepResolution, WarpMode, WarpSettings, empty_doc,
};
use atomik_ui::{ImportTarget, WarpValues};
use std::sync::atomic::{AtomicU64, Ordering};

struct Tmp(PathBuf);

impl Tmp {
    fn new(tag: &str) -> Self {
        static N: AtomicU64 = AtomicU64::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("atomik-app-warp-{tag}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn core() -> AppCore<RecordingSink> {
    let mut c = AppCore::with_doc(RecordingSink::new(), empty_doc(), None);
    // These tests warp by hand: the files they import stay as they are.
    c.set_warp_imports(WarpImports::Off);
    c.sink_mut().take();
    c
}

/// A mono file of `frames` frames: `value(i)`.
fn wav(dir: &Tmp, name: &str, frames: usize, value: impl Fn(usize) -> f32) -> PathBuf {
    let data: Vec<f32> = (0..frames).map(value).collect();
    let path = dir.0.join(name);
    write_wav_f32(&path, &AudioData::new(48_000, vec![data]).unwrap()).unwrap();
    path
}

/// A noise burst of 2000 frames every `period` frames, starting at `first` (deterministic).
fn clicks(period: usize, first: usize) -> impl Fn(usize) -> f32 {
    move |i| {
        if i < first || (i - first) % period >= 2_000 {
            return 0.0;
        }
        let k = ((i - first) % period) as u32;
        let mut x = k.wrapping_mul(2_654_435_761).wrapping_add(12_345);
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        ((x >> 8) as f32 / 8_388_608.0 - 1.0) * 0.8 * (-(k as f32) / 400.0).exp()
    }
}

fn import(c: &mut AppCore<RecordingSink>, paths: &[PathBuf]) -> Vec<ClipId> {
    c.import_audio(paths.to_vec(), ImportTarget::NewTracks, 0);
    c.wait_background();
    assert!(c.last_rejection().is_none(), "{:?}", c.last_rejection());
    c.doc()
        .song
        .tracks
        .iter()
        .flat_map(|t| t.lanes.iter().flat_map(|l| l.clips.iter().map(|c| c.id)))
        .collect()
}

fn audio(c: &AppCore<RecordingSink>, id: ClipId) -> AudioClipContent {
    match &c.doc().song.clip(id).unwrap().2.content {
        ClipContent::Audio(a) => a.clone(),
        _ => panic!("not audio"),
    }
}

fn select(c: &mut AppCore<RecordingSink>, ids: &[ClipId]) {
    c.arrangement_mut().set_selected_clips(ids);
}

fn values(enabled: bool, mode: WarpMode, bpm_tenths: u32, st: i32) -> WarpValues {
    WarpValues {
        enabled,
        mode,
        bpm_tenths,
        semitones: st,
        cents: 0,
        scale_pct: 100,
    }
}

/// The last song the sink was given.
fn last_song(c: &mut AppCore<RecordingSink>) -> Option<atomik_engine::SongInput> {
    c.sink_mut()
        .take()
        .into_iter()
        .rev()
        .find_map(|call| match call {
            SinkCall::Song(input) => Some(input),
            _ => None,
        })
}

#[test]
fn applying_the_panel_sets_every_selected_clip_in_one_undo_step() {
    let t = Tmp::new("apply");
    let (a, b) = (
        wav(&t, "a.wav", 48_000, clicks(24_000, 0)),
        wav(&t, "b.wav", 48_000, clicks(12_000, 0)),
    );
    let mut c = core();
    let ids = import(&mut c, &[a, b]);
    select(&mut c, &ids);
    let before = c.doc().clone();
    c.apply_warp(&values(true, WarpMode::Tonal, 905, 3));
    c.wait_background();
    assert!(c.last_rejection().is_none(), "{:?}", c.last_rejection());
    for id in &ids {
        let w = audio(&c, *id).warp;
        assert!(w.enabled && w.mode == WarpMode::Tonal && w.transpose_cents == 300);
        assert!((w.source_bpm - 90.5).abs() < 1e-9);
    }
    c.undo();
    assert_eq!(c.doc(), &before);
    // Nothing selected, nothing to do.
    select(&mut c, &[]);
    c.apply_warp(&values(true, WarpMode::Beats, 1200, 0));
    assert!(c.last_rejection().unwrap().contains("Select"));
}

#[test]
fn a_reversed_clip_is_warped_and_keeps_playing_backwards() {
    let t = Tmp::new("reversed");
    let a = wav(&t, "a.wav", 48_000, clicks(24_000, 0));
    let mut c = core();
    let ids = import(&mut c, &[a]);
    let clip = c.doc().song.clip(ids[0]).unwrap().2.clone();
    let mut content = audio(&c, ids[0]);
    content.reverse = true;
    c.apply_command(Command::Song(SongCommand::SetAudioClip {
        id: ids[0],
        start: clip.start,
        length: clip.length,
        muted: false,
        content,
        merge: None,
    }))
    .unwrap();
    select(&mut c, &ids);
    c.apply_warp(&values(true, WarpMode::Beats, 1200, 0));
    let a = audio(&c, ids[0]);
    assert!(a.reverse && a.warp.enabled && a.warp.transpose_cents == 0);
    // Reversing it again keeps the warp.
    select(&mut c, &ids);
    c.apply_warp(&values(true, WarpMode::Tonal, 1200, 3));
    assert!(audio(&c, ids[0]).warp.transpose_cents == 300);
    assert!(c.undo());
    assert!(c.undo());
    assert!(!audio(&c, ids[0]).warp.enabled);
}

#[test]
fn a_loop_as_bars_gets_its_tempo_from_its_length_and_the_length_of_the_bars() {
    let t = Tmp::new("bars");
    // 2 s of audio: 2 bars at 240 BPM, 1 bar at 120.
    let a = wav(&t, "loop.wav", 96_000, clicks(24_000, 0));
    let mut c = core();
    let ids = import(&mut c, &[a]);
    select(&mut c, &ids);
    c.warp_bars(1);
    c.wait_background();
    let w = audio(&c, ids[0]).warp;
    assert!(w.enabled && (w.source_bpm - 120.0).abs() < 1e-9, "{w:?}");
    assert_eq!(c.doc().song.clip(ids[0]).unwrap().2.length, 4 * PPQ);
    c.warp_bars(2);
    assert!((audio(&c, ids[0]).warp.source_bpm - 240.0).abs() < 1e-9);
    assert_eq!(c.doc().song.clip(ids[0]).unwrap().2.length, 8 * PPQ);
    // 16 bars of 2 s is 1920 BPM: out of range, nothing changes.
    let before = c.doc().clone();
    c.warp_bars(16);
    assert_eq!(c.doc(), &before);
    assert!(c.last_rejection().unwrap().contains("999"));
}

#[test]
fn warp_to_song_tempo_finds_the_tempo_of_the_audio() {
    let t = Tmp::new("tempo");
    // Six beats at 100 BPM: a click every 28 800 frames.
    let a = wav(&t, "beats.wav", 172_800, clicks(28_800, 0));
    let mut c = core();
    let ids = import(&mut c, &[a]);
    select(&mut c, &ids);
    c.warp_to_song_tempo();
    c.wait_background();
    let w = audio(&c, ids[0]).warp;
    assert!(w.enabled);
    assert!((w.source_bpm - 100.0).abs() < 0.2, "{}", w.source_bpm);
    // The panel's DETECT agrees, in tenths.
    let tenths = c.detect_warp_tempo().unwrap();
    assert!((i64::from(tenths) - 1000).abs() <= 2, "{tenths}");
}

#[test]
fn without_a_tempo_in_the_audio_the_clip_takes_the_song_tempo_and_says_so() {
    let t = Tmp::new("flat");
    let a = wav(&t, "flat.wav", 48_000, |_| 0.1);
    let mut c = core();
    let ids = import(&mut c, &[a]);
    select(&mut c, &ids);
    c.warp_to_song_tempo();
    assert!(c.last_rejection().unwrap().contains("No tempo found"));
    let w = audio(&c, ids[0]).warp;
    assert!(w.enabled && (w.source_bpm - 120.0).abs() < 1e-9);
    assert!(c.detect_warp_tempo().is_none());
}

#[test]
fn quantize_audio_sets_markers_that_put_the_hits_on_the_grid() {
    let t = Tmp::new("quantize");
    // Hits every 12 000 frames (a 1/8 at 120 BPM) but 700 frames late.
    let a = wav(&t, "late.wav", 96_000, clicks(12_000, 700));
    let mut c = core();
    let ids = import(&mut c, &[a]);
    select(&mut c, &ids);
    let before = c.doc().clone();
    c.quantize_audio_clips(PPQ / 2, 1.0);
    c.wait_background();
    assert!(c.last_rejection().is_none(), "{:?}", c.last_rejection());
    let clip = c.doc().song.clip(ids[0]).unwrap().2.clone();
    let a = audio(&c, ids[0]);
    assert!(a.warp.enabled && a.warp.markers.len() > 3, "{:?}", a.warp);
    // The hit at source frame 12 700 plays on the second eighth now (tick PPQ / 2), to a tick.
    let tick = atomik_model::tick_at_source(&c.doc().song, 48_000, clip.start, &a, 12_700.0);
    assert!((tick - (PPQ / 2) as f64).abs() < 60.0, "{tick}");
    c.undo();
    assert_eq!(c.doc(), &before);
    // Silence has no transient to move.
    let s = wav(&t, "silent.wav", 48_000, |_| 0.0);
    let ids = import(&mut c, &[s]);
    select(&mut c, &ids[1..]);
    c.quantize_audio_clips(PPQ / 2, 1.0);
    assert!(c.last_rejection().unwrap().contains("transient"));
}

#[test]
fn a_warped_clip_plays_its_buffer_once_the_worker_is_done() {
    let t = Tmp::new("cache");
    let a = wav(&t, "beats.wav", 115_200, clicks(28_800, 0));
    let mut c = core();
    let ids = import(&mut c, &[a]);
    select(&mut c, &ids);
    c.sink_mut().take();
    c.apply_warp(&values(true, WarpMode::Beats, 1000, 0));
    // The song goes out at once with the asset in real time...
    let dry = last_song(&mut c).expect("a song was submitted");
    assert_eq!(dry.audio[0].regions[0].source_offset, 0);
    assert_eq!(dry.assets[0].frames(), 115_200);
    // ...read through the clip's time map, so it is stretched from the first batch on...
    assert_eq!(dry.audio[0].regions[0].warp, Some(0));
    assert!(dry.audio[0].warp_maps[0].len() >= 2);
    // ...and the clip says it is still calculating (the CALC chip) until the buffer is in.
    assert!(c.warp_busy());
    assert_eq!(c.calculating_clips(), ids);
    // ...and again with the rendered buffer when the worker is done.
    c.wait_background();
    assert!(!c.warp_busy());
    assert!(c.calculating_clips().is_empty());
    let warped = last_song(&mut c).expect("the song was submitted again");
    let clip = c.doc().song.clip(ids[0]).unwrap().2.clone();
    let frames =
        c.doc().song.frame_at(clip.end(), 48_000) - c.doc().song.frame_at(clip.start, 48_000);
    assert_eq!(warped.assets[0].frames(), frames);
    assert_eq!(warped.audio[0].regions[0].warp, None);
    assert_eq!(c.audio.warps.len(), 1);
    // Editing the tempo makes the buffer stale: a new one is rendered and the old one dropped.
    c.apply_command(Command::Song(SongCommand::SetTempoMap(vec![
        atomik_model::TempoEvent::step(0, 90.0),
    ])))
    .unwrap();
    c.wait_background();
    assert_eq!(c.audio.warps.len(), 1);
    let again = last_song(&mut c).expect("the song was submitted for the new tempo");
    assert!(
        again.assets[0].frames() > frames,
        "slower tempo, longer buffer"
    );
    // Warp off: nothing is cached any more.
    select(&mut c, &ids);
    c.apply_warp(&values(false, WarpMode::Beats, 1000, 0));
    c.wait_background();
    assert!(c.audio.warps.is_empty());
    let off = last_song(&mut c).unwrap();
    assert_eq!(off.assets[0].frames(), 115_200);
}

#[test]
fn undoing_a_warp_cancels_its_render_and_keeps_the_song_dry() {
    let t = Tmp::new("undo");
    let a = wav(&t, "beats.wav", 480_000, clicks(28_800, 0));
    let mut c = core();
    let ids = import(&mut c, &[a]);
    select(&mut c, &ids);
    c.apply_warp(&values(true, WarpMode::Tonal, 1000, -2));
    c.undo();
    c.wait_background();
    assert!(c.audio.warps.is_empty());
    assert_eq!(audio(&c, ids[0]).warp, WarpSettings::default());
}

// ---------------------------------------------------------------------- warp on import

/// A core with the default import choice (Loops only).
fn core_loops() -> AppCore<RecordingSink> {
    let mut c = AppCore::with_doc(RecordingSink::new(), empty_doc(), None);
    c.sink_mut().take();
    assert_eq!(c.warp_imports(), WarpImports::Loops);
    c
}

fn only_clip(c: &AppCore<RecordingSink>) -> (i64, AudioClipContent) {
    let clips: Vec<_> = c
        .doc()
        .song
        .tracks
        .iter()
        .flat_map(|t| t.lanes.iter().flat_map(|l| l.clips.iter()))
        .collect();
    assert_eq!(clips.len(), 1);
    match &clips[0].content {
        ClipContent::Audio(a) => (clips[0].length, a.clone()),
        _ => panic!("not audio"),
    }
}

/// `wav` with an `acid` chunk (tempo and beats) spliced in after the RIFF header.
fn with_acid(path: &PathBuf, flags: u32, beats: u32, tempo: f32) {
    let bytes = std::fs::read(path).unwrap();
    let mut body = Vec::new();
    body.extend(flags.to_le_bytes());
    body.extend(60u16.to_le_bytes());
    body.extend(0u16.to_le_bytes());
    body.extend(0f32.to_le_bytes());
    body.extend(beats.to_le_bytes());
    body.extend(4u16.to_le_bytes());
    body.extend(4u16.to_le_bytes());
    body.extend(tempo.to_le_bytes());
    let mut out = bytes[..12].to_vec();
    out.extend(b"acid");
    out.extend((body.len() as u32).to_le_bytes());
    out.extend(&body);
    out.extend(&bytes[12..]);
    let riff = (out.len() - 8) as u32;
    out[4..8].copy_from_slice(&riff.to_le_bytes());
    std::fs::write(path, out).unwrap();
}

#[test]
fn a_four_bar_loop_at_100_bpm_imported_into_a_120_bpm_song_warps_to_four_bars() {
    let t = Tmp::new("loop100");
    // 4 bars at 100 BPM: 9.6 s.
    let a = wav(&t, "loop.wav", 460_800, clicks(28_800, 0));
    let mut c = core_loops();
    let ids = import(&mut c, &[a]);
    let (length, content) = only_clip(&c);
    assert_eq!(length, 4 * c.doc().song.bar_ticks());
    assert!(content.warp.enabled);
    assert!(
        (content.warp.source_bpm - 100.0).abs() < 0.01,
        "{}",
        content.warp.source_bpm
    );
    assert!(content.warp.markers.is_empty());
    // The warp joined the step that added the clip: one undo removes the clip, not just the warp.
    assert!(c.undo());
    c.wait_background();
    assert!(c.doc().song.tracks.iter().all(|t| {
        t.lanes
            .iter()
            .all(|l| l.clips.iter().all(|k| k.id != ids[0]))
    }));
}

#[test]
fn the_import_warp_mode_and_the_tempo_detection_choose_how_a_loop_is_warped() {
    let t = Tmp::new("loop-mode");
    // 4 bars at 100 BPM: 9.6 s, into a 120 BPM song.
    let a = wav(&t, "loop.wav", 460_800, clicks(28_800, 0));
    let mut c = core_loops();
    c.set_import_warp_options(atomik_model::WarpMode::Tonal, true);
    import(&mut c, std::slice::from_ref(&a));
    let (_, content) = only_clip(&c);
    assert!(content.warp.enabled);
    assert_eq!(content.warp.mode, atomik_model::WarpMode::Tonal);
    assert!((content.warp.source_bpm - 100.0).abs() < 0.01);

    // Without the detection a loop is not recognised: Loops only warps nothing.
    let mut c = core_loops();
    c.set_import_warp_options(atomik_model::WarpMode::Beats, false);
    import(&mut c, std::slice::from_ref(&a));
    let (_, content) = only_clip(&c);
    assert_eq!(content.warp, WarpSettings::default());

    // All files without the detection: the song tempo, in the chosen mode.
    let mut c = core_loops();
    c.set_warp_imports(WarpImports::All);
    c.set_import_warp_options(atomik_model::WarpMode::Repitch, false);
    import(&mut c, &[a]);
    let (_, content) = only_clip(&c);
    assert!(content.warp.enabled);
    assert_eq!(content.warp.mode, atomik_model::WarpMode::Repitch);
    let bpm = c.doc().song.tempo_table().map().bpm(0.0);
    assert!((content.warp.source_bpm - bpm).abs() < 0.01);
}

#[test]
fn a_one_shot_is_not_warped_and_off_imports_as_is() {
    let t = Tmp::new("shot");
    let a = wav(&t, "hit.wav", 24_000, clicks(24_000, 0));
    let mut c = core_loops();
    import(&mut c, &[a]);
    let (length, content) = only_clip(&c);
    assert_eq!(content.warp, WarpSettings::default());
    assert_eq!(length, PPQ);
    // A loop with the choice Off: today's import, no warp, the real duration.
    let l = wav(&t, "loop.wav", 460_800, clicks(28_800, 0));
    let mut off = core();
    import(&mut off, &[l]);
    let (length, content) = only_clip(&off);
    assert_eq!(content.warp, WarpSettings::default());
    assert_eq!(
        length,
        crate::audio_import::ticks_for_frames(&off.doc().song, 0, 460_800, 48_000)
    );
}

#[test]
fn a_file_with_a_tempo_chunk_is_warped_and_the_one_shot_flag_is_obeyed() {
    let t = Tmp::new("acid");
    // 1.3 s: not a clean bar length.
    let a = wav(&t, "tempo.wav", 62_400, clicks(30_000, 0));
    with_acid(&a, 0, 2, 93.0);
    let b = wav(&t, "flagged.wav", 62_400, clicks(30_001, 0));
    with_acid(&b, 1, 2, 93.0);
    let mut c = core_loops();
    import(&mut c, &[a]);
    let (_, content) = only_clip(&c);
    assert!(content.warp.enabled);
    // 62 400 frames hold 2 beats at 92.3 BPM: close to the stated tempo, so beats win.
    assert!((content.warp.source_bpm - 92.3).abs() < 0.1);
    let mut d = core_loops();
    import(&mut d, &[b]);
    assert!(!only_clip(&d).1.warp.enabled);
    // All files warps the flagged one-shot too (nothing else is known: the song tempo).
    let mut e = core_loops();
    e.set_warp_imports(WarpImports::All);
    let f = wav(&t, "any.wav", 24_000, clicks(24_000, 0));
    import(&mut e, &[f]);
    let (length, content) = only_clip(&e);
    assert!(content.warp.enabled);
    assert_eq!((content.warp.source_bpm, length), (120.0, PPQ));
}

#[test]
fn scale_and_reset_are_one_undo_step_each_and_reset_keeps_the_audio_span() {
    let t = Tmp::new("scale");
    let a = wav(&t, "loop.wav", 460_800, clicks(28_800, 0));
    let mut c = core_loops();
    let ids = import(&mut c, &[a]);
    select(&mut c, &ids);
    let bar = c.doc().song.bar_ticks();
    assert_eq!(only_clip(&c).0, 4 * bar);
    // Scale 200 % through the panel's values: the source tempo halves.
    let mut v = c.warp_values().unwrap();
    assert_eq!(v.scale_pct, 100);
    v.scale_pct = 200;
    c.apply_warp(&v);
    let (_, content) = only_clip(&c);
    assert!((content.warp.source_bpm - 50.0).abs() < 0.01);
    assert!(c.undo());
    assert!((only_clip(&c).1.warp.source_bpm - 100.0).abs() < 0.01);
    // Reset: warp off, markers gone, the clip is as long as the audio it plays.
    let clip = c.doc().song.clip(ids[0]).unwrap().2.clone();
    let mut marked = audio(&c, ids[0]);
    marked.warp.markers = vec![atomik_model::WarpMarker {
        tick: 1_000,
        source: 1_875,
    }];
    c.apply_command(Command::Song(SongCommand::SetAudioClip {
        id: ids[0],
        start: clip.start,
        length: clip.length,
        muted: false,
        content: marked,
        merge: None,
    }))
    .unwrap();
    c.reset_warp();
    let (length, content) = only_clip(&c);
    assert!(!content.warp.enabled && content.warp.markers.is_empty());
    assert_eq!(
        length,
        crate::audio_import::ticks_for_frames(&c.doc().song, 0, 460_800, 48_000)
    );
    // One undo brings the warp, its markers and the length back.
    assert!(c.undo());
    let (length, content) = only_clip(&c);
    assert!(content.warp.enabled && content.warp.markers.len() == 1);
    assert_eq!(length, 4 * bar);
    // Nothing selected: refused.
    c.arrangement_mut().set_selected_clips(&[]);
    c.reset_warp();
    assert!(c.last_rejection().is_some());
}

#[test]
fn quantize_audio_takes_randomise_and_requantizes_its_own_markers() {
    let t = Tmp::new("quantize_rand");
    let a = wav(&t, "late.wav", 96_000, clicks(12_000, 700));
    let mut c = core();
    let ids = import(&mut c, &[a]);
    select(&mut c, &ids);
    let params = atomik_model::QuantizeParams {
        grid: PPQ / 2,
        humanize_time: 0.3,
        seed: 5,
        ..atomik_model::QuantizeParams::default()
    };
    c.quantize_audio_with(&params);
    c.wait_background();
    assert!(c.last_rejection().is_none(), "{:?}", c.last_rejection());
    let first = audio(&c, ids[0]);
    c.undo();
    c.quantize_audio_with(&params);
    assert_eq!(
        first,
        audio(&c, ids[0]),
        "the same seed gives the same markers"
    );
    // The clip now has markers of its own; quantizing again works from those.
    c.quantize_audio_with(&atomik_model::QuantizeParams {
        grid: PPQ / 2,
        ..atomik_model::QuantizeParams::default()
    });
    assert!(c.last_rejection().is_none(), "{:?}", c.last_rejection());
    let clip = c.doc().song.clip(ids[0]).unwrap().2.clone();
    let a = audio(&c, ids[0]);
    let tick = atomik_model::tick_at_source(&c.doc().song, 48_000, clip.start, &a, 12_700.0);
    assert!((tick - (PPQ / 2) as f64).abs() < 60.0, "{tick}");
}

/// Sets `reverse` on the clip, keeping everything else.
fn reverse_clip(c: &mut AppCore<RecordingSink>, id: ClipId) {
    let clip = c.doc().song.clip(id).unwrap().2.clone();
    let mut content = audio(c, id);
    content.reverse = true;
    c.apply_command(Command::Song(SongCommand::SetAudioClip {
        id,
        start: clip.start,
        length: clip.length,
        muted: false,
        content,
        merge: None,
    }))
    .unwrap();
}

#[test]
fn tempo_detection_finds_a_click_track_at_several_tempos() {
    // A noise burst on every beat, twelve beats long.
    for tempo in [75.0f64, 90.0, 100.0, 110.0, 128.0, 140.0, 150.0, 170.0] {
        let t = Tmp::new("tempi");
        let period = (60.0 * 48_000.0 / tempo).round() as usize;
        let a = wav(&t, "clicks.wav", period * 12, clicks(period, 0));
        let mut c = core();
        let ids = import(&mut c, &[a]);
        select(&mut c, &ids);
        let tenths = f64::from(c.detect_warp_tempo().unwrap_or(0)) / 10.0;
        assert!((tenths - tempo).abs() < 0.3, "{tempo}: found {tenths}");
        // The same on a second run: the estimate is deterministic.
        assert_eq!(f64::from(c.detect_warp_tempo().unwrap()) / 10.0, tenths);
    }
}

#[test]
fn a_reversed_clip_takes_its_tempo_from_the_audio_and_a_bar_count() {
    let t = Tmp::new("reversed-tempo");
    let a = wav(&t, "beats.wav", 172_800, clicks(28_800, 0));
    let mut c = core();
    let ids = import(&mut c, &[a]);
    reverse_clip(&mut c, ids[0]);
    select(&mut c, &ids);
    c.warp_to_song_tempo();
    c.wait_background();
    assert!(c.last_rejection().is_none(), "{:?}", c.last_rejection());
    let a = audio(&c, ids[0]);
    assert!(a.reverse && a.warp.enabled);
    assert!(
        (a.warp.source_bpm - 100.0).abs() < 0.2,
        "{}",
        a.warp.source_bpm
    );
    // As bars: 3.6 s is 2 bars at 133.3 BPM.
    select(&mut c, &ids);
    c.warp_bars(2);
    c.wait_background();
    let a = audio(&c, ids[0]);
    assert!(a.reverse && (a.warp.source_bpm - 8.0 * 60.0 / 3.6).abs() < 1e-6);
    assert_eq!(c.doc().song.clip(ids[0]).unwrap().2.length, 8 * PPQ);
    // One undo step each.
    assert!(c.undo());
    assert!((audio(&c, ids[0]).warp.source_bpm - 100.0).abs() < 0.2);
    assert!(c.undo());
    assert!(!audio(&c, ids[0]).warp.enabled && audio(&c, ids[0]).reverse);
}

#[test]
fn quantize_audio_moves_the_hits_of_a_reversed_clip_to_the_grid_as_it_plays_them() {
    let t = Tmp::new("reversed-quantize");
    let a = wav(&t, "late.wav", 96_000, clicks(12_000, 700));
    let mut c = core();
    let ids = import(&mut c, &[a]);
    reverse_clip(&mut c, ids[0]);
    select(&mut c, &ids);
    let before = c.doc().clone();
    c.quantize_audio_clips(PPQ / 2, 1.0);
    c.wait_background();
    assert!(c.last_rejection().is_none(), "{:?}", c.last_rejection());
    let clip = c.doc().song.clip(ids[0]).unwrap().2.clone();
    let a = audio(&c, ids[0]);
    assert!(
        a.reverse && a.warp.enabled && a.warp.markers.len() > 3,
        "{:?}",
        a.warp
    );
    // The hit at source frame 12 700 plays mirrored in the clip, on an eighth.
    let fwd = atomik_model::tick_at_source(&c.doc().song, 48_000, clip.start, &a, 12_700.0);
    let played = (clip.start + clip.length) as f64 - fwd;
    let off = (played % (PPQ / 2) as f64).min((PPQ / 2) as f64 - played % (PPQ / 2) as f64);
    assert!(off < 60.0, "{played}");
    c.undo();
    assert_eq!(c.doc(), &before);
}

#[test]
fn a_groove_from_an_audio_clip_measures_where_its_transients_fall_and_is_one_undo_step() {
    let t = Tmp::new("groove_audio");
    // 120 BPM: an eighth note is 12 000 frames. Every second eighth falls a quarter of a step
    // (3 000 frames) late.
    let late = |i: usize| clicks(24_000, 24_000)(i) + clicks(24_000, 15_000)(i);
    let a = wav(&t, "late.wav", 96_000, late);
    let mut c = core();
    let ids = import(&mut c, &[a]);
    // Nothing selected: refused, and nothing is added.
    assert!(!c.can_groove_from_audio());
    assert_eq!(c.groove_from_audio(StepResolution::Eighth, 2), None);
    assert!(c.last_rejection().is_some());
    select(&mut c, &ids);
    assert!(c.can_groove_from_audio());
    let name = c.groove_from_audio(StepResolution::Eighth, 2);
    assert_eq!(name.as_deref(), Some("late"), "named after the file");
    let g = c.doc().song.groove("late").expect("in the library");
    assert_eq!((g.step, g.slots.len()), (StepResolution::Eighth, 2));
    let (even, odd) = (g.slots[0], g.slots[1]);
    assert!(
        (odd.offset - even.offset - 0.25).abs() < 0.06,
        "{even:?} {odd:?}"
    );
    assert_eq!((even.velocity, odd.velocity), (1.0, 1.0), "timing only");
    // The clip itself is untouched.
    assert!(!audio(&c, ids[0]).warp.enabled);
    // A second measure takes a free name; one undo takes it back.
    assert_eq!(
        c.groove_from_audio(StepResolution::Eighth, 2).as_deref(),
        Some("late 2")
    );
    assert!(c.undo());
    assert!(c.doc().song.groove("late 2").is_none());
    assert!(c.doc().song.groove("late").is_some());
    // A reversed clip is refused.
    reverse_clip(&mut c, ids[0]);
    assert!(!c.can_groove_from_audio());
    assert_eq!(c.groove_from_audio(StepResolution::Eighth, 2), None);
}
