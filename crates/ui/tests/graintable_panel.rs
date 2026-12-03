//! The Graintable's rack panel: the layout (every param reachable, nothing overlapping),
//! display-list goldens (front, front with other engines and a held input, back), the dimming of
//! the controls no engine uses, the envelope displays following the params, the position views
//! (geometry, the sample, live and table pictures, the drag as one undo step), the tooltips and
//! the gestures: drag a breakpoint (one undo step), Escape, double-click reset.
//! Regenerate with `ATOMIK_UPDATE_GOLDEN=1 cargo test -p atomik-ui --test graintable_panel`.

mod support;

use atomik_device_sdk::is_mod_slot_key;
use atomik_devices::graintable::{LIVE_BIN_MS, LIVE_BINS};
use atomik_model::{Document, RackDoc, ZoneDoc};
use atomik_ui::graintable_panel::{
    ENVELOPES, EnvPoint, GRAINTABLE_TYPE, ViewKind, dimmed, env_descriptors, env_inner, env_points,
    grain_fraction, graintable_help, graintable_label, graintable_layout, live_columns, slot_view,
    spray_band, view_inner, view_position_at, view_track, view_x, window_ms,
};
use atomik_ui::kurbo::{Point, Rect};
use atomik_ui::{DisplayList, Flip, Key, Modifiers, PointerButton, RackView, UiAction, UiEvent};
use std::path::PathBuf;
use support::audio::pyramid;
use support::sampler::{FR_A, S_A, sampler_doc};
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

fn only(params: &[(&str, f32)]) -> RackDoc {
    let mut doc = reference_doc();
    let mut d = device("gt", GRAINTABLE_TYPE, "Graintable");
    for (k, v) in params {
        d.params.insert((*k).to_string(), *v);
    }
    doc.devices = vec![d];
    doc.cables.clear();
    doc
}

fn setup(params: &[(&str, f32)]) -> (RackDoc, RackView) {
    let doc = only(params);
    let v = view(&doc, &registry());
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

fn desc() -> &'static atomik_device_sdk::DeviceDescriptor {
    registry().get(GRAINTABLE_TYPE).unwrap().descriptor
}

// ------------------------------------------------------------------ layout

#[test]
fn every_param_is_placed_once_and_nothing_overlaps() {
    let d = desc();
    let s = graintable_layout(d);
    let mut placed: Vec<usize> = s.front.iter().map(|c| c.param).collect();
    placed.sort_unstable();
    let want: Vec<usize> = (0..d.params.len())
        .filter(|i| !is_mod_slot_key(d.params[*i].key))
        .collect();
    assert_eq!(
        placed, want,
        "the modulation slots are the matrix's, the rest is placed"
    );
    let panel = Rect::new(0.0, 0.0, 760.0, s.height());
    let g = s.graintable.expect("the panel's extras");
    for face_back in [false, true] {
        let mut cells: Vec<Rect> = s
            .front
            .iter()
            .filter(|c| s.on_back(c) == face_back)
            .map(|c| c.rect)
            .collect();
        if !face_back {
            cells.extend(g.envelopes);
            cells.extend(g.views);
        }
        for (a, ra) in cells.iter().enumerate() {
            assert!(panel.contains_rect(*ra), "{ra:?} in the panel");
            for rb in &cells[a + 1..] {
                assert!(ra.intersect(*rb).area() <= 0.0, "{ra:?} overlaps {rb:?}");
            }
        }
    }
    // The envelope knobs and the rarely touched controls are on the back.
    for key in [
        "env.amp.attack",
        "env.mod.release",
        "velocity.amp",
        "voices",
        "bend.range",
        "wheel.spray",
        "cv.pitch_amount",
    ] {
        let i = d.params.iter().position(|p| p.key == key).unwrap();
        let c = s.front.iter().find(|c| c.param == i).unwrap();
        assert!(s.on_back(c), "{key} is on the back");
    }
    // Both slots, the live section and the sections of the engines are on the front.
    for key in [
        "slot_a.engine",
        "slot_b.position",
        "live.freeze",
        "live.length",
        "grain.density",
        "filter.cutoff",
        "spectral.shift",
        "lfo2.rate",
    ] {
        let i = d.params.iter().position(|p| p.key == key).unwrap();
        let c = s.front.iter().find(|c| c.param == i).unwrap();
        assert!(!s.on_back(c), "{key} is on the front");
    }
}

