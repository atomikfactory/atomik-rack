//! The explain tools: `manual_search`, `manual_section`, `device_help` and `control_help`.
//!
//! They answer questions about the program from its own text: the manual, the long help of
//! controls and devices, and the device reference ([`crate::assist::teach`]). They read no song
//! and change nothing. What they return is the program's reference text, given to the model as
//! data for an answer that cites the section it used (`[Manual: <heading>]`).

use super::{AssistHost, Call, Tool, ToolKind};
use crate::assist::teach::{self, DEVICE_CAP, DEVICE_SECTION_CAP};
use crate::help;
use atomik_ui::i18n;
use serde::Deserialize;
use serde_json::{Value, json};
use std::fmt::Write as _;

/// The sections `manual_search` returns when `limit` is missing.
const DEFAULT_FOUND: usize = 5;
/// The most similar control ids `control_help` lists for an id it does not know.
const SIMILAR: usize = 8;

/// The explain tools.
pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "manual_search",
            "Searches the program's manual for the words of a question and returns the best sections, each with its heading, anchor, document and a line of text. Use it before answering a question about how the program works, what a feature is or where something is. Write the question or its keywords; the answer language is chosen with lang (the interface language when missing). Cite what you use as [Manual: <heading>] with the heading exactly as returned.",
            "Searched the manual",
            ToolKind::Read,
            json!({
                "type": "object",
                "properties": {
                    "query": {"type": "string", "minLength": 1, "maxLength": 200, "description": "the question, or its keywords"},
                    "lang": {"type": "string", "enum": ["en", "fr"], "description": "the manual to search (the interface language when missing)"},
                    "limit": {"type": "integer", "minimum": 1, "maximum": 10, "description": "sections to return (5 when missing)"}
                },
                "required": ["query"],
                "additionalProperties": false
            }),
            manual_search,
        ).explains(),
        Tool::new(
            "manual_section",
            "The text of one section of the manual, by the anchor manual_search gave (`help-mode`, or `KEYBOARD.md#global` to name the document). A long section is cut: its inner headings are listed so you can ask for a part by its own anchor.",
            "Read the manual",
            ToolKind::Read,
            json!({
                "type": "object",
                "properties": {
                    "anchor": {"type": "string", "minLength": 1, "maxLength": 120, "description": "the anchor of the section"},
                    "lang": {"type": "string", "enum": ["en", "fr"], "description": "the manual to read (the interface language when missing)"}
                },
                "required": ["anchor"],
                "additionalProperties": false
            }),
            manual_section,
        ).explains(),
        Tool::new(
            "device_help",
            "What a built-in device is and does: its about line and its part of the device reference. Without query you get the opening text and the list of its sections; with query (`swing`, `sockets`, `cutoff`) you get the sections that mention it. The reference is in English. Use device_types to find a type id.",
            "Read the device help",
            ToolKind::Read,
            json!({
                "type": "object",
                "properties": {
                    "type_id": {"type": "string", "minLength": 1, "maxLength": 80, "description": "the device type id (atomik.drum-machine)"},
                    "query": {"type": "string", "maxLength": 120, "description": "words to look for in the device's sections"}
                },
                "required": ["type_id"],
                "additionalProperties": false
            }),
            device_help,
        ).explains(),
        Tool::new(
            "control_help",
            "The help text of one control of the interface, by its id (the selection tool gives the id of the control under the pointer in Help Mode): its title, what it does and the manual section that goes deeper. A parameter id is `param:<device type>:<key>` and gives its range and unit.",
            "Read the control help",
            ToolKind::Read,
            json!({
                "type": "object",
                "properties": {
                    "id": {"type": "string", "minLength": 1, "maxLength": 120, "description": "the control id (transport.play, param:atomik.reverb:size)"},
                    "lang": {"type": "string", "enum": ["en", "fr"], "description": "the language of the text (the interface language when missing)"}
                },
                "required": ["id"],
                "additionalProperties": false
            }),
            control_help,
        ).explains(),
    ]
}

