//! The proposal tools: `propose` and `revise_proposal`.
//!
//! `propose` is the model's only way to change anything, and it changes nothing: it compiles
//! the ops on a copy of the song (the app's proposal store does that) and returns the diff or
//! the errors. The proposal waits for the user, who previews and accepts it. The store enforces
//! the hard caps (200 ops, 4000 notes, 5 proposals a request); the registry enforces the
//! request's own, settable limits first, so a lowered limit holds too.

use super::{AssistHost, Call, Revision, Tool, ToolKind};
use crate::assist::text::{clean, quote_long};
use crate::assist::{AssistReport, ProposalDraft, ProposalItem};
use atomik_model::assist_ops::{AssistOp, NotesSource};
use serde::Deserialize;
use serde_json::{Value, json};
use std::fmt::Write as _;
use std::sync::OnceLock;

/// The most diff lines a result lists.
const MAX_DIFF_LINES: usize = 80;

/// The ops, as one line each, for the schema's description.
const OPS: &str = "Ops (each {\"op\": name, ...}; things by alias t3 d12 c41 s2 t3.l2, or a $ref an earlier op of the same proposal made with \"ref\"): \
create_instrument{type_id,name?,ref?}; add_device{type_id,track|after|master,name?,ref?}; remove_device{device} (destructive); \
set_param{device,param,value}; set_tempo{bpm}; set_song_end{bar} (the song ends with bar `bar`, so it is that many bars long); set_key{root,scale}; write_chords{chords:[{bar,beat?,beats?,symbol}],mode:replace|merge}; \
add_marker{bar,name}; add_section{name,from_bar,to_bar}; add_note_lane{track,name,ref?}; \
add_clip{lane,start_bar,bars,notes,name?,ref?}; write_notes{clip,notes,mode:replace|merge} (replace is destructive); \
note_tool{clip,tool:{tool:set_velocity|scale_velocity|ramp_velocity|randomize_velocity|alter_notes|randomize_pitch|set_pitch|transpose|legato|quantize_length|quantize,...}}; \
move_clip{clip,start_bar}; duplicate_clip{clip,start_bar,ref?}; delete_clip{clip} (destructive); add_take{clip,notes,name?,ref?}; \
set_mix{track,fader_db?,pan?,mute?,solo?,send?:{slot|to,level_db}} (to: the alias or $ref of the effect on a send return); \
run_command{id,args} (see below); \
load_library_item{item,device?|track?|after?|master?|lane?,start_bar?,name?,ref?} (an id from library_items: a patch with device replaces that device's sound and is destructive unless the device is a $ref of this proposal, a patch alone makes a new instrument with its track or, with track|after|master, a new effect; a note clip needs lane and start_bar). \
add_return{type_id,name?,ref?} (a built-in effect on a free send return, for sends); create_bus{name,tracks?,ref?}; route_to_bus{strip,bus} (bus: an alias, a $ref or master); \
sidechain{effect,source,pre_fader?} (feeds the effect's sidechain input from a track and switches it on); \
apply_fix{finding,options?:{band?}} (applies the fix of a finding an analysis listed, by its id `f3`, the way its fix button does: it adds a built-in device or sets parameters, never removes anything; options.band only for a masking finding); \
connect{from:{device,port},to:{device,port}}; disconnect{to:{device,port},from?} (destructive unless it removes a cable made earlier in the same proposal). \
Arrangement, in bars (1-based, to_bar included; tracks? = aliases, missing means every track): copy_range{from_bar,to_bar,at_bar,tracks?} (copies the clips of the range, cut to it, to at_bar; the originals stay); \
move_range{from_bar,to_bar,at_bar,tracks?} (cuts the range out and puts it at at_bar; the rest does not move); \
insert_bars{at_bar,count} (opens empty bars, everything after moves later, on every track); \
delete_bars{from_bar,to_bar} (destructive: cuts the bars out, everything after moves earlier); \
duplicate_section{section,at_bar?,name?,tracks?} (copies a section's clips and chords after it or to at_bar and marks the copy as a section; markers and tempo changes are not copied; copy_range and move_range carry clips only). \
Notes are [{start,len,key,vel?}] with start and len in quarter-note beats from the start of the clip (0 is the clip's first beat) and key a MIDI number or a name with middle C = C4 (key 60). \
Bars count from 1.";

/// What `run_command` may run, one line per command, written from the allow-list the compiler
/// uses (`atomik_model::assist_commands::ALLOWED`) so the two cannot disagree.
fn run_command_help() -> String {
    format!(
        "run_command{{\"id\": command id, \"args\": {{...}}}} runs one of these commands of the app on the things its args name (by alias or $ref; never on what the user has selected). Any other id is refused: {}",
        atomik_model::assist_commands::describe()
    )
}

/// The name of the tool that drafts proposals.
pub const PROPOSE: &str = "propose";