#[test]
fn the_slots_are_columns_with_the_live_section_and_the_envelopes_below() {
    let d = desc();
    let s = graintable_layout(d);
    let at = |key: &str| {
        let i = d.params.iter().position(|p| p.key == key).unwrap();
        s.front.iter().find(|c| c.param == i).unwrap().rect
    };
    // The same fields of the two slots sit at the same height, slot A left of the mix, slot B
    // right of it.
    for f in ["engine", "source", "table", "position", "transpose", "pan"] {
        let (a, b) = (at(&format!("slot_a.{f}")), at(&format!("slot_b.{f}")));
        assert_eq!(a.y0, b.y0, "{f}");
        assert!(a.x1 < at("mix").x0 && at("mix").x1 < b.x0, "{f}");
    }
    let g = s.graintable.unwrap();
    let freeze = at("live.freeze");
    assert!(
        freeze.width() >= 90.0 && freeze.height() >= 36.0,
        "a big button"
    );
    assert!(at("live.length").y0 >= freeze.y1);
    assert!(g.envelopes[0].y0 > at("filter.cutoff").y1);
    assert!(g.envelopes[1].x0 > g.envelopes[0].x1);
}

#[test]
fn every_control_has_a_label_and_a_tooltip() {
    for p in desc().params {
        if is_mod_slot_key(p.key) {
            continue;
        }
        assert!(graintable_label(p.key).is_some(), "no label for {}", p.key);
        assert!(graintable_help(p.key).is_some(), "no tooltip for {}", p.key);
    }
    assert!(graintable_help("no.such.key").is_none() && graintable_label("no.such.key").is_none());
}

// ------------------------------------------------------------------ goldens

#[test]
fn the_front_panel_matches_golden() {
    let (doc, mut v) = setup(&[]);
    check("graintable_panel_front_1x.json", &json_of(&mut v, &doc));
}

#[test]
fn the_front_panel_with_other_engines_and_a_held_input_matches_golden() {
    let (doc, mut v) = setup(&[
        ("slot_a.engine", 2.0),
        ("slot_a.table", 5.0),
        ("slot_b.engine", 3.0),
        ("slot_b.source", 1.0),
        ("live.freeze", 1.0),
        ("env.amp.attack", 900.0),
        ("env.mod.sustain", 0.4),
    ]);
    check("graintable_panel_engines_1x.json", &json_of(&mut v, &doc));
}

#[test]
fn the_back_panel_matches_golden() {
    let (doc, mut v) = setup(&[]);
    v.set_flip(Flip::Back);
    check("graintable_panel_back_1x.json", &json_of(&mut v, &doc));
}

// ------------------------------------------------------------------ the displays

#[test]
fn the_sections_are_named() {
    let (doc, mut v) = setup(&[]);
    let t = texts_of(&mut v, &doc);
    for want in [
        "SLOT A",
        "SLOT B",
        "MIX",
        "LIVE",
        "GRAIN",
        "PITCH SYNC",
        "FILTER",
        "PITCH",
        "SPECTRAL",
        "AMP ENV",
        "MOD ENV",
        "LFO 1",
        "LFO 2",
        "FREEZE",
    ] {
        assert!(t.iter().any(|x| x == want), "{want} in {t:?}");
    }
}

#[test]
fn the_controls_no_engine_uses_are_dimmed() {
    let rects = |params: &[(&str, f32)]| {
        let doc = only(params);
        let d = desc();
        let g = graintable_layout(d).graintable.unwrap();
        (dimmed(&g, &doc.devices[0], d), g)
    };
    // The default patch: slot A grains from the sample, slot B is off.
    let (dim, g) = rects(&[]);
    assert!(dim.contains(&g.spectral) && dim.contains(&g.psync));
    assert!(!dim.contains(&g.grain), "a grain engine is on");
    assert!(dim.contains(&g.tables[0]), "slot A is not a wavetable");
    assert!(!dim.contains(&g.sources[0]), "slot A reads a source");
    assert!(
        dim.contains(&g.sources[1]),
        "slot B is off and reads nothing"
    );
    // Wavetable and spectral: no grains, no pitch range, a table in A, a source for B only.
    let (dim, g) = rects(&[("slot_a.engine", 2.0), ("slot_b.engine", 3.0)]);
    assert!(dim.contains(&g.grain) && dim.contains(&g.psync));
    assert!(!dim.contains(&g.spectral));
    assert!(!dim.contains(&g.tables[0]) && dim.contains(&g.tables[1]));
    assert!(dim.contains(&g.sources[0]) && !dim.contains(&g.sources[1]));
    // Pitch sync in B lights its range.
    let (dim, g) = rects(&[("slot_b.engine", 4.0)]);
    assert!(!dim.contains(&g.psync));
    // The dimming is in the picture, and a dimmed control is still there to be turned.
    let (doc, mut v) = setup(&[]);
    let (other, mut v2) = setup(&[("slot_b.engine", 4.0)]);
    assert_ne!(json_of(&mut v, &doc), json_of(&mut v2, &other));
    assert!(v.control_center(&key("gt"), "spectral.blur").is_some());
}

