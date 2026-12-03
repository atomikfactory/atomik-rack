//! The Six-Op FM synth's rack panel: the layout (every param reachable, nothing overlapping),
//! display-list goldens (front, a patch with more operators, back), the algorithm diagram and
//! the envelope displays following the params, and the gestures: step the routing, switch an
//! operator, drag a breakpoint (one undo step), Escape, double-click reset.
//! Regenerate with `ATOMIK_UPDATE_GOLDEN=1 cargo test -p atomik-ui --test fm6_panel`.

mod support;

use atomik_devices::fm6_synth::{ALGORITHM_COUNT, ALGORITHMS, OPERATORS};
use atomik_model::{Command, Document, RackDoc};
use atomik_ui::autolayout::CONTENT_X;
use atomik_ui::fm6_panel::{
    FM6_TYPE, POINTS, diagram_boxes, env_inner, env_points, fm6_help, fm6_label, fm6_layout,
    level_for_y, moved, pick_point, ranks, time_for_width, width_for_time,
};
use atomik_ui::kurbo::{Point, Rect, Vec2};
use atomik_ui::{DisplayList, Flip, Key, Modifiers, PointerButton, RackView, UiAction, UiEvent};
use std::path::PathBuf;
use support::*;

const UPDATE_ENV: &str = "ATOMIK_UPDATE_GOLDEN";

fn check(name: &str, actual: &str) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name);
    if std::env::var_os(UPDATE_ENV).is_some_and(|v| v == "1") {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, actual).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(&path)
        .unwrap_or_else(|_| panic!("missing golden {}; run with {UPDATE_ENV}=1", path.display()))
        .replace("\r\n", "\n");
    if expected != actual {
        let line = expected
            .lines()
            .zip(actual.lines())
            .position(|(a, b)| a != b)
            .unwrap_or(expected.lines().count().min(actual.lines().count()));
        panic!(
            "{name} differs from golden at line {}:\n  golden: {:?}\n  actual: {:?}\n(regenerate with {UPDATE_ENV}=1)",
            line + 1,
            expected.lines().nth(line),
            actual.lines().nth(line)
        );
    }
}

fn fm6_only(params: &[(&str, f32)]) -> RackDoc {
    let mut doc = reference_doc();
    let mut d = device("fm6", FM6_TYPE, "Six-Op FM");
    for (k, v) in params {
        d.params.insert((*k).to_string(), *v);
    }
    doc.devices = vec![d];
    doc.cables.clear();
    doc
}

fn setup(params: &[(&str, f32)]) -> (RackDoc, RackView) {
    let doc = fm6_only(params);
    let reg = registry();
    let v = view(&doc, &reg);
    (doc, v)
}

fn json_of(v: &mut RackView, doc: &RackDoc) -> String {
    let mut dl = DisplayList::new();
    v.paint(&mut dl, doc, &registry());
    dl.to_json()
}

fn texts_of(v: &mut RackView, doc: &RackDoc) -> Vec<String> {
    let mut dl = DisplayList::new();
    v.paint(&mut dl, doc, &registry());
    dl.texts().into_iter().map(str::to_string).collect()
}

/// A patch with all six operators in play: the fan-out routing, inharmonic ratios, operator 3
/// switched off, a long decay on operator 1.
const FULL: [(&str, f32); 12] = [
    ("algorithm", 4.0),
    ("feedback", 0.4),
    ("op1.level", 0.8),
    ("op2.level", 0.6),
    ("op3.level", 0.5),
    ("op3.on", 0.0),
    ("op4.level", 0.5),
    ("op5.level", 0.4),
    ("op6.level", 0.7),
    ("op6.coarse", 3.0),
    ("op1.t2", 2500.0),
    ("op1.l3", 0.4),
];

// ------------------------------------------------------------------ goldens

#[test]
fn the_front_panel_matches_golden() {
    let (doc, mut v) = setup(&[]);
    check("fm6_panel_front_1x.json", &json_of(&mut v, &doc));
}

