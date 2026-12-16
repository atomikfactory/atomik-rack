//! The assistant's conversation in the shell: the Assistant pane, the requests of the user, the
//! agent loop once a frame.
//!
//! The pane is a view ([`atomik_ui::AssistantView`]) handed a plain model each time something it
//! shows changed (a fingerprint decides, so an idle frame builds nothing). Its buttons come back as
//! [`AssistantAction`]s: the song's own ones (preview, accept, reject, check an item) are answered
//! by the app core; the rest (send, stop, clear, open the settings, remove a chip, ask again,
//! continue) are answered here. A message goes through [`Shell::assistant_may_send`] first: a
//! missing agreement opens the consent dialog instead of sending.
//!
//! The pane exists while the assistant is on. Turning the assistant off ends the worker thread.

use super::*;
use crate::assist::agent::{EndKind, Entry, StartRequest};
use crate::assist::audio::{AttachKind, Attachment, AudioPlan};
use crate::assist::{InlineAnchor, InlineAsk, InlinePreset, InlineRequest, InlineTarget};
use crate::assist_audio_worker::AudioJob;
use atomik_ui::{
    ASSISTANT_PANEL_WIDTH, AssistantAction, AssistantLine, AssistantModel, AssistantNotice,
    AssistantStatus, AudioConfirm, AudioControl,
};

/// Where the audio of a message stands.
enum AudioState {
    /// The worker renders it.
    Rendering(AudioJob),
    /// Ready: the next Send sends it with the message.
    Ready(Attachment),
}

/// A message whose audio is being prepared or waits for the user's Send. Nothing has been sent.
pub(super) struct PendingAudio {
    /// What the user wrote.
    text: String,
    /// What is rendered.
    plan: AudioPlan,
    state: AudioState,
    /// The project it was asked in: another project drops it.
    project: Option<PathBuf>,
}

/// What a provider that takes this much gets: the clip when it hears audio, else the picture when
/// it reads pictures, else nothing.
fn attach_kind(caps: &atomik_ai::Capabilities) -> Option<AttachKind> {
    if caps.audio_in {
        Some(AttachKind::Audio)
    } else if caps.image_in {
        Some(AttachKind::Spectrogram)
    } else {
        None
    }
}

/// The strips of a plan in the words of the pane's language.
fn strips_words(plan: &AudioPlan) -> String {
    match plan.strip_names.len() {
        0 => atomik_ui::i18n::t("master").to_owned(),
        1..=3 => plan.strip_names.join(", "),
        n => atomik_ui::i18n::tf(
            "{a}, {b} and {n} more",
            &[
                ("a", &plan.strip_names[0]),
                ("b", &plan.strip_names[1]),
                ("n", &(n - 2).to_string()),
            ],
        ),
    }
}

/// The narrowest the docked pane is made when the window is small; below it the pane is hidden
/// (it can be detached).
const MIN_ASSISTANT_WIDTH: f64 = 220.0;

/// An answer of the assistant as the pane shows it: its words, and below them the sections of
/// the manual it cites as links. A citation of a section the manual does not have stays plain
/// text.
pub(super) fn answer_lines(text: &str) -> Vec<AssistantLine> {
    let cited = crate::assist::teach::resolve_citations(text);
    let mut lines = vec![AssistantLine::Assistant(cited.body)];
    if !cited.links.is_empty() {
        lines.push(AssistantLine::Sources(
            cited
                .links
                .into_iter()
                .map(|l| atomik_ui::assistant_panel::SourceLink {
                    label: l.label,
                    section: l.section,
                })
                .collect(),
        ));
    }
    lines
}

