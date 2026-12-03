//! The Audio I/O panel and the send rows of the master section panel (UI half):
//! socket state lamps, peak meters and clip lamps, the send rows with the name of their effect,
//! the EDIT buttons and the pick list of a long choice param. Display-list goldens
//! regenerate with `ATOMIK_UPDATE_GOLDEN=1 cargo test -p atomik-ui --test interface_panel`.

mod support;

use atomik_model::{Cable, Command, Document, RackDoc};
use atomik_ui::{IoSocketState, RackView, Theme, UiAction, UiEvent};
use support::starter::*;
use support::*;

use IoSocketState::{Connected, Free, Unavailable};

fn fresh(doc: &RackDoc, reg: &atomik_device_sdk::Registry) -> RackView {
    let mut v = RackView::new(Theme::dark());
    let _ = v.handle(&UiEvent::Resize(VIEW), doc, reg);
    v.sync(doc, reg);
    v
}

fn cab(from: (&str, &str), to: (&str, &str)) -> Cable {
    cable(from, to)
}

#[test]
fn the_panel_has_one_name_and_a_matching_caption() {
    let reg = registry();
    let d = starter();
    let v = fresh(d.doc(), &reg);
    let json = {
        let mut v = fresh(d.doc(), &reg);
        paint_json(&mut v, d.doc(), &reg)
    };
    assert!(json.contains("Audio I/O"));
    assert!(json.contains("AUDIO I/O"));
    assert!(!json.contains("INTERFACE"), "the old caption is gone");
    assert!(!json.contains("Audio Interface"));
    drop(v);
}

#[test]
fn the_lamps_follow_the_cables_and_the_host_device() {
    let reg = registry();
    let d = starter();
    let doc = d.doc();
    let mut v = fresh(doc, &reg);
    let n = v.io_socket_count();
    assert_eq!(
        n,
        usize::from(doc.input_channels) + usize::from(doc.output_channels)
    );
    // The offline sink has every channel: out_1 and out_2 are cabled by the starter.
    let outs = usize::from(doc.input_channels);
    assert_eq!(v.io_states()[outs], Connected);
    assert_eq!(v.io_states()[outs + 1], Connected);
    assert!(v.io_states()[..outs].iter().all(|s| *s == Free));
    // A device with one output channel: out_2 is cabled but missing.
    v.set_io_host_channels(Some((doc.input_channels, 1)));
    assert_eq!(v.io_states()[outs], Connected);
    assert_eq!(v.io_states()[outs + 1], Unavailable);
    // Back to the offline sink.
    v.set_io_host_channels(None);
    assert_eq!(v.io_states()[outs + 1], Connected);
}

#[test]
fn a_new_cable_changes_the_lamp_at_once() {
    let reg = registry();
    let mut d = two_instruments(&reg);
    let mut v = fresh(d.doc(), &reg);
    assert_eq!(v.io_states()[0], Free);
    d.apply(
        Command::Connect(cab(("interface", "in_1"), ("synth", "gate_in"))),
        &reg,
    )
    .ok();
    let has_cable = d
        .doc()
        .cables
        .iter()
        .any(|c| c.from.device.0 == "interface");
    v.sync(d.doc(), &reg);
    assert_eq!(v.io_states()[0] == Connected, has_cable);
}

#[test]
fn meters_follow_the_feed_and_settle() {
    let reg = registry();
    let d = starter();
    let mut v = fresh(d.doc(), &reg);
    let n = v.io_socket_count();
    let mut peaks = vec![0.0f32; n];
    peaks[0] = 0.5;
    v.set_io_peaks(&peaks);
    assert!((v.io_levels()[0] + 6.0).abs() < 0.3);
    assert!(
        v.io_levels()[1..].iter().all(|l| *l <= -59.9),
        "other sockets stay dark"
    );
    assert!(v.io_clips().iter().all(|c| !c));
    // Silence releases the meter and the view stops asking for repaints.
    for _ in 0..40 {
        v.set_io_peaks(&vec![0.0; n]);
    }
    assert!(v.io_levels().iter().all(|l| *l <= -59.9));
    let _ = paint_json(&mut v, d.doc(), &reg);
    v.set_io_peaks(&vec![0.0; n]);
    assert!(!v.needs_repaint(), "a quiet panel does not repaint");
}

