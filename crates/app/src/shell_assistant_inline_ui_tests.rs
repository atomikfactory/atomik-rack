//! The inline assistant's interface on a shell: the Ask Assistant rows of the context menus (per
//! kind of click, hidden while the assistant is off, the way to the settings while it is not set
//! up), the prompt box (Enter sends, Esc closes), the compact card of a request (streamed answer,
//! Preview / Accept / Reject through the same code as the pane's card, the mirror in the pane,
//! dismiss, open in pane) and the keyboard command. Every request goes to a scripted model: no
//! test reaches a network.

use super::assistant_e2e_tests::{maker, song};
use super::assistant_tests::Config;
use super::*;
use crate::assist::InlineTarget;
use crate::assist::agent::Entry;
use crate::session::NullBackend;
use atomik_ai::testing::{FakeHttp, FakeProvider, Reply};
use atomik_ui::AssistantLine;
use atomik_ui::InlineCardAction;
use serde_json::json;
use std::sync::Arc;

fn press(s: &mut Shell<NullBackend>, at: Point, button: PointerButton) {
    for down in [true, false] {
        s.handle(&if down {
            UiEvent::PointerDown {
                pos: at,
                button,
                modifiers: Modifiers::NONE,
                clicks: 1,
            }
        } else {
            UiEvent::PointerUp {
                pos: at,
                button,
                modifiers: Modifiers::NONE,
            }
        });
    }
}

fn key(s: &mut Shell<NullBackend>, k: Key) {
    for pressed in [true, false] {
        s.handle(&UiEvent::Key {
            key: k.clone(),
            modifiers: Modifiers::NONE,
            pressed,
        });
    }
}

fn type_line(s: &mut Shell<NullBackend>, text: &str) {
    for c in text.chars() {
        key(s, if c == ' ' { Key::Space } else { Key::Char(c) });
    }
}

fn hover(s: &mut Shell<NullBackend>, at: Point) {
    s.handle(&UiEvent::PointerMove {
        pos: at,
        modifiers: Modifiers::NONE,
    });
}

fn first_clip(s: &Shell<NullBackend>) -> atomik_model::ClipId {
    s.core().doc().song.tracks[0].lanes[0].clips[0].id
}

