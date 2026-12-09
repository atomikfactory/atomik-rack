//! The Assistant tab: adding a provider, the write-only key, the address rule, the test request,
//! the scrolling column and the words.

use super::*;
use crate::assistant_hub::{ModelRow, TestOutcome};
use atomik_ai::Totals;
use atomik_ui::{Key, Modifiers};

fn panel() -> Rect {
    Rect::new(168.0, 0.0, 920.0, 700.0)
}

fn tab() -> AssistantTab {
    AssistantTab::new(
        AssistantPrefs::default(),
        AssistantEnv {
            key_note: "Keys are kept in the system's own key store.".into(),
            ..AssistantEnv::default()
        },
    )
}

/// The window point of the first item the filter likes (scrolled into view when needed).
fn point_of(t: &mut AssistantTab, want: impl Fn(&Kind) -> bool) -> Point {
    let view = AssistantTab::viewport(panel());
    let (items, _) = t.items(view.width());
    let item = items
        .iter()
        .find(|i| want(&i.kind))
        .unwrap_or_else(|| panic!("no such item"));
    // Scroll so that it shows.
    let max = t.max_scroll(panel());
    t.scroll = (item.rect.y0 - 40.0).clamp(0.0, max);
    let c = item.rect.center();
    Point::new(view.x0 + c.x, view.y0 + c.y - t.scroll)
}

fn down(at: Point) -> UiEvent {
    UiEvent::PointerDown {
        pos: at,
        button: PointerButton::Primary,
        modifiers: Modifiers::NONE,
        clicks: 1,
    }
}

fn click(t: &mut AssistantTab, want: impl Fn(&Kind) -> bool) -> TabOutcome {
    let at = point_of(t, want);
    t.handle(&down(at), panel())
}

fn press(key: Key) -> UiEvent {
    UiEvent::Key {
        key,
        modifiers: Modifiers::NONE,
        pressed: true,
    }
}

fn type_text(t: &mut AssistantTab, text: &str) {
    for c in text.chars() {
        t.handle(&press(Key::Char(c)), panel());
    }
}

fn add(t: &mut AssistantTab, kind: ProviderKind) {
    let out = click(
        t,
        |k| matches!(k, Kind::Chip { act: Act::Add(x), enabled: true, .. } if *x == kind),
    );
    assert_eq!(out, TabOutcome::Open);
}

#[test]
fn a_fresh_tab_is_off_and_has_no_provider() {
    let t = tab();
    assert!(!t.prefs().enabled);
    assert!(t.prefs().providers.is_empty());
    assert_eq!(t.selected(), None);
    assert_eq!(
        t.status_line(),
        "The assistant is off: nothing runs and nothing is sent"
    );
}

#[test]
fn the_switch_needs_a_provider() {
    let mut t = tab();
    click(&mut t, |k| {
        matches!(
            k,
            Kind::Check {
                act: Act::Enable,
                ..
            }
        )
    });
    assert!(!t.prefs().enabled, "nothing to run yet");
    add(&mut t, ProviderKind::Ollama);
    click(&mut t, |k| {
        matches!(
            k,
            Kind::Check {
                act: Act::Enable,
                ..
            }
        )
    });
    assert!(t.prefs().enabled);
    // On, but not agreed to: the tab says so.
    assert!(
        t.status_line()
            .starts_with("Waiting for your agreement to send to localhost")
    );
    t.note_consent(ProviderKind::Ollama, "localhost".into());
    assert_eq!(t.status_line(), "The assistant is on and ready");
}

#[test]
fn adding_a_preset_fills_in_its_address_and_selects_it() {
    let mut t = tab();
    add(&mut t, ProviderKind::Ollama);
    assert_eq!(t.selected(), Some(ProviderKind::Ollama));
    let e = t.prefs().provider(ProviderKind::Ollama).unwrap();
    assert_eq!(e.base_url, "http://localhost:11434/v1");
    assert_eq!(t.base.text(), "http://localhost:11434/v1");
    assert_eq!(e.model, "", "no model is picked for the user");
    // A preset that is already added cannot be added again.
    let view = AssistantTab::viewport(panel());
    let (items, _) = t.items(view.width());
    assert!(items.iter().any(|i| matches!(
        i.kind,
        Kind::Chip {
            act: Act::Add(ProviderKind::Ollama),
            enabled: false,
            on: true,
            ..
        }
    )));
}

