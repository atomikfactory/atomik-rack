//! The commands the assistant may run: the allow-list behind the `run_command` op.
//!
//! `run_command` names a command of the application's command registry (the ids of the command
//! palette and the keymap) and the things it acts on **in the op**: clips, tracks and lanes by
//! alias, a bar, a colour. It never acts on what the user has selected. Only the ids of
//! [`ALLOWED`] compile; every other id, a registry one or not, is refused with a sentence
//! ([`refusal`]).
//!
//! What is on the list is what a user can undo and check: edits of the song that need no file,
//! no dialog, no network, no window and no analysis of audio, and that are not transport,
//! recording, settings, plugin scanning or undo and redo. The compiler
//! ([`crate::assist_compile`]) turns each into the ordinary commands the pane would have sent.
//! Which registry id each one is, and that every one of them is a real, undoable command, is
//! checked in the app's tests (`assist/command_tests.rs`), where the registry is.
//!
//! [`describe`] writes the list as one line per command for the `propose` tool's description,
//! from the same constant, so the text the model reads cannot drift from what compiles.

use serde::{Deserialize, Serialize};

/// The arguments of a `run_command` op. Every field is optional on the wire; each command takes
/// some of them (see [`ALLOWED`]) and refuses the others, so a misplaced argument is an error,
/// not a silent default.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandArgs {
    /// Clips by alias (`c41`) or `$ref`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clips: Vec<String>,
    /// Tracks by alias (`t3`) or `$ref`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<String>,
    /// A note lane (`t3.l2`) or a `$ref` of an `add_note_lane`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lane: Option<String>,
    /// A bar, counting from 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bar: Option<u32>,
    /// A choice of the command (`bars`, `starts`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    /// The mute state to set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub muted: Option<bool>,
    /// A palette colour (`red`, `blue`, ...), or `track` / `none` to go back to the default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// A note tool of `sequencer.track_tool` (`transpose:12`, `legato:overlap`, ...).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    /// A grid in quarter-note beats (`0.25` is a sixteenth).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid_beats: Option<f64>,
}

/// One argument a command takes: its name on the wire, a hint for the model, and whether it
/// must be there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Field {
    /// The name of the field of [`CommandArgs`].
    pub name: &'static str,
    /// What goes there, in a few words (`clip aliases`, `bars|starts`).
    pub hint: &'static str,
    /// Whether the command refuses to run without it.
    pub required: bool,
}

/// The alias kinds a command acts on, for the description and the tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Takes {
    /// Clips (`c41`).
    Clips,
    /// Tracks (`t3`).
    Tracks,
    /// A note lane (`t3.l2`).
    Lane,
}

impl Takes {
    /// The word the description uses.
    pub fn word(self) -> &'static str {
        match self {
            Takes::Clips => "clips",
            Takes::Tracks => "tracks",
            Takes::Lane => "a lane",
        }
    }
}

/// One command of the allow-list.
#[derive(Debug, Clone, Copy)]
pub struct AllowedCommand {
    /// The registry id (`sequencer.reverse_clips`).
    pub id: &'static str,
    /// What it does, in one short sentence for the model.
    pub summary: &'static str,
    /// The alias kind it acts on.
    pub takes: Takes,
    /// Every argument it takes, the thing it acts on first.
    pub fields: &'static [Field],
}

const fn req(name: &'static str, hint: &'static str) -> Field {
    Field {
        name,
        hint,
        required: true,
    }
}

const fn opt(name: &'static str, hint: &'static str) -> Field {
    Field {
        name,
        hint,
        required: false,
    }
}

const CLIPS: Field = req("clips", "clip aliases");
const TRACKS: Field = req("tracks", "track aliases");
const LANE: Field = req("lane", "lane alias");
const MUTED: Field = req("muted", "true|false");

/// The colours of the track, lane and clip colour commands: the palette of the menus.
pub const PALETTE: [(&str, [u8; 3]); 6] = [
    ("red", [0xe0, 0x5a, 0x4f]),
    ("orange", [0xe8, 0x9a, 0x3c]),
    ("yellow", [0xe0, 0xc8, 0x4a]),
    ("green", [0x5a, 0xb8, 0x6a]),
    ("blue", [0x3f, 0x8f, 0xd2]),
    ("purple", [0x9a, 0x6a, 0xd0]),
];

