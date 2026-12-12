//! The Learn strip of a plugin window: the plugin's name, the LEARN AUTOMATION and LEARN MIDI
//! toggles (one lit at most), the status line and the `×`; a click asks the app to toggle or
//! disarm; each state's display list matches its golden, in English here and in French in
//! `french_goldens.rs`.

mod support;

use atomik_ui::kurbo::{Point, Rect};
use atomik_ui::{
    DisplayList, DockStripHit, PluginDockRequest, PluginDockUi, PluginLearnMode,
    PluginLearnRequest, PluginLearnState, PluginLearnStatus, PluginLearnStrip, Theme, UiAction,
};
use support::*;

const BOUNDS: Rect = Rect::new(0.0, 0.0, 720.0, atomik_ui::LEARN_STRIP_HEIGHT);

fn state(mode: Option<PluginLearnMode>, status: PluginLearnStatus) -> PluginLearnState {
    PluginLearnState {
        presets: None,
        bypassed: None,
        ab: None,
        device: key("lead"),
        plugin: "Test Synth".into(),
        mode,
        status,
    }
}

fn strip(s: PluginLearnState) -> PluginLearnStrip {
    let mut v = PluginLearnStrip::new(Theme::dark());
    v.set_bounds(BOUNDS);
    v.set_state(s);
    v
}

fn texts(v: &PluginLearnStrip) -> Vec<String> {
    let mut dl = DisplayList::new();
    v.paint(&mut dl);
    dl.texts().into_iter().map(str::to_string).collect()
}

fn click(v: &mut PluginLearnStrip, p: Point) -> Vec<UiAction> {
    let mut out = v.handle(&down(p));
    out.extend(v.handle(&up(p)));
    out
}

/// The four states the goldens show.
fn states() -> Vec<(&'static str, PluginLearnState)> {
    vec![
        ("idle", state(None, PluginLearnStatus::Waiting)),
        (
            "automation",
            state(
                Some(PluginLearnMode::Automation),
                PluginLearnStatus::LaneShown("Cutoff".into()),
            ),
        ),
        (
            "midi",
            state(
                Some(PluginLearnMode::Midi),
                PluginLearnStatus::MoveHardware("Cutoff".into()),
            ),
        ),
        (
            "mapped",
            state(
                Some(PluginLearnMode::Midi),
                PluginLearnStatus::Mapped {
                    param: "Cutoff".into(),
                    source: "CC 21 ch 1".into(),
                },
            ),
        ),
    ]
}

#[test]
fn the_strip_shows_the_plugin_the_two_toggles_the_status_and_the_close() {
    let t = texts(&strip(state(None, PluginLearnStatus::Waiting)));
    for want in ["Test Synth", "LEARN AUTOMATION", "LEARN MIDI", "\u{d7}"] {
        assert!(t.iter().any(|s| s == want), "missing {want:?} in {t:?}");
    }
    assert!(
        t.iter().any(|s| s.starts_with("Pick LEARN AUTOMATION")),
        "{t:?}"
    );
    let t = texts(&strip(state(
        Some(PluginLearnMode::Midi),
        PluginLearnStatus::Mapped {
            param: "Cutoff".into(),
            source: "CC 21 ch 1".into(),
        },
    )));
    assert!(t.iter().any(|s| s == "Cutoff \u{2190} CC 21 ch 1"), "{t:?}");
    let t = texts(&strip(state(
        Some(PluginLearnMode::Automation),
        PluginLearnStatus::NotAutomatable,
    )));
    assert!(t.iter().any(|s| s == "This control is not automatable"));
}

