//! Songs and helpers for the tests of the summary and the tools.

use super::tools::{RequestLimits, ToolRegistry, ToolResult};
use super::{ProposalDraft, ProposalItem};
use crate::app_core::{AppCore, default_registry};
use crate::sink::RecordingSink;
use atomik_core::PPQ;
use atomik_model::{
    Clip, ClipContent, ClipId, Command, CreateOptions, CreateSource, DeviceKey, Note, SongCommand,
    WorkflowCommand, empty_doc,
};
use serde_json::{Value, json};

/// The instrument type the tests use.
pub const SYNTH: &str = "atomik.poly-synth";
/// Ticks per 4/4 bar.
pub const BAR: i64 = 4 * PPQ;

/// An empty song on a headless app core.
pub fn core() -> AppCore<RecordingSink> {
    AppCore::with_registry(RecordingSink::new(), default_registry(), empty_doc(), None)
}

/// A note clip at `start` for `length` ticks with notes of one quarter each at the given
/// `(tick, key)`.
pub fn note_clip(start: i64, length: i64, notes: &[(i64, u8)]) -> Clip {
    Clip {
        id: ClipId(0),
        start,
        length,
        offset: 0,
        loop_length: None,
        muted: false,
        scale: None,
        param_lanes: Vec::new(),
        midi: Default::default(),
        groove: None,
        follow_song_key: true,
        pattern_offset: 0,
        controllers: Vec::new(),
        name: None,
        color: None,
        grid: None,
        content: ClipContent::Notes(
            notes
                .iter()
                .map(|&(tick, key)| Note::new(tick, PPQ, key, 0.8))
                .collect(),
        ),
    }
}

/// Adds a synth track named `name` (by commands) and returns its device key.
pub fn add_track(c: &mut AppCore<RecordingSink>, name: &str) -> DeviceKey {
    c.apply_command(Command::Workflow(WorkflowCommand::CreateInstrument {
        index: usize::MAX,
        source: CreateSource::Type(SYNTH.to_owned()),
        key: None,
        options: CreateOptions::default(),
    }))
    .unwrap();
    let key = c.doc().song.tracks.last().unwrap().device.clone();
    c.apply_command(Command::Rename {
        key: key.clone(),
        name: name.to_owned(),
    })
    .unwrap();
    key
}

/// Adds a clip of `bars` bars at bar `bar` (1-based) on lane 0 of `track`, with `notes` notes one
/// sixteenth long, and returns nothing: the alias map finds it.
pub fn add_clip(
    c: &mut AppCore<RecordingSink>,
    track: &DeviceKey,
    bar: i64,
    bars: i64,
    notes: usize,
    name: Option<&str>,
) {
    let list: Vec<(i64, u8)> = (0..notes)
        .map(|i| (((i as i64) * PPQ / 4) % (bars * BAR), 36 + (i % 24) as u8))
        .collect();
    c.apply_command(Command::Song(SongCommand::AddClip {
        device: track.clone(),
        lane: 0,
        clip: Clip {
            name: name.map(str::to_owned),
            ..note_clip((bar - 1) * BAR, bars * BAR, &list)
        },
    }))
    .unwrap();
}

/// Runs `ops` as one proposal and accepts it (the user's part, done by the test).
pub fn run(c: &mut AppCore<RecordingSink>, ops: Value) {
    let n = c.assist().proposals().len() + 1;
    let draft = ProposalDraft {
        request: format!("setup{n}"),
        created: "2026-12-04T10:00:00Z".to_owned(),
        title: format!("setup {n}"),
        summary: String::new(),
        items: vec![ProposalItem {
            id: "i1".to_owned(),
            title: "setup".to_owned(),
            depends_on: Vec::new(),
            ops: serde_json::from_value(ops).expect("ops parse"),
        }],
    };
    let report = c.assist_propose(draft).unwrap_or_else(|e| panic!("{e}"));
    c.assist_accept(&report.id, None)
        .unwrap_or_else(|e| panic!("{e}"));
}