/// What the assistant says about the pane that had the keyboard: its name for the model.
fn pane_label(pane: Pane) -> &'static str {
    match pane {
        Pane::Rack => "rack",
        Pane::Transport => "transport",
        Pane::Arrangement => "arrangement",
        Pane::PianoRoll => "piano roll",
        Pane::TabEditor => "tab editor",
        Pane::ChordSheet => "chord sheet",
        Pane::ChordTrainer => "chord trainer",
        Pane::Console => "console",
        Pane::SampleEditor => "sample editor",
        Pane::StepEditor => "step editor",
        Pane::SliceEditor => "slice editor",
        Pane::AudioEditor => "audio editor",
        Pane::SeqEditor => "sequencer",
        Pane::ContainerEditor => "container editor",
        Pane::PluginParams => "plugin parameters",
        Pane::FileBrowser => "file browser",
        Pane::PianoKeys => "piano keys",
        Pane::TrackPanel => "track panel",
        Pane::History => "undo history",
        Pane::Assistant => "assistant",
        Pane::Launcher => "launcher",
        Pane::SpectrumEq => "spectrum eq",
        Pane::Video => "video",
        Pane::RecordingMeter => "recording meter",
        Pane::Fretboard => "fretboard",
        Pane::BigMeter => "big meter",
    }
}

pub(super) fn notice_of(end: &EndKind) -> AssistantNotice {
    match end {
        EndKind::Done | EndKind::Stopped => AssistantNotice::Stopped,
        EndKind::Limit(what) => AssistantNotice::Limit(what.clone()),
        EndKind::Auth => AssistantNotice::Auth,
        EndKind::RateLimit(s) => AssistantNotice::RateLimit(*s),
        EndKind::Offline => AssistantNotice::Offline,
        EndKind::Refusal => AssistantNotice::Refusal,
        EndKind::MaxTokens => AssistantNotice::MaxTokens,
        EndKind::Overloaded => AssistantNotice::Overloaded,
        EndKind::Failed(why) => AssistantNotice::Failed(why.clone()),
    }
}

