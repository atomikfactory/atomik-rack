//! The Assistant tab of the settings dialog.
//!
//! The tab is one scrolling column of sections: the switch (Off or On), the providers (add one
//! of the six presets, edit it, remove it), the key of the provider being edited (write-only: it
//! goes to the key store and the field then shows dots), the model picker (filled by **Test
//! connection**, which runs on a worker thread and never on the interface thread), the agreement
//! status, the plain words about the free local path, the cost (this run's and this month's totals
//! and the price table with an override per model), what is sent (anonymised names, work while the
//! song plays), the chat history and the send log's retention.
//!
//! The draft ([`AssistantPrefs`]) is edited here and kept when the dialog is applied
//! ([`crate::assistant_hub::AssistantHub::apply`]). A few things happen at once, as they cannot
//! wait for Apply: storing or forgetting a key, testing a connection, taking an agreement back,
//! clearing the history or the send log. Those leave the tab as an [`AssistantAction`] for the
//! shell, which answers with [`AssistantTab::set_env`], [`AssistantTab::set_message`] and
//! [`AssistantTab::set_test`].

use crate::assistant_hub::{ModelRow, TestOutcome};
use crate::assistant_prefs::{
    AssistantPrefs, HistoryMode, ProviderEntry, SEND_LOG_DAYS, SEND_LOG_MB,
};
use crate::keyboard_tab::{FOOTER, PAD, TITLE, TabOutcome};
use crate::video_tab::wrap;
use atomik_ai::{ProviderKind, Secret, Totals};
use atomik_ui::kurbo::{Point, Rect, RoundedRect};
use atomik_ui::{
    Align, Canvas, CanvasExt, FieldColors, Key, Modifiers, PointerButton, TextField, TextRun,
    Theme, UiEvent,
};

const ROW: f64 = 30.0;
const FIELD_H: f64 = 26.0;
const LINE: f64 = 16.0;
const SCROLL_STEP: f64 = 40.0;
/// The most model chips shown after a test.
const MAX_MODEL_CHIPS: usize = 12;
/// The most price rows shown.
const MAX_PRICE_ROWS: usize = 12;

/// What the tab asks the shell to do at once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssistantAction {
    /// Store the key of a provider in the key store.
    SetKey(ProviderKind, Secret),
    /// Forget the key of a provider.
    RemoveKey(ProviderKind),
    /// Test the connection of this provider (as edited).
    Test(ProviderEntry),
    /// Take the agreement for a provider back.
    TakeBack(ProviderKind),
    /// Delete the saved chat histories.
    ClearHistory,
    /// Empty the send log.
    ClearSendLog,
    /// Let MCP clients work on the open song (true: ask the consent question first) or stop them.
    McpClients(bool),
    /// Put the command that connects Claude Code on the clipboard.
    CopyMcpCommand,
}

/// What the shell tells the tab about the world around the draft.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AssistantEnv {
    /// Where keys are kept, in words.
    pub key_note: String,
    /// Providers that have a key stored.
    pub keys: Vec<ProviderKind>,
    /// The agreements in force: provider kind and host.
    pub consents: Vec<(ProviderKind, String)>,
    /// This run's total.
    pub session: Totals,
    /// This month's total.
    pub month: Totals,
    /// A test is running.
    pub testing: bool,
    /// What the live MCP endpoint is doing, in words (empty: off).
    pub mcp_status: String,
    /// The command that connects Claude Code (empty: the bridge program is not beside this one).
    pub mcp_command: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    Name,
    Base,
    Key,
    Model,
    PriceIn,
    PriceOut,
}

#[derive(Debug, Clone, PartialEq)]
enum Act {
    Enable,
    Anonymise,
    WhilePlaying,
    Add(ProviderKind),
    Select(ProviderKind),
    Use,
    Remove,
    SaveKey,
    ReplaceKey,
    CancelReplace,
    RemoveKey,
    Test,
    Model(String),
    TakeBack,
    History(HistoryMode),
    ClearHistory,
    Days(i32),
    Megabytes(i32),
    ClearSendLog,
    McpClients,
    CopyMcp,
    Price(String),
    SetPrice,
    ResetPrice,
}

#[derive(Debug, Clone, PartialEq)]
enum Kind {
    Heading(String),
    Text {
        text: String,
        size: f32,
        muted: bool,
        warn: bool,
    },
    Button {
        label: String,
        act: Act,
        enabled: bool,
    },
    Chip {
        label: String,
        act: Act,
        on: bool,
        enabled: bool,
    },
    Check {
        label: String,
        hint: String,
        act: Act,
        on: bool,
    },
    Field(Field),
    /// The stored key, as dots.
    Dots,
    /// A selectable row of a list (a provider or a price): drawn as a card.
    Card {
        act: Act,
        on: bool,
    },
}

#[derive(Debug, Clone, PartialEq)]
struct Item {
    rect: Rect,
    kind: Kind,
}

/// One row of the price table: a model, its price (input and output, `None` for no price) and
/// whether the price is the user's.
struct PriceRow {
    model: String,
    price: Option<(f64, f64)>,
    yours: bool,
}

/// The Assistant tab state.
#[derive(Debug, Clone)]
pub struct AssistantTab {
    prefs: AssistantPrefs,
    env: AssistantEnv,
    sel: Option<ProviderKind>,
    name: TextField,
    base: TextField,
    key: TextField,
    model: TextField,
    price_in: TextField,
    price_out: TextField,
    price_sel: Option<String>,
    focus: Option<Field>,
    replacing: bool,
    models: Vec<ModelRow>,
    test: Option<(bool, String, Option<bool>)>,
    message: Option<String>,
    scroll: f64,
    hover: Option<Point>,
}

/// Characters a price field takes.
fn price_char(c: char) -> bool {
    c.is_ascii_digit() || c == '.'
}

fn field(limit: usize) -> TextField {
    TextField::new("", limit, false)
}

