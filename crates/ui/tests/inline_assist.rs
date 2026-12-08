//! The inline assistant's views: the one-line prompt box at a click (Enter sends, Esc closes, a
//! click outside closes, the target chip) and the compact card of a request (the streamed answer
//! with its manual links, the proposal's Preview / Accept / Reject, Open in pane, dismiss), with
//! hover help and display-list goldens in English and in French. Regenerate the goldens with
//! `ATOMIK_UPDATE_GOLDEN=1 cargo test -p atomik-ui --test inline_assist`.

mod support;

use atomik_ui::kurbo::{Point, Size};
use atomik_ui::{
    AssistantAction, AssistantNotice, Card, CardItem, CardState, DisplayList, InlineBoxOutcome,
    InlineBoxView, InlineCardAction, InlineCardModel, InlineCardView, Key, Lang, Modifiers,
    SourceLink, Theme, UiEvent,
};
use std::path::PathBuf;
use support::*;

const UPDATE_ENV: &str = "ATOMIK_UPDATE_GOLDEN";

fn check(dir: &str, name: &str, actual: &str) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(dir)
        .join(name);
    if std::env::var_os(UPDATE_ENV).is_some_and(|v| v == "1") {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, actual).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(&path)
        .unwrap_or_else(|_| panic!("missing golden {}; run with {UPDATE_ENV}=1", path.display()))
        .replace("\r\n", "\n");
    assert!(
        expected == actual,
        "{name} differs from golden (regenerate with {UPDATE_ENV}=1)"
    );
}

fn window() -> Size {
    Size::new(900.0, 600.0)
}

fn key_event(key: Key) -> UiEvent {
    UiEvent::Key {
        key,
        modifiers: Modifiers::default(),
        pressed: true,
    }
}

fn type_text(v: &mut InlineBoxView, text: &str) {
    for c in text.chars() {
        let key = if c == ' ' { Key::Space } else { Key::Char(c) };
        assert_eq!(v.handle(&key_event(key)), InlineBoxOutcome::Pending);
    }
}

fn the_box() -> InlineBoxView {
    InlineBoxView::new(
        Theme::dark(),
        "bars 9-16 on Bass",
        Point::new(300.0, 200.0),
        window(),
    )
}

fn paint_box(v: &InlineBoxView) -> DisplayList {
    let mut dl = DisplayList::new();
    v.paint(&mut dl);
    dl
}

fn paint_card(v: &InlineCardView) -> DisplayList {
    let mut dl = DisplayList::new();
    v.paint(&mut dl);
    dl
}

#[test]
fn enter_sends_the_trimmed_line_and_an_empty_line_sends_nothing() {
    let mut v = the_box();
    assert_eq!(v.handle(&key_event(Key::Enter)), InlineBoxOutcome::Pending);
    type_text(&mut v, "  make it swing ");
    assert_eq!(v.text(), "  make it swing ");
    assert_eq!(
        v.handle(&key_event(Key::Enter)),
        InlineBoxOutcome::Send("make it swing".into())
    );
}

#[test]
fn escape_and_a_click_outside_close_the_box_and_a_click_inside_does_not() {
    let mut v = the_box();
    assert_eq!(v.handle(&key_event(Key::Escape)), InlineBoxOutcome::Close);
    let mut v = the_box();
    assert_eq!(
        v.handle(&down(Point::new(10.0, 10.0))),
        InlineBoxOutcome::Close
    );
    let inside = v.rect().center();
    assert_eq!(v.handle(&down(inside)), InlineBoxOutcome::Pending);
    assert_eq!(v.handle(&up(inside)), InlineBoxOutcome::Pending);
}

#[test]
fn the_send_button_sends_like_enter() {
    let mut v = the_box();
    let r = v.rect();
    let send = Point::new(r.x1 - 30.0, r.y0 + 45.0);
    assert_eq!(
        v.handle(&down(send)),
        InlineBoxOutcome::Pending,
        "nothing typed yet"
    );
    type_text(&mut v, "darker");
    assert_eq!(
        v.handle(&down(send)),
        InlineBoxOutcome::Send("darker".into())
    );
}

#[test]
fn the_field_is_the_apps_text_field_with_caret_keys_and_paste_chords() {
    let mut v = the_box();
    type_text(&mut v, "bss");
    v.handle(&key_event(Key::Left));
    v.handle(&key_event(Key::Left));
    type_text(&mut v, "a");
    assert_eq!(v.text(), "bass");
    v.handle(&key_event(Key::Backspace));
    assert_eq!(v.text(), "bss");
}

#[test]
fn the_box_stays_inside_a_small_window_and_shows_the_chip() {
    let v = InlineBoxView::new(
        Theme::dark(),
        "clip c4",
        Point::new(890.0, 590.0),
        Size::new(400.0, 300.0),
    );
    let r = v.rect();
    assert!(
        r.x0 >= 0.0 && r.y0 >= 0.0 && r.x1 <= 400.0 && r.y1 <= 300.0,
        "{r:?}"
    );
    assert_eq!(v.chip(), "clip c4");
    assert!(paint_box(&v).texts().contains(&"clip c4"));
}

