//! The quantize panel: every value steps with its buttons and the wheel, the groove row cycles
//! through the offered grooves, a groove dims the grid, APPLY and EXTRACT need a target, the
//! library lists, deletes and scrolls, and the settings become the model's parameters.

mod support;

use atomik_core::PPQ;
use atomik_model::StepResolution;
use atomik_ui::kurbo::{Point, Rect, Vec2};
use atomik_ui::quantize_panel::GRIDS;
use atomik_ui::{
    DisplayList, GrooveEntry, QuantizeAction, QuantizeRow, QuantizeValues, QuantizeView, Theme,
    UiAction, UiEvent,
};
use support::*;

const BOUNDS: Rect = Rect::new(0.0, 0.0, 900.0, 760.0);

fn groove(name: &str, builtin: bool) -> GrooveEntry {
    GrooveEntry {
        name: name.to_owned(),
        step: StepResolution::Sixteenth,
        slots: 2,
        builtin,
    }
}

fn view() -> QuantizeView {
    let mut v = QuantizeView::new(Theme::dark(), QuantizeValues::default());
    v.set_bounds(BOUNDS);
    v.set_grooves(vec![
        groove("Straight", true),
        groove("Swing 60%", true),
        groove("Mine", false),
    ]);
    v.set_target("2 selected clips".into(), true, true);
    v
}

fn click(v: &mut QuantizeView, p: Point) -> Vec<QuantizeAction> {
    let mut out = v.handle(&down(p));
    out.extend(v.handle(&up(p)));
    out.into_iter()
        .filter_map(|a| match a {
            UiAction::Quantize(q) => Some(q),
            _ => None,
        })
        .collect()
}

/// A click at a point worked out from the view itself.
macro_rules! clk {
    ($v:ident, $e:expr) => {{
        let p = $e;
        click(&mut $v, p)
    }};
}

fn texts(v: &QuantizeView) -> Vec<String> {
    let mut dl = DisplayList::new();
    v.paint(&mut dl);
    dl.texts().into_iter().map(str::to_string).collect()
}

fn has(texts: &[String], t: &str) -> bool {
    texts.iter().any(|x| x.contains(t))
}

fn wheel(v: &mut QuantizeView, p: Point, dy: f64) {
    v.handle(&UiEvent::Wheel {
        pos: p,
        delta: Vec2::new(0.0, dy),
        modifiers: Default::default(),
    });
}

#[test]
fn the_panel_paints_its_rows_values_and_buttons() {
    let v = view();
    let t = texts(&v);
    for want in [
        "QUANTIZE",
        "Applies to: 2 selected clips",
        "Grid",
        "1/16",
        "Strength",
        "100 %",
        "Swing",
        "50 %",
        "Groove",
        "None",
        "Humanize timing",
        "Humanize velocity",
        "Seed",
        "Snap note ends",
        "OFF",
        "APPLY",
        "GROOVES IN THIS SONG",
        "Mine",
        "DELETE",
        "EXTRACT GROOVE FROM CLIP",
        "GROOVE FROM MIDI FILE",
        "Grid per note",
        "Move controllers",
        "Move param lanes",
        "Note length",
        "Length strength",
        "GROOVE FROM AUDIO CLIP",
        "CLOSE",
    ] {
        assert!(has(&t, want), "{want} in {t:?}");
    }
}

#[test]
fn an_empty_library_and_no_target_say_so() {
    let mut v = QuantizeView::new(Theme::dark(), QuantizeValues::default());
    v.set_bounds(BOUNDS);
    let t = texts(&v);
    assert!(has(&t, "Applies to: nothing selected"));
    assert!(has(&t, "None yet: extract one from a clip or a MIDI file."));
}