#[test]
fn a_hot_peak_latches_the_clip_lamp_and_a_click_resets_it() {
    let reg = registry();
    let d = starter();
    let doc = d.doc();
    let mut v = fresh(doc, &reg);
    let n = v.io_socket_count();
    let outs = usize::from(doc.input_channels);
    let mut peaks = vec![0.0f32; n];
    peaks[outs] = 1.5;
    peaks[outs + 1] = 0.9;
    v.set_io_peaks(&peaks);
    assert!(v.io_clips()[outs] && !v.io_clips()[outs + 1]);
    assert!(v.io_clips().iter().filter(|c| **c).count() == 1);
    // The lamp stays lit when the signal is gone.
    v.set_io_peaks(&vec![0.0; n]);
    assert!(v.io_clips()[outs]);
    // A click on the lamp of another socket does nothing, on its own lamp resets it.
    let other = v.io_clip_center(outs + 1).unwrap();
    let _ = v.handle(&down(other), doc, &reg);
    let _ = v.handle(&up(other), doc, &reg);
    assert!(v.io_clips()[outs]);
    let at = v.io_clip_center(outs).unwrap();
    let _ = v.handle(&down(at), doc, &reg);
    let _ = v.handle(&up(at), doc, &reg);
    assert!(!v.io_clips()[outs]);
}

#[test]
fn a_click_on_the_plate_resets_every_clip_lamp() {
    let reg = registry();
    let d = starter();
    let doc = d.doc();
    let mut v = fresh(doc, &reg);
    let n = v.io_socket_count();
    v.set_io_peaks(&vec![2.0; n]);
    assert!(v.io_clips().iter().all(|c| *c));
    let at = v.io_header_center().unwrap();
    let _ = v.handle(&down(at), doc, &reg);
    let _ = v.handle(&up(at), doc, &reg);
    assert!(v.io_clips().iter().all(|c| !c));
}

#[test]
fn the_cells_explain_themselves_in_a_tooltip() {
    let reg = registry();
    let d = starter();
    let doc = d.doc();
    let mut v = fresh(doc, &reg);
    v.set_io_host_channels(Some((doc.input_channels, 1)));
    let outs = usize::from(doc.input_channels);
    let at = v.io_clip_center(outs + 1).unwrap();
    let _ = v.handle(&mv(at), doc, &reg);
    let tip = v.tooltip().unwrap();
    assert!(
        tip.contains("Output 2") && tip.contains("no such channel"),
        "{tip}"
    );
    let at = v.io_clip_center(0).unwrap();
    let _ = v.handle(&mv(at), doc, &reg);
    assert!(v.tooltip().unwrap().contains("free"));
    let at = v.io_header_center().unwrap();
    let _ = v.handle(&mv(at), doc, &reg);
    assert!(v.tooltip().unwrap().contains("reset"));
}

#[test]
fn golden_interface_panel_states() {
    let reg = registry();
    let d = starter();
    let doc = d.doc();
    let mut v = fresh(doc, &reg);
    v.set_io_host_channels(Some((doc.input_channels, 1)));
    check_golden(
        "interface_panel_states_1x.json",
        &paint_json(&mut v, doc, &reg),
    );
}

#[test]
fn golden_interface_panel_meters() {
    let reg = registry();
    let d = starter();
    let doc = d.doc();
    let mut v = fresh(doc, &reg);
    let n = v.io_socket_count();
    let outs = usize::from(doc.input_channels);
    let mut peaks = vec![0.0f32; n];
    peaks[0] = 0.25;
    peaks[outs] = 1.5;
    peaks[outs + 1] = 0.7;
    v.set_io_peaks(&peaks);
    check_golden(
        "interface_panel_meters_1x.json",
        &paint_json(&mut v, doc, &reg),
    );
}

// ------------------------------------------------------------------ the master panel

fn master_doc(reg: &atomik_device_sdk::Registry) -> Document {
    let mut d = with_effects(reg);
    // Key the bus compressor from the bass: the cable switches `comp.key` on by itself.
    d.apply(
        Command::Connect(cab(("bass", "out_l"), ("master", "key_in"))),
        reg,
    )
    .ok();
    d
}

#[test]
fn the_master_rows_name_the_effect_on_their_slot() {
    let reg = registry();
    let d = master_doc(&reg);
    let doc = d.doc();
    let mut v = fresh(doc, &reg);
    let json = paint_json(&mut v, doc, &reg);
    assert!(json.contains("Stereo Delay") || json.contains("echo") || json.contains("Delay"));
    assert!(json.contains("free"));
    assert!(json.contains("EDIT"));
}