#[test]
fn the_address_is_edited_and_plain_http_is_refused_away_from_this_computer() {
    let mut t = tab();
    add(&mut t, ProviderKind::Custom);
    let out = click(&mut t, |k| matches!(k, Kind::Field(Field::Base)));
    assert_eq!(out, TabOutcome::Open);
    type_text(&mut t, "http://example.com/v1");
    assert_eq!(
        t.prefs().provider(ProviderKind::Custom).unwrap().base_url,
        "http://example.com/v1"
    );
    let view = AssistantTab::viewport(panel());
    let (items, _) = t.items(view.width());
    assert!(items.iter().any(|i| matches!(
        &i.kind,
        Kind::Text { text, warn: true, .. } if text.starts_with("Only this computer")
    )));
    // Test connection is not offered for an address that cannot be used.
    assert!(items.iter().any(|i| matches!(
        i.kind,
        Kind::Button {
            act: Act::Test,
            enabled: false,
            ..
        }
    )));
}

#[test]
fn a_fixed_address_cannot_be_edited() {
    let mut t = tab();
    add(&mut t, ProviderKind::Anthropic);
    let view = AssistantTab::viewport(panel());
    let (items, _) = t.items(view.width());
    assert!(
        !items
            .iter()
            .any(|i| matches!(i.kind, Kind::Field(Field::Base)))
    );
    assert!(items.iter().any(|i| matches!(
        &i.kind,
        Kind::Text { text, .. } if text == "https://api.anthropic.com"
    )));
}

#[test]
fn the_claude_preset_starts_with_the_recommended_model() {
    let mut t = tab();
    add(&mut t, ProviderKind::Anthropic);
    assert_eq!(t.model.text(), "claude-opus-5-5");
}

#[test]
fn the_key_is_write_only() {
    let mut t = tab();
    add(&mut t, ProviderKind::Anthropic);
    click(&mut t, |k| matches!(k, Kind::Field(Field::Key)));
    type_text(&mut t, "sk-test-FAKE");
    // The field holds it while it is typed, and the draft holds none of it.
    assert_eq!(t.key.text(), "sk-test-FAKE");
    let json = t.prefs().to_json();
    assert!(!json.contains("FAKE"));
    let out = t.handle(&press(Key::Enter), panel());
    let TabOutcome::Assistant(AssistantAction::SetKey(kind, secret)) = out else {
        panic!("{out:?}");
    };
    assert_eq!(kind, ProviderKind::Anthropic);
    assert_eq!(secret.expose(), "sk-test-FAKE");
    // The outcome never prints it, and the field forgot it.
    assert!(!format!("{kind:?} {secret:?}").contains("FAKE"));
    assert_eq!(t.key.text(), "");
}

#[test]
fn a_stored_key_shows_as_dots_with_replace_and_remove() {
    let mut t = tab();
    add(&mut t, ProviderKind::Anthropic);
    t.set_env(AssistantEnv {
        keys: vec![ProviderKind::Anthropic],
        ..AssistantEnv::default()
    });
    let view = AssistantTab::viewport(panel());
    let (items, _) = t.items(view.width());
    assert!(items.iter().any(|i| i.kind == Kind::Dots));
    assert!(
        !items
            .iter()
            .any(|i| matches!(i.kind, Kind::Field(Field::Key)))
    );
    let out = click(&mut t, |k| {
        matches!(
            k,
            Kind::Button {
                act: Act::RemoveKey,
                ..
            }
        )
    });
    assert_eq!(
        out,
        TabOutcome::Assistant(AssistantAction::RemoveKey(ProviderKind::Anthropic))
    );
    click(&mut t, |k| {
        matches!(
            k,
            Kind::Button {
                act: Act::ReplaceKey,
                ..
            }
        )
    });
    let (items, _) = t.items(view.width());
    assert!(
        items
            .iter()
            .any(|i| matches!(i.kind, Kind::Field(Field::Key)))
    );
}

