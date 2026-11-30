//! The marks of an ARA clip in the arrangement: the ARA marker, the state chips with their
//! tooltips, and the CALC chip's own tooltip. The state is fed by the app; here it is fed by hand.

mod support;

use atomik_model::ClipId;
use atomik_ui::arrangement::{AraClipState, AraMark};
use atomik_ui::kurbo::Point;
use atomik_ui::{ArrangementView, DisplayList};
use std::collections::BTreeMap;
use support::audio::*;
use support::*;

fn marks(state: AraClipState) -> BTreeMap<ClipId, AraMark> {
    BTreeMap::from([(
        ClipId(10),
        AraMark {
            plugin: "Test ARA".to_string(),
            state,
        },
    )])
}

fn texts(v: &mut ArrangementView, doc: &atomik_model::RackDoc) -> Vec<String> {
    let mut dl = DisplayList::new();
    v.paint(&mut dl, doc, &registry());
    dl.texts().iter().map(|t| (*t).to_string()).collect()
}

fn count(texts: &[String], word: &str) -> usize {
    texts.iter().filter(|t| *t == word).count()
}

/// The width a state chip has: its word at 4.4 pixels a letter and 8 of padding.
fn chip_width(word: &str) -> f64 {
    word.chars().count() as f64 * 4.4 + 8.0
}

/// The middle of the chip that starts `from_right` pixels (chips and the 3 pixel gaps between
/// them counted) from the right edge of the room the header leaves them, `width` wide. The right
/// end of a header holds the audio clip's fade handle and the mute button.
fn chip_point(v: &ArrangementView, from_right: f64, width: f64) -> Point {
    let r = v.clip_rect(ClipId(10)).expect("the clip");
    let right = r.x1 - 12.0 - 2.0 - 10.0 - 2.0 - from_right;
    Point::new(right - 3.0 - width / 2.0, r.y0 + 6.0)
}

#[test]
fn an_ara_clip_shows_the_marker_and_only_a_faulty_plugin_shows_a_state_chip() {
    let (doc, reg) = (audio_doc(), registry());
    let mut v = audio_arrangement(&doc, &reg);
    let before = texts(&mut v, &doc);
    assert_eq!(count(&before, "ARA"), 0, "a plain clip has no marker");

    v.set_ara_clips(marks(AraClipState::Ready));
    let t = texts(&mut v, &doc);
    assert_eq!(count(&t, "ARA"), 1, "only the edited clip");
    for word in [
        "OUT OF DATE",
        "MISSING",
        "FAILED",
        "CRASHED",
        "NOT RESPONDING",
    ] {
        assert_eq!(count(&t, word), 0, "{word}");
    }

    for (state, word) in [
        (AraClipState::OutOfDate, "OUT OF DATE"),
        (AraClipState::Missing, "MISSING"),
        (AraClipState::Failed("no".into()), "FAILED"),
        (AraClipState::Crashed("gone".into()), "CRASHED"),
        (AraClipState::NotResponding("busy".into()), "NOT RESPONDING"),
    ] {
        v.set_ara_clips(marks(state));
        let t = texts(&mut v, &doc);
        assert_eq!(count(&t, word), 1, "{word}");
        assert_eq!(count(&t, "ARA"), 1, "the marker stays beside {word}");
    }

    // The CALC chip comes first from the right, then the state, then the marker.
    v.set_ara_clips(marks(AraClipState::Missing));
    v.set_calculating(&[ClipId(10)]);
    let t = texts(&mut v, &doc);
    assert_eq!(
        (count(&t, "CALC"), count(&t, "MISSING"), count(&t, "ARA")),
        (1, 1, 1)
    );

    // The marks go with the state the app feeds.
    v.set_ara_clips(BTreeMap::new());
    v.set_calculating(&[]);
    let t = texts(&mut v, &doc);
    assert_eq!(
        count(&t, "ARA") + count(&t, "MISSING") + count(&t, "CALC"),
        0
    );
}