#[test]
fn plus_and_minus_step_each_value_within_its_range() {
    let mut v = view();
    let press = |v: &mut QuantizeView, row, plus: bool| {
        let r = if plus {
            v.plus_rect(row)
        } else {
            v.minus_rect(row)
        };
        click(v, r.center());
    };
    press(&mut v, QuantizeRow::Strength, false);
    assert_eq!(v.values().strength, 95);
    for _ in 0..30 {
        press(&mut v, QuantizeRow::Strength, false);
    }
    assert_eq!(v.values().strength, 0, "stops at 0");
    press(&mut v, QuantizeRow::Strength, true);
    assert_eq!(v.values().strength, 5);
    for _ in 0..40 {
        press(&mut v, QuantizeRow::Swing, true);
    }
    assert_eq!(v.values().swing, 75, "swing stops at 75");
    for _ in 0..40 {
        press(&mut v, QuantizeRow::Swing, false);
    }
    assert_eq!(v.values().swing, 50, "and at 50");
    press(&mut v, QuantizeRow::Grid, true);
    assert_eq!(v.value_text(QuantizeRow::Grid), "1/16 triplet");
    press(&mut v, QuantizeRow::HumanizeTime, true);
    press(&mut v, QuantizeRow::HumanizeVelocity, true);
    press(&mut v, QuantizeRow::Seed, true);
    assert_eq!(
        (
            v.values().humanize_time,
            v.values().humanize_velocity,
            v.values().seed
        ),
        (5, 5, 1)
    );
    // The snap row toggles from either button or its value window.
    press(&mut v, QuantizeRow::SnapEnds, true);
    assert!(v.values().snap_ends);
    clk!(v, v.value_rect(QuantizeRow::SnapEnds).center());
    assert!(!v.values().snap_ends);
}

#[test]
fn the_wheel_steps_the_row_under_the_pointer() {
    let mut v = view();
    let at = v.value_rect(QuantizeRow::Strength).center();
    wheel(&mut v, at, -1.0);
    assert_eq!(v.values().strength, 95);
    wheel(&mut v, at, 1.0);
    wheel(&mut v, at, 1.0);
    assert_eq!(v.values().strength, 100, "clamped");
    let at = v.value_rect(QuantizeRow::Swing).center();
    wheel(&mut v, at, 1.0);
    assert_eq!(v.values().swing, 51);
}

#[test]
fn the_groove_row_cycles_none_builtins_and_the_songs_grooves() {
    let mut v = view();
    let plus = v.plus_rect(QuantizeRow::Groove).center();
    let minus = v.minus_rect(QuantizeRow::Groove).center();
    let names: Vec<_> = (0..4)
        .map(|_| {
            click(&mut v, plus);
            v.value_text(QuantizeRow::Groove)
        })
        .collect();
    assert_eq!(names, ["Straight", "Swing 60%", "Mine", "None"]);
    click(&mut v, minus);
    assert_eq!(
        v.values().groove.as_deref(),
        Some("Mine"),
        "wraps backwards"
    );
}

#[test]
fn a_groove_sets_the_grid_and_enables_its_velocity() {
    let mut v = view();
    assert!(v.row_enabled(QuantizeRow::Grid));
    assert!(!v.row_enabled(QuantizeRow::GrooveVelocity));
    let before = v.values().clone();
    clk!(v, v.plus_rect(QuantizeRow::GrooveVelocity).center());
    assert_eq!(*v.values(), before, "a disabled row does not step");
    clk!(v, v.plus_rect(QuantizeRow::Groove).center());
    assert!(!v.row_enabled(QuantizeRow::Grid));
    assert!(v.row_enabled(QuantizeRow::GrooveVelocity));
    assert_eq!(v.value_text(QuantizeRow::Grid), "1/16 (groove)");
    clk!(v, v.minus_rect(QuantizeRow::Grid).center());
    assert_eq!(
        v.values().grid,
        before.grid,
        "the grid does not move while a groove sets it"
    );
    clk!(v, v.minus_rect(QuantizeRow::GrooveVelocity).center());
    assert_eq!(v.values().groove_velocity, 95);
}

