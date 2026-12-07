//! The `run_command` allow-list against the app's real command registry: every allowed id is a
//! registry command whose arguments match, every other id is refused with a sentence, and a
//! random use of the allowed commands is one undo step that undo takes back.

use super::*;
use crate::assist::test_support::{add_clip, add_track, core};
use crate::sink::RecordingSink;
use atomik_model::assist_commands::{ALLOWED, PALETTE, TRACK_TOOLS};
use atomik_ui::keymap::Registry;
use atomik_ui::note_tool_args::{TRACK_TOOL_ARGS, parse_note_tool};
use proptest::prelude::*;
use serde_json::{Value, json};

type Core = crate::app_core::AppCore<RecordingSink>;

/// Bass (`t1`, clip `c1`, 8 notes), lead (`t2`, clips `c2` and `c3`), an empty second lane on `t1`.
fn song() -> Core {
    let mut c = core();
    let bass = add_track(&mut c, "Bass");
    add_clip(&mut c, &bass, 1, 4, 8, Some("Riff"));
    let lead = add_track(&mut c, "Lead");
    add_clip(&mut c, &lead, 1, 2, 24, Some("Tune"));
    add_clip(&mut c, &lead, 5, 1, 4, Some("Tail"));
    c.apply_command(atomik_model::Command::Song(
        atomik_model::SongCommand::AddNoteLane {
            device: bass,
            name: None,
        },
    ))
    .unwrap();
    c
}

fn draft(ops: Value) -> ProposalDraft {
    ProposalDraft {
        request: "r1".to_owned(),
        created: "2026-12-06T10:00:00Z".to_owned(),
        title: "Commands".to_owned(),
        summary: String::new(),
        items: vec![ProposalItem {
            id: "i1".to_owned(),
            title: "commands".to_owned(),
            depends_on: Vec::new(),
            ops: serde_json::from_value(ops).expect("the ops parse"),
        }],
    }
}

fn cmd(id: &str, args: Value) -> Value {
    json!({"op": "run_command", "id": id, "args": args})
}

/// One valid use of each allowed command on [`song`].
fn case(id: &str) -> Value {
    let args = match id {
        "sequencer.clip_color" => json!({"clips": ["c1", "c2"], "color": "purple"}),
        "sequencer.extend_to_next_clip" => json!({"clips": ["c2"]}),
        "sequencer.extend_to_previous_clip" => json!({"clips": ["c3"]}),
        "sequencer.join" => json!({"clips": ["c2", "c3"]}),
        "sequencer.lane_color" => json!({"lane": "t1.l1", "color": "orange"}),
        "sequencer.reverse_clips" => json!({"clips": ["c1"], "mode": "starts"}),
        "sequencer.split_at_playhead" => json!({"clips": ["c1"], "bar": 3}),
        "sequencer.toggle_lane_mute" => json!({"lane": "t1.l2", "muted": true}),
        "sequencer.toggle_mute" => json!({"clips": ["c3"], "muted": true}),
        "sequencer.track_color" => json!({"tracks": ["t1", "t2"], "color": "blue"}),
        "sequencer.track_tool" => json!({"tracks": ["t2"], "tool": "transpose:-12"}),
        other => panic!("no case for {other}: add one"),
    };
    cmd(id, args)
}

#[test]
fn every_allowed_id_is_a_registry_command_and_its_choices_are_the_commands_own() {
    let registry = Registry::bundled();
    for c in ALLOWED {
        let def = registry
            .get(c.id)
            .unwrap_or_else(|| panic!("{} is not a registry command", c.id));
        // A command with choices takes only choices the registry knows.
        let accepts = |value: &str| def.args.is_some_and(|k| k.accepts(value));
        match c.id {
            "sequencer.reverse_clips" => assert!(accepts("bars") && accepts("starts")),
            "sequencer.clip_color" | "sequencer.lane_color" => {
                assert!(accepts("track"), "{}", c.id);
                for (n, _) in PALETTE {
                    assert!(accepts(n), "{}: {n}", c.id);
                }
            }
            "sequencer.track_color" => {
                assert!(accepts("none"));
                for (n, _) in PALETTE {
                    assert!(accepts(n), "{n}");
                }
            }
            "sequencer.track_tool" => {
                assert!(accepts("quantize"));
                for tool in TRACK_TOOLS {
                    assert!(accepts(tool), "{tool}");
                }
                assert_eq!(TRACK_TOOL_ARGS[0], "quantize");
                assert_eq!(&TRACK_TOOL_ARGS[1..], &TRACK_TOOLS[..]);
            }
            // The rest take no choice: what they act on is named in the op.
            _ => assert!(
                def.args.is_none(),
                "{} takes a choice the op does not name",
                c.id
            ),
        }
    }
}

