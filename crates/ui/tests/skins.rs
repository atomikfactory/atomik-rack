//! The skinned panels: the same controls at the same places as the standard ones, the standard
//! look untouched, the back panel standard, the panel cache re-recorded and the same skin under
//! every theme. Pictures: `tests/skin_shots.rs`.

mod support;

use atomik_model::RackDoc;
use atomik_ui::autolayout::PLATE_X;
use atomik_ui::kurbo::{Affine, Rect, Shape};
use atomik_ui::rack::Flip;
use atomik_ui::skin::{panel_theme, skins_for};
use atomik_ui::{Align, Canvas, DisplayList, Op, RackView, SkinId, TextEngine, Theme};
use support::cpu::CpuCanvas;
use support::skin::{INSTRUMENTS, chosen, devices, feed};
use support::*;

/// Every instrument and effect with every skin it can wear (those `ATOMIK_SKIN_INSTRUMENT`
/// names, when it is set).
fn dressed() -> Vec<(&'static str, RackDoc, SkinId)> {
    chosen()
        .into_iter()
        .flat_map(|(id, doc)| {
            let type_id = doc.devices[0].type_id.clone();
            let skins: Vec<_> = skins_for(&type_id).collect();
            skins.into_iter().map(move |s| (id, doc.clone(), s))
        })
        .collect()
}

fn paint(v: &mut RackView, doc: &RackDoc) -> DisplayList {
    let mut list = DisplayList::new();
    v.paint(&mut list, doc, &registry());
    list
}

fn skinned(doc: &RackDoc, skin: Option<SkinId>) -> RackView {
    let mut v = view(doc, &registry());
    feed(&mut v);
    v.force_skin(skin);
    // The fed peaks are on the panel only once it is synced again.
    v.sync(doc, &registry());
    v
}

/// The texts of a paint right of the name plate, with where they are written.
fn control_texts(list: &DisplayList) -> Vec<(String, i64, i64)> {
    let plate_end = atomik_ui::autolayout::PLATE_X.1;
    list.ops()
        .iter()
        .filter_map(|op| match op {
            Op::Text(t) if t.pos.x > plate_end => Some((
                t.text.clone(),
                (t.pos.x * 10.0).round() as i64,
                (t.pos.y * 10.0).round() as i64,
            )),
            _ => None,
        })
        .collect()
}

#[test]
fn a_skinned_panel_has_the_same_controls_at_the_same_places() {
    let reg = registry();
    for (id, doc, skin) in dressed() {
        let mut std = skinned(&doc, None);
        let mut hw = skinned(&doc, Some(skin));
        let (a, b) = (paint(&mut std, &doc), paint(&mut hw, &doc));
        assert_ne!(a.to_json(), b.to_json(), "{id}: the skin draws");
        assert_eq!(std.device_rect(&key(id)), hw.device_rect(&key(id)));
        let desc = reg.descriptor(&doc.devices[0].type_id).expect("descriptor");
        for p in desc.params {
            assert_eq!(
                std.control_center(&key(id), p.key),
                hw.control_center(&key(id), p.key),
                "{id} {}",
                p.key
            );
        }
        // Every label, value and pad name is written where it was, and the skin never shows
        // less of it (its printed face is a size smaller, so it may show more).
        let (a_texts, b_texts) = (control_texts(&a), control_texts(&b));
        assert_eq!(a_texts.len(), b_texts.len(), "{id}");
        for ((s, sx, sy), (h, hx, hy)) in a_texts.iter().zip(&b_texts) {
            assert_eq!((sx, sy), (hx, hy), "{id} {s}");
            assert!(
                h == s || h.trim_end_matches('.').starts_with(s.trim_end_matches('.')),
                "{id}: {s} became {h}"
            );
            assert!(h.chars().count() >= s.chars().count(), "{id}: {s} / {h}");
        }
        println!(
            "{id} {skin:?}: {} ops standard, {} skinned",
            a.len(),
            b.len()
        );
    }
}

#[test]
fn taking_the_skin_off_draws_the_standard_panel_again() {
    for (id, doc, skin) in dressed() {
        let mut v = skinned(&doc, None);
        let before = paint(&mut v, &doc).to_json();
        let revisions = v.panel_revisions();
        v.force_skin(Some(skin));
        assert_ne!(paint(&mut v, &doc).to_json(), before, "{id}: stale panel");
        assert_ne!(v.panel_revisions(), revisions, "{id}");
        v.force_skin(None);
        assert_eq!(paint(&mut v, &doc).to_json(), before, "{id}");
    }
}

