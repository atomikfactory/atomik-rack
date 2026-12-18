//! RackView behaviour through its public contract.

mod support;

use atomik_device_sdk::{RACK_UNIT, RACK_WIDTH};
use atomik_model::{Command, RackDoc};
use atomik_ui::kurbo::{Point, Vec2};
use atomik_ui::widget::{KNOB_PIXELS_PER_RANGE, current_value};
use atomik_ui::{
    CableVisibility, DisplayList, Flip, Key, Modifiers, PointerButton, RackView, SocketHighlight,
    UiAction, UiEvent,
};
use support::*;

fn param(doc: &RackDoc, reg: &atomik_device_sdk::Registry, dev: usize, key: &str) -> f32 {
    let d = &doc.devices[dev];
    let desc = reg.get(&d.type_id).unwrap().descriptor;
    current_value(d, desc.param_by_key(key).unwrap())
}

fn set_param(actions: &[UiAction]) -> Vec<(String, f32, Option<u64>)> {
    commands(actions)
        .into_iter()
        .filter_map(|c| match c {
            Command::SetParam {
                param,
                value,
                merge,
                ..
            } => Some((param, value, merge)),
            _ => None,
        })
        .collect()
}

fn key_event(key: Key, modifiers: Modifiers) -> UiEvent {
    UiEvent::Key {
        key,
        modifiers,
        pressed: true,
    }
}

fn back_view() -> (RackDoc, atomik_device_sdk::Registry, RackView) {
    let (doc, reg) = (reference_doc(), registry());
    let mut v = view(&doc, &reg);
    v.set_flip(Flip::Back);
    (doc, reg, v)
}

// ---------------------------------------------------------------- layout, scroll, zoom

#[test]
fn devices_stack_in_rack_order_below_the_interface() {
    let (doc, reg) = (reference_doc(), registry());
    let v = view(&doc, &reg);
    let iface = v.device_rect(&key("interface")).unwrap();
    assert!((iface.height() - f64::from(RACK_UNIT)).abs() < 1e-9);
    let mut y = iface.y1;
    for d in &doc.devices {
        let r = v.device_rect(&d.key).unwrap();
        assert!((r.y0 - y).abs() < 1e-9, "{} starts at {}", d.key.0, r.y0);
        assert!((r.width() - f64::from(RACK_WIDTH)).abs() < 1e-9);
        let units = r.height() / f64::from(RACK_UNIT);
        assert!((units - units.round()).abs() < 1e-9 && units >= 1.0);
        y = r.y1;
    }
    assert!((v.content_height() - y).abs() < 1e-9);
}

#[test]
fn folded_devices_are_half_a_unit() {
    let (mut doc, reg) = (reference_doc(), registry());
    doc.devices[0].folded = true;
    let v = view(&doc, &reg);
    let r = v.device_rect(&key("synth")).unwrap();
    assert!((r.height() - f64::from(RACK_UNIT) / 2.0).abs() < 1e-9);
    assert!(v.control_center(&key("synth"), "filter.cutoff").is_none());
}

#[test]
fn zoom_is_clamped_and_wheel_zoom_keeps_the_anchor_fixed() {
    let (doc, reg) = (reference_doc(), registry());
    let mut v = view(&doc, &reg);
    v.set_zoom(5.0);
    assert!((v.zoom() - 2.0).abs() < 1e-9);
    v.set_zoom(0.1);
    assert!((v.zoom() - 0.5).abs() < 1e-9);
    v.set_zoom(1.0);
    // Shorter than the content, so the scroll range allows keeping the anchor in place.
    let _ = v.handle(&UiEvent::Resize((1000.0, 300.0).into()), &doc, &reg);
    v.set_scroll(100.0);
    let anchor = Point::new(500.0, 150.0);
    let before = v.view_to_rack(anchor);
    let _ = v.handle(
        &UiEvent::Wheel {
            delta: Vec2::new(0.0, 2.0),
            pos: anchor,
            modifiers: Modifiers::CTRL,
        },
        &doc,
        &reg,
    );
    assert!(v.zoom() > 1.0);
    let after = v.view_to_rack(anchor);
    assert!((before - after).hypot() < 0.5, "{before:?} vs {after:?}");
}

#[test]
fn scroll_is_clamped_to_content() {
    let (doc, reg) = (reference_doc(), registry());
    let mut v = view(&doc, &reg);
    let _ = v.handle(&UiEvent::Resize((1000.0, 200.0).into()), &doc, &reg);
    v.set_scroll(-50.0);
    assert!(v.scroll().abs() < 1e-9);
    v.set_scroll(1e9);
    let max = v.scroll();
    assert!(max > 0.0 && max < v.content_height() * v.zoom() + 100.0);
    let _ = v.handle(
        &UiEvent::Wheel {
            delta: Vec2::new(0.0, 1.0),
            pos: Point::new(10.0, 10.0),
            modifiers: Modifiers::NONE,
        },
        &doc,
        &reg,
    );
    assert!(v.scroll() < max);
}

#[test]
fn hidpi_scale_is_applied_by_paint() {
    let (doc, reg) = (reference_doc(), registry());
    let mut v = view(&doc, &reg);
    let _ = v.handle(&UiEvent::ScaleChanged(2.0), &doc, &reg);
    let mut dl = DisplayList::new();
    v.paint(&mut dl, &doc, &reg);
    let first_transform = dl.ops().iter().find_map(|op| match op {
        atomik_ui::Op::PushTransform(t) => Some(*t),
        _ => None,
    });
    assert_eq!(first_transform.unwrap().as_coeffs()[0], 2.0);
    assert_eq!(v.physical_size(), (2000, 2400));
}

