//! The generated documents of `atomik_model::stress`: exact counts, validity and the console
//! switches of the console document.

mod common;

use atomik_model::stress::{
    STRESS_CABLES, STRESS_DEVICES, console_doc, large_song_doc, stress_doc,
};
use atomik_model::{ClipContent, load_project, save_project};
use common::registry;

#[test]
fn a_large_song_has_the_requested_tracks_clips_and_notes() {
    let reg = registry();
    let doc = large_song_doc(&reg, 10, 25, 103);
    assert_eq!(doc.song.tracks.len(), 10);
    let mut clips = 0;
    let mut notes = 0;
    for t in &doc.song.tracks {
        for lane in &t.lanes {
            for c in &lane.clips {
                clips += 1;
                if let ClipContent::Notes(n) = &c.content {
                    notes += n.len();
                }
            }
        }
    }
    assert_eq!((clips, notes), (25, 103));
    doc.validate().expect("generated song is valid");
}

#[test]
fn the_clips_of_a_track_never_overlap() {
    let reg = registry();
    let doc = large_song_doc(&reg, 3, 30, 600);
    for t in &doc.song.tracks {
        let mut end = 0;
        for c in &t.lanes[0].clips {
            assert!(c.start >= end, "clip starts at {} before {end}", c.start);
            end = c.start + c.length;
        }
    }
}

#[test]
fn an_empty_large_song_is_the_bare_document() {
    let reg = registry();
    assert!(large_song_doc(&reg, 0, 5, 5).song.tracks.is_empty());
    let doc = large_song_doc(&reg, 2, 0, 0);
    assert_eq!(doc.song.tracks.len(), 2);
}

#[test]
fn the_console_document_has_gate_and_compressor_on_for_every_strip() {
    let mut reg = atomik_device_sdk::Registry::new();
    atomik_devices::register_all(&mut reg).unwrap();
    let doc = console_doc(&reg, 64);
    assert_eq!(doc.console.channels.len(), 64);
    for ch in &doc.console.channels {
        let dev = doc
            .devices
            .iter()
            .find(|d| d.key == ch.channel)
            .expect("channel device");
        for p in ["gate.on", "comp.on"] {
            assert!(
                dev.params.iter().any(|(k, v)| k == p && *v > 0.5),
                "{p} is on for {}",
                ch.channel.0
            );
        }
    }
    let text = save_project(&doc);
    assert!(load_project(&text, &reg).is_ok());
}

#[test]
fn the_stress_rack_keeps_its_counts() {
    let doc = stress_doc(&registry(), STRESS_DEVICES, STRESS_CABLES);
    assert_eq!(
        (doc.devices.len(), doc.cables.len()),
        (STRESS_DEVICES, STRESS_CABLES)
    );
}

#[test]
fn a_lanes_song_has_exactly_the_requested_automation_lanes() {
    use atomik_model::{LaneKind, stress::lanes_song_doc};
    let reg = registry();
    for want in [0, 1, 200] {
        let doc = lanes_song_doc(&reg, want);
        let got: usize = doc
            .song
            .tracks
            .iter()
            .flat_map(|t| &t.lanes)
            .filter(|l| matches!(l.kind, LaneKind::Automation(_)))
            .filter(|l| !l.clips.is_empty())
            .count();
        assert_eq!(got, want);
        doc.validate().expect("valid");
    }
}

#[test]
fn the_producer_song_has_the_shape_of_a_big_project_and_is_deterministic() {
    use atomik_model::stress::{
        PRODUCER_AUDIO_TRACKS, PRODUCER_CLIPS, PRODUCER_FOLDERS, PRODUCER_INSTRUMENT_TRACKS,
        PRODUCER_NOTES, PRODUCER_RETURNS, producer_song_doc,
    };
    let mut reg = atomik_device_sdk::Registry::new();
    atomik_devices::register_all(&mut reg).unwrap();
    let doc = producer_song_doc(&reg, 7);
    doc.validate().expect("generated song is valid");
    assert_eq!(
        doc.song.tracks.len(),
        PRODUCER_INSTRUMENT_TRACKS + PRODUCER_AUDIO_TRACKS
    );
    let (mut clips, mut notes) = (0, 0);
    for lane in doc.song.tracks.iter().flat_map(|t| &t.lanes) {
        for c in &lane.clips {
            clips += 1;
            if let ClipContent::Notes(n) = &c.content {
                notes += n.len();
            }
        }
    }
    assert_eq!((clips, notes), (PRODUCER_CLIPS, PRODUCER_NOTES));
    assert_eq!(doc.song.org.groups.len(), PRODUCER_FOLDERS);
    assert_eq!(doc.console.channels.len(), doc.song.tracks.len());
    assert!(
        doc.console
            .channels
            .iter()
            .all(|c| atomik_model::insert_chain(&doc, &reg, &c.channel).len() == 2)
    );
    assert_eq!(
        doc.console.returns.iter().flatten().count(),
        PRODUCER_RETURNS
    );
    assert!(!doc.song.markers.is_empty() && doc.song.tempo.len() > 1);
    assert_eq!(
        save_project(&doc),
        save_project(&producer_song_doc(&reg, 7))
    );
}

#[test]
fn the_mapped_insert_chain_reads_equal_the_plain_ones() {
    use atomik_model::stress::producer_song_doc;
    use atomik_model::{CableMap, insert_chain, insert_chain_in, inserts_bypassed};
    let mut reg = atomik_device_sdk::Registry::new();
    atomik_devices::register_all(&mut reg).unwrap();
    let doc = producer_song_doc(&reg, 3);
    let cables = CableMap::new(&doc);
    let strips = doc
        .console
        .channels
        .iter()
        .map(|c| &c.channel)
        .chain(doc.console.master.iter());
    let mut with_chain = 0;
    for key in strips {
        let plain = insert_chain(&doc, &reg, key);
        assert_eq!(insert_chain_in(&doc, &reg, &cables, key), plain, "{key:?}");
        assert_eq!(
            atomik_model::inserts_bypassed_in(&doc, &reg, &cables, key),
            inserts_bypassed(&doc, &reg, key),
            "{key:?}"
        );
        with_chain += usize::from(!plain.is_empty());
    }
    assert!(with_chain >= 64, "only {with_chain} strips have a chain");
}