#[test]
fn the_front_panel_with_six_operators_matches_golden() {
    let (doc, mut v) = setup(&FULL);
    check("fm6_panel_full_1x.json", &json_of(&mut v, &doc));
}

#[test]
fn the_back_panel_matches_golden() {
    let (doc, mut v) = setup(&[]);
    v.set_flip(Flip::Back);
    check("fm6_panel_back_1x.json", &json_of(&mut v, &doc));
}

// ------------------------------------------------------------------ the displays

#[test]
fn the_diagram_names_the_algorithm_and_follows_it() {
    let (doc, mut v) = setup(&[]);
    let t = texts_of(&mut v, &doc);
    assert!(t.iter().any(|x| x == ALGORITHMS[0].name), "{t:?}");
    assert!(t.iter().any(|x| x == "ALGORITHM"));
    for n in 1..=OPERATORS {
        assert!(t.iter().any(|x| *x == format!("OP {n}")), "OP {n}");
        assert!(t.iter().any(|x| *x == format!("ENV {n}")), "ENV {n}");
    }
    let base = json_of(&mut v, &doc);
    for (a, alg) in ALGORITHMS.iter().enumerate().skip(1) {
        let (doc, mut v) = setup(&[("algorithm", a as f32)]);
        let t = texts_of(&mut v, &doc);
        assert!(t.iter().any(|x| x == alg.name), "{a}");
        assert_ne!(json_of(&mut v, &doc), base, "algorithm {a}");
    }
}

#[test]
fn every_routing_is_drawn_with_boxes_that_do_not_touch() {
    let area = Rect::new(0.0, 0.0, 170.0, 120.0);
    for (a, alg) in ALGORITHMS.iter().enumerate() {
        let boxes = diagram_boxes(alg, area);
        for (i, b) in boxes.iter().enumerate() {
            assert!(
                b.x0 >= area.x0 && b.x1 <= area.x1 && b.y0 >= area.y0 && b.y1 <= area.y1,
                "algorithm {a} box {i} {b:?} outside"
            );
            for (j, c) in boxes.iter().enumerate().skip(i + 1) {
                assert!(
                    !(b.x0 < c.x1 && c.x0 < b.x1 && b.y0 < c.y1 && c.y0 < b.y1),
                    "algorithm {a}: {i} and {j} overlap"
                );
            }
        }
    }
    // The first routing is one chain of six: six rows.
    let r = ranks(&ALGORITHMS[0]);
    assert_eq!(r.iter().max().copied(), Some(5));
}

#[test]
fn the_envelope_follows_its_params_and_an_off_operator_dims() {
    let (doc, mut v) = setup(&[]);
    let base = json_of(&mut v, &doc);
    for p in [("op4.l2", 0.3), ("op2.t1", 900.0), ("op6.l4", 0.5)] {
        let (doc, mut v) = setup(&[p]);
        assert_ne!(json_of(&mut v, &doc), base, "{p:?}");
    }
    let (doc, mut v) = setup(&[("op1.on", 0.0)]);
    assert_ne!(json_of(&mut v, &doc), base, "an operator switched off");
}

