//! Teaching and explaining on a shell: a scripted model answers "what does the drum machine's
//! swing do?" with tool calls and a cited answer that the pane shows as a link, a citation of a
//! section that does not exist stays plain text, the language and the context ("what does this
//! do?") reach the request, and without a provider the box searches the manual. Nothing reaches
//! a network.

use super::assistant_tests::{Config, prefs_with_claude};
use super::*;
use crate::session::NullBackend;
use atomik_ai::ChatProvider;
use atomik_ai::testing::{FakeHttp, FakeProvider, Reply};
use atomik_ui::{AssistantAction, AssistantLine, AssistantStatus, Lang, TransportButton};
use serde_json::json;
use std::sync::{Arc, Mutex};

fn maker(p: FakeProvider) -> crate::assist::agent::ProviderMaker {
    let slot = Mutex::new(Some(p));
    Arc::new(move || {
        slot.lock()
            .ok()
            .and_then(|mut s| s.take())
            .map(|p| Box::new(p) as Box<dyn ChatProvider>)
            .ok_or_else(|| "used".to_owned())
    })
}

fn shell_with(cfg: &Config) -> Shell<NullBackend> {
    cfg.shell(&Arc::new(FakeHttp::new()))
}

/// Sends `text` and runs frames until the request ends.
fn ask(s: &mut Shell<NullBackend>, text: &str) {
    s.assistant_send(text.to_owned());
    for _ in 0..5_000 {
        s.frame();
        if !s.assistant_agent().busy() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!("the request did not end");
}

fn lines(s: &Shell<NullBackend>) -> Vec<AssistantLine> {
    s.core().assistant_view().model().lines.clone()
}

fn swing_script() -> FakeProvider {
    FakeProvider::new()
        .then(Reply::tool_call(
            "device_help",
            json!({"type_id": "atomik.drum-machine", "query": "swing"}),
        ))
        .then(Reply::tool_call("manual_search", json!({"query": "swing"})))
        .then(Reply::text(
            "The drum machine has no swing control of its own: swing belongs to the note players, which \
             you put before it. Devices are described in [Manual: Devices].",
        ))
}

#[test]
fn what_does_the_drum_machines_swing_do_reads_the_help_and_answers_with_a_link_to_the_manual() {
    let cfg = Config::new();
    let mut s = shell_with(&cfg);
    let provider = swing_script();
    let handle = provider.handle();
    s.assistant_qa_start(maker(provider));
    atomik_ui::i18n::with_language(Lang::English, || {
        ask(&mut s, "what does the drum machine's swing do?");
        s.frame();
    });
    assert!(handle.unmet().is_empty(), "{:?}", handle.unmet());
    // The tools ran and their results went back to the model.
    let seen = handle.requests();
    assert_eq!(seen.len(), 3);
    let results = |n: usize| format!("{:?}", seen[n].messages.last().unwrap().parts);
    assert!(
        results(1).contains("device atomik.drum-machine"),
        "{}",
        results(1)
    );
    assert!(results(2).contains("manual search (en)"), "{}", results(2));
    // The pane: the question, the quiet tool line, the answer with its words, then the link.
    let l = lines(&s);
    assert!(matches!(&l[0], AssistantLine::User(t) if t.contains("drum machine's swing")));
    assert!(
        l.iter().any(|x| matches!(x, AssistantLine::Activity(a)
            if a == &["Read the device help", "Searched the manual"])),
        "{l:#?}"
    );
    let answer = l
        .iter()
        .find_map(|x| match x {
            AssistantLine::Assistant(t) => Some(t.clone()),
            _ => None,
        })
        .unwrap();
    assert!(answer.contains("Manual: Devices"), "{answer}");
    assert!(!answer.contains('['), "{answer}");
    let links = l
        .iter()
        .find_map(|x| match x {
            AssistantLine::Sources(links) => Some(links.clone()),
            _ => None,
        })
        .expect("the citation is a link");
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].label, "Manual: Devices");
    assert_eq!(links[0].section, "devices");
    agent_is_idle(&s);
}

fn agent_is_idle(s: &Shell<NullBackend>) {
    assert!(!s.assistant_agent().busy());
}