/// Whether a key press would copy or cut: never allowed in the key field, so a key cannot reach
/// the clipboard.
fn would_copy(key: &Key, m: Modifiers) -> bool {
    let command = m.command();
    match key {
        Key::Char(c) if command => matches!(c.to_ascii_lowercase(), 'c' | 'x'),
        Key::Insert => m.ctrl,
        Key::Delete => m.shift,
        _ => false,
    }
}

/// `$` and a price with its cents; the digits after the point follow the size.
fn dollars(v: f64) -> String {
    if v >= 100.0 {
        format!("${v:.0}")
    } else if v >= 0.01 {
        format!("${v:.2}")
    } else if v > 0.0 {
        format!("${v:.4}")
    } else {
        "$0.00".to_owned()
    }
}

fn totals_line(prefix: &str, t: &Totals) -> String {
    let mut cost = dollars(t.cost_usd);
    if t.unpriced > 0 {
        let n = t.unpriced.to_string();
        cost.push_str(&format!(
            " + {}",
            atomik_ui::i18n::tf("{n} without a price", &[("n", n.as_str())])
        ));
    }
    format!(
        "{prefix}: {} requests, {} tokens, {cost}",
        t.requests,
        t.input_tokens + t.output_tokens
    )
}

impl AssistantTab {
    /// A tab editing `prefs`.
    pub fn new(prefs: AssistantPrefs, env: AssistantEnv) -> Self {
        let mut tab = Self {
            sel: prefs
                .active
                .or_else(|| prefs.providers.first().map(|p| p.kind)),
            prefs,
            env,
            name: field(80),
            base: field(200),
            key: field(400),
            model: field(120),
            price_in: field(10).with_filter(price_char),
            price_out: field(10).with_filter(price_char),
            price_sel: None,
            focus: None,
            replacing: false,
            models: Vec::new(),
            test: None,
            message: None,
            scroll: 0.0,
            hover: None,
        };
        tab.load_fields();
        tab
    }

    /// The edited preferences.
    pub fn prefs(&self) -> &AssistantPrefs {
        &self.prefs
    }

    /// The provider being edited.
    pub fn selected(&self) -> Option<ProviderKind> {
        self.sel
    }

    /// The models the last test listed.
    pub fn models(&self) -> &[ModelRow] {
        &self.models
    }

    /// What the shell tells the tab about the world around it.
    pub fn set_env(&mut self, env: AssistantEnv) {
        self.env = env;
    }

    /// A line the shell wants shown under the key row ("Key saved", a refusal).
    pub fn set_message(&mut self, message: String) {
        self.message = Some(message);
    }

    /// The result of a test: the status and the model picker of the provider tested.
    pub fn set_test(&mut self, outcome: &TestOutcome) {
        if Some(outcome.kind) == self.sel {
            if !outcome.models.is_empty() || outcome.ok {
                self.models = outcome.models.clone();
            }
            self.test = Some((outcome.ok, outcome.summary.clone(), outcome.tools));
        }
    }

    /// Takes the agreement made in the consent dialog into the tab's view of the world.
    pub fn note_consent(&mut self, kind: ProviderKind, host: String) {
        self.env.consents.retain(|(k, _)| *k != kind);
        self.env.consents.push((kind, host));
    }

    /// Turns the draft off (the answer No to the consent dialog).
    pub fn switch_off(&mut self) {
        self.prefs.enabled = false;
    }

    /// Sets the MCP clients switch of the draft (the consent box answered, or it went off).
    pub fn set_mcp_clients(&mut self, on: bool) {
        self.prefs.mcp_clients = on;
    }

    fn entry(&self) -> Option<&ProviderEntry> {
        self.sel.and_then(|k| self.prefs.provider(k))
    }

    fn consented(&self, entry: &ProviderEntry) -> bool {
        let host = entry.host();
        !host.is_empty()
            && self
                .env
                .consents
                .iter()
                .any(|(k, h)| *k == entry.kind && h.eq_ignore_ascii_case(&host))
    }

    fn has_key(&self, kind: ProviderKind) -> bool {
        self.env.keys.contains(&kind)
    }

    fn load_fields(&mut self) {
        let (name, base, model) = self.entry().map_or_else(
            || (String::new(), String::new(), String::new()),
            |e| (e.name.clone(), e.base_url.clone(), e.model.clone()),
        );
        self.name.set_text(&name);
        self.base.set_text(&base);
        self.model.set_text(&model);
        self.key.set_text("");
        self.replacing = false;
        self.models.clear();
        self.test = None;
        self.message = None;
        self.focus = None;
    }

    fn sync_draft(&mut self) {
        let (name, base, model) = (
            self.name.text().to_owned(),
            self.base.text().to_owned(),
            self.model.text().to_owned(),
        );
        if let Some(kind) = self.sel
            && let Some(e) = self.prefs.provider_mut(kind)
        {
            e.name = name;
            if !kind.preset().fixed_address {
                e.base_url = base;
            }
            e.model = model;
        }
    }

    fn text_field(&mut self, f: Field) -> &mut TextField {
        match f {
            Field::Name => &mut self.name,
            Field::Base => &mut self.base,
            Field::Key => &mut self.key,
            Field::Model => &mut self.model,
            Field::PriceIn => &mut self.price_in,
            Field::PriceOut => &mut self.price_out,
        }
    }

    fn text_field_ref(&self, f: Field) -> &TextField {
        match f {
            Field::Name => &self.name,
            Field::Base => &self.base,
            Field::Key => &self.key,
            Field::Model => &self.model,
            Field::PriceIn => &self.price_in,
            Field::PriceOut => &self.price_out,
        }
    }

    // ------------------------------------------------------------------ layout

    fn status_line(&self) -> String {
        let p = &self.prefs;
        if !p.enabled {
            return "The assistant is off: nothing runs and nothing is sent".to_owned();
        }
        let Some(active) = p.active_provider() else {
            return "Set up a provider below to start".to_owned();
        };
        if !self.consented(active) {
            return format!(
                "Waiting for your agreement to send to {}: you are asked at the first use",
                active.host()
            );
        }
        "The assistant is on and ready".to_owned()
    }

