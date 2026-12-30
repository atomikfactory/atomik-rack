//! The Reason reader on a small song built here, byte by byte, from the layout the reader
//! documents. Real songs are not in the repository (see `reason_fixtures.rs`), so this is what
//! runs everywhere: the container, the song tree, the audio, and damaged files.

use atomik_interchange::reason::{
    DISK_CHANNEL, Limits, METER_PARAM, Note, ReasonFile, TEMPO_PARAM, TempoChange,
};
use atomik_interchange::x15::Container;
use atomik_interchange::{Error, PPQ};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

const BAR: u32 = 4 * PPQ as u32;
const SECTOR: usize = 512;
const HEADER: usize = 0x34;
const VST3_CLASS: &str = "56534558667350736572756D20320000";

// ---------------------------------------------------------------------------- the song tree

fn leaf(tag: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut out = tag.to_vec();
    out.extend((payload.len() as u32).to_be_bytes());
    out.extend(payload);
    if payload.len() % 2 == 1 {
        out.push(0);
    }
    out
}

fn cat(kind: &[u8; 4], parts: &[Vec<u8>]) -> Vec<u8> {
    let mut payload = kind.to_vec();
    payload.extend(parts.concat());
    leaf(b"CAT ", &payload)
}

fn pstr(s: &str) -> Vec<u8> {
    let mut out = (s.len() as u32).to_be_bytes().to_vec();
    out.extend(s.as_bytes());
    out
}

fn varint(v: i32) -> Vec<u8> {
    let v = v as u32;
    let mut out = vec![(v & 0x7F) as u8];
    let mut rest = v >> 7;
    while rest > 0 {
        out.insert(0, (rest & 0x7F) as u8 | 0x80);
        rest >>= 7;
    }
    out
}

fn device(id: u32, name: &str, type_name: &str, preset: Option<&[u8]>) -> Vec<u8> {
    let mut desc = vec![0; 5];
    desc.push(0xFF);
    desc.extend(id.to_be_bytes());
    desc.extend(pstr(name));
    desc.extend([0; 9]);
    desc.extend(pstr(type_name));
    let mut parts = vec![leaf(b"DESC", &desc)];
    if let Some(p) = preset {
        parts.push(cat(b"PTCH", &[leaf(b"BODY", &[&[0; 5], p].concat())]));
    }
    cat(b"DEVI", &parts)
}

fn clip(start: u32, length: u32, content: Vec<u8>) -> Vec<u8> {
    let mut snic = vec![0; 5];
    snic.extend(start.to_be_bytes());
    snic.extend(length.to_be_bytes());
    cat(b"SNCF", &[leaf(b"SNIC", &snic), content])
}

/// Notes as (delta, key, velocity, length).
fn notes(list: &[(i32, u8, u8, i32)]) -> Vec<u8> {
    let mut p = vec![0; 7];
    p.extend((list.len() as u16).to_be_bytes());
    for &(delta, key, velocity, length) in list {
        p.extend(varint(delta));
        p.extend([key, velocity]);
        p.extend(varint(length));
        p.push(0);
    }
    leaf(b"SNTE", &p)
}

/// Automation points as (delta, value).
fn points(list: &[(i32, i32)]) -> Vec<u8> {
    let mut p = vec![0; 14];
    p.extend((list.len() as u32).to_be_bytes());
    for &(delta, value) in list {
        p.extend(varint(delta));
        p.extend(value.to_be_bytes());
        p.extend([0; 10]);
    }
    leaf(b"SAUT", &p)
}

/// An audio clip's content: the recording starts `rel` ticks from the clip, and is named, or
/// given by index.
fn audio(rel: i32, name: &str, index: u32) -> Vec<u8> {
    let mut p = vec![0; 5];
    p.extend(rel.to_be_bytes());
    p.extend([0; 4]);
    p.extend(pstr(name));
    p.extend(index.to_be_bytes());
    cat(
        b"SASF",
        &[cat(b"SCRF", &[cat(b"CRCF", &[leaf(b"ACRC", &p)])])],
    )
}