#[test]
fn a_chosen_groove_that_goes_away_is_dropped() {
    let mut v = view();
    v.select_groove("Mine");
    assert_eq!(v.values().groove.as_deref(), Some("Mine"));
    v.set_grooves(vec![groove("Straight", true)]);
    assert_eq!(v.values().groove, None);
    v.select_groove("nope");
    assert_eq!(v.values().groove, None, "an unknown name is ignored");
}

#[test]
fn the_settings_become_the_models_parameters() {
    let mut v = view();
    for (row, n) in [
        (QuantizeRow::Strength, -2i32),
        (QuantizeRow::Swing, 16),
        (QuantizeRow::HumanizeTime, 4),
        (QuantizeRow::HumanizeVelocity, 2),
        (QuantizeRow::Seed, 7),
        (QuantizeRow::Grid, -1),
    ] {
        for _ in 0..n.abs() {
            v.step(row, n.signum());
        }
    }
    v.step(QuantizeRow::SnapEnds, 1);
    let p = v.params();
    assert_eq!(p.grid, GRIDS[2].1);
    assert_eq!(p.grid, PPQ / 3, "a triplet eighth");
    assert!((p.strength - 0.9).abs() < 1e-6);
    assert_eq!(p.swing, 66);
    assert!((p.humanize_time - 0.2).abs() < 1e-6);
    assert!((p.humanize_velocity - 0.1).abs() < 1e-6);
    assert_eq!((p.seed, p.snap_ends, &p.groove), (7, true, &None));
    p.validate().unwrap();
    // Every combination the panel can make is a valid parameter set.
    for g in 0..GRIDS.len() {
        let values = QuantizeValues {
            grid: g,
            ..QuantizeValues::default()
        };
        values.params().validate().unwrap();
    }
}

#[test]
fn apply_and_extract_need_a_target_and_close_always_works() {
    let mut v = view();
    assert_eq!(clk!(v, v.apply_rect().center()), [QuantizeAction::Apply]);
    assert_eq!(
        clk!(v, v.extract_rect().center()),
        [QuantizeAction::Extract]
    );
    assert_eq!(clk!(v, v.close_rect().center()), [QuantizeAction::Close]);
    v.set_target(String::new(), false, false);
    assert!(clk!(v, v.apply_rect().center()).is_empty());
    assert!(clk!(v, v.extract_rect().center()).is_empty());
    assert_eq!(clk!(v, v.close_rect().center()), [QuantizeAction::Close]);
    v.set_target("4 selected notes".into(), true, false);
    assert_eq!(clk!(v, v.apply_rect().center()), [QuantizeAction::Apply]);
    assert!(clk!(v, v.extract_rect().center()).is_empty());
}

#[test]
fn the_extract_row_steps_the_measure_and_the_slot_count() {
    let mut v = view();
    clk!(v, v.plus_rect(QuantizeRow::ExtractStep).center());
    assert_eq!(v.values().extract_step, StepResolution::ThirtySecond);
    clk!(v, v.plus_rect(QuantizeRow::ExtractStep).center());
    assert_eq!(
        v.values().extract_step,
        StepResolution::ThirtySecond,
        "stops"
    );
    for _ in 0..3 {
        clk!(v, v.plus_rect(QuantizeRow::ExtractSlots).center());
    }
    assert_eq!(v.values().extract_slots, 5);
    for _ in 0..40 {
        clk!(v, v.minus_rect(QuantizeRow::ExtractSlots).center());
    }
    assert_eq!(v.values().extract_slots, 1);
    for _ in 0..80 {
        v.step(QuantizeRow::ExtractSlots, 1);
    }
    assert_eq!(v.values().extract_slots, 32);
}

