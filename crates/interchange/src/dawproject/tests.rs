//! The DAWproject reader against projects built in code.

use super::*;
use crate::testing::{SAMPLE_CLASS, dawproject, sample_dawproject, tiny_wav};
use crate::{Error, PPQ};
use std::io::Cursor;

const BEAT: i64 = PPQ;

fn open(bytes: Vec<u8>) -> Result<DawProjectFile<Cursor<Vec<u8>>>> {
    DawProjectFile::from_reader(Cursor::new(bytes), None, Limits::default())
}

fn read(xml: &str, files: &[(&str, &[u8])]) -> DawProjectFile<Cursor<Vec<u8>>> {
    open(dawproject(xml, files)).expect("the project reads")
}

/// A project with one note track "T" and `lanes` as the arrangement's lane content, `tempo` BPM.
fn one_track(tempo: f64, unit: &str, clips: &str) -> String {
    format!(
        r#"<Project version="1.0"><Application name="Test" version="1"/>
<Transport><Tempo unit="bpm" value="{tempo}"/><TimeSignature numerator="4" denominator="4"/></Transport>
<Structure><Track contentType="notes" id="t" name="T"><Channel role="regular" id="c"/></Track></Structure>
<Arrangement><Lanes timeUnit="{unit}"><Lanes track="t"><Clips>{clips}</Clips></Lanes></Lanes></Arrangement>
</Project>"#
    )
}

fn notes_of(f: &DawProjectFile<Cursor<Vec<u8>>>, clip: usize) -> Vec<(i64, i64, u8, u8)> {
    f.song.tracks[0].note_clips[clip]
        .notes
        .iter()
        .map(|n| (n.tick, n.length, n.key, n.velocity))
        .collect()
}

#[test]
fn the_sample_song_reads_in_full() {
    let mut f = open(sample_dawproject()).unwrap();
    assert_eq!(f.application, "Bitwig Studio 5.0");
    let s = &f.song;
    assert_eq!(s.tempo_bpm, 120.0);
    assert_eq!(s.signature, (4, 4));
    // Lead, Pads and Drums; the master track holds nothing.
    assert_eq!(s.tracks.len(), 3);
    let lead = &s.tracks[0];
    let dev = s.device(lead.device).unwrap();
    assert_eq!(dev.name, "Lead");
    assert_eq!(dev.type_name, format!("vst3.{SAMPLE_CLASS}.Serum 2"));
    assert_eq!(dev.vst3_class().as_deref(), Some(SAMPLE_CLASS));
    assert!(dev.is_plugin());
    assert!(dev.vst3_preset.as_deref().unwrap().starts_with(b"VST3"));
    assert_eq!(dev.display_type(), "Serum 2");
    // The first clip: three notes, velocity 0.5 -> 64, 1 -> 127, 0.25 -> 32.
    let c0 = &lead.note_clips[0];
    assert_eq!((c0.start, c0.length), (0, 8 * BEAT));
    let v: Vec<(i64, u8, u8)> = c0
        .notes
        .iter()
        .map(|n| (n.tick, n.key, n.velocity))
        .collect();
    assert_eq!(v, [(0, 60, 64), (BEAT, 64, 127), (4 * BEAT, 67, 32)]);
    // The looped clip (eight beats over a two-beat loop) repeats its note four times.
    let c1 = &lead.note_clips[1];
    assert_eq!((c1.start, c1.length), (8 * BEAT, 8 * BEAT));
    let t: Vec<i64> = c1.notes.iter().map(|n| n.tick).collect();
    assert_eq!(t, [0, 2 * BEAT, 4 * BEAT, 6 * BEAT]);
    // A built-in device is its name; it is reported.
    let pads = &s.tracks[1];
    assert_eq!(s.device(pads.device).unwrap().type_name, "Polymer");
    assert_eq!(pads.note_clips[0].start, 4 * BEAT);
    assert!(
        s.warnings.iter().any(|w| w.contains("Polymer")),
        "{:?}",
        s.warnings
    );
    assert!(
        s.warnings.iter().any(|w| w.contains("Reverb")),
        "{:?}",
        s.warnings
    );
    // The audio track plays the embedded file from its start for two beats.
    let drums = &s.tracks[2];
    assert_eq!(s.device(drums.device).unwrap().name, "Drums");
    assert_eq!(drums.audio_clips.len(), 1);
    let a = &drums.audio_clips[0];
    assert_eq!(
        (a.start, a.length, a.offset_micros),
        (4 * BEAT, 2 * BEAT, Some(0))
    );
    assert_eq!(drums.recordings[0].name, "loop");
    assert_eq!(s.blobs[0].sample_rate, 48_000);
    assert_eq!(s.blobs[0].channels, 1);
    assert_eq!(s.blobs[0].frames, 24_000);
    match f.audio(0).unwrap() {
        AudioSource::Bytes { bytes, ext } => {
            assert_eq!(ext, "wav");
            assert_eq!(bytes, tiny_wav(24_000, 48_000));
        }
        other => panic!("{other:?}"),
    }
    // Tempo: a ramp 120 -> 140 over beats 8 to 16, a step to 100 at beat 24.
    let map = f.song.tempo_map(20.0, 999.0);
    let v: Vec<(i64, f64, bool)> = map.iter().map(|c| (c.tick, c.bpm, c.ramp)).collect();
    assert_eq!(
        v,
        [
            (0, 120.0, false),
            (8 * BEAT, 120.0, true),
            (16 * BEAT, 140.0, false),
            (24 * BEAT, 100.0, false),
        ]
    );
    let mut w = Vec::new();
    let meter = f.song.meter_map(&mut w);
    assert_eq!(meter.last().map(|m| (m.bar, m.num, m.den)), Some((8, 3, 4)));
}