fn lane(param: u16, block: bool, clips: &[Vec<u8>]) -> Vec<u8> {
    let lcfm = cat(
        b"LCFM",
        &[leaf(b"LCAI", &[u8::from(block)]), cat(b"SNCT", clips)],
    );
    cat(
        b"LANF",
        &[leaf(b"LASC", &param.to_be_bytes()), cat(b"LCCT", &[lcfm])],
    )
}

fn recording(name: &str, stream: u32, id: [u8; 16]) -> Vec<u8> {
    let mut p = vec![0; 13];
    p.extend(stream.to_be_bytes());
    p.extend([0; 12]);
    p.extend(pstr(name));
    p.extend(id);
    cat(b"TREF", &[leaf(b"TRRI", &p)])
}

fn track(device: u32, lanes: &[Vec<u8>], recordings: &[Vec<u8>]) -> Vec<u8> {
    let mut trdc = vec![0; 9];
    trdc.extend(device.to_be_bytes());
    let mut parts = vec![leaf(b"TRDC", &trdc), cat(b"LNCT", lanes)];
    if !recordings.is_empty() {
        parts.push(cat(b"TRRF", &[cat(b"TRRL", recordings)]));
    }
    cat(b"TRFM", &parts)
}

/// The song stream around the parts of its `RS10` container.
fn song_stream(rs10: &[Vec<u8>]) -> Vec<u8> {
    let info = |key: &str, value: &str| {
        let id = [&[0; 10], key.as_bytes(), &[0]].concat();
        cat(b"WWWI", &[leaf(b"WWID", &id), leaf(b"BODY", &pstr(value))])
    };
    let mut body = b"RS1300".to_vec();
    body.resize(0x80, 0);
    body.extend(cat(b"RS10", rs10));
    cat(
        b"X15S",
        &[
            cat(
                b"WWWI",
                &[info("AUTHOR", "nobody"), info("PROGRAMVERSION", "14.1.0")],
            ),
            leaf(b"BODY", &body),
        ],
    )
}

fn sequencer(tracks: &[Vec<u8>]) -> Vec<u8> {
    let mut trdc = vec![0; 23];
    trdc.extend(98_500u32.to_be_bytes());
    trdc.extend([7, 8, 0]);
    trdc.extend(BAR.to_be_bytes());
    trdc.extend((3 * BAR).to_be_bytes());
    cat(
        b"SQCT",
        &[
            leaf(b"TRDC", &trdc),
            cat(b"TTCT", &[cat(b"TFFM", &[cat(b"TFCT", tracks)])]),
        ],
    )
}

fn preset() -> Vec<u8> {
    let mut p = b"VST3".to_vec();
    p.resize(80, 0x5A);
    p
}

/// The whole song: three devices, the transport, a synth, an audio track.
fn song() -> Vec<u8> {
    let q = PPQ as i32;
    let transport = track(
        0,
        &[
            lane(
                TEMPO_PARAM,
                false,
                &[
                    clip(2 * BAR, BAR, points(&[(0, 98_500), (4 * q, 120_000)])),
                    clip(8 * BAR, BAR, points(&[(-q, 90_000)])),
                ],
            ),
            lane(
                METER_PARAM,
                false,
                &[clip(0, BAR, points(&[(0, (4 << 8) | 3)]))],
            ),
        ],
        &[],
    );
    let synth = track(
        7,
        &[
            lane(
                0,
                false,
                &[
                    clip(4 * BAR, 0, notes(&[])),
                    clip(
                        0,
                        BAR,
                        notes(&[(0, 60, 100, q), (q, 64, 0, 0), (2 * q, 67, 200, 2 * q)]),
                    ),
                    clip(0, BAR, points(&[(0, 5)])),
                    // A clip without its description is left out.
                    cat(b"SNCF", &[notes(&[(0, 1, 1, 1)])]),
                ],
            ),
            lane(0, true, &[clip(0, BAR, notes(&[(0, 60, 100, q)]))]),
        ],
        &[],
    );
    let sound = track(
        9,
        &[lane(
            0,
            false,
            &[
                clip(3 * BAR, BAR, audio(q, "", 1)),
                clip(BAR, BAR, audio(-q, "Take 1", 0)),
                clip(5 * BAR, BAR, audio(0, "gone", 0)),
            ],
        )],
        // The first names its stream, the second only the id of its audio.
        &[
            recording("Take 1", 2, [0; 16]),
            recording("Take 2", 999, [3; 16]),
        ],
    );
    song_stream(&[
        cat(
            b"DEVL",
            &[
                device(7, "Lead", "SubTractor Analog Synth", None),
                device(
                    8,
                    "Big",
                    &format!("vst3.{VST3_CLASS}.Big Synth"),
                    Some(&preset()),
                ),
                device(9, "", DISK_CHANNEL, None),
            ],
        ),
        sequencer(&[transport, synth, sound]),
    ])
}

