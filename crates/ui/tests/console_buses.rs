//! Output buses in the console view: bus strips between the channels and the master, the output
//! selector of every strip, rename, the bus context menu, reordering, selection, meters and solo.

mod support;

use atomik_model::console::OutputDest;
use atomik_model::{Command, ConsoleCommand, RackDoc};
use atomik_ui::kurbo::{Point, Vec2};
use atomik_ui::{
    ChannelMeters, ConsoleView, DisplayList, Key, MeterKind, Modifiers, PointerButton, UiAction,
    UiEvent,
};
use support::console::*;
use support::starter;
use support::*;

fn setup() -> (RackDoc, atomik_device_sdk::Registry, ConsoleView) {
    let (doc, reg) = (bus_doc(), console_registry());
    let v = console_view(&doc, &reg);
    (doc, reg, v)
}

fn click(
    v: &mut ConsoleView,
    doc: &RackDoc,
    reg: &atomik_device_sdk::Registry,
    p: Point,
) -> Vec<UiAction> {
    let mut a = v.handle(&down(p), doc, reg);
    a.extend(v.handle(&up(p), doc, reg));
    a
}

fn click_with(
    v: &mut ConsoleView,
    doc: &RackDoc,
    reg: &atomik_device_sdk::Registry,
    p: Point,
    modifiers: Modifiers,
) -> Vec<UiAction> {
    let mut a = v.handle(
        &UiEvent::PointerDown {
            pos: p,
            button: PointerButton::Primary,
            modifiers,
            clicks: 1,
        },
        doc,
        reg,
    );
    a.extend(v.handle(
        &UiEvent::PointerUp {
            pos: p,
            button: PointerButton::Primary,
            modifiers,
        },
        doc,
        reg,
    ));
    a
}

fn click_name(v: &mut ConsoleView, doc: &RackDoc, reg: &atomik_device_sdk::Registry, strip: &str) {
    let p = v.name_center(&key(strip)).unwrap();
    click(v, doc, reg, p);
}

fn click_name_with(
    v: &mut ConsoleView,
    doc: &RackDoc,
    reg: &atomik_device_sdk::Registry,
    strip: &str,
    modifiers: Modifiers,
) {
    let p = v.name_center(&key(strip)).unwrap();
    click_with(v, doc, reg, p, modifiers);
}

fn key_event(key: Key) -> UiEvent {
    UiEvent::Key {
        key,
        modifiers: Modifiers::NONE,
        pressed: true,
    }
}

fn type_text(v: &mut ConsoleView, doc: &RackDoc, reg: &atomik_device_sdk::Registry, text: &str) {
    for c in text.chars() {
        v.handle(&key_event(Key::Char(c)), doc, reg);
    }
}

fn console_cmds(actions: &[UiAction]) -> Vec<ConsoleCommand> {
    commands(actions)
        .into_iter()
        .filter_map(|c| match c {
            Command::Console(c) => Some(c),
            _ => None,
        })
        .collect()
}

fn pick(
    v: &mut ConsoleView,
    doc: &RackDoc,
    reg: &atomik_device_sdk::Registry,
    text: &str,
) -> Vec<UiAction> {
    let i = v
        .menu_items()
        .iter()
        .position(|t| t == text)
        .unwrap_or_else(|| panic!("no menu row {text:?} in {:?}", v.menu_items()));
    let p = v.menu_row_center(i).unwrap();
    click(v, doc, reg, p)
}

fn open_output(v: &mut ConsoleView, doc: &RackDoc, reg: &atomik_device_sdk::Registry, strip: &str) {
    let p = v.output_center(&key(strip)).expect("selector shown");
    assert!(click(v, doc, reg, p).is_empty(), "opening emits nothing");
    assert!(!v.menu_items().is_empty());
}

fn name_at(v: &ConsoleView, strip: &str) -> Point {
    v.name_center(&key(strip)).unwrap()
}

// ---------------------------------------------------------------- strips

#[test]
fn bus_strips_follow_the_channels_in_console_order_with_the_add_channel_slot_between() {
    let (doc, reg, mut v) = setup();
    assert_eq!(
        v.strip_keys(),
        [
            key("ch-bass"),
            key("ch-lead"),
            key("ch-keys"),
            key("bus"),
            key("bus-2")
        ]
    );
    let keys = v.strip_rect(&key("ch-keys")).unwrap();
    let bus = v.strip_rect(&key("bus")).unwrap();
    let bus2 = v.strip_rect(&key("bus-2")).unwrap();
    assert!(
        bus.x0 >= keys.x1 + keys.width(),
        "the placeholder slot sits between"
    );
    assert!(bus2.x0 > bus.x1 - 1e-9);
    assert!(bus2.x1 <= v.bounds().x1, "the master stays to the right");
    let mut dl = DisplayList::new();
    v.paint(&mut dl, &doc, &reg);
    let texts = dl.texts();
    for t in [
        "Drums",
        "Synths",
        "BUS 1",
        "BUS 2",
        "CH 3",
        "MASTER",
        "ADD CHANNEL",
    ] {
        assert!(texts.contains(&t), "missing {t:?} in {texts:?}");
    }
}

#[test]
fn a_bus_strip_is_a_full_channel_strip() {
    let (_doc, _reg, v) = setup();
    for param in [
        "fader",
        "pan",
        "mute",
        "solo",
        "comp.on",
        "eq.on",
        "send1.level",
        "input.gain",
    ] {
        let at = |s: &str| v.control_center(&key(s), param).is_some();
        assert_eq!(at("bus"), at("ch-bass"), "{param}");
    }
    assert!(v.control_center(&key("bus"), "fader").is_some());
}