// ---------------------------------------------------------------- knobs and widgets

#[test]
fn knob_drag_emits_merged_set_params_and_end_merge() {
    let (doc, reg) = (reference_doc(), registry());
    let mut v = view(&doc, &reg);
    let c = v.control_center(&key("delay"), "mix").unwrap();
    let start = param(&doc, &reg, 1, "mix");
    // The press only says which param is touched.
    assert!(
        v.handle(&down(c), &doc, &reg)
            .iter()
            .all(|a| matches!(a, UiAction::ParamTouched { .. }))
    );
    let a = v.handle(
        &mv(c - Vec2::new(0.0, KNOB_PIXELS_PER_RANGE / 4.0)),
        &doc,
        &reg,
    );
    let s = set_param(&a);
    assert_eq!(s.len(), 1);
    assert_eq!(s[0].0, "mix");
    assert!((s[0].1 - (start + 0.25)).abs() < 1e-4);
    let merge = s[0].2.expect("drags merge");
    let b = v.handle(
        &mv(c - Vec2::new(0.0, KNOB_PIXELS_PER_RANGE / 2.0)),
        &doc,
        &reg,
    );
    assert_eq!(set_param(&b)[0].2, Some(merge));
    let u = v.handle(&up(c), &doc, &reg);
    assert!(u.contains(&UiAction::EndMerge));
    // A second drag gets a fresh merge id.
    let _ = v.handle(&down(c), &doc, &reg);
    let a2 = v.handle(&mv(c - Vec2::new(0.0, 10.0)), &doc, &reg);
    assert_ne!(set_param(&a2)[0].2, Some(merge));
}

#[test]
fn shift_drag_is_ten_times_finer() {
    let (doc, reg) = (reference_doc(), registry());
    let mut v = view(&doc, &reg);
    let c = v.control_center(&key("delay"), "mix").unwrap();
    let start = param(&doc, &reg, 1, "mix");
    let _ = v.handle(&down(c), &doc, &reg);
    let a = v.handle(
        &mv_with(
            c - Vec2::new(0.0, KNOB_PIXELS_PER_RANGE / 2.0),
            Modifiers::SHIFT,
        ),
        &doc,
        &reg,
    );
    assert!((set_param(&a)[0].1 - (start + 0.05)).abs() < 1e-4);
}

#[test]
fn knob_values_are_clamped_by_the_descriptor() {
    let (doc, reg) = (reference_doc(), registry());
    let mut v = view(&doc, &reg);
    let c = v.control_center(&key("delay"), "feedback").unwrap();
    let _ = v.handle(&down(c), &doc, &reg);
    let a = v.handle(&mv(c - Vec2::new(0.0, 5000.0)), &doc, &reg);
    assert!((set_param(&a)[0].1 - 0.95).abs() < 1e-6);
    let b = v.handle(&mv(c + Vec2::new(0.0, 5000.0)), &doc, &reg);
    assert!(set_param(&b)[0].1.abs() < 1e-6);
}

#[test]
fn zoom_does_not_change_drag_sensitivity() {
    let (doc, reg) = (reference_doc(), registry());
    let mut v = view(&doc, &reg);
    let _ = v.handle(&UiEvent::Resize((2000.0, 2400.0).into()), &doc, &reg);
    v.set_zoom(2.0);
    v.set_scroll(0.0);
    let c = v.control_center(&key("synth"), "lfo.rate").unwrap();
    let d = &reg.get("atomik.poly-synth").unwrap().descriptor;
    let p = d.param_by_key("lfo.rate").unwrap();
    let start = p.to_normalized(param(&doc, &reg, 0, "lfo.rate"));
    let _ = v.handle(&down(c), &doc, &reg);
    let a = v.handle(&mv(c - Vec2::new(0.0, 20.0)), &doc, &reg);
    let got = p.to_normalized(set_param(&a)[0].1);
    assert!((got - (start + 0.1)).abs() < 1e-3, "{got} vs {start}");
}

#[test]
fn double_click_resets_to_default() {
    let (doc, reg) = (reference_doc(), registry());
    let mut v = view(&doc, &reg);
    let c = v.control_center(&key("delay"), "feedback").unwrap();
    let a = v.handle(&down_with(c, PointerButton::Primary, 2), &doc, &reg);
    assert_eq!(set_param(&a), vec![("feedback".to_string(), 0.4, None)]);
}

#[test]
fn wheel_steps_a_knob() {
    let (doc, reg) = (reference_doc(), registry());
    let mut v = view(&doc, &reg);
    let c = v.control_center(&key("delay"), "mix").unwrap();
    let a = v.handle(
        &UiEvent::Wheel {
            delta: Vec2::new(0.0, 1.0),
            pos: c,
            modifiers: Modifiers::ALT,
        },
        &doc,
        &reg,
    );
    let s = set_param(&a);
    assert!((s[0].1 - 0.32).abs() < 1e-4, "{s:?}");
}

