//! The Separate Stems dialog: the options, the progress and a failure (there is no model to
//! download). The view is pure: it draws a state it is given. Each state's display list matches its
//! golden, in English here and in French in `french_goldens.rs`.

mod support;

use atomik_ui::kurbo::{Point, Rect};
use atomik_ui::{
    DisplayList, Key, Modifiers, StemsDialogChoice, StemsDialogState, StemsDialogView, StemsMethod,
    StemsModelState, StemsPhase, Theme, UiAction, UiEvent,
};
use support::*;

const WINDOW: (f64, f64) = (900.0, 600.0);

fn options() -> StemsDialogState {
    StemsDialogState::Options {
        clip: "Verse Guitar".into(),
        stems: [true, true, false, true],
        mute_original: true,
        mono: false,
        method: StemsMethod::Builtin,
        model: StemsModelState::Missing,
    }
}

fn options_spleeter(model: StemsModelState) -> StemsDialogState {
    StemsDialogState::Options {
        clip: "Verse Guitar".into(),
        stems: [true, true, false, true],
        mute_original: true,
        mono: true,
        method: StemsMethod::Spleeter,
        model,
    }
}

fn consent(again: bool) -> StemsDialogState {
    StemsDialogState::Consent {
        source: "Deezer Research, Spleeter 4stems (https://github.com/deezer/spleeter)".into(),
        bytes: 146_308_147,
        licence: vec![
            "source code and pre-trained models ... distributed under a MIT license".into(),
            "The code of Spleeter is MIT-licensed".into(),
        ],
        again,
    }
}

fn options_mono() -> StemsDialogState {
    StemsDialogState::Options {
        clip: "Verse Guitar".into(),
        stems: [true, true, false, true],
        mute_original: true,
        mono: true,
        method: StemsMethod::Builtin,
        model: StemsModelState::Missing,
    }
}

/// The states the goldens show.
fn states() -> Vec<(&'static str, StemsDialogState)> {
    vec![
        ("options", options()),
        ("options_mono", options_mono()),
        (
            "options_spleeter",
            options_spleeter(StemsModelState::Missing),
        ),
        (
            "options_spleeter_ready",
            options_spleeter(StemsModelState::Ready),
        ),
        ("consent", consent(false)),
        ("consent_again", consent(true)),
        (
            "downloading",
            StemsDialogState::Downloading {
                received: 61_000_000,
                total: 146_308_147,
            },
        ),
        (
            "working",
            StemsDialogState::Working {
                phase: StemsPhase::Separating,
                progress: 0.42,
            },
        ),
        (
            "failed",
            StemsDialogState::Failed {
                message: "cannot read the file".into(),
            },
        ),
    ]
}

fn dialog(state: StemsDialogState) -> StemsDialogView {
    StemsDialogView::new(WINDOW, state)
}

fn texts(v: &mut StemsDialogView) -> Vec<String> {
    let mut dl = DisplayList::new();
    v.paint(&mut dl, &Theme::dark());
    dl.texts().into_iter().map(str::to_string).collect()
}

fn click(v: &mut StemsDialogView, p: Point) -> Vec<UiAction> {
    let mut out = v.handle(&down(p));
    out.extend(v.handle(&up(p)));
    out
}

#[test]
fn the_options_list_the_four_stems_the_mute_box_and_the_clip() {
    let mut v = dialog(options());
    let t = texts(&mut v);
    for want in [
        "Separate Stems",
        "Clip: Verse Guitar",
        "Vocals",
        "Drums",
        "Bass",
        "Other",
        "Mute the original clip",
        "Separate",
        "Cancel",
    ] {
        assert!(t.iter().any(|s| s == want), "{want}: {t:?}");
    }
}