#[test]
fn the_toggles_and_the_close_ask_the_app() {
    let mut v = strip(state(None, PluginLearnStatus::Waiting));
    let auto = v.automation_rect().center();
    let midi = v.midi_rect().center();
    let close = v.close_rect().center();
    let ask = |request| UiAction::PluginLearn {
        device: key("lead"),
        request,
    };
    assert_eq!(
        click(&mut v, auto),
        vec![ask(PluginLearnRequest::Toggle(PluginLearnMode::Automation))]
    );
    assert_eq!(
        click(&mut v, midi),
        vec![ask(PluginLearnRequest::Toggle(PluginLearnMode::Midi))]
    );
    assert_eq!(click(&mut v, close), vec![ask(PluginLearnRequest::Off)]);
    // The plugin's name and the status line are not buttons.
    assert!(click(&mut v, Point::new(20.0, 14.0)).is_empty());
    assert!(click(&mut v, Point::new(500.0, 14.0)).is_empty());
    assert!(v.help_at(auto).is_some() && v.help_at(close).is_some());
}

#[test]
fn the_parts_never_overlap_and_fit_the_strip() {
    let v = strip(state(None, PluginLearnStatus::Waiting));
    let (a, m, c) = (v.automation_rect(), v.midi_rect(), v.close_rect());
    assert!(a.x1 <= m.x0 && m.x1 < c.x0);
    for r in [a, m, c] {
        assert!(r.y0 >= BOUNDS.y0 && r.y1 <= BOUNDS.y1, "{r:?}");
    }
}

#[test]
fn a_new_state_repaints_and_the_same_one_does_not() {
    let mut v = strip(state(None, PluginLearnStatus::Waiting));
    v.painted();
    v.set_state(state(None, PluginLearnStatus::Waiting));
    assert!(!v.needs_repaint());
    v.set_state(state(
        Some(PluginLearnMode::Automation),
        PluginLearnStatus::Waiting,
    ));
    assert!(v.needs_repaint());
}

#[test]
fn the_strip_in_each_state_matches_its_golden() {
    for (name, s) in states() {
        let v = strip(s);
        let mut dl = DisplayList::new();
        v.paint(&mut dl);
        starter::check_golden(&format!("plugin_learn_strip_{name}_1x.json"), &dl.to_json());
    }
}

fn docked(dock: PluginDockUi) -> PluginLearnStrip {
    let mut v = strip(state(None, PluginLearnStatus::Waiting));
    v.set_dock(dock);
    v
}

fn dock_actions(actions: &[UiAction]) -> Vec<PluginDockRequest> {
    actions
        .iter()
        .filter_map(|a| match a {
            UiAction::PluginDock { request, device } => {
                assert_eq!(device, &key("lead"));
                Some(*request)
            }
            _ => None,
        })
        .collect()
}

#[test]
fn an_editor_in_its_own_window_offers_dock_in_app_where_the_system_can_and_nothing_where_not() {
    let t = texts(&docked(PluginDockUi::CanDock));
    assert!(t.iter().any(|s| s == "DOCK IN APP"), "{t:?}");
    assert!(!t.iter().any(|s| s == "POP OUT" || s == "CLOSE"), "{t:?}");
    let mut v = docked(PluginDockUi::CanDock);
    let p = v.dock_rect().expect("the button").center();
    assert_eq!(dock_actions(&click(&mut v, p)), [PluginDockRequest::Dock]);
    let hidden = docked(PluginDockUi::Hidden);
    assert!(hidden.dock_rect().is_none() && hidden.shut_rect().is_none());
    assert!(!texts(&hidden).iter().any(|s| s == "DOCK IN APP"));
}

#[test]
fn a_frame_in_the_app_window_has_pop_out_close_and_a_grip_and_its_buttons_act() {
    let mut v = docked(PluginDockUi::Docked);
    let t = texts(&v);
    for want in ["POP OUT", "CLOSE", "Test Synth"] {
        assert!(t.iter().any(|s| s == want), "missing {want:?} in {t:?}");
    }
    let (pop, shut) = (v.dock_rect().unwrap(), v.shut_rect().unwrap());
    assert!(
        pop.x1 <= shut.x0 && shut.x1 <= v.close_rect().x0,
        "no overlap"
    );
    assert_eq!(
        dock_actions(&click(&mut v, pop.center())),
        [PluginDockRequest::PopOut]
    );
    assert_eq!(
        dock_actions(&click(&mut v, shut.center())),
        [PluginDockRequest::Close]
    );
    // The Learn toggles still work in the frame.
    let auto = v.automation_rect().center();
    assert!(
        click(&mut v, auto)
            .iter()
            .any(|a| matches!(a, UiAction::PluginLearn { .. }))
    );
    assert!(
        v.automation_rect().x0 >= v.grip_rect().unwrap().x1,
        "the grip leads"
    );
}