#[test]
fn edit_selects_the_effect_of_the_slot_and_scrolls_to_it() {
    let reg = registry();
    let d = master_doc(&reg);
    let doc = d.doc();
    let mut v = fresh(doc, &reg);
    v.set_selected(None);
    let at = v.return_edit_center(&key("master"), 0).unwrap();
    let out = v.handle(&down(at), doc, &reg);
    let _ = v.handle(&up(at), doc, &reg);
    assert!(
        out.iter()
            .any(|a| matches!(a, UiAction::Select(k) if *k == key("echo"))),
        "{out:?}"
    );
    assert_eq!(v.selected(), Some(&key("echo")));
    // The effect is on screen after the jump.
    let at = v.plate_center(&key("echo")).unwrap();
    assert!(at.y > 0.0 && at.y < VIEW.height, "{at:?}");
}

#[test]
fn the_edit_button_names_the_effect_it_selects_in_its_tooltip() {
    let reg = registry();
    let d = master_doc(&reg);
    let doc = d.doc();
    let mut v = fresh(doc, &reg);
    let at = v.return_edit_center(&key("master"), 0).unwrap();
    let _ = v.handle(&mv(at), doc, &reg);
    assert_eq!(v.tooltip().as_deref(), Some("Edit Stereo Delay"));
    // A free slot has no effect to name.
    let at = v.return_edit_center(&key("master"), 4).unwrap();
    let _ = v.handle(&mv(at), doc, &reg);
    assert_eq!(v.tooltip().as_deref(), None);
}

/// The starter with an organ, whose `sound` choice opens a pick list.
fn organ_doc(reg: &atomik_device_sdk::Registry) -> Document {
    let mut d = master_doc(reg);
    d.apply(add_end("atomik.organ", "organ"), reg).unwrap();
    d
}

/// A rack view tall enough to show the organ at the end of the starter's rack.
fn tall(doc: &RackDoc, reg: &atomik_device_sdk::Registry) -> RackView {
    let mut v = RackView::new(Theme::dark());
    let _ = v.handle(
        &UiEvent::Resize(atomik_ui::kurbo::Size::new(1000.0, 6000.0)),
        doc,
        reg,
    );
    v.sync(doc, reg);
    v
}

/// The names of the organ's `sound` choice.
fn organ_sounds(reg: &atomik_device_sdk::Registry) -> Vec<String> {
    let desc = reg.get("atomik.organ").unwrap().descriptor;
    let p = desc.params.iter().find(|p| p.key == "sound").unwrap();
    let atomik_core::Unit::Choice(names) = p.unit else {
        panic!("choice")
    };
    names.iter().map(|n| n.to_string()).collect()
}

#[test]
fn the_open_pick_list_paints_its_rows_marks_the_current_one_and_follows_the_pointer() {
    let reg = registry();
    let d = organ_doc(&reg);
    let doc = d.doc();
    let mut v = tall(doc, &reg);
    let closed = paint_json(&mut v, doc, &reg);
    let at = v.choice_center(&key("organ"), "sound").unwrap();
    let _ = v.handle(&down(at), doc, &reg);
    let _ = v.handle(&up(at), doc, &reg);
    let open = paint_json(&mut v, doc, &reg);
    assert!(open.len() > closed.len(), "the list adds its rows");
    for name in organ_sounds(&reg) {
        assert!(open.contains(&format!("\"{name}\"")), "{name}");
    }
    assert_eq!(
        open.matches('\u{2022}').count(),
        1,
        "one bullet marks the current sound"
    );
    // Hovering a row paints its highlight; leaving the rows takes it away again.
    let row = v.choice_menu_row_center(5).unwrap();
    let _ = v.handle(&mv(row), doc, &reg);
    let hovered = paint_json(&mut v, doc, &reg);
    assert_ne!(hovered, open, "the hovered row is highlighted");
    let _ = v.handle(&mv(atomik_ui::kurbo::Point::new(2.0, 2.0)), doc, &reg);
    assert_eq!(paint_json(&mut v, doc, &reg), open);
}

#[test]
fn edit_on_a_free_slot_does_nothing() {
    let reg = registry();
    let d = master_doc(&reg);
    let doc = d.doc();
    let mut v = fresh(doc, &reg);
    v.set_selected(None);
    let at = v.return_edit_center(&key("master"), 4).unwrap();
    let out = v.handle(&down(at), doc, &reg);
    let _ = v.handle(&up(at), doc, &reg);
    assert!(out.iter().all(|a| !matches!(a, UiAction::Select(_))));
    assert_eq!(v.selected(), None);
}