#[test]
fn a_plain_wheel_over_a_knob_scrolls_and_alt_or_shift_steps_it() {
    let (doc, reg) = (reference_doc(), registry());
    let mut v = view(&doc, &reg);
    let c = v.control_center(&key("delay"), "mix").unwrap();
    let wheel = |m: Modifiers| UiEvent::Wheel {
        delta: Vec2::new(0.0, 1.0),
        pos: c,
        modifiers: m,
    };
    let plain = v.handle(&wheel(Modifiers::NONE), &doc, &reg);
    assert!(
        set_param(&plain).is_empty(),
        "a plain wheel does not turn the knob: {plain:?}"
    );
    let alt = v.handle(&wheel(Modifiers::ALT), &doc, &reg);
    let s = set_param(&alt);
    assert!((s[0].1 - 0.32).abs() < 1e-4, "{s:?}");
    let fine = v.handle(&wheel(Modifiers::SHIFT), &doc, &reg);
    let f = set_param(&fine);
    assert_eq!(f.len(), 1, "{f:?}");
    assert!(
        f[0].1 > 0.30 && f[0].1 < 0.32,
        "a fine step is smaller: {f:?}"
    );
}

#[test]
fn toggle_and_choice_clicks() {
    let (doc, reg) = (reference_doc(), registry());
    let mut v = view(&doc, &reg);
    let t = v.control_center(&key("delay"), "ping_pong").unwrap();
    let a = v.handle(&down(t), &doc, &reg);
    assert_eq!(set_param(&a), vec![("ping_pong".to_string(), 0.0, None)]);
    let _ = v.handle(&up(t), &doc, &reg);
    let ch = v.control_center(&key("synth"), "osc2.wave").unwrap();
    let a = v.handle(&down(ch), &doc, &reg);
    assert_eq!(set_param(&a), vec![("osc2.wave".to_string(), 2.0, None)]);
    let _ = v.handle(&up(ch), &doc, &reg);
    let b = v.handle(&down_with(ch, PointerButton::Secondary, 1), &doc, &reg);
    assert_eq!(set_param(&b), vec![("osc2.wave".to_string(), 0.0, None)]);
}

#[test]
fn faders_drag_vertically() {
    let (doc, reg) = (reference_doc(), registry());
    let mut v = view(&doc, &reg);
    let c = v.control_center(&key("mixer"), "ch1.level").unwrap();
    let _ = v.handle(&down(c), &doc, &reg);
    let a = v.handle(&mv(c - Vec2::new(0.0, 10.0)), &doc, &reg);
    let s = set_param(&a);
    assert_eq!(s[0].0, "ch1.level");
    assert!(s[0].1 > -6.0);
}

#[test]
fn tooltip_shows_value_while_dragging() {
    let (doc, reg) = (reference_doc(), registry());
    let mut v = view(&doc, &reg);
    let c = v.control_center(&key("delay"), "mix").unwrap();
    let _ = v.handle(&down(c), &doc, &reg);
    let _ = v.handle(&mv(c - Vec2::new(0.0, 20.0)), &doc, &reg);
    assert_eq!(v.tooltip().as_deref(), Some("Mix  40 %"));
    let _ = v.handle(&up(c), &doc, &reg);
    assert_eq!(v.tooltip(), None);
}

// ---------------------------------------------------------------- cables

#[test]
fn sockets_are_only_interactive_on_the_back() {
    let (doc, reg) = (reference_doc(), registry());
    let mut v = view(&doc, &reg);
    assert!(v.socket_center(&sref("synth", "out_l")).is_none());
    v.set_flip(Flip::Back);
    assert!(v.socket_center(&sref("synth", "out_l")).is_some());
    assert!(v.control_center(&key("synth"), "filter.cutoff").is_none());
    assert!(v.socket_center(&sref("interface", "out_2")).is_some());
}

#[test]
fn dragging_a_cable_highlights_compatible_sockets_and_connects_on_drop() {
    let (doc, reg, mut v) = back_view();
    let from = v.socket_center(&sref("synth", "out_r")).unwrap();
    let to = v.socket_center(&sref("mixer", "ch2_in_l")).unwrap();
    assert!(v.handle(&down(from), &doc, &reg).is_empty());
    let _ = v.handle(&mv(to + Vec2::new(30.0, 0.0)), &doc, &reg);
    assert_eq!(
        v.socket_highlight(&sref("mixer", "ch2_in_l")),
        SocketHighlight::Compatible
    );
    // Wrong kind, wrong direction, same device.
    for s in [
        ("mixer", "ch2_level_cv_in"),
        ("delay", "out_l"),
        ("synth", "notes_in"),
    ] {
        assert_eq!(
            v.socket_highlight(&sref(s.0, s.1)),
            SocketHighlight::Incompatible,
            "{s:?}"
        );
    }
    assert_eq!(
        v.socket_highlight(&sref("synth", "out_r")),
        SocketHighlight::Source
    );
    let _ = v.handle(&mv(to), &doc, &reg);
    let a = v.handle(&up(to), &doc, &reg);
    assert_eq!(
        commands(&a),
        vec![Command::Connect(cable(
            ("synth", "out_r"),
            ("mixer", "ch2_in_l")
        ))]
    );
    assert_eq!(
        v.socket_highlight(&sref("mixer", "ch2_in_l")),
        SocketHighlight::Idle
    );
}

#[test]
fn input_to_output_drag_connects_in_the_right_direction() {
    let (doc, reg, mut v) = back_view();
    let from = v.socket_center(&sref("mixer", "ch3_in_l")).unwrap();
    let to = v.socket_center(&sref("synth", "out_r")).unwrap();
    let _ = v.handle(&down(from), &doc, &reg);
    let _ = v.handle(&mv(to), &doc, &reg);
    let a = v.handle(&up(to), &doc, &reg);
    assert_eq!(
        commands(&a),
        vec![Command::Connect(cable(
            ("synth", "out_r"),
            ("mixer", "ch3_in_l")
        ))]
    );
}

