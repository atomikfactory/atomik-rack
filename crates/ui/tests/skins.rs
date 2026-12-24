//! The skinned panels: the same controls at the same places as the standard ones, the standard
//! look untouched, the back panel standard, the panel cache re-recorded and the same skin under
//! every theme. Pictures: `tests/skin_shots.rs`.

mod support;

use atomik_model::RackDoc;
use atomik_ui::kurbo::Rect;
use atomik_ui::rack::Flip;
use atomik_ui::skin::skins_for;
use atomik_ui::{Align, DisplayList, Op, RackView, SkinId, TextEngine, Theme};
use support::skin::{bass, drums, organ};
use support::*;

fn devices() -> [(&'static str, RackDoc); 3] {
    [bass(), organ(), drums()]
}

/// Every device with every skin it can wear.
fn dressed() -> Vec<(&'static str, RackDoc, SkinId)> {
    devices()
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
    v.force_skin(skin);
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
    for skin in SkinId::ALL {
        let mut docs = vec![reference_doc()];
        docs.extend(
            devices()
                .into_iter()
                .map(|(_, doc)| doc)
                .filter(|d| !skin.fits(&d.devices[0].type_id)),
        );
        for doc in docs {
            let mut std = skinned(&doc, None);
            let mut hw = skinned(&doc, Some(skin));
            assert_eq!(paint(&mut std, &doc), paint(&mut hw, &doc), "{skin:?}");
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
        .rposition(|op| matches!(op, Op::PushTransform(t) if t.translation().y > 0.0))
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
                v.sync(&doc, &registry());
                text_colors(&mut v, &doc, id)
            });
        let first = shown.next().unwrap();
        assert!(!first.is_empty(), "{id}");
        assert!(shown.all(|c| c == first), "{id}");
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
        assert!(hw.0 < f64::MAX, "{id}");
        assert!(hw.0 >= 0.9, "{id}: {hw:?}");
    }
}

#[test]
fn the_skin_saved_in_the_song_is_the_one_drawn() {
    let reg = registry();
    for (id, doc, skin) in dressed() {
        let want = paint(&mut skinned(&doc, Some(skin)), &doc).to_json();
        // Changed while the view is open, as the menu and undo do it.
        let mut v = view(&doc, &reg);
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