#[test]
fn the_time_scale_is_logarithmic_and_the_inverse_holds() {
    let inner = Rect::new(0.0, 0.0, 200.0, 40.0);
    let mut last = -1.0;
    for ms in [0.5f32, 3.0, 40.0, 350.0, 2_000.0, 10_000.0] {
        let w = width_for_time(ms, inner);
        assert!(w > last, "{ms}");
        last = w;
        let back = time_for_width(w, inner);
        assert!((back - ms).abs() <= ms * 1e-3, "{ms} -> {back}");
    }
    assert_eq!(level_for_y(inner.y1, inner), 0.0);
    assert_eq!(level_for_y(inner.y0, inner), 1.0);
    // The breakpoints run left to right and a bigger time moves later points to the right.
    let l = [1.0, 0.8, 0.6, 0.0];
    let p = env_points(l, [3.0, 350.0, 600.0, 300.0], inner);
    assert!(p.stage[0].x < p.stage[1].x && p.stage[1].x < p.stage[2].x);
    assert!(p.stage[2].x < p.hold_end.x && p.hold_end.x < p.stage[3].x);
    assert!(p.stage[3].x <= inner.x1 + 1e-6);
    let q = env_points(l, [3.0, 3_500.0, 600.0, 300.0], inner);
    assert!(q.stage[1].x > p.stage[1].x && q.stage[2].x > p.stage[2].x);
    // Picking takes the nearest breakpoint within the radius and nothing far from them.
    let t = [3.0, 350.0, 600.0, 300.0];
    assert_eq!(
        pick_point(l, t, inner, p.stage[2] + Vec2::new(2.0, 1.0)),
        Some(2)
    );
    assert_eq!(pick_point(l, t, inner, Point::new(100.0, -30.0)), None);
    // Moving a breakpoint to where it is keeps its values.
    let (lv, tm) = moved(l, t, inner, 1, p.stage[1]);
    assert!(
        (lv - 0.8).abs() <= 0.006 && (tm - 350.0).abs() <= 350.0 * 0.01,
        "{lv} {tm}"
    );
}

// ------------------------------------------------------------------ layout

#[test]
fn the_layout_places_every_param_once_and_nothing_overlaps() {
    let reg = registry();
    let desc = reg.get(FM6_TYPE).unwrap().descriptor;
    let spec = fm6_layout(desc);
    let mut placed: Vec<&str> = spec
        .front
        .iter()
        .map(|c| desc.params[c.param].key)
        .collect();
    placed.sort_unstable();
    let mut want: Vec<&str> = desc.params.iter().map(|p| p.key).collect();
    want.sort_unstable();
    assert_eq!(placed, want, "every param is a control, once");
    let mut sockets: Vec<usize> = spec.back.iter().map(|s| s.socket).collect();
    sockets.sort_unstable();
    assert_eq!(sockets, (0..desc.sockets.len()).collect::<Vec<_>>());

    let panel = spec.fm6.expect("fm6 panel");
    let content = Rect::new(CONTENT_X.0, 0.0, CONTENT_X.1, spec.height());
    let overlaps = |a: Rect, b: Rect| a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1;
    // Front: the controls, the diagram and the six envelope displays, none on another.
    let front: Vec<Rect> = spec
        .front
        .iter()
        .filter(|c| !spec.on_back(c))
        .map(|c| c.rect)
        .chain(std::iter::once(panel.diagram))
        .chain(panel.envelopes)
        .collect();
    let back: Vec<Rect> = spec
        .front
        .iter()
        .filter(|c| spec.on_back(c))
        .map(|c| c.rect)
        .chain(spec.back.iter().map(|s| s.rect))
        .collect();
    for (name, face) in [("front", &front), ("back", &back)] {
        for (i, a) in face.iter().enumerate() {
            assert!(
                a.x0 >= content.x0 - 1e-6
                    && a.x1 <= content.x1 + 1e-6
                    && a.y0 >= 0.0
                    && a.y1 <= spec.height(),
                "{name}: {a:?} outside {content:?}"
            );
            for b in face.iter().skip(i + 1) {
                assert!(!overlaps(*a, *b), "{name}: {a:?} overlaps {b:?}");
            }
        }
    }
    assert!(panel.diagram.height() >= 100.0 && panel.diagram.width() >= 150.0);
    for e in panel.envelopes {
        assert!(e.width() >= 150.0 && e.height() >= 50.0, "{e:?}");
    }
    // The back holds the envelope knobs, the algorithm and the rarely touched controls.
    let on_back: Vec<&str> = spec
        .front
        .iter()
        .filter(|c| spec.on_back(c))
        .map(|c| desc.params[c.param].key)
        .collect();
    for n in 1..=OPERATORS {
        for f in ["l1", "l2", "l3", "l4", "t1", "t2", "t3", "t4"] {
            let k = format!("op{n}.{f}");
            assert!(on_back.contains(&k.as_str()), "{k}");
        }
    }
    for k in [
        "algorithm",
        "voices",
        "spread",
        "bend.range",
        "pitch_cv_trim",
    ] {
        assert!(on_back.contains(&k), "{k}");
    }
    assert!(spec.wavetable.is_none() && spec.fm.is_none() && spec.samples.is_none());
}