#[test]
fn mute_and_solo_buttons_of_a_bus_set_its_params() {
    let (doc, reg, mut v) = setup();
    let p = v.control_center(&key("bus"), "mute").unwrap();
    let a = click(&mut v, &doc, &reg, p);
    assert_eq!(
        commands(&a),
        [Command::SetParam {
            key: key("bus"),
            param: "mute".into(),
            value: 1.0,
            merge: None
        }]
    );
    let p = v.control_center(&key("bus-2"), "solo").unwrap();
    let a = click(&mut v, &doc, &reg, p);
    assert_eq!(
        commands(&a),
        [Command::SetParam {
            key: key("bus-2"),
            param: "solo".into(),
            value: 1.0,
            merge: None
        }]
    );
}

#[test]
fn the_solo_of_a_channel_keeps_the_buses_on_its_path_audible() {
    let (_doc, _reg, v) = setup();
    // ch-keys is soloed; it plays into bus-2, which plays into bus.
    assert!(!v.solo_silenced(&key("ch-keys")));
    assert!(!v.solo_silenced(&key("bus-2")));
    assert!(!v.solo_silenced(&key("bus")));
    assert!(v.solo_silenced(&key("ch-bass")));
    assert!(v.solo_silenced(&key("ch-lead")));
}

#[test]
fn a_bus_solo_counts_for_the_other_strips_and_blocks_its_own_mute() {
    let (mut doc, reg, _v) = setup();
    for d in &mut doc.devices {
        if d.key == key("ch-keys") {
            d.params.remove("solo");
        }
        if d.key == key("bus-2") {
            d.params.insert("solo".into(), 1.0);
        }
    }
    let v = console_view(&doc, &reg);
    assert!(
        !v.mute_enabled(&key("bus-2")),
        "a soloed strip's mute is off"
    );
    assert!(!v.solo_silenced(&key("ch-keys")), "feeds the soloed bus");
    assert!(
        !v.solo_silenced(&key("bus")),
        "the soloed bus plays into it"
    );
    assert!(v.solo_silenced(&key("ch-lead")));
}

#[test]
fn buses_take_meter_readings_like_channels() {
    let (_doc, _reg, mut v) = setup();
    let m = ChannelMeters {
        out_peak_l: 0.5,
        out_peak_r: 0.5,
        ..ChannelMeters::SILENT
    };
    v.set_meters(&[(key("bus"), m), (key("nope"), m)]);
    v.set_frame_time(0.0);
    v.set_frame_time(0.1);
    assert!(v.meter(&key("bus")).is_some());
    assert!(v.meter(&key("nope")).is_none());
}

#[test]
fn a_bus_shows_its_latency_readout() {
    let (doc, reg, mut v) = setup();
    v.set_latency_readouts(&[(key("bus"), 256)]);
    let mut dl = DisplayList::new();
    v.paint(&mut dl, &doc, &reg);
    assert!(dl.texts().contains(&"lat 256"), "{:?}", dl.texts());
}

// ---------------------------------------------------------------- output selector

#[test]
fn every_strip_shows_where_its_output_goes() {
    let (_doc, _reg, v) = setup();
    let text = |s: &str| v.output_text(&key(s)).unwrap();
    assert_eq!(text("ch-bass"), "Audio I/O 3+4");
    assert_eq!(text("ch-lead"), "Bus Drums");
    assert_eq!(text("ch-keys"), "Bus Synths");
    assert_eq!(text("bus-2"), "Bus Drums");
    assert_eq!(text("bus"), "Master");
}

#[test]
fn a_selector_shows_the_colour_of_the_bus_it_plays_into() {
    let (mut doc, reg, _v) = setup();
    let cable_cv = {
        let v = console_view(&doc, &reg);
        // Both buses have no colour of their own: the default one.
        let a = v.output_swatch(&key("ch-lead")).expect("routed to a bus");
        assert_eq!(v.output_swatch(&key("ch-keys")), Some(a));
        assert_eq!(
            v.output_swatch(&key("bus")),
            None,
            "this bus plays into the master"
        );
        a
    };
    let drums = doc
        .devices
        .iter_mut()
        .find(|d| d.key == key("bus"))
        .unwrap();
    drums.color = Some([0x10, 0xa0, 0x40]);
    let mut v = console_view(&doc, &reg);
    let green = atomik_ui::peniko::Color::from_rgb8(0x10, 0xa0, 0x40);
    assert_eq!(v.output_swatch(&key("ch-lead")), Some(green));
    assert_eq!(v.output_swatch(&key("ch-keys")), Some(cable_cv));
    assert_eq!(
        v.output_swatch(&key("bus-2")),
        Some(green),
        "Synths plays into Drums"
    );
    // The menu rows of the buses carry their colours; the others none.
    open_output(&mut v, &doc, &reg, "ch-keys");
    let items = v.menu_items();
    let swatches = v.menu_swatches();
    assert_eq!(items.len(), swatches.len());
    let at = items
        .iter()
        .position(|t| t == "Drums")
        .expect("a Drums row");
    assert_eq!(swatches[at], Some(green));
    let master = items.iter().position(|t| t == "Master").unwrap();
    assert_eq!(swatches[master], None);
}

#[test]
fn a_click_on_a_bus_colour_band_asks_for_its_colour() {
    let (doc, reg, mut v) = setup();
    let band = v
        .colour_plate_center(&key("bus-2"))
        .expect("a bus has a plate");
    let a = click(&mut v, &doc, &reg, band);
    assert!(
        a.iter().any(|x| matches!(
            x,
            UiAction::PickColor(atomik_ui::ColorTarget::Devices(d)) if d == &[key("bus-2")]
        )),
        "{a:?}"
    );
}

#[test]
fn a_hand_cabled_or_unrouted_output_reads_as_such() {
    let (mut doc, reg, _v) = setup();
    doc.cables.retain(|c| c.from.device != key("ch-lead"));
    let v = console_view(&doc, &reg);
    assert_eq!(v.output_text(&key("ch-lead")).unwrap(), "none");
    doc.cables
        .push(cable(("ch-lead", "out_l"), ("delay", "in_l")));
    let v = console_view(&doc, &reg);
    assert_eq!(v.output_text(&key("ch-lead")).unwrap(), "Custom");
}