#[test]
fn a_press_on_a_box_or_button_asks_the_app_and_nothing_else_does() {
    let mut v = dialog(options());
    let boxes = v.boxes();
    assert_eq!(boxes.len(), 7);
    for (choice, r) in &boxes {
        assert_eq!(
            click(&mut v, r.center()),
            vec![UiAction::StemsDialog(*choice)]
        );
    }
    assert_eq!(
        boxes[0].0,
        StemsDialogChoice::SetMethod(StemsMethod::Builtin)
    );
    assert_eq!(
        boxes[1].0,
        StemsDialogChoice::SetMethod(StemsMethod::Spleeter)
    );
    assert_eq!(boxes[4].0, StemsDialogChoice::Toggle(2));
    assert_eq!(boxes[6].0, StemsDialogChoice::ToggleMute);
    let choices = v.choices();
    let at = |c: StemsDialogChoice| choices.iter().find(|(k, _)| *k == c).unwrap().1.center();
    assert_eq!(
        click(&mut v, at(StemsDialogChoice::Separate)),
        vec![UiAction::StemsDialog(StemsDialogChoice::Separate)]
    );
    assert!(click(&mut v, Point::new(5.0, 5.0)).is_empty());
    let key = |k: Key| UiEvent::Key {
        key: k,
        modifiers: Modifiers::NONE,
        pressed: true,
    };
    assert_eq!(
        v.handle(&key(Key::Enter)),
        vec![UiAction::StemsDialog(StemsDialogChoice::Separate)]
    );
    assert_eq!(
        v.handle(&key(Key::Escape)),
        vec![UiAction::StemsDialog(StemsDialogChoice::Cancel)]
    );
}

#[test]
fn the_options_say_it_is_a_signal_processing_split_with_bleed_and_nothing_is_downloaded() {
    let mut v = dialog(options());
    let t = texts(&mut v);
    assert!(
        t.iter()
            .any(|s| s == "Signal-processing split: expect some bleed between stems."),
        "{t:?}"
    );
    assert!(!t.iter().any(|s| s.contains("Mono clip")), "{t:?}");
    // The note of the built-in split says nothing about a download (only the second method's
    // label does), and the built-in split is the one that is selected.
    let note = v.lines().1.join(" ").to_lowercase();
    assert!(
        !note.contains("download") && !note.contains("spleeter"),
        "{note}"
    );
    let ones: Vec<_> = v.choices().iter().map(|c| c.0).collect();
    assert_eq!(
        ones,
        vec![StemsDialogChoice::Separate, StemsDialogChoice::Cancel]
    );
}

#[test]
fn a_mono_clip_is_told_about_its_vocals() {
    let mut v = dialog(options_mono());
    let t = texts(&mut v);
    assert!(
        t.iter().any(|s| s.starts_with("Mono clip: the vocals")),
        "{t:?}"
    );
    // The check boxes move down with the extra line and stay inside the card.
    let card = v.card();
    for (_, r) in v.boxes() {
        assert!(r.y1 < card.y1 - 44.0, "{r:?}");
    }
}

#[test]
fn the_two_methods_are_a_choice_and_the_selected_one_changes_the_note() {
    let mut v = dialog(options());
    let rows: Vec<_> = v
        .boxes()
        .into_iter()
        .filter_map(|(c, r)| match c {
            StemsDialogChoice::SetMethod(m) => Some((m, r)),
            _ => None,
        })
        .collect();
    assert_eq!(rows.len(), 2);
    assert_eq!(
        click(&mut v, rows[1].1.center()),
        vec![UiAction::StemsDialog(StemsDialogChoice::SetMethod(
            StemsMethod::Spleeter
        ))]
    );
    let t = texts(&mut v);
    for want in ["Built-in (fast)", "Spleeter 4-stem (download, ~146 MB)"] {
        assert!(t.iter().any(|s| s == want), "{want}: {t:?}");
    }
    // The model's own note names what it cannot do and says when it is fetched.
    let mut s = dialog(options_spleeter(StemsModelState::Missing));
    let note = s.lines().1.join(" ");
    for want in [
        "11 kHz",
        "Other stem",
        "from one computer to another",
        "after you agree",
    ] {
        assert!(note.contains(want), "{want}: {note}");
    }
    // Once the model is there the note no longer says it is to be downloaded.
    let ready = dialog(options_spleeter(StemsModelState::Ready))
        .lines()
        .1
        .join(" ");
    assert!(!ready.contains("after you agree"), "{ready}");
    assert!(!texts(&mut s).is_empty());
}