#[test]
fn delete_names_the_groove_of_its_row_and_the_list_scrolls() {
    let mut v = view();
    let del = v.delete_rect(0).expect("one row");
    assert_eq!(
        click(&mut v, del.center()),
        [QuantizeAction::Delete("Mine".into())]
    );
    // Six grooves: three rows show, the wheel over the list scrolls.
    let mut grooves = vec![groove("Straight", true)];
    grooves.extend((1..=6).map(|i| groove(&format!("g{i}"), false)));
    v.set_grooves(grooves);
    assert!(v.delete_rect(2).is_some() && v.delete_rect(3).is_none());
    let in_list = v.library_row_rect(0).unwrap().center();
    wheel(&mut v, in_list, -1.0);
    assert!(v.delete_rect(0).is_none(), "the first row scrolled out");
    let del = v.delete_rect(3).expect("the fourth row scrolled in");
    assert_eq!(
        click(&mut v, del.center()),
        [QuantizeAction::Delete("g4".into())]
    );
}

#[test]
fn the_panel_is_centred_and_keeps_inside_a_small_window() {
    let mut v = view();
    let p = v.panel();
    assert!((p.center().x - BOUNDS.center().x).abs() < 1.0);
    v.set_bounds(Rect::new(0.0, 0.0, 300.0, 300.0));
    let p = v.panel();
    assert!(p.x0 >= 0.0 && p.x1 <= 300.0 && p.y1 <= 300.0, "{p:?}");
}

#[test]
fn the_panel_matches_its_golden() {
    let v = view();
    let mut dl = DisplayList::new();
    v.paint(&mut dl);
    starter::check_golden("quantize_panel_1x.json", &dl.to_json());
}

#[test]
#[ignore = "writes a preview image; run explicitly"]
fn preview_png() {
    use support::cpu::CpuCanvas;
    let mut v = view();
    v.set_scale(1.5);
    v.select_groove("Mine");
    v.step(QuantizeRow::HumanizeTime, 1);
    let mut text = atomik_ui::TextEngine::new();
    let mut canvas = CpuCanvas::new(1350, 1050, &mut text);
    v.paint(&mut canvas);
    let png = canvas.finish().into_png().expect("png");
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/preview/quantize_panel.png");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, png).unwrap();
    println!("wrote {}", path.display());
}

#[test]
fn dragging_a_value_up_or_down_steps_it_and_a_click_changes_nothing() {
    let mut v = view();
    let at = v.value_rect(QuantizeRow::Swing).center();
    let to = |dy: f64| Point::new(at.x, at.y + dy);
    v.handle(&down(at));
    assert!(v.is_dragging());
    v.handle(&mv(to(-15.0)));
    assert_eq!(v.values().swing, 53, "5 px per step, up increases");
    v.handle(&mv(to(-5.0)));
    assert_eq!(v.values().swing, 51, "and down decreases");
    v.handle(&up(to(-5.0)));
    assert!(!v.is_dragging());
    v.handle(&mv(to(-100.0)));
    assert_eq!(v.values().swing, 51, "a released pointer drags nothing");
    // A grid drag steps the list in order; a click on the value box changes nothing.
    let grid = v.value_rect(QuantizeRow::Grid).center();
    let before = v.values().grid;
    v.handle(&down(grid));
    v.handle(&up(grid));
    assert_eq!(v.values().grid, before);
    v.handle(&down(grid));
    v.handle(&mv(Point::new(grid.x, grid.y - 10.0)));
    assert_eq!(v.values().grid, before + 2);
}

fn press(v: &mut QuantizeView, key: atomik_ui::Key) -> Vec<QuantizeAction> {
    v.handle(&UiEvent::Key {
        key,
        modifiers: Default::default(),
        pressed: true,
    })
    .into_iter()
    .filter_map(|a| match a {
        UiAction::Quantize(q) => Some(q),
        _ => None,
    })
    .collect()
}

fn type_text(v: &mut QuantizeView, text: &str) {
    for ch in text.chars() {
        press(v, atomik_ui::Key::Char(ch));
    }
}