#[test]
fn the_selector_lists_master_buses_audio_io_pairs_and_new_bus() {
    let (doc, reg, mut v) = setup();
    open_output(&mut v, &doc, &reg, "ch-lead");
    let items = v.menu_items();
    assert_eq!(
        items,
        [
            "Master",
            "Drums",
            "Synths",
            "Audio I/O 1+2 (the master)",
            "Audio I/O 3+4 (in use by Bass)",
            "Audio I/O 5+6 and up: raise Outputs in Audio settings",
            "New bus...",
        ]
    );
    let enabled: Vec<bool> = (0..items.len()).map(|i| v.menu_enabled(i)).collect();
    assert_eq!(enabled, [true, true, true, false, false, false, true]);
}

#[test]
fn a_bus_selector_leaves_out_the_buses_that_would_loop() {
    let (doc, reg, mut v) = setup();
    // bus-2 plays into bus: bus cannot go to bus-2 (and not to itself).
    open_output(&mut v, &doc, &reg, "bus");
    let items = v.menu_items();
    assert_eq!(items[0], "Master");
    assert!(
        !items.iter().any(|i| i == "Drums" || i == "Synths"),
        "{items:?}"
    );
    // bus-2 may go to bus (it does) but not to itself.
    let mut v = console_view(&doc, &reg);
    open_output(&mut v, &doc, &reg, "bus-2");
    let items = v.menu_items();
    assert!(items.contains(&"Drums".to_string()));
    assert!(!items.contains(&"Synths".to_string()));
}

#[test]
fn a_strip_keeps_its_own_audio_io_pair_selectable() {
    let (doc, reg, mut v) = setup();
    open_output(&mut v, &doc, &reg, "ch-bass");
    let items = v.menu_items();
    let i = items
        .iter()
        .position(|t| t == "Audio I/O 3+4")
        .expect("own pair");
    assert!(v.menu_enabled(i));
}

#[test]
fn picking_a_destination_emits_set_output() {
    let (doc, reg, mut v) = setup();
    open_output(&mut v, &doc, &reg, "ch-lead");
    let a = pick(&mut v, &doc, &reg, "Master");
    assert_eq!(
        console_cmds(&a),
        [ConsoleCommand::SetOutput {
            strip: key("ch-lead"),
            dest: OutputDest::Master
        }]
    );
    assert!(v.menu_items().is_empty(), "the menu closed");
    open_output(&mut v, &doc, &reg, "ch-lead");
    let a = pick(&mut v, &doc, &reg, "Synths");
    assert_eq!(
        console_cmds(&a),
        [ConsoleCommand::SetOutput {
            strip: key("ch-lead"),
            dest: OutputDest::Bus(key("bus-2"))
        }]
    );
    // A free pair (the project has 4 output channels, 1+2 is the master's, 3+4 is ch-bass's).
    let mut doc2 = doc.clone();
    doc2.output_channels = 6;
    let mut v = console_view(&doc2, &reg);
    open_output(&mut v, &doc2, &reg, "ch-lead");
    let a = pick(&mut v, &doc2, &reg, "Audio I/O 5+6");
    assert_eq!(
        console_cmds(&a),
        [ConsoleCommand::SetOutput {
            strip: key("ch-lead"),
            dest: OutputDest::AudioIo(3)
        }]
    );
}

#[test]
fn a_greyed_row_does_nothing_and_closes_the_menu() {
    let (doc, reg, mut v) = setup();
    open_output(&mut v, &doc, &reg, "ch-lead");
    let a = pick(&mut v, &doc, &reg, "Audio I/O 3+4 (in use by Bass)");
    assert!(a.is_empty(), "{a:?}");
}

#[test]
fn new_bus_routes_the_strip_to_a_bus_with_the_default_name() {
    let (doc, reg, mut v) = setup();
    open_output(&mut v, &doc, &reg, "ch-lead");
    let a = pick(&mut v, &doc, &reg, "New bus...");
    assert_eq!(
        console_cmds(&a),
        [ConsoleCommand::RouteToNewBus {
            strips: vec![key("ch-lead")],
            name: doc.console.default_bus_name(),
        }]
    );
    assert_eq!(doc.console.default_bus_name(), "Bus 1");
}

#[test]
fn the_selector_menu_flips_above_the_pinned_row() {
    let (doc, reg, mut v) = setup();
    let p = v.output_center(&key("ch-lead")).unwrap();
    click(&mut v, &doc, &reg, p);
    let first = v.menu_row_center(0).unwrap();
    let last = v.menu_row_center(v.menu_items().len() - 1).unwrap();
    assert!(
        first.y < p.y && last.y < p.y,
        "opens upwards near the bottom"
    );
    assert!(first.y >= v.bounds().y0);
}

// ---------------------------------------------------------------- rename

#[test]
fn double_clicking_a_bus_name_edits_it_and_enter_renames() {
    let (doc, reg, mut v) = setup();
    let p = name_at(&v, "bus");
    v.handle(&down_with(p, PointerButton::Primary, 2), &doc, &reg);
    v.handle(&up(p), &doc, &reg);
    assert!(v.is_text_owner());
    assert_eq!(v.rename_text(), Some("Drums"));
    for _ in 0..5 {
        v.handle(&key_event(Key::Backspace), &doc, &reg);
    }
    type_text(&mut v, &doc, &reg, "Kit");
    v.handle(&key_event(Key::Space), &doc, &reg);
    type_text(&mut v, &doc, &reg, "A");
    assert_eq!(v.rename_text(), Some("Kit A"));
    let a = v.handle(&key_event(Key::Enter), &doc, &reg);
    assert_eq!(
        console_cmds(&a),
        [ConsoleCommand::RenameBus {
            bus: key("bus"),
            name: "Kit A".into()
        }]
    );
    assert!(!v.is_text_owner());
}