fn items_schema() -> Value {
    json!({
        "type": "array",
        "minItems": 1,
        "maxItems": crate::assist::MAX_ITEMS,
        "description": "The checkable parts of the proposal, in order; they are called i1, i2, ... and depends_on lists the ids of earlier items this one needs (the user can accept an item only with what it depends on).",
        "items": {
            "type": "object",
            "properties": {
                "title": {"type": "string", "minLength": 1, "maxLength": 120},
                "depends_on": {"type": "array", "items": {"type": "string", "maxLength": 16}, "maxItems": 40},
                "ops": {
                    "type": "array",
                    "minItems": 1,
                    "maxItems": crate::assist::MAX_OPS,
                    "items": {
                        "type": "object",
                        "properties": {"op": {"type": "string"}},
                        "required": ["op"]
                    }
                }
            },
            "required": ["title", "ops"],
            "additionalProperties": false
        }
    })
}

/// The proposal tools.
/// Added to the error when `propose`'s arguments do not fit: what a whole call looks like.
const HINT_PROPOSE: &str = r#". The shape is {"title": "...", "summary": "...", "items": [{"title": "...", "ops": [{"op": "set_tempo", "bpm": 174}]}]}: a title for the proposal AND one for each item, and each op's fields next to "op" (not inside "args")"#;

/// Added to the error when `revise_proposal`'s arguments do not fit.
const HINT_REVISE: &str = r#". The shape is {"id": "p1", "items": [{"title": "...", "ops": [{"op": "set_tempo", "bpm": 174}]}]}: each op's fields next to "op" (not inside "args")"#;