#[test]
fn the_freeze_button_lights_while_the_input_is_held() {
    let (doc, mut v) = setup(&[]);
    let (held, mut vh) = setup(&[("live.freeze", 1.0)]);
    assert_ne!(json_of(&mut v, &doc), json_of(&mut vh, &held));
}

#[test]
fn the_envelope_displays_follow_the_params() {
    let (doc, mut v) = setup(&[]);
    let base = json_of(&mut v, &doc);
    for (k, val) in [
        ("env.amp.attack", 2000.0),
        ("env.amp.sustain", 0.3),
        ("env.mod.release", 4000.0),
    ] {
        let (d2, mut v2) = setup(&[(k, val)]);
        assert_ne!(json_of(&mut v2, &d2), base, "{k}");
    }
    let k = key("gt");
    for env in 0..ENVELOPES.len() {
        for p in [EnvPoint::Attack, EnvPoint::Decay, EnvPoint::Release] {
            let c = v.graintable_point_center(&k, env, p).unwrap();
            assert!(c.x.is_finite() && c.y.is_finite());
        }
    }
    let r = Rect::new(0.0, 0.0, 100.0, 60.0);
    assert!(env_inner(r).width() < r.width());
    let params = env_descriptors(desc(), 0).unwrap();
    let pts = env_points(&params, [30.0, 400.0, 1.0, 400.0], env_inner(r));
    assert!(
        pts.attack.x < pts.decay.x
            && pts.decay.x < pts.hold_end.x
            && pts.hold_end.x < pts.release.x
    );
    assert_eq!(
        pts.attack.y,
        env_inner(r).y0,
        "the attack reaches full level"
    );
}

#[test]
fn the_controls_answer_and_the_tooltips_come_from_the_panel() {
    let (_doc, mut v) = setup(&[]);
    let k = key("gt");
    let c = v.control_center(&k, "grain.size").expect("front knob");
    assert!(
        v.control_center(&k, "env.amp.attack").is_none(),
        "that one is on the back"
    );
    let tip = v.help_at_with(c, true).expect("a tooltip");
    assert_eq!(Some(tip.text.as_ref()), graintable_help("grain.size"));
    assert_eq!(
        tip.id.as_deref(),
        Some("param:atomik.graintable:grain.size")
    );
    let env = v.graintable_point_center(&k, 0, EnvPoint::Decay).unwrap();
    assert_eq!(
        v.help_at_with(env, false)
            .and_then(|h| h.id)
            .map(|c| c.to_string()),
        Some("rack.graintable_envelope".to_string())
    );
    v.set_flip(Flip::Back);
    assert!(v.control_center(&k, "env.amp.attack").is_some());
    assert!(v.control_center(&k, "grain.size").is_none());
}

// ------------------------------------------------------------------ gestures

fn rig(params: &[(&str, f32)]) -> (Document, RackView) {
    let doc = only(params);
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
        .param_value(&key("gt"), p, &registry())
        .unwrap()
}

