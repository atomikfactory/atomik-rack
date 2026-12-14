//! `note_tool`: the clip editors' note tools (quantize, humanize, velocity shapes, transpose in
//! scale, legato, random alteration) computed on a **copy** of the song.
//!
//! The tool compiles the same op a proposal would (`note_tool`, see
//! [`atomik_model::assist_ops::ToolSpec`]) against a scratch document, reads the clip's notes
//! back, and keeps them as a draft: the song and the clip are untouched. The model then places
//! the draft with `write_notes` (replace, which is destructive) or `add_take` (the original
//! stays under it). Transpose in scale is the one tool the editors have no op for: it moves
//! every note by scale degrees and is computed here.

use super::generate::{keep_draft, parse, pc_of};
use super::grid;
use super::{AssistHost, Call, Tool, ToolKind};
use atomik_core::theory::{Scale, ScaleKind};
use atomik_model::assist_alias::AliasMap;
use atomik_model::assist_compile::{
    CompileEnv, NoDrafts, NoFindings, NoLibrary, RefTable, compile_ops,
};
use atomik_model::assist_ops::{AssistOp, KeySpec, NoteSpec, ToolSpec};
use atomik_model::{ClipContent, Document, RackDoc};
use serde::Deserialize;
use serde_json::{Value, json};

/// The tools `note_tool` offers.
pub const TOOLS: [&str; 12] = [
    "quantize",
    "humanize",
    "set_velocity",
    "scale_velocity",
    "ramp_velocity",
    "randomize_velocity",
    "transpose",
    "transpose_in_scale",
    "legato",
    "quantize_length",
    "alter_notes",
    "randomize_pitch",
];

