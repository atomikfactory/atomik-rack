//! Project format 50: a project at 88.2 or 192 kHz, or with an audio interface channel switched
//! off, says `"compat": 50`, so an older reader answers that it needs a newer reader (instead of
//! refusing the rate or dropping the switch); any other project keeps the compat it has without
//! them. The switched-off channels are written as lists of channel numbers, are one undo step
//! each and are read back exactly.

mod common;

use atomik_core::ChannelsOff;
use atomik_model::{
    Command, Document, ModelError, SAMPLE_RATES, SyncOp, empty_doc, load_project, save_project,
};
use common::*;

fn at_rate(rate: u32) -> String {
    let reg = registry();
    let mut d = Document::new(empty_doc());
    d.apply(
        Command::ConvertSampleRate {
            rate,
            assets: Vec::new(),
        },
        &reg,
    )
    .unwrap();
    save_project(d.doc())
}

fn off(input: bool, channel: u16, off: bool) -> Command {
    Command::SetChannelOff {
        input,
        channel,
        off,
    }
}

#[test]
fn the_project_rates_are_the_five_standard_ones() {
    assert_eq!(SAMPLE_RATES, [44_100, 48_000, 88_200, 96_000, 192_000]);
}

#[test]
fn a_high_rate_needs_a_reader_of_50_and_the_older_rates_do_not() {
    let reg = registry();
    for rate in [44_100, 96_000] {
        let text = at_rate(rate);
        assert!(text.contains("\"compat\": 44"), "{rate}: {text}");
        assert_eq!(load_project(&text, &reg).unwrap().sample_rate, rate);
    }
    for rate in [88_200, 192_000] {
        let text = at_rate(rate);
        assert!(
            text.contains(&format!(
                "\"version\": 52,\n  \"compat\": 50,\n  \"sample_rate\": {rate},"
            )),
            "{rate}: {text}"
        );
        assert!(!text.contains("ignorable"), "{rate}");
        let back = load_project(&text, &reg).unwrap();
        assert_eq!(back.sample_rate, rate);
        assert_eq!(save_project(&back), text, "{rate}: canonical");
        // A reader of 49 meets a file that says it needs 50: it is refused with the clean
        // message. (A file of the next version stands for the later one here.)
        let later = text
            .replace("\"version\": 52,", "\"version\": 53,")
            .replace("\"compat\": 50", "\"compat\": 53");
        let e = load_project(&later, &reg).expect_err("needs 52");
        assert!(
            e.to_string().contains("needs a reader of version 53"),
            "{e}"
        );
    }
}

#[test]
fn a_switched_off_channel_is_written_as_a_list_and_read_back() {
    let reg = registry();
    let mut d = Document::new(empty_doc());
    d.apply(Command::SetInputChannels(8), &reg).unwrap();
    d.apply(Command::SetOutputChannels(8), &reg).unwrap();
    // Nothing off: the file is the one a reader of 44 opens.
    let plain = save_project(d.doc());
    assert!(plain.contains("\"compat\": 44") && !plain.contains("disabled_"));
    for (input, ch) in [(true, 3), (true, 1), (false, 8), (false, 2)] {
        let ops = d.apply(off(input, ch, true), &reg).unwrap();
        assert_eq!(ops, [SyncOp::RoutingChanged]);
    }
    let text = save_project(d.doc());
    assert!(
        text.contains("\"version\": 52,\n  \"compat\": 50,\n"),
        "{text}"
    );
    assert!(text.contains("  \"disabled_inputs\": [1, 3],\n  \"disabled_outputs\": [2, 8],\n"));
    let back = load_project(&text, &reg).unwrap();
    assert_eq!(
        back.channels_off,
        ChannelsOff {
            inputs: 0b101,
            outputs: 0b1000_0010
        }
    );
    assert_eq!(save_project(&back), text, "canonical");
    // Switching them all on again gives the plain file back.
    for (input, ch) in [(true, 3), (true, 1), (false, 8), (false, 2)] {
        d.apply(off(input, ch, false), &reg).unwrap();
    }
    assert_eq!(save_project(d.doc()), plain);
}

#[test]
fn switching_a_channel_is_one_undo_step() {
    let reg = registry();
    let mut d = Document::new(empty_doc());
    d.apply(off(false, 2, true), &reg).unwrap();
    assert!(d.doc().channels_off.output_off(2));
    assert_eq!(d.undo_label(), Some("Switch Channel Off"));
    assert_eq!(d.undo(), Some(vec![SyncOp::RoutingChanged]));
    assert!(d.doc().channels_off.is_none());
    assert_eq!(d.redo_label(), Some("Switch Channel Off"));
    assert_eq!(d.redo(), Some(vec![SyncOp::RoutingChanged]));
    assert!(d.doc().channels_off.output_off(2));
    d.apply(off(false, 2, false), &reg).unwrap();
    assert_eq!(d.undo_label(), Some("Switch Channel On"));
}

#[test]
fn a_channel_that_does_not_exist_or_does_not_change_is_refused() {
    let reg = registry();
    let mut d = Document::new(empty_doc());
    for ch in [0, 65] {
        assert!(matches!(
            d.apply(off(true, ch, true), &reg),
            Err(ModelError::OutOfRange(_))
        ));
    }
    // Already on: nothing to do. The switch survives a smaller channel count (it is the
    // interface's, not the document's count's).
    assert!(d.apply(off(true, 1, false), &reg).is_err());
    d.apply(off(false, 64, true), &reg).unwrap();
    assert!(d.apply(off(false, 64, true), &reg).is_err());
    assert_eq!(d.undo_depth(), 1);
}

#[test]
fn a_bad_list_is_refused_with_its_path() {
    let reg = registry();
    let mut d = Document::new(empty_doc());
    d.apply(off(true, 2, true), &reg).unwrap();
    let text = save_project(d.doc());
    for (list, why) in [
        ("[0]", "channel 0 does not exist"),
        ("[65]", "outside"),
        ("[2, 2]", "twice"),
        ("[3, 2]", "ascending"),
        ("\"x\"", "expected"),
    ] {
        let bad = text.replace(
            "\"disabled_inputs\": [2]",
            &format!("\"disabled_inputs\": {list}"),
        );
        let e = load_project(&bad, &reg).expect_err(list).to_string();
        assert!(e.contains(why), "{list}: {e}");
        assert!(e.contains("disabled_inputs"), "{list}: {e}");
    }
    // The field does not exist before version 50.
    let old = text.replace("\"version\": 52,", "\"version\": 49,");
    assert!(load_project(&old, &reg).is_err());
}
