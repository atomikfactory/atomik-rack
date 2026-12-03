//! The middle C naming option: every place that names a note follows it. The setting is
//! process-wide, so everything that flips it lives in this one test (its own process).

use atomik_core::MiddleC;
use atomik_ui::note_tool_args::{arg_label, pitch_label};
use atomik_ui::tuner_panel::note_text;
use atomik_ui::zone_edit::note_name;
use atomik_ui::{PianoKeysView, Theme};

/// What the call sites say of key 60, key 0 and key 127, middle C as `want`.
fn names() -> [String; 9] {
    let mut keys = PianoKeysView::new(Theme::dark());
    keys.set_octave(5);
    [
        note_name(60),
        note_name(0),
        note_name(127),
        atomik_model::note_name(60),
        atomik_model::note_name(0),
        note_text(69),
        pitch_label(61),
        arg_label("pitch:60", "C4").to_string(),
        keys.octave_name(),
    ]
}

#[test]
fn every_note_name_follows_the_middle_c_option() {
    atomik_core::set_middle_c(MiddleC::C4);
    assert_eq!(
        names(),
        ["C4", "C-1", "G9", "C4", "C-1", "A4", "C#4", "C4", "C4"]
    );
    assert_eq!(arg_label("pitch:61", "C#4"), "C#4");
    assert_eq!(
        atomik_model::parse_note_name_as("C4", atomik_core::middle_c()),
        Some(60)
    );

    atomik_core::set_middle_c(MiddleC::C3);
    assert_eq!(
        names(),
        ["C3", "C-2", "G8", "C3", "C-2", "A3", "C#3", "C3", "C3"]
    );
    assert_eq!(arg_label("pitch:61", "C#4"), "C#3");
    assert_eq!(arg_label("pitch:71", "B4"), "B3");
    assert_eq!(
        arg_label("velocity_set:16", "16"),
        "16",
        "other arguments keep their label"
    );
    // Typed names read in the same convention, and the file stems of samples keep theirs.
    assert_eq!(
        atomik_model::parse_note_name_as("C3", atomik_core::middle_c()),
        Some(60)
    );
    assert_eq!(
        atomik_model::parse_note_name_as("c#-2", atomik_core::middle_c()),
        Some(1)
    );
    assert_eq!(atomik_model::parse_note_name("Piano_C4"), Some(60));
    // The tuner shows the octave of what it hears.
    assert_eq!(atomik_dsp::tuner::key_octave(60), 3);

    atomik_core::set_middle_c(MiddleC::C4);
    assert_eq!(note_name(60), "C4");
    assert_eq!(atomik_dsp::tuner::key_octave(60), 4);
}