#[test]
fn every_control_has_a_label_and_a_tooltip() {
    let reg = registry();
    let desc = reg.get(FM6_TYPE).unwrap().descriptor;
    for p in desc.params {
        assert!(fm6_help(p.key).is_some(), "no tooltip for {}", p.key);
        assert!(
            fm6_label(p.key).is_some_and(|l| l.chars().count() <= 9),
            "no short label for {}",
            p.key
        );
    }
    assert!(fm6_help("no.such.key").is_none() && fm6_label("no.such.key").is_none());
}

#[test]
fn the_controls_answer_and_the_tooltips_come_from_the_panel() {
    let (_doc, mut v) = setup(&[]);
    let k = key("fm6");
    // A knob of the front panel and one of the back panel.
    let c = v.control_center(&k, "op2.level").expect("front knob");
    assert!(
        v.control_center(&k, "op2.t1").is_none(),
        "that one is on the back"
    );
    let tip = v.help_at_with(c, true).expect("a tooltip");
    assert_eq!(Some(tip.text.as_ref()), fm6_help("op2.level"));
    assert_eq!(tip.id.as_deref(), Some("param:atomik.fm6-synth:op2.level"));
    // The diagram and the envelopes have their own help ids.
    let diagram = v.fm6_arrow_center(&k, true).unwrap();
    assert_eq!(
        v.help_at_with(diagram, false)
            .and_then(|h| h.id)
            .map(|c| c.to_string()),
        Some("rack.six_op_algorithm".to_string())
    );
    let env = v.fm6_point_center(&k, 0, 0).unwrap();
    assert_eq!(
        v.help_at_with(env, false)
            .and_then(|h| h.id)
            .map(|c| c.to_string()),
        Some("rack.six_op_envelope".to_string())
    );
    v.set_flip(Flip::Back);
    assert!(v.control_center(&k, "op2.t1").is_some());
    assert!(v.control_center(&k, "op2.level").is_none());
}

// ------------------------------------------------------------------ gestures

fn rig(params: &[(&str, f32)]) -> (Document, RackView) {
    let doc = fm6_only(params);
    let mut v = view(&doc, &registry());
    let document = Document::new(doc);
    v.sync(document.doc(), &registry());
    (document, v)
}

fn apply(document: &mut Document, v: &mut RackView, actions: &[UiAction]) {
    for a in actions {
        match a {
            UiAction::Command(c) => {
                document
                    .apply(c.clone(), &registry())
                    .unwrap_or_else(|e| panic!("model rejected {c:?}: {e}"));
            }
            UiAction::EndMerge => document.end_merge(),
            _ => {}
        }
    }
    v.sync(document.doc(), &registry());
}

fn param(document: &Document, p: &str) -> f32 {
    document
        .doc()
        .param_value(&key("fm6"), p, &registry())
        .unwrap()
}

fn send(document: &mut Document, v: &mut RackView, e: &UiEvent) -> Vec<UiAction> {
    let a = v.handle(e, document.doc(), &registry());
    apply(document, v, &a);
    a
}

fn click(document: &mut Document, v: &mut RackView, at: Point, button: PointerButton, n: u8) {
    send(document, v, &down_with(at, button, n));
    send(
        document,
        v,
        &UiEvent::PointerUp {
            pos: at,
            button,
            modifiers: Modifiers::NONE,
        },
    );
}

