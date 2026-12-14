//! `measure_proposal`: the numbers of the song before and after a proposal.
//!
//! An analysis: it renders a copy of the song as it is and a copy with the proposal's items
//! applied, offline on a worker, over a range of bars, and gives the model the loudness, the
//! peak, the width and the 31 band levels of the master and of the strips the proposal touches
//! and the masking score of the pairs it touches (see [`crate::assist::measure`]). The model
//! never hears anything and the song is not changed. Like every analysis it is started with
//! [`super::ToolRegistry::begin`] and answers later ([`super::Begun::Pending`]): the plan only
//! checks the proposal, the app core compiles it on a copy and starts the worker, and the report
//! keeps the numbers on the proposal (its card shows them) and writes the text for the model.

use super::{AssistHost, Call, Plan, Tool};
use crate::assist::MeasureQuery;
use crate::assist::analysis::{Output, Spec};
use serde::Deserialize;
use serde_json::{Value, json};

/// The tool's name.
pub const MEASURE_PROPOSAL: &str = "measure_proposal";

/// The measure tool.
pub fn tools() -> Vec<Tool> {
    vec![Tool::analysis(
        MEASURE_PROPOSAL,
        "Measure a proposal before you tell the user what it does to the sound: the song is rendered offline twice over a range of bars (as it is, and with the proposal's items applied on a copy) and you get the numbers that changed. Master: integrated loudness (LUFS), true peak (dBTP), loudness range (LU), correlation, width, and the change of the 31 third-octave bands (Hz:dB). Every strip the proposal touches (a track it changes, a device it adds or sets): level (dBFS RMS), peak and the band changes. And the masking score, 0 to 1 (the share of the range in which one channel covers another; under 0.02 is none), of each pair of channels that has a touched channel, as `t2<-t1`: t2 is the one that is covered. Use it to back a claim (\"the bass is 1.4 dB quieter and masks the kick less: 0.71 -> 0.38\"), never to guess: report the numbers as they are, and say when a change is too small to matter. id is the proposal; range is the bars to render (at most 180 seconds of song: pick the section the proposal is about); items are the item ids to apply (their dependencies come with them; every item not yet accepted when missing). Nothing is changed and nothing is heard. It takes a few seconds and counts as an analysis; the card of the proposal then shows the main numbers to the user. Plugins of a third-party kind are replaced by stand-ins in both renders, and the result says so.",
        "Measured a proposal",
        json!({
            "type": "object",
            "properties": {
                "id": {"type": "string", "pattern": "^p[1-9][0-9]*$", "description": "the proposal, p1, p2, ..."},
                "range": {
                    "type": "object",
                    "properties": {
                        "from_bar": {"type": "integer", "minimum": 1, "maximum": 9999, "description": "first bar, 1-based"},
                        "to_bar": {"type": "integer", "minimum": 1, "maximum": 9999, "description": "last bar, included"}
                    },
                    "required": ["from_bar", "to_bar"],
                    "additionalProperties": false
                },
                "items": {
                    "type": "array",
                    "items": {"type": "string", "maxLength": 16},
                    "maxItems": crate::assist::MAX_ITEMS,
                    "description": "only these items of the proposal, by id (i1, i2, ...)"
                }
            },
            "required": ["id", "range"],
            "additionalProperties": false
        }),
        plan,
        report,
    )]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Range {
    from_bar: u32,
    to_bar: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Args {
    id: String,
    range: Range,
    #[serde(default)]
    items: Option<Vec<String>>,
}

fn plan(host: &mut dyn AssistHost, _call: &Call<'_>, args: &Value) -> Result<Plan, String> {
    let a: Args =
        serde_json::from_value(args.clone()).map_err(|e| format!("invalid arguments: {e}"))?;
    if a.range.to_bar < a.range.from_bar {
        return Err(format!(
            "range: to_bar ({}) is before from_bar ({})",
            a.range.to_bar, a.range.from_bar
        ));
    }
    if host.proposal_request(&a.id).is_none() {
        return Err(format!("there is no proposal `{}`", a.id));
    }
    host.sync_aliases();
    Ok(Plan {
        spec: Spec::Measure(MeasureQuery {
            proposal: a.id,
            items: a.items,
            from_bar: a.range.from_bar,
            to_bar: a.range.to_bar,
        }),
        args: args.clone(),
    })
}

fn report(host: &mut dyn AssistHost, _plan: &Plan, out: Output) -> Result<String, String> {
    let Output::Measured(found) = out else {
        return Err("the measurement answered with something else".to_owned());
    };
    host.measured(*found)
}