#[test]
fn the_key_field_never_copies() {
    let ctrl = Modifiers {
        ctrl: true,
        ..Modifiers::NONE
    };
    assert!(would_copy(&Key::Char('c'), ctrl));
    assert!(would_copy(&Key::Char('X'), ctrl));
    assert!(would_copy(&Key::Insert, ctrl));
    assert!(!would_copy(&Key::Char('v'), ctrl));
    assert!(!would_copy(&Key::Char('c'), Modifiers::NONE));
}

#[test]
fn test_connection_carries_the_edited_provider() {
    let mut t = tab();
    add(&mut t, ProviderKind::Ollama);
    click(&mut t, |k| matches!(k, Kind::Field(Field::Model)));
    type_text(&mut t, "llama3");
    let out = click(&mut t, |k| {
        matches!(
            k,
            Kind::Button {
                act: Act::Test,
                enabled: true,
                ..
            }
        )
    });
    let TabOutcome::Assistant(AssistantAction::Test(entry)) = out else {
        panic!("{out:?}");
    };
    assert_eq!(entry.kind, ProviderKind::Ollama);
    assert_eq!(entry.model, "llama3");
    // While it runs the button is off.
    t.set_env(AssistantEnv {
        testing: true,
        ..AssistantEnv::default()
    });
    let view = AssistantTab::viewport(panel());
    let (items, _) = t.items(view.width());
    assert!(items.iter().any(|i| matches!(
        &i.kind,
        Kind::Button { act: Act::Test, enabled: false, label } if label == "Testing..."
    )));
}

#[test]
fn the_models_of_a_test_fill_the_picker() {
    let mut t = tab();
    add(&mut t, ProviderKind::Ollama);
    t.set_test(&TestOutcome {
        kind: ProviderKind::Ollama,
        ok: true,
        summary: "Connected: 2 models found".into(),
        models: vec![
            ModelRow {
                id: "a".into(),
                name: "Model A".into(),
            },
            ModelRow {
                id: "b".into(),
                name: "Model B".into(),
            },
        ],
        tools: Some(true),
    });
    click(
        &mut t,
        |k| matches!(k, Kind::Chip { act: Act::Model(m), .. } if m == "b"),
    );
    assert_eq!(t.prefs().provider(ProviderKind::Ollama).unwrap().model, "b");
    assert_eq!(t.model.text(), "b");
    // A result for another provider is not shown here.
    t.set_test(&TestOutcome {
        kind: ProviderKind::OpenAi,
        ok: false,
        summary: "x".into(),
        models: Vec::new(),
        tools: None,
    });
    assert_eq!(t.test.as_ref().unwrap().1, "Connected: 2 models found");
    assert_eq!(t.test.as_ref().unwrap().2, Some(true));
}

#[test]
fn removing_a_provider_leaves_its_neighbours() {
    let mut t = tab();
    add(&mut t, ProviderKind::Anthropic);
    add(&mut t, ProviderKind::Ollama);
    click(&mut t, |k| {
        matches!(
            k,
            Kind::Button {
                act: Act::Remove,
                ..
            }
        )
    });
    assert_eq!(t.prefs().providers.len(), 1);
    assert_eq!(t.selected(), Some(ProviderKind::Anthropic));
}

