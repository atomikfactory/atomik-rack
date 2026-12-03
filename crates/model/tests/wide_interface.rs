//! Project format 49: a project that uses more than 32 interface channels says `"compat": 49`, so
//! an older reader refuses it ("needs a reader of version 49 or later") instead of failing on a
//! channel index; one with 32 or fewer keeps the compat it has without it.

mod common;

use atomik_model::{Command, Document, empty_doc, load_project, save_project};
use common::*;

fn with_channels(inputs: u16, outputs: u16) -> String {
    let reg = registry();
    let mut d = Document::new(empty_doc());
    d.apply(Command::SetInputChannels(inputs), &reg).unwrap();
    d.apply(Command::SetOutputChannels(outputs), &reg).unwrap();
    save_project(d.doc())
}

#[test]
fn more_than_32_channels_need_a_reader_of_49_and_32_or_fewer_do_not() {
    let reg = registry();
    for (i, o) in [(2, 2), (32, 32), (32, 2), (2, 32)] {
        let text = with_channels(i, o);
        assert!(text.contains("\"compat\": 44"), "{i}/{o}: {text}");
    }
    for (i, o) in [(33, 2), (2, 33), (64, 64), (33, 33)] {
        let text = with_channels(i, o);
        assert!(
            text.contains("\"version\": 51,\n  \"compat\": 49,\n"),
            "{i}/{o}: {text}"
        );
        assert!(!text.contains("ignorable"), "{i}/{o}");
        // This version reads it back; a later one that needs a reader of 51 is refused with
        // the clean message.
        load_project(&text, &reg).unwrap();
        let ahead = text.replace("\"version\": 51,", "\"version\": 52,");
        load_project(&ahead, &reg).unwrap();
        let later = ahead.replace("\"compat\": 49", "\"compat\": 52");
        let e = load_project(&later, &reg).expect_err("needs 51");
        assert!(
            e.to_string().contains("needs a reader of version 52"),
            "{e}"
        );
    }
}