#[test]
fn the_title_bar_tells_buttons_the_grip_and_the_bar_apart() {
    let v = docked(PluginDockUi::Docked);
    assert_eq!(v.hit(v.dock_rect().unwrap().center()), DockStripHit::Button);
    assert_eq!(v.hit(v.automation_rect().center()), DockStripHit::Button);
    assert_eq!(v.hit(v.grip_rect().unwrap().center()), DockStripHit::Grip);
    assert_eq!(
        v.hit(Point::new(v.midi_rect().x1 + 4.0, 14.0)),
        DockStripHit::Bar
    );
    // An editor with a window of its own has no grip to drag.
    let own = docked(PluginDockUi::CanDock);
    assert!(own.grip_rect().is_none());
    assert_eq!(
        own.hit(own.grip_rect().unwrap_or_default().center()),
        DockStripHit::Bar
    );
}

#[test]
fn a_plugin_that_stopped_is_said_so_in_its_frame() {
    let v = docked(PluginDockUi::Stopped);
    let t = texts(&v);
    assert!(t.iter().any(|s| s == "The plugin stopped"), "{t:?}");
    assert!(t.iter().any(|s| s == "CLOSE"), "{t:?}");
    assert!(v.grip_rect().is_none(), "a stopped frame is not resized");
}

fn with_presets(name: Option<&str>) -> PluginLearnState {
    PluginLearnState {
        presets: Some(atomik_ui::PluginPresetsUi {
            name: name.map(str::to_string),
        }),
        ..state(None, PluginLearnStatus::Waiting)
    }
}

#[test]
fn a_plugin_without_presets_has_no_preset_buttons() {
    let v = strip(state(None, PluginLearnStatus::Waiting));
    assert!(v.preset_rects().is_none());
    assert!(v.help_at(Point::new(660.0, 14.0)).is_none());
}

#[test]
fn the_preset_arrows_step_and_the_name_opens_the_list() {
    let mut v = strip(with_presets(Some("Warm Pad")));
    let p = v.preset_rects().expect("the buttons show");
    let name = p.name.expect("there is room for the name");
    assert!(p.prev.x1 <= name.x0 && name.x1 <= p.next.x0);
    assert!(
        p.next.x1 <= v.close_rect().x0,
        "the group stays left of the ×"
    );
    assert_eq!(
        click(&mut v, p.prev.center()),
        vec![UiAction::StepPluginPreset {
            device: key("lead"),
            delta: -1
        }]
    );
    assert_eq!(
        click(&mut v, p.next.center()),
        vec![UiAction::StepPluginPreset {
            device: key("lead"),
            delta: 1
        }]
    );
    assert_eq!(
        click(&mut v, name.center()),
        vec![UiAction::OpenPluginPresets {
            device: key("lead")
        }]
    );
    // The name is on the strip, and the status text keeps its room.
    assert!(texts(&v).iter().any(|t| t == "Warm Pad"));
    let status_room = p.prev.x0 - v.midi_rect().x1;
    assert!(status_room >= atomik_ui::plugin_learn::MIN_STATUS_W);
    // No preset loaded yet: the name button says so.
    let v = strip(with_presets(None));
    assert!(texts(&v).iter().any(|t| t == "Presets"));
}

#[test]
fn the_buttons_have_tooltips_and_help_ids() {
    let v = strip(with_presets(Some("Warm Pad")));
    let p = v.preset_rects().unwrap();
    for (rect, id) in [
        (p.prev, "modal.plugin_learn.preset_prev"),
        (p.next, "modal.plugin_learn.preset_next"),
        (p.name.unwrap(), "modal.plugin_learn.preset_name"),
    ] {
        let help = v.help_at(rect.center()).expect("a tooltip");
        assert_eq!(help.id.as_deref(), Some(id));
        assert_eq!(help.rect, rect);
    }
}