#[test]
fn dropping_on_an_incompatible_socket_or_nowhere_cancels() {
    let (doc, reg, mut v) = back_view();
    let from = v.socket_center(&sref("synth", "out_r")).unwrap();
    let bad = v.socket_center(&sref("mixer", "ch2_level_cv_in")).unwrap();
    let _ = v.handle(&down(from), &doc, &reg);
    let _ = v.handle(&mv(bad), &doc, &reg);
    assert!(commands(&v.handle(&up(bad), &doc, &reg)).is_empty());
    let _ = v.handle(&down(from), &doc, &reg);
    let nowhere = Point::new(5.0, 5.0);
    let _ = v.handle(&mv(nowhere), &doc, &reg);
    assert!(commands(&v.handle(&up(nowhere), &doc, &reg)).is_empty());
}

#[test]
fn escape_cancels_a_cable_drag() {
    let (doc, reg, mut v) = back_view();
    let from = v.socket_center(&sref("synth", "out_r")).unwrap();
    let to = v.socket_center(&sref("mixer", "ch2_in_l")).unwrap();
    let _ = v.handle(&down(from), &doc, &reg);
    let _ = v.handle(&mv(to), &doc, &reg);
    let _ = v.handle(&key_event(Key::Escape, Modifiers::NONE), &doc, &reg);
    assert_eq!(
        v.socket_highlight(&sref("mixer", "ch2_in_l")),
        SocketHighlight::Idle
    );
    assert!(commands(&v.handle(&up(to), &doc, &reg)).is_empty());
}

#[test]
fn dragging_from_a_connected_input_detaches_and_redrags() {
    let (doc, reg, mut v) = back_view();
    let input = v.socket_center(&sref("delay", "in_l")).unwrap();
    // Nothing is cut at the press: the cable goes only when it is released elsewhere.
    let a = v.handle(&down(input), &doc, &reg);
    assert!(commands(&a).is_empty());
    // The loose end now belongs to synth.out_l.
    assert_eq!(
        v.socket_highlight(&sref("synth", "out_l")),
        SocketHighlight::Source
    );
    let to = v.socket_center(&sref("mixer", "ch2_in_r")).unwrap();
    let _ = v.handle(&mv(to), &doc, &reg);
    let b = v.handle(&up(to), &doc, &reg);
    assert_eq!(
        commands(&b),
        vec![Command::Batch(vec![
            Command::Disconnect {
                to: sref("delay", "in_l")
            },
            Command::Connect(cable(("synth", "out_l"), ("mixer", "ch2_in_r"))),
        ])]
    );
}

#[test]
fn dropping_on_an_occupied_input_replaces_its_cable() {
    let (doc, reg, mut v) = back_view();
    let from = v.socket_center(&sref("synth", "out_r")).unwrap();
    let to = v.socket_center(&sref("delay", "in_l")).unwrap();
    let _ = v.handle(&down(from), &doc, &reg);
    let _ = v.handle(&mv(to), &doc, &reg);
    let a = v.handle(&up(to), &doc, &reg);
    assert_eq!(
        commands(&a),
        vec![Command::Batch(vec![
            Command::Disconnect {
                to: sref("delay", "in_l")
            },
            Command::Connect(cable(("synth", "out_r"), ("delay", "in_l"))),
        ])]
    );
}

#[test]
fn cable_visibility_modes() {
    let (doc, reg, mut v) = back_view();
    assert_eq!(v.visible_cables(&doc).len(), 4);
    v.set_cable_visibility(CableVisibility::Hide);
    assert!(v.visible_cables(&doc).is_empty());
    v.set_cable_visibility(CableVisibility::HoverOnly);
    assert!(v.visible_cables(&doc).is_empty());
    let mixer = v.device_rect(&key("mixer")).unwrap();
    let inside = v.rack_to_view(Point::new(mixer.x0 + 400.0, mixer.y0 + 3.0));
    let _ = v.handle(&mv(inside), &doc, &reg);
    let shown = v.visible_cables(&doc);
    assert_eq!(shown.len(), 2, "{shown:?}");
    v.set_cable_visibility(CableVisibility::Show);
    v.set_flip(Flip::Front);
    assert!(v.visible_cables(&doc).is_empty());
}

#[test]
fn hovering_a_cable_highlights_it() {
    let (doc, reg, mut v) = back_view();
    let c = cable(("synth", "lfo_cv_out"), ("delay", "time_cv_in"));
    let mid = v.cable_midpoint(&c).unwrap();
    // The midpoint can sit on a socket or control of a crowded panel (those win over a cable),
    // so probe a few points around it.
    'probe: for dy in [0.0, -12.0, 12.0, -24.0, 24.0, -36.0, 36.0, -48.0, 48.0] {
        for dx in [0.0, -6.0, 6.0, -12.0, 12.0, -24.0, 24.0] {
            let _ = v.handle(&mv(Point::new(mid.x + dx, mid.y + dy)), &doc, &reg);
            if v.hovered_cable() == Some(&c) {
                break 'probe;
            }
        }
    }
    assert_eq!(v.hovered_cable(), Some(&c));
    assert_eq!(v.socket_highlight(&c.from), SocketHighlight::Hovered);
    assert_eq!(v.socket_highlight(&c.to), SocketHighlight::Hovered);
}