#[test]
fn escape_cancels_a_rename_and_an_unchanged_name_emits_nothing() {
    let (doc, reg, mut v) = setup();
    let p = name_at(&v, "bus");
    v.handle(&down_with(p, PointerButton::Primary, 2), &doc, &reg);
    type_text(&mut v, &doc, &reg, "x");
    let a = v.handle(&key_event(Key::Escape), &doc, &reg);
    assert!(a.is_empty());
    assert!(!v.is_text_owner());
    v.handle(&down_with(p, PointerButton::Primary, 2), &doc, &reg);
    let a = v.handle(&key_event(Key::Enter), &doc, &reg);
    assert!(a.is_empty(), "same name: {a:?}");
}

#[test]
fn a_rename_is_capped_at_the_bus_name_length_and_clicking_elsewhere_commits_it() {
    let (doc, reg, mut v) = setup();
    let p = name_at(&v, "bus-2");
    v.handle(&down_with(p, PointerButton::Primary, 2), &doc, &reg);
    type_text(&mut v, &doc, &reg, &"x".repeat(60));
    assert_eq!(v.rename_text().unwrap().chars().count(), 32);
    let elsewhere = v.control_center(&key("ch-bass"), "fader").unwrap();
    let a = v.handle(&down(elsewhere), &doc, &reg);
    assert_eq!(console_cmds(&a).len(), 1, "{a:?}");
    assert!(!v.is_text_owner());
}

#[test]
fn double_clicking_a_channel_name_renames_the_device_the_strip_shows() {
    let (doc, reg, mut v) = setup();
    let p = name_at(&v, "ch-bass");
    v.handle(&down_with(p, PointerButton::Primary, 2), &doc, &reg);
    v.handle(&up(p), &doc, &reg);
    assert!(v.is_text_owner());
    assert_eq!(v.rename_text(), Some("Bass"));
    for _ in 0..4 {
        v.handle(&key_event(Key::Backspace), &doc, &reg);
    }
    type_text(&mut v, &doc, &reg, "Sub");
    let a = v.handle(&key_event(Key::Enter), &doc, &reg);
    assert!(console_cmds(&a).is_empty());
    assert_eq!(
        commands(&a),
        [Command::Rename {
            key: key("bass"),
            name: "Sub".into()
        }]
    );
    assert!(!v.is_text_owner());
}

#[test]
fn an_empty_or_escaped_channel_rename_emits_nothing() {
    let (doc, reg, mut v) = setup();
    let p = name_at(&v, "ch-bass");
    v.handle(&down_with(p, PointerButton::Primary, 2), &doc, &reg);
    for _ in 0..4 {
        v.handle(&key_event(Key::Backspace), &doc, &reg);
    }
    let a = v.handle(&key_event(Key::Enter), &doc, &reg);
    assert!(a.is_empty(), "empty name cancels: {a:?}");
    assert!(!v.is_text_owner());
    v.handle(&down_with(p, PointerButton::Primary, 2), &doc, &reg);
    type_text(&mut v, &doc, &reg, "x");
    let a = v.handle(&key_event(Key::Escape), &doc, &reg);
    assert!(a.is_empty());
    assert!(!v.is_text_owner());
}

#[test]
fn an_empty_bus_rename_cancels_too() {
    let (doc, reg, mut v) = setup();
    let p = name_at(&v, "bus");
    v.handle(&down_with(p, PointerButton::Primary, 2), &doc, &reg);
    for _ in 0..5 {
        v.handle(&key_event(Key::Backspace), &doc, &reg);
    }
    let a = v.handle(&key_event(Key::Enter), &doc, &reg);
    assert!(a.is_empty(), "{a:?}");
}

// ---------------------------------------------------------------- context menu and delete

#[test]
fn the_bus_context_menu_offers_rename_and_delete() {
    let (doc, reg, mut v) = setup();
    let p = name_at(&v, "bus");
    let a = v.handle(&down_with(p, PointerButton::Secondary, 1), &doc, &reg);
    assert!(
        a.is_empty(),
        "a bus is not removed by the click itself: {a:?}"
    );
    assert_eq!(vca_items(&v), ["Rename", "Delete bus", "New VCA..."]);
    let a = pick(&mut v, &doc, &reg, "Delete bus");
    assert_eq!(
        console_cmds(&a),
        [ConsoleCommand::DeleteBus { bus: key("bus") }]
    );
    let a = v.handle(&down_with(p, PointerButton::Secondary, 1), &doc, &reg);
    assert!(a.is_empty());
    let a = pick(&mut v, &doc, &reg, "Rename");
    assert!(a.is_empty());
    assert!(v.is_text_owner());
    assert_eq!(v.rename_text(), Some("Drums"));
}

#[test]
fn right_click_on_a_channel_name_opens_only_the_vca_menu() {
    let (doc, reg, mut v) = setup();
    let p = name_at(&v, "ch-lead");
    let a = v.handle(&down_with(p, PointerButton::Secondary, 1), &doc, &reg);
    assert!(a.is_empty(), "{a:?}");
    assert_eq!(vca_items(&v), ["New VCA..."]);
}