#[test]
fn a_narrow_strip_drops_the_name_before_the_arrows_and_the_arrows_last() {
    let mut v = strip(with_presets(Some("Warm Pad")));
    let wide = v.preset_rects().unwrap();
    assert!(wide.name.is_some());
    // With DOCK IN APP beside the ×, the name goes and the arrows stay.
    v.set_dock(PluginDockUi::CanDock);
    let p = v.preset_rects().expect("the arrows still fit");
    assert!(p.name.is_none());
    assert!(p.prev.x1 < p.next.x0);
    assert_eq!(click(&mut v, p.next.center()).len(), 1);
    assert!(!texts(&v).iter().any(|t| t == "Warm Pad"));
    // In the app window (POP OUT and CLOSE) not even the arrows fit; the buttons do not overlap.
    v.set_dock(PluginDockUi::Docked);
    assert!(v.preset_rects().is_none());
    // A strip of any width never lets the group overlap the status text's minimum room.
    for width in [300.0, 480.0, 560.0, 640.0, 900.0] {
        let mut v = strip(with_presets(Some("A long preset name for a narrow strip")));
        v.set_bounds(Rect::new(0.0, 0.0, width, atomik_ui::LEARN_STRIP_HEIGHT));
        if let Some(p) = v.preset_rects() {
            assert!(p.prev.x0 - v.midi_rect().x1 >= atomik_ui::plugin_learn::MIN_STATUS_W);
            assert!(p.next.x1 <= v.close_rect().x0);
        }
    }
}

fn with_bypass(bypassed: bool) -> PluginLearnState {
    PluginLearnState {
        bypassed: Some(bypassed),
        ab: None,
        ..with_presets(Some("Warm Pad"))
    }
}

#[test]
fn a_plugin_without_a_bypass_has_no_bypass_button() {
    let v = strip(state(None, PluginLearnStatus::Waiting));
    assert!(v.bypass_rect().is_none());
    assert!(!texts(&v).iter().any(|t| t == "BYPASS"));
}

#[test]
fn the_bypass_button_switches_the_plugins_bypass_param_and_says_so() {
    use atomik_model::Command;
    let ask = |value| {
        UiAction::Command(Command::SetParam {
            key: key("lead"),
            param: "bypass".into(),
            value,
            merge: None,
        })
    };
    let mut v = strip(with_bypass(false));
    let r = v.bypass_rect().expect("the button shows");
    assert!(v.midi_rect().x1 <= r.x0, "it follows the Learn buttons");
    assert!(texts(&v).iter().any(|t| t == "BYPASS"));
    assert_eq!(click(&mut v, r.center()), vec![ask(1.0)]);
    assert_eq!(v.hit(r.center()), DockStripHit::Button);
    let help = v.help_at(r.center()).expect("a tooltip");
    assert_eq!(help.id.as_deref(), Some("modal.plugin_learn.bypass"));
    // Bypassed: the button is lit and the next click switches the plugin back in.
    let mut v = strip(with_bypass(true));
    assert_eq!(click(&mut v, r.center()), vec![ask(0.0)]);
    assert!(
        v.help_at(r.center()).unwrap().text.starts_with("Bypassed"),
        "the tooltip tells the state"
    );
}

#[test]
fn the_status_text_and_the_preset_group_make_room_for_the_bypass_button() {
    let v = strip(with_bypass(false));
    let (b, p) = (v.bypass_rect().unwrap(), v.preset_rects().unwrap());
    assert!(p.prev.x0 - b.x1 >= atomik_ui::plugin_learn::MIN_STATUS_W);
}