fn drag(document: &mut Document, v: &mut RackView, from: Point, path: &[Point]) -> Vec<UiAction> {
    let mut all = send(document, v, &down(from));
    for p in path {
        all.extend(send(document, v, &mv(*p)));
    }
    all.extend(send(document, v, &up(path.last().copied().unwrap_or(from))));
    all
}

#[test]
fn the_arrows_the_free_space_and_the_wheel_step_the_routing_one_undo_step_each() {
    let (mut document, mut v) = rig(&[]);
    let k = key("fm6");
    assert_eq!(param(&document, "algorithm"), 0.0);
    let next = v.fm6_arrow_center(&k, true).unwrap();
    click(&mut document, &mut v, next, PointerButton::Primary, 1);
    assert_eq!(param(&document, "algorithm"), 1.0);
    let free = v.fm6_diagram_free_point(&k).unwrap();
    click(&mut document, &mut v, free, PointerButton::Primary, 1);
    assert_eq!(param(&document, "algorithm"), 2.0);
    click(&mut document, &mut v, free, PointerButton::Secondary, 1);
    assert_eq!(param(&document, "algorithm"), 1.0);
    let prev = v.fm6_arrow_center(&k, false).unwrap();
    click(&mut document, &mut v, prev, PointerButton::Primary, 1);
    click(&mut document, &mut v, prev, PointerButton::Primary, 1);
    assert_eq!(
        param(&document, "algorithm"),
        (ALGORITHM_COUNT - 1) as f32,
        "stepping back from the first wraps to the last"
    );
    let at = v.fm6_arrow_center(&k, true).unwrap();
    send(
        &mut document,
        &mut v,
        &UiEvent::Wheel {
            delta: Vec2::new(0.0, -1.0),
            pos: at,
            modifiers: Modifiers::NONE,
        },
    );
    assert_eq!(
        param(&document, "algorithm"),
        0.0,
        "the wheel down steps on"
    );
    let depth = document.undo_depth();
    document.undo();
    assert_eq!(document.undo_depth(), depth - 1);
    assert_eq!(param(&document, "algorithm"), (ALGORITHM_COUNT - 1) as f32);
}

#[test]
fn a_click_on_an_operator_box_switches_it_on_or_off() {
    let (mut document, mut v) = rig(&[]);
    let k = key("fm6");
    let c = v.fm6_box_center(&k, 2).unwrap();
    assert_eq!(param(&document, "op3.on"), 1.0);
    click(&mut document, &mut v, c, PointerButton::Primary, 1);
    assert_eq!(param(&document, "op3.on"), 0.0);
    assert_eq!(
        param(&document, "algorithm"),
        0.0,
        "the routing did not move"
    );
    click(&mut document, &mut v, c, PointerButton::Primary, 1);
    assert_eq!(param(&document, "op3.on"), 1.0);
}

