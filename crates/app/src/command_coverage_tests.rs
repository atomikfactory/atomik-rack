//! Every command of the registry reaches a handler, proved from the declared id lists next to
//! the handlers, without running anything.
//!
//! A command is run by (1) the focused view (the `COMMAND_IDS` of each view, the clipboard and
//! the pane core), then (2) the shell: the arms of `Shell::run_shell_command`
//! ([`SHELL_COMMAND_IDS`]), the Piano Keys ([`KEYS_COMMAND_IDS`]) and last
//! [`AppCommand::from_command`]. The rule: each id has exactly one app-level handler (a shell
//! arm or an `AppCommand`), unless only views take it (an editor key such as `editor.legato`).

use crate::app_core::{CLIPBOARD_COMMAND_IDS, PANE_COMMAND_IDS};
use crate::commands::AppCommand;
use crate::shell::{KEYS_COMMAND_IDS, SHELL_COMMAND_IDS};
use atomik_ui::keymap::{ArgKind, Registry};
use std::collections::BTreeSet;

/// The lists of the handlers that take a command when their view has it (a pane-level handler:
/// several may take one id).
fn pane_lists() -> Vec<(&'static str, &'static [&'static str])> {
    vec![
        ("rack", atomik_ui::rack::COMMAND_IDS),
        ("arrangement", atomik_ui::arrangement::COMMAND_IDS),
        ("piano roll", atomik_ui::piano_roll::COMMAND_IDS),
        ("tab editor", atomik_ui::tab_editor::COMMAND_IDS),
        ("chord sheet", atomik_ui::chord_sheet::COMMAND_IDS),
        ("chord trainer", atomik_ui::chord_trainer::COMMAND_IDS),
        ("step editor", atomik_ui::step_editor::COMMAND_IDS),
        ("sample editor", atomik_ui::sample_editor::COMMAND_IDS),
        ("slice editor", atomik_ui::slice_editor::COMMAND_IDS),
        ("audio editor", atomik_ui::audio_editor::COMMAND_IDS),
        ("console", atomik_ui::console::COMMAND_IDS),
        ("launcher", atomik_ui::launcher::COMMAND_IDS),
        ("text field", atomik_ui::text_field::COMMAND_IDS),
        ("tools", atomik_ui::viewport::TOOL_COMMAND_IDS),
        ("clipboard", CLIPBOARD_COMMAND_IDS),
        ("pane core", PANE_COMMAND_IDS),
    ]
}

/// The lists of the handlers of the shell itself (an app-level handler).
fn shell_lists() -> Vec<(&'static str, &'static [&'static str])> {
    vec![
        ("shell", SHELL_COMMAND_IDS),
        ("piano keys", KEYS_COMMAND_IDS),
    ]
}

/// Whether the app has an `AppCommand` for `id`, with no argument or with one of its choices.
fn has_app_command(id: &str, args: Option<ArgKind>) -> bool {
    if AppCommand::from_command(id, None).is_some() {
        return true;
    }
    match args {
        Some(ArgKind::Choice(choices)) => choices
            .iter()
            .any(|c| AppCommand::from_command(id, Some(c)).is_some()),
        None => false,
    }
}

#[test]
fn every_declared_id_is_in_the_registry() {
    let registry = Registry::bundled();
    let mut missing = Vec::new();
    for (name, list) in pane_lists().into_iter().chain(shell_lists()) {
        for id in list {
            if registry.get(id).is_none() {
                missing.push(format!("{name}: {id}"));
            }
        }
    }
    assert!(
        missing.is_empty(),
        "declared ids not in the registry: {missing:?}"
    );
}

#[test]
fn declared_lists_have_no_duplicates() {
    for (name, list) in pane_lists().into_iter().chain(shell_lists()) {
        let set: BTreeSet<&&str> = list.iter().collect();
        assert_eq!(set.len(), list.len(), "{name} lists an id twice");
    }
}

#[test]
fn every_command_has_exactly_one_app_level_handler() {
    let registry = Registry::bundled();
    let pane: BTreeSet<&str> = pane_lists()
        .into_iter()
        .flat_map(|(_, l)| l.iter().copied())
        .collect();
    let shell: BTreeSet<&str> = shell_lists()
        .into_iter()
        .flat_map(|(_, l)| l.iter().copied())
        .collect();
    let (mut doubles, mut orphans) = (Vec::new(), Vec::new());
    for def in registry.commands() {
        let in_shell = shell.contains(def.id);
        let mapped = has_app_command(def.id, def.args);
        if in_shell && mapped {
            doubles.push(def.id.to_owned());
        }
        if !in_shell && !mapped && !pane.contains(def.id) {
            orphans.push(def.id.to_owned());
        }
    }
    doubles.sort();
    orphans.sort();
    assert!(
        doubles.is_empty(),
        "ids with both a shell arm and an AppCommand (the arm shadows the command): {doubles:?}"
    );
    assert!(orphans.is_empty(), "ids no handler takes: {orphans:?}");
}

/// Every form of a command the registry accepts: its id with no argument (when it takes none)
/// and with each of its choices.
fn command_forms() -> Vec<(&'static str, Option<&'static str>)> {
    let registry = Registry::bundled();
    let mut forms = Vec::new();
    for def in registry.commands() {
        if registry.validate(def.id, None) {
            forms.push((def.id, None));
        }
        if let Some(ArgKind::Choice(choices)) = def.args {
            forms.extend(choices.iter().map(|c| (def.id, Some(*c))));
        }
    }
    forms
}

#[test]
fn no_two_command_forms_parse_to_the_same_app_command() {
    let parsed: Vec<_> = command_forms()
        .into_iter()
        .filter_map(|(id, arg)| AppCommand::from_command(id, arg).map(|c| (id, arg, c)))
        .collect();
    assert!(parsed.len() > 400, "{} commands parse", parsed.len());
    for (i, (id, arg, command)) in parsed.iter().enumerate() {
        for (other_id, other_arg, other) in &parsed[i + 1..] {
            assert!(
                command != other,
                "{id} {arg:?} and {other_id} {other_arg:?} both give {command:?}"
            );
        }
    }
}

#[test]
fn an_id_a_shell_arm_takes_never_parses() {
    let shell: BTreeSet<&str> = shell_lists()
        .into_iter()
        .flat_map(|(_, l)| l.iter().copied())
        .collect();
    for (id, arg) in command_forms() {
        if shell.contains(id) {
            assert_eq!(AppCommand::from_command(id, arg), None, "{id} {arg:?}");
        }
    }
}