/// The note tools `sequencer.track_tool` runs from a `tool` argument besides `quantize`: the
/// arguments of the command, in its order.
pub const TRACK_TOOLS: [&str; 15] = [
    "transpose:1",
    "transpose:-1",
    "transpose:12",
    "transpose:-12",
    "legato:none",
    "legato:overlap",
    "legato:gap",
    "velocity_set:32",
    "velocity_set:64",
    "velocity_set:96",
    "velocity_set:127",
    "velocity_scale:75",
    "velocity_scale:90",
    "velocity_scale:110",
    "velocity_scale:125",
];

/// The commands the assistant may run, sorted by id. The list is reviewed by hand: adding to it
/// is a decision (see `docs/DECISIONS.md`, DE), and the tests hold each entry to the rule that
/// it is an undoable edit that needs no file, dialog, network, window or live selection.
pub const ALLOWED: &[AllowedCommand] = &[
    AllowedCommand {
        id: "sequencer.clip_color",
        summary: "colour the clips (color: red|orange|yellow|green|blue|purple, or track for the track's own)",
        takes: Takes::Clips,
        fields: &[CLIPS, req("color", "palette name|track")],
    },
    AllowedCommand {
        id: "sequencer.extend_to_next_clip",
        summary: "run each clip on up to the clip after it on its lane",
        takes: Takes::Clips,
        fields: &[CLIPS],
    },
    AllowedCommand {
        id: "sequencer.extend_to_previous_clip",
        summary: "start each clip where the clip before it on its lane ends",
        takes: Takes::Clips,
        fields: &[CLIPS],
    },
    AllowedCommand {
        id: "sequencer.join",
        summary: "join two or more clips of one lane into one (notes keep their places)",
        takes: Takes::Clips,
        fields: &[req("clips", "two or more clip aliases")],
    },
    AllowedCommand {
        id: "sequencer.lane_color",
        summary: "colour a note lane (color: red|orange|yellow|green|blue|purple, or track)",
        takes: Takes::Lane,
        fields: &[LANE, req("color", "palette name|track")],
    },
    AllowedCommand {
        id: "sequencer.reverse_clips",
        summary: "play the clips backwards in time (mode bars mirrors notes as bars, starts mirrors only their starts)",
        takes: Takes::Clips,
        fields: &[CLIPS, req("mode", "bars|starts")],
    },
    AllowedCommand {
        id: "sequencer.split_at_playhead",
        summary: "cut every clip that the start of a bar falls inside at that bar (with the op's ref on a single clip, ref names its right half)",
        takes: Takes::Clips,
        fields: &[CLIPS, req("bar", "bar number from 1")],
    },
    AllowedCommand {
        id: "sequencer.toggle_lane_mute",
        summary: "mute or unmute a note lane",
        takes: Takes::Lane,
        fields: &[LANE, MUTED],
    },
    AllowedCommand {
        id: "sequencer.toggle_mute",
        summary: "mute or unmute clips",
        takes: Takes::Clips,
        fields: &[CLIPS, MUTED],
    },
    AllowedCommand {
        id: "sequencer.track_color",
        summary: "colour tracks (color: red|orange|yellow|green|blue|purple, or none for the default)",
        takes: Takes::Tracks,
        fields: &[TRACKS, req("color", "palette name|none")],
    },
    AllowedCommand {
        id: "sequencer.track_tool",
        summary: "run a note tool over every note clip of the tracks (tool: transpose:1|-1|12|-12, legato:none|overlap|gap, velocity_set:32|64|96|127, velocity_scale:75|90|110|125, or quantize with grid_beats)",
        takes: Takes::Tracks,
        fields: &[
            TRACKS,
            req("tool", "tool name"),
            opt("grid_beats", "for quantize"),
        ],
    },
];

/// The allowed command with this id.
pub fn find(id: &str) -> Option<&'static AllowedCommand> {
    ALLOWED.iter().find(|c| c.id == id)
}

/// The sentence for an id that is not on the list.
pub fn refusal(id: &str) -> String {
    let ids: Vec<&str> = ALLOWED.iter().map(|c| c.id).collect();
    format!(
        "`{id}` is not a command the assistant may run: it runs only undoable edits of the song on things you name, never files, settings, windows, transport, recording, plugins, undo or anything that opens a dialog. Allowed: {}. Anything else is for the user to do by hand.",
        ids.join(", ")
    )
}