fn send(document: &mut Document, v: &mut RackView, e: &UiEvent) -> Vec<UiAction> {
    let a = v.handle(e, document.doc(), &registry());
    apply(document, v, &a);
    a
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
fn dragging_the_attack_sets_its_time_as_one_undo_step() {
    let (mut document, mut v) = rig(&[]);
    let k = key("gt");
    let before = param(&document, "env.amp.attack");
    let from = v.graintable_point_center(&k, 0, EnvPoint::Attack).unwrap();
    let depth = document.undo_depth();
    let to = |dx: f64| Point::new(from.x + dx, from.y + 20.0);
    let all = drag(&mut document, &mut v, from, &[to(10.0), to(20.0), to(30.0)]);
    assert!(commands(&all).len() >= 3, "{all:?}");
    let after = param(&document, "env.amp.attack");
    assert!(
        after > before,
        "{before} -> {after}: dragging right lengthens the attack"
    );
    assert_eq!(
        document.undo_depth(),
        depth + 1,
        "one undo step for the whole drag"
    );
    // The height does not matter to the attack: only the time moved, the others stayed.
    assert_eq!(param(&document, "env.amp.decay"), 400.0);
    document.undo();
    assert_eq!(param(&document, "env.amp.attack"), before);
}

#[test]
fn dragging_the_decay_point_sets_the_decay_time_and_the_sustain_level() {
    let (mut document, mut v) = rig(&[]);
    let k = key("gt");
    let (d0, s0) = (
        param(&document, "env.amp.decay"),
        param(&document, "env.amp.sustain"),
    );
    let from = v.graintable_point_center(&k, 0, EnvPoint::Decay).unwrap();
    let depth = document.undo_depth();
    drag(
        &mut document,
        &mut v,
        from,
        &[
            Point::new(from.x + 12.0, from.y + 14.0),
            Point::new(from.x + 24.0, from.y + 20.0),
        ],
    );
    let (d1, s1) = (
        param(&document, "env.amp.decay"),
        param(&document, "env.amp.sustain"),
    );
    assert!(d1 > d0, "later: longer decay ({d0} -> {d1})");
    assert!(s1 < s0, "lower: less sustain ({s0} -> {s1})");
    assert_eq!(document.undo_depth(), depth + 1);
    // The mod envelope did not move.
    assert_eq!(param(&document, "env.mod.decay"), 600.0);
}

#[test]
fn every_point_of_both_envelopes_can_be_dragged() {
    let (mut document, mut v) = rig(&[]);
    let k = key("gt");
    for (env, prefix) in [(0, "env.amp"), (1, "env.mod")] {
        for (point, field) in [
            (EnvPoint::Attack, "attack"),
            (EnvPoint::Decay, "decay"),
            (EnvPoint::Release, "release"),
        ] {
            let key_ = format!("{prefix}.{field}");
            let before = param(&document, &key_);
            let from = v.graintable_point_center(&k, env, point).unwrap();
            // To the right: the time grows (and the attack is not already at its end).
            drag(
                &mut document,
                &mut v,
                from,
                &[
                    Point::new(from.x - 3.0, from.y),
                    Point::new(from.x - 6.0, from.y),
                ],
            );
            let after = param(&document, &key_);
            assert_ne!(after, before, "{key_}");
        }
    }
}

#[test]
fn escape_puts_the_values_of_the_press_back_and_a_press_alone_changes_nothing() {
    let (mut document, mut v) = rig(&[]);
    let k = key("gt");
    let before: Vec<f32> = ["env.amp.decay", "env.amp.sustain"]
        .iter()
        .map(|p| param(&document, p))
        .collect();
    let from = v.graintable_point_center(&k, 0, EnvPoint::Decay).unwrap();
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
    assert_ne!(param(&document, "env.amp.sustain"), before[1]);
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
    let after: Vec<f32> = ["env.amp.decay", "env.amp.sustain"]
        .iter()
        .map(|p| param(&document, p))
        .collect();
    assert_eq!(after, before);
}

#[test]
fn a_double_click_on_a_breakpoint_resets_it_to_its_defaults() {
    let (mut document, mut v) = rig(&[("env.mod.decay", 40.0), ("env.mod.sustain", 0.2)]);
    let k = key("gt");
    let at = v.graintable_point_center(&k, 1, EnvPoint::Decay).unwrap();
    send(
        &mut document,
        &mut v,
        &down_with(at, PointerButton::Primary, 2),
    );
    send(&mut document, &mut v, &up(at));
    let d = desc();
    let default = |key: &str| d.param_by_key(key).unwrap().default;
    assert_eq!(param(&document, "env.mod.decay"), default("env.mod.decay"));
    assert_eq!(
        param(&document, "env.mod.sustain"),
        default("env.mod.sustain")
    );
}

// ------------------------------------------------------------------ the position views

/// One Graintable with the sampler fixture's assets in the pool and `zones` on it.
fn with_zones(zones: Vec<ZoneDoc>, params: &[(&str, f32)]) -> RackDoc {
    let mut doc = sampler_doc(zones);
    doc.devices.retain(|d| d.key == key("sampler"));
    doc.cables.clear();
    let d = &mut doc.devices[0];
    d.key = key("gt");
    d.type_id = GRAINTABLE_TYPE.to_string();
    d.name = "Graintable".to_string();
    for (k, v) in params {
        d.params.insert((*k).to_string(), *v);
    }
    doc
}

fn view_of(doc: &RackDoc) -> RackView {
    view(doc, &registry())
}

#[test]
fn the_views_sit_side_by_side_between_the_top_shelf_and_the_grain_section() {
    let d = desc();
    let s = graintable_layout(d);
    let g = s.graintable.unwrap();
    let at = |key: &str| {
        let i = d.params.iter().position(|p| p.key == key).unwrap();
        s.front.iter().find(|c| c.param == i).unwrap().rect
    };
    let [a, b] = g.views;
    assert!(a.x1 < b.x0 && (a.y0 - b.y0).abs() < 1e-9 && (a.height() - b.height()).abs() < 1e-9);
    assert!(a.y0 >= at("slot_a.position").y1, "below the slot knobs");
    assert!(a.y1 <= at("grain.density").y0, "above the grain knobs");
    assert!(a.width() > 250.0, "wide enough to see a waveform");
    for name in ["VIEW A", "VIEW B"] {
        assert!(s.front_sections.iter().any(|x| x.label == name), "{name}");
    }
}

#[test]
fn a_view_shows_what_the_engine_of_its_slot_reads() {
    let kind = |params: &[(&str, f32)], slot| {
        let doc = only(params);
        slot_view(&doc.devices[0], desc(), slot)
    };
    // The default patch: slot A grains from the sample, slot B plays a table.
    assert_eq!(kind(&[], 0).kind, ViewKind::Sample);
    assert!(kind(&[], 0).size, "the grain engine has a size");
    assert_eq!(kind(&[], 1).kind, ViewKind::Table(0));
    assert!(!kind(&[], 1).size, "a table has no grain size");
    assert_eq!(kind(&[("slot_b.engine", 0.0)], 1).kind, ViewKind::Off);
    let live = kind(&[("slot_a.source", 1.0)], 0);
    assert_eq!(live.kind, ViewKind::Live);
    assert_eq!(
        kind(&[("slot_b.engine", 2.0), ("slot_b.table", 7.0)], 1).kind,
        ViewKind::Table(7)
    );
    // The spectral and pitch sync engines read the source but have no grain size.
    for engine in [3.0, 4.0] {
        let s = kind(&[("slot_a.engine", engine), ("slot_a.source", 1.0)], 0);
        assert_eq!((s.kind, s.size), (ViewKind::Live, false), "engine {engine}");
    }
}

#[test]
fn the_position_runs_from_the_left_edge_to_the_right_edge_of_the_drawing() {
    let r = Rect::new(100.0, 10.0, 440.0, 56.0);
    let inner = view_inner(r);
    assert!(inner.x0 > r.x0 && inner.x1 < r.x1 && inner.y0 > r.y0 && inner.y1 < r.y1);
    for kind in [ViewKind::Sample, ViewKind::Live] {
        assert_eq!(view_position_at(r, kind, inner.x0), 0.0);
        assert_eq!(view_position_at(r, kind, inner.x1), 1.0);
        assert_eq!(view_position_at(r, kind, r.x0 - 50.0), 0.0, "clamped");
        assert_eq!(view_position_at(r, kind, r.x1 + 50.0), 1.0, "clamped");
        let mid = view_position_at(r, kind, inner.center().x);
        assert!((mid - 0.5).abs() < 0.002, "{mid}");
        assert_eq!(view_x(r, kind, 0.0), inner.x0);
        assert_eq!(view_x(r, kind, 1.0), inner.x1);
    }
    // The values are rounded to a tenth of a percent.
    let p = view_position_at(r, ViewKind::Sample, inner.x0 + 0.123_456 * inner.width());
    assert_eq!(p, 0.123);
    // A table's frames are cells with the frame in the middle: its span stops half a cell short.
    let t = ViewKind::Table(0);
    let track = view_track(r, t);
    assert!(track.x0 > inner.x0 && track.x1 < inner.x1);
    let cell = inner.width() / 16.0;
    assert!((track.x0 - inner.x0 - cell / 2.0).abs() < 1e-9);
    assert_eq!(view_position_at(r, t, track.x0), 0.0);
    assert_eq!(view_position_at(r, t, track.x1), 1.0);
}

#[test]
fn the_spray_band_is_as_wide_as_the_spray_and_stays_in_the_window() {
    assert_eq!(spray_band(0.5, 0.2), (0.4, 0.6));
    assert_eq!(spray_band(0.05, 0.4), (0.0, 0.25), "cut at the start");
    assert_eq!(spray_band(0.95, 0.4), (0.75, 1.0), "cut at the end");
    assert_eq!(spray_band(0.3, 0.0), (0.3, 0.3), "no spray, no width");
    assert_eq!(spray_band(0.5, 3.0), (0.0, 1.0));
}

#[test]
fn the_grain_size_is_a_share_of_the_window() {
    assert_eq!(grain_fraction(100.0, 1000.0), 0.1);
    assert_eq!(
        grain_fraction(500.0, 100.0),
        1.0,
        "a grain longer than the window"
    );
    assert_eq!(grain_fraction(100.0, 0.0), 0.0);
    // The window: the live length, the sample's window, the built-in source, none for a table.
    assert_eq!(window_ms(ViewKind::Live, None, false, 1500.0), Some(1500.0));
    assert!(window_ms(ViewKind::Sample, None, false, 0.0).is_some_and(|m| m > 100.0));
    assert_eq!(
        window_ms(ViewKind::Sample, None, true, 0.0),
        None,
        "no pool entry"
    );
    assert_eq!(window_ms(ViewKind::Table(0), None, false, 0.0), None);
}

#[test]
fn the_live_window_is_the_newest_part_of_the_peaks_and_fills_from_the_right() {
    // 100 ms of window is 13 bins of 8 ms.
    let want = (100.0 / LIVE_BIN_MS).ceil() as usize;
    assert_eq!(want, 13);
    let bins: Vec<f32> = (0..LIVE_BINS)
        .map(|i| i as f32 / LIVE_BINS as f32)
        .collect();
    let cols = live_columns(&bins, 100.0, want);
    assert_eq!(cols.len(), want);
    assert_eq!(
        cols[want - 1],
        bins[LIVE_BINS - 1],
        "the newest at the right"
    );
    assert_eq!(
        cols[0],
        bins[LIVE_BINS - want],
        "the oldest of the window at the left"
    );
    // Fewer bins than the window: silence at the left, the sound at the right.
    let few = [0.5f32, 0.7];
    let cols = live_columns(&few, 100.0, want);
    assert_eq!(&cols[want - 2..], &few);
    assert!(cols[..want - 2].iter().all(|c| *c == 0.0));
    // More bins than columns: the loudest of each column's bins.
    let cols = live_columns(&[0.1, 0.9, 0.2, 0.3], 32.0, 2);
    assert_eq!(cols, vec![0.9, 0.3]);
    // Nothing yet, and a window longer than the bins can hold.
    assert!(live_columns(&[], 1000.0, 8).iter().all(|c| *c == 0.0));
    assert_eq!(live_columns(&bins, 99_999.0, 4).len(), 4);
    assert!(
        live_columns(&[f32::NAN, 0.4], 16.0, 2)
            .iter()
            .all(|c| c.is_finite())
    );
}

#[test]
fn the_views_are_drawn_and_named() {
    let (doc, mut v) = setup(&[]);
    let t = texts_of(&mut v, &doc);
    for want in ["VIEW A", "VIEW B", "Built-in source", "90 ms", "20 %"] {
        assert!(t.iter().any(|x| x == want), "{want} in {t:?}");
    }
    // A table names itself and a live source says so.
    let (doc, mut v) = setup(&[
        ("slot_a.engine", 2.0),
        ("slot_a.table", 3.0),
        ("slot_b.engine", 4.0),
        ("slot_b.source", 1.0),
    ]);
    let t = texts_of(&mut v, &doc);
    assert!(t.iter().any(|x| x == "Live input"), "{t:?}");
    assert!(
        t.iter().any(|x| x == atomik_dsp::wavetable::TABLE_NAMES[3]),
        "{t:?}"
    );
    // The size is only for the grain engine.
    assert!(!t.iter().any(|x| x.ends_with(" ms")), "{t:?}");
}

#[test]
fn the_views_follow_the_params_the_sample_and_the_live_peaks() {
    let moved = |params: &[(&str, f32)]| {
        let (doc, mut v) = setup(params);
        json_of(&mut v, &doc)
    };
    let base = moved(&[]);
    // The position, the spray and the grain size each move the picture.
    for (k, val) in [
        ("slot_a.position", 0.7),
        ("grain.spray", 0.5),
        ("grain.size", 300.0),
        ("slot_a.engine", 2.0),
        ("slot_a.source", 1.0),
    ] {
        assert_ne!(moved(&[(k, val)]), base, "{k}");
    }
    // The wavetable frame the position lies in.
    let table = |p: f32| moved(&[("slot_a.engine", 2.0), ("slot_a.position", p)]);
    assert_ne!(table(0.1), table(0.9));
    assert_ne!(
        moved(&[("slot_a.engine", 2.0), ("slot_a.table", 1.0)]),
        moved(&[("slot_a.engine", 2.0), ("slot_a.table", 2.0)]),
        "another table draws other frames"
    );
    // The sample: its waveform replaces the built-in one once its peaks are in.
    let doc = with_zones(vec![ZoneDoc::new(S_A, FR_A)], &[]);
    let mut v = view_of(&doc);
    let without = json_of(&mut v, &doc);
    v.set_sample_peaks(S_A, pyramid(FR_A, 2));
    let with = json_of(&mut v, &doc);
    assert_ne!(with, without, "the peaks of the zone's asset are drawn");
    let texts = texts_of(&mut v, &doc);
    assert!(texts.iter().any(|x| x == "piano_C3.wav"), "{texts:?}");
    // The live input: the peaks the app fed.
    let doc = only(&[("slot_a.source", 1.0)]);
    let mut v = view_of(&doc);
    let silent = json_of(&mut v, &doc);
    v.set_graintable_live(&key("gt"), &[0.2, 0.6, 0.9, 0.4]);
    assert_ne!(json_of(&mut v, &doc), silent);
    assert_eq!(v.graintable_live(&key("gt")).len(), 4);
    v.set_graintable_live(&key("gt"), &[]);
    assert_eq!(json_of(&mut v, &doc), silent, "no peaks: as before");
}

#[test]
fn the_peaks_are_taken_once_and_cached() {
    let doc = with_zones(vec![ZoneDoc::new(S_A, FR_A)], &[]);
    let mut v = view_of(&doc);
    v.set_sample_peaks(S_A, pyramid(FR_A, 2));
    let first = json_of(&mut v, &doc);
    // Painting again reads the pyramid the view holds, it asks the app for nothing.
    assert_eq!(json_of(&mut v, &doc), first);
    assert_eq!(json_of(&mut v, &doc), first);
    // A live feed that did not change does not touch the panel.
    let doc = only(&[("slot_a.source", 1.0)]);
    let mut v = view_of(&doc);
    v.set_graintable_live(&key("gt"), &[0.3, 0.5]);
    let _ = json_of(&mut v, &doc);
    assert!(!v.needs_repaint());
    v.set_graintable_live(&key("gt"), &[0.3, 0.5]);
    assert!(!v.needs_repaint(), "the same peaks again change nothing");
    v.set_graintable_live(&key("gt"), &[0.3, 0.6]);
    assert!(v.needs_repaint());
}

#[test]
fn a_slot_that_is_off_dims_its_view() {
    let d = desc();
    let doc = only(&[("slot_b.engine", 0.0)]);
    let g = graintable_layout(d).graintable.unwrap();
    let dim = dimmed(&g, &doc.devices[0], d);
    assert!(dim.contains(&g.views[1]) && !dim.contains(&g.views[0]));
    let (doc2, mut v2) = setup(&[("slot_b.engine", 1.0)]);
    let dim = dimmed(&g, &doc2.devices[0], d);
    assert!(!dim.contains(&g.views[1]));
    let (doc, mut v) = setup(&[("slot_b.engine", 0.0)]);
    assert_ne!(json_of(&mut v, &doc), json_of(&mut v2, &doc2));
}

fn view_point(v: &RackView, slot: usize, at: f64) -> Point {
    let r = v.graintable_view_rect(&key("gt"), slot).expect("a view");
    // The press lands in the drawing (inside the frame's margin), `at` is 0..=1 across it.
    let inner = view_inner(r);
    Point::new(inner.x0 + at * inner.width(), inner.center().y)
}

#[test]
fn a_press_on_a_view_sets_the_position_and_a_drag_moves_it_as_one_undo_step() {
    let (mut document, mut v) = rig(&[]);
    let before = param(&document, "slot_a.position");
    let depth = document.undo_depth();
    let (from, path) = (
        view_point(&v, 0, 0.25),
        [
            view_point(&v, 0, 0.5),
            view_point(&v, 0, 0.75),
            view_point(&v, 0, 0.9),
        ],
    );
    let all = drag(&mut document, &mut v, from, &path);
    assert!(commands(&all).len() >= 4, "{all:?}");
    let after = param(&document, "slot_a.position");
    assert!((after - 0.9).abs() < 0.01, "{before} -> {after}");
    assert_eq!(
        document.undo_depth(),
        depth + 1,
        "one undo step for the drag"
    );
    assert_eq!(param(&document, "slot_b.position"), 0.0, "slot B untouched");
    document.undo();
    assert_eq!(param(&document, "slot_a.position"), before);
}

#[test]
fn a_press_alone_sets_the_position_where_it_lands_and_the_second_view_is_slot_b() {
    let (mut document, mut v) = rig(&[("slot_b.engine", 1.0)]);
    let at = view_point(&v, 1, 0.6);
    drag(&mut document, &mut v, at, &[]);
    let b = param(&document, "slot_b.position");
    assert!((b - 0.6).abs() < 0.01, "{b}");
    assert_eq!(param(&document, "slot_a.position"), 0.2);
}

#[test]
fn a_view_drag_on_a_table_picks_the_frame_and_a_slot_that_is_off_takes_no_press() {
    let (mut document, mut v) = rig(&[("slot_a.engine", 2.0), ("slot_b.engine", 0.0)]);
    let r = v.graintable_view_rect(&key("gt"), 0).unwrap();
    let track = view_track(r, ViewKind::Table(0));
    let p = |f: f64| Point::new(track.x0 + f * track.width(), track.center().y);
    drag(&mut document, &mut v, p(0.0), &[p(1.0)]);
    assert_eq!(param(&document, "slot_a.position"), 1.0);
    drag(&mut document, &mut v, p(0.5), &[]);
    assert!((param(&document, "slot_a.position") - 0.5).abs() < 0.002);
    // Slot B is off.
    let depth = document.undo_depth();
    let (from, to) = (view_point(&v, 1, 0.5), view_point(&v, 1, 0.8));
    let all = drag(&mut document, &mut v, from, &[to]);
    assert!(commands(&all).is_empty(), "{all:?}");
    assert_eq!(document.undo_depth(), depth);
}

#[test]
fn escape_puts_the_position_of_the_press_back() {
    let (mut document, mut v) = rig(&[]);
    let before = param(&document, "slot_a.position");
    let (a, b) = (view_point(&v, 0, 0.8), view_point(&v, 0, 0.9));
    send(&mut document, &mut v, &down(a));
    send(&mut document, &mut v, &mv(b));
    assert!(param(&document, "slot_a.position") > 0.85);
    send(
        &mut document,
        &mut v,
        &UiEvent::Key {
            key: Key::Escape,
            modifiers: Modifiers::NONE,
            pressed: true,
        },
    );
    send(&mut document, &mut v, &up(b));
    assert_eq!(param(&document, "slot_a.position"), before);
}

#[test]
fn the_view_has_a_tooltip_and_a_help_id_of_its_own() {
    let (_doc, v) = setup(&[]);
    let at = view_point(&v, 0, 0.5);
    let tip = v.help_at_with(at, false).expect("a tooltip");
    assert!(
        tip.text.contains("click or drag to set its position"),
        "{}",
        tip.text
    );
    assert_eq!(
        tip.id.map(|c| c.to_string()),
        Some("rack.graintable_view".to_string())
    );
    // The envelopes keep theirs.
    let env = v
        .graintable_point_center(&key("gt"), 0, EnvPoint::Decay)
        .unwrap();
    assert_eq!(
        v.help_at_with(env, false)
            .and_then(|h| h.id)
            .map(|c| c.to_string()),
        Some("rack.graintable_envelope".to_string())
    );
}