    fn price_rows(&self) -> Vec<PriceRow> {
        let table = self.prefs.price_table();
        let mut rows: Vec<PriceRow> = Vec::new();
        for p in &table.prices {
            rows.retain(|r| r.model != p.model);
            let yours = self.prefs.prices.iter().any(|u| u.model == p.model);
            rows.push(PriceRow {
                model: p.model.clone(),
                price: Some((p.input, p.output)),
                yours,
            });
        }
        if let Some(e) = self.entry()
            && !e.model.is_empty()
            && table.get(&e.model).is_none()
            && !rows.iter().any(|r| r.model == e.model)
        {
            rows.push(PriceRow {
                model: e.model.clone(),
                price: None,
                yours: false,
            });
        }
        rows.truncate(MAX_PRICE_ROWS);
        rows
    }

    /// Every part of the column, laid out from `y = 0`, and the height.
    fn items(&self, width: f64) -> (Vec<Item>, f64) {
        let mut b = Builder::new(width);
        let p = &self.prefs;

        // The switch.
        b.heading("Assistant");
        b.check(
            "Use the assistant",
            "Off: no worker, no network connection, and the assistant pane is hidden",
            Act::Enable,
            p.enabled,
        );
        b.line(&self.status_line(), false, false);
        b.gap(4.0);
        b.note("Nothing is sent until you set up a provider and agree to what is sent to it. The assistant sends your messages and a text summary of your song; audio, file paths and plug-in states are not sent.");

        // The providers.
        b.heading("Providers");
        b.text_at(0.0, "Add a provider", 12.0, true);
        b.gap(ROW - 8.0);
        let mut x = 0.0;
        for preset in &atomik_ai::PRESETS {
            let added = p.provider(preset.kind).is_some();
            let label = atomik_ui::i18n::tr(preset.display_name).into_owned();
            let w = text_w(&label) + 24.0;
            if x + w > width {
                x = 0.0;
                b.gap(ROW);
            }
            b.put(
                Rect::new(x, b.y, x + w, b.y + 26.0),
                Kind::Chip {
                    label,
                    act: Act::Add(preset.kind),
                    on: added,
                    enabled: !added,
                },
            );
            x += w + 6.0;
        }
        b.gap(ROW + 4.0);
        if p.providers.is_empty() {
            b.line(
                "No provider is set up. None is chosen for you.",
                true,
                false,
            );
        }
        for e in &p.providers {
            let on = self.sel == Some(e.kind);
            let rect = Rect::new(0.0, b.y, width, b.y + 40.0);
            b.put(
                rect,
                Kind::Card {
                    act: Act::Select(e.kind),
                    on,
                },
            );
            let in_use = p.active == Some(e.kind);
            b.text_at_xy(
                12.0,
                rect.y0 + 17.0,
                &if in_use {
                    format!("{}  (in use)", e.name)
                } else {
                    e.name.clone()
                },
                13.0,
                false,
            );
            let key_state = if self.has_key(e.kind) {
                "key stored"
            } else if e.kind.preset().key_required {
                "no key yet"
            } else {
                "no key needed"
            };
            let agreed = if self.consented(e) {
                "agreed"
            } else {
                "not agreed yet"
            };
            // Three short columns: where it goes, the key, the agreement.
            let place = if e.is_local() {
                atomik_ui::i18n::tr("this computer").into_owned()
            } else {
                e.host().chars().take(28).collect()
            };
            b.text_raw_xy(12.0, rect.y0 + 33.0, place, 11.0, true);
            b.text_at_xy(220.0, rect.y0 + 33.0, key_state, 11.0, true);
            b.text_at_xy(380.0, rect.y0 + 33.0, agreed, 11.0, true);
            b.gap(44.0);
        }

        // The provider being edited.
        if let Some(e) = self.entry() {
            let preset = e.kind.preset();
            b.gap(6.0);
            b.heading(&format!("Provider: {}", e.name));
            let label_w = 90.0;
            // Name.
            b.labelled(label_w, "Name", Field::Name, 300.0);
            // Address.
            if preset.fixed_address {
                b.text_at_xy(0.0, b.y + 18.0, "Address", 12.0, true);
                b.text_raw_xy(label_w, b.y + 18.0, e.effective_base_url(), 12.0, false);
                b.gap(ROW);
            } else {
                b.labelled(label_w, "Address", Field::Base, 460.0);
                if let Some(why) = e.address_problem() {
                    b.text_at_xy(label_w, b.y + 4.0, why, 11.5, true);
                    if let Some(Kind::Text { warn, .. }) = b.items.last_mut().map(|i| &mut i.kind) {
                        *warn = true;
                    }
                    b.gap(LINE + 4.0);
                }
            }
            // Key.
            b.text_at_xy(0.0, b.y + 18.0, "Key", 12.0, true);
            let has_key = self.has_key(e.kind);
            if has_key && !self.replacing {
                b.put(
                    Rect::new(label_w, b.y + 2.0, label_w + 200.0, b.y + 2.0 + FIELD_H),
                    Kind::Dots,
                );
                b.buttons_at(
                    label_w + 210.0,
                    &[
                        ("Replace", Act::ReplaceKey, true),
                        ("Remove", Act::RemoveKey, true),
                    ],
                );
            } else {
                b.put(
                    Rect::new(label_w, b.y + 2.0, label_w + 180.0, b.y + 2.0 + FIELD_H),
                    Kind::Field(Field::Key),
                );
                let mut specs = vec![("Save key", Act::SaveKey, !self.key.is_empty())];
                if has_key {
                    specs.push(("Cancel", Act::CancelReplace, true));
                }
                b.buttons_at(label_w + 190.0, &specs);
            }
            b.gap(ROW + 2.0);
            if let Some(m) = &self.message {
                b.line_at(label_w, m, false, false);
            }
            let note = if preset.key_required {
                "The key is write-only: it goes to the key store and is never shown again, never saved in the settings, a project, a log or the clipboard."
            } else {
                "A key is optional for this kind of server. It is write-only and kept like any other."
            };
            b.note_at(label_w, note);
            b.line_at(label_w, self.env.key_note.as_str(), true, false);
            b.gap(LINE);
            // Model and the test.
            let busy = self.env.testing;
            let row = b.y;
            b.buttons_at(
                label_w + 230.0,
                &[(
                    if busy {
                        "Testing..."
                    } else {
                        "Test connection"
                    },
                    Act::Test,
                    !busy && e.address_problem().is_none(),
                )],
            );
            b.y = row;
            b.labelled(label_w, "Model", Field::Model, 220.0);
            if let Some((ok, text, tools)) = &self.test {
                b.line_at(label_w, text, !*ok, !*ok);
                match tools {
                    Some(true) => b.line_at(label_w, "This model calls tools", true, false),
                    Some(false) => b.line_at(
                        label_w,
                        "This model does not call tools: the assistant needs one that does",
                        true,
                        true,
                    ),
                    None => {}
                }
            }
            if !self.models.is_empty() {
                b.text_at_xy(0.0, b.y + 16.0, "Models", 12.0, true);
                let mut x = label_w;
                for m in self.models.iter().take(MAX_MODEL_CHIPS) {
                    let w = (text_w(&m.name) + 20.0).min(width - label_w);
                    if x + w > width {
                        x = label_w;
                        b.gap(ROW);
                    }
                    b.put(
                        Rect::new(x, b.y, x + w, b.y + 26.0),
                        Kind::Chip {
                            label: m.name.clone(),
                            act: Act::Model(m.id.clone()),
                            on: m.id == e.model,
                            enabled: true,
                        },
                    );
                    x += w + 6.0;
                }
                b.gap(ROW + 2.0);
                if self.models.len() > MAX_MODEL_CHIPS {
                    b.line_at(
                        label_w,
                        "More models are listed by the server: type the name of one in the Model field",
                        true,
                        false,
                    );
                }
            }
            // The agreement.
            b.text_at_xy(0.0, b.y + 18.0, "Agreement", 12.0, true);
            if self.consented(e) {
                b.text_at_xy(
                    label_w,
                    b.y + 18.0,
                    &format!("Agreed to send to {}", e.host()),
                    12.0,
                    false,
                );
                b.gap(ROW);
                b.buttons_at(label_w, &[("Take back", Act::TakeBack, true)]);
            } else {
                b.text_at_xy(
                    label_w,
                    b.y + 18.0,
                    "Not agreed yet: you are asked before the first request",
                    12.0,
                    true,
                );
            }
            b.gap(ROW + 4.0);
            b.buttons_at(
                0.0,
                &[
                    ("Use this provider", Act::Use, p.active != Some(e.kind)),
                    ("Remove provider", Act::Remove, true),
                ],
            );
            b.gap(ROW + 6.0);
        }

        // The free local path.
        b.heading("Free and private: a model on this computer");
        b.note("You can run the assistant at no cost and keep everything on this computer. Install Ollama or LM Studio, load a model that supports tool calling, add that server above and pick the model. Atomik Rack does not choose a model for you and downloads nothing.");

        // Cost.
        b.heading("Cost");
        b.line(&totals_line("This run", &self.env.session), false, false);
        b.line(&totals_line("This month", &self.env.month), false, false);
        b.gap(4.0);
        b.note("There is no limit: the cost of each request and these totals are shown, and nothing is ever stopped because of cost. A model without a price shows tokens only; a model on this computer costs nothing.");
        b.text_at_xy(
            0.0,
            b.y + 12.0,
            "Prices, US dollars per million tokens",
            12.0,
            true,
        );
        b.gap(ROW - 8.0);
        for PriceRow {
            model,
            price,
            yours,
        } in self.price_rows()
        {
            let on = self.price_sel.as_deref() == Some(model.as_str());
            let rect = Rect::new(0.0, b.y, width, b.y + 26.0);
            b.put(
                rect,
                Kind::Card {
                    act: Act::Price(model.clone()),
                    on,
                },
            );
            b.text_raw_xy(10.0, rect.y0 + 17.0, model.clone(), 12.0, false);
            let text = match price {
                Some((i, o)) => format!("in {}  out {}", dollars(i), dollars(o)),
                None => "no price".to_owned(),
            };
            b.text_at_xy(260.0, rect.y0 + 17.0, &text, 12.0, true);
            if yours {
                b.text_at_xy(480.0, rect.y0 + 17.0, "(yours)", 12.0, true);
            }
            b.gap(28.0);
        }
        if self.price_sel.is_some() {
            b.text_at_xy(0.0, b.y + 18.0, "Input", 12.0, true);
            b.put(
                Rect::new(50.0, b.y + 2.0, 130.0, b.y + 2.0 + FIELD_H),
                Kind::Field(Field::PriceIn),
            );
            b.text_at_xy(146.0, b.y + 18.0, "Output", 12.0, true);
            b.put(
                Rect::new(200.0, b.y + 2.0, 280.0, b.y + 2.0 + FIELD_H),
                Kind::Field(Field::PriceOut),
            );
            let valid = self.price_in.text().parse::<f64>().is_ok()
                && self.price_out.text().parse::<f64>().is_ok();
            let yours = self
                .price_sel
                .as_deref()
                .is_some_and(|m| p.prices.iter().any(|u| u.model == m));
            b.gap(ROW + 2.0);
            b.buttons_at(
                0.0,
                &[
                    ("Set my price", Act::SetPrice, valid),
                    ("Use built in", Act::ResetPrice, yours),
                ],
            );
            b.gap(ROW + 4.0);
        }
        b.note("The built-in prices are the ones the providers published on the date the program was made; set your own if they change.");

        // What is sent.
        b.heading("What is sent");
        b.check(
            "Anonymise names",
            "Tracks, devices and clips are sent as Track 3, Synth 2; the author, e-mail and web address of the song are never sent",
            Act::Anonymise,
            p.anonymise_names,
        );
        b.check(
            "Run while the song plays",
            "The assistant keeps working during playback; previewing and accepting are disabled while recording",
            Act::WhilePlaying,
            p.run_while_playing,
        );

        // MCP clients.
        b.heading("MCP clients");
        b.check(
            "Let MCP clients work on the open song",
            "A program on this computer that you connect, such as Claude Code, can read the song and draft proposals with the assistant's tools. It sends what it reads to its own AI provider, under that provider's terms. Nothing changes until you accept a proposal in the Assistant pane",
            Act::McpClients,
            p.mcp_clients,
        );
        if !self.env.mcp_status.is_empty() {
            let status = self.env.mcp_status.clone();
            b.note(&status);
        }
        if !self.env.mcp_command.is_empty() {
            b.text_raw_xy(0.0, b.y + 14.0, self.env.mcp_command.clone(), 11.0, true);
            b.gap(22.0);
            b.buttons_at(0.0, &[("Copy command", Act::CopyMcp, true)]);
            b.gap(ROW + 4.0);
            b.note("Run the command once in a terminal to connect Claude Code, or see the manual for the .mcp.json form.");
        }

        // History.
        b.heading("Chat history");
        let y = b.y;
        b.put(
            Rect::new(0.0, y, 170.0, y + 26.0),
            Kind::Chip {
                label: atomik_ui::i18n::tr("Per project").into_owned(),
                act: Act::History(HistoryMode::PerProject),
                on: p.history == HistoryMode::PerProject,
                enabled: true,
            },
        );
        b.put(
            Rect::new(178.0, y, 300.0, y + 26.0),
            Kind::Chip {
                label: atomik_ui::i18n::tr("Keep none").into_owned(),
                act: Act::History(HistoryMode::KeepNone),
                on: p.history == HistoryMode::KeepNone,
                enabled: true,
            },
        );
        b.buttons_at(320.0, &[("Clear History", Act::ClearHistory, true)]);
        b.gap(ROW + 4.0);
        b.note("Per project keeps each project's conversation in the program's data folder, never in the project file. Keep none forgets a conversation when the project closes.");

        // Send log.
        b.heading("Send log");
        b.text_at_xy(0.0, b.y + 18.0, "Keep for", 12.0, true);
        b.stepper(
            110.0,
            &format!("{} days", p.send_log_days),
            Act::Days(-1),
            Act::Days(1),
        );
        b.text_at_xy(300.0, b.y + 18.0, "Size", 12.0, true);
        b.stepper(
            360.0,
            &format!("{} MB", p.send_log_mb),
            Act::Megabytes(-1),
            Act::Megabytes(1),
        );
        b.gap(ROW + 2.0);
        b.buttons_at(0.0, &[("Clear send log", Act::ClearSendLog, true)]);
        b.gap(ROW + 4.0);
        b.note("Help > Assistant Send Log shows every request the assistant made: when, to whom, what it carried and what it cost. The oldest records are dropped first. Shift moves by ten.");
        b.note("Saved in assistant.json next to settings.json when you press Apply. A key is never saved there.");
        let height = b.y + 12.0;
        (b.items, height)
    }