#[test]
fn cables_sag_proportionally_to_horizontal_distance() {
    let near = atomik_ui::cables::cable_curve(Point::new(0.0, 0.0), Point::new(50.0, 0.0));
    let far = atomik_ui::cables::cable_curve(Point::new(0.0, 0.0), Point::new(500.0, 0.0));
    let sag = |c: atomik_ui::kurbo::CubicBez| c.p1.y.max(c.p2.y);
    assert!(sag(near) > 0.0);
    assert!(sag(far) > sag(near) * 3.0);
}

// ---------------------------------------------------------------- devices, keys, browser

#[test]
fn clicking_a_device_selects_it_and_delete_removes_it() {
    let (doc, reg) = (reference_doc(), registry());
    let mut v = view(&doc, &reg);
    let p = v.plate_center(&key("delay")).unwrap();
    let a = v.handle(&down(p), &doc, &reg);
    assert!(a.contains(&UiAction::Select(key("delay"))));
    let _ = v.handle(&up(p), &doc, &reg);
    assert_eq!(v.selected(), Some(&key("delay")));
    // Delete is the `edit.delete` command the shell resolves; the key itself does nothing here.
    let d = v.command("edit.delete", None, &doc, &reg);
    assert_eq!(
        commands(d.actions()),
        vec![Command::Workflow(
            atomik_model::WorkflowCommand::DeleteDevices {
                keys: vec![key("delay")]
            }
        )],
        "auto-routing is on: the removal keeps the audio path"
    );
    let k = v.handle(&key_event(Key::Delete, Modifiers::NONE), &doc, &reg);
    assert!(commands(&k).is_empty());
}

#[test]
fn fold_button_toggles_fold() {
    let (doc, reg) = (reference_doc(), registry());
    let mut v = view(&doc, &reg);
    let f = v.fold_button_center(&key("mixer")).unwrap();
    let a = v.handle(&down(f), &doc, &reg);
    assert_eq!(
        commands(&a),
        vec![Command::SetFolded {
            key: key("mixer"),
            folded: true
        }]
    );
}

#[test]
fn dragging_a_plate_reorders_devices() {
    let (doc, reg) = (reference_doc(), registry());
    let mut v = view(&doc, &reg);
    let p = v.plate_center(&key("mixer")).unwrap();
    let synth = v.device_rect(&key("synth")).unwrap();
    let target = v.rack_to_view(Point::new(60.0, synth.y0 + 5.0));
    let _ = v.handle(&down(p), &doc, &reg);
    let _ = v.handle(&mv(target), &doc, &reg);
    let a = v.handle(&up(target), &doc, &reg);
    assert_eq!(
        commands(&a),
        vec![Command::Workflow(
            atomik_model::WorkflowCommand::MoveDevicesToSlot {
                route: true,
                keys: vec![key("mixer")],
                slot: atomik_model::RackSlot {
                    column: 0,
                    index: 0
                }
            }
        )]
    );
}

#[test]
fn undo_redo_are_commands_the_view_does_not_handle_as_keys() {
    // Undo and redo are registry commands (Global); the shell resolves the chord, so a remap
    // applies and the view never acts on Ctrl+Z by itself.
    let (doc, reg) = (reference_doc(), registry());
    let mut v = view(&doc, &reg);
    let z = |m| key_event(Key::Char('z'), m);
    let ctrl_shift = Modifiers {
        shift: true,
        ..Modifiers::CTRL
    };
    for e in [
        z(Modifiers::CTRL),
        key_event(Key::Char('Z'), ctrl_shift),
        key_event(Key::Char('y'), Modifiers::CTRL),
        z(Modifiers::NONE),
    ] {
        assert!(v.handle(&e, &doc, &reg).is_empty());
    }
}

#[test]
fn keyboard_focus_and_arrow_keys_adjust_controls() {
    let (doc, reg) = (reference_doc(), registry());
    let mut v = view(&doc, &reg);
    let _ = v.handle(&key_event(Key::Tab, Modifiers::NONE), &doc, &reg);
    let (dev, param) = v.focused_control().unwrap();
    assert_eq!(dev, key("synth"));
    assert_eq!(param, "osc1.wave");
    let _ = v.handle(&key_event(Key::Tab, Modifiers::NONE), &doc, &reg);
    let (_, param) = v.focused_control().unwrap();
    let a = v.handle(&key_event(Key::Up, Modifiers::NONE), &doc, &reg);
    let s = set_param(&a);
    assert_eq!(s.len(), 1);
    assert_eq!(s[0].0, param);
}