#[test]
fn beats_and_seconds_timelines_land_in_the_same_place() {
    // 120 BPM: a second is two beats.
    let beats = one_track(
        120.0,
        "beats",
        r#"<Clip time="4" duration="8"><Notes><Note time="2" duration="1" channel="0" key="60" vel="1"/></Notes></Clip>"#,
    );
    let secs = one_track(
        120.0,
        "seconds",
        r#"<Clip time="2" duration="4" contentTimeUnit="seconds"><Notes><Note time="1" duration="0.5" channel="0" key="60" vel="1"/></Notes></Clip>"#,
    );
    let (b, s) = (read(&beats, &[]), read(&secs, &[]));
    assert_eq!(b.song.tracks[0].note_clips, s.song.tracks[0].note_clips);
    let c = &b.song.tracks[0].note_clips[0];
    assert_eq!((c.start, c.length), (4 * BEAT, 8 * BEAT));
    assert_eq!(notes_of(&b, 0), [(2 * BEAT, BEAT, 60, 127)]);
}

#[test]
fn seconds_follow_the_tempo_map() {
    // 60 BPM for 4 beats (4 s), then 120 BPM: a clip at 6 s starts at beat 4 + 2 * 2 = 8.
    let xml = one_track(
        60.0,
        "seconds",
        r#"<Clip time="6" duration="2" contentTimeUnit="seconds"><Notes><Note time="0" duration="1" channel="0" key="60"/></Notes></Clip>"#,
    )
    .replace(
        "<Arrangement>",
        r#"<Arrangement><TempoAutomation unit="bpm" timeUnit="beats"><RealPoint time="0" value="60" interpolation="hold"/><RealPoint time="4" value="120" interpolation="hold"/></TempoAutomation>"#,
    );
    let f = read(&xml, &[]);
    let c = &f.song.tracks[0].note_clips[0];
    assert_eq!(c.start, 8 * BEAT);
    assert_eq!(c.length, 4 * BEAT);
    // One second at 120 BPM is two beats.
    assert_eq!(c.notes[0].length, 2 * BEAT);
}

#[test]
fn play_start_cuts_and_moves_the_content() {
    let xml = one_track(
        120.0,
        "beats",
        r#"<Clip time="8" duration="4" playStart="2"><Notes>
<Note time="1" duration="1" channel="0" key="50"/>
<Note time="2" duration="1" channel="0" key="52"/>
<Note time="5" duration="1" channel="0" key="54"/>
<Note time="7" duration="1" channel="0" key="56"/></Notes></Clip>"#,
    );
    let f = read(&xml, &[]);
    // Content time 2 is at the clip start: notes at 2 and 5 sound (at 0 and 3 beats), the note
    // at 1 is before the play start and the one at 7 is after the clip end.
    assert_eq!(
        notes_of(&f, 0)
            .iter()
            .map(|n| (n.0, n.2))
            .collect::<Vec<_>>(),
        [(0, 52), (3 * BEAT, 54)]
    );
}