    /// The part of the panel the column scrolls in.
    fn viewport(panel: Rect) -> Rect {
        Rect::new(
            panel.x0 + PAD,
            panel.y0 + TITLE,
            panel.x1 - PAD,
            panel.y1 - FOOTER,
        )
    }

    /// The tallest scroll.
    fn max_scroll(&self, panel: Rect) -> f64 {
        let view = Self::viewport(panel);
        let (_, height) = self.items(view.width());
        (height - view.height()).max(0.0)
    }

    /// The height the tab asks of the dialog: none of its own, it scrolls.
    pub fn content_height(&self) -> f64 {
        0.0
    }

    // ------------------------------------------------------------------ events

    fn press_act(&mut self, act: Act, shift: bool) -> Option<AssistantAction> {
        let step = if shift { 10 } else { 1 };
        match act {
            Act::Enable => {
                self.prefs.enabled = !self.prefs.enabled && !self.prefs.providers.is_empty();
            }
            Act::Anonymise => self.prefs.anonymise_names = !self.prefs.anonymise_names,
            Act::McpClients => {
                if self.prefs.mcp_clients {
                    self.prefs.mcp_clients = false;
                    return Some(AssistantAction::McpClients(false));
                }
                return Some(AssistantAction::McpClients(true));
            }
            Act::CopyMcp => return Some(AssistantAction::CopyMcpCommand),
            Act::WhilePlaying => self.prefs.run_while_playing = !self.prefs.run_while_playing,
            Act::Add(kind) => {
                self.prefs.add_provider(kind);
                self.sel = Some(kind);
                self.load_fields();
            }
            Act::Select(kind) => {
                if self.sel != Some(kind) {
                    self.sel = Some(kind);
                    self.load_fields();
                }
            }
            Act::Use => {
                if let Some(k) = self.sel {
                    self.prefs.active = Some(k);
                }
            }
            Act::Remove => {
                if let Some(k) = self.sel {
                    self.prefs.remove_provider(k);
                    self.env.consents.retain(|(c, _)| *c != k);
                    self.sel = self
                        .prefs
                        .active
                        .or_else(|| self.prefs.providers.first().map(|p| p.kind));
                    self.load_fields();
                }
            }
            Act::SaveKey => return self.save_key(),
            Act::ReplaceKey => {
                self.replacing = true;
                self.focus = Some(Field::Key);
            }
            Act::CancelReplace => {
                self.replacing = false;
                self.key.set_text("");
                self.focus = None;
            }
            Act::RemoveKey => {
                if let Some(k) = self.sel {
                    return Some(AssistantAction::RemoveKey(k));
                }
            }
            Act::Test => {
                self.sync_draft();
                self.test = None;
                if let Some(e) = self.entry() {
                    return Some(AssistantAction::Test(e.clone()));
                }
            }
            Act::Model(id) => {
                self.model.set_text(&id);
                self.sync_draft();
            }
            Act::TakeBack => {
                if let Some(k) = self.sel {
                    self.env.consents.retain(|(c, _)| *c != k);
                    return Some(AssistantAction::TakeBack(k));
                }
            }
            Act::History(mode) => self.prefs.history = mode,
            Act::ClearHistory => return Some(AssistantAction::ClearHistory),
            Act::Days(d) => {
                let v = i64::from(self.prefs.send_log_days) + i64::from(d * step);
                self.prefs.send_log_days =
                    v.clamp(i64::from(SEND_LOG_DAYS.0), i64::from(SEND_LOG_DAYS.1)) as u32;
            }
            Act::Megabytes(d) => {
                let v = i64::from(self.prefs.send_log_mb) + i64::from(d * step);
                self.prefs.send_log_mb =
                    v.clamp(i64::from(SEND_LOG_MB.0), i64::from(SEND_LOG_MB.1)) as u32;
            }
            Act::ClearSendLog => return Some(AssistantAction::ClearSendLog),
            Act::Price(model) => {
                let table = self.prefs.price_table();
                let (i, o) = table
                    .get(&model)
                    .map_or((0.0, 0.0), |p| (p.input, p.output));
                self.price_in.set_text(&trim_number(i));
                self.price_out.set_text(&trim_number(o));
                self.price_sel = Some(model);
            }
            Act::SetPrice => {
                if let (Some(m), Ok(i), Ok(o)) = (
                    self.price_sel.clone(),
                    self.price_in.text().parse::<f64>(),
                    self.price_out.text().parse::<f64>(),
                ) {
                    self.prefs.set_price(&m, i, o);
                }
            }
            Act::ResetPrice => {
                if let Some(m) = self.price_sel.clone() {
                    self.prefs.clear_price(&m);
                    let table = self.prefs.price_table();
                    if let Some(p) = table.get(&m) {
                        self.price_in.set_text(&trim_number(p.input));
                        self.price_out.set_text(&trim_number(p.output));
                    }
                }
            }
        }
        None
    }