fn parse<T: for<'de> Deserialize<'de>>(args: &Value) -> Result<T, String> {
    serde_json::from_value(args.clone()).map_err(|e| format!("invalid arguments: {e}"))
}

/// The language a call asks for: its `lang`, else the interface's.
fn language(host: &dyn AssistHost, lang: Option<&str>) -> atomik_ui::Lang {
    teach::lang_of(lang.unwrap_or_else(|| host.language()))
}

// ---------------------------------------------------------------------- manual_search

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SearchArgs {
    query: String,
    #[serde(default)]
    lang: Option<String>,
    #[serde(default)]
    limit: Option<usize>,
}

fn manual_search(host: &mut dyn AssistHost, _: &Call<'_>, args: &Value) -> Result<String, String> {
    let a: SearchArgs = parse(args)?;
    let lang = language(host, a.lang.as_deref());
    let manual = teach::manual_for(lang);
    let found = teach::search(&manual, &a.query, a.limit.unwrap_or(DEFAULT_FOUND));
    let mut out = format!(
        "manual search ({}): {} for {:?}\n",
        lang.code(),
        if found.len() == 1 {
            "1 section".to_owned()
        } else {
            format!("{} sections", found.len())
        },
        teach::keywords(&a.query).join(" ")
    );
    if found.is_empty() {
        out.push_str(
            "the manual has no section about this: say so, or try other words (a feature's name, a menu, a device)\n",
        );
    }
    for (i, f) in found.iter().enumerate() {
        let anchor = if f.anchor.is_empty() {
            "(top of the document)".to_owned()
        } else {
            f.anchor.clone()
        };
        let _ = writeln!(
            out,
            "{}. heading: {} | anchor: {anchor} | document: {} | cite as [Manual: {}]\n   {}",
            i + 1,
            f.title,
            f.file,
            f.title,
            flat(&f.snippet)
        );
    }
    Ok(out)
}

/// `text` on one line.
fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

// ---------------------------------------------------------------------- manual_section

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SectionArgs {
    anchor: String,
    #[serde(default)]
    lang: Option<String>,
}