#[test]
fn a_channel_strip_menu_has_the_quick_sidechain_rows_and_a_bus_strip_menu_has_none() {
    let (doc, reg, mut v) = setup();
    let ducking = [
        "Duck from...",
        "Duck from (pre-fader)...",
        "Gentle pump",
        "Remove ducking",
    ];
    let p = name_at(&v, "ch-lead");
    v.handle(&down_with(p, PointerButton::Secondary, 1), &doc, &reg);
    let items = v.menu_items();
    let at = items
        .iter()
        .position(|i| i == ducking[0])
        .expect("the rows");
    assert_eq!(items[at..at + 4], ducking.map(str::to_owned));
    assert_eq!(items[at + 4], "Show spectrum", "the meter panels follow");
    assert_eq!(items[at + 5], "Show phase meter");
    assert_eq!(
        items[at + 6],
        "Sort selected (select two or more channels)",
        "the sort row, greyed with one channel selected"
    );
    assert_eq!(
        items[at + 7],
        "Cut strip",
        "before the channel settings rows"
    );
    // A row runs its command on the strip, the shell finds the track.
    let a = pick(&mut v, &doc, &reg, "Duck from...");
    assert!(
        a.iter().any(|x| matches!(
            x,
            UiAction::RunCommand { id, arg: None } if id == "sequencer.duck_from"
        )),
        "{a:?}"
    );
    let p = name_at(&v, "bus");
    v.handle(&down_with(p, PointerButton::Secondary, 1), &doc, &reg);
    let items = v.menu_items();
    assert!(
        ducking.iter().all(|d| !items.iter().any(|i| i == d)),
        "a bus is not a track: {items:?}"
    );
    assert!(
        !items.iter().any(|i| i.starts_with("Sort selected")),
        "a bus is not sorted: {items:?}"
    );
}

// ---------------------------------------------------------------- reordering

fn drag_name(
    v: &mut ConsoleView,
    doc: &RackDoc,
    reg: &atomik_device_sdk::Registry,
    strip: &str,
    to_x: f64,
) -> Vec<UiAction> {
    let p = name_at(v, strip);
    v.handle(&down(p), doc, reg);
    v.handle(&mv(Point::new(to_x, p.y)), doc, reg);
    v.handle(&up(Point::new(to_x, p.y)), doc, reg)
}

#[test]
fn dragging_a_bus_name_reorders_the_buses_only() {
    let (doc, reg, mut v) = setup();
    let first = v.strip_rect(&key("bus")).unwrap();
    // bus-2 dropped on the left half of the first bus.
    let a = drag_name(&mut v, &doc, &reg, "bus-2", first.x0 + 10.0);
    assert_eq!(
        console_cmds(&a),
        [ConsoleCommand::ReorderBus {
            bus: key("bus-2"),
            to: 0
        }]
    );
    // bus dropped far right: after bus-2.
    let right = v.bounds().x1 - 400.0;
    let a = drag_name(&mut v, &doc, &reg, "bus", right);
    assert_eq!(
        console_cmds(&a),
        [ConsoleCommand::ReorderBus {
            bus: key("bus"),
            to: 1
        }]
    );
    // Dropped among the channels, a bus stays among the buses.
    let a = drag_name(&mut v, &doc, &reg, "bus-2", 20.0);
    assert_eq!(
        console_cmds(&a),
        [ConsoleCommand::ReorderBus {
            bus: key("bus-2"),
            to: 0
        }]
    );
}

#[test]
fn a_channel_dragged_over_the_buses_stays_among_the_channels() {
    let (doc, reg, mut v) = setup();
    let far = v.strip_rect(&key("bus-2")).unwrap().x1 + 30.0;
    let a = drag_name(&mut v, &doc, &reg, "ch-bass", far);
    assert_eq!(
        console_cmds(&a),
        [ConsoleCommand::MoveChannel {
            channel: key("ch-bass"),
            to: 2
        }]
    );
}

// ---------------------------------------------------------------- selection

#[test]
fn a_click_on_a_name_plate_selects_the_strip_and_command_click_toggles() {
    let (doc, reg, mut v) = setup();
    assert!(v.selected_strips().is_empty());
    click_name(&mut v, &doc, &reg, "ch-lead");
    assert_eq!(v.selected_strips(), [key("ch-lead")]);
    click_name(&mut v, &doc, &reg, "bus");
    assert_eq!(v.selected_strips(), [key("bus")], "a plain click replaces");
    click_name_with(&mut v, &doc, &reg, "ch-bass", Modifiers::CTRL);
    assert_eq!(v.selected_strips(), [key("ch-bass"), key("bus")]);
    click_name_with(&mut v, &doc, &reg, "bus", Modifiers::CTRL);
    assert_eq!(v.selected_strips(), [key("ch-bass")]);
}

#[test]
fn the_primary_strip_is_the_last_clicked_one_while_it_stays_selected() {
    let (doc, reg, mut v) = setup();
    assert_eq!(v.primary_strip(), None);
    click_name(&mut v, &doc, &reg, "ch-lead");
    assert_eq!(v.primary_strip(), Some(key("ch-lead")));
    click_name_with(&mut v, &doc, &reg, "ch-bass", Modifiers::CTRL);
    assert_eq!(v.primary_strip(), Some(key("ch-bass")));
    click_name_with(&mut v, &doc, &reg, "ch-bass", Modifiers::CTRL);
    assert_eq!(v.primary_strip(), None, "toggled off");
}

#[test]
fn shift_click_selects_the_range_from_the_last_click() {
    let (doc, reg, mut v) = setup();
    click_name(&mut v, &doc, &reg, "ch-bass");
    click_name_with(&mut v, &doc, &reg, "ch-keys", Modifiers::SHIFT);
    assert_eq!(
        v.selected_strips(),
        [key("ch-bass"), key("ch-lead"), key("ch-keys")]
    );
}

#[test]
fn a_drag_moves_a_strip_without_selecting_it_and_a_removed_strip_leaves_the_selection() {
    let (doc, reg, mut v) = setup();
    drag_name(&mut v, &doc, &reg, "ch-bass", 400.0);
    assert!(v.selected_strips().is_empty());
    click_name(&mut v, &doc, &reg, "bus-2");
    let mut doc2 = doc.clone();
    doc2.console.buses.retain(|b| b.bus != key("bus-2"));
    v.sync(&doc2, &console_registry());
    assert!(v.selected_strips().is_empty());
}

