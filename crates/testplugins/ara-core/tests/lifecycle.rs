//! The plug-in driven through its C tables by a fake host: a whole life cycle with the strict
//! checks on, the render against the pure reference, editing, analysis, archives, content, and
//! the variants. No test here may leave a violation behind.

mod support;

use atomik_ara_api::*;
use atomik_test_ara_core::archive::{self, ARCHIVE_ID_V1, ARCHIVE_ID_V2};
use atomik_test_ara_core::model::reference_planar;
use atomik_test_ara_core::{
    Edit, Flavor, Transport, factory, set_analysis_delay_ms, snapshot, take_violations, violations,
};
use std::time::Duration;
use support::{ASSERTS, Bound, Session, bind, serial, signal};

const RATE: f64 = 48_000.0;
const ALL_ROLES: i32 = kARAPlaybackRendererRole | kARAEditorRendererRole | kARAEditorViewRole;

fn secs(frames: u64) -> f64 {
    frames as f64 / RATE
}

fn clean() {
    assert_eq!(violations(), vec![], "the plug-in reported misuse");
    assert_eq!(
        *ASSERTS.lock().unwrap(),
        vec![],
        "the host's assert function was called"
    );
}

/// Waits until `cond` holds, with a generous bound (twenty seconds of polling).
fn wait_for(what: &str, mut cond: impl FnMut() -> bool) {
    for _ in 0..2_000 {
        if cond() {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("timed out waiting for {what}");
}

/// The graph most tests use: one context, one sequence, one stereo source of `frames` frames,
/// one modification and one region of `len` source frames starting at source frame `first`,
/// placed at playback frame `at`.
struct Graph {
    s: Session,
    seq: ARARegionSequenceRef,
    src: ARAAudioSourceRef,
    modif: ARAAudioModificationRef,
    region: ARAPlaybackRegionRef,
    data: Vec<Vec<f32>>,
}

const H_CTX: usize = 0x1001;
const H_SEQ: usize = 0x1002;
const H_SRC: usize = 0x1003;
const H_MOD: usize = 0x1004;
const H_REG: usize = 0x1005;

fn graph(flavor: Flavor, frames: usize, first: u64, len: u64, at: u64, wide: bool) -> Graph {
    let s = Session::open(flavor, "test song");
    let data = signal(frames, 2, 7);
    let (seq, src, modif, region) = s.edit(|s| {
        let ctx = s.context(H_CTX, "song");
        let seq = s.sequence(H_SEQ, "track 1", ctx);
        let src = s.source(H_SRC, "src-1", data.clone(), RATE, wide);
        let modif = s.modification(H_MOD, "mod-1", src);
        let region = s.region(H_REG, modif, seq, secs(first), secs(len), secs(at));
        (seq, src, modif, region)
    });
    s.enable_access(src, true);
    Graph {
        s,
        seq,
        src,
        modif,
        region,
        data,
    }
}

fn finish(g: Graph) {
    g.s.enable_access(g.src, false);
    g.s.edit(|s| {
        ctl_destroy_region(s, g.region);
        ctl_destroy_modification(s, g.modif);
        ctl_destroy_source(s, g.src);
        ctl_destroy_sequence(s, g.seq);
    });
    g.s.destroy();
}

fn ctl_destroy_region(s: &Session, r: ARAPlaybackRegionRef) {
    support::ctl!(s, destroyPlaybackRegion(r));
}
fn ctl_destroy_modification(s: &Session, m: ARAAudioModificationRef) {
    support::ctl!(s, destroyAudioModification(m));
}
fn ctl_destroy_source(s: &Session, src: ARAAudioSourceRef) {
    support::ctl!(s, destroyAudioSource(src));
}
fn ctl_destroy_sequence(s: &Session, q: ARARegionSequenceRef) {
    support::ctl!(s, destroyRegionSequence(q));
}

/// Renders `total` frames in blocks of 64 through the instance's process call.
fn render_blocks(b: &mut Bound, from: i64, total: usize) -> [Vec<f32>; 2] {
    let mut out = [Vec::new(), Vec::new()];
    let silence = [0.0f32; 64];
    let mut t = from;
    let mut done = 0;
    while done < total {
        let n = (total - done).min(64);
        let (mut l, mut r) = (vec![0.0f32; n], vec![0.0f32; n]);
        b.instance.process(
            [&silence[..n], &silence[..n]],
            [&mut l, &mut r],
            Transport {
                playing: true,
                time: t,
            },
        );
        out[0].extend_from_slice(&l);
        out[1].extend_from_slice(&r);
        t += n as i64;
        done += n;
    }
    out
}

/// The expected playback of the graph's region for playback frames `[0, total)`.
fn expected(
    g: &Graph,
    edits: &[Edit],
    first: u64,
    len: u64,
    at: u64,
    total: usize,
) -> [Vec<f32>; 2] {
    let edited = reference_planar(edits, &g.data);
    let mut out = [vec![0.0f32; total], vec![0.0f32; total]];
    for t in at..(at + len).min(total as u64) {
        let src = (first + (t - at)) as usize;
        if src < g.data[0].len() {
            out[0][t as usize] = edited[0][src];
            out[1][t as usize] = edited[1][src];
        }
    }
    out
}

fn same_bits(a: &[f32], b: &[f32]) {
    assert_eq!(a.len(), b.len());
    for (i, (x, y)) in a.iter().zip(b).enumerate() {
        assert_eq!(x.to_bits(), y.to_bits(), "frame {i}: {x} against {y}");
    }
}

#[test]
fn a_whole_life_cycle_raises_no_assert() {
    let _g = serial();
    let g = graph(Flavor::Normal, 20_000, 7, 6_000, 1_001, false);
    // The analysis starts with the access and reports from inside notifyModelUpdates.
    wait_for("the analysis to finish", || {
        g.s.notify();
        g.s.host
            .log()
            .iter()
            .any(|l| l.starts_with(&format!("analysis:{H_SRC}:2:")))
    });
    let log = g.s.host.log();
    assert!(
        log.iter()
            .any(|l| l.starts_with(&format!("analysis:{H_SRC}:0:"))),
        "started: {log:?}"
    );
    assert_eq!(
        g.s.host
            .notify_outside
            .load(std::sync::atomic::Ordering::SeqCst),
        0
    );
    let snap = snapshot(g.s.r).expect("snapshot");
    assert_eq!(snap.sources.len(), 1);
    assert!(snap.sources[0].access && snap.sources[0].analyzed);
    assert_eq!(snap.regions, 1);

    let mut playback = bind(&g.s, ALL_ROLES, kARAPlaybackRendererRole);
    playback.add_region(g.region);
    playback.instance.set_active(true);
    let mut editor = bind(&g.s, ALL_ROLES, kARAEditorRendererRole | kARAEditorViewRole);
    editor.editor_add_region(g.region);
    editor.instance.set_active(true);
    assert_eq!(
        playback.instance.roles(),
        Some((ALL_ROLES, kARAPlaybackRendererRole))
    );

    let out = render_blocks(&mut playback, 0, 8_000);
    let want = expected(&g, &[], 7, 6_000, 1_001, 8_000);
    same_bits(&out[0], &want[0]);
    same_bits(&out[1], &want[1]);

    let bytes = g.s.store().expect("stored");
    assert!(archive::decode(&bytes).is_ok());
    drop(playback);
    drop(editor);
    finish(g);
    clean();
}

#[test]
fn the_render_equals_the_reference_bit_for_bit_with_edits() {
    let _g = serial();
    // Region at an odd source frame and an odd playback frame, longer than the file's tail.
    let (first, len, at) = (7u64, 9_000u64, 1_001u64);
    let g = graph(Flavor::Normal, 6_000, first, len, at, false);
    let mut playback = bind(&g.s, ALL_ROLES, kARAPlaybackRendererRole);
    playback.add_region(g.region);
    playback.instance.set_active(true);
    let mut editor = bind(&g.s, ALL_ROLES, kARAEditorRendererRole | kARAEditorViewRole);
    editor.editor_add_region(g.region);
    editor.select(&[g.region], &[]);

    // No edits: the modification preserves the signal.
    assert!(g.s.preserving(g.modif));
    editor.edit(100, 900, 500, true, false);
    editor.edit(400, 5_000, 1_250, false, false);
    g.s.notify();
    assert!(!g.s.preserving(g.modif));
    let edits = snapshot(g.s.r).unwrap().modifications[0].edits.clone();
    assert_eq!(
        edits,
        vec![
            Edit {
                start: 100,
                end: 900,
                gain_q15: 16_384,
                flip: true
            },
            Edit {
                start: 400,
                end: 5_000,
                gain_q15: 40_960,
                flip: false
            },
        ]
    );
    // The host was told, inside notifyModelUpdates: the modification, its region, the data.
    let log = g.s.host.log();
    let m = log
        .iter()
        .filter(|l| l.starts_with(&format!("modification:{H_MOD}:all:")))
        .count();
    let r = log
        .iter()
        .filter(|l| l.starts_with(&format!("region:{H_REG}:")))
        .count();
    assert_eq!((m, r), (1, 1), "{log:?}");
    assert!(log.iter().any(|l| l == "document"));
    assert_eq!(
        g.s.host
            .notify_outside
            .load(std::sync::atomic::Ordering::SeqCst),
        0
    );
    let flags = kARAContentUpdateNoteScopeRemainsUnchanged
        | kARAContentUpdateTimingScopeRemainsUnchanged
        | kARAContentUpdateTuningScopeRemainsUnchanged
        | kARAContentUpdateHarmonicScopeRemainsUnchanged;
    assert!(
        log.iter()
            .any(|l| l.ends_with(&format!(":{flags}")) && l.starts_with("modification:")),
        "signal changed only: {log:?}"
    );

    let total = 12_000;
    let out = render_blocks(&mut playback, 0, total);
    let want = expected(&g, &edits, first, len, at, total);
    same_bits(&out[0], &want[0]);
    same_bits(&out[1], &want[1]);
    // Past the end of the file: silence, not a read outside it.
    assert!(
        out[0][(at + 6_000) as usize..]
            .iter()
            .all(|v| v.to_bits() == 0)
    );
    drop(playback);
    drop(editor);
    finish(g);
    clean();
}

#[test]
fn a_wide_source_is_read_in_64_bit_and_renders_the_same() {
    let _g = serial();
    let g = graph(Flavor::Normal, 3_000, 0, 3_000, 0, true);
    let mut playback = bind(&g.s, ALL_ROLES, kARAPlaybackRendererRole);
    playback.add_region(g.region);
    playback.instance.set_active(true);
    let out = render_blocks(&mut playback, 0, 3_000);
    let want = expected(&g, &[], 0, 3_000, 0, 3_000);
    same_bits(&out[0], &want[0]);
    same_bits(&out[1], &want[1]);
    assert!(
        g.s.host
            .wide_readers
            .load(std::sync::atomic::Ordering::SeqCst)
            > 0
    );
    drop(playback);
    finish(g);
    clean();
}

#[test]
fn a_stopped_transport_renders_silence_and_the_editor_previews_an_edit_once() {
    let _g = serial();
    let g = graph(Flavor::Normal, 4_000, 0, 4_000, 0, false);
    let mut playback = bind(&g.s, ALL_ROLES, kARAPlaybackRendererRole);
    playback.add_region(g.region);
    playback.instance.set_active(true);
    let mut editor = bind(&g.s, ALL_ROLES, kARAEditorRendererRole | kARAEditorViewRole);
    editor.editor_add_region(g.region);
    editor.instance.set_active(true);
    editor.select(&[g.region], &[]);
    let input = [0.0f32; 64];
    let (mut l, mut r) = ([1.0f32; 64], [1.0f32; 64]);
    playback.instance.process(
        [&input, &input],
        [&mut l, &mut r],
        Transport {
            playing: false,
            time: 0,
        },
    );
    assert!(
        l.iter().chain(&r).all(|v| v.to_bits() == 0),
        "a stopped playback renderer is silent"
    );

    editor.edit(0, 100, 2_000, false, false);
    g.s.notify();
    // The tick: 10 ms at 48 kHz is 480 frames, then nothing.
    let mut heard = 0usize;
    for _ in 0..20 {
        let (mut l, mut r) = ([0.0f32; 64], [0.0f32; 64]);
        editor.instance.process(
            [&input, &input],
            [&mut l, &mut r],
            Transport {
                playing: false,
                time: 0,
            },
        );
        heard += l.iter().filter(|v| v.abs() > 1e-6).count();
    }
    // 480 frames of a 1 kHz sine at 48 kHz, minus the 20 points where it crosses zero exactly.
    assert_eq!(heard, 460, "the tick lasted {heard} audible frames");
    drop(playback);
    drop(editor);
    finish(g);
    clean();
}

#[test]
fn the_selection_of_a_sequence_and_the_global_trigger_reach_the_right_modifications() {
    let _g = serial();
    let g = graph(Flavor::Normal, 2_000, 0, 2_000, 0, false);
    // A second modification of the same source with a region in another sequence.
    let (seq2, mod2, reg2) = g.s.edit(|s| {
        let ctx = s.context(0x2001, "song 2");
        let seq2 = s.sequence(0x2002, "track 2", ctx);
        let m2 = s.modification(0x2003, "mod-2", g.src);
        let r2 = s.region(0x2004, m2, seq2, 0.0, secs(1_000), 0.0);
        (seq2, m2, r2)
    });
    let mut editor = bind(&g.s, ALL_ROLES, kARAEditorRendererRole | kARAEditorViewRole);
    editor.editor_add_sequence(g.seq);
    editor.select(&[], &[g.seq]);
    editor.edit(0, 10, 500, false, false);
    g.s.notify();
    let snap = snapshot(g.s.r).unwrap();
    let edits_of = |id: &str| {
        snap.modifications
            .iter()
            .find(|m| m.id == id)
            .unwrap()
            .edits
            .len()
    };
    assert_eq!((edits_of("mod-1"), edits_of("mod-2")), (1, 0));
    editor.edit(20, 30, 500, true, true);
    g.s.notify();
    let snap = snapshot(g.s.r).unwrap();
    let edits_of = |id: &str| {
        snap.modifications
            .iter()
            .find(|m| m.id == id)
            .unwrap()
            .edits
            .len()
    };
    assert_eq!((edits_of("mod-1"), edits_of("mod-2")), (2, 1));
    // A clone starts from the edits of its original.
    let clone = g.s.edit(|s| s.clone_modification(0x2005, "mod-3", mod2));
    assert_eq!(
        snapshot(g.s.r)
            .unwrap()
            .modifications
            .iter()
            .find(|m| m.id == "mod-3")
            .unwrap()
            .edits
            .len(),
        1
    );
    drop(editor);
    g.s.edit(|s| {
        support::ctl!(s, destroyAudioModification(clone));
        support::ctl!(s, destroyPlaybackRegion(reg2));
        support::ctl!(s, destroyAudioModification(mod2));
        support::ctl!(s, destroyRegionSequence(seq2));
    });
    finish(g);
    clean();
}

#[test]
fn store_destroy_create_restore_gives_the_same_render() {
    let _g = serial();
    let (first, len, at) = (3u64, 4_000u64, 500u64);
    let g = graph(Flavor::Normal, 5_000, first, len, at, false);
    let mut editor = bind(&g.s, ALL_ROLES, kARAEditorRendererRole | kARAEditorViewRole);
    editor.select(&[g.region], &[]);
    editor.edit(50, 3_000, 750, true, false);
    g.s.notify();
    let edits = snapshot(g.s.r).unwrap().modifications[0].edits.clone();
    let bytes = g.s.store().expect("stored");
    drop(editor);
    finish(g);

    // A new document with the same graph (same persistent ids), restored in the cycle that makes it.
    let g2 = {
        let s = Session::open(Flavor::Normal, "reopened");
        let data = signal(5_000, 2, 7);
        let (seq, src, modif, region) = s.edit(|s| {
            let ctx = s.context(H_CTX, "song");
            let seq = s.sequence(H_SEQ, "track 1", ctx);
            let src = s.source(H_SRC, "src-1", data.clone(), RATE, false);
            let modif = s.modification(H_MOD, "mod-1", src);
            let region = s.region(H_REG, modif, seq, secs(first), secs(len), secs(at));
            assert!(s.restore(bytes.clone(), Some(ARCHIVE_ID_V2)), "restored");
            (seq, src, modif, region)
        });
        s.enable_access(src, true);
        Graph {
            s,
            seq,
            src,
            modif,
            region,
            data,
        }
    };
    assert_eq!(snapshot(g2.s.r).unwrap().modifications[0].edits, edits);
    let mut playback = bind(&g2.s, ALL_ROLES, kARAPlaybackRendererRole);
    playback.add_region(g2.region);
    playback.instance.set_active(true);
    let out = render_blocks(&mut playback, 0, 5_000);
    let want = expected(&g2, &edits, first, len, at, 5_000);
    same_bits(&out[0], &want[0]);
    same_bits(&out[1], &want[1]);
    // A restore notifies nothing: the plug-in loaded what the archive held.
    assert!(
        !g2.s
            .host
            .log()
            .iter()
            .any(|l| l.starts_with("modification:"))
    );
    drop(playback);
    finish(g2);
    clean();
}

#[test]
fn a_corrupt_archive_fails_the_restore_and_changes_nothing() {
    let _g = serial();
    let g = graph(Flavor::Normal, 1_000, 0, 1_000, 0, false);
    let mut editor = bind(&g.s, ALL_ROLES, kARAEditorRendererRole | kARAEditorViewRole);
    editor.select(&[g.region], &[]);
    editor.edit(0, 10, 500, false, false);
    g.s.notify();
    let before = snapshot(g.s.r).unwrap();
    let mut bytes = g.s.store().expect("stored");
    let mid = bytes.len() / 2;
    bytes[mid] ^= 0xFF;
    let ok = g.s.edit(|s| s.restore(bytes.clone(), Some(ARCHIVE_ID_V2)));
    assert!(!ok);
    assert_eq!(snapshot(g.s.r).unwrap(), before);
    let ok = g.s.edit(|s| s.restore(vec![1, 2, 3], Some(ARCHIVE_ID_V2)));
    assert!(!ok);
    drop(editor);
    finish(g);
    clean();
}

#[test]
fn the_older_flavor_writes_the_older_format_and_the_newer_reads_it() {
    let _g = serial();
    // The older flavor stores in version 1: the flip is lost.
    let legacy = graph(Flavor::Legacy, 1_000, 0, 1_000, 0, false);
    let mut editor = bind(
        &legacy.s,
        ALL_ROLES,
        kARAEditorRendererRole | kARAEditorViewRole,
    );
    editor.select(&[legacy.region], &[]);
    editor.edit(0, 10, 500, true, false);
    legacy.s.notify();
    let v1 = legacy.s.store().expect("stored");
    assert_eq!(archive::decode(&v1).unwrap().1, 1);
    drop(editor);
    finish(legacy);
    // The newer one lists the older id as compatible, so a host may give it this archive.
    let (own, compat) = atomik_test_ara_core::archive_ids(Flavor::Normal);
    assert_eq!((own, compat), (ARCHIVE_ID_V2, vec![ARCHIVE_ID_V1]));
    let g = graph(Flavor::Normal, 1_000, 0, 1_000, 0, false);
    let ok = g.s.edit(|s| s.restore(v1.clone(), Some(ARCHIVE_ID_V1)));
    assert!(ok);
    let edits = snapshot(g.s.r).unwrap().modifications[0].edits.clone();
    assert_eq!(
        edits,
        vec![Edit {
            start: 0,
            end: 10,
            gain_q15: 16_384,
            flip: false
        }]
    );
    // The older one does not read the newer id: a host must not give it that archive.
    finish(g);
    let legacy = graph(Flavor::Legacy, 1_000, 0, 1_000, 0, false);
    let v2 = archive::encode(&archive::Archive::default(), 2);
    let ok = legacy
        .s
        .edit(|s| s.restore(v2.clone(), Some(ARCHIVE_ID_V2)));
    assert!(!ok);
    let v = take_violations();
    assert_eq!(v.len(), 1, "{v:?}");
    assert_eq!(v[0].category, kARAAssertInvalidArgument);
    ASSERTS.lock().unwrap().clear();
    finish(legacy);
    clean();
}

#[test]
fn the_tempo_and_meter_of_the_host_are_read_into_the_context() {
    let _g = serial();
    let s = Session::open(Flavor::Normal, "tempo");
    {
        let mut t = s.host.tempo.lock().unwrap();
        t.push(ARAContentTempoEntry {
            timePosition: 0.0,
            quarterPosition: 0.0,
        });
        t.push(ARAContentTempoEntry {
            timePosition: 2.0,
            quarterPosition: 4.0,
        });
        let mut b = s.host.bars.lock().unwrap();
        b.push(ARAContentBarSignature {
            numerator: 4,
            denominator: 4,
            position: 0.0,
        });
        b.push(ARAContentBarSignature {
            numerator: 3,
            denominator: 4,
            position: 8.0,
        });
    }
    let ctx = s.edit(|s| s.context(H_CTX, "song"));
    let snap = snapshot(s.r).unwrap();
    assert_eq!(snap.contexts[0].tempo, vec![(0.0, 0.0), (2.0, 4.0)]);
    assert_eq!(snap.contexts[0].bars, vec![(4, 4, 0.0), (3, 4, 8.0)]);
    assert_eq!(
        s.host.content_readers.lock().unwrap().len(),
        0,
        "the plug-in closed its readers"
    );
    // A host with a changed tempo says so, and the plug-in reads it again.
    s.host.tempo.lock().unwrap().push(ARAContentTempoEntry {
        timePosition: 3.0,
        quarterPosition: 7.0,
    });
    s.edit(|s| {
        support::ctl!(
            s,
            updateMusicalContextContent(ctx, std::ptr::null(), kARAContentUpdateEverythingChanged)
        )
    });
    assert_eq!(snapshot(s.r).unwrap().contexts[0].tempo.len(), 3);
    s.edit(|s| support::ctl!(s, destroyMusicalContext(ctx)));
    s.destroy();
    clean();
}

#[test]
fn turning_access_off_stops_the_analysis_and_it_starts_again_from_nothing() {
    let _g = serial();
    set_analysis_delay_ms(30);
    let s = Session::open(Flavor::Normal, "analysis");
    let src = s.edit(|s| s.source(H_SRC, "src-1", signal(4_096 * 40, 1, 3), RATE, false));
    s.enable_access(src, true);
    wait_for("the first progress", || {
        s.notify();
        s.host
            .log()
            .iter()
            .any(|l| l.starts_with(&format!("analysis:{H_SRC}:1:")))
    });
    s.enable_access(src, false);
    // The call is synchronous: the plug-in's readers of the source are gone when it returns.
    assert_eq!(s.host.open_readers(), 0);
    assert!(!snapshot(s.r).unwrap().sources[0].access);
    let started_before = s
        .host
        .log()
        .iter()
        .filter(|l| l.starts_with(&format!("analysis:{H_SRC}:0:")))
        .count();
    set_analysis_delay_ms(0);
    s.enable_access(src, true);
    wait_for("the analysis to finish", || {
        s.notify();
        s.host
            .log()
            .iter()
            .any(|l| l.starts_with(&format!("analysis:{H_SRC}:2:")))
    });
    let started_after = s
        .host
        .log()
        .iter()
        .filter(|l| l.starts_with(&format!("analysis:{H_SRC}:0:")))
        .count();
    assert_eq!(started_after, started_before + 1, "it began again");
    s.enable_access(src, false);
    s.edit(|s| support::ctl!(s, destroyAudioSource(src)));
    s.destroy();
    clean();
}

#[test]
fn the_plug_in_can_ask_for_the_transport() {
    let _g = serial();
    let g = graph(Flavor::Normal, 100, 0, 100, 0, false);
    let editor = bind(&g.s, ALL_ROLES, kARAEditorRendererRole | kARAEditorViewRole);
    editor.instance.request_playback(true);
    editor.instance.request_playback(false);
    assert_eq!(*g.s.host.requests.lock().unwrap(), vec!["start", "stop"]);
    drop(editor);
    finish(g);
    clean();
}

#[test]
fn deactivation_for_the_undo_history_keeps_the_rules() {
    let _g = serial();
    let g = graph(Flavor::Normal, 100, 0, 100, 0, false);
    g.s.enable_access(g.src, false);
    g.s.edit(|s| {
        support::ctl!(s, destroyPlaybackRegion(g.region));
        // Modifications are deactivated before their source, and reactivated after it.
        support::ctl!(
            s,
            deactivateAudioModificationForUndoHistory(g.modif, kARATrue)
        );
        support::ctl!(s, deactivateAudioSourceForUndoHistory(g.src, kARATrue));
    });
    let snap = snapshot(g.s.r).unwrap();
    assert!(snap.sources[0].deactivated && snap.modifications[0].deactivated);
    // A deactivated object is not stored.
    let stored = archive::decode(&g.s.store().unwrap()).unwrap().0;
    assert!(stored.sources.is_empty() && stored.modifications.is_empty());
    g.s.edit(|s| {
        support::ctl!(s, deactivateAudioSourceForUndoHistory(g.src, kARAFalse));
        support::ctl!(
            s,
            deactivateAudioModificationForUndoHistory(g.modif, kARAFalse)
        );
        support::ctl!(s, destroyAudioModification(g.modif));
        support::ctl!(s, destroyAudioSource(g.src));
        support::ctl!(s, destroyRegionSequence(g.seq));
    });
    g.s.destroy();
    clean();
}

// ----- the variants -------------------------------------------------------------------------------------

#[test]
fn the_variant_that_reports_generation_one_only_is_refused_a_newer_one() {
    let _g = serial();
    let f = factory(Flavor::OldGenerationOnly);
    // SAFETY: the factory is static data of the plug-in.
    let (lo, hi) = unsafe {
        (
            read_member!(f, ARAFactory, lowestSupportedApiGeneration),
            read_member!(f, ARAFactory, highestSupportedApiGeneration),
        )
    };
    assert_eq!(
        (lo, hi),
        (kARAAPIGeneration_1_0_Final, kARAAPIGeneration_1_0_Final)
    );
    support::initialise(Flavor::OldGenerationOnly, kARAAPIGeneration_2_3_Final);
    let v = take_violations();
    assert_eq!(v.len(), 1, "{v:?}");
    assert_eq!(v[0].category, kARAAssertInvalidArgument);
    ASSERTS.lock().unwrap().clear();
    assert_eq!(
        atomik_test_ara_core::init_count(),
        0,
        "the refused initialisation is not counted"
    );
}

#[test]
fn the_variant_with_a_short_table_ends_where_the_first_version_does() {
    let _g = serial();
    let s = Session::open(Flavor::ShortTable, "short");
    // SAFETY: the table is the plug-in's static one.
    let (size, store, restore) = unsafe {
        (
            read_member!(s.iface, ARADocumentControllerInterface, structSize),
            read_member!(
                s.iface,
                ARADocumentControllerInterface,
                storeObjectsToArchive
            ),
            read_member!(
                s.iface,
                ARADocumentControllerInterface,
                restoreObjectsFromArchive
            ),
        )
    };
    assert_eq!(size, kARADocumentControllerInterfaceMinSize);
    assert!(!implements_field(
        size,
        std::mem::offset_of!(ARADocumentControllerInterface, storeObjectsToArchive)
    ));
    assert!(store.is_none() && restore.is_none());
    s.destroy();
    clean();
}

#[test]
fn every_flavor_has_a_factory_a_host_can_read() {
    let _g = serial();
    for flavor in Flavor::ALL {
        let f = factory(flavor);
        // SAFETY: the factory is static data of the plug-in.
        let (size, name, id, create, init, uninit) = unsafe {
            (
                read_member!(f, ARAFactory, structSize),
                read_member!(f, ARAFactory, plugInName),
                read_member!(f, ARAFactory, factoryID),
                read_member!(f, ARAFactory, createDocumentControllerWithDocument),
                read_member!(f, ARAFactory, initializeARAWithConfiguration),
                read_member!(f, ARAFactory, uninitializeARA),
            )
        };
        assert!(size >= kARAFactoryMinSize);
        assert_eq!(
            atomik_test_ara_core::persistent_id_text(name).unwrap(),
            flavor.name()
        );
        assert!(
            atomik_test_ara_core::persistent_id_text(id)
                .unwrap()
                .starts_with("org.atomik.test.ara.")
        );
        assert!(create.is_some() && init.is_some() && uninit.is_some());
    }
    clean();
}