impl<B: AudioBackend> Shell<B> {
    /// The name of the step Undo runs, for the Edit menu: `Assistant: <title>` for a step an
    /// accepted proposal made, else the step's own name.
    pub fn undo_menu_label(&self) -> Option<std::borrow::Cow<'static, str>> {
        match self.core.assist_step_proposal_title() {
            Some(title) => Some(std::borrow::Cow::Owned(atomik_ui::i18n::tf(
                "Assistant: {title}",
                &[("title", &title)],
            ))),
            None => self
                .core
                .document()
                .undo_label()
                .map(std::borrow::Cow::Borrowed),
        }
    }

    /// The assistant is on: its pane and commands exist. Letting MCP clients work on the song
    /// turns the pane on too, without a provider of its own: their proposals show there.
    pub(super) fn assistant_available(&self) -> bool {
        self.assistant.prefs().enabled || self.assistant.prefs().mcp_clients
    }

    /// The Assistant pane shows (docked or in its window): the assistant is on and the pane was
    /// switched on. Off hides it whatever was saved.
    pub(super) fn assistant_pane_shown(&self) -> bool {
        self.ui.assistant_visible && self.assistant_available()
    }

    /// The column of the docked pane: on the right, left of the Undo History column, narrower
    /// when the window leaves the rest less than [`MIN_REST_WIDTH`].
    pub(super) fn assistant_rect(&self) -> Option<Rect> {
        if !self.assistant_pane_shown() || self.assistant_detached() {
            return None;
        }
        let left = self.file_browser_rect().map_or(0.0, |r| r.x1);
        let right = self
            .history_rect()
            .or_else(|| self.track_panel_rect())
            .map_or(self.size().width, |r| r.x0);
        let top = self.top();
        let bottom = self.content_bottom().max(top + 1.0);
        let room = (right - left - MIN_REST_WIDTH).max(0.0);
        let width = ASSISTANT_PANEL_WIDTH.min(room);
        (width >= MIN_ASSISTANT_WIDTH).then(|| Rect::new(right - width, top, right, bottom))
    }

    /// What the commands say when the assistant is off.
    pub(super) fn assistant_unavailable(&mut self) {
        self.notify(atomik_ui::i18n::t(
            "The assistant is off: turn it on in Settings > Assistant",
        ));
    }

    /// View > Panels > Assistant: shows or hides the pane (a detached one closes its window).
    pub(super) fn toggle_assistant(&mut self) {
        if !self.assistant_available() {
            self.assistant_unavailable();
            return;
        }
        if self.assistant_detached() {
            self.set_detached(WindowKind::Assistant, false);
            self.ui.assistant_visible = false;
        } else {
            self.ui.assistant_visible = !self.ui.assistant_visible;
        }
        let shown = self.assistant_pane_shown();
        let focus = if shown {
            Pane::Assistant
        } else {
            self.live_pane(self.focus)
        };
        self.set_focus(focus);
        self.layout_view();
        self.ui_changed();
        self.repaint = true;
    }

    /// The context chips the next request will carry: the user's selection and the loop range,
    /// each with the index that removes it.
    fn assistant_chips(&self) -> Vec<(usize, String)> {
        let mut out = Vec::new();
        if !self.chips_off[0] {
            let sel = crate::assist::tools::AssistHost::selection(&*self.core);
            let label = if !sel.clips.is_empty() {
                Some(atomik_ui::i18n::tn(
                    sel.clips.len() as u64,
                    "Selection: {n} clip",
                    "Selection: {n} clips",
                ))
            } else if !sel.tracks.is_empty() {
                Some(atomik_ui::i18n::tn(
                    sel.tracks.len() as u64,
                    "Selection: {n} track",
                    "Selection: {n} tracks",
                ))
            } else if !sel.devices.is_empty() {
                Some(atomik_ui::i18n::tn(
                    sel.devices.len() as u64,
                    "Selection: {n} device",
                    "Selection: {n} devices",
                ))
            } else {
                None
            };
            out.extend(label.map(|l| (0, l)));
        }
        if !self.chips_off[1]
            && let Some((a, b)) = self.loop_bars()
        {
            out.push((
                1,
                atomik_ui::i18n::tf(
                    "Loop: bars {a}-{b}",
                    &[("a", &a.to_string()), ("b", &b.to_string())],
                ),
            ));
        }
        out
    }

    /// The first and last bar of the loop range, while the loop is on.
    fn loop_bars(&self) -> Option<(u32, u32)> {
        let song = &self.core.doc().song;
        if !song.loop_enabled || song.loop_range.1 <= song.loop_range.0 {
            return None;
        }
        let table = atomik_core::MeterTable::new(&song.meter).ok()?;
        let map = table.map();
        let first = map.bar_at(song.loop_range.0);
        let last = map.bar_at((song.loop_range.1 - 1).max(song.loop_range.0));
        Some((first, last.max(first)))
    }

    /// What the pane shows now.
    pub(super) fn assistant_model(&self) -> AssistantModel {
        let lines = self
            .agent
            .chat()
            .entries
            .iter()
            .flat_map(|e| match e {
                Entry::User(t) => vec![AssistantLine::User(t.clone())],
                Entry::Assistant(t) => answer_lines(t),
                Entry::Activity(labels) => vec![AssistantLine::Activity(
                    labels
                        .iter()
                        .map(|l| atomik_ui::i18n::t(l).to_owned())
                        .collect(),
                )],
                Entry::Card { proposal, title } => {
                    vec![AssistantLine::Card(self.core.assist_card(proposal, title))]
                }
                Entry::Cost {
                    input,
                    output,
                    cost,
                    local,
                } => vec![AssistantLine::Cost {
                    input: *input,
                    output: *output,
                    cost: *cost,
                    local: *local,
                }],
                Entry::End(k) => vec![AssistantLine::End(notice_of(k))],
            })
            .collect();
        let session = self.assistant.totals().session();
        let month = self.assistant.totals().month();
        let totals = if session.requests + month.requests == 0 {
            String::new()
        } else {
            atomik_ui::i18n::tf(
                "Session {session} \u{b7} Month {month}",
                &[
                    (
                        "session",
                        &atomik_ui::assistant_panel::money(session.cost_usd),
                    ),
                    ("month", &atomik_ui::assistant_panel::money(month.cost_usd)),
                ],
            )
        };
        AssistantModel {
            lines,
            status: if self.assistant.ready() {
                AssistantStatus::Ready
            } else {
                AssistantStatus::NotSetUp
            },
            busy: self.agent.busy(),
            chips: self.assistant_chips().into_iter().map(|(_, l)| l).collect(),
            totals,
            // No provider yet: the composer still answers from the manual.
            manual_search: self.assistant.prefs().enabled && !self.assistant.ready(),
            audio: self.assistant_audio_control(),
        }
    }

    /// Why "Include audio" cannot be switched on with the provider in use: it takes neither audio
    /// nor pictures.
    fn assist_audio_disabled(&self) -> Option<String> {
        let setup = self.assistant.provider_setup().ok()?;
        attach_kind(&setup.capabilities).is_none().then(|| {
            atomik_ui::i18n::t("This provider takes neither audio nor pictures").to_owned()
        })
    }

    /// The "Include audio" control as the pane shows it.
    fn assistant_audio_control(&self) -> AudioControl {
        AudioControl {
            on: self.assist_audio_on,
            disabled: self.assist_audio_disabled(),
            confirm: self.assist_audio.as_ref().map(|p| match &p.state {
                AudioState::Rendering(_) => AudioConfirm {
                    line: atomik_ui::i18n::t("Preparing the audio...").to_owned(),
                    ready: false,
                },
                AudioState::Ready(a) => {
                    let french = atomik_ui::i18n::language().code() == "fr";
                    let args = [
                        ("what", strips_words(&p.plan)),
                        ("bars", p.plan.bars()),
                        ("size", crate::assist::audio::size_in(a.bytes.len(), french)),
                    ];
                    let refs: Vec<(&str, &str)> =
                        args.iter().map(|(k, v)| (*k, v.as_str())).collect();
                    AudioConfirm {
                        line: atomik_ui::i18n::tf(
                            match a.kind {
                                AttachKind::Audio => "Audio: {what}, bars {bars}, {size}",
                                AttachKind::Spectrogram => {
                                    "Spectrogram: {what}, bars {bars}, {size}"
                                }
                            },
                            &refs,
                        ),
                        ready: true,
                    }
                }
            }),
        }
    }

    /// A fingerprint of everything the pane shows: the model is rebuilt only when it changes.
    pub(super) fn assistant_stamp_now(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mut mix = |n: u64| {
            h ^= n;
            h = h.wrapping_mul(0x0100_0000_01b3);
        };
        mix(self.agent.chat().revision());
        mix(self.core.assist_cards_stamp());
        mix(u64::from(self.assistant.ready()));
        mix(u64::from(self.agent.busy()));
        mix(self.assistant.totals().session().requests);
        mix(self.assistant.totals().month().requests);
        mix(u64::from(self.chips_off[0]) + 2 * u64::from(self.chips_off[1]));
        mix(u64::from(self.assist_audio_on));
        mix(match self.assist_audio.as_ref().map(|p| &p.state) {
            None => 0,
            Some(AudioState::Rendering(_)) => 1,
            Some(AudioState::Ready(_)) => 2,
        });
        // The selection and the loop change the chips.
        let sel = crate::assist::tools::AssistHost::selection(&*self.core);
        mix(((sel.clips.len() as u64) << 20)
            | ((sel.tracks.len() as u64) << 10)
            | sel.devices.len() as u64);
        let song = &self.core.doc().song;
        mix(song.loop_range.0 as u64 ^ (song.loop_range.1 as u64).rotate_left(17));
        mix(u64::from(song.loop_enabled));
        h
    }

    /// Per frame: ends the worker when the assistant is off, follows the project and the history
    /// setting, runs the agent loop, answers the pane's buttons and refreshes the pane.
    pub(super) fn drive_assistant(&mut self) {
        self.drive_inline();
        if !self.assistant_available() {
            if self.agent.worker_running() || self.agent.busy() {
                self.agent.shutdown(&mut self.core);
            }
            self.assist_audio = None;
            self.assist_audio_on = false;
            return;
        }
        let keep =
            self.assistant.prefs().history == crate::assistant_prefs::HistoryMode::PerProject;
        self.agent.set_keep_history(keep);
        let project = self.core.file().map(Path::to_path_buf);
        self.agent.set_project(&mut self.core, project);
        self.agent.poll(&mut self.core);
        self.poll_assist_audio();
        for action in self.core.take_assistant_requests() {
            self.assistant_request(action);
        }
        if self.assistant_pane_shown() {
            let stamp = self.assistant_stamp_now();
            if stamp != self.assistant_stamp {
                self.assistant_stamp = stamp;
                let model = self.assistant_model();
                self.core.assistant_view_mut().set_model(model);
                self.repaint = true;
            }
        }
    }

    /// What the pane asked of the shell.
    fn assistant_request(&mut self, action: AssistantAction) {
        match action {
            AssistantAction::Send(text) => self.assistant_send(text),
            AssistantAction::Continue => self.assistant_send("Continue.".to_owned()),
            AssistantAction::AskAgain(id) => {
                let why = match self.core.assist().proposal(&id).map(|e| e.status.clone()) {
                    Some(crate::assist::Status::Stale(why)) => why,
                    _ => "it no longer applies".to_owned(),
                };
                let text = format!(
                    "The proposal {id} no longer applies: {why}. Please draft it again for the song as it is now."
                );
                self.assistant_send(text);
            }
            AssistantAction::OpenManual(section) => self.open_manual(Some(&section)),
            AssistantAction::Stop => self.agent.stop(&mut self.core),
            AssistantAction::Clear => {
                self.drop_assist_audio(false);
                self.agent.clear_history(&mut self.core);
            }
            // The pane only offers it while it shows: toggling hides it (and closes its window
            // when it is detached).
            AssistantAction::Close => {
                if self.assistant_pane_shown() || self.assistant_detached() {
                    self.toggle_assistant();
                }
            }
            AssistantAction::ToggleAudio => self.assistant_toggle_audio(),
            AssistantAction::ConfirmAudio => self.assistant_confirm_audio(),
            AssistantAction::CancelAudio => self.drop_assist_audio(true),
            AssistantAction::OpenSettings => {
                self.open_settings(Some(crate::settings_dialog::Tab::Assistant));
            }
            AssistantAction::RemoveChip(i) => {
                let kinds: Vec<usize> =
                    self.assistant_chips().into_iter().map(|(k, _)| k).collect();
                if let Some(k) = kinds.get(i) {
                    self.chips_off[*k] = true;
                }
            }
            _ => {}
        }
        self.assistant_stamp = 0;
        self.repaint = true;
    }

    /// Sends a message of the user as a request: asks the consent question first when it has not
    /// been answered, then starts the agent loop.
    pub fn assistant_send(&mut self, text: String) {
        if self.assist_audio_on && self.assist_audio.is_none() && self.assistant.ready() {
            // Audio was switched on for this message: render it first and wait for the user's
            // Send; nothing is sent yet.
            self.assistant_begin_audio(text);
            return;
        }
        self.assistant_send_with(text, None);
    }

    /// The presets that make sense for what a right-click landed on (the menu's entries).
    pub fn assistant_inline_presets(&mut self, target: &InlineTarget) -> Vec<InlinePreset> {
        self.core.assist_inline_presets(target)
    }

    /// Asks the assistant about what the user clicked: the target is resolved now, the request
    /// goes the way of a message of the pane (the consent question, the provider, the gate and
    /// the limits), and its cards remember `anchor`. Returns the request id, or `None` when
    /// nothing started (the reason is a notification, or the consent question shows).
    pub fn assistant_inline(
        &mut self,
        target: &InlineTarget,
        ask: InlineAsk,
        anchor: InlineAnchor,
    ) -> Option<String> {
        match self.core.assist_inline(target, ask, anchor) {
            Ok(inline) => {
                let text = inline.text.clone();
                self.assistant_start(text, None, Some(inline))
            }
            Err(e) => {
                self.notify(e);
                None
            }
        }
    }

    /// Switches "Include audio" on or off for the next message. A provider that takes neither
    /// audio nor pictures says why instead.
    fn assistant_toggle_audio(&mut self) {
        if self.assist_audio.is_some() {
            self.drop_assist_audio(true);
            return;
        }
        if let Some(reason) = self.assist_audio_disabled() {
            self.assist_audio_on = false;
            self.notify(reason);
            return;
        }
        self.assist_audio_on = !self.assist_audio_on;
    }

    /// Drops the audio of a waiting message and puts the message back in the composer (when
    /// `restore`). The toggle goes back off.
    fn drop_assist_audio(&mut self, restore: bool) {
        self.assist_audio_on = false;
        if let Some(p) = self.assist_audio.take()
            && restore
        {
            self.core.assistant_view_mut().set_composer_text(&p.text);
        }
    }

    /// Starts rendering the audio of `text`'s request on a worker.
    fn assistant_begin_audio(&mut self, text: String) {
        let setup = match self.assistant.provider_setup() {
            Ok(s) => s,
            Err(e) => {
                self.notify(e);
                return;
            }
        };
        let Some(kind) = attach_kind(&setup.capabilities) else {
            self.drop_assist_audio(false);
            self.core.assistant_view_mut().set_composer_text(&text);
            self.notify(atomik_ui::i18n::t(
                "This provider takes neither audio nor pictures",
            ));
            return;
        };
        let started = self
            .core
            .assist_audio_plan(kind, !self.chips_off[1], !self.chips_off[0])
            .and_then(|plan| {
                let job = self.core.assist_audio_start(plan.clone())?;
                Ok((plan, job))
            });
        match started {
            Ok((plan, job)) => {
                self.assist_audio = Some(PendingAudio {
                    text,
                    plan,
                    state: AudioState::Rendering(job),
                    project: self.core.file().map(Path::to_path_buf),
                });
            }
            Err(e) => {
                self.assist_audio_on = false;
                self.core.assistant_view_mut().set_composer_text(&text);
                self.notify(atomik_ui::i18n::t(&e).to_owned());
            }
        }
        self.assistant_stamp = 0;
    }

    /// Per frame: takes the finished render, or drops one whose project went away.
    fn poll_assist_audio(&mut self) {
        let Some(mut p) = self.assist_audio.take() else {
            return;
        };
        if p.project.as_deref() != self.core.file() {
            self.assist_audio_on = false;
            return;
        }
        let AudioState::Rendering(job) = &p.state else {
            self.assist_audio = Some(p);
            return;
        };
        match job.try_result() {
            None => self.assist_audio = Some(p),
            Some(Ok(Some(attachment))) => {
                p.state = AudioState::Ready(attachment);
                self.assist_audio = Some(p);
                self.assistant_stamp = 0;
            }
            Some(Ok(None)) => self.assist_audio_gone(&p.text, None),
            Some(Err(why)) => self.assist_audio_gone(&p.text, Some(why)),
        }
    }

    /// The audio could not be made (or was stopped): the message goes back to the composer.
    fn assist_audio_gone(&mut self, text: &str, why: Option<String>) {
        self.assist_audio_on = false;
        self.core.assistant_view_mut().set_composer_text(text);
        if let Some(why) = why {
            self.notify(atomik_ui::i18n::tf(
                "Could not render the audio: {why}",
                &[("why", &why)],
            ));
        }
        self.assistant_stamp = 0;
    }

    /// The user's Send with the audio shown: the request goes out with it.
    fn assistant_confirm_audio(&mut self) {
        let Some(p) = self.assist_audio.take() else {
            return;
        };
        let PendingAudio {
            text,
            plan,
            state,
            project,
        } = p;
        match state {
            AudioState::Ready(attachment) => {
                self.assist_audio_on = false;
                if !self.assistant_send_with(text.clone(), Some(attachment)) {
                    self.core.assistant_view_mut().set_composer_text(&text);
                }
            }
            state => {
                self.assist_audio = Some(PendingAudio {
                    text,
                    plan,
                    state,
                    project,
                });
            }
        }
    }

    /// Waits for the audio render to finish (tests: the wait is on the worker, not on a clock).
    pub fn assistant_audio_wait(&mut self) {
        if let Some(p) = self.assist_audio.as_mut()
            && let AudioState::Rendering(job) = &p.state
        {
            let result = job.wait();
            match result {
                Ok(Some(attachment)) => p.state = AudioState::Ready(attachment),
                Ok(None) => {
                    let text = p.text.clone();
                    self.assist_audio = None;
                    self.assist_audio_gone(&text, None);
                }
                Err(why) => {
                    let text = p.text.clone();
                    self.assist_audio = None;
                    self.assist_audio_gone(&text, Some(why));
                }
            }
        }
        self.assistant_stamp = 0;
    }

    /// Whether "Include audio" is on for the next message (tests).
    pub fn assistant_audio_on(&self) -> bool {
        self.assist_audio_on
    }

    /// Whether a message waits for its audio to be confirmed (tests).
    pub fn assistant_audio_waiting(&self) -> bool {
        self.assist_audio.is_some()
    }

    /// Sends a message of the user as a request, with the audio of this one request when given.
    /// Returns whether the request started.
    fn assistant_send_with(&mut self, text: String, attachment: Option<Attachment>) -> bool {
        self.assistant_start(text, attachment, None).is_some()
    }

    /// The one path of every request, from the pane or from a click on the song: the consent
    /// question, the provider, the gate and the limits are the same. Returns the request id.
    fn assistant_start(
        &mut self,
        text: String,
        attachment: Option<Attachment>,
        inline: Option<InlineRequest>,
    ) -> Option<String> {
        if !self.assistant_may_send() {
            if self.assistant.prefs().enabled {
                // No provider, or not agreed to yet: the manual still answers.
                self.assistant_manual_answer(&text);
            }
            return None;
        }
        let setup = match self.assistant.provider_setup() {
            Ok(s) => s,
            Err(e) => {
                self.notify(e);
                return None;
            }
        };
        crate::assist::tools::AssistHost::sync_aliases(&mut *self.core);
        // What "this" can mean: the pane the user came from and, in Help Mode, the control the
        // pointer last explained.
        self.core
            .set_assist_focus(Some(pane_label(self.assistant_prev_focus)));
        let help_control = self.help_mode.control().map(str::to_owned);
        self.core.set_assist_help_control(help_control.as_deref());
        let request = StartRequest {
            language: atomik_ui::i18n::language().code().to_owned(),
            text,
            maker: setup.maker,
            model: setup.model,
            effort: setup.effort,
            prices: setup.prices,
            include_selection: inline.is_none() && !self.chips_off[0],
            time_range: if inline.is_some() || self.chips_off[1] {
                None
            } else {
                self.loop_bars()
            },
            created: crate::logging::utc_stamp(crate::logging::unix_seconds()),
            attachment,
            inline,
            local: setup.local,
        };
        let started = match self.agent.start(&mut self.core, request) {
            Ok(id) => {
                self.chips_off = [false; 2];
                // Audio is for one request only: the toggle is off again.
                self.assist_audio_on = false;
                Some(id)
            }
            Err(e) => {
                self.notify(e);
                None
            }
        };
        self.assistant_stamp = 0;
        started
    }

    /// The answer without a provider: the sections of the manual that match what the user
    /// typed, each cited as a link. Nothing is sent anywhere.
    pub(super) fn assistant_manual_answer(&mut self, question: &str) {
        let lang = atomik_ui::i18n::language();
        let manual = crate::assist::teach::manual_for(lang);
        let found = crate::assist::teach::search(&manual, question, 5);
        let mut answer = if found.is_empty() {
            atomik_ui::i18n::t(
                "No provider is set up and agreed to yet, and the manual has no section about this. Try other words.",
            )
            .to_owned()
        } else {
            atomik_ui::i18n::t(
                "No provider is set up and agreed to yet, so here are the sections of the manual that match:",
            )
            .to_owned()
        };
        for (i, f) in found.iter().enumerate() {
            let target = if f.anchor.is_empty() {
                &f.title
            } else {
                &f.anchor
            };
            answer.push_str(&format!("\n{}. [Manual: {target}] {}", i + 1, f.snippet));
        }
        self.agent.push_local(question.trim().to_owned(), answer);
        self.assistant_stamp = 0;
        self.repaint = true;
    }

    /// Switches the assistant on with a stand-in provider (a scripted model) and shows the pane:
    /// for the tests and `session_assist` of the QA server. Nothing is sent anywhere.
    pub fn assistant_qa_start(&mut self, maker: crate::assist::agent::ProviderMaker) {
        self.assistant.set_stand_in(Some(maker));
        self.assistant.force_enabled(true);
        self.ui.assistant_visible = true;
        self.layout_view();
        self.ui_changed();
        self.assistant_stamp = 0;
        self.repaint = true;
    }

    /// Runs the assistant's requests on the interface thread, a turn per step, instead of on the
    /// `atomik-assist` thread: for scripted tests and the QA server, where a scripted model needs
    /// no waiting. The program itself never calls it.
    pub fn assistant_qa_inline(&mut self) {
        self.agent.use_inline_runner(&mut self.core);
    }

    /// The agent loop (the conversation, the worker): for tests and the QA session.
    pub fn assistant_agent(&self) -> &crate::assist::agent::AssistAgent {
        &self.agent
    }

    /// Runs the agent loop and the pane once, as the frame does.
    pub fn assistant_step(&mut self) {
        self.drive_assistant();
    }
}