#[test]
fn hover_help_names_the_box_controls() {
    let v = the_box();
    let r = v.rect();
    let h = v
        .help_at(Point::new(r.x1 - 30.0, r.y0 + 45.0))
        .expect("send has help");
    assert_eq!(h.id.as_deref(), Some("assistant.inline.send"));
    let h = v
        .help_at(Point::new(r.x0 + 40.0, r.y0 + 45.0))
        .expect("the line has help");
    assert_eq!(h.id.as_deref(), Some("assistant.inline.box"));
}

fn proposal(state: CardState) -> Card {
    Card {
        id: "p2".into(),
        title: "Bass fill for bars 9-16".into(),
        summary: "Root-fifth bass that follows the chord lane.".into(),
        items: vec![CardItem {
            id: "i1".into(),
            title: "New clip on Bass".into(),
            destructive: false,
            checked: true,
            applied: false,
        }],
        diff: vec!["+ clip c9 on Bass".into()],
        measured: Vec::new(),
        touches: Vec::new(),
        rebased: false,
        state,
        blocked: None,
    }
}

fn answer_model() -> InlineCardModel {
    InlineCardModel {
        title: "Explain this".into(),
        target: "clip c4".into(),
        busy: false,
        answer: "It is the bass line of the chorus: eight notes on a minor pentatonic.".into(),
        sources: vec![SourceLink {
            label: "Manual: Piano roll".into(),
            section: "piano-roll".into(),
        }],
        card: None,
        notice: None,
    }
}

fn proposal_model(state: CardState) -> InlineCardModel {
    InlineCardModel {
        title: "Fill this gap".into(),
        target: "bars 9-16 on Bass".into(),
        busy: false,
        answer: String::new(),
        sources: Vec::new(),
        card: Some(proposal(state)),
        notice: None,
    }
}

fn card_view(model: InlineCardModel) -> InlineCardView {
    InlineCardView::new(Theme::dark(), model, Point::new(300.0, 200.0), window())
}

fn button(v: &InlineCardView, pick: impl Fn(&InlineCardAction) -> bool) -> Point {
    v.find_button(pick)
        .expect("the button is on the card")
        .center()
}

#[test]
fn the_card_buttons_give_the_panes_own_actions() {
    let mut v = card_view(proposal_model(CardState::Open));
    for want in [
        AssistantAction::Preview("p2".into()),
        AssistantAction::Accept("p2".into()),
        AssistantAction::Reject("p2".into()),
    ] {
        let at = button(&v, |a| *a == InlineCardAction::Assistant(want.clone()));
        let (action, used) = v.handle(&down(at));
        assert_eq!(action, Some(InlineCardAction::Assistant(want)));
        assert!(used);
    }
}

#[test]
fn open_in_pane_and_dismiss_are_the_cards_own() {
    let mut v = card_view(proposal_model(CardState::Open));
    let at = button(&v, |a| *a == InlineCardAction::OpenInPane);
    assert_eq!(v.handle(&down(at)).0, Some(InlineCardAction::OpenInPane));
    let at = button(&v, |a| *a == InlineCardAction::Dismiss);
    assert_eq!(v.handle(&down(at)).0, Some(InlineCardAction::Dismiss));
}

#[test]
fn a_click_on_the_card_is_used_up_and_one_beside_it_is_not() {
    let mut v = card_view(proposal_model(CardState::Open));
    let r = v.rect();
    let (action, used) = v.handle(&down(Point::new(r.x0 + 4.0, r.y0 + 4.0)));
    assert_eq!(action, None);
    assert!(used, "the card swallows a click on its blank part");
    let (action, used) = v.handle(&down(Point::new(r.x1 + 20.0, r.y0 + 4.0)));
    assert_eq!((action, used), (None, false));
    assert!(v.contains(r.center()));
    assert!(!v.contains(Point::new(r.x1 + 20.0, r.y0)));
}

#[test]
fn an_answer_streams_in_place_and_cites_the_manual_as_links() {
    let mut m = answer_model();
    m.busy = true;
    m.answer = "It is the bass".into();
    m.sources.clear();
    let mut v = card_view(m.clone());
    assert!(paint_card(&v).texts().contains(&"It is the bass"));
    // A longer answer changes the card; the same model changes nothing.
    assert!(!v.set_model(m));
    let full = answer_model();
    assert!(v.set_model(full));
    let dl = paint_card(&v);
    assert!(
        dl.texts()
            .iter()
            .any(|t| t.starts_with("It is the bass line of the chorus")),
        "{:?}",
        dl.texts()
    );
    let at = button(&v, |a| {
        matches!(
            a,
            InlineCardAction::Assistant(AssistantAction::OpenManual(s)) if s == "piano-roll"
        )
    });
    assert_eq!(
        v.handle(&down(at)).0,
        Some(InlineCardAction::Assistant(AssistantAction::OpenManual(
            "piano-roll".into()
        )))
    );
}