#[test]
fn browser_filters_and_double_click_adds_below_selection() {
    let (doc, reg) = (reference_doc(), registry());
    let mut v = view(&doc, &reg);
    v.set_browser_visible(true);
    // The console devices are always offered.
    assert_eq!(v.browser_rows(&reg).len(), 78);
    // arpeggiator, line mixer, poly synth, mono bass, dual layer, semi-modular, organ, wavetable synth, FM synth, six-op FM, sampler, grain sampler, graintable, plucked strings, drum machine, loop slicer, delay, echo, reverb, space reverb, convolution reverb, vocoder, compressor, eq, distortion, clipper, guitar amp, bass amp, gated filter, crusher, ensemble, mastering, mod source, modulation, CV sequencer, drum generator, step sequencer, note filter, key and chord, note repeater, note delay, chord wheel, container, character, spectrum, phase meter, tonal balance, loudness meter, macro bank, midi out, gain tool, stereo tool, gate, gate + compressor, sidechain tool, envelope filter, auto-filter, transient shaper, de-esser, dynamic EQ, tuner, pitch correction, pitch shifter, rotary speaker, CV math, CV quantizer, sample and hold, slew limiter, gate processor, envelope follower, feedback route, spider audio, spider CV
    for ch in "dela".chars() {
        let _ = v.handle(&key_event(Key::Char(ch), Modifiers::NONE), &doc, &reg);
    }
    assert_eq!(
        v.browser_rows(&reg),
        vec!["atomik.stereo-delay", "atomik.note-delay"]
    );
    let _ = v.handle(&key_event(Key::Backspace, Modifiers::NONE), &doc, &reg);
    let _ = v.handle(&key_event(Key::Backspace, Modifiers::NONE), &doc, &reg);
    let _ = v.handle(&key_event(Key::Backspace, Modifiers::NONE), &doc, &reg);
    let _ = v.handle(&key_event(Key::Backspace, Modifiers::NONE), &doc, &reg);
    assert_eq!(v.browser_rows(&reg).len(), 78); // as above (every browsable device, the container included)
    // Select the synth, then double-click the mixer row.
    let p = v.plate_center(&key("synth")).unwrap();
    let _ = v.handle(&down(p), &doc, &reg);
    let _ = v.handle(&up(p), &doc, &reg);
    // atomik.drum-machine (rows sort by name, the players last)
    let at = v
        .browser_rows(&reg)
        .iter()
        .position(|t| *t == "atomik.drum-machine")
        .unwrap();
    let row = v.browser_row_center(at).unwrap();
    let a = v.handle(&down_with(row, PointerButton::Primary, 2), &doc, &reg);
    assert_eq!(
        commands(&a),
        vec![Command::Workflow(
            atomik_model::WorkflowCommand::CreateInstrument {
                index: 1,
                source: atomik_model::CreateSource::Type("atomik.drum-machine".into()),
                key: None,
                options: atomik_model::CreateOptions::default(),
            }
        )]
    );
}

#[test]
fn the_view_says_when_it_owns_text_input() {
    let (doc, reg) = (reference_doc(), registry());
    let mut v = view(&doc, &reg);
    assert!(!v.is_text_owner(), "nothing is being typed into");
    v.set_browser_visible(true);
    assert!(v.is_text_owner(), "the browser filter is focused");
    let _ = v.handle(&key_event(Key::Escape, Modifiers::NONE), &doc, &reg);
    assert!(!v.is_text_owner(), "Esc gives the filter up");
    v.set_browser_visible(false);
    assert!(!v.is_text_owner());
}

#[test]
fn double_click_on_empty_rack_opens_the_browser() {
    let (doc, reg) = (reference_doc(), registry());
    let mut v = view(&doc, &reg);
    let below = v.rack_to_view(Point::new(300.0, v.content_height() + 20.0));
    let a = v.handle(&down_with(below, PointerButton::Primary, 2), &doc, &reg);
    assert!(a.contains(&UiAction::OpenBrowser));
    assert!(v.browser_visible());
}

#[test]
fn needs_repaint_is_cleared_by_paint_and_set_by_changes() {
    let (mut doc, reg) = (reference_doc(), registry());
    let mut v = view(&doc, &reg);
    assert!(v.needs_repaint());
    v.paint(&mut DisplayList::new(), &doc, &reg);
    assert!(!v.needs_repaint());
    v.sync(&doc, &reg);
    assert!(!v.needs_repaint(), "an unchanged doc does not repaint");
    doc.devices[1].params.insert("mix".into(), 0.9);
    v.sync(&doc, &reg);
    assert!(v.needs_repaint());
    v.paint(&mut DisplayList::new(), &doc, &reg);
    v.set_flip(Flip::Back);
    assert!(v.needs_repaint());
}

#[test]
fn rejections_are_shown_until_the_next_click() {
    let (doc, reg) = (reference_doc(), registry());
    let mut v = view(&doc, &reg);
    v.notify_rejected("cable rejected: cycle");
    let mut dl = DisplayList::new();
    v.paint(&mut dl, &doc, &reg);
    assert!(dl.texts().contains(&"cable rejected: cycle"));
    let _ = v.handle(&down(Point::new(5.0, 5.0)), &doc, &reg);
    let mut dl = DisplayList::new();
    v.paint(&mut dl, &doc, &reg);
    assert!(!dl.texts().contains(&"cable rejected: cycle"));
}

#[test]
fn only_changed_devices_are_re_recorded() {
    let (mut doc, reg) = (reference_doc(), registry());
    let mut v = view(&doc, &reg);
    v.paint(&mut DisplayList::new(), &doc, &reg);
    let before = v.panel_revisions();
    doc.devices[1].params.insert("mix".into(), 0.9);
    v.sync(&doc, &reg);
    v.paint(&mut DisplayList::new(), &doc, &reg);
    let after = v.panel_revisions();
    assert_eq!(before.len(), after.len());
    let changed: Vec<_> = before
        .iter()
        .zip(&after)
        .filter(|(a, b)| a != b)
        .map(|(a, _)| a.0.0.clone())
        .collect();
    assert_eq!(changed, vec!["delay".to_string()]);
}

// ---------------------------------------------------------------- host inputs