#[test]
fn selected_strips_are_painted_and_the_host_can_set_them() {
    let (doc, reg, mut v) = setup();
    let mut before = DisplayList::new();
    v.paint(&mut before, &doc, &reg);
    v.set_selected_strips(&[key("bus"), key("nope")]);
    assert_eq!(v.selected_strips(), [key("bus")]);
    let mut after = DisplayList::new();
    v.paint(&mut after, &doc, &reg);
    assert_ne!(before.to_json(), after.to_json());
}

// ---------------------------------------------------------------- the master column

#[test]
fn faders_of_the_strips_and_the_master_line_up_with_the_selector_row() {
    let (_doc, _reg, v) = setup();
    let ch = v.strip_layout().unwrap();
    let master = v.master_layout().unwrap();
    let out = ch.output.expect("a strip has a selector row");
    assert!(out.y1 <= ch.name.y0 && out.y0 > ch.pinned_top);
    let fader = |l: &[atomik_ui::console_layout::PlacedCtrl]| {
        l.iter().find(|c| c.param == "fader").unwrap().rect
    };
    let (a, b) = (fader(&ch.controls), fader(&master.controls));
    assert!((a.y0 - b.y0).abs() < 1e-9 && (a.y1 - b.y1).abs() < 1e-9);
    assert!(master.output_row.y1 <= master.name.y0);
}

#[test]
fn the_master_selector_row_reads_the_main_outputs() {
    let (doc, reg, mut v) = setup();
    let mut dl = DisplayList::new();
    v.paint(&mut dl, &doc, &reg);
    assert!(dl.texts().contains(&"MAIN 1+2"), "{:?}", dl.texts());
    let _ = Vec2::ZERO;
}

#[test]
fn a_rejected_command_is_shown_in_the_toolbar_until_the_next_click() {
    let (doc, reg, mut v) = setup();
    assert_eq!(v.notice(), None);
    v.notify_rejected("a bus is already called \"Drums\"; bus names are unique");
    let mut dl = DisplayList::new();
    v.paint(&mut dl, &doc, &reg);
    assert!(
        dl.texts().iter().any(|t| t.contains("already called")),
        "{:?}",
        dl.texts()
    );
    let p = v.control_center(&key("ch-bass"), "fader").unwrap();
    v.handle(&down(p), &doc, &reg);
    assert_eq!(v.notice(), None);
}

// ---------------------------------------------------------------- golden

#[test]
fn console_with_buses_matches_golden() {
    let (doc, reg) = (bus_doc(), console_registry());
    let mut v = console_view(&doc, &reg);
    v.set_latency_readouts(&[(key("bus"), 128)]);
    let m = ChannelMeters {
        out_peak_l: 0.5,
        out_peak_r: 0.9,
        out_rms_l: 0.2,
        out_rms_r: 0.4,
        gr: 0.8,
    };
    v.set_meters(&[(key("bus"), m), (key("master"), m)]);
    v.set_frame_time(1.0);
    v.set_selected_strips(&[key("bus-2")]);
    let mut dl = DisplayList::new();
    v.paint(&mut dl, &doc, &reg);
    starter::check_golden("console_buses_1x.json", &dl.to_json());
}

/// What every strip menu ends with: the channel settings commands.
const SETTINGS_ITEMS: [&str; 14] = [
    "Cut strip",
    "Copy strip",
    "Paste strip",
    "Duplicate strip",
    "Copy settings",
    "Copy levels",
    "Copy sends",
    "Copy inserts",
    "Paste settings",
    "Lock / unlock channel",
    "Reset channel",
    "Clear inserts",
    "Create parallel channel",
    "Delete channel",
];

/// The menu entries before the channel settings ones.
fn vca_items(v: &ConsoleView) -> Vec<String> {
    let items = v.menu_items();
    assert!(
        items.ends_with(&SETTINGS_ITEMS.map(str::to_owned)),
        "{items:?}"
    );
    // The quick sidechain rows of a channel strip are not VCA entries.
    items[..items.len() - SETTINGS_ITEMS.len()]
        .iter()
        .filter(|i| {
            !i.starts_with("Duck from")
                && !i.starts_with("Show ")
                && *i != "Gentle pump"
                && *i != "Remove ducking"
                && !i.starts_with("Sort selected")
        })
        .cloned()
        .collect()
}

#[test]
fn ctrl_a_then_typing_replaces_a_bus_name() {
    let (doc, reg, mut v) = setup();
    let p = name_at(&v, "bus");
    v.handle(&down_with(p, PointerButton::Primary, 2), &doc, &reg);
    type_text(&mut v, &doc, &reg, "x");
    v.handle(
        &UiEvent::Key {
            key: Key::Char('a'),
            modifiers: Modifiers::CTRL,
            pressed: true,
        },
        &doc,
        &reg,
    );
    type_text(&mut v, &doc, &reg, "Kit");
    assert_eq!(v.rename_text(), Some("Kit"));
}

#[test]
fn a_click_in_a_bus_name_field_places_the_caret_and_a_triple_click_selects_all() {
    let (doc, reg, mut v) = setup();
    let p = name_at(&v, "bus");
    v.handle(&down_with(p, PointerButton::Primary, 2), &doc, &reg);
    let mut dl = DisplayList::new();
    v.paint(&mut dl, &doc, &reg);
    let p = name_at(&v, "bus");
    v.handle(&down_with(p, PointerButton::Primary, 3), &doc, &reg);
    assert!(v.is_text_owner(), "the press keeps the edit");
    type_text(&mut v, &doc, &reg, "Q");
    assert_eq!(v.rename_text(), Some("Q"));
    let mut dl = DisplayList::new();
    v.paint(&mut dl, &doc, &reg);
    let _ = atomik_ui::take_field_menu();
    v.handle(&down_with(p, PointerButton::Secondary, 1), &doc, &reg);
    assert!(atomik_ui::take_field_menu().is_some());
}