    fn save_key(&mut self) -> Option<AssistantAction> {
        let kind = self.sel?;
        let text = self.key.text().trim().to_owned();
        if text.is_empty() {
            return None;
        }
        // The field forgets the key at once: it lives in the action until the shell stores it.
        self.key.set_text("");
        self.replacing = false;
        self.focus = None;
        Some(AssistantAction::SetKey(kind, Secret::new(text)))
    }

    /// Handles an event inside `panel`.
    pub(crate) fn handle(&mut self, event: &UiEvent, panel: Rect) -> TabOutcome {
        let view = Self::viewport(panel);
        match event {
            UiEvent::PointerMove { pos, .. } => self.hover = Some(*pos),
            UiEvent::PointerLeave => self.hover = None,
            UiEvent::Wheel { delta, .. } => {
                let max = self.max_scroll(panel);
                self.scroll = (self.scroll - delta.y * SCROLL_STEP).clamp(0.0, max);
            }
            UiEvent::Ime(e) => {
                if let Some(f) = self.focus.filter(|f| *f != Field::Key) {
                    self.text_field(f).handle_ime(e);
                    self.sync_draft();
                }
            }
            UiEvent::Key {
                key,
                modifiers,
                pressed: true,
            } => return self.key_event(key, *modifiers),
            UiEvent::PointerDown {
                pos,
                button: PointerButton::Primary,
                modifiers,
                clicks,
            } => {
                if !view.contains(*pos) {
                    return TabOutcome::Open;
                }
                let at = Point::new(pos.x - view.x0, pos.y - view.y0 + self.scroll);
                let (items, _) = self.items(view.width());
                let hit = items
                    .iter()
                    .rev()
                    .find(|i| {
                        i.rect.contains(at)
                            && !matches!(i.kind, Kind::Text { .. } | Kind::Heading(_) | Kind::Dots)
                    })
                    .cloned();
                match hit.map(|i| i.kind) {
                    Some(Kind::Field(f)) => {
                        self.focus = Some(f);
                        self.text_field(f).press(*pos, *clicks, modifiers.shift);
                    }
                    Some(
                        Kind::Button {
                            act, enabled: true, ..
                        }
                        | Kind::Chip {
                            act, enabled: true, ..
                        }
                        | Kind::Check { act, .. }
                        | Kind::Card { act, .. },
                    ) => {
                        // A click on anything but a field leaves the field.
                        self.focus = None;
                        if let Some(action) = self.press_act(act, modifiers.shift) {
                            return TabOutcome::Assistant(action);
                        }
                    }
                    _ => self.focus = None,
                }
            }
            _ => {}
        }
        TabOutcome::Open
    }