#[test]
fn a_loop_with_a_play_start_plays_the_rest_then_repeats_the_loop() {
    let xml = one_track(
        120.0,
        "beats",
        r#"<Clip time="0" duration="7" playStart="1" loopStart="0" loopEnd="2"><Notes>
<Note time="0" duration="0.5" channel="0" key="60"/><Note time="1" duration="0.5" channel="0" key="62"/></Notes></Clip>"#,
    );
    let f = read(&xml, &[]);
    // From 1: key 62 at 0; then the loop (0..2) from beat 1: 60 at 1, 62 at 2, 60 at 3, 62 at 4,
    // 60 at 5, 62 at 6.
    let v: Vec<(i64, u8)> = notes_of(&f, 0).iter().map(|n| (n.0 / BEAT, n.2)).collect();
    assert_eq!(
        v,
        [
            (0, 62),
            (1, 60),
            (2, 62),
            (3, 60),
            (4, 62),
            (5, 60),
            (6, 62)
        ]
    );
}

#[test]
fn disabled_clips_are_left_out_and_reported() {
    let xml = one_track(
        120.0,
        "beats",
        r#"<Clip time="0" duration="4" enable="false"><Notes><Note time="0" duration="1" channel="0" key="60"/></Notes></Clip>
<Clip time="4" duration="4"><Notes><Note time="0" duration="1" channel="0" key="61"/></Notes></Clip>"#,
    );
    let f = read(&xml, &[]);
    assert_eq!(f.song.tracks[0].note_clips.len(), 1);
    assert!(
        f.song
            .warnings
            .iter()
            .any(|w| w.contains("1 disabled clip"))
    );
}

fn audio_project(clip: &str) -> String {
    format!(
        r#"<Project version="1.0"><Application name="Test" version="1"/>
<Transport><Tempo unit="bpm" value="120"/></Transport>
<Structure><Track contentType="audio" id="t" name="A"><Channel role="regular" id="c"/></Track></Structure>
<Arrangement><Lanes timeUnit="beats"><Lanes track="t"><Clips>{clip}</Clips></Lanes></Lanes></Arrangement>
</Project>"#
    )
}