// ---------------------------------------------------------------------------- the container

/// An audio stream: its 1 KiB header and interleaved frames.
fn audio_stream(channels: u8, rate: u32, id: [u8; 16], samples: &[f32]) -> Vec<u8> {
    let mut h = vec![0x05, 0x13, 0xA9, 0x97];
    h.resize(12, 0);
    h.push(channels);
    h.extend(rate.to_be_bytes());
    h.resize(37, 0);
    h.extend(id);
    h.resize(0x400, 0);
    h.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
    h
}

/// The container of `streams` (id, bytes): the directory over two sectors, and every stream's
/// sectors in falling order, so only a reader that follows the sector lists gets the bytes.
/// Slot B is the live save; slot A is an older one with the first stream only.
fn container(streams: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut sectors: Vec<Vec<u8>> = vec![Vec::new(); 3];
    let mut entries = Vec::new();
    for (id, bytes) in streams {
        let first = sectors.len();
        let parts: Vec<&[u8]> = bytes.chunks(SECTOR).collect();
        sectors.extend(parts.iter().rev().map(|p| p.to_vec()));
        let mut e = id.to_be_bytes().to_vec();
        e.extend((bytes.len() as u64).to_be_bytes());
        e.extend((parts.len() as u64).to_be_bytes());
        for i in 0..parts.len() {
            e.extend(((first + parts.len() - 1 - i) as u64).to_be_bytes());
        }
        entries.push(e);
    }
    let directory = |next: u64, entries: &[Vec<u8>]| {
        let mut d = next.to_be_bytes().to_vec();
        d.extend((entries.len() as u32).to_be_bytes());
        d.extend(entries.join(&[0xC0, 0xCA, 0xC0, 0x1A][..]));
        assert!(d.len() <= SECTOR, "the directory fits its sector");
        d
    };
    let (head, tail) = entries.split_at(1);
    sectors[0] = directory(1, head);
    sectors[1] = directory(u64::MAX, tail);
    sectors[2] = directory(u64::MAX, head);

    let mut out = b"X15_FILE".to_vec();
    out.extend((SECTOR as u32).to_be_bytes());
    out.extend(3u32.to_be_bytes());
    for (generation, sector) in [(1u64, 2u64), (2, 0)] {
        out.extend(generation.to_be_bytes());
        out.extend(sector.to_be_bytes());
        out.extend([0; 2]);
    }
    assert_eq!(out.len(), HEADER);
    for mut s in sectors {
        s.resize(SECTOR, 0);
        out.extend(s);
    }
    out
}

fn streams() -> Vec<(u32, Vec<u8>)> {
    let stereo: Vec<f32> = (0..600).map(|i| i as f32 / 600.0).collect();
    vec![
        (1, song()),
        (2, audio_stream(2, 44_100, [2; 16], &stereo)),
        (3, audio_stream(1, 48_000, [3; 16], &[0.5, -0.5])),
        // Streams that hold no audio: too short, and another kind.
        (4, vec![1, 2, 3]),
        (5, vec![0; 2000]),
    ]
}