#[test]
fn the_chips_say_what_they_mean_in_a_tooltip_with_the_plugin_and_its_reason() {
    let (doc, reg) = (audio_doc(), registry());
    let mut v = audio_arrangement(&doc, &reg);
    v.set_ara_clips(marks(AraClipState::Crashed("the process ended".into())));
    let _ = texts(&mut v, &doc);

    // The state chip is the rightmost, the marker is left of it.
    let crashed = chip_width("CRASHED");
    let state = v.help_at(chip_point(&v, 0.0, crashed)).expect("a tooltip");
    assert_eq!(
        state.text,
        "Test ARA ended: the process ended. The clip plays its last render; Reload ARA Plugin starts it again"
    );

    let marker = v
        .help_at(chip_point(&v, crashed + 3.0, 22.0))
        .expect("a tooltip");
    assert_eq!(marker.text, "Edited with the ARA plugin Test ARA");
    assert_eq!(marker.id.as_deref(), Some("arrangement.chip_ara"));

    // Each state has its own sentence.
    let sentence = |v: &mut ArrangementView, s: AraClipState, word: &str| {
        v.set_ara_clips(marks(s));
        let _ = texts(v, &doc);
        v.help_at(chip_point(v, 0.0, chip_width(word)))
            .map(|h| h.text.to_string())
    };
    assert_eq!(
        sentence(&mut v, AraClipState::Missing, "MISSING").as_deref(),
        Some("Test ARA is not installed or is turned off: the clip plays its saved render")
    );
    assert_eq!(
        sentence(&mut v, AraClipState::OutOfDate, "OUT OF DATE").as_deref(),
        Some(
            "Test ARA changed the sound: the clip plays an earlier render until the new one is ready"
        )
    );
    assert_eq!(
        sentence(
            &mut v,
            AraClipState::NotResponding("busy".into()),
            "NOT RESPONDING"
        )
        .as_deref(),
        Some("Test ARA is not answering: busy. The clip keeps playing its last render")
    );
    assert_eq!(
        sentence(&mut v, AraClipState::Failed("no".into()), "FAILED").as_deref(),
        Some("Test ARA could not follow the song: no. Reload ARA Plugin tries again")
    );

    // CALC has a tooltip of its own, ARA clip or not.
    v.set_ara_clips(BTreeMap::new());
    v.set_calculating(&[ClipId(10)]);
    let _ = texts(&mut v, &doc);
    let calc = v.help_at(chip_point(&v, 0.0, 26.0)).expect("a tooltip");
    assert!(calc.text.starts_with("Calculating"), "{}", calc.text);
    assert_eq!(calc.id.as_deref(), Some("arrangement.chip_calc"));

    // Away from the chips the clip says nothing.
    let r = v.clip_rect(ClipId(10)).unwrap();
    assert!(
        v.help_at(Point::new(r.x0 + 30.0, r.y0 + 6.0)).is_none(),
        "the name is not a button"
    );
}

fn filled_paths(v: &mut ArrangementView, doc: &atomik_model::RackDoc) -> usize {
    let mut dl = DisplayList::new();
    v.paint(&mut dl, doc, &registry());
    dl.ops()
        .iter()
        .filter(|op| {
            matches!(
                op,
                atomik_ui::Op::Fill {
                    shape: atomik_ui::canvas::Geom::Path(_),
                    ..
                }
            )
        })
        .count()
}

#[test]
fn the_waveform_follows_the_played_render_shifted_by_its_base() {
    use atomik_ui::arrangement::PlayedWave;
    let (doc, reg) = (audio_doc(), registry());
    let mut v = audio_arrangement(&doc, &reg);
    let own = filled_paths(&mut v, &doc);
    assert!(own > 0, "the clip draws its own file");

    // The same peaks under another key at base 0 draw the same.
    v.set_peaks("render", pyramid(FRAMES_A, 2));
    let at = |key: &str, base: u64, frames: u64| {
        BTreeMap::from([(
            ClipId(10),
            PlayedWave {
                key: key.to_string(),
                base,
                frames,
            },
        )])
    };
    v.set_played(at("render", 0, FRAMES_A));
    assert_eq!(filled_paths(&mut v, &doc), own);

    // A render that starts after everything the clip reads leaves nothing to draw.
    v.set_played(at("render", FRAMES_A, 1));
    assert!(filled_paths(&mut v, &doc) < own);

    // A key without peaks yet falls back to the clip's own file.
    v.set_played(at("not built", 5, 1));
    assert_eq!(filled_paths(&mut v, &doc), own);
}