#[test]
fn a_device_without_the_skin_is_not_touched() {
    // The reference rack's mixer has no skin at all.
    let mut mixer = reference_doc();
    mixer.devices.retain(|d| d.key == key("mixer"));
    mixer.cables.clear();
    let docs = chosen()
        .into_iter()
        .map(|(_, doc)| doc)
        .chain(std::iter::once(mixer));
    for doc in docs {
        let type_id = &doc.devices[0].type_id;
        let mut std = skinned(&doc, None);
        let standard = paint(&mut std, &doc);
        let mut v = skinned(&doc, None);
        for skin in SkinId::ALL.into_iter().filter(|s| !s.fits(type_id)) {
            v.force_skin(Some(skin));
            assert_eq!(paint(&mut v, &doc), standard, "{type_id} {skin:?}");
        }
    }
}

#[test]
fn the_back_panel_stays_standard_folded_or_not() {
    for (id, mut doc, skin) in dressed() {
        for folded in [false, true] {
            doc.devices[0].folded = folded;
            let mut std = skinned(&doc, None);
            let mut hw = skinned(&doc, Some(skin));
            std.set_flip(Flip::Back);
            hw.set_flip(Flip::Back);
            assert_eq!(
                paint(&mut std, &doc).to_json(),
                paint(&mut hw, &doc).to_json(),
                "{id} folded={folded}"
            );
        }
    }
}

#[test]
fn a_folded_strip_wears_the_skin_and_keeps_its_name() {
    for (id, mut doc, skin) in dressed() {
        doc.devices[0].folded = true;
        let mut std = skinned(&doc, None);
        let mut hw = skinned(&doc, Some(skin));
        let (a, b) = (paint(&mut std, &doc), paint(&mut hw, &doc));
        assert_ne!(a.to_json(), b.to_json(), "{id}");
        // A shadowed name is written twice.
        let (mut plain, mut texts) = (a.texts(), b.texts());
        plain.dedup();
        texts.dedup();
        assert_eq!(plain, texts, "{id}");
    }
}

/// The colours of the texts inside the rectangle of device `id`.
fn text_colors(v: &mut RackView, doc: &RackDoc, id: &str) -> Vec<String> {
    let list = paint(v, doc);
    let r = v.device_rect(&key(id)).expect("device");
    let r = Rect::from_origin_size(v.rack_to_view(r.origin()), r.size());
    // Panels are recorded in their own coordinates: keep the ops between the device's
    // translation and its end.
    let start = list
        .ops()
        .iter()
        // A pure move: a part may turn or scale what it draws.
        .rposition(|op| {
            matches!(op, Op::PushTransform(t)
                if t.as_coeffs()[..4] == [1.0, 0.0, 0.0, 1.0] && t.translation().y > 0.0)
        })
        .expect("a device is translated");
    assert!(r.height() > 0.0);
    // Up to the end of the device's translation, over any transform inside it.
    let mut depth = 0u32;
    list.ops()[start..]
        .iter()
        .take_while(|op| {
            match op {
                Op::PushTransform(_) => depth += 1,
                Op::PopTransform => depth -= 1,
                _ => {}
            }
            depth > 0
        })
        .filter_map(|op| match op {
            Op::Text(t) => Some(format!("{} {:?}", t.text, t.color.to_rgba8())),
            _ => None,
        })
        .collect()
}

#[test]
fn a_skin_looks_the_same_under_every_theme() {
    for (id, doc, skin) in dressed() {
        let mut shown = [Theme::dark(), Theme::light(), Theme::synthwave()]
            .into_iter()
            .map(|theme| {
                let mut v = skinned(&doc, Some(skin));
                v.set_theme(theme);
                feed(&mut v);
                v.sync(&doc, &registry());
                text_colors(&mut v, &doc, id)
            });
        let first = shown.next().unwrap();
        assert!(!first.is_empty(), "{id}");
        for other in shown {
            assert_eq!(other, first, "{id}");
        }
    }
}

#[test]
fn the_user_colour_of_a_device_shows_on_its_plate() {
    for (id, mut doc, skin) in dressed() {
        doc.devices[0].color = Some([0x12, 0x9a, 0x34]);
        let mut hw = skinned(&doc, Some(skin));
        assert!(paint(&mut hw, &doc).to_json().contains("#129a34ff"), "{id}");
    }
}