#[test]
fn clicking_the_link_opens_the_manual_at_that_section() {
    let cfg = Config::new();
    let mut s = shell_with(&cfg);
    s.assistant_qa_start(maker(swing_script()));
    atomik_ui::i18n::with_language(Lang::English, || {
        ask(&mut s, "what does the drum machine's swing do?");
        s.frame();
        assert!(!s.manual_open());
        // What a click on the link sends.
        let at = s
            .core()
            .assistant_view()
            .find_region(|a| matches!(a, AssistantAction::OpenManual(_)));
        let Some(rect) = at else {
            // Not in view: act as the click would.
            s.core_mut().handle_action(atomik_ui::UiAction::Assistant(
                AssistantAction::OpenManual("devices".into()),
            ));
            s.frame();
            assert_manual_at(&s, "Devices");
            return;
        };
        let p = rect.center();
        s.handle(&UiEvent::PointerDown {
            pos: p,
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
            clicks: 1,
        });
        s.frame();
        assert_manual_at(&s, "Devices");
    });
}

fn assert_manual_at(s: &Shell<NullBackend>, title: &str) {
    assert!(s.manual_open(), "the manual opened");
    assert_eq!(s.manual_view().unwrap().title(), title);
}

#[test]
fn a_citation_of_a_section_the_manual_does_not_have_is_shown_as_plain_text() {
    let cfg = Config::new();
    let mut s = shell_with(&cfg);
    s.assistant_qa_start(maker(FakeProvider::new().then(Reply::text(
        "Look in [Manual: The Flux Capacitor] and [Manual: Help Mode].",
    ))));
    atomik_ui::i18n::with_language(Lang::English, || {
        ask(&mut s, "how do I use the flux capacitor?");
        s.frame();
    });
    let l = lines(&s);
    let answer = l
        .iter()
        .find_map(|x| match x {
            AssistantLine::Assistant(t) => Some(t.clone()),
            _ => None,
        })
        .unwrap();
    assert!(answer.contains("Manual: The Flux Capacitor"), "{answer}");
    let links: Vec<_> = l
        .iter()
        .filter_map(|x| match x {
            AssistantLine::Sources(v) => Some(v.clone()),
            _ => None,
        })
        .flatten()
        .collect();
    assert_eq!(links.len(), 1, "only the real section is a link: {links:?}");
    assert_eq!(links[0].section, "help-mode");
}

#[test]
fn the_interface_language_goes_with_the_request_and_is_the_manual_tools_default() {
    let cfg = Config::new();
    let mut s = shell_with(&cfg);
    let provider = FakeProvider::new()
        .then(Reply::tool_call(
            "manual_search",
            json!({"query": "à quoi sert le mode aide ?"}),
        ))
        .then(Reply::text("Voir [Manuel : Le mode aide]."));
    let handle = provider.handle();
    s.assistant_qa_start(maker(provider));
    atomik_ui::i18n::with_language(Lang::French, || {
        ask(&mut s, "à quoi sert le mode aide ?");
        s.frame();
        let seen = handle.requests();
        let first = seen[0].messages[0].text();
        assert!(first.contains("INTERFACE LANGUAGE fr"), "{first}");
        let result = format!("{:?}", seen[1].messages.last().unwrap().parts);
        assert!(result.contains("manual search (fr)"), "{result}");
        // The link says the heading as the French manual has it.
        let links: Vec<_> = lines(&s)
            .into_iter()
            .filter_map(|x| match x {
                AssistantLine::Sources(v) => Some(v),
                _ => None,
            })
            .flatten()
            .collect();
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].label, "Manuel : Le mode aide");
        assert_eq!(links[0].section, "help-mode");
    });
    // The system prompt carries the rule, whatever the language.
    let seen = handle.requests();
    assert!(seen[0].system.contains("[Manual: <heading>]"));
    assert!(seen[0].system.contains("manual_search"));
}

#[test]
fn what_does_this_do_carries_the_pane_the_selection_and_the_control_under_the_pointer() {
    let cfg = Config::new();
    let mut s = shell_with(&cfg);
    let provider = FakeProvider::new()
        .then(Reply::tool_call("selection", json!({})))
        .then(Reply::tool_call(
            "control_help",
            json!({"id": "transport.play"}),
        ))
        .then(Reply::text("It starts the song. [Manual: The main window]"));
    let handle = provider.handle();
    s.assistant_qa_start(maker(provider));
    s.execute(AppCommand::HelpMode);
    let play = s
        .core()
        .transport_bar()
        .button_center(TransportButton::Play);
    s.handle(&UiEvent::PointerMove {
        pos: play,
        modifiers: Modifiers::NONE,
    });
    assert_eq!(s.help_card().title, "Play");
    s.set_focus(Pane::PianoRoll);
    // The pane takes the keyboard to type; the pane the user came from is what counts.
    s.set_focus(Pane::Assistant);
    ask(&mut s, "what does this do?");
    let seen = handle.requests();
    let first = seen[0].messages[0].text();
    assert!(first.contains("focused=piano roll"), "{first}");
    assert!(first.contains("help_control=transport.play"), "{first}");
    let selection = format!("{:?}", seen[1].messages.last().unwrap().parts);
    assert!(
        selection.contains("help_control=transport.play"),
        "{selection}"
    );
    let help = format!("{:?}", seen[2].messages.last().unwrap().parts);
    assert!(help.contains("Starts the song"), "{help}");
    // Help Mode off: the control is no longer carried.
    s.execute(AppCommand::HelpMode);
    assert_eq!(s.help_mode.control(), None);
}