#[test]
fn interface_shows_host_inputs_beside_the_outputs() {
    let reg = registry();
    let mut doc = reference_doc();
    doc.input_channels = 2;
    let mut v = view(&doc, &reg);
    v.set_flip(Flip::Back);
    v.sync(&doc, &reg);
    assert!(v.socket_center(&sref("interface", "in_1")).is_some());
    assert!(v.socket_center(&sref("interface", "in_2")).is_some());
    assert!(v.socket_center(&sref("interface", "in_3")).is_none());
    assert!(v.socket_center(&sref("interface", "out_2")).is_some());
    // The input count follows the document.
    doc.input_channels = 3;
    v.sync(&doc, &reg);
    assert!(v.socket_center(&sref("interface", "in_3")).is_some());
    doc.input_channels = 0;
    v.sync(&doc, &reg);
    assert!(v.socket_center(&sref("interface", "in_1")).is_none());
}

#[test]
fn a_cable_can_be_dragged_from_a_host_input() {
    let reg = registry();
    let mut doc = reference_doc();
    doc.input_channels = 2;
    let mut v = view(&doc, &reg);
    v.set_flip(Flip::Back);
    v.sync(&doc, &reg);
    let from = v.socket_center(&sref("interface", "in_1")).unwrap();
    let to = v.socket_center(&sref("mixer", "ch2_in_l")).unwrap();
    let mut actions = v.handle(&down(from), &doc, &reg);
    actions.extend(v.handle(&mv(to + Vec2::new(30.0, 0.0)), &doc, &reg));
    actions.extend(v.handle(&mv(to), &doc, &reg));
    actions.extend(v.handle(&up(to), &doc, &reg));
    assert_eq!(
        commands(&actions),
        vec![Command::Connect(cable(
            ("interface", "in_1"),
            ("mixer", "ch2_in_l")
        ))]
    );
}

// ---------------------------------------------------------------- CV activity

fn lfo_cable() -> atomik_model::Cable {
    cable(("synth", "lfo_cv_out"), ("delay", "time_cv_in"))
}

fn paint_back(v: &mut RackView, doc: &RackDoc, reg: &atomik_device_sdk::Registry) -> DisplayList {
    let mut dl = DisplayList::new();
    v.paint(&mut dl, doc, reg);
    dl
}

#[test]
fn cv_activity_follows_the_peak_and_decays_when_the_cable_falls_silent() {
    let (_doc, _reg, mut v) = back_view();
    let c = lfo_cable();
    assert_eq!(v.cv_activity_step(&c), 0);
    v.set_cv_activity(&[(c.clone(), 1.0)], 0.016);
    assert_eq!(v.cv_activity_step(&c), 8);
    // A quiet but real modulation is still visible (square-root scale).
    v.set_cv_activity(&[(c.clone(), 0.0)], 0.0);
    v.set_cv_activity(&[(c.clone(), 0.04)], 0.016);
    assert!(v.cv_activity_step(&c) >= 2);
    // Silence: falls step by step, never below zero, and ends off.
    v.set_cv_activity(&[(c.clone(), 1.0)], 0.016);
    let mut last = v.cv_activity_step(&c);
    for _ in 0..200 {
        v.set_cv_activity(&[(c.clone(), 0.0)], 0.016);
        let now = v.cv_activity_step(&c);
        assert!(now <= last, "monotonic decay");
        last = now;
    }
    assert_eq!(last, 0);
    // A cable missing from the feed is forgotten.
    v.set_cv_activity(&[(c.clone(), 1.0)], 0.016);
    v.set_cv_activity(&[], 0.016);
    assert_eq!(v.cv_activity_step(&c), 0);
}

#[test]
fn cv_activity_ignores_non_finite_peaks() {
    let (_doc, _reg, mut v) = back_view();
    let c = lfo_cable();
    v.set_cv_activity(&[(c.clone(), f32::NAN)], 0.016);
    assert_eq!(v.cv_activity_step(&c), 0);
    v.set_cv_activity(&[(c.clone(), f32::INFINITY)], f32::NAN);
    assert_eq!(v.cv_activity_step(&c), 0);
    v.set_cv_activity(&[(c.clone(), -2.0)], 0.016);
    assert_eq!(
        v.cv_activity_step(&c),
        8,
        "the magnitude counts, clamped to 1"
    );
}

#[test]
fn cv_activity_repaints_the_back_only_when_a_step_changes() {
    let (doc, reg, mut v) = back_view();
    let c = lfo_cable();
    let _ = paint_back(&mut v, &doc, &reg);
    assert!(!v.needs_repaint());
    v.set_cv_activity(&[(c.clone(), 0.0)], 0.016);
    assert!(
        !v.needs_repaint(),
        "silence on a silent cable changes nothing"
    );
    v.set_cv_activity(&[(c.clone(), 1.0)], 0.016);
    assert!(v.needs_repaint());
    let _ = paint_back(&mut v, &doc, &reg);
    v.set_cv_activity(&[(c, 1.0)], 0.016);
    assert!(!v.needs_repaint(), "a steady level does not repaint");
    v.set_flip(Flip::Front);
    let _ = paint_back(&mut v, &doc, &reg);
    v.set_cv_activity(&[], 0.016);
    assert!(
        !v.needs_repaint(),
        "the front never repaints for CV activity"
    );
}