/// The narrowest gap between two control labels on one line of a panel, measured with the real
/// font, and the two labels. Control labels are the centred texts of a size in `sizes` and `weight`.
fn tightest_labels(
    list: &DisplayList,
    sizes: std::ops::RangeInclusive<f32>,
    weight: u16,
) -> (f64, String, String) {
    let mut engine = TextEngine::new();
    let mut lines: std::collections::BTreeMap<i64, Vec<(f64, f64, &str)>> = Default::default();
    for op in list.ops() {
        let Op::Text(t) = op else { continue };
        if t.align == Align::Center && t.weight == weight && sizes.contains(&t.size) {
            let w = f64::from(engine.measure(t));
            lines.entry(t.pos.y.round() as i64).or_default().push((
                t.pos.x - w / 2.0,
                t.pos.x + w / 2.0,
                t.text.as_str(),
            ));
        }
    }
    let mut tightest = (f64::MAX, String::new(), String::new());
    for line in lines.values_mut() {
        line.sort_by(|a, b| a.0.total_cmp(&b.0));
        for pair in line.windows(2) {
            let gap = pair[1].0 - pair[0].1;
            if gap < tightest.0 {
                tightest = (gap, pair[0].2.to_string(), pair[1].2.to_string());
            }
        }
    }
    tightest
}

/// Bold labels are wider than the standard ones, and by how much differs per platform font: two on
/// the same line still keep apart, because the font engine fits a label to its cell.
#[test]
fn neighbouring_labels_of_a_skin_do_not_touch() {
    for (id, doc, skin) in dressed() {
        let std = tightest_labels(&paint(&mut skinned(&doc, None), &doc), 8.5..=8.5, 400);
        let hw = tightest_labels(&paint(&mut skinned(&doc, Some(skin)), &doc), 8.0..=8.0, 600);
        println!("{id}: tightest labels {std:?} standard, {hw:?} skinned");
        // An effect may have no two labels side by side; an instrument always has.
        assert!(hw.0 < f64::MAX || !INSTRUMENTS.contains(&id), "{id}");
        assert!(hw.0 >= 0.9, "{id}: {hw:?}");
    }
}

#[test]
fn the_skin_saved_in_the_song_is_the_one_drawn() {
    let reg = registry();
    for (id, doc, skin) in dressed() {
        let want = paint(&mut skinned(&doc, Some(skin)), &doc).to_json();
        // Changed while the view is open, as the menu and undo do it.
        let mut v = skinned(&doc, None);
        let standard = paint(&mut v, &doc).to_json();
        let mut worn = doc.clone();
        worn.devices[0].skin = skin.id().into();
        v.sync(&worn, &reg);
        assert_eq!(paint(&mut v, &worn).to_json(), want, "{id} {skin:?}");
        v.sync(&doc, &reg);
        assert_eq!(paint(&mut v, &doc).to_json(), standard, "{id} {skin:?}");
        // An id this version does not know draws the standard panel.
        worn.devices[0].skin = "from-the-future".into();
        v.sync(&worn, &reg);
        assert_eq!(paint(&mut v, &worn).to_json(), standard, "{id}");
    }
}

/// A skin costs little more to record than the standard panel.
#[test]
fn a_skin_draws_at_most_1_6_times_the_ops_of_the_standard_panel() {
    for (id, doc, skin) in dressed() {
        let std = paint(&mut skinned(&doc, None), &doc).len();
        let worn = paint(&mut skinned(&doc, Some(skin)), &doc).len();
        assert!(
            worn * 10 <= std * 16,
            "{id} {skin:?}: {worn} ops against {std}"
        );
    }
}

/// The name of an instrument on its plate is cut no more than on the standard panel.
#[test]
fn a_skin_does_not_cut_the_name_shorter() {
    // What is written of the device's name on its plate (not the patch name under it).
    let written = |list: &DisplayList, name: &str| -> usize {
        let mut parts: Vec<String> = list
            .ops()
            .iter()
            .filter_map(|op| match op {
                Op::Text(t) if t.pos.x < PLATE_X.1 => {
                    let part = t.text.trim_end_matches('.');
                    (!part.is_empty() && name.contains(part)).then(|| part.to_string())
                }
                _ => None,
            })
            .collect();
        // A shadowed name is written twice.
        parts.dedup();
        parts
            .iter()
            .flat_map(|p| p.chars())
            .filter(|c| *c != ' ')
            .count()
    };
    for (id, doc, skin) in dressed() {
        let name = &doc.devices[0].name;
        let std = written(&paint(&mut skinned(&doc, None), &doc), name);
        let worn = written(&paint(&mut skinned(&doc, Some(skin)), &doc), name);
        assert!(worn >= std, "{id} {skin:?}: {worn} letters against {std}");
    }
}