#[test]
fn a_long_choice_is_a_pick_list_of_the_descriptor_entries() {
    let reg = registry();
    let d = organ_doc(&reg);
    let doc = d.doc();
    let mut v = tall(doc, &reg);
    let at = v.choice_center(&key("organ"), "sound").unwrap();
    let _ = v.handle(&down(at), doc, &reg);
    let _ = v.handle(&up(at), doc, &reg);
    let labels = v.choice_menu_labels();
    assert_eq!(
        labels,
        organ_sounds(&reg),
        "the list is the descriptor's own"
    );
    let n = labels.len();
    let row = v.choice_menu_row_center(n - 1).unwrap();
    let out = v.handle(&down(row), doc, &reg);
    let _ = v.handle(&up(row), doc, &reg);
    assert_eq!(
        commands(&out),
        [Command::SetParam {
            key: key("organ"),
            param: "sound".into(),
            value: (n - 1) as f32,
            merge: None
        }]
    );
    assert!(v.choice_menu_labels().is_empty(), "the list closes");
}

#[test]
fn a_press_outside_or_escape_closes_the_pick_list_without_a_change() {
    let reg = registry();
    let d = organ_doc(&reg);
    let doc = d.doc();
    let mut v = tall(doc, &reg);
    let at = v.choice_center(&key("organ"), "sound").unwrap();
    let _ = v.handle(&down(at), doc, &reg);
    assert_eq!(v.choice_menu_labels().len(), organ_sounds(&reg).len());
    let out = v.handle(
        &UiEvent::Key {
            key: atomik_ui::Key::Escape,
            modifiers: atomik_ui::Modifiers::NONE,
            pressed: true,
        },
        doc,
        &reg,
    );
    assert!(commands(&out).is_empty());
    assert!(v.choice_menu_labels().is_empty());
    // Open again and press on empty rack: closes, no command.
    let _ = v.handle(&down(at), doc, &reg);
    let away = atomik_ui::kurbo::Point::new(2.0, 2.0);
    let out = v.handle(&down(away), doc, &reg);
    assert!(commands(&out).is_empty());
    assert!(v.choice_menu_labels().is_empty());
}

#[test]
fn the_short_choices_still_cycle() {
    let reg = registry();
    let d = master_doc(&reg);
    let doc = d.doc();
    let mut v = fresh(doc, &reg);
    let at = v.choice_center(&key("synth"), "osc1.wave").unwrap();
    let out = v.handle(&down(at), doc, &reg);
    let _ = v.handle(&up(at), doc, &reg);
    assert!(v.choice_menu_labels().is_empty());
    assert_eq!(commands(&out).len(), 1);
}

#[test]
fn golden_master_panel_sends() {
    let reg = registry();
    let d = master_doc(&reg);
    let doc = d.doc();
    let mut v = fresh(doc, &reg);
    check_golden("master_panel_sends_1x.json", &paint_json(&mut v, doc, &reg));
}

#[test]
fn the_plate_has_a_play_and_an_input_button_that_light_up_and_ask_for_their_focus() {
    use atomik_ui::SongFocus;
    let reg = registry();
    let d = starter();
    let doc = d.doc();
    let mut v = fresh(doc, &reg);
    // A single song has both.
    assert!(v.io_focus().play && v.io_focus().input);
    v.set_io_focus(false, true);
    assert_eq!((v.io_focus().play, v.io_focus().input), (false, true));
    let lit = paint_json(&mut v, doc, &reg);
    v.set_io_focus(false, false);
    assert_ne!(
        lit,
        paint_json(&mut v, doc, &reg),
        "the buttons show the focus"
    );
    for (which, word) in [
        (SongFocus::Play, "Play Focus"),
        (SongFocus::Input, "Input Focus"),
    ] {
        let at = v.io_focus_center(which).unwrap();
        let _ = v.handle(&mv(at), doc, &reg);
        assert!(v.tooltip().unwrap().contains(word));
        let mut out = v.handle(&down(at), doc, &reg);
        out.extend(v.handle(&up(at), doc, &reg));
        assert!(
            out.iter()
                .any(|a| matches!(a, UiAction::TakeFocus(w) if *w == which)),
            "{which:?}: {out:?}"
        );
    }
    // The plate's own click (reset the clip lamps) is not taken by the buttons.
    v.set_io_peaks(&vec![2.0; v.io_socket_count()]);
    let at = v.io_focus_center(SongFocus::Play).unwrap();
    let _ = v.handle(&down(at), doc, &reg);
    let _ = v.handle(&up(at), doc, &reg);
    assert!(v.io_clips().iter().all(|c| *c));
}