#[test]
fn history_retention_and_the_toggles_edit_the_draft() {
    let mut t = tab();
    click(&mut t, |k| {
        matches!(
            k,
            Kind::Chip {
                act: Act::History(HistoryMode::KeepNone),
                ..
            }
        )
    });
    assert_eq!(t.prefs().history, HistoryMode::KeepNone);
    click(&mut t, |k| {
        matches!(
            k,
            Kind::Check {
                act: Act::Anonymise,
                ..
            }
        )
    });
    assert!(t.prefs().anonymise_names);
    assert!(t.prefs().run_while_playing, "on by default");
    click(&mut t, |k| {
        matches!(
            k,
            Kind::Check {
                act: Act::WhilePlaying,
                ..
            }
        )
    });
    assert!(!t.prefs().run_while_playing);
    click(&mut t, |k| {
        matches!(
            k,
            Kind::Button {
                act: Act::Days(1),
                ..
            }
        )
    });
    assert_eq!(t.prefs().send_log_days, 31);
    let at = point_of(&mut t, |k| {
        matches!(
            k,
            Kind::Button {
                act: Act::Megabytes(-1),
                ..
            }
        )
    });
    t.handle(
        &UiEvent::PointerDown {
            pos: at,
            button: PointerButton::Primary,
            modifiers: Modifiers {
                shift: true,
                ..Modifiers::NONE
            },
            clicks: 1,
        },
        panel(),
    );
    assert_eq!(t.prefs().send_log_mb, 40);
    assert_eq!(
        click(&mut t, |k| matches!(
            k,
            Kind::Button {
                act: Act::ClearHistory,
                ..
            }
        )),
        TabOutcome::Assistant(AssistantAction::ClearHistory)
    );
    assert_eq!(
        click(&mut t, |k| matches!(
            k,
            Kind::Button {
                act: Act::ClearSendLog,
                ..
            }
        )),
        TabOutcome::Assistant(AssistantAction::ClearSendLog)
    );
}

#[test]
fn a_price_can_be_overridden_and_reset() {
    let mut t = tab();
    click(
        &mut t,
        |k| matches!(k, Kind::Card { act: Act::Price(m), .. } if m == "claude-opus-5-5"),
    );
    assert_eq!(t.price_in.text(), "4");
    assert_eq!(t.price_out.text(), "20");
    click(&mut t, |k| matches!(k, Kind::Field(Field::PriceIn)));
    t.price_in.set_text("1.5");
    t.price_out.set_text("2");
    click(&mut t, |k| {
        matches!(
            k,
            Kind::Button {
                act: Act::SetPrice,
                enabled: true,
                ..
            }
        )
    });
    let p = t
        .prefs()
        .price_table()
        .get("claude-opus-5-5")
        .cloned()
        .unwrap();
    assert!((p.input - 1.5).abs() < 1e-9 && (p.output - 2.0).abs() < 1e-9);
    click(&mut t, |k| {
        matches!(
            k,
            Kind::Button {
                act: Act::ResetPrice,
                enabled: true,
                ..
            }
        )
    });
    assert!(t.prefs().prices.is_empty());
    assert_eq!(t.price_in.text(), "4");
}