    fn key_event(&mut self, key: &Key, m: Modifiers) -> TabOutcome {
        let Some(f) = self.focus else {
            return match key {
                Key::Escape => TabOutcome::Cancel,
                Key::Enter => TabOutcome::Apply,
                _ => TabOutcome::Open,
            };
        };
        match key {
            Key::Escape => {
                if f == Field::Key {
                    self.key.set_text("");
                    self.replacing =
                        self.replacing && self.entry().is_some_and(|e| self.has_key(e.kind));
                }
                self.focus = None;
            }
            Key::Enter => {
                if f == Field::Key {
                    if let Some(action) = self.save_key() {
                        return TabOutcome::Assistant(action);
                    }
                } else {
                    self.focus = None;
                }
            }
            _ => {
                if f == Field::Key && would_copy(key, m) {
                    return TabOutcome::Open;
                }
                if self.text_field(f).handle_key(key, m).handled() {
                    self.sync_draft();
                }
            }
        }
        TabOutcome::Open
    }

    // ------------------------------------------------------------------ paint

    /// Paints the tab inside `panel`.
    pub fn paint(&self, canvas: &mut dyn Canvas, theme: &Theme, panel: Rect) {
        let view = Self::viewport(panel);
        let (items, height) = self.items(view.width());
        let scroll = self.scroll.min((height - view.height()).max(0.0));
        let at = |r: Rect| r + atomik_ui::kurbo::Vec2::new(view.x0, view.y0 - scroll);
        let hover = self
            .hover
            .filter(|p| view.contains(*p))
            .map(|p| Point::new(p.x - view.x0, p.y - view.y0 + scroll));
        let colors = FieldColors {
            text: theme.text,
            caret: theme.text,
            selection: theme.focus.with_alpha(0.35),
        };
        canvas.push_clip(&view.into());
        for item in &items {
            let r = at(item.rect);
            if r.y1 < view.y0 || r.y0 > view.y1 {
                continue;
            }
            let lit = hover.is_some_and(|p| item.rect.contains(p));
            match &item.kind {
                Kind::Heading(text) => {
                    canvas.text(
                        &TextRun::verbatim(
                            text.clone(),
                            Point::new(r.x0, r.y0 + 17.0),
                            13.0,
                            theme.text,
                        )
                        .weight(600),
                    );
                    canvas.stroke_with(
                        atomik_ui::kurbo::Line::new(
                            Point::new(r.x0, r.y1 - 2.0),
                            Point::new(r.x1, r.y1 - 2.0),
                        ),
                        1.0,
                        theme.section_line,
                    );
                }
                Kind::Text {
                    text,
                    size,
                    muted,
                    warn,
                } => {
                    let color = if *warn {
                        theme.warning
                    } else if *muted {
                        theme.text_muted
                    } else {
                        theme.text
                    };
                    canvas.text(&TextRun::verbatim(
                        text.clone(),
                        Point::new(r.x0, r.y0 + f64::from(*size) + 1.0),
                        *size,
                        color,
                    ));
                }
                Kind::Button { label, enabled, .. } | Kind::Chip { label, enabled, .. } => {
                    let on = matches!(&item.kind, Kind::Chip { on: true, .. });
                    let shape = RoundedRect::from_rect(r, 6.0);
                    canvas.fill_with(
                        shape,
                        if on || (lit && *enabled) {
                            theme.selection
                        } else {
                            theme.browser_row
                        },
                    );
                    canvas.text(
                        &TextRun::verbatim(
                            label.clone(),
                            Point::new(r.center().x, r.y0 + 17.0),
                            12.0,
                            if *enabled {
                                theme.text
                            } else {
                                theme.text_muted
                            },
                        )
                        .weight(if on { 700 } else { 400 })
                        .align(Align::Center),
                    );
                }
                Kind::Check {
                    label, hint, on, ..
                } => {
                    if lit {
                        canvas.fill_with(RoundedRect::from_rect(r, 6.0), theme.browser_row);
                    }
                    let boxr = Rect::new(r.x0 + 8.0, r.y0 + 6.0, r.x0 + 24.0, r.y0 + 22.0);
                    let shape = RoundedRect::from_rect(boxr, 3.0);
                    if *on {
                        canvas.fill_with(shape, theme.focus);
                    }
                    canvas.stroke_with(shape, 1.2, theme.text_muted);
                    canvas.text(&TextRun::verbatim(
                        label.clone(),
                        Point::new(r.x0 + 36.0, r.y0 + 18.0),
                        13.0,
                        theme.text,
                    ));
                    for (i, line) in wrap(atomik_ui::i18n::t(hint), wrap_chars(r.width() - 36.0))
                        .into_iter()
                        .enumerate()
                    {
                        canvas.text(&TextRun::verbatim(
                            line,
                            Point::new(r.x0 + 36.0, r.y0 + 36.0 + i as f64 * 14.0),
                            11.0,
                            theme.text_muted,
                        ));
                    }
                }
                Kind::Card { on, .. } => {
                    let shape = RoundedRect::from_rect(r, 6.0);
                    if *on {
                        canvas.fill_with(shape, theme.selection);
                    } else if lit {
                        canvas.fill_with(shape, theme.browser_row);
                    }
                    canvas.stroke_with(shape, 1.0, theme.section_line);
                }
                Kind::Dots => {
                    canvas.fill_with(RoundedRect::from_rect(r, 5.0), theme.browser_row);
                    canvas.text(&TextRun::new(
                        "\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}",
                        Point::new(r.x0 + 8.0, r.y0 + 18.0),
                        13.0,
                        theme.text,
                    ));
                }
                Kind::Field(f) => {
                    canvas.fill_with(RoundedRect::from_rect(r, 5.0), theme.browser_row);
                    let focused = self.focus == Some(*f);
                    if focused {
                        canvas.stroke_with(RoundedRect::from_rect(r, 5.0), 1.5, theme.focus);
                    }
                    if *f == Field::Key {
                        // Dots for what was typed; the key itself is never drawn.
                        let n = self.key.len();
                        let dots: String = "\u{2022}".repeat(n.min(60));
                        canvas.text(&TextRun::new(
                            dots.clone(),
                            Point::new(r.x0 + 8.0, r.y0 + 18.0),
                            13.0,
                            theme.text,
                        ));
                        if focused {
                            let w = canvas.text_width(&TextRun::new(
                                dots,
                                Point::new(0.0, 0.0),
                                13.0,
                                theme.text,
                            ));
                            canvas.fill_with(
                                Rect::new(r.x0 + 9.0 + w, r.y0 + 5.0, r.x0 + 10.0 + w, r.y1 - 5.0),
                                theme.text,
                            );
                        } else if n == 0 {
                            canvas.text(&TextRun::new(
                                "Paste or type the key",
                                Point::new(r.x0 + 8.0, r.y0 + 18.0),
                                12.0,
                                theme.text_muted,
                            ));
                        }
                    } else {
                        self.text_field_ref(*f)
                            .paint(canvas, r, 12.5, 18.0, colors, focused);
                    }
                }
            }
        }
        canvas.pop_clip();
        // The scroll bar.
        let max = (height - view.height()).max(0.0);
        if max > 0.0 {
            let track = Rect::new(view.x1 - 4.0, view.y0, view.x1, view.y1);
            let h = (view.height() * view.height() / height).max(24.0);
            let y = view.y0 + (view.height() - h) * (scroll / max);
            canvas.fill_with(
                RoundedRect::from_rect(Rect::new(track.x0, y, track.x1, y + h), 2.0),
                theme.section_line,
            );
        }
    }
}

