//! The PATTERN OFFSET box of the arrangement inspector: it shows for the selected clips of a
//! pattern lane only, takes a wheel notch, a drag (one command on release) or a typed value, sets
//! it on every selected pattern clip as one `SetClipPatternOffset`, and applies as one undo step.

mod support;

use atomik_model::{ClipId, Command, Document, Lane, PATTERN_OFFSET_MAX, RackDoc, SongCommand};
use atomik_ui::kurbo::{Point, Vec2};
use atomik_ui::{
    ArrangementView, DisplayList, Key, Modifiers, PatternOffsetShown, UiAction, UiEvent,
};
use support::song::*;
use support::*;

/// A step sequencer `q` whose track has a note lane (clip 1) and a pattern lane (clips 2 and 3).
fn doc() -> RackDoc {
    let mut doc = reference_doc();
    doc.devices = vec![device("q", "atomik.step-sequencer", "Seq")];
    doc.cables.clear();
    let mut second = auto_clip(
        3,
        2 * BAR,
        2 * BAR,
        vec![ap(0, 2.0, atomik_model::Curve::Step)],
    );
    second.pattern_offset = 4;
    doc.song_mut().tracks = vec![track(
        "q",
        vec![
            Lane::notes().with_clips(vec![notes_clip(1, 0, 2 * BAR, vec![n(0, PPQ, 60, 0.8)])]),
            Lane::automation("pattern").with_clips(vec![
                auto_clip(2, 0, 2 * BAR, vec![ap(0, 1.0, atomik_model::Curve::Step)]),
                second,
            ]),
        ],
    )];
    doc.song_mut().next_clip_id = 4;
    doc
}

fn shown(doc: &RackDoc, ids: &[u64]) -> ArrangementView {
    let reg = registry();
    let mut arr = arrangement(doc, &reg);
    arr.set_inspector(true);
    let ids: Vec<ClipId> = ids.iter().map(|i| ClipId(*i)).collect();
    arr.set_selected_clips(&ids);
    arr
}

fn handle(arr: &mut ArrangementView, doc: &RackDoc, events: &[UiEvent]) -> Vec<UiAction> {
    let reg = registry();
    run(|e| arr.handle(e, doc, &reg), events)
}

fn texts(arr: &mut ArrangementView, doc: &RackDoc) -> Vec<String> {
    let mut dl = DisplayList::new();
    arr.paint(&mut dl, doc, &registry());
    dl.texts().into_iter().map(str::to_string).collect()
}

fn wheel(pos: Point, dy: f64) -> UiEvent {
    UiEvent::Wheel {
        pos,
        delta: Vec2::new(0.0, dy),
        modifiers: Modifiers::NONE,
    }
}

fn key_down(key: Key) -> UiEvent {
    UiEvent::Key {
        key,
        modifiers: Modifiers::NONE,
        pressed: true,
    }
}