#[test]
fn an_active_cv_cable_paints_an_indicator_and_a_silent_one_paints_nothing_extra() {
    let (doc, reg, mut v) = back_view();
    let c = lfo_cable();
    let base = paint_back(&mut v, &doc, &reg);
    v.set_cv_activity(&[(c.clone(), 0.0)], 0.016);
    assert_eq!(paint_back(&mut v, &doc, &reg), base);
    v.set_cv_activity(&[(c.clone(), 1.0)], 0.016);
    let lit = paint_back(&mut v, &doc, &reg);
    assert_ne!(lit, base);
    assert!(lit.len() > base.len());
    // Brighter paints differently from dimmer.
    v.set_cv_activity(&[(c.clone(), 0.0)], 1.0);
    v.set_cv_activity(&[(c, 0.1)], 0.016);
    assert_ne!(paint_back(&mut v, &doc, &reg), lit);
}

#[test]
fn the_jacks_of_an_active_cv_cable_light_up_even_when_cables_are_hidden() {
    let (doc, reg, mut v) = back_view();
    v.set_cable_visibility(CableVisibility::Hide);
    let base = paint_back(&mut v, &doc, &reg);
    v.set_cv_activity(&[(lfo_cable(), 1.0)], 0.016);
    assert_ne!(paint_back(&mut v, &doc, &reg), base);
}

#[test]
fn a_remapped_fine_adjust_role_makes_alt_fine_and_shift_coarse() {
    use atomik_ui::keymap::{Mods, Os, Role, Roles};
    let (doc, reg) = (reference_doc(), registry());
    let mut v = view(&doc, &reg);
    v.set_roles(Roles::defaults(Os::Windows).with(Role::FineAdjust, Mods::parse("Alt").unwrap()));
    let c = v.control_center(&key("delay"), "mix").unwrap();
    let start = param(&doc, &reg, 1, "mix");
    let to = c - Vec2::new(0.0, KNOB_PIXELS_PER_RANGE / 4.0);
    let alt = Modifiers {
        alt: true,
        ..Modifiers::NONE
    };
    let _ = v.handle(&down(c), &doc, &reg);
    let a = v.handle(&mv_with(to, alt), &doc, &reg);
    assert!((set_param(&a)[0].1 - (start + 0.025)).abs() < 1e-4, "{a:?}");
    let _ = v.handle(&up(c), &doc, &reg);
    let _ = v.handle(&down(c), &doc, &reg);
    let b = v.handle(&mv_with(to, Modifiers::SHIFT), &doc, &reg);
    assert!((set_param(&b)[0].1 - (start + 0.25)).abs() < 1e-4, "{b:?}");
}

#[test]
fn a_click_with_the_reset_role_held_resets_a_knob() {
    use atomik_ui::keymap::{Mods, Os, Role, Roles};
    let (doc, reg) = (reference_doc(), registry());
    let mut v = view(&doc, &reg);
    let c = v.control_center(&key("delay"), "mix").unwrap();
    let alt = Modifiers {
        alt: true,
        ..Modifiers::NONE
    };
    let press = |v: &mut RackView, m: Modifiers| {
        let a = v.handle(
            &UiEvent::PointerDown {
                pos: c,
                button: PointerButton::Primary,
                modifiers: m,
                clicks: 1,
            },
            &doc,
            &reg,
        );
        let _ = v.handle(&up(c), &doc, &reg);
        set_param(&a)
    };
    v.set_roles(
        Roles::defaults(Os::Windows)
            .with(Role::EditAutomation, Mods::parse("Ctrl+Alt").unwrap())
            .with(Role::ResetParam, Mods::parse("Alt").unwrap()),
    );
    assert_eq!(press(&mut v, alt).len(), 1, "Alt resets now");
    let ctrl = Modifiers {
        ctrl: true,
        ..Modifiers::NONE
    };
    assert!(press(&mut v, ctrl).is_empty(), "Ctrl no longer does");
}

#[test]
fn a_click_with_the_edit_automation_role_held_asks_for_the_lane_and_changes_nothing() {
    use atomik_ui::keymap::{Mods, Os, Role, Roles};
    let (doc, reg) = (reference_doc(), registry());
    let mut v = view(&doc, &reg);
    let c = v.control_center(&key("delay"), "mix").unwrap();
    let alt = Modifiers {
        alt: true,
        ..Modifiers::NONE
    };
    let press = |v: &mut RackView, m: Modifiers| {
        let a = v.handle(
            &UiEvent::PointerDown {
                pos: c,
                button: PointerButton::Primary,
                modifiers: m,
                clicks: 1,
            },
            &doc,
            &reg,
        );
        let _ = v.handle(
            &UiEvent::PointerUp {
                pos: c,
                button: PointerButton::Primary,
                modifiers: m,
            },
            &doc,
            &reg,
        );
        a
    };
    let a = press(&mut v, alt);
    assert!(
        a.contains(&UiAction::EditAutomation {
            device: key("delay"),
            param: "mix".into(),
        }),
        "{a:?}"
    );
    assert!(set_param(&a).is_empty(), "no value change: {a:?}");
    // A plain click does not ask for the lane.
    let a = press(&mut v, Modifiers::NONE);
    assert!(
        !a.iter()
            .any(|a| matches!(a, UiAction::EditAutomation { .. }))
    );
    // The role follows the remap and the other roles keep theirs.
    v.set_roles(
        Roles::defaults(Os::Windows).with(Role::EditAutomation, Mods::parse("Ctrl+Alt").unwrap()),
    );
    let a = press(&mut v, alt);
    assert!(
        !a.iter()
            .any(|a| matches!(a, UiAction::EditAutomation { .. }))
    );
}