/// A file that is removed when the test ends.
struct Tmp(PathBuf);

impl Tmp {
    fn new(bytes: &[u8]) -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let path = std::env::temp_dir().join(format!(
            "atomik-reason-built-{}-{}.reason",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::write(&path, bytes).unwrap();
        Self(path)
    }

    fn open(&self) -> Result<ReasonFile, Error> {
        ReasonFile::open(&self.0, Limits::default())
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn open(bytes: &[u8]) -> Result<ReasonFile, Error> {
    Tmp::new(bytes).open()
}

// ---------------------------------------------------------------------------- the tests

#[test]
fn the_transport_and_the_devices_are_read() {
    let f = open(&container(&streams())).unwrap();
    let s = &f.song;
    let bar = i64::from(BAR);
    assert_eq!(s.version, "14.1.0");
    assert_eq!((s.tempo_bpm, s.signature), (98.5, (7, 8)));
    assert_eq!(s.loop_range, (bar, 3 * bar));
    let step = |tick, bpm, ramp| TempoChange { tick, bpm, ramp };
    assert_eq!(
        s.tempo_map(20.0, 999.0),
        [
            step(0, 98.5, false),
            step(2 * bar, 98.5, true),
            step(3 * bar, 120.0, false),
            // The point sits before its clip.
            step(8 * bar - PPQ, 90.0, false),
        ]
    );
    assert_eq!(s.meter.len(), 1);
    assert_eq!((s.meter[0].tick, s.meter[0].value), (0, (4 << 8) | 3));

    assert_eq!(s.devices.len(), 3);
    let lead = s.device(7).unwrap();
    assert_eq!((lead.name.as_str(), lead.parent), ("Lead", 0xFF));
    assert!(!lead.is_plugin() && lead.vst3_preset.is_none() && lead.vst3_class().is_none());
    assert_eq!(lead.display_type(), "SubTractor Analog Synth");
    let big = s.device(8).unwrap();
    assert!(big.is_plugin());
    assert_eq!(big.display_type(), "Big Synth");
    assert_eq!(big.vst3_class(), Some(VST3_CLASS.to_ascii_lowercase()));
    assert_eq!(big.vst3_preset.as_deref(), Some(&preset()[..]));
    assert_eq!(s.device(9).unwrap().type_name, DISK_CHANNEL);
    assert!(s.device(1).is_none());
}

#[test]
fn note_clips_automation_and_blocks_are_told_apart() {
    let f = open(&container(&streams())).unwrap();
    assert_eq!(f.song.tracks.len(), 2, "the transport is not a track");
    let t = &f.song.tracks[0];
    assert_eq!(t.device, 7);
    assert_eq!((t.automation_clips, t.block_clips), (1, 1));
    let spans: Vec<(i64, i64)> = t.note_clips.iter().map(|c| (c.start, c.length)).collect();
    let bar = i64::from(BAR);
    assert_eq!(spans, [(0, bar), (4 * bar, 1)], "by start, never empty");
    let note = |tick, length, key, velocity| Note {
        tick,
        length,
        key,
        velocity,
    };
    assert_eq!(
        t.note_clips[0].notes,
        [
            note(0, PPQ, 60, 100),
            note(PPQ, 1, 64, 1),
            note(3 * PPQ, 2 * PPQ, 67, 127)
        ]
    );
}

#[test]
fn audio_clips_find_their_recording_by_name_and_by_index() {
    let mut f = open(&container(&streams())).unwrap();
    let t = f.song.tracks[1].clone();
    let recordings: Vec<_> = t.recordings.iter().map(|r| (&*r.name, r.blob)).collect();
    assert_eq!(recordings, [("Take 1", Some(0)), ("Take 2", Some(1))]);
    let clips: Vec<_> = t
        .audio_clips
        .iter()
        .map(|c| (c.start / i64::from(BAR), c.offset, c.recording))
        .collect();
    assert_eq!(clips, [(1, PPQ, Some(0)), (3, -PPQ, Some(1)), (5, 0, None)]);

    let blobs: Vec<_> = f
        .song
        .blobs
        .iter()
        .map(|b| (b.stream, b.channels, b.sample_rate, b.frames))
        .collect();
    assert_eq!(blobs, [(2, 2, 44_100, 300), (3, 1, 48_000, 2)]);
    let stereo = f.read_audio(0).unwrap();
    assert_eq!((stereo.len(), stereo[0].len()), (2, 300));
    for (i, (l, r)) in stereo[0].iter().zip(&stereo[1]).enumerate() {
        assert_eq!(
            (*l, *r),
            ((2 * i) as f32 / 600.0, (2 * i + 1) as f32 / 600.0)
        );
    }
    assert_eq!(f.read_audio(1).unwrap(), [[0.5, -0.5]]);
    assert!(matches!(f.read_audio(2), Err(Error::Format(_))));
}

#[test]
fn the_limits_hold() {
    let tmp = Tmp::new(&container(&streams()));
    let open = |limits| ReasonFile::open(&tmp.0, limits);
    let small = |song_bytes, clip_notes| Limits {
        song_bytes,
        clip_notes,
        ..Limits::default()
    };
    assert!(matches!(open(small(100, 100)), Err(Error::TooLarge(_))));
    assert!(matches!(open(small(1 << 20, 2)), Err(Error::TooLarge(_))));
    let mut f = open(Limits {
        blob_samples: 599,
        ..Limits::default()
    })
    .unwrap();
    assert!(matches!(f.read_audio(0), Err(Error::TooLarge(_))));
    assert!(f.read_audio(1).is_ok());
}

#[test]
fn a_save_that_was_cut_off_falls_back_to_the_one_before() {
    let mut bytes = container(&streams());
    let c = Container::open(&Tmp::new(&bytes).0).unwrap();
    assert_eq!((c.generation, c.streams.len()), (2, 5));
    // The live directory points past the end of the file.
    bytes[HEADER..HEADER + 8].copy_from_slice(&u64::from(u32::MAX).to_be_bytes());
    let c = Container::open(&Tmp::new(&bytes).0).unwrap();
    assert_eq!((c.generation, c.streams.len()), (1, 1));
    let f = open(&bytes).unwrap();
    assert_eq!(f.song.devices.len(), 3);
    assert!(f.song.blobs.is_empty());
    // A directory that names itself as the next one ends in an error, not a loop, and the older
    // save is used again.
    bytes[HEADER..HEADER + 8].copy_from_slice(&0u64.to_be_bytes());
    let c = Container::open(&Tmp::new(&bytes).0).unwrap();
    assert_eq!(c.generation, 1);
}

#[test]
fn a_read_is_cut_at_the_stream_end() {
    let tmp = Tmp::new(&container(&streams()));
    let mut c = Container::open(&tmp.0).unwrap();
    let s = c.stream(4).cloned().unwrap();
    assert_eq!(c.read(&s, 1, 100, 100).unwrap(), [2, 3]);
    assert!(c.read(&s, 3, 100, 100).unwrap().is_empty());
    assert!(matches!(c.read(&s, 0, 3, 2), Err(Error::TooLarge(_))));
    // Bytes across a sector border.
    let s = c.stream(1).cloned().unwrap();
    assert_eq!(c.read(&s, 500, 30, 30).unwrap(), song()[500..530]);
    assert!(c.stream(77).is_none());
}

#[test]
fn another_file_is_refused_and_a_damaged_one_is_an_error() {
    let good = container(&streams());
    assert!(matches!(open(b"X15_FILE"), Err(Error::Unsupported(_))));
    assert!(matches!(open(&[0; 100]), Err(Error::Unsupported(_))));
    let missing = std::env::temp_dir().join("atomik-reason-built-no-such-file");
    assert!(matches!(
        ReasonFile::open(&missing, Limits::default()),
        Err(Error::Io(_))
    ));
    for sector in [0u32, 256, 600, 1 << 27] {
        let mut b = good.clone();
        b[8..12].copy_from_slice(&sector.to_be_bytes());
        assert!(matches!(open(&b), Err(Error::Format(_))), "{sector}");
    }
    // An audio stream with a channel count or a rate no recording has.
    for stream in [
        audio_stream(3, 44_100, [0; 16], &[0.0; 6]),
        audio_stream(2, 100, [0; 16], &[0.0; 6]),
    ] {
        let b = container(&[(1, song()), (2, stream)]);
        assert!(matches!(open(&b), Err(Error::Format(_))));
    }
    // No song stream.
    assert!(matches!(
        open(&container(&[(2, song())])),
        Err(Error::Format(_))
    ));
}

#[test]
fn a_song_without_one_of_its_parts_is_an_error() {
    let only = |stream: Vec<u8>| open(&container(&[(1, stream)]));
    assert!(matches!(
        only(cat(b"XXXX", &[])),
        Err(Error::Unsupported(_))
    ));
    assert!(matches!(only(cat(b"X15S", &[])), Err(Error::Format(_))));
    let body = |b: &[u8]| cat(b"X15S", &[leaf(b"BODY", b)]);
    assert!(matches!(only(body(b"RS0900")), Err(Error::Unsupported(_))));
    assert!(matches!(only(body(b"RS1300")), Err(Error::Format(_))));
    assert!(matches!(
        only(body(&[&b"RS1300"[..], &[0; 200]].concat())),
        Err(Error::Format(_))
    ));
    assert!(matches!(only(song_stream(&[])), Err(Error::Format(_))));
    let no_desc = cat(b"DEVL", &[cat(b"DEVI", &[])]);
    let bad_track = |t: Vec<u8>| song_stream(&[sequencer(&[t])]);
    let bad_clip = |c: Vec<u8>| bad_track(track(7, &[lane(0, false, &[clip(0, 1, c)])], &[]));
    let huge_count = [&[0; 14][..], &u32::MAX.to_be_bytes()].concat();
    for (what, stream) in [
        (
            "a device without DESC",
            song_stream(&[no_desc, sequencer(&[])]),
        ),
        ("no track list", song_stream(&[cat(b"SQCT", &[])])),
        (
            "no track root",
            song_stream(&[cat(b"SQCT", &[cat(b"TTCT", &[])])]),
        ),
        (
            "no tracks",
            song_stream(&[cat(b"SQCT", &[cat(b"TTCT", &[cat(b"TFFM", &[])])])]),
        ),
        ("a track without TRDC", bad_track(cat(b"TRFM", &[]))),
        ("a key past 127", bad_clip(notes(&[(0, 128, 1, 1)]))),
        (
            "a point count past the data",
            bad_clip(leaf(b"SAUT", &huge_count)),
        ),
    ] {
        assert!(matches!(only(stream), Err(Error::Format(_))), "{what}");
    }
    // An empty sequencer is a song without tracks.
    assert!(
        only(song_stream(&[sequencer(&[])]))
            .unwrap()
            .song
            .tracks
            .is_empty()
    );
}

#[test]
fn a_cut_or_changed_file_never_panics() {
    let good = container(&streams());
    for cut in (0..good.len()).step_by(97) {
        if let Ok(mut f) = open(&good[..cut]) {
            for i in 0..f.song.blobs.len() {
                let _ = f.read_audio(i);
            }
        }
    }
    // Every byte of the header and the directories, and the song tree in steps.
    let head = HEADER + 3 * SECTOR;
    for at in (0..HEADER + 160).chain((head..head + song().len()).step_by(3)) {
        let mut b = good.clone();
        b[at] ^= 0xFF;
        let _ = open(&b);
    }
}