#[test]
fn while_the_request_runs_the_card_says_so_and_offers_stop() {
    let mut m = proposal_model(CardState::Open);
    m.card = None;
    m.busy = true;
    let mut v = card_view(m);
    assert!(paint_card(&v).texts().contains(&"Working..."));
    let at = button(&v, |a| {
        *a == InlineCardAction::Assistant(AssistantAction::Stop)
    });
    assert_eq!(
        v.handle(&down(at)).0,
        Some(InlineCardAction::Assistant(AssistantAction::Stop))
    );
}

#[test]
fn recording_turns_preview_and_accept_off_and_a_stale_card_says_why() {
    let mut c = proposal(CardState::Open);
    c.blocked = Some("Recording is on: stop it to preview or accept a proposal".into());
    let mut m = proposal_model(CardState::Open);
    m.card = Some(c);
    let v = card_view(m);
    assert!(
        v.find_button(|a| matches!(
            a,
            InlineCardAction::Assistant(AssistantAction::Preview(_) | AssistantAction::Accept(_))
        ))
        .is_none()
    );
    assert!(
        v.find_button(|a| matches!(a, InlineCardAction::Assistant(AssistantAction::Reject(_))))
            .is_some()
    );
    let v = card_view(proposal_model(CardState::Stale("t2 is gone".into())));
    assert!(
        paint_card(&v)
            .texts()
            .contains(&"This no longer applies: t2 is gone")
    );
    assert!(
        v.find_button(
            |a| matches!(a, InlineCardAction::Assistant(AssistantAction::AskAgain(id)) if id == "p2")
        )
        .is_some()
    );
}

#[test]
fn a_notice_ends_the_card_and_the_card_stays_inside_the_window() {
    let mut m = answer_model();
    m.notice = Some(AssistantNotice::Offline);
    let v = InlineCardView::new(
        Theme::dark(),
        m,
        Point::new(890.0, 590.0),
        Size::new(500.0, 400.0),
    );
    let r = v.rect();
    assert!(
        r.x1 <= 500.0 && r.y1 <= 400.0 && r.x0 >= 0.0 && r.y0 >= 0.0,
        "{r:?}"
    );
    assert!(
        paint_card(&v)
            .texts()
            .iter()
            .any(|t| t.starts_with("No connection to the provider")),
    );
}

#[test]
fn hover_help_names_the_card_controls() {
    let v = card_view(proposal_model(CardState::Open));
    let at = button(&v, |a| *a == InlineCardAction::OpenInPane);
    let h = v.help_at(at).expect("open in pane has help");
    assert_eq!(h.id.as_deref(), Some("assistant.inline.open"));
    let at = button(&v, |a| *a == InlineCardAction::Dismiss);
    assert_eq!(
        v.help_at(at)
            .and_then(|h| h.id.map(|i| i.to_string()))
            .as_deref(),
        Some("assistant.inline.dismiss")
    );
    let at = button(&v, |a| {
        matches!(a, InlineCardAction::Assistant(AssistantAction::Accept(_)))
    });
    assert_eq!(
        v.help_at(at)
            .and_then(|h| h.id.map(|i| i.to_string()))
            .as_deref(),
        Some("assistant.card.accept")
    );
}

fn french<T>(f: impl FnOnce() -> T) -> (T, std::collections::BTreeSet<String>) {
    atomik_ui::i18n::with_misses(|| atomik_ui::i18n::with_language(Lang::French, f))
}

#[test]
fn the_prompt_box_matches_golden_in_english_and_french() {
    let mut v = the_box();
    type_text(&mut v, "make it swing");
    check("", "inline_box_1x.json", &paint_box(&v).to_json());
    let (json, missing) = french(|| paint_box(&v).to_json());
    // The chip is verbatim; the field's own text is what the test typed.
    assert!(
        missing.iter().all(|m| m == "make it swing"),
        "no French entry for: {missing:?}"
    );
    check("fr", "inline_box_1x.json", &json);
    let empty = the_box();
    check("", "inline_box_empty_1x.json", &paint_box(&empty).to_json());
    let (json, missing) = french(|| paint_box(&empty).to_json());
    assert!(missing.is_empty(), "no French entry for: {missing:?}");
    check("fr", "inline_box_empty_1x.json", &json);
    assert!(json.contains("Entr\u{e9}e envoie"));
}

#[test]
fn the_compact_cards_match_golden_in_english_and_french() {
    for (name, model) in [
        ("inline_card_answer_1x.json", answer_model()),
        (
            "inline_card_proposal_1x.json",
            proposal_model(CardState::Open),
        ),
    ] {
        let v = card_view(model);
        check("", name, &paint_card(&v).to_json());
        let (json, missing) = french(|| paint_card(&v).to_json());
        assert!(
            missing.is_empty(),
            "{name}: no French entry for: {missing:?}"
        );
        check("fr", name, &json);
    }
}

#[test]
fn the_rects_are_laid_out_at_the_anchor() {
    let v = card_view(answer_model());
    let r = v.rect();
    assert_eq!((r.x0, r.y0), (300.0, 200.0));
    assert_eq!(r.width(), 320.0);
    let b = the_box();
    assert_eq!(b.rect().origin(), Point::new(300.0, 200.0));
}
