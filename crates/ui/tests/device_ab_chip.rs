//! The A/B chip on the name plate of a built-in device: it only exists while the app says the
//! device holds two settings slots (a plate that is not comparing is drawn and hit as it always
//! was), it shows the live slot, it sits inside the plate clear of the fold chevron, the BYPASS
//! switch and the patch strip, and a press on it selects the device and asks for a switch.

mod support;

use atomik_device_sdk::RACK_UNIT;
use atomik_model::{Command, Document};
use atomik_ui::kurbo::{Circle, Rect, Shape};
use atomik_ui::paint::{
    ab_chip_rect, bypass_button_rect, fold_button_center, has_ab_chip, patch_strip, plate_rect,
};
use atomik_ui::{AbRequest, AbSide, PatchOp, RackView, UiAction};
use support::*;

fn one_device(type_id: &str) -> Document {
    let mut doc = reference_doc();
    doc.devices.clear();
    doc.cables.clear();
    let mut d = Document::new(doc);
    d.apply(
        Command::AddDevice {
            index: 0,
            type_id: type_id.to_string(),
            key: Some(key("d")),
        },
        &registry(),
    )
    .unwrap();
    d
}

fn overlaps(a: &Rect, b: &Rect) -> bool {
    a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1
}

fn texts(v: &mut RackView, d: &Document) -> Vec<String> {
    let mut list = atomik_ui::DisplayList::new();
    v.paint(&mut list, d.doc(), &registry());
    list.texts().iter().map(|t| (*t).to_string()).collect()
}

#[test]
fn a_plate_that_is_not_comparing_has_no_chip() {
    let d = one_device("atomik.stereo-delay");
    let mut v = plain_view(d.doc(), &registry());
    assert_eq!(v.ab_side(&key("d")), None);
    assert!(v.ab_chip_rect(&key("d")).is_none());
    assert!(!has_ab_chip(d.doc().device(&key("d")), false, None));
    let t = texts(&mut v, &d);
    assert!(!t.iter().any(|s| s == "A" || s == "B"), "{t:?}");
}

#[test]
fn the_chip_shows_the_live_slot_and_goes_when_the_slots_do() {
    let d = one_device("atomik.stereo-delay");
    let mut v = plain_view(d.doc(), &registry());
    v.set_ab(&key("d"), Some(AbSide::B));
    assert_eq!(v.ab_side(&key("d")), Some(AbSide::B));
    assert!(v.ab_chip_rect(&key("d")).is_some());
    let t = texts(&mut v, &d);
    assert!(t.iter().any(|s| s == "B"), "{t:?}");
    v.set_ab(&key("d"), Some(AbSide::A));
    let t = texts(&mut v, &d);
    assert!(
        t.iter().any(|s| s == "A") && !t.iter().any(|s| s == "B"),
        "{t:?}"
    );
    v.set_ab(&key("d"), None);
    assert!(v.ab_chip_rect(&key("d")).is_none());
    let t = texts(&mut v, &d);
    assert!(!t.iter().any(|s| s == "A" || s == "B"), "{t:?}");
}

#[test]
fn the_chip_fits_the_plate_and_leaves_the_other_widgets_alone() {
    for units in 1..=4u32 {
        let height = f64::from(RACK_UNIT) * f64::from(units);
        let chip = ab_chip_rect(height);
        let plate = plate_rect(height, false);
        assert!(
            chip.x0 >= plate.x0
                && chip.x1 <= plate.x1
                && chip.y0 >= plate.y0
                && chip.y1 <= plate.y1,
            "inside the plate at {units} units"
        );
        let strip = patch_strip(height);
        for part in [strip.prev, strip.name, strip.next, strip.save] {
            assert!(!overlaps(&chip, &part), "clear of the patch strip");
        }
        assert!(
            !overlaps(&chip, &bypass_button_rect(height, false)),
            "clear of BYPASS"
        );
        let chevron = Circle::new(fold_button_center(height, false), 7.0).bounding_box();
        assert!(!overlaps(&chip, &chevron), "clear of the fold chevron");
    }
}

#[test]
fn a_press_on_the_chip_selects_the_device_and_asks_for_a_switch() {
    let d = one_device("atomik.stereo-delay");
    let reg = registry();
    let mut v = plain_view(d.doc(), &reg);
    v.set_ab(&key("d"), Some(AbSide::A));
    let at = v.ab_chip_rect(&key("d")).unwrap().center();
    let acts = v.handle(&down(at), d.doc(), &reg);
    let _ = v.handle(&up(at), d.doc(), &reg);
    assert!(
        acts.contains(&UiAction::DeviceAb {
            device: key("d"),
            request: AbRequest::Toggle
        }),
        "{acts:?}"
    );
    assert!(
        acts.iter()
            .any(|a| matches!(a, UiAction::Select(_) | UiAction::SelectMany { .. })),
        "the press selects the device"
    );
    assert!(commands(&acts).is_empty(), "a press edits nothing itself");
    // The patch strip keeps working.
    let at = v.patch_strip_center(&key("d"), PatchOp::Next).unwrap();
    let acts = v.handle(&down(at), d.doc(), &reg);
    assert!(acts.contains(&UiAction::DevicePatch {
        device: key("d"),
        op: PatchOp::Next
    }));
}

#[test]
fn the_tooltip_names_the_live_slot() {
    let d = one_device("atomik.stereo-delay");
    let reg = registry();
    let mut v = plain_view(d.doc(), &reg);
    v.set_ab(&key("d"), Some(AbSide::A));
    let at = v.ab_chip_rect(&key("d")).unwrap().center();
    let _ = v.handle(&mv(at), d.doc(), &reg);
    assert_eq!(
        v.tooltip().as_deref(),
        Some("Settings A are live. Click to compare with settings B")
    );
    v.set_ab(&key("d"), Some(AbSide::B));
    let _ = v.handle(&mv(at), d.doc(), &reg);
    assert_eq!(
        v.tooltip().as_deref(),
        Some("Settings B are live. Click to go back to settings A")
    );
}

#[test]
fn a_folded_plate_has_no_chip() {
    let d = one_device("atomik.stereo-delay");
    let mut doc = d.doc().clone();
    doc.devices[0].folded = true;
    let mut v = plain_view(&doc, &registry());
    v.set_ab(&key("d"), Some(AbSide::B));
    assert!(v.ab_chip_rect(&key("d")).is_none());
}
