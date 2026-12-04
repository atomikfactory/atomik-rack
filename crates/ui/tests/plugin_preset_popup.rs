//! The preset pop-up of a plugin window's strip: the search box and the list, narrowed by what is
//! typed, driven by the pointer and by Up, Down and Enter; it loads the chosen preset and closes;
//! each state's display list matches its golden (English here, French in `french_goldens.rs`).

mod support;

use atomik_ui::kurbo::Point;
use atomik_ui::plugin_data::PresetItem;
use atomik_ui::{
    DisplayList, Key, Modifiers, POPUP_ROWS, PluginPresetPopup, Theme, UiAction, UiEvent,
};
use support::*;

fn item(id: &str, group: &str, name: &str) -> PresetItem {
    PresetItem {
        id: id.into(),
        name: name.into(),
        group: group.into(),
    }
}

fn presets() -> Vec<PresetItem> {
    vec![
        item("warm", "Factory", "Warm Pad"),
        item("glass", "Factory", "Glass Bells"),
        item("sub", "Bass", "Sub Drop"),
        item("pluck", "", "Soft Pluck"),
    ]
}

fn popup() -> PluginPresetPopup {
    let mut p = PluginPresetPopup::new(Theme::dark());
    p.open(key("lead"), presets(), Some("glass".into()));
    p
}

fn press(p: &mut PluginPresetPopup, k: Key) -> atomik_ui::PresetPopupOutcome {
    p.handle(&UiEvent::Key {
        key: k,
        modifiers: Modifiers::NONE,
        pressed: true,
    })
}

fn type_text(p: &mut PluginPresetPopup, text: &str) {
    for c in text.chars() {
        press(p, Key::Char(c));
    }
}

fn load(id: &str) -> UiAction {
    UiAction::LoadPluginPreset {
        device: key("lead"),
        preset: id.into(),
    }
}

fn ids(p: &PluginPresetPopup) -> Vec<String> {
    p.visible().iter().map(|i| i.id.clone()).collect()
}

#[test]
fn it_opens_on_the_list_with_the_preset_loaded_last_highlighted() {
    let p = popup();
    assert!(p.is_open());
    assert_eq!(p.device(), Some(&key("lead")));
    assert_eq!(ids(&p), ["warm", "glass", "sub", "pluck"]);
    assert_eq!(p.highlighted().map(|i| i.id.as_str()), Some("glass"));
    assert_eq!(p.query(), "");
    // An empty list opens nothing.
    let mut closed = PluginPresetPopup::new(Theme::dark());
    closed.open(key("lead"), Vec::new(), None);
    assert!(!closed.is_open());
}

#[test]
fn typing_narrows_the_list_by_group_and_name_in_any_case_and_backspace_widens_it() {
    let mut p = popup();
    type_text(&mut p, "fac pad");
    assert_eq!(ids(&p), ["warm"]);
    assert_eq!(p.query(), "fac pad");
    for _ in 0..4 {
        press(&mut p, Key::Backspace);
    }
    assert_eq!(ids(&p), ["warm", "glass"], "`fac` is left");
    press(&mut p, Key::Backspace);
    press(&mut p, Key::Backspace);
    press(&mut p, Key::Backspace);
    assert_eq!(ids(&p).len(), 4);
    type_text(&mut p, "zzz");
    assert!(p.visible().is_empty() && p.highlighted().is_none());
    // Enter on an empty match list does nothing.
    let out = press(&mut p, Key::Enter);
    assert!(out.actions.is_empty() && !out.close);
}

#[test]
fn arrows_move_the_highlight_and_enter_loads_it_and_closes() {
    let mut p = popup();
    press(&mut p, Key::Down);
    assert_eq!(p.highlighted().unwrap().id, "sub");
    press(&mut p, Key::Up);
    press(&mut p, Key::Up);
    assert_eq!(p.highlighted().unwrap().id, "warm");
    press(&mut p, Key::Up);
    assert_eq!(p.highlighted().unwrap().id, "warm", "it stops at the top");
    press(&mut p, Key::End);
    assert_eq!(p.highlighted().unwrap().id, "pluck");
    press(&mut p, Key::Home);
    let out = press(&mut p, Key::Enter);
    assert_eq!(out.actions, vec![load("warm")]);
    assert!(out.close);
}