/// The `(ids, offset)` of every `SetClipPatternOffset` among `actions`.
fn offsets(actions: &[UiAction]) -> Vec<(Vec<u64>, u8)> {
    commands(actions)
        .into_iter()
        .filter_map(|c| match c {
            Command::Song(SongCommand::SetClipPatternOffset { ids, offset }) => {
                Some((ids.iter().map(|i| i.0).collect(), offset))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn the_box_shows_for_pattern_clips_only() {
    let doc = doc();
    let on_note = shown(&doc, &[1]);
    assert!(on_note.inspector_pattern_rect().is_none(), "a note clip");
    assert_eq!(
        on_note.inspector_pattern_offset(),
        PatternOffsetShown::Empty
    );
    let mut on_pattern = shown(&doc, &[2]);
    let r = on_pattern.inspector_pattern_rect().expect("a pattern clip");
    assert!(on_pattern.inspector_rect().contains(r.center()));
    assert_eq!(
        on_pattern.inspector_pattern_offset(),
        PatternOffsetShown::Value(0)
    );
    assert!(
        texts(&mut on_pattern, &doc)
            .iter()
            .any(|t| t == "PATTERN OFFSET")
    );
    assert_eq!(
        shown(&doc, &[3]).inspector_pattern_offset(),
        PatternOffsetShown::Value(4)
    );
    // Clips that differ show a dash; a note clip in the selection is left out.
    assert_eq!(
        shown(&doc, &[2, 3]).inspector_pattern_offset(),
        PatternOffsetShown::Mixed
    );
    assert_eq!(
        shown(&doc, &[1, 3]).inspector_pattern_offset(),
        PatternOffsetShown::Value(4)
    );
    // Hidden strip, no box.
    let mut hidden = shown(&doc, &[2]);
    hidden.set_inspector(false);
    assert!(hidden.inspector_pattern_rect().is_none());
}

#[test]
fn a_wheel_notch_is_one_command_for_every_selected_pattern_clip() {
    let doc = doc();
    let mut arr = shown(&doc, &[1, 2, 3]);
    let at = arr.inspector_pattern_rect().unwrap().center();
    // The clips differ (0 and 4): a notch sets both from the base 0 up by one.
    let a = handle(&mut arr, &doc, &[wheel(at, 1.0)]);
    assert_eq!(offsets(&a), vec![(vec![2, 3], 1)]);
    // A notch down at 0 is clamped and sets nothing new for the clip that has it.
    let mut one = shown(&doc, &[2]);
    let at = one.inspector_pattern_rect().unwrap().center();
    assert!(offsets(&handle(&mut one, &doc, &[wheel(at, -1.0)])).is_empty());
    let mut top = shown(&doc, &[3]);
    let at = top.inspector_pattern_rect().unwrap().center();
    assert_eq!(
        offsets(&handle(&mut top, &doc, &[wheel(at, 1.0)])),
        vec![(vec![3], 5)]
    );
}

#[test]
fn a_drag_sends_one_command_on_release_and_shows_the_value_meanwhile() {
    let doc = doc();
    let mut arr = shown(&doc, &[2]);
    let r = arr.inspector_pattern_rect().unwrap();
    let from = r.center();
    let a = handle(&mut arr, &doc, &[down(from)]);
    assert!(a.is_empty());
    // Three steps up (5 px each), nothing sent yet.
    let a = handle(&mut arr, &doc, &[mv(Point::new(from.x, from.y - 16.0))]);
    assert!(offsets(&a).is_empty());
    assert_eq!(arr.inspector_pattern_offset(), PatternOffsetShown::Value(3));
    let a = handle(&mut arr, &doc, &[up(Point::new(from.x, from.y - 16.0))]);
    assert_eq!(offsets(&a), vec![(vec![2], 3)]);
    // A press and release without a move sends nothing.
    let a = handle(&mut arr, &doc, &[down(from), up(from)]);
    assert!(offsets(&a).is_empty());
}

#[test]
fn a_typed_value_is_clamped_and_one_command() {
    let doc = doc();
    let mut arr = shown(&doc, &[2]);
    let at = arr.inspector_pattern_rect().unwrap().center();
    let a = handle(
        &mut arr,
        &doc,
        &[down_with(at, atomik_ui::PointerButton::Primary, 2)],
    );
    assert!(a.is_empty());
    assert!(arr.inspector_pattern_text().is_some());
    let a = handle(
        &mut arr,
        &doc,
        &[
            key_down(Key::Char('1')),
            key_down(Key::Char('2')),
            key_down(Key::Char('x')),
            key_down(Key::Enter),
        ],
    );
    assert_eq!(offsets(&a), vec![(vec![2], 12)]);
    assert!(arr.inspector_pattern_text().is_none());
    // Past the end is clamped to the largest offset; Escape leaves the clip alone.
    let a = handle(
        &mut arr,
        &doc,
        &[
            down_with(at, atomik_ui::PointerButton::Primary, 2),
            key_down(Key::Char('9')),
            key_down(Key::Char('9')),
            key_down(Key::Enter),
        ],
    );
    assert_eq!(offsets(&a), vec![(vec![2], PATTERN_OFFSET_MAX)]);
    let a = handle(
        &mut arr,
        &doc,
        &[
            down_with(at, atomik_ui::PointerButton::Primary, 2),
            key_down(Key::Char('7')),
            key_down(Key::Escape),
        ],
    );
    assert!(offsets(&a).is_empty());
}

#[test]
fn the_command_the_box_makes_applies_and_undoes_as_one_step() {
    let reg = registry();
    let mut d = Document::new(doc());
    let mut arr = shown(d.doc(), &[2, 3]);
    let at = arr.inspector_pattern_rect().unwrap().center();
    let a = handle(&mut arr, d.doc(), &[wheel(at, 1.0)]);
    let before = d.doc().clone();
    for c in commands(&a) {
        d.apply(c, &reg).unwrap();
    }
    let offsets_now: Vec<u8> = d.doc().song.tracks[0].lanes[1]
        .clips
        .iter()
        .map(|c| c.pattern_offset)
        .collect();
    assert_eq!(offsets_now, [1, 1]);
    d.undo().unwrap();
    assert_eq!(d.doc(), &before);
}

#[test]
fn the_box_has_a_tooltip() {
    let doc = doc();
    let arr = shown(&doc, &[2]);
    let at = arr.inspector_pattern_rect().unwrap().center();
    let help = arr.help_at(at).expect("a tooltip");
    assert_eq!(help.id.as_deref(), Some("arrangement.pattern_offset"));
}

#[test]
fn the_box_label_and_tooltip_are_in_the_french_catalogue() {
    use atomik_ui::Lang;
    let doc = doc();
    let mut arr = shown(&doc, &[2]);
    let at = arr.inspector_pattern_rect().unwrap().center();
    let help = arr.help_at(at).expect("a tooltip");
    let (label, tip) = ("PATTERN OFFSET", help.text.to_string());
    for text in [label, tip.as_str()] {
        assert!(atomik_ui::i18n::has(Lang::French, text), "{text}");
    }
    let (_, misses) = atomik_ui::i18n::with_misses(|| {
        atomik_ui::i18n::with_language(Lang::French, || texts(&mut arr, &doc))
    });
    assert!(
        !misses.iter().any(|m| m.contains("PATTERN OFFSET")),
        "{misses:?}"
    );
}