#[test]
fn humanize_length_and_legato_have_rows_that_reach_the_models_parameters() {
    let mut v = view();
    for _ in 0..4 {
        v.step(QuantizeRow::HumanizeLength, 1);
    }
    v.step(QuantizeRow::Legato, 1);
    assert_eq!(v.value_text(QuantizeRow::HumanizeLength), "20 %");
    assert_eq!(v.value_text(QuantizeRow::Legato), "ON");
    let p = v.params();
    assert!((p.humanize_length - 0.2).abs() < 1e-6);
    assert!(p.legato);
    p.validate().unwrap();
    // The toggle flips on a click of its value, and is not a drag.
    let r = v.value_rect(QuantizeRow::Legato).center();
    clk!(v, r);
    assert_eq!(v.value_text(QuantizeRow::Legato), "OFF");
    v.handle(&down(r));
    assert!(!v.is_dragging());
    v.handle(&up(r));
    let t = texts(&v);
    assert!(has(&t, "Humanize length") && has(&t, "Legato"));
}

#[test]
fn the_name_field_shows_a_song_groove_and_a_built_in_one_has_no_name_to_edit() {
    let mut v = view();
    assert_eq!(v.name_text(), "");
    assert!(!v.wants_text());
    // A click on the field with no song groove chosen does not take the keys.
    clk!(v, v.name_rect().center());
    assert!(!v.wants_text());
    v.select_groove("Straight");
    assert_eq!(v.name_text(), "", "a built-in groove is not renamed");
    clk!(v, v.name_rect().center());
    assert!(!v.wants_text());
    assert!(clk!(v, v.rename_rect().center()).is_empty());
    v.select_groove("Mine");
    assert_eq!(v.name_text(), "Mine");
    clk!(v, v.name_rect().center());
    assert!(v.wants_text());
    // A click elsewhere gives the keys back.
    clk!(v, v.apply_rect().center());
    assert!(!v.wants_text());
}

#[test]
fn typing_a_name_and_pressing_enter_or_rename_asks_for_the_rename() {
    let mut v = view();
    v.select_groove("Mine");
    clk!(v, v.name_rect().center());
    // Nothing typed yet: the name is unchanged, so there is nothing to ask for.
    assert!(press(&mut v, atomik_ui::Key::Enter).is_empty());
    assert!(clk!(v, v.rename_rect().center()).is_empty());
    clk!(v, v.name_rect().center());
    type_text(&mut v, " Two");
    assert_eq!(v.name_text(), "Mine Two");
    let want = QuantizeAction::Rename {
        from: "Mine".into(),
        to: "Mine Two".into(),
    };
    assert_eq!(
        press(&mut v, atomik_ui::Key::Enter),
        std::slice::from_ref(&want)
    );
    assert_eq!(clk!(v, v.rename_rect().center()), [want]);
    // A blank name asks for nothing (the button took the keys away: click the field again).
    clk!(v, v.name_rect().center());
    for _ in 0..8 {
        press(&mut v, atomik_ui::Key::Backspace);
    }
    assert_eq!(v.name_text(), "");
    assert!(press(&mut v, atomik_ui::Key::Enter).is_empty());
    // The name is limited like a groove name.
    type_text(&mut v, &"x".repeat(60));
    assert_eq!(v.name_text().chars().count(), 32);
}

#[test]
fn the_name_follows_the_chosen_groove_and_keeps_typing_while_the_list_refreshes() {
    let mut v = view();
    v.select_groove("Mine");
    clk!(v, v.name_rect().center());
    type_text(&mut v, "!");
    // The app refreshes the list every frame: unchanged choice, unchanged typing.
    v.set_grooves(vec![
        groove("Straight", true),
        groove("Swing 60%", true),
        groove("Mine", false),
    ]);
    assert_eq!(v.name_text(), "Mine!");
    // After a rename the app offers the new name and chooses it.
    v.set_grooves(vec![groove("Straight", true), groove("Fresh", false)]);
    assert_eq!(v.name_text(), "", "the old choice is gone");
    assert!(!v.wants_text());
    v.select_groove("Fresh");
    assert_eq!(v.name_text(), "Fresh");
    // Stepping the groove row follows too.
    v.step(QuantizeRow::Groove, -1);
    assert_eq!(v.name_text(), "");
}