#[test]
fn the_palette_is_the_one_of_the_menus() {
    for (name, rgb) in PALETTE {
        let (_, menu) = atomik_ui::marker_edit::PALETTE
            .iter()
            .find(|(n, _)| *n == name)
            .unwrap_or_else(|| panic!("{name} is not a menu colour"));
        assert_eq!(&rgb, menu, "{name}");
    }
    assert_eq!(PALETTE.len(), atomik_ui::marker_edit::PALETTE.len());
}

#[test]
fn a_track_tool_is_what_the_menu_applies() {
    // The command compiles to the same edit the pane sends for the same argument.
    for arg in TRACK_TOOLS {
        let mut by_op = song();
        let mut by_menu = song();
        let tool = parse_note_tool(arg, 0).unwrap_or_else(|| panic!("{arg} is not a note tool"));
        let clips: Vec<atomik_model::ClipId> = by_menu.doc().song.tracks[1].lanes[0]
            .clips
            .iter()
            .map(|c| c.id)
            .collect();
        let menu = by_menu.apply_command(atomik_model::Command::Song(
            atomik_model::SongCommand::ApplyNoteTool {
                clips,
                selection: None,
                tool,
            },
        ));
        let report = by_op.assist_propose(draft(json!([cmd(
            "sequencer.track_tool",
            json!({"tracks": ["t2"], "tool": arg})
        )])));
        match (menu, report) {
            (Ok(_), Ok(r)) => {
                by_op.assist_accept(&r.id, None).unwrap();
                assert_eq!(by_op.doc(), by_menu.doc(), "{arg}");
            }
            // A tool that would change nothing is refused by both.
            (Err(_), Err(_)) => {}
            (m, o) => panic!("{arg}: menu {m:?}, op {:?}", o.map(|r| r.id)),
        }
    }
}

#[test]
fn every_allowed_command_is_undoable_in_one_step() {
    for c in ALLOWED {
        let mut core = song();
        let before = core.doc().clone();
        let depth = core.document().undo_depth();
        let report = core
            .assist_propose(draft(json!([case(c.id)])))
            .unwrap_or_else(|e| panic!("{}: {e}", c.id));
        assert!(!report.destructive, "{}", c.id);
        assert_eq!(core.doc(), &before, "{}: a draft changes nothing", c.id);
        core.assist_accept(&report.id, None).unwrap();
        assert_ne!(core.doc(), &before, "{} changed nothing", c.id);
        assert_eq!(core.document().undo_depth(), depth + 1, "{}", c.id);
        assert!(core.undo(), "{}", c.id);
        assert_eq!(core.doc(), &before, "{}: undo restores the song", c.id);
    }
}

#[test]
fn every_registry_command_that_is_not_on_the_list_is_refused_with_a_sentence() {
    let registry = Registry::bundled();
    let allowed: Vec<&str> = ALLOWED.iter().map(|c| c.id).collect();
    let mut core = song();
    let before = core.doc().clone();
    let mut refused = 0;
    for def in registry.commands() {
        if allowed.contains(&def.id) {
            continue;
        }
        let e = core
            .assist_propose(draft(json!([cmd(def.id, json!({"clips": ["c1"]}))])))
            .expect_err(def.id);
        assert!(
            e.contains("is not a command the assistant may run") && e.contains(def.id),
            "{}: {e}",
            def.id
        );
        refused += 1;
    }
    assert_eq!(refused + allowed.len(), registry.commands().len());
    assert!(core.assist().proposals().is_empty());
    assert_eq!(core.doc(), &before);
    // The families the allow-list leaves out on purpose are in the registry, so the test is not
    // empty: files, settings, windows, transport, recording, plugins, undo.
    for id in [
        "file.save",
        "file.open",
        "audio.plugins",
        "audio.settings",
        "edit.undo",
        "edit.redo",
        "transport.play",
        "transport.record",
        "view.theme",
        "window.new_song",
    ] {
        assert!(registry.get(id).is_some(), "{id} is a registry command");
        assert!(!allowed.contains(&id), "{id} must not be allowed");
    }
}