/// The picture of a skin is clipped to its place in the name column.
#[test]
fn a_picture_stays_inside_its_area() {
    for (id, doc, skin) in dressed() {
        let type_id = doc.devices[0].type_id.clone();
        let (theme, _) = panel_theme(skin, &type_id, None).expect("skinned");
        if theme.skin.expect("style").picture.is_none() {
            continue;
        }
        let list = paint(&mut skinned(&doc, Some(skin)), &doc);
        let inside = list.ops().iter().any(|op| match op {
            Op::PushClip(shape) => {
                let r = shape.to_path().bounding_box();
                (r.x0 - PLATE_X.0).abs() < 1e-6 && (r.x1 - PLATE_X.1).abs() < 1e-6 && r.y0 >= 96.0
            }
            _ => false,
        });
        assert!(inside, "{id} {skin:?}: no picture drawn in the name column");
    }
}

/// The share of the pixels behind a text that may be less legible than required: the edge of a
/// window, a tick or a knob that grazes its box.
const GRAZED: f64 = 0.06;

fn luminance(rgb: [f64; 3]) -> f64 {
    let [r, g, b] = rgb.map(|v| {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// The contrast of `ink` with what is under `area` (view coordinates) once `under` is drawn:
/// the value all but [`GRAZED`] of the pixels reach.
fn contrast_over(engine: &mut TextEngine, under: &[Op], area: Rect, ink: [f64; 3]) -> f64 {
    const SCALE: f64 = 2.0;
    let (w, h) = (
        (area.width() * SCALE).ceil().max(1.0) as u16,
        (area.height() * SCALE).ceil().max(1.0) as u16,
    );
    let mut c = CpuCanvas::new(w, h, engine);
    c.push_transform(Affine::scale(SCALE) * Affine::translate(-area.origin().to_vec2()));
    let mut at = vec![Affine::IDENTITY];
    let near = |at: &[Affine], shape: Rect, grow: f64| {
        let r = at
            .last()
            .unwrap()
            .transform_rect_bbox(shape.inflate(grow, grow));
        r.x0 < area.x1 && r.x1 > area.x0 && r.y0 < area.y1 && r.y1 > area.y0
    };
    for op in under {
        match op {
            Op::Fill { shape, brush } => {
                if near(&at, shape.to_path().bounding_box(), 0.0) {
                    c.fill(shape, brush);
                }
            }
            Op::Stroke {
                shape,
                stroke,
                brush,
            } => {
                if near(&at, shape.to_path().bounding_box(), stroke.width) {
                    c.stroke(shape, stroke, brush);
                }
            }
            Op::PushClip(shape) => c.push_clip(shape),
            Op::PopClip => c.pop_clip(),
            Op::PushTransform(t) => {
                let top = *at.last().unwrap();
                at.push(top * *t);
                c.push_transform(*t);
            }
            Op::PopTransform => {
                at.pop();
                c.pop_transform();
            }
            Op::Text(_) => {}
        }
    }
    // Close what is still open where the text is.
    for op in open_ops(under).iter().rev() {
        match op {
            Op::PushClip(_) => c.pop_clip(),
            _ => c.pop_transform(),
        }
    }
    c.pop_transform();
    let pixels = c.finish();
    let ink = luminance(ink);
    let mut all: Vec<f64> = pixels
        .data_as_u8_slice()
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| {
            let under = luminance([p[0], p[1], p[2]].map(|v| f64::from(v) / 255.0));
            (ink.max(under) + 0.05) / (ink.min(under) + 0.05)
        })
        .collect();
    all.sort_by(f64::total_cmp);
    all[(all.len() as f64 * GRAZED) as usize]
}

/// The clips and transforms of `ops` that are not popped yet.
fn open_ops(ops: &[Op]) -> Vec<&Op> {
    let mut open = Vec::new();
    for op in ops {
        match op {
            Op::PushClip(_) | Op::PushTransform(_) => open.push(op),
            Op::PopClip | Op::PopTransform => {
                open.pop();
            }
            _ => {}
        }
    }
    open
}

/// Every text of every skin of the devices in `group`, against the worst of what is painted
/// behind it: the gradient, the material, the picture, the window. A text drawn dimmed (alpha
/// below 1) is meant to recede. One test per group, so that cargo runs them side by side.
fn texts_read_on_what_is_behind_them(group: &[&str]) {
    let mut engine = TextEngine::new();
    let mut bad = Vec::new();
    for (id, mut doc, skin) in dressed().into_iter().filter(|d| group.contains(&d.0)) {
        for folded in [false, true] {
            doc.devices[0].folded = folded;
            let mut v = skinned(&doc, Some(skin));
            let list = paint(&mut v, &doc);
            let device = v.device_rect(&key(id)).expect("device");
            let device =
                Rect::from_origin_size(v.rack_to_view(device.origin()), device.size() * v.zoom());
            let ops = list.ops();
            let mut at = vec![Affine::IDENTITY];
            // The bounds of the clips in force, in view coordinates.
            let mut clips: Vec<Rect> = Vec::new();
            for (i, op) in ops.iter().enumerate() {
                match op {
                    Op::PushClip(shape) => {
                        let r = at
                            .last()
                            .unwrap()
                            .transform_rect_bbox(shape.to_path().bounding_box());
                        clips.push(clips.last().map_or(r, |c| c.intersect(r)));
                    }
                    Op::PopClip => {
                        clips.pop();
                    }
                    Op::PushTransform(t) => at.push(*at.last().unwrap() * *t),
                    Op::PopTransform => {
                        at.pop();
                    }
                    Op::Text(t) => {
                        let [r, g, b, a] = t.color.components.map(f64::from);
                        // The offset shadow of a name is written first, then the name.
                        let shadow =
                            matches!(ops.get(i + 1), Some(Op::Text(n)) if n.text == t.text);
                        // The one-letter tag of an envelope handle sits on its own handle and
                        // curve, on the standard panel too.
                        let handle = t.size <= 6.5 && t.text.chars().count() == 1;
                        if a < 1.0 || shadow || handle || t.text.trim().is_empty() {
                            continue;
                        }
                        let w = f64::from(engine.measure(t));
                        let size = f64::from(t.size);
                        let x = match t.align {
                            Align::Center => t.pos.x - w / 2.0,
                            Align::End => t.pos.x - w,
                            _ => t.pos.x,
                        };
                        let area = at.last().unwrap().transform_rect_bbox(Rect::new(
                            x,
                            t.pos.y - 0.72 * size,
                            x + w,
                            t.pos.y,
                        ));
                        // A text clipped away is not there to be read.
                        let hidden = clips.last().is_some_and(|c| !c.contains(area.center()));
                        if hidden || !device.contains(area.center()) {
                            continue;
                        }
                        let c = contrast_over(&mut engine, &ops[..i], area, [r, g, b]);
                        if c < 4.5 {
                            bad.push(format!(
                                "{id} {} folded={folded}: '{}' at {:.0},{:.0} is {c:.2}",
                                skin.id(),
                                t.text,
                                t.pos.x,
                                t.pos.y
                            ));
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// The devices of each contrast test: the instruments, then the effects by the lanes of their
/// line-up.
const GROUPS: [&[&str]; 6] = [
    &INSTRUMENTS,
    &[
        "autofilter",
        "envfilter",
        "gatedfilter",
        "modulation",
        "ensemble",
        "rotary",
        "vocoder",
        "pitchshift",
    ],
    &[
        "reverb",
        "spacereverb",
        "convolver",
        "echo",
        "delay",
        "pitchcorrect",
        "headphone",
        "gaintool",
    ],
    &[
        "compressor",
        "dynamics",
        "gate",
        "duck",
        "deesser",
        "transient",
        "clipper",
        "bassamp",
    ],
    &[
        "distortion",
        "saturation",
        "character",
        "crusher",
        "guitaramp",
        "mastering",
    ],
    &[
        "eq",
        "dyneq",
        "stereotool",
        "spectrum",
        "phase",
        "loudness",
        "tonal",
        "tuner",
    ],
];

#[test]
fn every_device_is_in_one_contrast_group() {
    let grouped: Vec<_> = GROUPS.iter().flat_map(|g| g.iter().copied()).collect();
    let all: Vec<_> = devices().into_iter().map(|d| d.0).collect();
    assert_eq!(grouped, all);
}

#[test]
fn the_texts_of_the_instrument_skins_read() {
    texts_read_on_what_is_behind_them(GROUPS[0]);
}

#[test]
fn the_texts_of_the_modulation_and_filter_skins_read() {
    texts_read_on_what_is_behind_them(GROUPS[1]);
}

#[test]
fn the_texts_of_the_space_and_utility_skins_read() {
    texts_read_on_what_is_behind_them(GROUPS[2]);
}

#[test]
fn the_texts_of_the_dynamics_skins_read() {
    texts_read_on_what_is_behind_them(GROUPS[3]);
}

#[test]
fn the_texts_of_the_colour_skins_read() {
    texts_read_on_what_is_behind_them(GROUPS[4]);
}

#[test]
fn the_texts_of_the_equaliser_and_meter_skins_read() {
    texts_read_on_what_is_behind_them(GROUPS[5]);
}