#[test]
fn the_live_buttons_need_a_target_and_the_set_one_a_chosen_groove() {
    let mut v = view();
    assert!(
        clk!(v, v.live_rect().center()).is_empty(),
        "no groove chosen"
    );
    assert_eq!(
        clk!(v, v.clear_live_rect().center()),
        [QuantizeAction::ClearLive]
    );
    v.select_groove("Swing 60%");
    assert_eq!(clk!(v, v.live_rect().center()), [QuantizeAction::SetLive]);
    v.set_target(String::new(), false, false);
    assert!(clk!(v, v.live_rect().center()).is_empty());
    assert!(clk!(v, v.clear_live_rect().center()).is_empty());
    let t = texts(&v);
    for want in ["LIVE ON CLIPS", "CLEAR LIVE", "RENAME", "Groove name"] {
        assert!(has(&t, want), "{want}");
    }
}

#[test]
fn the_panel_still_fits_a_small_window_with_the_new_rows() {
    let mut v = view();
    v.set_bounds(Rect::new(0.0, 0.0, 500.0, 760.0));
    let p = v.panel();
    assert!(p.y1 <= 760.0, "{p:?}");
    for r in [
        v.name_rect(),
        v.rename_rect(),
        v.live_rect(),
        v.clear_live_rect(),
        v.apply_rect(),
        v.extract_rect(),
        v.midi_rect(),
        v.audio_rect(),
    ] {
        assert!(r.x1 <= p.x1 && r.y1 <= p.y1, "{r:?} inside {p:?}");
    }
    assert!(v.live_rect().x0 >= v.apply_rect().x1);
    assert!(v.clear_live_rect().x0 >= v.live_rect().x1);
}

#[test]
fn grid_per_note_and_move_controllers_are_switches_that_reach_the_models_parameters() {
    let mut v = view();
    // The defaults: one grid for all notes, controllers follow.
    assert_eq!(v.value_text(QuantizeRow::GridByLength), "OFF");
    assert_eq!(v.value_text(QuantizeRow::Controllers), "ON");
    let p = v.params();
    assert!(!p.grid_by_length && p.controllers);
    // A click on the value flips each, and neither is a drag.
    let per_note = v.value_rect(QuantizeRow::GridByLength).center();
    clk!(v, per_note);
    let controllers = v.value_rect(QuantizeRow::Controllers).center();
    clk!(v, controllers);
    assert_eq!(v.value_text(QuantizeRow::GridByLength), "ON");
    assert_eq!(v.value_text(QuantizeRow::Controllers), "OFF");
    let p = v.params();
    assert!(p.grid_by_length && !p.controllers);
    p.validate().unwrap();
    v.handle(&down(per_note));
    assert!(!v.is_dragging());
    v.handle(&up(per_note));
    // The buttons step them too.
    let minus = v.minus_rect(QuantizeRow::Controllers).center();
    clk!(v, minus);
    assert!(v.params().controllers);
    // Every row has its own place: no two rows overlap.
    let rows = [
        QuantizeRow::Grid,
        QuantizeRow::GridByLength,
        QuantizeRow::Strength,
        QuantizeRow::Legato,
        QuantizeRow::Controllers,
    ];
    for pair in rows.windows(2) {
        assert!(v.row_rect(pair[0]).y1 <= v.row_rect(pair[1]).y0 + 1e-9);
    }
}

