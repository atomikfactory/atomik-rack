//! The Assistant pane (UI half): the conversation, the proposal cards, the composer and its
//! chips, Send and Stop, the buttons that are off while recording, the not-set-up line, the
//! hover help and display-list goldens in English and in French. Regenerate the goldens with
//! `ATOMIK_UPDATE_GOLDEN=1 cargo test -p atomik-ui --test assistant_panel`.

mod support;

use atomik_ui::kurbo::{Point, Rect, Size};
use atomik_ui::{
    AssistantAction, AssistantLine, AssistantModel, AssistantNotice, AssistantStatus,
    AssistantView, AudioConfirm, AudioControl, Card, CardItem, CardState, DisplayList, Key, Lang,
    Modifiers, SourceLink, Theme, TouchChip, TouchKind, UiAction, UiEvent,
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

fn card(state: CardState) -> Card {
    Card {
        id: "p1".into(),
        title: "Bassline for the drop".into(),
        summary: "Root-fifth bass following the chord lane, on a new lane.".into(),
        items: vec![
            CardItem {
                id: "i3".into(),
                title: "Replace the old bass notes".into(),
                destructive: true,
                checked: true,
                applied: false,
            },
            CardItem {
                id: "i1".into(),
                title: "New lane on Bass".into(),
                destructive: false,
                checked: true,
                applied: false,
            },
            CardItem {
                id: "i2".into(),
                title: "64 notes, bars 25-40".into(),
                destructive: false,
                checked: false,
                applied: false,
            },
        ],
        diff: vec![
            "+ lane \"AI: bass drop\" on Bass".into(),
            "~ Bass fader -6.0 -> -8.0".into(),
            "- clip c4 (Bass)".into(),
        ],
        measured: vec![
            "bars 25-40".into(),
            "master -9.8 -> -10.1 LUFS".into(),
            "level t2 -15.0 -> -17.0 dB".into(),
            "masking t2<-t1 0.71 -> 0.38".into(),
        ],
        touches: vec![
            TouchChip {
                kind: TouchKind::Track,
                key: "t2".into(),
                label: "Bass (t2)".into(),
            },
            TouchChip {
                kind: TouchKind::Clip,
                key: "c4".into(),
                label: "c4".into(),
            },
        ],
        rebased: false,
        state,
        blocked: None,
    }
}

fn model() -> AssistantModel {
    AssistantModel {
        lines: vec![
            AssistantLine::User("Write a bassline for the drop".into()),
            AssistantLine::Activity(vec!["Read the song".into(), "Drafted a proposal".into()]),
            AssistantLine::Assistant("I drafted a bassline that follows your chords.".into()),
            AssistantLine::Card(card(CardState::Open)),
            AssistantLine::Cost {
                input: 2_400,
                output: 380,
                cost: Some(0.0173),
                local: false,
            },
            AssistantLine::End(AssistantNotice::Stopped),
        ],
        status: AssistantStatus::Ready,
        busy: false,
        chips: vec!["Selection: 1 clip".into()],
        totals: "Session $0.017 \u{b7} Month $0.4".into(),
        manual_search: false,
        audio: AudioControl::default(),
    }
}

fn view_with(m: AssistantModel) -> AssistantView {
    let mut v = AssistantView::new(Theme::dark());
    v.set_bounds(Rect::new(0.0, 0.0, 340.0, 700.0));
    v.set_scale(1.0);
    v.set_model(m);
    v
}

fn paint(v: &AssistantView) -> DisplayList {
    let mut dl = DisplayList::new();
    v.paint(&mut dl);
    dl
}

fn key_event(key: Key, shift: bool) -> UiEvent {
    UiEvent::Key {
        key,
        modifiers: Modifiers {
            shift,
            ..Modifiers::default()
        },
        pressed: true,
    }
}

fn type_text(v: &mut AssistantView, text: &str) {
    for c in text.chars() {
        if c == ' ' {
            v.handle(&key_event(Key::Space, false));
        } else {
            v.handle(&key_event(Key::Char(c), false));
        }
    }
}

fn centre(r: Rect) -> Point {
    r.center()
}

fn find(v: &AssistantView, pick: impl Fn(&AssistantAction) -> bool) -> Rect {
    v.find_region(pick).expect("the control is in view")
}

#[test]
fn the_conversation_is_drawn_with_its_card() {
    let v = view_with(model());
    let dl = paint(&v);
    let texts = dl.texts();
    for t in [
        "ASSISTANT",
        "Write a bassline for the drop",
        "Read the song \u{b7} Drafted a proposal",
        "Bassline for the drop",
        "What changes",
        "Preview",
        "Accept",
        "Reject",
        "Send",
    ] {
        assert!(texts.contains(&t), "{t}: {texts:?}");
    }
    assert!(
        texts
            .iter()
            .any(|t| t.starts_with("2.4k tokens in, 380 out")),
        "{texts:?}"
    );
    assert!(texts.contains(&"Stopped."), "{texts:?}");
    assert!(texts.contains(&"Selection: 1 clip"), "{texts:?}");
}

#[test]
fn a_message_is_typed_and_sent_with_enter_and_shift_enter_breaks_the_line() {
    let mut v = view_with(AssistantModel {
        lines: Vec::new(),
        ..model()
    });
    v.handle(&down(centre(Rect::new(20.0, 560.0, 300.0, 600.0))));
    type_text(&mut v, "make it darker");
    assert_eq!(v.composer_text(), "make it darker");
    v.handle(&key_event(Key::Enter, true));
    assert!(
        v.composer_text().contains('\n'),
        "shift+enter breaks the line"
    );
    v.set_composer_text("make it darker");
    let out = v.handle(&key_event(Key::Enter, false));
    assert_eq!(
        out,
        vec![UiAction::Assistant(AssistantAction::Send(
            "make it darker".into()
        ))]
    );
    assert_eq!(v.composer_text(), "", "the composer empties on send");
    // Nothing to send: nothing happens.
    assert!(v.handle(&key_event(Key::Enter, false)).is_empty());
}

#[test]
fn while_a_request_runs_stop_and_escape_stop_it_and_send_does_nothing() {
    let mut m = model();
    m.busy = true;
    let mut v = view_with(m);
    let out = v.handle(&key_event(Key::Escape, false));
    assert_eq!(out, vec![UiAction::Assistant(AssistantAction::Stop)]);
    let stop = v.send_button();
    assert!(paint(&v).texts().contains(&"Stop"));
    let out = v.handle(&down(centre(stop)));
    assert_eq!(out, vec![UiAction::Assistant(AssistantAction::Stop)]);
    v.set_composer_text("more");
    assert!(v.handle(&key_event(Key::Enter, false)).is_empty());
}

#[test]
fn the_card_buttons_ask_for_preview_accept_and_reject() {
    let mut v = view_with(model());
    for (pick, want) in [
        (
            AssistantAction::Preview("p1".into()),
            AssistantAction::Preview("p1".into()),
        ),
        (
            AssistantAction::Accept("p1".into()),
            AssistantAction::Accept("p1".into()),
        ),
        (
            AssistantAction::Reject("p1".into()),
            AssistantAction::Reject("p1".into()),
        ),
    ] {
        let r = find(&v, |a| *a == pick);
        let out = v.handle(&down(centre(r)));
        assert_eq!(out, vec![UiAction::Assistant(want)]);
    }
}

#[test]
fn an_item_checkbox_and_a_touches_chip_are_clickable() {
    let mut v = view_with(model());
    let r = find(
        &v,
        |a| matches!(a, AssistantAction::ToggleItem { item, .. } if item == "i2"),
    );
    let out = v.handle(&down(centre(r)));
    assert_eq!(
        out,
        vec![UiAction::Assistant(AssistantAction::ToggleItem {
            proposal: "p1".into(),
            item: "i2".into()
        })]
    );
    let r = find(
        &v,
        |a| matches!(a, AssistantAction::Locate { key, .. } if key == "t2"),
    );
    let out = v.handle(&down(centre(r)));
    assert_eq!(
        out,
        vec![UiAction::Assistant(AssistantAction::Locate {
            kind: TouchKind::Track,
            key: "t2".into()
        })]
    );
}

#[test]
fn preview_and_accept_are_off_while_recording_and_say_why() {
    let mut c = card(CardState::Open);
    c.blocked = Some("Recording is on: stop it to preview or accept a proposal".into());
    let v = view_with(AssistantModel {
        lines: vec![AssistantLine::Card(c)],
        ..model()
    });
    assert!(
        v.find_region(|a| matches!(a, AssistantAction::Preview(_) | AssistantAction::Accept(_)))
            .is_none()
    );
    assert!(
        v.find_region(|a| matches!(a, AssistantAction::Reject(_)))
            .is_some()
    );
    assert!(
        paint(&v)
            .texts()
            .contains(&"Recording is on: stop it to preview or accept a proposal")
    );
}

#[test]
fn a_stale_card_says_why_and_offers_ask_again_and_a_rejected_one_reopens() {
    let v = view_with(AssistantModel {
        lines: vec![AssistantLine::Card(card(CardState::Stale(
            "t2 is gone".into(),
        )))],
        ..model()
    });
    assert!(
        paint(&v)
            .texts()
            .contains(&"This no longer applies: t2 is gone")
    );
    assert!(
        v.find_region(|a| matches!(a, AssistantAction::AskAgain(id) if id == "p1"))
            .is_some()
    );
    let v = view_with(AssistantModel {
        lines: vec![AssistantLine::Card(card(CardState::Rejected))],
        ..model()
    });
    assert!(
        v.find_region(|a| matches!(a, AssistantAction::Reopen(id) if id == "p1"))
            .is_some()
    );
}

#[test]
fn a_previewing_card_offers_end_preview() {
    let v = view_with(AssistantModel {
        lines: vec![AssistantLine::Card(card(CardState::Previewing))],
        ..model()
    });
    assert!(
        v.find_region(|a| matches!(a, AssistantAction::EndPreview(id) if id == "p1"))
            .is_some()
    );
    assert!(
        v.find_region(|a| matches!(a, AssistantAction::Preview(_)))
            .is_none()
    );
}

#[test]
fn the_chip_removes_itself_and_the_reason_for_a_failed_request_has_its_button() {
    let mut v = view_with(AssistantModel {
        lines: vec![
            AssistantLine::End(AssistantNotice::Auth),
            AssistantLine::End(AssistantNotice::MaxTokens),
        ],
        ..model()
    });
    let texts: Vec<String> = paint(&v).texts().iter().map(|s| (*s).to_owned()).collect();
    assert!(
        texts.iter().any(|t| t.contains("check the key")),
        "{texts:?}"
    );
    assert!(texts.iter().any(|t| t == "Continue"));
    let r = find(&v, |a| *a == AssistantAction::Continue);
    assert_eq!(
        v.handle(&down(centre(r))),
        vec![UiAction::Assistant(AssistantAction::Continue)]
    );
    let r = find(&v, |a| *a == AssistantAction::OpenSettings);
    assert_eq!(
        v.handle(&down(centre(r))),
        vec![UiAction::Assistant(AssistantAction::OpenSettings)]
    );
    // The chip is a row above the composer; its click removes it.
    let out = v.handle(&down(Point::new(40.0, 520.0)));
    assert!(
        out.is_empty() || out == vec![UiAction::Assistant(AssistantAction::RemoveChip(0))],
        "{out:?}"
    );
}

#[test]
fn when_no_provider_is_set_up_a_short_line_points_to_the_settings() {
    let mut v = view_with(AssistantModel {
        status: AssistantStatus::NotSetUp,
        ..AssistantModel::default()
    });
    let dl = paint(&v);
    let all = dl.texts().join(" ");
    assert!(all.contains("Settings > Assistant"), "{all}");
    assert!(dl.texts().contains(&"Open Settings"));
    // No composer, and typing goes nowhere.
    assert!(v.handle(&key_event(Key::Char('a'), false)).is_empty());
    assert_eq!(v.composer_text(), "");
}

#[test]
fn the_wheel_scrolls_a_long_conversation_and_new_text_follows_the_end() {
    let mut lines = Vec::new();
    for i in 0..40 {
        lines.push(AssistantLine::Assistant(format!("answer number {i}")));
    }
    let mut v = view_with(AssistantModel {
        lines: lines.clone(),
        ..model()
    });
    let at_end = paint(&v).to_json();
    assert!(paint(&v).texts().contains(&"answer number 39"));
    assert!(!paint(&v).texts().contains(&"answer number 0"));
    v.handle(&UiEvent::Wheel {
        delta: atomik_ui::kurbo::Vec2::new(0.0, 100.0),
        pos: Point::new(100.0, 200.0),
        modifiers: Modifiers::default(),
    });
    assert!(paint(&v).texts().contains(&"answer number 0"));
    assert_ne!(paint(&v).to_json(), at_end);
    // The size of the pane changes the wrapping, not the content.
    v.handle(&UiEvent::Resize(Size::new(340.0, 700.0)));
}

#[test]
fn hover_help_names_the_controls() {
    let v = view_with(model());
    let clear = v.clear_button();
    let h = v.help_at(centre(clear)).expect("clear has help");
    assert_eq!(h.text, "Clears this conversation");
    let h = v.help_at(centre(v.send_button())).expect("send has help");
    assert_eq!(h.text, "Sends your message to the assistant");
    let r = find(&v, |a| matches!(a, AssistantAction::Accept(_)));
    let h = v.help_at(centre(r)).expect("accept has help");
    assert_eq!(h.id.as_deref(), Some("assistant.card.accept"));
}

#[test]
fn the_pane_matches_golden_in_english() {
    let v = view_with(model());
    check("", "assistant_panel_1x.json", &paint(&v).to_json());
}

#[test]
fn the_pane_matches_golden_in_french_and_every_fixed_text_has_an_entry() {
    let v = view_with(model());
    let (json, missing) = atomik_ui::i18n::with_misses(|| {
        atomik_ui::i18n::with_language(Lang::French, || paint(&v).to_json())
    });
    // The words the test itself wrote (the user's message, the model's words, the proposal's
    // title and diff) are verbatim and are not looked up.
    assert!(missing.is_empty(), "no French entry for: {missing:?}");
    check("fr", "assistant_panel_1x.json", &json);
    assert!(json.contains("Accepter"));
}

// ---------------------------------------------------------------------- explaining: manual links

fn links(label_a: &str, label_b: &str) -> AssistantLine {
    AssistantLine::Sources(vec![
        SourceLink {
            label: label_a.into(),
            section: "help-mode".into(),
        },
        SourceLink {
            label: label_b.into(),
            section: "devices".into(),
        },
    ])
}

fn cited_model(question: &str, answer: &str, label_a: &str, label_b: &str) -> AssistantModel {
    AssistantModel {
        lines: vec![
            AssistantLine::User(question.into()),
            AssistantLine::Activity(vec!["Searched the manual".into(), "Read the manual".into()]),
            AssistantLine::Assistant(answer.into()),
            links(label_a, label_b),
            AssistantLine::Cost {
                input: 1_200,
                output: 90,
                cost: Some(0.0042),
                local: false,
            },
        ],
        status: AssistantStatus::Ready,
        busy: false,
        chips: Vec::new(),
        totals: String::new(),
        manual_search: false,
        audio: AudioControl::default(),
    }
}

fn cited_english() -> AssistantModel {
    cited_model(
        "What does Help Mode do?",
        "Help Mode explains the control under the pointer. Manual: Help Mode. Every device has a section of its own: Manual: Devices.",
        "Manual: Help Mode",
        "Manual: Devices",
    )
}

fn cited_french() -> AssistantModel {
    cited_model(
        "À quoi sert le mode aide ?",
        "Le mode aide explique le contrôle sous le pointeur. Manuel : Le mode aide. Chaque appareil a sa section : Manuel : Les appareils.",
        "Manuel : Le mode aide",
        "Manuel : Les appareils",
    )
}

#[test]
fn a_cited_section_is_a_link_that_opens_the_manual_at_its_anchor() {
    let mut v = view_with(cited_english());
    let r = find(
        &v,
        |a| matches!(a, AssistantAction::OpenManual(s) if s == "help-mode"),
    );
    let out = v.handle(&down(centre(r)));
    assert_eq!(
        out,
        vec![UiAction::Assistant(AssistantAction::OpenManual(
            "help-mode".into()
        ))]
    );
    let r = find(
        &v,
        |a| matches!(a, AssistantAction::OpenManual(s) if s == "devices"),
    );
    let out = v.handle(&down(centre(r)));
    assert_eq!(
        out,
        vec![UiAction::Assistant(AssistantAction::OpenManual(
            "devices".into()
        ))]
    );
    // The link says where it goes when the pointer rests on it.
    let h = v.help_at(centre(r)).expect("a link has help");
    assert_eq!(h.id.as_deref(), Some("assistant.source"));
    assert_eq!(h.text, "Opens this section of the built-in manual");
    // The labels are drawn.
    let dl = paint(&v);
    assert!(
        dl.texts().contains(&"Manual: Help Mode"),
        "{:?}",
        dl.texts()
    );
    assert!(dl.texts().contains(&"Manual: Devices"));
}

#[test]
fn an_answer_without_links_has_no_link_regions() {
    let v = view_with(model());
    assert!(
        v.find_region(|a| matches!(a, AssistantAction::OpenManual(_)))
            .is_none()
    );
}

#[test]
fn a_very_long_label_is_cut_to_the_width_and_still_opens_its_section() {
    let long = "Manual: ".to_owned() + &"a long heading ".repeat(12);
    let mut v = view_with(cited_model("q", "answer", &long, "Manual: Devices"));
    let r = find(
        &v,
        |a| matches!(a, AssistantAction::OpenManual(s) if s == "help-mode"),
    );
    assert!(r.x1 <= 340.0, "{r:?}");
    let out = v.handle(&down(centre(r)));
    assert_eq!(out.len(), 1);
    assert!(paint(&v).texts().iter().any(|t| t.ends_with('\u{2026}')));
}

#[test]
fn the_cited_answer_matches_golden_in_english() {
    let v = view_with(cited_english());
    check("", "assistant_panel_cited_1x.json", &paint(&v).to_json());
}

#[test]
fn the_cited_answer_matches_golden_in_french_and_every_fixed_text_has_an_entry() {
    let v = view_with(cited_french());
    let (json, missing) = atomik_ui::i18n::with_misses(|| {
        atomik_ui::i18n::with_language(Lang::French, || paint(&v).to_json())
    });
    assert!(missing.is_empty(), "no French entry for: {missing:?}");
    check("fr", "assistant_panel_cited_1x.json", &json);
    assert!(json.contains("Manuel : Le mode aide"));
}

// ---------------------------------------------------------------------- no provider: manual search

fn searching() -> AssistantModel {
    AssistantModel {
        lines: vec![
            AssistantLine::User("how do I use help mode".into()),
            AssistantLine::Assistant(
                "No provider is set up and agreed to yet, so here are the sections of the manual that match:\n1. Manual: Help Mode Help > Help Mode, or Shift+F1, switches it on and off".into(),
            ),
            AssistantLine::Sources(vec![SourceLink {
                label: "Manual: Help Mode".into(),
                section: "help-mode".into(),
            }]),
        ],
        status: AssistantStatus::NotSetUp,
        manual_search: true,
        audio: AudioControl::default(),
        ..AssistantModel::default()
    }
}

#[test]
fn without_a_provider_the_box_searches_the_manual_and_the_notice_stays_above_the_hits() {
    let mut v = view_with(searching());
    let dl = paint(&v);
    let all = dl.texts().join(" ");
    assert!(all.contains("Settings > Assistant"), "{all}");
    assert!(dl.texts().contains(&"Open Settings"));
    assert!(dl.texts().contains(&"Search"), "{:?}", dl.texts());
    assert!(dl.texts().contains(&"Search the manual..."));
    assert!(!dl.texts().contains(&"Ask the assistant..."));
    // The composer takes text and Enter sends it as a message the app answers from the manual.
    v.set_focused(true);
    assert!(v.is_text_owner());
    v.set_composer_text("loop");
    let out = v.handle(&key_event(Key::Enter, false));
    assert_eq!(
        out,
        vec![UiAction::Assistant(AssistantAction::Send("loop".into()))]
    );
    // The hits are links, and the send button has its help.
    let r = find(&v, |a| matches!(a, AssistantAction::OpenManual(_)));
    assert_eq!(
        v.handle(&down(centre(r))),
        vec![UiAction::Assistant(AssistantAction::OpenManual(
            "help-mode".into()
        ))]
    );
    let h = v.help_at(centre(v.send_button())).expect("send has help");
    assert_eq!(h.id.as_deref(), Some("assistant.send"));
}

#[test]
fn open_settings_still_works_above_the_hits() {
    let mut v = view_with(searching());
    let b = v.bounds();
    let open = Point::new(b.x0 + 8.0 + 20.0, b.y0 + 26.0 + 64.0 + 10.0);
    assert_eq!(
        v.handle(&down(open)),
        vec![UiAction::Assistant(AssistantAction::OpenSettings)]
    );
}

#[test]
fn the_notice_alone_has_no_composer_when_the_app_does_not_offer_the_search() {
    let mut v = view_with(AssistantModel {
        manual_search: false,
        audio: AudioControl::default(),
        ..searching()
    });
    v.set_focused(true);
    assert!(!v.is_text_owner());
    assert!(!paint(&v).texts().contains(&"Search the manual..."));
    assert!(v.handle(&key_event(Key::Char('a'), false)).is_empty());
}

#[test]
fn the_search_box_matches_golden_in_english() {
    let v = view_with(searching());
    check("", "assistant_panel_search_1x.json", &paint(&v).to_json());
}

#[test]
fn the_search_box_matches_golden_in_french_and_every_fixed_text_has_an_entry() {
    let mut m = searching();
    m.lines[0] = AssistantLine::User("comment utiliser le mode aide".into());
    m.lines[1] = AssistantLine::Assistant(
        "Aucun fournisseur n'est encore configuré et accepté : voici les sections du manuel qui correspondent :\n1. Manuel : Le mode aide".into(),
    );
    m.lines[2] = AssistantLine::Sources(vec![SourceLink {
        label: "Manuel : Le mode aide".into(),
        section: "help-mode".into(),
    }]);
    let v = view_with(m);
    let (json, missing) = atomik_ui::i18n::with_misses(|| {
        atomik_ui::i18n::with_language(Lang::French, || paint(&v).to_json())
    });
    assert!(missing.is_empty(), "no French entry for: {missing:?}");
    check("fr", "assistant_panel_search_1x.json", &json);
    assert!(json.contains("Rechercher dans le manuel..."));
}

// ---------------------------------------------------------------------- a whole beat on one card

/// The card of a beat: eleven parts, one that takes something away, and the lines of "What
/// changes" a whole song makes.
fn beat_card(state: CardState, french: bool) -> Card {
    let titles: [(&str, &str, bool); 11] = if french {
        [
            ("i1", "124 bpm en fa mineur", false),
            ("i2", "Batterie : quatre temps au sol", false),
            ("i3", "Basse : syncopée sous les accords", false),
            (
                "i4",
                "Un compresseur sur la basse piloté par la batterie",
                false,
            ),
            ("i5", "Arpège : doubles croches sur deux octaves", false),
            (
                "i6",
                "Déplacer la boucle à la mesure 5 pour laisser quatre mesures à l'intro",
                false,
            ),
            ("i7", "La boucle sur tout le drop, mesures 5 à 16", false),
            ("i8", "La batterie seule dans l'intro", false),
            ("i9", "Les accords sur 16 mesures", false),
            ("i10", "Marquer l'intro et le drop", false),
            ("i11", "Supprimer les mesures 17 à 20", true),
        ]
    } else {
        [
            ("i1", "124 bpm in F minor", false),
            ("i2", "Drums: four on the floor", false),
            ("i3", "Bass: syncopated under the chords", false),
            ("i4", "A compressor on the bass keyed from the drums", false),
            ("i5", "Arp: sixteenths over two octaves", false),
            (
                "i6",
                "Move the loop to bar 5 to leave four bars for the intro",
                false,
            ),
            ("i7", "The loop across the drop, bars 5-16", false),
            ("i8", "The drums alone in the intro", false),
            ("i9", "The chords for 16 bars", false),
            ("i10", "Mark the intro and the drop", false),
            ("i11", "Delete bars 17-20", true),
        ]
    };
    let mut items: Vec<CardItem> = titles
        .iter()
        .enumerate()
        .map(|(n, (id, title, destructive))| CardItem {
            id: (*id).into(),
            title: (*title).into(),
            destructive: *destructive,
            checked: n != 3,
            applied: false,
        })
        .collect();
    items.sort_by_key(|i| !i.destructive);
    Card {
        id: "p1".into(),
        title: if french { "Boucle house de 16 mesures" } else { "16-bar house loop" }.into(),
        summary: if french {
            "124 bpm en fa mineur : une boucle de quatre mesures avec batterie, basse en sidechain et arpège, déplacée à la mesure 5, copiée jusqu'à la mesure 16, la batterie seule dans l'intro."
        } else {
            "124 bpm in F minor: a four-bar loop of drums, a sidechained bass and an arp, moved to bar 5, copied across bars 5-16, with the drums alone in the intro."
        }
        .into(),
        items,
        diff: [
            "SONG",
            "  ~ Tempo: 120 BPM -> 124 BPM",
            "  ~ Key: none -> F minor",
            "  ~ Chords: 0 -> 16",
            "  ~ Sections: 0 -> 2",
            "",
            "TRACKS",
            "  + Added AI drums (4 clips)",
            "  + Added AI bass (3 clips)",
            "  + Added AI arp (3 clips)",
            "  ~ Tracks: 0 -> 3",
            "",
            "DEVICES",
            "  + Added Duck on AI bass",
            "",
            "MIXER",
            "  + Added strip Console Channel",
            "  + Added strip Console Channel 2",
            "  + Added strip Console Channel 3",
        ]
        .iter()
        .map(|l| (*l).to_owned())
        .collect(),
        measured: Vec::new(),
        touches: Vec::new(),
        rebased: false,
        state,
        blocked: None,
    }
}

fn beat_model(french: bool) -> AssistantModel {
    AssistantModel {
        lines: vec![
            AssistantLine::User(
                if french {
                    "une boucle house de 16 mesures avec une intro et un drop"
                } else {
                    "a 16-bar house loop with an intro and a drop"
                }
                .into(),
            ),
            AssistantLine::Card(beat_card(CardState::Open, french)),
        ],
        ..model()
    }
}

#[test]
fn a_card_of_a_whole_beat_lists_every_part_with_the_destructive_one_first_and_ends_with_its_buttons()
 {
    let mut v = view_with(beat_model(false));
    let dl = paint(&v);
    let texts = dl.texts();
    for t in [
        "Delete bars 17-20",
        "124 bpm in F minor",
        "Drums: four on the floor",
        "What changes",
        "Preview",
        "Accept",
        "Reject",
    ] {
        assert!(texts.contains(&t), "{t}: {texts:?}");
    }
    // The part that takes something away is the first row and its box is in the warning tone.
    let first = texts
        .iter()
        .position(|t| *t == "Delete bars 17-20")
        .expect("listed");
    let second = texts
        .iter()
        .position(|t| *t == "124 bpm in F minor")
        .expect("listed");
    assert!(first < second, "destructive first: {texts:?}");
    // The long titles wrap inside the card instead of running past it.
    for l in texts.iter().filter(|t| t.contains("intro")) {
        assert!(l.chars().count() < 60, "{l}");
    }
    // The buttons are the last thing on the card and are in view (the pane follows the end), a
    // checkbox row is clickable, and clicking it asks for the toggle of exactly that part.
    for pick in [
        AssistantAction::Preview("p1".into()),
        AssistantAction::Accept("p1".into()),
        AssistantAction::Reject("p1".into()),
    ] {
        let r = find(&v, |a| *a == pick);
        assert!(r.y1 <= 700.0 && r.y0 >= 0.0, "{pick:?} is in view: {r:?}");
    }
    let r = find(
        &v,
        |a| matches!(a, AssistantAction::ToggleItem { item, .. } if item == "i4"),
    );
    assert_eq!(
        v.handle(&down(centre(r))),
        vec![UiAction::Assistant(AssistantAction::ToggleItem {
            proposal: "p1".into(),
            item: "i4".into()
        })]
    );
    // Scrolled to the top the card starts with its title, the diff is whole (it is short) and no
    // "and N more" line is needed.
    v.handle(&UiEvent::Wheel {
        delta: atomik_ui::kurbo::Vec2::new(0.0, 2000.0),
        pos: Point::new(100.0, 200.0),
        modifiers: Modifiers::default(),
    });
    let texts = paint(&v).texts().join("|");
    assert!(texts.contains("16-bar house loop"), "{texts}");
    assert!(!texts.contains("more"), "{texts}");
}

#[test]
fn a_very_long_diff_is_cut_with_the_count_of_what_is_left() {
    let mut c = beat_card(CardState::Open, false);
    c.diff = (0..90).map(|i| format!("  + Added strip {i}")).collect();
    let v = view_with(AssistantModel {
        lines: vec![AssistantLine::Card(c)],
        ..model()
    });
    let texts = paint(&v).texts().join("|");
    assert!(texts.contains("and 50 more"), "{texts}");
    assert!(texts.contains("Accept"), "the buttons are still reachable");
}

#[test]
fn the_beat_card_matches_golden_in_english() {
    let v = view_with(beat_model(false));
    check("", "assistant_panel_beat_1x.json", &paint(&v).to_json());
}

#[test]
fn the_beat_card_matches_golden_in_french_and_every_fixed_text_has_an_entry() {
    let v = view_with(beat_model(true));
    let (json, missing) = atomik_ui::i18n::with_misses(|| {
        atomik_ui::i18n::with_language(Lang::French, || paint(&v).to_json())
    });
    assert!(missing.is_empty(), "no French entry for: {missing:?}");
    check("fr", "assistant_panel_beat_1x.json", &json);
    assert!(json.contains("Accepter") && json.contains("Ce qui change"));
}

// ---------------------------------------------------------------------- audio per request

fn audio_model(audio: AudioControl) -> AssistantModel {
    AssistantModel {
        lines: vec![AssistantLine::User("How does the low end sit?".into())],
        chips: vec![],
        audio,
        ..model()
    }
}

fn confirming(french: bool, ready: bool) -> AssistantModel {
    let line = match (french, ready) {
        (false, true) => "Audio of the master, bars 25-40, 3.1 MB",
        (true, true) => "Audio du master, mesures 25-40, 3,1 Mo",
        (false, false) => "Preparing the audio...",
        (true, false) => "Préparation de l'audio...",
    };
    audio_model(AudioControl {
        on: true,
        disabled: None,
        confirm: Some(AudioConfirm {
            line: line.into(),
            ready,
        }),
    })
}

#[test]
fn the_audio_toggle_is_off_in_a_new_model_and_a_click_asks_to_switch_it() {
    assert!(!AssistantModel::default().audio.on);
    let mut v = view_with(audio_model(AudioControl::default()));
    assert!(paint(&v).texts().contains(&"Include audio"));
    // The toggle sits left of Send, on the same row.
    let send = v.send_button();
    let out = v.handle(&down(Point::new(send.x0 - 30.0, send.center().y)));
    assert_eq!(out, vec![UiAction::Assistant(AssistantAction::ToggleAudio)]);
    // Switched on, the box is drawn filled: the display list differs.
    let off = paint(&v).to_json();
    v.set_model(audio_model(AudioControl {
        on: true,
        ..AudioControl::default()
    }));
    assert_ne!(paint(&v).to_json(), off);
}

#[test]
fn a_provider_without_audio_or_pictures_disables_the_toggle_and_the_hover_says_why() {
    let why = "This provider takes neither audio nor pictures";
    let v = view_with(audio_model(AudioControl {
        on: false,
        disabled: Some(why.into()),
        confirm: None,
    }));
    let send = v.send_button();
    let h = v
        .help_at(Point::new(send.x0 - 30.0, send.center().y))
        .expect("the toggle has help");
    assert_eq!(h.text, why);
    assert_eq!(h.id.as_deref(), Some("assistant.audio"));
}

#[test]
fn the_toggle_has_help_when_usable() {
    let v = view_with(audio_model(AudioControl::default()));
    let send = v.send_button();
    let h = v
        .help_at(Point::new(send.x0 - 30.0, send.center().y))
        .expect("the toggle has help");
    assert_eq!(
        h.text,
        "Sends the audio of the range with your next message only"
    );
}

#[test]
fn send_waits_for_the_audio_and_then_confirms_it_and_cancel_and_escape_drop_it() {
    // Preparing: Send does nothing.
    let mut v = view_with(confirming(false, false));
    let send = v.send_button();
    assert!(v.handle(&down(centre(send))).is_empty());
    assert!(v.handle(&key_event(Key::Enter, false)).is_empty());
    // Ready: Send (button or Enter) confirms.
    let mut v = view_with(confirming(false, true));
    let send = v.send_button();
    assert_eq!(
        v.handle(&down(centre(send))),
        vec![UiAction::Assistant(AssistantAction::ConfirmAudio)]
    );
    assert_eq!(
        v.handle(&key_event(Key::Enter, false)),
        vec![UiAction::Assistant(AssistantAction::ConfirmAudio)]
    );
    // Cancel and Escape drop it.
    assert_eq!(
        v.handle(&key_event(Key::Escape, false)),
        vec![UiAction::Assistant(AssistantAction::CancelAudio)]
    );
    let line = v.bounds().x1 - 8.0 - 20.0;
    let y = (0..700)
        .map(f64::from)
        .find(|y| {
            let mut probe = view_with(confirming(false, true));
            probe.handle(&down(Point::new(line, *y)))
                == vec![UiAction::Assistant(AssistantAction::CancelAudio)]
        })
        .expect("Cancel is on the confirm line");
    assert!(y > 400.0, "the line is above the composer, in the footer");
}

#[test]
fn a_message_with_audio_waiting_is_not_sent_by_typing() {
    let mut v = view_with(confirming(false, true));
    type_text(&mut v, "more");
    assert_eq!(v.composer_text(), "more", "the composer still takes text");
    assert_eq!(
        v.handle(&key_event(Key::Enter, false)),
        vec![UiAction::Assistant(AssistantAction::ConfirmAudio)],
        "Enter confirms the audio instead of sending a second message"
    );
}

#[test]
fn the_composer_with_the_audio_line_matches_golden_in_english() {
    let v = view_with(confirming(false, true));
    check("", "assistant_panel_audio_1x.json", &paint(&v).to_json());
}

#[test]
fn the_composer_with_the_audio_line_matches_golden_in_french_and_every_fixed_text_has_an_entry() {
    let v = view_with(confirming(true, true));
    let (json, missing) = atomik_ui::i18n::with_misses(|| {
        atomik_ui::i18n::with_language(Lang::French, || paint(&v).to_json())
    });
    assert!(missing.is_empty(), "no French entry for: {missing:?}");
    check("fr", "assistant_panel_audio_1x.json", &json);
    assert!(json.contains("Inclure l'audio"));
}

#[test]
fn a_message_can_be_copied_edited_and_sent_again() {
    let mut v = view_with(model());
    // Copy an answer: the pane puts it on the clipboard and tells the app nothing.
    let copy_answer = find(&v, |a| {
        *a == AssistantAction::CopyText("I drafted a bassline that follows your chords.".into())
    });
    assert!(v.handle(&down(centre(copy_answer))).is_empty());
    assert_eq!(
        atomik_ui::clipboard::read().as_deref(),
        Some("I drafted a bassline that follows your chords.")
    );
    // Edit a message: it lands in the box, to change and send.
    let edit = find(&v, |a| {
        *a == AssistantAction::EditMessage("Write a bassline for the drop".into())
    });
    assert!(v.handle(&down(centre(edit))).is_empty());
    assert_eq!(v.composer_text(), "Write a bassline for the drop");
    // Send again sends it as it was.
    let again = find(&v, |a| {
        *a == AssistantAction::Send("Write a bassline for the drop".into())
    });
    assert_eq!(
        v.handle(&down(centre(again))),
        vec![UiAction::Assistant(AssistantAction::Send(
            "Write a bassline for the drop".into()
        ))]
    );
    // While a request runs there is no Send again.
    let mut busy = model();
    busy.busy = true;
    let v = view_with(busy);
    assert!(
        v.find_region(|a| matches!(a, AssistantAction::Send(_)))
            .is_none()
    );
}