#[test]
fn sixty_four_channels_each_way_have_a_lamp_a_meter_and_a_clip_lamp_each() {
    let reg = registry();
    let mut d = starter();
    d.apply(Command::SetInputChannels(64), &reg).unwrap();
    d.apply(Command::SetOutputChannels(64), &reg).unwrap();
    let mut v = fresh(d.doc(), &reg);
    assert_eq!(v.io_socket_count(), 128);
    // A peak on the last input and the last output reaches their meters and latches their lamps.
    let mut peaks = vec![0.0f32; 128];
    peaks[63] = 1.5;
    peaks[127] = 1.5;
    v.set_io_peaks(&peaks);
    assert!(v.io_clips()[63] && v.io_clips()[127]);
    assert_eq!(v.io_clips().iter().filter(|c| **c).count(), 2);
    // Every socket has a clip lamp the pointer finds, none off the panel.
    for socket in [0, 31, 32, 63, 64, 95, 96, 127] {
        let at = v.io_clip_center(socket).unwrap();
        assert!(at.x.is_finite() && at.y.is_finite(), "socket {socket}");
    }
    let json = paint_json(&mut v, d.doc(), &reg);
    assert!(json.contains("64"), "the last socket is numbered");
}

#[test]
fn a_switched_off_channel_is_grey_whatever_is_cabled_and_a_click_on_its_cell_asks_to_switch_it() {
    use atomik_core::ChannelsOff;
    let reg = registry();
    let d = starter();
    let doc = d.doc().clone();
    let n_in = usize::from(doc.input_channels);
    let mut v = fresh(&doc, &reg);
    // A click on the lamp of the cabled out_1 asks to switch output 1 off; on in_2 asks for input 2.
    for (socket, input, channel) in [(n_in, false, 1), (1, true, 2)] {
        let at = v.io_cell_center(socket).unwrap();
        let mut out = v.handle(&down(at), &doc, &reg);
        out.extend(v.handle(&up(at), &doc, &reg));
        assert!(
            out.iter().any(|a| matches!(
                a,
                UiAction::ToggleIoChannel { input: i, channel: c } if *i == input && *c == channel
            )),
            "socket {socket}: {out:?}"
        );
    }
    // With out_1 and in_2 off the lamps are grey (the cable does not matter) and say how to undo it.
    let mut doc2 = doc.clone();
    doc2.channels_off = ChannelsOff {
        inputs: 0b10,
        outputs: 0b01,
    };
    v.sync(&doc2, &reg);
    assert_eq!(v.io_states()[n_in], IoSocketState::Disabled);
    assert_eq!(v.io_states()[1], IoSocketState::Disabled);
    assert_eq!(v.io_states()[n_in + 1], Connected, "out_2 is still on");
    assert_ne!(
        paint_json(&mut fresh(&doc, &reg), &doc, &reg),
        paint_json(&mut v, &doc2, &reg),
        "the cells are drawn grey"
    );
    let at = v.io_cell_center(n_in).unwrap();
    let _ = v.handle(&mv(at), &doc2, &reg);
    assert!(v.tooltip().unwrap().contains("switched off"));
    // A host that lacks the channel does not make it red once it is off.
    v.set_io_host_channels(Some((doc.input_channels, 0)));
    assert_eq!(v.io_states()[n_in], IoSocketState::Disabled);
}

#[test]
fn a_switched_off_channel_is_marked_off_on_the_back_panel_jacks() {
    let reg = registry();
    let d = starter();
    let doc = d.doc();
    let back = |doc: &RackDoc| {
        let mut v = fresh(doc, &reg);
        v.set_flip(atomik_ui::Flip::Back);
        let mut dl = atomik_ui::DisplayList::new();
        v.paint(&mut dl, doc, &reg);
        let texts = dl.texts().iter().filter(|t| **t == "off").count();
        (dl.to_json(), texts)
    };
    let (plain, none) = back(doc);
    assert_eq!(none, 0);
    let mut off = doc.clone();
    off.channels_off = atomik_core::ChannelsOff {
        inputs: 0b10,
        outputs: 0b01,
    };
    let (marked, marks) = back(&off);
    assert_eq!(marks, 2, "one mark for in_2 and one for out_1");
    assert_ne!(plain, marked);
}