#[test]
fn the_assistants_own_buttons_are_not_the_control_you_were_asking_about() {
    let cfg = Config::new();
    let mut s = shell_with(&cfg);
    s.assistant_qa_start(maker(FakeProvider::new().then(Reply::text("ok"))));
    s.execute(AppCommand::HelpMode);
    let play = s
        .core()
        .transport_bar()
        .button_center(TransportButton::Play);
    s.handle(&UiEvent::PointerMove {
        pos: play,
        modifiers: Modifiers::NONE,
    });
    let send = s.core().assistant_view().send_button().center();
    s.handle(&UiEvent::PointerMove {
        pos: send,
        modifiers: Modifiers::NONE,
    });
    assert_eq!(s.help_mode.control(), Some("transport.play"));
}

// ------------------------------------------------------------------------ without a provider

/// On, with a provider chosen that the user has not agreed to yet: what "no provider set up"
/// comes to once the settings are saved (a setup with no provider is Off, and Off has no pane).
fn enabled_without_an_agreement(s: &mut Shell<NullBackend>) {
    s.assistant_mut().apply(prefs_with_claude()).unwrap();
    s.ui.assistant_visible = true;
    s.frame();
}

#[test]
fn without_a_provider_the_box_searches_the_manual_and_sends_nothing() {
    let cfg = Config::new();
    let http = Arc::new(FakeHttp::new());
    let mut s = cfg.shell(&http);
    enabled_without_an_agreement(&mut s);
    assert!(!s.assistant().ready());
    let model = s.core().assistant_view().model().clone();
    assert_eq!(model.status, AssistantStatus::NotSetUp);
    assert!(model.manual_search, "the composer is there to search");
    atomik_ui::i18n::with_language(Lang::English, || {
        s.assistant_send("how do I use help mode".into());
        s.frame();
        let l = lines(&s);
        assert!(matches!(&l[0], AssistantLine::User(t) if t == "how do I use help mode"));
        let answer = match &l[1] {
            AssistantLine::Assistant(t) => t.clone(),
            other => panic!("{other:?}"),
        };
        assert!(
            answer.starts_with("No provider is set up and agreed to yet, so here are"),
            "{answer}"
        );
        assert!(answer.contains("1. Manual: Help Mode"), "{answer}");
        let links = match &l[2] {
            AssistantLine::Sources(v) => v.clone(),
            other => panic!("{other:?}"),
        };
        assert_eq!(links[0].section, "help-mode");
    });
    assert_eq!(http.count(), 0, "nothing was sent anywhere");
    assert!(!s.assistant_agent().worker_running());
    assert!(!s.assistant_agent().busy());
}

#[test]
fn the_manual_search_answers_in_french_and_says_so_when_nothing_matches() {
    let cfg = Config::new();
    let mut s = shell_with(&cfg);
    enabled_without_an_agreement(&mut s);
    atomik_ui::i18n::with_language(Lang::French, || {
        s.assistant_send("à quoi sert le mode aide ?".into());
        s.assistant_send("zzqxjv wwkkpp".into());
        s.frame();
        let l = lines(&s);
        let texts: Vec<String> = l
            .iter()
            .filter_map(|x| match x {
                AssistantLine::Assistant(t) => Some(t.clone()),
                _ => None,
            })
            .collect();
        assert!(
            texts[0].starts_with("Aucun fournisseur n'est encore configuré et accepté : voici"),
            "{}",
            texts[0]
        );
        assert!(
            texts[0].contains("1. Manuel : Le mode aide"),
            "{}",
            texts[0]
        );
        assert!(
            texts[1].contains("pas de section à ce sujet"),
            "{}",
            texts[1]
        );
    });
}

#[test]
fn off_still_answers_nothing_and_shows_no_composer() {
    let cfg = Config::new();
    let mut s = shell_with(&cfg);
    // Never set up: Off. A message goes nowhere, and the pane has no search box.
    s.assistant_send("how do I use help mode".into());
    assert!(lines(&s).is_empty());
    assert!(!s.core().assistant_view().model().manual_search);
}