#[test]
fn a_narrow_strip_drops_the_preset_name_then_the_arrows_then_bypass_never_overlapping() {
    let mut shown = Vec::new();
    for width in [
        900.0, 700.0, 640.0, 600.0, 560.0, 520.0, 480.0, 440.0, 400.0, 300.0,
    ] {
        let mut v = strip(with_bypass(false));
        v.set_bounds(Rect::new(0.0, 0.0, width, atomik_ui::LEARN_STRIP_HEIGHT));
        let p = v.preset_rects();
        let b = v.bypass_rect();
        shown.push((
            p.is_some_and(|p| p.name.is_some()),
            p.is_some(),
            b.is_some(),
        ));
        // The name goes before the arrows, the arrows before the bypass button.
        if p.is_some_and(|p| p.name.is_some()) {
            assert!(b.is_some());
        }
        if p.is_some() {
            assert!(b.is_some(), "{width}: the arrows keep the bypass");
        }
        if width < 440.0 {
            continue; // the Learn buttons alone no longer fit
        }
        let mut parts = vec![v.automation_rect(), v.midi_rect(), v.close_rect()];
        parts.extend(b);
        if let Some(p) = p {
            parts.extend([p.prev, p.next]);
            parts.extend(p.name);
        }
        for (i, a) in parts.iter().enumerate() {
            for o in &parts[i + 1..] {
                assert!(
                    a.x1 <= o.x0 + 1e-9 || o.x1 <= a.x0 + 1e-9,
                    "{width}: {a:?} {o:?}"
                );
            }
        }
    }
    assert_eq!(shown[0], (true, true, true), "a wide strip has everything");
    assert!(
        shown.contains(&(false, true, true)),
        "a width with arrows and no name: {shown:?}"
    );
    assert!(
        shown.contains(&(false, false, true)),
        "a width with the bypass button alone: {shown:?}"
    );
    assert!(
        shown.contains(&(false, false, false)),
        "a width with neither: {shown:?}"
    );
}

#[test]
fn the_preset_anchor_is_the_name_or_the_arrows_and_none_without_presets() {
    let mut v = strip(with_bypass(false));
    v.set_bounds(Rect::new(0.0, 0.0, 900.0, atomik_ui::LEARN_STRIP_HEIGHT));
    assert_eq!(v.preset_anchor(), v.preset_rects().unwrap().name);
    let mut v = strip(with_bypass(false));
    v.set_bounds(Rect::new(0.0, 0.0, 840.0, atomik_ui::LEARN_STRIP_HEIGHT));
    v.set_dock(PluginDockUi::CanDock);
    let p = v.preset_rects().unwrap();
    assert!(p.name.is_none(), "no room for the name beside DOCK IN APP");
    assert_eq!(v.preset_anchor(), Some(p.prev.union(p.next)));
    assert!(
        strip(state(None, PluginLearnStatus::Waiting))
            .preset_anchor()
            .is_none()
    );
}

#[test]
fn the_strip_with_bypass_matches_its_golden() {
    for (name, bypassed) in [("bypass_off", false), ("bypass_on", true)] {
        let mut v = strip(with_bypass(bypassed));
        v.set_bounds(Rect::new(0.0, 0.0, 900.0, atomik_ui::LEARN_STRIP_HEIGHT));
        let mut dl = DisplayList::new();
        v.paint(&mut dl);
        starter::check_golden(&format!("plugin_learn_strip_{name}_1x.json"), &dl.to_json());
    }
}

fn with_ab(side: atomik_ui::AbSide) -> PluginLearnState {
    PluginLearnState {
        ab: Some(side),
        ..with_presets_and_bypass()
    }
}

fn with_presets_and_bypass() -> PluginLearnState {
    PluginLearnState {
        bypassed: Some(false),
        ..with_presets(Some("Warm Pad"))
    }
}