#[test]
fn the_free_local_path_is_explained_without_naming_a_model() {
    let t = tab();
    let view = AssistantTab::viewport(panel());
    let (items, _) = t.items(view.width());
    let text: String = items
        .iter()
        .filter_map(|i| match &i.kind {
            Kind::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join(" ");
    for word in ["Ollama", "LM Studio", "tool calling", "downloads nothing"] {
        assert!(text.contains(word), "{word}");
    }
    for model in [
        "llama3", "llama 3", "qwen", "mistral", "gemma", "phi-", "deepseek",
    ] {
        assert!(!text.to_lowercase().contains(model), "{model}");
    }
}

#[test]
fn the_column_scrolls_and_stays_inside_its_limits() {
    let mut t = tab();
    let max = t.max_scroll(panel());
    assert!(max > 0.0, "the column is taller than the panel");
    let mid = Point::new(500.0, 300.0);
    for _ in 0..200 {
        t.handle(
            &UiEvent::Wheel {
                delta: atomik_ui::kurbo::Vec2::new(0.0, -3.0),
                pos: mid,
                modifiers: Modifiers::NONE,
            },
            panel(),
        );
    }
    assert!((t.scroll - max).abs() < 1e-9);
    for _ in 0..200 {
        t.handle(
            &UiEvent::Wheel {
                delta: atomik_ui::kurbo::Vec2::new(0.0, 3.0),
                pos: mid,
                modifiers: Modifiers::NONE,
            },
            panel(),
        );
    }
    assert_eq!(t.scroll, 0.0);
}

#[test]
fn enter_and_escape_reach_the_dialog_only_when_no_field_has_the_keys() {
    let mut t = tab();
    assert_eq!(t.handle(&press(Key::Enter), panel()), TabOutcome::Apply);
    assert_eq!(t.handle(&press(Key::Escape), panel()), TabOutcome::Cancel);
    add(&mut t, ProviderKind::Custom);
    click(&mut t, |k| matches!(k, Kind::Field(Field::Name)));
    // Escape leaves the field first.
    assert_eq!(t.handle(&press(Key::Escape), panel()), TabOutcome::Open);
    assert_eq!(t.handle(&press(Key::Escape), panel()), TabOutcome::Cancel);
}

#[test]
fn the_totals_say_what_a_request_cost_and_never_a_cap() {
    let line = totals_line(
        "This run",
        &Totals {
            requests: 3,
            input_tokens: 1000,
            output_tokens: 234,
            cost_usd: 0.1234,
            unpriced: 1,
        },
    );
    assert_eq!(
        line,
        "This run: 3 requests, 1234 tokens, $0.12 + 1 without a price"
    );
    assert_eq!(dollars(0.0), "$0.00");
    assert_eq!(dollars(0.0042), "$0.0042");
    assert_eq!(dollars(250.4), "$250");
}

/// A tab with everything on it: three providers, a key, an agreement, a test with models, a
/// message and a price being edited.
fn full_tab() -> AssistantTab {
    let mut prefs = AssistantPrefs::default();
    prefs.add_provider(ProviderKind::Anthropic);
    prefs.add_provider(ProviderKind::Ollama);
    prefs.add_provider(ProviderKind::Custom);
    prefs.enabled = true;
    prefs.provider_mut(ProviderKind::Custom).unwrap().base_url = "http://example.com/v1".into();
    let env = AssistantEnv {
        key_note: "Keys are kept in the system's own key store.".into(),
        keys: vec![ProviderKind::Anthropic],
        consents: vec![(ProviderKind::Anthropic, "api.anthropic.com".into())],
        session: Totals {
            requests: 2,
            input_tokens: 10,
            output_tokens: 5,
            cost_usd: 0.5,
            unpriced: 1,
        },
        month: Totals::default(),
        testing: false,
        mcp_status: "An MCP client is connected".into(),
        mcp_command: "claude mcp add atomik-rack -- \"atomik-mcp-bridge\"".into(),
    };
    let mut t = AssistantTab::new(prefs, env);
    t.set_message("Key stored".into());
    t.set_test(&TestOutcome {
        kind: ProviderKind::Anthropic,
        ok: true,
        summary: "Connected: 2 models found".into(),
        models: vec![ModelRow {
            id: "claude-opus-5-5".into(),
            name: "Claude Opus 5.5".into(),
        }],
        tools: Some(false),
    });
    click(
        &mut t,
        |k| matches!(k, Kind::Card { act: Act::Price(m), .. } if m == "claude-opus-5-5"),
    );
    t
}

/// What the tab draws in each language, from the top to the bottom of its column.
fn paint_everything(t: &mut AssistantTab) {
    let max = t.max_scroll(panel());
    let mut at = 0.0_f64;
    loop {
        t.scroll = at.min(max);
        let mut list = atomik_ui::DisplayList::new();
        t.paint(&mut list, &atomik_ui::Theme::dark(), panel());
        if at >= max {
            break;
        }
        at += 200.0;
    }
    t.scroll = 0.0;
}

#[test]
fn the_tab_in_french_is_translated() {
    let mut t = full_tab();
    let (_, misses) = atomik_ui::i18n::with_misses(|| {
        atomik_ui::i18n::with_language(atomik_ui::Lang::French, || paint_everything(&mut t))
    });
    let missing: Vec<&String> = misses
        .iter()
        .filter(|m| {
            // Names and values the fixture gives, and parts of longer entries.
            !(m.chars().any(|c| c.is_ascii_digit())
                || m.contains("claude")
                || m.starts_with("http")
                || m.contains("example.com")
                || m.chars().all(|c| !c.is_alphabetic() || c == '\u{2022}')
                || atomik_ui::i18n::is_part_of_an_entry(atomik_ui::Lang::French, m))
        })
        .collect();
    assert!(missing.is_empty(), "no French entry:\n{missing:#?}");
}

#[test]
fn the_french_tab_says_the_key_rule_in_french() {
    let mut t = full_tab();
    t.sel = Some(ProviderKind::Ollama);
    let view = AssistantTab::viewport(panel());
    let texts = atomik_ui::i18n::with_language(atomik_ui::Lang::French, || {
        let (items, _) = t.items(view.width());
        items
            .iter()
            .filter_map(|i| match &i.kind {
                Kind::Text { text, .. } => Some(text.clone()),
                Kind::Heading(h) => Some(h.clone()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join(" ")
    });
    assert!(texts.contains("Gratuit et privé"), "{texts}");
    assert!(texts.contains("Ollama"));
    assert!(!texts.contains("Free and private"));
}

#[test]
fn nothing_the_tab_draws_overflows_its_column() {
    let mut t = full_tab();
    let view = AssistantTab::viewport(panel());
    for lang in atomik_ui::Lang::ALL {
        atomik_ui::i18n::with_language(lang, || {
            let (items, height) = t.items(view.width());
            for i in &items {
                assert!(i.rect.x0 >= 0.0 && i.rect.x1 <= view.width() + 0.5, "{i:?}");
                assert!(i.rect.y0 >= 0.0 && i.rect.y1 <= height + 0.5, "{i:?}");
            }
        });
    }
    t.scroll = 0.0;
}

#[test]
fn every_button_label_fits_its_button_in_both_languages() {
    let view = AssistantTab::viewport(panel());
    let mut tabs = vec![full_tab()];
    // The key being replaced, and a test running.
    let mut replacing = full_tab();
    click(&mut replacing, |k| {
        matches!(
            k,
            Kind::Button {
                act: Act::ReplaceKey,
                ..
            }
        )
    });
    tabs.push(replacing);
    let mut busy = full_tab();
    busy.set_env(AssistantEnv {
        testing: true,
        ..AssistantEnv::default()
    });
    tabs.push(busy);
    for lang in atomik_ui::Lang::ALL {
        atomik_ui::i18n::with_language(lang, || {
            for t in &tabs {
                let (items, _) = t.items(view.width());
                for i in &items {
                    if let Kind::Button { label, .. } | Kind::Chip { label, .. } = &i.kind {
                        assert!(
                            crate::menubar::text_width(label) + 12.0 <= i.rect.width(),
                            "{lang:?}: {label} does not fit {:?}",
                            i.rect
                        );
                    }
                }
            }
        });
    }
}

#[test]
fn the_column_fits_a_narrow_dialog() {
    // A window of 800 points leaves the page about 540 wide.
    let mut replacing = full_tab();
    click(&mut replacing, |k| {
        matches!(
            k,
            Kind::Button {
                act: Act::ReplaceKey,
                ..
            }
        )
    });
    for t in [full_tab(), replacing] {
        for lang in atomik_ui::Lang::ALL {
            atomik_ui::i18n::with_language(lang, || {
                let (items, _) = t.items(540.0);
                for i in &items {
                    if matches!(
                        i.kind,
                        Kind::Button { .. } | Kind::Chip { .. } | Kind::Field(_) | Kind::Dots
                    ) {
                        assert!(
                            i.rect.x1 <= 540.5,
                            "{lang:?}: {:?} leaves the column",
                            i.kind
                        );
                    }
                }
            });
        }
    }
}

#[test]
fn the_test_button_sits_on_the_row_of_the_model_field() {
    let mut t = tab();
    add(&mut t, ProviderKind::Ollama);
    let view = AssistantTab::viewport(panel());
    let (items, _) = t.items(view.width());
    let field = items
        .iter()
        .find(|i| i.kind == Kind::Field(Field::Model))
        .unwrap();
    let button = items
        .iter()
        .find(|i| matches!(i.kind, Kind::Button { act: Act::Test, .. }))
        .unwrap();
    assert!((field.rect.y0 - button.rect.y0).abs() < 1.0);
    assert!(button.rect.x0 > field.rect.x1);
}