pub fn tools() -> Vec<Tool> {
    static DESCRIPTION: OnceLock<String> = OnceLock::new();
    let propose_description = DESCRIPTION.get_or_init(|| {
        format!(
            "Draft a proposal: a titled list of items, each a few ops. Nothing changes in the song: the ops are checked on a copy, and you get the diff, or the first error to fix. The user previews and accepts a proposal (as one undo step) or rejects it. Make small proposals with a clear title. {OPS} {}",
            run_command_help()
        )
    });
    vec![
        Tool::new(
            PROPOSE,
            propose_description.as_str(),
            "Drafted a proposal",
            ToolKind::Proposal,
            json!({
                "type": "object",
                "properties": {
                    "title": {"type": "string", "minLength": 1, "maxLength": 80, "description": "the card's title"},
                    "summary": {"type": "string", "maxLength": 400, "description": "one or two sentences for the user"},
                    "items": items_schema()
                },
                "required": ["title", "items"],
                "additionalProperties": false
            }),
            propose,
        ).on_failure("A proposal needs a fix")
        .repair_hint(HINT_PROPOSE),
        Tool::new(
            "revise_proposal",
            "Change a proposal of this request that the user has not applied: a new title, a new summary, and/or a new list of items (it replaces all of them). The result is checked like a new proposal. Use it to fix an error or to follow the user's feedback instead of drafting another.",
            "Revised a proposal",
            ToolKind::Proposal,
            json!({
                "type": "object",
                "properties": {
                    "id": {"type": "string", "pattern": "^p[1-9][0-9]*$", "description": "the proposal, p1, p2, ..."},
                    "title": {"type": "string", "minLength": 1, "maxLength": 80},
                    "summary": {"type": "string", "maxLength": 400},
                    "items": items_schema()
                },
                "required": ["id"],
                "additionalProperties": false
            }),
            revise,
        ).on_failure("A proposal needs a fix")
        .repair_hint(HINT_REVISE),
    ]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ItemArgs {
    title: String,
    #[serde(default)]
    depends_on: Vec<String>,
    ops: Vec<Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProposeArgs {
    title: String,
    #[serde(default)]
    summary: String,
    items: Vec<ItemArgs>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReviseArgs {
    id: String,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    summary: Option<String>,
    #[serde(default)]
    items: Option<Vec<ItemArgs>>,
}

fn notes_of(op: &AssistOp, host: &dyn AssistHost) -> usize {
    let count = |source: &NotesSource| match source {
        NotesSource::Inline(n) => n.len(),
        NotesSource::Draft(id) => host.draft_notes(id).unwrap_or(0),
    };
    match op {
        AssistOp::AddClip { notes, .. }
        | AssistOp::WriteNotes { notes, .. }
        | AssistOp::AddTake { notes, .. } => count(notes),
        _ => 0,
    }
}

/// An op as some models write it, `{"op": "set_tempo", "args": {"bpm": 174}}`, made flat as
/// the op list reads it: `{"op": "set_tempo", "bpm": 174}`. A field written both ways keeps
/// the outer one; anything else is left as it is.
pub(crate) fn flatten_op_args(raw: Value) -> Value {
    let Value::Object(mut map) = raw else {
        return raw;
    };
    if let Some(Value::Object(args)) = map.remove("args") {
        for (k, v) in args {
            map.entry(k).or_insert(v);
        }
    }
    Value::Object(map)
}

/// An op as written; when that is refused and it has an `args` object, the same op with
/// `args` made flat (an op that really takes `args`, `run_command`, reads the first way). The
/// error of the op as written is the one reported.
fn parse_op(raw: Value) -> Result<AssistOp, serde_json::Error> {
    match serde_json::from_value::<AssistOp>(raw.clone()) {
        Ok(op) => Ok(op),
        Err(e) if raw.get("args").is_some_and(Value::is_object) => {
            serde_json::from_value(flatten_op_args(raw)).map_err(|_| e)
        }
        Err(e) => Err(e),
    }
}

/// The items as the store takes them (`i1`, `i2`, ...), the ops parsed one by one so an error
/// names the item and the op, and the request's own limits checked.
fn build_items(
    host: &dyn AssistHost,
    call: &Call<'_>,
    items: Vec<ItemArgs>,
) -> Result<Vec<ProposalItem>, String> {
    let mut out = Vec::new();
    let (mut ops_total, mut notes_total) = (0usize, 0usize);
    for (n, item) in items.into_iter().enumerate() {
        let mut ops = Vec::new();
        for (k, raw) in item.ops.into_iter().enumerate() {
            let op = parse_op(raw).map_err(|e| format!("item {} op {}: {e}", n + 1, k + 1))?;
            notes_total += notes_of(&op, host);
            ops.push(op);
        }
        ops_total += ops.len();
        out.push(ProposalItem {
            id: format!("i{}", n + 1),
            title: item.title,
            depends_on: item.depends_on,
            ops,
        });
    }
    let max_ops = call.budget.ops_per_proposal() as usize;
    if ops_total > max_ops {
        return Err(format!(
            "a proposal holds at most {max_ops} ops (this one has {ops_total}): split it"
        ));
    }
    let max_notes = call.budget.notes_per_proposal() as usize;
    if notes_total > max_notes {
        return Err(format!(
            "a proposal writes at most {max_notes} notes (this one writes {notes_total}): split it"
        ));
    }
    Ok(out)
}

fn report_text(verb: &str, title: &str, report: &AssistReport) -> String {
    let mut out = format!(
        "proposal {} {verb}: {}. Nothing is applied: the user previews it and accepts or rejects it.\n",
        report.id,
        clean(title, 120)
    );
    let _ = writeln!(out, "items: {}", report.items.join(", "));
    let _ = writeln!(out, "notes written: {}", report.notes);
    let _ = writeln!(
        out,
        "destructive: {}",
        if report.destructive { "yes" } else { "no" }
    );
    if report.diff.is_empty() {
        out.push_str("changes: none\n");
    } else {
        out.push_str("changes:\n");
        for line in report.diff.iter().take(MAX_DIFF_LINES) {
            let _ = writeln!(out, "diff {}", quote_long(line));
        }
        if report.diff.len() > MAX_DIFF_LINES {
            let _ = writeln!(out, "+{} more lines", report.diff.len() - MAX_DIFF_LINES);
        }
    }
    out
}

fn propose(host: &mut dyn AssistHost, call: &Call<'_>, args: &Value) -> Result<String, String> {
    let a: ProposeArgs =
        serde_json::from_value(args.clone()).map_err(|e| format!("invalid arguments: {e}"))?;
    if call.proposals >= call.budget.proposals() {
        return Err(format!(
            "this request has drafted its {} proposals: revise one instead, or answer",
            call.budget.proposals()
        ));
    }
    host.sync_aliases();
    let items = build_items(host, call, a.items)?;
    let report = host.propose(ProposalDraft {
        request: call.request.to_owned(),
        created: call.created.to_owned(),
        title: a.title.clone(),
        summary: a.summary,
        items,
    })?;
    call.drafted.set(true);
    Ok(report_text("drafted", &a.title, &report))
}

fn revise(host: &mut dyn AssistHost, call: &Call<'_>, args: &Value) -> Result<String, String> {
    let a: ReviseArgs =
        serde_json::from_value(args.clone()).map_err(|e| format!("invalid arguments: {e}"))?;
    if a.title.is_none() && a.summary.is_none() && a.items.is_none() {
        return Err("revise_proposal changes nothing: give a title, a summary or items".to_owned());
    }
    match host.proposal_request(&a.id) {
        None => return Err(format!("there is no proposal `{}`", a.id)),
        Some(r) if r != call.request => {
            return Err(format!(
                "`{}` belongs to an earlier request: draft a new proposal instead",
                a.id
            ));
        }
        Some(_) => {}
    }
    host.sync_aliases();
    let items = match a.items {
        Some(i) => Some(build_items(host, call, i)?),
        None => None,
    };
    let title = a.title.clone().unwrap_or_default();
    let report = host.revise(
        &a.id,
        Revision {
            title: a.title,
            summary: a.summary,
            items,
        },
    )?;
    Ok(report_text("revised", &title, &report))
}