/// `4` or `4.5`: a number without trailing zeros.
fn trim_number(v: f64) -> String {
    let s = format!("{v:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() {
        "0".to_owned()
    } else {
        s.to_owned()
    }
}

/// The width of a short label at the size chips use (an estimate: the layout runs before any
/// text is measured).
fn text_w(text: &str) -> f64 {
    crate::menubar::text_width(text)
}

/// How many characters of the small size fit in `width`.
fn wrap_chars(width: f64) -> usize {
    ((width / 6.2) as usize).max(24)
}

struct Builder {
    width: f64,
    y: f64,
    items: Vec<Item>,
}

impl Builder {
    fn new(width: f64) -> Self {
        Self {
            width,
            y: 4.0,
            items: Vec::new(),
        }
    }

    fn put(&mut self, rect: Rect, kind: Kind) {
        self.items.push(Item { rect, kind });
    }

    fn gap(&mut self, h: f64) {
        self.y += h;
    }

    fn heading(&mut self, text: &str) {
        self.y += 10.0;
        let rect = Rect::new(0.0, self.y, self.width, self.y + 26.0);
        self.put(rect, Kind::Heading(atomik_ui::i18n::tr(text).into_owned()));
        self.y += 32.0;
    }

    /// A text with its top-left at `(x, y)`; `muted` for the quiet colour.
    fn text_at_xy(&mut self, x: f64, y: f64, text: &str, size: f32, muted: bool) {
        let shown = atomik_ui::i18n::tr(text).into_owned();
        self.text_raw_xy(x, y, shown, size, muted);
    }