#[test]
fn the_ab_toggle_sits_left_of_the_presets_and_a_click_asks_for_a_switch() {
    let mut v = strip(with_ab(atomik_ui::AbSide::A));
    let r = v.ab_rect().expect("room for the toggle");
    let p = v.preset_rects().unwrap();
    assert!(r.x1 <= p.prev.x0, "left of the preset arrows");
    assert!(r.x0 - v.bypass_rect().unwrap().x1 >= atomik_ui::plugin_learn::MIN_STATUS_W);
    assert_eq!(v.hit(r.center()), DockStripHit::Button);
    assert_eq!(
        click(&mut v, r.center()),
        vec![UiAction::DeviceAb {
            device: key("lead"),
            request: atomik_ui::AbRequest::Toggle,
        }]
    );
    // Both letters are drawn; the tooltip names the live slot and has a help id.
    let t = texts(&v);
    assert!(
        t.iter().any(|s| s == "A") && t.iter().any(|s| s == "B"),
        "{t:?}"
    );
    let help = v.help_at(r.center()).expect("a tooltip");
    assert_eq!(help.id.as_deref(), Some("modal.plugin_learn.ab"));
    assert!(help.text.starts_with("Settings A are live"));
    let v = strip(with_ab(atomik_ui::AbSide::B));
    assert!(
        v.help_at(r.center())
            .unwrap()
            .text
            .starts_with("Settings B are live")
    );
}

#[test]
fn a_plugin_that_cannot_be_compared_has_no_toggle() {
    let v = strip(with_presets_and_bypass());
    assert!(v.ab_rect().is_none());
}

#[test]
fn without_presets_the_toggle_takes_the_right_end_of_the_room() {
    let v = strip(PluginLearnState {
        ab: Some(atomik_ui::AbSide::A),
        ..state(None, PluginLearnStatus::Waiting)
    });
    let r = v.ab_rect().expect("room");
    assert!(r.x1 <= v.close_rect().x0);
    assert!(r.x0 - v.midi_rect().x1 >= atomik_ui::plugin_learn::MIN_STATUS_W);
}

#[test]
fn a_narrow_strip_drops_the_preset_name_then_the_toggle_then_the_arrows_never_overlapping() {
    let mut shown = Vec::new();
    for width in [
        900.0, 800.0, 760.0, 720.0, 700.0, 680.0, 660.0, 640.0, 620.0, 600.0, 580.0, 560.0, 540.0,
        520.0, 500.0, 480.0, 460.0, 440.0,
    ] {
        let mut v = strip(with_ab(atomik_ui::AbSide::A));
        v.set_bounds(Rect::new(0.0, 0.0, width, atomik_ui::LEARN_STRIP_HEIGHT));
        let p = v.preset_rects();
        let ab = v.ab_rect();
        let name = p.is_some_and(|p| p.name.is_some());
        shown.push((name, ab.is_some(), p.is_some(), v.bypass_rect().is_some()));
        // The name goes first, then the toggle, then the arrows, then BYPASS.
        if name {
            assert!(ab.is_some(), "{width}: the name keeps the toggle");
        }
        if ab.is_some() {
            assert!(p.is_some(), "{width}: the toggle keeps the arrows");
        }
        if p.is_some() {
            assert!(v.bypass_rect().is_some(), "{width}: the arrows keep BYPASS");
        }
        let mut parts = vec![v.automation_rect(), v.midi_rect(), v.close_rect()];
        parts.extend(v.bypass_rect());
        parts.extend(ab);
        if let Some(p) = p {
            parts.extend([p.prev, p.next]);
            parts.extend(p.name);
        }
        for (i, a) in parts.iter().enumerate() {
            for o in &parts[i + 1..] {
                assert!(
                    a.x1 <= o.x0 + 1e-9 || o.x1 <= a.x0 + 1e-9,
                    "{width}: {a:?} {o:?}"
                );
            }
        }
        // The status text keeps its room beside everything on its right.
        let status_left = v.bypass_rect().unwrap_or(v.midi_rect()).x1;
        let right = parts
            .iter()
            .filter(|r| r.x0 > status_left)
            .map(|r| r.x0)
            .fold(f64::MAX, f64::min);
        if right < v.close_rect().x0 {
            assert!(right - status_left >= atomik_ui::plugin_learn::MIN_STATUS_W);
        }
    }
    assert_eq!(
        shown[0],
        (true, true, true, true),
        "a wide strip has everything"
    );
    assert!(
        shown.contains(&(false, true, true, true)),
        "a width with the toggle and no name: {shown:?}"
    );
    assert!(
        shown.contains(&(false, false, true, true)),
        "a width with the arrows and no toggle: {shown:?}"
    );
}