#[test]
fn a_groove_sets_the_grid_so_the_per_note_grid_is_dimmed_with_it() {
    let mut v = view();
    assert!(v.row_enabled(QuantizeRow::GridByLength));
    v.select_groove("Swing 60%");
    assert!(!v.row_enabled(QuantizeRow::GridByLength));
    // A dimmed row does not step.
    v.step(QuantizeRow::GridByLength, 1);
    assert_eq!(v.value_text(QuantizeRow::GridByLength), "OFF");
    // The controllers row has nothing to do with the grid.
    assert!(v.row_enabled(QuantizeRow::Controllers));
}

#[test]
fn the_midi_file_button_always_asks_for_a_file() {
    let mut v = view();
    assert_eq!(clk!(v, v.midi_rect().center()), [QuantizeAction::FromMidi]);
    // It does not need a target, unlike EXTRACT beside it.
    v.set_target(String::new(), false, false);
    assert_eq!(clk!(v, v.midi_rect().center()), [QuantizeAction::FromMidi]);
    assert!(clk!(v, v.extract_rect().center()).is_empty());
    assert!(v.midi_rect().x0 >= v.extract_rect().x1);
    assert!(v.help_at(v.midi_rect().center()).is_some());
}

#[test]
fn the_length_grid_steps_from_off_through_the_grids_and_reaches_the_models_parameters() {
    let mut v = view();
    assert_eq!(v.value_text(QuantizeRow::LengthGrid), "Off");
    assert_eq!(v.params().length_grid, 0, "off by default");
    assert!(
        !v.row_enabled(QuantizeRow::LengthStrength),
        "no grid, no strength"
    );
    let plus = v.plus_rect(QuantizeRow::LengthGrid).center();
    clk!(v, plus);
    assert_eq!(v.value_text(QuantizeRow::LengthGrid), GRIDS[0].0);
    assert_eq!(v.params().length_grid, GRIDS[0].1);
    assert!(v.row_enabled(QuantizeRow::LengthStrength));
    // The strength steps by 5 and reaches the parameters as a fraction.
    let minus = v.minus_rect(QuantizeRow::LengthStrength).center();
    clk!(v, minus);
    assert_eq!(v.value_text(QuantizeRow::LengthStrength), "95 %");
    assert!((v.params().length_strength - 0.95).abs() < 1e-6);
    v.params().validate().unwrap();
    // Down to Off again; the wheel steps it too.
    let minus = v.minus_rect(QuantizeRow::LengthGrid).center();
    clk!(v, minus);
    assert_eq!(v.params().length_grid, 0);
    let at = v.value_rect(QuantizeRow::LengthGrid).center();
    wheel(&mut v, at, 1.0);
    assert_ne!(v.params().length_grid, 0);
    // The last grid is the end of the row (no wrapping).
    for _ in 0..20 {
        v.step(QuantizeRow::LengthGrid, 1);
    }
    assert_eq!(v.params().length_grid, GRIDS[GRIDS.len() - 1].1);
}

#[test]
fn move_param_lanes_is_a_switch_that_is_on_by_default() {
    let mut v = view();
    assert_eq!(v.value_text(QuantizeRow::ParamLanes), "ON");
    assert!(v.params().param_lanes);
    let at = v.value_rect(QuantizeRow::ParamLanes).center();
    clk!(v, at);
    assert_eq!(v.value_text(QuantizeRow::ParamLanes), "OFF");
    assert!(!v.params().param_lanes);
    assert!(v.params().controllers, "the controller switch is its own");
}

#[test]
fn the_audio_groove_button_needs_an_audio_clip_and_asks_the_app() {
    let mut v = view();
    assert!(clk!(v, v.audio_rect().center()).is_empty(), "no audio clip");
    v.set_can_audio(true);
    assert_eq!(
        clk!(v, v.audio_rect().center()),
        [QuantizeAction::FromAudio]
    );
    assert!(v.help_at(v.audio_rect().center()).is_some());
    assert!(v.audio_rect().y0 >= v.extract_rect().y1);
    // It shares the extract settings.
    assert!(has(&texts(&v), "GROOVE FROM AUDIO CLIP"));
}