#[test]
fn enter_loads_the_highlighted_of_the_narrowed_list() {
    let mut p = popup();
    type_text(&mut p, "sub");
    let out = press(&mut p, Key::Enter);
    assert_eq!(out.actions, vec![load("sub")]);
}

#[test]
fn a_click_on_a_row_loads_it_and_closes_and_a_click_outside_only_closes() {
    let mut p = popup();
    let row = p.row_rect(2).center();
    let out = p.handle(&down(row));
    assert_eq!(out.actions, vec![load("sub")]);
    assert!(out.close);
    let mut p = popup();
    let out = p.handle(&down(Point::new(-5.0, -5.0)));
    assert!(out.actions.is_empty() && out.close);
    // A click in the search box does nothing.
    let mut p = popup();
    let out = p.handle(&down(p.search_rect().center()));
    assert_eq!(out, atomik_ui::PresetPopupOutcome::default());
}

#[test]
fn hovering_a_row_highlights_it() {
    let mut p = popup();
    p.handle(&mv(p.row_rect(0).center()));
    assert_eq!(p.highlighted().unwrap().id, "warm");
}

#[test]
fn escape_closes_without_loading() {
    let mut p = popup();
    let out = press(&mut p, Key::Escape);
    assert!(out.close && out.actions.is_empty());
}

#[test]
fn a_long_list_scrolls_and_keeps_the_highlight_in_view() {
    let long: Vec<PresetItem> = (0..60)
        .map(|i| item(&format!("p{i}"), "", &format!("Preset {i}")))
        .collect();
    let mut p = PluginPresetPopup::new(Theme::dark());
    p.open(key("lead"), long, Some("p40".into()));
    let h = p.size().height;
    assert_eq!(
        h,
        p.row_rect(POPUP_ROWS - 1).y1 + 4.0,
        "the window holds {POPUP_ROWS} rows"
    );
    let at = |p: &PluginPresetPopup| {
        (0..POPUP_ROWS).any(|k| p.row_at(p.row_rect(k).center()).is_some_and(|i| i == 40))
    };
    assert!(at(&p), "the preset loaded last is in view");
    for _ in 0..30 {
        press(&mut p, Key::Down);
    }
    assert_eq!(p.highlighted().unwrap().id, "p59", "stops at the end");
    press(&mut p, Key::PageUp);
    assert_eq!(p.highlighted().unwrap().id, format!("p{}", 59 - POPUP_ROWS));
    let before = p.row_at(p.row_rect(0).center());
    p.handle(&UiEvent::Wheel {
        delta: atomik_ui::kurbo::Vec2::new(0.0, -1.0),
        pos: p.row_rect(0).center(),
        modifiers: Modifiers::NONE,
    });
    assert!(
        p.row_at(p.row_rect(0).center()) > before,
        "the wheel scrolls"
    );
    // The window keeps its size whatever is typed.
    type_text(&mut p, "7");
    assert_eq!(p.size().height, h);
}

#[test]
fn a_closed_popup_ignores_events() {
    let mut p = PluginPresetPopup::new(Theme::dark());
    assert_eq!(press(&mut p, Key::Enter), Default::default());
}

#[test]
fn the_popup_matches_its_goldens() {
    let mut p = popup();
    let paint = |name: &str, p: &PluginPresetPopup| {
        let mut dl = DisplayList::new();
        p.paint(&mut dl);
        starter::check_golden(
            &format!("plugin_preset_popup_{name}_1x.json"),
            &dl.to_json(),
        );
    };
    paint("open", &p);
    type_text(&mut p, "fac");
    paint("filtered", &p);
    type_text(&mut p, "zz");
    paint("empty", &p);
}