/// A small song: three tracks with an effect, clips, a second lane, a key, chords, two sections,
/// a marker and a mix.
pub fn small_song() -> AppCore<RecordingSink> {
    let mut c = core();
    run(
        &mut c,
        json!([
            {"op": "create_instrument", "type_id": SYNTH, "name": "Drums"},
            {"op": "create_instrument", "type_id": SYNTH, "name": "Bass"},
            {"op": "create_instrument", "type_id": SYNTH, "name": "Lead"}
        ]),
    );
    run(
        &mut c,
        json!([
            {"op": "set_tempo", "bpm": 92},
            {"op": "set_key", "root": "A", "scale": "natural_minor"},
            {"op": "write_chords", "mode": "replace", "chords": [
                {"bar": 1, "symbol": "Am", "beats": 8}, {"bar": 3, "symbol": "F", "beats": 8},
                {"bar": 5, "symbol": "C", "beats": 8}, {"bar": 7, "symbol": "G", "beats": 8}]},
            {"op": "add_section", "name": "intro", "from_bar": 1, "to_bar": 4},
            {"op": "add_section", "name": "verse", "from_bar": 5, "to_bar": 8},
            {"op": "add_marker", "bar": 5, "name": "Drop"},
            {"op": "add_device", "type_id": "atomik.eq", "track": "t2"},
            {"op": "add_clip", "lane": "t1.l1", "start_bar": 5, "bars": 4, "name": "groove",
             "notes": [
                {"start": 0, "len": 1, "key": "C2", "vel": 100},
                {"start": 1, "len": 0.5, "key": "D2", "vel": 90},
                {"start": 2.1, "len": 0.25, "key": "F#2", "vel": 64},
                {"start": 5.5, "len": 2, "key": 41, "vel": 127}]},
            {"op": "add_clip", "lane": "t2.l1", "start_bar": 1, "bars": 4,
             "notes": [{"start": 0, "len": 2, "key": "A1"}, {"start": 8, "len": 2, "key": "F1"}]},
            {"op": "add_clip", "lane": "t3.l1", "start_bar": 3, "bars": 2,
             "notes": [{"start": 0, "len": 1, "key": "E4"}]},
            {"op": "add_note_lane", "track": "t3", "name": "counter", "ref": "$L"},
            {"op": "add_clip", "lane": "$L", "start_bar": 7, "bars": 1,
             "notes": [{"start": 0, "len": 1, "key": "A4"}]},
            {"op": "set_mix", "track": "t1", "fader_db": -3},
            {"op": "set_mix", "track": "t2", "fader_db": -6, "pan": -0.3,
             "send": {"slot": 1, "level_db": -12}},
            {"op": "set_mix", "track": "t3", "mute": true}
        ]),
    );
    c.sink_mut().take();
    c
}

/// A song of `tracks` synth tracks, each with `clips` clips of four bars and a few notes, a key,
/// chords and sections.
pub fn big_song(tracks: usize, clips: usize) -> AppCore<RecordingSink> {
    let mut c = core();
    for i in 0..tracks {
        let key = add_track(&mut c, &format!("Track name {}", i + 1));
        for k in 0..clips {
            add_clip(
                &mut c,
                &key,
                1 + 4 * k as i64,
                4,
                8 + (k % 5) * 8,
                Some(&format!("pattern {}", k + 1)),
            );
        }
    }
    run(
        &mut c,
        json!([
            {"op": "set_tempo", "bpm": 128},
            {"op": "set_key", "root": "F#", "scale": "dorian"},
            {"op": "write_chords", "mode": "replace", "chords": [
                {"bar": 1, "symbol": "F#m7", "beats": 8}, {"bar": 3, "symbol": "B", "beats": 8}]},
            {"op": "add_section", "name": "intro", "from_bar": 1, "to_bar": 8},
            {"op": "add_section", "name": "drop", "from_bar": 9, "to_bar": 24}
        ]),
    );
    c.sink_mut().take();
    c
}

/// Begins a request on `c` (default limits) and returns its id.
pub fn begin(c: &mut AppCore<RecordingSink>) -> String {
    c.assist_begin_request("2026-12-04T10:00:00Z", 0, false)
        .expect("a request begins")
}

/// Calls a tool of `tools` with `args` for the running request, at time 0.
pub fn call(
    c: &mut AppCore<RecordingSink>,
    tools: &ToolRegistry,
    name: &str,
    args: Value,
) -> ToolResult {
    c.assist_tool_call(tools, name, &args.to_string(), 0)
}

/// Limits that stop nothing the tests do (for the tests that are not about a limit).
pub fn roomy() -> RequestLimits {
    RequestLimits {
        tool_calls: 10_000,
        ..RequestLimits::default()
    }
}

/// The summary with its revision number replaced, so a golden does not move when the number of
/// steps that built the song does.
pub fn normalise(text: &str) -> String {
    let mut out = String::new();
    for line in text.lines() {
        match line.find(" rev=") {
            Some(i) => {
                let rest = &line[i + 5..];
                let end = rest.find(' ').unwrap_or(rest.len());
                out.push_str(&line[..i + 5]);
                out.push('N');
                out.push_str(&rest[end..]);
            }
            None => out.push_str(line),
        }
        out.push('\n');
    }
    out
}

/// Compares `actual` with the golden `tests/golden/assist/<name>`; `ATOMIK_UPDATE_GOLDEN=1`
/// writes it.
pub fn golden(name: &str, actual: &str) {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden/assist")
        .join(name);
    if std::env::var_os("ATOMIK_UPDATE_GOLDEN").is_some_and(|v| v == "1") {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, actual).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(&path)
        .unwrap_or_else(|_| {
            panic!(
                "missing golden {}; run with ATOMIK_UPDATE_GOLDEN=1",
                path.display()
            )
        })
        .replace("\r\n", "\n");
    assert!(
        expected == actual,
        "{} differs (regenerate with ATOMIK_UPDATE_GOLDEN=1)\n--- expected\n{expected}\n--- actual\n{actual}",
        path.display()
    );
}