/// The list as text for the `propose` description: one line per command, the id with its
/// arguments and what it does.
pub fn describe() -> String {
    let mut out = String::new();
    for c in ALLOWED {
        let args: Vec<String> = c
            .fields
            .iter()
            .map(|f| format!("{}{}:{}", f.name, if f.required { "" } else { "?" }, f.hint))
            .collect();
        out.push_str(&format!("{}{{{}}}: {}; ", c.id, args.join(","), c.summary));
    }
    out
}

impl CommandArgs {
    /// The names of the fields that are set.
    pub fn given(&self) -> Vec<&'static str> {
        let mut v = Vec::new();
        if !self.clips.is_empty() {
            v.push("clips");
        }
        if !self.tracks.is_empty() {
            v.push("tracks");
        }
        if self.lane.is_some() {
            v.push("lane");
        }
        if self.bar.is_some() {
            v.push("bar");
        }
        if self.mode.is_some() {
            v.push("mode");
        }
        if self.muted.is_some() {
            v.push("muted");
        }
        if self.color.is_some() {
            v.push("color");
        }
        if self.tool.is_some() {
            v.push("tool");
        }
        if self.grid_beats.is_some() {
            v.push("grid_beats");
        }
        v
    }

    /// Checks the arguments against what `command` takes: nothing it does not take, everything
    /// it requires.
    ///
    /// # Errors
    /// A sentence naming the argument.
    pub fn check(&self, command: &AllowedCommand) -> Result<(), String> {
        let takes: Vec<&str> = command.fields.iter().map(|f| f.name).collect();
        for name in self.given() {
            if !takes.contains(&name) {
                return Err(format!(
                    "`{}` does not take `{name}` (it takes: {})",
                    command.id,
                    takes.join(", ")
                ));
            }
        }
        let given = self.given();
        for f in command.fields.iter().filter(|f| f.required) {
            if !given.contains(&f.name) {
                return Err(format!("`{}` needs `{}` ({})", command.id, f.name, f.hint));
            }
        }
        Ok(())
    }
}

/// The RGB of a palette name.
pub fn palette(name: &str) -> Option<[u8; 3]> {
    PALETTE.iter().find(|(n, _)| *n == name).map(|(_, c)| *c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_sorted_and_every_entry_names_what_it_acts_on_first() {
        for w in ALLOWED.windows(2) {
            assert!(w[0].id < w[1].id, "{} before {}", w[0].id, w[1].id);
        }
        for c in ALLOWED {
            assert!(c.id.contains('.') && !c.summary.is_empty());
            let first = c.fields[0].name;
            let want = match c.takes {
                Takes::Clips => "clips",
                Takes::Tracks => "tracks",
                Takes::Lane => "lane",
            };
            assert_eq!(first, want, "{}", c.id);
            assert!(c.fields[0].required);
        }
    }

    #[test]
    fn the_description_lists_every_allowed_id_once() {
        let text = describe();
        for c in ALLOWED {
            assert_eq!(text.matches(&format!("{}{{", c.id)).count(), 1, "{}", c.id);
        }
    }

    #[test]
    fn a_refusal_names_the_id_and_the_allowed_ones() {
        let e = refusal("file.save");
        assert!(
            e.contains("`file.save`") && e.contains("sequencer.join"),
            "{e}"
        );
    }

    #[test]
    fn arguments_a_command_does_not_take_or_lacks_are_errors() {
        let join = find("sequencer.join").unwrap();
        let ok = CommandArgs {
            clips: vec!["c1".into(), "c2".into()],
            ..Default::default()
        };
        assert!(ok.check(join).is_ok());
        let extra = CommandArgs {
            mode: Some("bars".into()),
            ..ok.clone()
        };
        assert!(
            extra
                .check(join)
                .unwrap_err()
                .contains("does not take `mode`")
        );
        let missing = CommandArgs::default();
        assert!(missing.check(join).unwrap_err().contains("needs `clips`"));
    }

    #[test]
    fn the_palette_names_are_the_colour_arguments() {
        assert_eq!(palette("red"), Some([0xe0, 0x5a, 0x4f]));
        assert_eq!(palette("nope"), None);
    }
}