#[test]
fn audio_offsets_come_from_the_play_start_in_seconds_or_warps() {
    let wav = tiny_wav(4_800, 48_000);
    // Audio directly in the clip, content in seconds: play from 0.25 s.
    let direct = audio_project(
        r#"<Clip time="2" duration="1" contentTimeUnit="seconds" playStart="0.25"><Audio channels="1" duration="0.1" sampleRate="48000"><File path="audio/a.wav"/></Audio></Clip>"#,
    );
    let f = read(&direct, &[("audio/a.wav", &wav)]);
    let a = &f.song.tracks[0].audio_clips[0];
    assert_eq!(
        (a.start, a.length, a.offset_micros),
        (2 * BEAT, BEAT, Some(250_000))
    );
    // Warped at the song tempo (one beat per half second): no stretching, offset from the warp.
    let warped = audio_project(
        r#"<Clip time="0" duration="4" contentTimeUnit="beats" playStart="2"><Warps contentTimeUnit="seconds" timeUnit="beats"><Audio channels="1" duration="2" sampleRate="48000"><File path="audio/a.wav"/></Audio><Warp time="0" contentTime="0"/><Warp time="4" contentTime="2"/></Warps></Clip>"#,
    );
    let f = read(&warped, &[("audio/a.wav", &wav)]);
    let a = &f.song.tracks[0].audio_clips[0];
    assert_eq!(
        (a.start, a.length, a.offset_micros),
        (0, 4 * BEAT, Some(1_000_000))
    );
    assert!(!f.song.warnings.iter().any(|w| w.contains("warped")));
    // Stretched to half speed: reported, played at original speed.
    let stretched = warped.replace(r#"contentTime="2"/>"#, r#"contentTime="1"/>"#);
    let f = read(&stretched, &[("audio/a.wav", &wav)]);
    assert!(
        f.song.warnings.iter().any(|w| w.contains("warped")),
        "{:?}",
        f.song.warnings
    );
}

#[test]
fn a_file_that_starts_after_the_clip_moves_the_clip_start() {
    let wav = tiny_wav(4_800, 48_000);
    // The warp puts file time 0 one beat into the clip.
    let xml = audio_project(
        r#"<Clip time="0" duration="4" contentTimeUnit="beats"><Warps contentTimeUnit="seconds" timeUnit="beats"><Audio channels="1" duration="1" sampleRate="48000"><File path="audio/a.wav"/></Audio><Warp time="1" contentTime="0"/><Warp time="3" contentTime="1"/></Warps></Clip>"#,
    );
    let f = read(&xml, &[("audio/a.wav", &wav)]);
    let a = &f.song.tracks[0].audio_clips[0];
    assert_eq!(
        (a.start, a.length, a.offset_micros),
        (BEAT, 3 * BEAT, Some(0))
    );
}

#[test]
fn missing_and_unsafe_audio_files_are_reported_not_fatal() {
    let clip = |path: &str| {
        audio_project(&format!(
            r#"<Clip time="0" duration="1" contentTimeUnit="seconds"><Audio channels="1" duration="1" sampleRate="48000"><File path="{path}"/></Audio></Clip>
<Clip time="2" duration="1" contentTimeUnit="seconds"><Audio channels="1" duration="1" sampleRate="48000"><File path="audio/a.wav"/></Audio></Clip>"#
        ))
    };
    let wav = tiny_wav(4_800, 48_000);
    for path in ["audio/gone.wav", "../a.wav", "/etc/passwd", "audio/../../x"] {
        let f = read(&clip(path), &[("audio/a.wav", &wav)]);
        assert_eq!(f.song.tracks[0].audio_clips.len(), 1, "{path}");
        assert!(f.song.warnings.iter().any(|w| w.contains(path)), "{path}");
    }
}

#[test]
fn external_audio_is_found_next_to_the_project() {
    let dir = std::env::temp_dir().join(format!("atomik-daw-ext-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("samples")).unwrap();
    std::fs::write(dir.join("samples/x.wav"), tiny_wav(480, 48_000)).unwrap();
    let xml = audio_project(
        r#"<Clip time="0" duration="1" contentTimeUnit="seconds"><Audio channels="1" duration="0.01" sampleRate="48000"><File path="samples/x.wav" external="true"/></Audio></Clip>"#,
    );
    let mut f = DawProjectFile::from_reader(
        Cursor::new(dawproject(&xml, &[])),
        Some(&dir),
        Limits::default(),
    )
    .unwrap();
    assert_eq!(f.song.tracks[0].audio_clips.len(), 1);
    assert_eq!(
        f.audio(0).unwrap(),
        AudioSource::File(dir.join("samples/x.wav"))
    );
    // Without a folder the same file is missing.
    let f = read(&xml, &[]);
    assert!(f.song.tracks.is_empty());
    assert!(f.song.warnings.iter().any(|w| w.contains("samples/x.wav")));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_clip_can_reference_another_timelines_content() {
    let xml = one_track(
        120.0,
        "beats",
        r#"<Clip time="0" duration="2"><Notes id="shared"><Note time="0" duration="1" channel="0" key="60"/></Notes></Clip>
<Clip time="4" duration="2" reference="shared"/>"#,
    );
    let f = read(&xml, &[]);
    assert_eq!(f.song.tracks[0].note_clips.len(), 2);
    assert_eq!(f.song.tracks[0].note_clips[1].notes.len(), 1);
}

#[test]
fn a_track_with_notes_and_audio_becomes_two_tracks() {
    let wav = tiny_wav(4_800, 48_000);
    let xml = r#"<Project version="1.0"><Application name="Test" version="1"/>
<Structure><Track contentType="audio notes" id="t" name="Both"><Channel role="regular" id="c"/></Track></Structure>
<Arrangement><Lanes timeUnit="beats"><Lanes track="t"><Clips>
<Clip time="0" duration="2"><Notes><Note time="0" duration="1" channel="0" key="60"/></Notes></Clip>
<Clip time="2" duration="1" contentTimeUnit="seconds"><Audio channels="1" duration="0.1" sampleRate="48000"><File path="a.wav"/></Audio></Clip>
</Clips></Lanes></Lanes></Arrangement></Project>"#;
    let f = read(xml, &[("a.wav", &wav)]);
    assert_eq!(f.song.tracks.len(), 2);
    assert_eq!(f.song.tracks[0].note_clips.len(), 1);
    assert_eq!(f.song.tracks[1].audio_clips.len(), 1);
    assert_eq!(f.song.devices.len(), 2);
}

#[test]
fn clap_and_vst2_plugins_are_named_not_matched_by_id() {
    let xml = one_track(120.0, "beats", "").replace(
        r#"<Channel role="regular" id="c"/>"#,
        r#"<Channel role="regular" id="c"><Devices><ClapPlugin deviceID="org.surge-synth-team.surge-xt" deviceName="Surge XT" deviceRole="instrument"><State path="p.clap-preset"/></ClapPlugin></Devices></Channel>"#,
    );
    // A track with no clips is not listed, so give it one.
    let xml = xml.replace(
        "<Clips></Clips>",
        r#"<Clips><Clip time="0" duration="1"><Notes><Note time="0" duration="1" channel="0" key="60"/></Notes></Clip></Clips>"#,
    );
    let f = read(&xml, &[("p.clap-preset", b"x")]);
    let d = f.song.device(f.song.tracks[0].device).unwrap();
    assert_eq!(d.type_name, "clap.org_surge-synth-team_surge-xt.Surge XT");
    assert!(d.is_plugin());
    assert_eq!(d.vst3_class(), None);
    assert_eq!(d.display_type(), "Surge XT");
    assert!(d.vst3_preset.is_none());
    assert!(f.song.warnings.iter().any(|w| w.contains("Surge XT")));
}

#[test]
fn a_project_that_is_not_one_is_refused() {
    use crate::testing::stored_zip;
    assert!(matches!(
        open(b"not a zip at all".to_vec()),
        Err(Error::Unsupported(_))
    ));
    assert!(matches!(
        open(stored_zip(&[("other.txt", b"x")])),
        Err(Error::Unsupported(_))
    ));
    assert!(matches!(
        open(stored_zip(&[("project.xml", b"<Song/>")])),
        Err(Error::Unsupported(_))
    ));
    assert!(matches!(
        open(stored_zip(&[("project.xml", b"<Project version=\"1.0\"")])),
        Err(Error::Format(_))
    ));
}

#[test]
fn the_limits_hold() {
    let notes: String = (0..50)
        .map(|i| format!(r#"<Note time="{i}" duration="1" channel="0" key="60"/>"#))
        .collect();
    let xml = one_track(
        120.0,
        "beats",
        &format!(r#"<Clip time="0" duration="64"><Notes>{notes}</Notes></Clip>"#),
    );
    let bytes = dawproject(&xml, &[]);
    let tight = |f: fn(&mut Limits)| {
        let mut l = Limits::default();
        f(&mut l);
        DawProjectFile::from_reader(Cursor::new(bytes.clone()), None, l)
    };
    assert!(matches!(
        tight(|l| l.xml_bytes = 100),
        Err(Error::TooLarge(_))
    ));
    assert!(matches!(
        tight(|l| l.elements = 20),
        Err(Error::TooLarge(_))
    ));
    assert!(matches!(tight(|l| l.depth = 3), Err(Error::TooLarge(_))));
    assert!(matches!(tight(|l| l.entries = 1), Err(Error::TooLarge(_))));
    let f = tight(|l| l.clip_notes = 10).unwrap();
    assert_eq!(f.song.tracks[0].note_clips[0].notes.len(), 10);
    assert!(f.song.warnings.iter().any(|w| w.contains("notes")));
    // A loop of a tiny region over a long clip stops at the repeat limit.
    let looped = one_track(
        120.0,
        "beats",
        r#"<Clip time="0" duration="100000" loopStart="0" loopEnd="0.001"><Notes><Note time="0" duration="0.0005" channel="0" key="60"/></Notes></Clip>"#,
    );
    let f = DawProjectFile::from_reader(
        Cursor::new(dawproject(&looped, &[])),
        None,
        Limits {
            loop_repeats: 50,
            ..Limits::default()
        },
    )
    .unwrap();
    assert_eq!(f.song.tracks[0].note_clips[0].notes.len(), 51);
    assert!(f.song.warnings.iter().any(|w| w.contains("loop repeats")));
}

#[test]
fn hostile_numbers_do_not_panic() {
    for v in ["1e308", "-1e308", "NaN", "inf", "0", "-1", "4e18"] {
        let xml = one_track(
            v.parse().unwrap_or(120.0),
            "seconds",
            &format!(
                r#"<Clip time="{v}" duration="{v}" playStart="{v}" loopStart="{v}" loopEnd="1" contentTimeUnit="seconds"><Notes><Note time="{v}" duration="{v}" channel="0" key="{v}" vel="{v}"/></Notes></Clip>
<Clip time="0" duration="2" playStop="{v}"><Warps contentTimeUnit="seconds" timeUnit="beats"><Audio channels="{v}" duration="{v}" sampleRate="{v}"><File path="a"/></Audio><Warp time="{v}" contentTime="{v}"/><Warp time="{v}" contentTime="0"/></Warps></Clip>"#
            ),
        );
        let _ = parse_xml(xml.as_bytes(), Limits::default());
    }
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(64))]

    #[test]
    fn random_bytes_never_panic(data in proptest::collection::vec(proptest::prelude::any::<u8>(), 0..2000)) {
        let _ = parse_xml(&data, Limits::default());
        let _ = open(data);
    }

    #[test]
    fn a_damaged_sample_never_panics(at in proptest::prelude::any::<usize>(), byte in proptest::prelude::any::<u8>(), cut in proptest::prelude::any::<usize>()) {
        let mut z = sample_dawproject();
        let n = z.len();
        z[at % n] = byte;
        z.truncate(n - cut % n);
        if let Ok(mut f) = open(z) {
            for i in 0..f.song.blobs.len() {
                let _ = f.audio(i);
            }
        }
    }
}