#[test]
fn the_consent_says_what_where_how_big_and_the_licence_and_offers_download_or_no() {
    let mut v = dialog(consent(false));
    let t = texts(&mut v);
    // The lines wrap at spaces: read them as one text.
    let all = t.join(" ").split_whitespace().collect::<Vec<_>>().join(" ");
    for want in [
        "Download the Spleeter model?",
        "Deezer Research",
        "146 MB",
        "github.com/deezer/spleeter",
        "app's data folder",
        "distributed under a MIT license",
        "The code of Spleeter is MIT-licensed",
        "internal data",
        "No, use the built-in split",
        "Download",
    ] {
        assert!(all.contains(want), "{want}: {all}");
    }
    assert!(!all.contains("damaged"), "{all}");
    let ones: Vec<_> = v.choices().iter().map(|c| c.0).collect();
    assert_eq!(
        ones,
        vec![StemsDialogChoice::Download, StemsDialogChoice::Decline]
    );
    // Enter downloads, Escape says no.
    let key = |k: Key| UiEvent::Key {
        key: k,
        modifiers: Modifiers::NONE,
        pressed: true,
    };
    assert_eq!(
        v.handle(&key(Key::Enter)),
        vec![UiAction::StemsDialog(StemsDialogChoice::Download)]
    );
    assert_eq!(
        v.handle(&key(Key::Escape)),
        vec![UiAction::StemsDialog(StemsDialogChoice::Decline)]
    );
    // A damaged file says so.
    let again = texts(&mut dialog(consent(true))).join(" ");
    assert!(again.contains("damaged"), "{again}");
    // The whole text fits in the card whatever its length.
    let card = v.card();
    for (_, r) in v.choices() {
        assert!(r.y1 <= card.y1 && r.x0 >= card.x0);
    }
}

#[test]
fn the_download_shows_its_progress_and_offers_cancel() {
    let mut v = dialog(StemsDialogState::Downloading {
        received: 73_154_073,
        total: 146_308_147,
    });
    let t = texts(&mut v);
    assert!(
        t.iter().any(|s| s == "Downloading: 50% (73 of 146 MB)"),
        "{t:?}"
    );
    assert_eq!(
        v.choices().iter().map(|c| c.0).collect::<Vec<_>>(),
        vec![StemsDialogChoice::Cancel]
    );
    // A total that is not known yet is zero percent, not a division by zero.
    v.set_state(StemsDialogState::Downloading {
        received: 0,
        total: 0,
    });
    assert!(
        texts(&mut v)
            .iter()
            .any(|s| s.starts_with("Downloading: 0%"))
    );
}

#[test]
fn progress_and_failure_offer_cancel_and_close() {
    let state = |name: &str| states().into_iter().find(|(n, _)| *n == name).unwrap().1;
    let mut v = dialog(state("working"));
    let t = texts(&mut v);
    assert!(t.iter().any(|s| s == "Separating: 42%"), "{t:?}");
    assert_eq!(v.choices().len(), 1);
    assert_eq!(v.choices()[0].0, StemsDialogChoice::Cancel);
    v.set_state(state("failed"));
    assert_eq!(
        v.choices().iter().map(|c| c.0).collect::<Vec<_>>(),
        vec![StemsDialogChoice::Close]
    );
}

#[test]
fn every_button_fits_the_card_and_none_overlap() {
    for (_, state) in states() {
        let v = dialog(state);
        let card = v.card();
        let rects: Vec<Rect> = v.choices().into_iter().map(|c| c.1).collect();
        for r in rects.iter().chain(v.boxes().iter().map(|b| &b.1)) {
            assert!(
                r.x0 >= card.x0 && r.x1 <= card.x1 && r.y1 <= card.y1,
                "{r:?}"
            );
        }
        for pair in rects.windows(2) {
            assert!(pair[0].x0 >= pair[1].x1, "{pair:?}");
        }
    }
}

#[test]
fn tooltips_are_short_and_every_control_has_one() {
    for state in [options(), consent(false)] {
        let v = dialog(state);
        for (_, r) in v.boxes().into_iter().chain(v.choices()) {
            let help = v.help_at(r.center()).expect("a tooltip");
            assert!(help.text.chars().count() <= 90, "{}", help.text);
        }
    }
}

#[test]
fn the_dialog_in_each_state_matches_its_golden() {
    for (name, state) in states() {
        let mut v = dialog(state);
        let mut dl = DisplayList::new();
        v.paint(&mut dl, &Theme::dark());
        starter::check_golden(&format!("stems_dialog_{name}_1x.json"), &dl.to_json());
    }
}