#[test]
fn every_strip_menu_and_the_master_menu_offer_the_meter_panels() {
    let (doc, reg, mut v) = setup();
    for name in ["ch-lead", "bus"] {
        let p = name_at(&v, name);
        v.handle(&down_with(p, PointerButton::Secondary, 1), &doc, &reg);
        let items = v.menu_items();
        assert!(
            items.iter().any(|i| i == "Show spectrum"),
            "{name}: {items:?}"
        );
        let a = pick(&mut v, &doc, &reg, "Show spectrum");
        assert!(
            a.iter().any(|x| matches!(
                x,
                UiAction::RunCommand { id, arg: None } if id == "mixer.show_spectrum"
            )),
            "{a:?}"
        );
        v.handle(&down_with(p, PointerButton::Secondary, 1), &doc, &reg);
        let a = pick(&mut v, &doc, &reg, "Show phase meter");
        assert!(
            a.iter().any(|x| matches!(
                x,
                UiAction::RunCommand { id, arg: None } if id == "mixer.show_phase_meter"
            )),
            "{a:?}"
        );
    }
}

#[test]
fn the_master_plate_has_a_menu_with_only_the_meter_panels() {
    let (doc, reg, mut v) = setup();
    let p = v.master_name_center().expect("a master plate");
    let a = v.handle(&down_with(p, PointerButton::Secondary, 1), &doc, &reg);
    assert!(a.is_empty(), "{a:?}");
    assert_eq!(v.menu_items(), ["Show spectrum", "Show phase meter"]);
    let a = pick(&mut v, &doc, &reg, "Show phase meter");
    assert!(
        a.iter().any(|x| matches!(
            x,
            UiAction::RunCommand { id, arg: None } if id == "mixer.show_phase_meter"
        )),
        "{a:?}"
    );
}

// ---------------------------------------------------------------- the meter button

fn meter_actions(a: &[UiAction]) -> Vec<(String, MeterKind, bool)> {
    a.iter()
        .filter_map(|x| match x {
            UiAction::MeterButton {
                device,
                kind,
                toggle,
            } => Some((device.0.clone(), *kind, *toggle)),
            _ => None,
        })
        .collect()
}

fn master_key(doc: &RackDoc) -> atomik_model::DeviceKey {
    doc.console
        .master
        .clone()
        .expect("the project has a master")
}

fn paint_console(
    v: &mut ConsoleView,
    doc: &RackDoc,
    reg: &atomik_device_sdk::Registry,
) -> DisplayList {
    let mut dl = DisplayList::new();
    v.paint(&mut dl, doc, reg);
    dl
}

#[test]
fn every_strip_and_the_master_have_a_meter_button_that_toggles_the_spectrum_panel() {
    let (doc, reg, mut v) = setup();
    let mut keys = v.strip_keys();
    keys.push(master_key(&doc));
    for k in keys {
        let p = v
            .meter_button_center(&k)
            .unwrap_or_else(|| panic!("{k:?} has a meter button"));
        let a = click(&mut v, &doc, &reg, p);
        assert_eq!(
            meter_actions(&a),
            [(k.0.clone(), MeterKind::Spectrum, true)],
            "{k:?}"
        );
        // It opens no menu.
        assert!(v.menu_items().is_empty(), "{k:?}");
    }
}

#[test]
fn the_meter_button_has_a_menu_of_the_spectrum_and_the_phase_meter() {
    let (doc, reg, mut v) = setup();
    let mut keys = v.strip_keys();
    keys.push(master_key(&doc));
    for k in keys {
        let p = v.meter_button_center(&k).unwrap();
        let a = v.handle(&down_with(p, PointerButton::Secondary, 1), &doc, &reg);
        assert!(a.is_empty(), "{a:?}");
        assert_eq!(v.menu_items(), ["Spectrum", "Phase"], "{k:?}");
        let a = pick(&mut v, &doc, &reg, "Phase");
        assert_eq!(
            meter_actions(&a),
            [(k.0.clone(), MeterKind::Phase, false)],
            "a menu row opens, it never closes"
        );
        assert!(v.menu_items().is_empty(), "the menu closed");
        let p = v.meter_button_center(&k).unwrap();
        v.handle(&down_with(p, PointerButton::Secondary, 1), &doc, &reg);
        let a = pick(&mut v, &doc, &reg, "Spectrum");
        assert_eq!(meter_actions(&a), [(k.0, MeterKind::Spectrum, false)]);
    }
}

#[test]
fn the_meter_button_lights_while_a_panel_of_its_strip_is_open_and_the_other_buttons_stay_put() {
    let (doc, reg, mut v) = setup();
    let plain = paint_console(&mut v, &doc, &reg);
    assert!(
        plain.texts().iter().filter(|t| **t == "FFT").count() >= 6,
        "one per strip"
    );
    v.set_meters_open(&[key("ch-lead")]);
    let lit = paint_console(&mut v, &doc, &reg);
    assert_ne!(plain.to_json(), lit.to_json(), "the button changed");
    v.set_meters_open(&[]);
    assert_eq!(paint_console(&mut v, &doc, &reg).to_json(), plain.to_json());
    // The RACK and SEQ buttons beside it still answer.
    for k in v.strip_keys().iter().filter(|k| k.0.starts_with("ch-")) {
        assert!(v.rack_button_center(k).is_some(), "{k:?}");
        assert!(v.seq_button_center(k).is_some(), "{k:?}");
        assert!(v.meter_button_center(k).is_some(), "{k:?}");
    }
}

fn french_golden(name: &str, list: &DisplayList) {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden/fr")
        .join(name);
    let actual = list.to_json();
    if std::env::var_os("ATOMIK_UPDATE_GOLDEN").is_some_and(|v| v == "1") {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &actual).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(&path)
        .unwrap_or_else(|_| panic!("missing golden {}", path.display()))
        .replace("\r\n", "\n");
    assert!(expected == actual, "{name} differs from its golden");
}