#[test]
fn the_allow_list_has_no_file_dialog_network_window_or_transport_command() {
    for c in ALLOWED {
        let family = c.id.split('.').next().unwrap();
        assert!(
            family == "sequencer",
            "{}: only the sequencer's song edits are allowed so far",
            c.id
        );
        for bad in [
            "open",
            "save",
            "export",
            "import",
            "bounce",
            "freeze",
            "record",
            "transport",
            "undo",
            "redo",
            "scan",
            "settings",
            "dialog",
            "panel",
        ] {
            assert!(!c.id.contains(bad), "{} looks like a {bad} command", c.id);
        }
    }
}

// ------------------------------------------------------------------ property

/// A random valid use of one allowed command on [`song`] (some are refused after the ones
/// before them, which is no case).
fn command_strategy() -> impl Strategy<Value = Value> {
    let clip = || prop::sample::select(vec!["c1", "c2", "c3"]);
    let color = || prop::sample::select(vec!["red", "orange", "yellow", "green", "blue", "purple"]);
    prop_oneof![
        (clip(), color()).prop_map(|(c, k)| cmd(
            "sequencer.clip_color",
            json!({"clips": [c], "color": k})
        )),
        clip().prop_map(|c| cmd("sequencer.extend_to_next_clip", json!({"clips": [c]}))),
        clip().prop_map(|c| cmd(
            "sequencer.extend_to_previous_clip",
            json!({"clips": [c]})
        )),
        Just(cmd("sequencer.join", json!({"clips": ["c2", "c3"]}))),
        (1u32..3, color()).prop_map(|(l, k)| cmd(
            "sequencer.lane_color",
            json!({"lane": format!("t1.l{l}"), "color": k})
        )),
        (clip(), prop::sample::select(vec!["bars", "starts"])).prop_map(|(c, m)| cmd(
            "sequencer.reverse_clips",
            json!({"clips": [c], "mode": m})
        )),
        (clip(), 1u32..6).prop_map(|(c, b)| cmd(
            "sequencer.split_at_playhead",
            json!({"clips": [c], "bar": b})
        )),
        (1u32..3, any::<bool>()).prop_map(|(l, m)| cmd(
            "sequencer.toggle_lane_mute",
            json!({"lane": format!("t1.l{l}"), "muted": m})
        )),
        (clip(), any::<bool>()).prop_map(|(c, m)| cmd(
            "sequencer.toggle_mute",
            json!({"clips": [c], "muted": m})
        )),
        (1u32..3, color()).prop_map(|(t, k)| cmd(
            "sequencer.track_color",
            json!({"tracks": [format!("t{t}")], "color": k})
        )),
        (1u32..3, prop::sample::select(TRACK_TOOLS.to_vec())).prop_map(|(t, tool)| cmd(
            "sequencer.track_tool",
            json!({"tracks": [format!("t{t}")], "tool": tool})
        )),
        (1u32..3, 1u32..3).prop_map(|(t, g)| cmd(
            "sequencer.track_tool",
            json!({"tracks": [format!("t{t}")], "tool": "quantize", "grid_beats": f64::from(g) * 0.25})
        )),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    /// Accept, with or without a preview, then undo: the song is as it was, in one step.
    #[test]
    fn accept_then_undo_restores_the_song(
        ops in proptest::collection::vec(command_strategy(), 1..5),
        preview_first in any::<bool>(),
    ) {
        let mut c = song();
        let before = c.doc().clone();
        let Ok(report) = c.assist_propose(draft(Value::Array(ops))) else { return Ok(()); };
        prop_assert_eq!(c.doc(), &before, "a draft changes nothing");
        let depth = c.document().undo_depth();
        if preview_first {
            c.assist_preview(&report.id, None).unwrap();
        }
        c.assist_accept(&report.id, None).unwrap();
        let after = c.doc().clone();
        if c.document().undo_depth() == depth {
            prop_assert_eq!(&after, &before);
        } else {
            prop_assert_eq!(c.document().undo_depth(), depth + 1, "one undo step");
            prop_assert!(c.undo());
            prop_assert_eq!(c.doc(), &before);
            prop_assert!(c.redo());
            prop_assert_eq!(c.doc(), &after);
        }
    }
}