    /// [`Self::text_at_xy`] for a text that is already what the screen shows (a host, a model,
    /// a line made of translated parts): it is not looked up in the language again.
    fn text_raw_xy(&mut self, x: f64, y: f64, text: String, size: f32, muted: bool) {
        // The text is drawn with its baseline near `y`, so the rectangle starts a little above.
        let rect = Rect::new(x, y - f64::from(size) - 1.0, self.width, y + 4.0);
        self.put(
            rect,
            Kind::Text {
                text,
                size,
                muted,
                warn: false,
            },
        );
    }

    /// A text at the current row: `y` is the top of the row.
    fn text_at(&mut self, x: f64, text: &str, size: f32, muted: bool) {
        let y = self.y;
        self.text_at_xy(x, y + f64::from(size) + 1.0, text, size, muted);
    }

    /// A single line of text on its own row.
    fn line(&mut self, text: &str, muted: bool, warn: bool) {
        self.line_at(0.0, text, muted, warn);
    }

    fn line_at(&mut self, x: f64, text: &str, muted: bool, warn: bool) {
        let rect = Rect::new(x, self.y, self.width, self.y + LINE);
        self.put(
            rect,
            Kind::Text {
                text: atomik_ui::i18n::tr(text).into_owned(),
                size: 12.0,
                muted,
                warn,
            },
        );
        self.y += LINE + 2.0;
    }

    fn note(&mut self, text: &str) {
        self.note_at(0.0, text);
    }

    fn note_at(&mut self, x: f64, text: &str) {
        let chars = wrap_chars(self.width - x);
        for line in wrap(atomik_ui::i18n::t(text), chars) {
            let rect = Rect::new(x, self.y, self.width, self.y + LINE);
            self.put(
                rect,
                Kind::Text {
                    text: line,
                    size: 11.5,
                    muted: true,
                    warn: false,
                },
            );
            self.y += LINE;
        }
        self.y += 6.0;
    }

    fn check(&mut self, label: &str, hint: &str, act: Act, on: bool) {
        let lines = wrap(atomik_ui::i18n::t(hint), wrap_chars(self.width - 36.0)).len() as f64;
        let h = 40.0 + (lines - 1.0).max(0.0) * 14.0;
        let rect = Rect::new(0.0, self.y, self.width, self.y + h);
        self.put(
            rect,
            Kind::Check {
                label: atomik_ui::i18n::tr(label).into_owned(),
                hint: hint.to_owned(),
                act,
                on,
            },
        );
        self.y += h + 2.0;
    }

    /// A label at the left and a text field after it, on one row.
    fn labelled(&mut self, label_w: f64, label: &str, field: Field, w: f64) {
        self.text_at_xy(0.0, self.y + 18.0, label, 12.0, true);
        self.put(
            Rect::new(label_w, self.y + 2.0, label_w + w, self.y + 2.0 + FIELD_H),
            Kind::Field(field),
        );
        self.y += ROW + 2.0;
    }

    /// A row of buttons from `x`, each as wide as its label needs in the language in use.
    fn buttons_at(&mut self, x: f64, specs: &[(&str, Act, bool)]) {
        let mut x = x;
        for (label, act, enabled) in specs {
            let label = atomik_ui::i18n::tr(label).into_owned();
            let w = text_w(&label) + 24.0;
            let rect = Rect::new(x, self.y + 2.0, x + w, self.y + 2.0 + FIELD_H);
            self.put(
                rect,
                Kind::Button {
                    label,
                    act: act.clone(),
                    enabled: *enabled,
                },
            );
            x += w + 8.0;
        }
    }

    /// `[-] text [+]` at `x`.
    fn stepper(&mut self, x: f64, text: &str, less: Act, more: Act) {
        self.put(
            Rect::new(x, self.y + 2.0, x + 28.0, self.y + 2.0 + FIELD_H),
            Kind::Button {
                label: "-".into(),
                act: less,
                enabled: true,
            },
        );
        self.put(
            Rect::new(x + 32.0, self.y + 6.0, x + 132.0, self.y + 2.0 + FIELD_H),
            Kind::Text {
                text: atomik_ui::i18n::tr(text).into_owned(),
                size: 12.0,
                muted: false,
                warn: false,
            },
        );
        self.put(
            Rect::new(x + 136.0, self.y + 2.0, x + 164.0, self.y + 2.0 + FIELD_H),
            Kind::Button {
                label: "+".into(),
                act: more,
                enabled: true,
            },
        );
    }
}

#[cfg(test)]
#[path = "assistant_tab_tests.rs"]
mod tests;