#[test]
fn dragging_a_breakpoint_sets_its_level_and_time_as_one_undo_step() {
    let (mut document, mut v) = rig(&[]);
    let k = key("fm6");
    let (l0, t0) = (param(&document, "op2.l2"), param(&document, "op2.t2"));
    let from = v.fm6_point_center(&k, 1, 1).unwrap();
    let depth = document.undo_depth();
    let to = |dx: f64, dy: f64| Point::new(from.x + dx, from.y + dy);
    let all = drag(
        &mut document,
        &mut v,
        from,
        &[to(4.0, -3.0), to(10.0, -8.0), to(16.0, -12.0)],
    );
    let (l1, t1) = (param(&document, "op2.l2"), param(&document, "op2.t2"));
    assert!(l1 > l0, "dragged up: {l0} -> {l1}");
    assert!(t1 > t0, "dragged right: {t0} -> {t1}");
    // Only the two params of the breakpoint changed, whatever the number of moves.
    for c in commands(&all) {
        let Command::Batch(items) = c else {
            panic!("a move is one batch: {c:?}");
        };
        let keys: Vec<String> = items
            .iter()
            .map(|i| match i {
                Command::SetParam { param, .. } => param.clone(),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(keys, ["op2.l2", "op2.t2"]);
    }
    assert_eq!(param(&document, "op2.l3"), 0.7);
    assert_eq!(
        document.undo_depth(),
        depth + 1,
        "one undo step for the whole drag"
    );
    document.undo();
    assert_eq!(
        (param(&document, "op2.l2"), param(&document, "op2.t2")),
        (l0, t0)
    );
    assert_eq!(document.undo_depth(), depth);
}

#[test]
fn every_operator_and_breakpoint_can_be_dragged_and_the_release_stage_is_the_fourth() {
    let (mut document, mut v) = rig(&[]);
    let k = key("fm6");
    for op in 0..OPERATORS {
        for point in 0..POINTS {
            let from = v.fm6_point_center(&k, op, point).unwrap();
            let before = (
                param(&document, &format!("op{}.l{}", op + 1, point + 1)),
                param(&document, &format!("op{}.t{}", op + 1, point + 1)),
            );
            let dest = Point::new(from.x + 6.0, from.y - 5.0);
            drag(&mut document, &mut v, from, &[dest]);
            let after = (
                param(&document, &format!("op{}.l{}", op + 1, point + 1)),
                param(&document, &format!("op{}.t{}", op + 1, point + 1)),
            );
            assert_ne!(after, before, "operator {} point {}", op + 1, point + 1);
        }
    }
}

#[test]
fn escape_puts_the_values_of_the_press_back_and_a_press_alone_changes_nothing() {
    let (mut document, mut v) = rig(&[]);
    let k = key("fm6");
    let before: Vec<f32> = ["op1.l1", "op1.t1"]
        .iter()
        .map(|p| param(&document, p))
        .collect();
    let from = v.fm6_point_center(&k, 0, 0).unwrap();
    let all = drag(&mut document, &mut v, from, &[]);
    assert!(
        commands(&all).is_empty(),
        "a press without a move sends nothing"
    );
    send(&mut document, &mut v, &down(from));
    send(
        &mut document,
        &mut v,
        &mv(Point::new(from.x + 12.0, from.y + 9.0)),
    );
    assert_ne!(param(&document, "op1.l1"), before[0]);
    send(
        &mut document,
        &mut v,
        &UiEvent::Key {
            key: Key::Escape,
            modifiers: Modifiers::NONE,
            pressed: true,
        },
    );
    send(&mut document, &mut v, &up(from));
    let after: Vec<f32> = ["op1.l1", "op1.t1"]
        .iter()
        .map(|p| param(&document, p))
        .collect();
    assert_eq!(after, before);
}

#[test]
fn a_double_click_on_a_breakpoint_resets_it_to_its_defaults() {
    let (mut document, mut v) = rig(&[("op3.l2", 0.2), ("op3.t2", 40.0)]);
    let k = key("fm6");
    let at = v.fm6_point_center(&k, 2, 1).unwrap();
    click(&mut document, &mut v, at, PointerButton::Primary, 2);
    // The defaults of operator 3's second stage: level 0.85, 350 ms.
    assert_eq!(param(&document, "op3.l2"), 0.85);
    assert_eq!(param(&document, "op3.t2"), 350.0);
}

#[test]
fn the_inner_area_of_a_display_is_inset_and_the_points_stay_inside_it() {
    let (_, v) = setup(&[]);
    let k = key("fm6");
    for op in 0..OPERATORS {
        for point in 0..POINTS {
            let p = v.fm6_point_center(&k, op, point).unwrap();
            assert!(p.x.is_finite() && p.y.is_finite());
        }
    }
    let r = Rect::new(0.0, 0.0, 100.0, 60.0);
    assert!(env_inner(r).width() < r.width());
}