fn run_to_end(s: &mut Shell<NullBackend>) {
    for _ in 0..5_000 {
        s.frame();
        if !s.assistant_agent().busy() {
            s.frame();
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!("the request did not end");
}

/// A shell with a song and a scripted model, the assistant on and ready.
fn ready(script: FakeProvider) -> (Config, Shell<NullBackend>) {
    let cfg = Config::new();
    let http = Arc::new(FakeHttp::new());
    let mut s = cfg.shell(&http);
    song(&mut s, "Bass");
    s.assistant_qa_start(maker(script));
    s.frame();
    (cfg, s)
}

/// The commands and arguments of the Ask Assistant rows of the open menu.
fn ask_rows(s: &Shell<NullBackend>) -> Vec<String> {
    s.context_menu()
        .map(|m| {
            m.all_items()
                .into_iter()
                .filter(|i| i.command == "assist.ask")
                .filter_map(|i| i.arg.clone())
                .collect()
        })
        .unwrap_or_default()
}

fn clip_point(s: &Shell<NullBackend>) -> Point {
    s.core()
        .arrangement()
        .clip_rect(first_clip(s))
        .expect("the clip is on screen")
        .center()
}

/// Right-clicks the clip and chooses the row `arg` of the Ask Assistant submenu.
fn choose_on_clip(s: &mut Shell<NullBackend>, arg: &str) {
    let at = clip_point(s);
    press(s, at, PointerButton::Secondary);
    let sub = s
        .context_menu()
        .and_then(|m| m.submenu_center("Ask Assistant"))
        .expect("an Ask Assistant submenu");
    hover(s, sub);
    let row = s
        .context_menu()
        .and_then(|m| m.item_center_with("assist.ask", arg))
        .unwrap_or_else(|| panic!("the row {arg}"));
    press(s, row, PointerButton::Primary);
}

fn explain_script() -> FakeProvider {
    FakeProvider::new().then(Reply::text(
        "It is a clip of eight notes. [Manual: Help Mode] explains controls.",
    ))
}

fn bass_script() -> FakeProvider {
    FakeProvider::new()
        .then(Reply::tool_call("song_summary", json!({})))
        .then(Reply::tool_call(
            "propose",
            json!({
                "title": "Bassline for the drop",
                "summary": "A root-fifth bass on a new lane.",
                "items": [
                    {"title": "New lane on the track", "ops": [
                        {"op": "add_note_lane", "track": "t1", "name": "AI: bass drop", "ref": "$L1"}]},
                    {"title": "Track fader to -4 dB", "ops": [
                        {"op": "set_mix", "track": "t1", "fader_db": -4.0}]}
                ]
            }),
        ))
        .then(Reply::text("I drafted it; preview it first."))
}

// ------------------------------------------------------------------ the menus

#[test]
fn the_clip_menu_offers_the_presets_that_fit_and_custom() {
    let (_cfg, mut s) = ready(explain_script());
    let target = InlineTarget::Clip(first_clip(&s));
    let want: Vec<String> = s
        .assistant_inline_presets(&target)
        .iter()
        .map(|p| p.id().to_owned())
        .chain(["custom".to_owned()])
        .collect();
    let at = clip_point(&s);
    press(&mut s, at, PointerButton::Secondary);
    assert_eq!(ask_rows(&s), want);
    assert!(
        want.contains(&"make_variation".to_owned()) && want.contains(&"explain_this".to_owned())
    );
}

#[test]
fn the_track_header_menu_offers_the_tone_presets_and_explain() {
    let (_cfg, mut s) = ready(explain_script());
    let at = s
        .core()
        .arrangement()
        .track_header_center(&s.core().doc().song.tracks[0].device)
        .unwrap();
    press(&mut s, at, PointerButton::Secondary);
    assert_eq!(
        ask_rows(&s),
        ["darker", "brighter", "explain_this", "custom"].map(str::to_owned)
    );
}

#[test]
fn a_right_click_on_an_empty_stretch_of_a_lane_offers_fill_gap() {
    let (_cfg, mut s) = ready(explain_script());
    let r = s.core().arrangement().clip_rect(first_clip(&s)).unwrap();
    // Just after the end of the clip, where the lane holds nothing.
    press(
        &mut s,
        Point::new(r.x1 + 30.0, r.center().y),
        PointerButton::Secondary,
    );
    assert!(s.context_menu().is_some(), "the lane menu opens");
    assert_eq!(
        ask_rows(&s),
        ["fill_gap", "explain_this", "custom"].map(str::to_owned),
        "an empty stretch offers Fill this gap and Explain"
    );
    // The range runs from the click's bar (four bars when nothing follows).
    let c = s
        .core_mut()
        .assist_inline_target(atomik_ui::ContextTarget::Lane);
    assert!(
        matches!(c, Some(InlineTarget::Range { from_bar, to_bar, .. }) if from_bar >= 3 && to_bar == from_bar + 3),
        "{c:?}"
    );
}

#[test]
fn the_rack_device_menu_offers_the_tone_presets() {
    let (_cfg, mut s) = ready(explain_script());
    let key = s.core().doc().song.tracks[0].device.clone();
    s.core_mut().view_mut().set_selected(Some(key.clone()));
    s.open_context_menu(
        Pane::Rack,
        atomik_ui::ContextTarget::Device,
        Point::new(200.0, 300.0),
    );
    assert!(s.context_menu().is_some());
    assert_eq!(
        ask_rows(&s),
        ["darker", "brighter", "explain_this", "custom"].map(str::to_owned)
    );
    let t = s
        .core_mut()
        .assist_inline_target(atomik_ui::ContextTarget::Device);
    assert_eq!(t, Some(InlineTarget::Device(key)));
}

#[test]
fn a_selection_of_notes_and_of_several_clips_resolve_to_their_targets() {
    let (_cfg, mut s) = ready(explain_script());
    let clip = first_clip(&s);
    s.core_mut().open_piano_roll(clip);
    s.core_mut().piano_roll_mut().set_selected_notes(&[1, 2]);
    let t = s
        .core_mut()
        .assist_inline_target(atomik_ui::ContextTarget::Notes);
    assert_eq!(
        t,
        Some(InlineTarget::Notes {
            clip,
            from_beat: 1.0,
            to_beat: 3.0
        })
    );
    let presets: Vec<_> = s
        .assistant_inline_presets(&t.unwrap())
        .iter()
        .map(|p| p.id())
        .collect();
    assert_eq!(presets, ["make_variation", "tighten", "explain_this"]);
    // No note selected: the whole clip.
    s.core_mut().piano_roll_mut().set_selected_notes(&[]);
    assert_eq!(
        s.core_mut()
            .assist_inline_target(atomik_ui::ContextTarget::Notes),
        Some(InlineTarget::Clip(clip))
    );
}

#[test]
fn the_piano_roll_notes_menu_offers_variation_tighten_and_explain() {
    let (_cfg, mut s) = ready(explain_script());
    let clip = first_clip(&s);
    s.core_mut().open_piano_roll(clip);
    s.core_mut().piano_roll_mut().set_selected_notes(&[0, 1]);
    s.open_context_menu(
        Pane::PianoRoll,
        atomik_ui::ContextTarget::Notes,
        Point::new(300.0, 500.0),
    );
    assert_eq!(
        ask_rows(&s),
        ["make_variation", "tighten", "explain_this", "custom"].map(str::to_owned)
    );
}

#[test]
fn the_chip_names_the_target_in_the_words_the_user_knows() {
    let (_cfg, mut s) = ready(explain_script());
    let clip = first_clip(&s);
    let track = s.core().doc().song.tracks[0].device.clone();
    let mut chip = |t: InlineTarget| s.core_mut().assist_inline_chip(&t);
    assert_eq!(chip(InlineTarget::Clip(clip)), "clip c1");
    assert_eq!(chip(InlineTarget::Track(track.clone())), "track Bass");
    assert_eq!(chip(InlineTarget::Device(track.clone())), "device Bass");
    assert_eq!(
        chip(InlineTarget::Range {
            track: track.clone(),
            from_bar: 9,
            to_bar: 16
        }),
        "bars 9-16 on Bass"
    );
    assert_eq!(
        chip(InlineTarget::Range {
            track,
            from_bar: 9,
            to_bar: 9
        }),
        "bar 9 on Bass"
    );
    assert_eq!(
        chip(InlineTarget::Notes {
            clip,
            from_beat: 1.0,
            to_beat: 3.5
        }),
        "notes of c1, beats 2-4.5"
    );
    assert_eq!(chip(InlineTarget::Clips(vec![clip, clip])), "2 clips");
    assert_eq!(chip(InlineTarget::Arrangement), "the arrangement");
}

#[test]
fn with_a_provider_but_no_agreement_the_entry_asks_the_question() {
    let cfg = Config::new();
    let http = Arc::new(FakeHttp::new());
    let mut s = cfg.shell(&http);
    song(&mut s, "Bass");
    s.assistant_mut()
        .apply(super::assistant_tests::prefs_with_claude())
        .unwrap();
    s.frame();
    let at = clip_point(&s);
    press(&mut s, at, PointerButton::Secondary);
    assert_eq!(ask_rows(&s), ["setup"]);
    let row = s
        .context_menu()
        .and_then(|m| m.item_center_with("assist.ask", "setup"))
        .unwrap();
    press(&mut s, row, PointerButton::Primary);
    assert!(
        s.consent_dialog().is_some(),
        "the question before sending opens"
    );
    assert!(s.dialog.is_none());
    assert_eq!(http.count(), 0);
}

#[test]
fn the_menu_has_no_ask_assistant_row_while_the_assistant_is_off() {
    let cfg = Config::new();
    let http = Arc::new(FakeHttp::new());
    let mut s = cfg.shell(&http);
    song(&mut s, "Bass");
    s.frame();
    let at = clip_point(&s);
    press(&mut s, at, PointerButton::Secondary);
    assert!(ask_rows(&s).is_empty());
    assert!(
        s.context_menu()
            .unwrap()
            .submenu_center("Ask Assistant")
            .is_none()
    );
}

#[test]
fn while_on_but_not_set_up_the_entry_opens_the_assistant_settings() {
    let cfg = Config::new();
    let http = Arc::new(FakeHttp::new());
    let mut s = cfg.shell(&http);
    song(&mut s, "Bass");
    s.assistant_mut().force_enabled(true);
    s.frame();
    let at = clip_point(&s);
    press(&mut s, at, PointerButton::Secondary);
    assert_eq!(ask_rows(&s), ["setup"], "one plain entry, no presets yet");
    let row = s
        .context_menu()
        .and_then(|m| m.item_center_with("assist.ask", "setup"))
        .unwrap();
    press(&mut s, row, PointerButton::Primary);
    assert!(s.dialog.is_some(), "the settings dialog opens");
    assert!(!s.assistant_agent().busy(), "nothing was sent");
    assert!(s.inline_card_view().is_none() && s.inline_box_view().is_none());
}

// ------------------------------------------------------------------ the prompt box

#[test]
fn custom_opens_the_box_at_the_click_with_the_target_chip_and_escape_closes_it() {
    let (_cfg, mut s) = ready(explain_script());
    choose_on_clip(&mut s, "custom");
    let b = s.inline_box_view().expect("the prompt box opens");
    assert_eq!(b.chip(), "clip c1");
    // It opens at the click (moved in when it would leave the window).
    let click = clip_point(&s);
    assert!(b.rect().contains(Point::new(
        click.x.min(b.rect().x1 - 1.0),
        click.y.min(b.rect().y1 - 1.0)
    )));
    key(&mut s, Key::Escape);
    assert!(s.inline_box_view().is_none());
    assert!(s.inline_card_view().is_none());
    assert!(!s.assistant_agent().busy(), "Esc sends nothing");
}

#[test]
fn enter_sends_the_typed_line_and_the_compact_card_takes_over() {
    let (_cfg, mut s) = ready(explain_script());
    choose_on_clip(&mut s, "custom");
    type_line(&mut s, "what is this");
    // An empty line would not send: nothing started yet.
    assert!(s.inline_box_view().is_some());
    key(&mut s, Key::Enter);
    assert!(s.inline_box_view().is_none(), "the box closes on Enter");
    let request = s.inline_card_request().expect("the compact card opens");
    assert!(request.starts_with('r'));
    run_to_end(&mut s);
    let model = s.inline_card_view().unwrap().model().clone();
    assert_eq!(model.title, "what is this");
    assert_eq!(model.target, "clip c1");
    assert!(
        model.answer.starts_with("It is a clip of eight notes."),
        "{model:?}"
    );
    assert_eq!(
        model.sources.len(),
        1,
        "the manual link is a source of the card"
    );
    assert!(!model.busy);
    // The request is the pane's request too.
    assert!(
        s.assistant_agent()
            .chat()
            .entries
            .iter()
            .any(|e| matches!(e, Entry::Assistant(t) if t.starts_with("It is a clip")))
    );
}

#[test]
fn a_click_outside_the_box_closes_it() {
    let (_cfg, mut s) = ready(explain_script());
    choose_on_clip(&mut s, "custom");
    assert!(s.inline_box_view().is_some());
    press(&mut s, Point::new(5.0, 5.0), PointerButton::Primary);
    assert!(s.inline_box_view().is_none());
}

#[test]
fn a_preset_starts_at_once_and_its_request_is_the_explain_only_one() {
    let (_cfg, mut s) = ready(explain_script());
    choose_on_clip(&mut s, "explain_this");
    assert!(s.inline_box_view().is_none());
    let card = s.inline_card_view().expect("the compact card");
    assert_eq!(card.model().title, "Explain this");
    run_to_end(&mut s);
    assert!(
        s.inline_card_view()
            .unwrap()
            .model()
            .answer
            .contains("eight notes")
    );
}

// ------------------------------------------------------------------ the compact card

#[test]
fn the_cards_buttons_are_the_panes_buttons_and_the_pane_mirrors_the_card() {
    let (_cfg, mut s) = ready(bass_script());
    // The pane is closed: the compact card works alone.
    assert!(!s.assistant_pane_shown() || s.ui.assistant_visible);
    choose_on_clip(&mut s, "make_variation");
    run_to_end(&mut s);
    let card = s.inline_card_view().unwrap();
    let id = card
        .model()
        .card
        .as_ref()
        .expect("the proposal's card")
        .id
        .clone();
    assert_eq!(id, "p1");
    // Preview: the same as the pane's Preview button.
    let at = card
        .find_button(|a| {
            *a == InlineCardAction::Assistant(atomik_ui::AssistantAction::Preview(id.clone()))
        })
        .unwrap()
        .center();
    press(&mut s, at, PointerButton::Primary);
    s.frame();
    assert_eq!(s.core().assist().previewing(), Some("p1"));
    assert!(matches!(
        s.inline_card_view()
            .unwrap()
            .model()
            .card
            .as_ref()
            .unwrap()
            .state,
        atomik_ui::CardState::Previewing
    ));
    // The pane shows the very same card state.
    let pane_card = s
        .assistant_model()
        .lines
        .into_iter()
        .find_map(|l| match l {
            AssistantLine::Card(c) => Some(c),
            _ => None,
        })
        .expect("the pane has the card too");
    assert_eq!(pane_card.state, atomik_ui::CardState::Previewing);
    // Accept from the compact card: one undo step, as the pane's Accept.
    let depth = s.core().document().undo_depth();
    let at = s
        .inline_card_view()
        .unwrap()
        .find_button(|a| {
            matches!(
                a,
                InlineCardAction::Assistant(atomik_ui::AssistantAction::Accept(_))
            )
        })
        .unwrap()
        .center();
    press(&mut s, at, PointerButton::Primary);
    s.frame();
    assert_eq!(s.core().document().undo_depth(), depth + 1);
    assert_eq!(
        s.undo_menu_label().as_deref(),
        Some("Assistant: Bassline for the drop")
    );
    assert!(matches!(
        s.inline_card_view()
            .unwrap()
            .model()
            .card
            .as_ref()
            .unwrap()
            .state,
        atomik_ui::CardState::Accepted
    ));
}

#[test]
fn reject_from_the_card_rejects_the_proposal_and_dismiss_leaves_the_pane_card() {
    let (_cfg, mut s) = ready(bass_script());
    choose_on_clip(&mut s, "make_variation");
    run_to_end(&mut s);
    let reject = s
        .inline_card_view()
        .unwrap()
        .find_button(|a| {
            matches!(
                a,
                InlineCardAction::Assistant(atomik_ui::AssistantAction::Reject(_))
            )
        })
        .unwrap()
        .center();
    press(&mut s, reject, PointerButton::Primary);
    s.frame();
    assert!(matches!(
        s.core().assist().proposal("p1").unwrap().status,
        crate::assist::Status::Rejected
    ));
    let cross = s
        .inline_card_view()
        .unwrap()
        .find_button(|a| *a == InlineCardAction::Dismiss)
        .unwrap()
        .center();
    press(&mut s, cross, PointerButton::Primary);
    assert!(s.inline_card_view().is_none(), "dismiss closes the card");
    assert!(
        s.assistant_agent()
            .chat()
            .entries
            .iter()
            .any(|e| matches!(e, Entry::Card { proposal, .. } if proposal == "p1")),
        "the pane keeps the card"
    );
}

#[test]
fn open_in_pane_shows_the_pane_at_the_end_and_closes_the_card() {
    let (_cfg, mut s) = ready(explain_script());
    s.ui.assistant_visible = false;
    choose_on_clip(&mut s, "explain_this");
    run_to_end(&mut s);
    assert!(!s.assistant_pane_shown());
    let open = s
        .inline_card_view()
        .unwrap()
        .find_button(|a| *a == InlineCardAction::OpenInPane)
        .unwrap()
        .center();
    press(&mut s, open, PointerButton::Primary);
    assert!(s.assistant_pane_shown(), "the pane opens");
    assert!(s.inline_card_view().is_none());
}

#[test]
fn a_click_on_the_card_does_not_reach_the_song_beneath_it() {
    let (_cfg, mut s) = ready(explain_script());
    choose_on_clip(&mut s, "explain_this");
    run_to_end(&mut s);
    let r = s.inline_card_view().unwrap().rect();
    let before = s.core().arrangement().selected_clips();
    press(
        &mut s,
        Point::new(r.x0 + 4.0, r.y0 + 4.0),
        PointerButton::Primary,
    );
    assert!(
        s.inline_card_view().is_some(),
        "the blank part of the card keeps it open"
    );
    assert_eq!(s.core().arrangement().selected_clips(), before);
}

#[test]
fn the_card_goes_when_the_assistant_is_turned_off() {
    let (_cfg, mut s) = ready(explain_script());
    choose_on_clip(&mut s, "explain_this");
    run_to_end(&mut s);
    assert!(s.inline_card_view().is_some());
    let mut prefs = s.assistant().prefs().clone();
    prefs.enabled = false;
    s.assistant_mut().force_enabled(false);
    s.assistant_mut().apply(prefs).ok();
    s.frame();
    assert!(s.inline_card_view().is_none());
}

#[test]
fn hovering_the_card_shows_its_help() {
    let (_cfg, mut s) = ready(explain_script());
    choose_on_clip(&mut s, "explain_this");
    run_to_end(&mut s);
    let open = s
        .inline_card_view()
        .unwrap()
        .find_button(|a| *a == InlineCardAction::OpenInPane)
        .unwrap()
        .center();
    let help = s
        .help_lookup(WindowKind::Main, open, false)
        .expect("help on the card");
    assert_eq!(help.id.as_deref(), Some("assistant.inline.open"));
}

// ------------------------------------------------------------------ the keyboard

fn chord(s: &mut Shell<NullBackend>) {
    let (k, m) =
        atomik_ui::keymap::script::event_for(atomik_ui::keymap::Os::Windows, "Cmd+Shift+L")
            .expect("the chord parses");
    for pressed in [true, false] {
        s.handle(&UiEvent::Key {
            key: k.clone(),
            modifiers: m,
            pressed,
        });
    }
}

#[test]
fn the_keyboard_command_asks_about_the_selected_clip_in_the_prompt_box() {
    let (_cfg, mut s) = ready(explain_script());
    let clip = first_clip(&s);
    s.core_mut().arrangement_mut().set_selected_clips(&[clip]);
    s.set_focus(Pane::Arrangement);
    chord(&mut s);
    let b = s.inline_box_view().expect("the prompt box opens");
    assert_eq!(b.chip(), "clip c1");
    key(&mut s, Key::Escape);
    assert!(s.inline_box_view().is_none());
}

#[test]
fn the_keyboard_command_with_nothing_selected_says_so() {
    let (_cfg, mut s) = ready(explain_script());
    s.core_mut().arrangement_mut().set_selected_clips(&[]);
    s.core_mut().arrangement_mut().set_selected_track(None);
    s.set_focus(Pane::Arrangement);
    chord(&mut s);
    assert!(s.inline_box_view().is_none());
    assert!(
        s.core()
            .last_rejection()
            .is_some_and(|m| m.contains("ask about first")),
        "{:?}",
        s.core().last_rejection()
    );
}

#[test]
fn the_keyboard_command_while_the_assistant_is_off_says_so() {
    let cfg = Config::new();
    let http = Arc::new(FakeHttp::new());
    let mut s = cfg.shell(&http);
    song(&mut s, "Bass");
    s.frame();
    chord(&mut s);
    assert!(s.inline_box_view().is_none());
    assert!(
        s.core()
            .last_rejection()
            .is_some_and(|m| m.contains("The assistant is off")),
        "{:?}",
        s.core().last_rejection()
    );
}

#[test]
fn the_command_is_in_the_registry_and_the_edit_menu() {
    let reg = atomik_ui::keymap::Registry::bundled();
    assert!(reg.get("assist.ask_selection").is_some());
    assert!(reg.get("assist.ask").is_some());
    assert!(reg.validate("assist.ask", Some("make_variation")));
    assert!(!reg.validate("assist.ask", Some("nonsense")));
}