#[test]
fn the_strips_with_the_meter_button_are_goldens_wide_and_narrow_in_english_and_french() {
    let (doc, reg, mut wide) = setup();
    wide.set_meters_open(&[key("ch-lead")]);
    let english = paint_console(&mut wide, &doc, &reg);
    starter::check_golden("console_meter_button_wide_1x.json", &english.to_json());
    let french = atomik_ui::i18n::with_language(atomik_ui::Lang::French, || {
        let (doc, reg, mut v) = setup();
        v.set_meters_open(&[key("ch-lead")]);
        paint_console(&mut v, &doc, &reg)
    });
    french_golden("console_meter_button_wide_1x.json", &french);
    assert!(french.texts().contains(&"FFT"));
    // A narrow pane shows the first strips only; the button is on each of them.
    let (doc, reg) = (bus_doc(), console_registry());
    let mut narrow = ConsoleView::new(atomik_ui::Theme::dark());
    narrow.set_bounds(atomik_ui::kurbo::Rect::new(0.0, 0.0, 560.0, 420.0));
    narrow.sync(&doc, &reg);
    let dl = paint_console(&mut narrow, &doc, &reg);
    starter::check_golden("console_meter_button_narrow_1x.json", &dl.to_json());
    let first = narrow.strip_keys()[0].clone();
    assert!(narrow.meter_button_center(&first).is_some());
}

#[test]
fn an_audio_io_pair_the_project_switched_off_is_greyed_and_cannot_be_chosen_and_says_why() {
    let (doc, reg, _v) = setup();
    // ch-bass plays into pair 2 (outputs 3 and 4).
    let mut half = doc.clone();
    half.channels_off.outputs = 0b0100;
    let v = console_view(&half, &reg);
    assert_eq!(
        v.output_text(&key("ch-bass")).as_deref(),
        Some("Audio I/O 3+4 half off")
    );
    let mut both = doc.clone();
    both.channels_off.outputs = 0b1100;
    let v = console_view(&both, &reg);
    assert_eq!(
        v.output_text(&key("ch-bass")).as_deref(),
        Some("Audio I/O 3+4 off")
    );
    // Nothing is off: the selector reads as before.
    let v0 = console_view(&doc, &reg);
    assert_eq!(
        v0.output_text(&key("ch-bass")).as_deref(),
        Some("Audio I/O 3+4")
    );
    // A pair with both channels off is greyed and cannot be chosen: the row says why it would be
    // silent and its tooltip explains. A pair with one channel off can still be chosen.
    let mut doc6 = doc.clone();
    doc6.output_channels = 6;
    doc6.channels_off.outputs = 0b11_0000;
    let mut v6 = console_view(&doc6, &reg);
    open_output(&mut v6, &doc6, &reg, "ch-lead");
    let items = v6.menu_items();
    let off = items
        .iter()
        .position(|t| t == "Audio I/O 5+6 (off: silent)")
        .unwrap_or_else(|| panic!("{items:?}"));
    assert!(!v6.menu_enabled(off), "a pair that is off cannot be chosen");
    assert!(!v6.menu_muted()[off], "it is greyed as a disabled row");
    let tip = v6.help_at(v6.menu_row_center(off).unwrap()).unwrap();
    assert!(tip.text.contains("switched off"), "{}", tip.text);
    assert_eq!(tip.id.as_deref(), Some("console.output_off"));
    let master = v6.menu_row_center(0).unwrap();
    assert!(
        v6.help_at(master).is_none(),
        "an ordinary row has no tooltip"
    );
    // Choosing the greyed row does nothing.
    let a = pick(&mut v6, &doc6, &reg, "Audio I/O 5+6 (off: silent)");
    assert!(console_cmds(&a).is_empty(), "{a:?}");
    // One channel off: still a choice, drawn greyed, and the row says so.
    let mut half6 = doc.clone();
    half6.output_channels = 6;
    half6.channels_off.outputs = 0b01_0000;
    let mut vh = console_view(&half6, &reg);
    open_output(&mut vh, &half6, &reg, "ch-lead");
    let at = vh
        .menu_items()
        .iter()
        .position(|t| t == "Audio I/O 5+6 (half off)")
        .unwrap_or_else(|| panic!("{:?}", vh.menu_items()));
    assert!(vh.menu_enabled(at) && vh.menu_muted()[at]);
    assert!(vh.help_at(vh.menu_row_center(at).unwrap()).is_none());
    let a = pick(&mut vh, &half6, &reg, "Audio I/O 5+6 (half off)");
    assert_eq!(
        console_cmds(&a),
        [ConsoleCommand::SetOutput {
            strip: key("ch-lead"),
            dest: OutputDest::AudioIo(3)
        }]
    );
    // A strip already playing into the pair that went off keeps its row marked as the current one.
    let mut routed = half6.clone();
    routed.channels_off.outputs = 0b1100;
    let mut vr = console_view(&routed, &reg);
    open_output(&mut vr, &routed, &reg, "ch-bass");
    let items = vr.menu_items();
    let at = items
        .iter()
        .position(|t| t == "Audio I/O 3+4 (off: silent)")
        .unwrap();
    assert!(!vr.menu_enabled(at));
    assert_eq!(vr.menu_current(), Some(at));
    // The greyed selector is drawn differently from the lit one.
    let json = |v: &mut ConsoleView, doc: &RackDoc| {
        let mut dl = DisplayList::new();
        v.paint(&mut dl, doc, &reg);
        dl.to_json()
    };
    let mut on = console_view(&doc, &reg);
    let mut greyed = console_view(&both, &reg);
    assert_ne!(json(&mut on, &doc), json(&mut greyed, &both));
}