pub(super) fn tool() -> Tool {
    let scales: Vec<&str> = ScaleKind::ALL
        .into_iter()
        .filter(|k| *k != ScaleKind::Chromatic)
        .map(ScaleKind::id)
        .collect();
    Tool::new(
        "note_tool",
        "Run one of the clip editors' note tools on a note clip, on a copy: the clip is not changed. Returns the resulting notes as a draft (an id like draft:g2). Place it with write_notes { clip, notes: \"draft:g2\", mode: \"replace\" } (replaces the clip's notes: destructive) or add_take { clip, notes: \"draft:g2\" } to keep the original under a take. Tools and their args: quantize {grid_beats 0.25, strength 1, swing 50-75}; humanize {humanize_time 0-1, humanize_velocity 0-1}; set_velocity {vel}; scale_velocity {factor}; ramp_velocity {start, end}; randomize_velocity {amount}; transpose {semitones}; transpose_in_scale {degrees, root, scale} (root and scale default to the song key); legato {overlap_beats}; quantize_length {grid_beats, strength}; alter_notes {chance} (a note takes the key of another note of the clip); randomize_pitch {range}. Use seed for another take of a random tool.",
        "Tried a note tool",
        ToolKind::Read,
        json!({
            "type": "object",
            "properties": {
                "clip": {"type": "string", "pattern": "^c[1-9][0-9]*$", "description": "the note clip, by alias (c3)"},
                "tool": {"type": "string", "enum": TOOLS},
                "args": {
                    "type": "object",
                    "properties": {
                        "grid_beats": {"type": "number", "minimum": 0.0625, "maximum": 16, "description": "the grid in quarter-note beats (0.25 is a sixteenth)"},
                        "strength": {"type": "number", "minimum": 0, "maximum": 1},
                        "swing": {"type": "integer", "minimum": 50, "maximum": 75, "description": "50 is straight"},
                        "humanize_time": {"type": "number", "minimum": 0, "maximum": 1},
                        "humanize_velocity": {"type": "number", "minimum": 0, "maximum": 1},
                        "amount": {"type": "number", "minimum": 0, "maximum": 1},
                        "vel": {"type": "integer", "minimum": 1, "maximum": 127},
                        "factor": {"type": "number", "minimum": 0, "maximum": 4},
                        "start": {"type": "integer", "minimum": 1, "maximum": 127},
                        "end": {"type": "integer", "minimum": 1, "maximum": 127},
                        "semitones": {"type": "integer", "minimum": -48, "maximum": 48},
                        "degrees": {"type": "integer", "minimum": -14, "maximum": 14, "description": "scale steps, negative moves down"},
                        "root": {"type": "string", "maxLength": 3, "description": "the scale's root note (A, F#, Bb)"},
                        "scale": {"type": "string", "enum": scales},
                        "overlap_beats": {"type": "number", "minimum": -4, "maximum": 4},
                        "chance": {"type": "number", "minimum": 0, "maximum": 1},
                        "range": {"type": "integer", "minimum": 0, "maximum": 24, "description": "the widest move in semitones"}
                    },
                    "additionalProperties": false
                },
                "seed": {"type": "integer", "minimum": 0, "maximum": 4_294_967_295u64}
            },
            "required": ["clip", "tool"],
            "additionalProperties": false
        }),
        note_tool,
    )
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct ToolArgs {
    #[serde(default)]
    grid_beats: Option<f64>,
    #[serde(default)]
    strength: Option<f64>,
    #[serde(default)]
    swing: Option<u8>,
    #[serde(default)]
    humanize_time: Option<f64>,
    #[serde(default)]
    humanize_velocity: Option<f64>,
    #[serde(default)]
    amount: Option<f64>,
    #[serde(default)]
    vel: Option<u8>,
    #[serde(default)]
    factor: Option<f64>,
    #[serde(default)]
    start: Option<u8>,
    #[serde(default)]
    end: Option<u8>,
    #[serde(default)]
    semitones: Option<i8>,
    #[serde(default)]
    degrees: Option<i32>,
    #[serde(default)]
    root: Option<String>,
    #[serde(default)]
    scale: Option<String>,
    #[serde(default)]
    overlap_beats: Option<f64>,
    #[serde(default)]
    chance: Option<f64>,
    #[serde(default)]
    range: Option<u8>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NoteToolArgs {
    clip: String,
    tool: String,
    #[serde(default)]
    args: Option<ToolArgs>,
    #[serde(default)]
    seed: Option<u32>,
}

/// The op a tool name and its args stand for (every tool but `transpose_in_scale`).
fn spec_of(tool: &str, a: &ToolArgs, seed: u32) -> Result<ToolSpec, String> {
    let need =
        |v: Option<f64>, what: &str| v.ok_or_else(|| format!("`{tool}` needs `args.{what}`"));
    Ok(match tool {
        "quantize" => ToolSpec::Quantize {
            grid_beats: a.grid_beats.unwrap_or(0.25),
            strength: a.strength.unwrap_or(1.0),
            swing: a.swing.unwrap_or(50),
            humanize_time: a.humanize_time.unwrap_or(0.0),
            humanize_velocity: a.humanize_velocity.unwrap_or(0.0),
            seed,
        },
        // Humanize is a quantize that does not move the notes to a grid: strength 0.
        "humanize" => ToolSpec::Quantize {
            grid_beats: a.grid_beats.unwrap_or(0.25),
            strength: 0.0,
            swing: 50,
            humanize_time: a.humanize_time.unwrap_or(0.3),
            humanize_velocity: a.humanize_velocity.unwrap_or(0.3),
            seed,
        },
        "set_velocity" => ToolSpec::SetVelocity {
            vel: a.vel.ok_or("`set_velocity` needs `args.vel`")?,
        },
        "scale_velocity" => ToolSpec::ScaleVelocity {
            factor: need(a.factor, "factor")?,
        },
        "ramp_velocity" => ToolSpec::RampVelocity {
            start: a.start,
            end: a.end,
        },
        "randomize_velocity" => ToolSpec::RandomizeVelocity {
            amount: a.amount.unwrap_or(0.2),
            seed,
        },
        "transpose" => ToolSpec::Transpose {
            semitones: a.semitones.ok_or("`transpose` needs `args.semitones`")?,
        },
        "legato" => ToolSpec::Legato {
            overlap_beats: a.overlap_beats.unwrap_or(0.0),
        },
        "quantize_length" => ToolSpec::QuantizeLength {
            grid_beats: a.grid_beats.unwrap_or(0.25),
            strength: a.strength.unwrap_or(1.0),
        },
        "alter_notes" => ToolSpec::AlterNotes {
            chance: a.chance.unwrap_or(0.25),
            seed,
        },
        "randomize_pitch" => ToolSpec::RandomizePitch {
            range: a.range.unwrap_or(2),
            seed,
        },
        other => {
            return Err(format!(
                "`tool` must be one of {}, not `{other}`",
                TOOLS.join(", ")
            ));
        }
    })
}

/// The notes of a clip as the ops write them: beats from the start of the clip, muted notes left
/// out.
pub fn clip_specs(rack: &RackDoc, clip: atomik_model::ClipId) -> Option<Vec<NoteSpec>> {
    let (_, _, c) = grid::find_clip(rack, clip)?;
    if !matches!(c.content, ClipContent::Notes(_)) {
        return None;
    }
    let mut out: Vec<NoteSpec> = grid::clip_notes(c)
        .into_iter()
        .filter(|(_, n)| !n.muted)
        .map(|(tick, n)| {
            let (start, len) = grid::to_beats(c.start, tick, n.length);
            NoteSpec {
                start,
                len,
                key: KeySpec::Midi(n.key),
                vel: grid::velocity(n.velocity),
            }
        })
        .collect();
    out.sort_by(|a, b| {
        a.start
            .total_cmp(&b.start)
            .then_with(|| key_of(&a.key).cmp(&key_of(&b.key)))
    });
    Some(out)
}

fn key_of(k: &KeySpec) -> u8 {
    k.key().unwrap_or(0)
}

/// Moves every note by `degrees` steps of `scale`; a note off the scale first goes to the nearest
/// scale note. A note that would leave the keyboard stays where it is.
pub fn transpose_in_scale(notes: &[NoteSpec], scale: Scale, degrees: i32) -> Vec<NoteSpec> {
    notes
        .iter()
        .map(|n| {
            let key = key_of(&n.key);
            let snapped = scale.nearest(key);
            let moved = scale.step(snapped, degrees).unwrap_or(snapped);
            NoteSpec {
                key: KeySpec::Midi(moved),
                ..n.clone()
            }
        })
        .collect()
}

/// How many notes of `after` are not in `before`.
fn changed(before: &[NoteSpec], after: &[NoteSpec]) -> usize {
    let tick = |n: &NoteSpec| {
        (
            (n.start * 1000.0).round() as i64,
            (n.len * 1000.0).round() as i64,
            key_of(&n.key),
            n.vel,
        )
    };
    let mut left: Vec<_> = before.iter().map(tick).collect();
    after
        .iter()
        .filter(|n| match left.iter().position(|b| *b == tick(n)) {
            Some(i) => {
                left.swap_remove(i);
                false
            }
            None => true,
        })
        .count()
}

fn scale_of(
    host: &dyn AssistHost,
    root: Option<&str>,
    scale: Option<&str>,
) -> Result<Scale, String> {
    let song = host.base().0.song.harmony.key_at(0);
    let root = match root {
        Some(r) => pc_of(r).ok_or_else(|| format!("`{r}` is not a note name (A, F#, Bb)"))?,
        None => song
            .map(|k| k.root)
            .ok_or("the song has no key: give `args.root` and `args.scale`")?,
    };
    let kind = match scale {
        Some(id) => ScaleKind::from_id(id)
            .filter(|k| *k != ScaleKind::Chromatic)
            .ok_or_else(|| format!("`{id}` is not a scale id"))?,
        None => song
            .map(|k| k.scale)
            .ok_or("the song has no key: give `args.root` and `args.scale`")?,
    };
    Ok(Scale::new(root, kind))
}

fn note_tool(host: &mut dyn AssistHost, call: &Call<'_>, args: &Value) -> Result<String, String> {
    let a: NoteToolArgs = parse(args)?;
    host.sync_aliases();
    let id = host.aliases().clip(&a.clip).map_err(|e| e.to_string())?;
    let targs = a.args.unwrap_or_default();
    let seed = a.seed.unwrap_or(1);
    let before = {
        let (rack, _) = host.base();
        clip_specs(&rack, id).ok_or_else(|| {
            format!(
                "`{}` is not a note clip in the song (audio and automation clips have no notes)",
                a.clip
            )
        })?
    };
    if before.is_empty() {
        return Err(format!("`{}` has no notes to work on", a.clip));
    }
    let (after, what) = if a.tool == "transpose_in_scale" {
        let degrees = targs
            .degrees
            .ok_or("`transpose_in_scale` needs `args.degrees`")?;
        let scale = scale_of(host, targs.root.as_deref(), targs.scale.as_deref())?;
        (
            transpose_in_scale(&before, scale, degrees),
            format!(
                "transpose_in_scale by {degrees} degree{} in {} {}",
                if degrees.abs() == 1 { "" } else { "s" },
                atomik_core::theory::pitch_name(scale.root),
                scale.kind.id()
            ),
        )
    } else {
        let spec = spec_of(&a.tool, &targs, seed)?;
        let (rack, _) = host.base();
        let mut scratch = Document::new(rack.into_owned());
        let aliases: &AliasMap = host.aliases();
        let env = CompileEnv {
            registry: host.registry(),
            aliases,
            drafts: &NoDrafts,
            library: &NoLibrary,
            findings: &NoFindings,
        };
        compile_ops(
            &mut scratch,
            &env,
            &[AssistOp::NoteTool {
                clip: a.clip.clone(),
                tool: spec,
            }],
            &mut RefTable::new(),
        )
        .map_err(|e| e.message)?;
        let after = clip_specs(scratch.doc(), id)
            .ok_or_else(|| format!("`{}` is gone after the tool ran", a.clip))?;
        (after, a.tool.clone())
    };
    let moved = changed(&before, &after);
    let total = after.len();
    let draft = keep_draft(host, call, after)?;
    Ok(format!(
        "draft {draft}: {total} notes of {} after {what}; {moved} note{} differ from the clip's own. The clip is unchanged.\nPlace it with write_notes {{ clip: \"{}\", notes: \"{draft}\", mode: \"replace\" }} (replaces the clip's notes: destructive), or add_take {{ clip: \"{}\", notes: \"{draft}\" }} to keep the original under a take.\n",
        a.clip,
        if moved == 1 { "" } else { "s" },
        a.clip,
        a.clip
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(start: f64, key: u8) -> NoteSpec {
        NoteSpec {
            start,
            len: 1.0,
            key: KeySpec::Midi(key),
            vel: 100,
        }
    }

    #[test]
    fn transposing_in_scale_stays_in_the_scale_and_moves_by_degrees() {
        let a_minor = Scale::new(9, ScaleKind::NaturalMinor);
        let notes = [n(0.0, 57), n(1.0, 60), n(2.0, 61)];
        let up = transpose_in_scale(&notes, a_minor, 2);
        let keys: Vec<u8> = up.iter().map(|x| key_of(&x.key)).collect();
        // A3 -> C4, C4 -> E4, C#4 (off the scale, snaps down to C4) -> E4.
        assert_eq!(keys, [60, 64, 64]);
        for x in &up {
            assert!(a_minor.contains(key_of(&x.key)));
        }
        let down = transpose_in_scale(&notes, a_minor, -1);
        assert_eq!(
            down.iter().map(|x| key_of(&x.key)).collect::<Vec<_>>(),
            [55, 59, 59]
        );
    }

    #[test]
    fn the_changed_count_ignores_order() {
        let a = [n(0.0, 60), n(1.0, 62)];
        let b = [n(1.0, 62), n(0.0, 61)];
        assert_eq!(changed(&a, &b), 1);
        assert_eq!(changed(&a, &a), 0);
    }
}