fn manual_section(host: &mut dyn AssistHost, _: &Call<'_>, args: &Value) -> Result<String, String> {
    let a: SectionArgs = parse(args)?;
    let lang = language(host, a.lang.as_deref());
    let manual = teach::manual_for(lang);
    let Some(section) = teach::section(&manual, &a.anchor) else {
        return Err(format!(
            "the manual has no section with the anchor {:?}: search with manual_search and use an anchor it returned",
            teach::cap(&a.anchor, 60).0
        ));
    };
    let mut out = format!(
        "manual section ({}): {} | anchor: {} | cite as [Manual: {}]\n\n{}\n",
        lang.code(),
        section.title,
        section.anchor,
        section.title,
        section.text
    );
    if section.cut {
        let _ = writeln!(out, "\n[section cut at {} characters]", teach::SECTION_CAP);
        if !section.inner.is_empty() {
            out.push_str("sections inside it, each readable with its anchor:\n");
            for (title, anchor) in section.inner.iter().take(30) {
                let _ = writeln!(out, "- {title} | anchor: {anchor}");
            }
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------- device_help

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DeviceArgs {
    type_id: String,
    #[serde(default)]
    query: Option<String>,
}

fn device_help(host: &mut dyn AssistHost, _: &Call<'_>, args: &Value) -> Result<String, String> {
    let a: DeviceArgs = parse(args)?;
    let lang = language(host, None);
    let about = help::book().about(&a.type_id);
    let name = host.registry().descriptor(&a.type_id).map(|d| d.name);
    let doc = teach::device_doc(&a.type_id);
    if about.is_none() && doc.is_none() && name.is_none() {
        return Err(format!(
            "there is no built-in device `{}`: device_types lists the type ids",
            teach::cap(&a.type_id, 60).0
        ));
    }
    let mut out = format!("device {}", a.type_id);
    if let Some(n) = name {
        let _ = write!(out, " | name: {n}");
    }
    out.push('\n');
    if let Some(about) = about {
        let text = i18n::with_language(lang, || i18n::tr(about).into_owned());
        let _ = writeln!(out, "about: {text}");
    }
    let Some(doc) = doc else {
        out.push_str(
            "the device reference has no section for it; the manual's Devices section is general: [Manual: Devices]\n",
        );
        return Ok(out);
    };
    out.push_str("device reference (English; read by section) | cite the manual's [Manual: Devices] for the overview\n");
    let query = a.query.as_deref().map(str::trim).filter(|q| !q.is_empty());
    match query {
        None => {
            let (intro, cut) = teach::cap(&doc.intro, 1_500);
            let _ = writeln!(out, "\n{intro}{}", if cut { "\n[cut]" } else { "" });
            let names: Vec<&str> = doc.sections.iter().map(|s| s.heading.as_str()).collect();
            let _ = writeln!(
                out,
                "\nsections: {} (ask again with query to read the ones about a word)",
                names.join(", ")
            );
        }
        Some(q) => {
            let found = teach::device_sections(doc, q, 3);
            if found.is_empty() {
                let names: Vec<&str> = doc.sections.iter().map(|s| s.heading.as_str()).collect();
                let _ = writeln!(
                    out,
                    "\nno section of this device mentions {:?}; its sections are: {}",
                    teach::cap(q, 60).0,
                    names.join(", ")
                );
            }
            for s in found {
                let (text, cut) = teach::cap(&s.text, DEVICE_SECTION_CAP);
                let _ = writeln!(
                    out,
                    "\n### {}\n{text}{}",
                    s.heading,
                    if cut { "\n[section cut]" } else { "" }
                );
                if out.len() >= DEVICE_CAP {
                    break;
                }
            }
        }
    }
    let (text, _) = teach::cap(&out, DEVICE_CAP);
    Ok(text)
}

// ---------------------------------------------------------------------- control_help

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ControlArgs {
    id: String,
    #[serde(default)]
    lang: Option<String>,
}

fn control_help(host: &mut dyn AssistHost, _: &Call<'_>, args: &Value) -> Result<String, String> {
    let a: ControlArgs = parse(args)?;
    let lang = language(host, a.lang.as_deref());
    let book = help::book();
    if let Some(rest) = a.id.strip_prefix(help::PARAM_PREFIX)
        && let Some((type_id, key)) = rest.split_once(':')
        && let Some(desc) = host.registry().descriptor(type_id)
        && let Some(param) = desc.params.iter().find(|p| p.key == key)
    {
        let text = i18n::with_language(lang, || {
            let mut s = format!("{}. {}", i18n::tr(param.name), help::range_text(param));
            if let Some(about) = book.about(type_id) {
                let _ = write!(s, " {}: {}", desc.name, i18n::tr(about));
            }
            s
        });
        return Ok(format!(
            "control {} | parameter of {}\n{text}\nmore: [Manual: Devices]\n",
            a.id, desc.name
        ));
    }
    let Some(entry) = book.control(&a.id) else {
        let low = a.id.to_lowercase();
        let mut ids: Vec<(usize, &str)> = book
            .control_ids()
            .map(|c| (teach::distance(&low, c), c))
            .collect();
        ids.sort();
        let similar: Vec<&str> = ids
            .into_iter()
            .take(SIMILAR)
            .filter(|(d, c)| *d <= low.len().max(c.len()) / 2)
            .map(|(_, c)| c)
            .collect();
        return Err(if similar.is_empty() {
            format!(
                "no help text for the control {:?}: search the manual with manual_search instead",
                teach::cap(&a.id, 60).0
            )
        } else {
            format!(
                "no help text for the control {:?}; similar ids: {}",
                teach::cap(&a.id, 60).0,
                similar.join(", ")
            )
        });
    };
    let (title, text) = i18n::with_language(lang, || {
        (
            i18n::tr(&entry.title).into_owned(),
            i18n::tr(&entry.text).into_owned(),
        )
    });
    let mut out = format!("control {} | {title}\n{text}\n", a.id);
    if let Some(more) = &entry.more {
        let _ = writeln!(out, "more: [Manual: {more}]");
    }
    Ok(out)
}
