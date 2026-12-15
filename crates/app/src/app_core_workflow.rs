//! The daily keys in the app core.
//!
//! The shell resolves a key to registry commands and offers each to the focused view
//! ([`AppCore::pane_command`]); what is not a view's own (the transport steps, the create
//! commands) runs here. Nothing in this file touches the engine thread or the model: tools,
//! zoom, follow and snap are view state, edits go through the commands the views emit.

use super::*;
use atomik_ui::browser::CreateKind;
use atomik_ui::keymap::{CommandOutcome, Roles};

/// Merge ids of the tempo taps start here (the views use multiples of 2^40 up to 13).
const TAP_MERGE_BASE: u64 = 14 << 40;

/// The command ids `AppCore::pane_command` handles itself before it offers a command to a view
/// (Delete while recording throws the take away); spelled out one by one.
pub const PANE_COMMAND_IDS: &[&str] = &["edit.delete"];

impl<S: EngineSink> AppCore<S> {
    /// Switches every view the core owns to `theme`; what was recorded with the old colours is
    /// dropped and everything repaints.
    pub fn set_theme(&mut self, theme: Theme) {
        self.view.set_theme(theme.clone());
        self.arrangement.set_theme(theme.clone());
        self.piano_roll.set_theme(theme.clone());
        self.tab_editor.set_theme(theme.clone());
        self.fretboard.set_theme(theme.clone());
        self.chord_sheet.set_theme(theme.clone());
        self.chord_trainer.set_theme(theme.clone());
        self.sample_editor.set_theme(theme.clone());
        self.step_editor.set_theme(theme.clone());
        self.slice_editor.set_theme(theme.clone());
        self.audio_editor.set_theme(theme.clone());
        self.seq_editor.set_theme(theme.clone());
        self.container_editor.set_theme(theme.clone());
        self.transport_bar.set_theme(theme.clone());
        self.console.set_theme(theme.clone());
        self.plugin_params.set_theme(theme.clone());
        self.plugin_preset_popup.set_theme(theme.clone());
        self.file_browser.set_theme(theme.clone());
        self.spectrum_eq.set_theme(theme.clone());
        self.video_win.set_theme(theme.clone());
        self.rec_meter.set_theme(theme.clone());
        self.track_panel.set_theme(theme.clone());
        self.history.set_theme(theme.clone());
        self.assistant_view.set_theme(theme.clone());
        self.launcher_view.set_theme(theme.clone());
        self.piano_keys.set_theme(theme);
    }

    /// Sets how far a knob or fader has to be dragged to sweep its range (the rack, the mixer
    /// and the container editor).
    pub fn set_knob_range(&mut self, range: atomik_ui::widget::KnobRange) {
        self.view.set_knob_range(range);
        self.console.set_knob_range(range);
        self.container_editor.set_knob_range(range);
    }

    /// Offers a registry command to the view of `pane`. `None`: the view did not take it
    /// (the next binding runs). A taken command's actions are applied (commands, selection,
    /// transport) and returned for the shell (opening panes); a refused command
    /// ([`CommandOutcome::NotApplicable`]) is reported and counts as taken.
    pub fn pane_command(
        &mut self,
        pane: Pane,
        id: &str,
        arg: Option<&str>,
    ) -> Option<Vec<UiAction>> {
        // The chord sheet's own commands reach it whichever pane has the focus (the command
        // palette and the menus do not move the focus).
        let pane = if id.starts_with("editor.trainer_") && self.trainer_open {
            Pane::ChordTrainer
        } else if id.starts_with("editor.sheet_") && self.sheet_open {
            Pane::ChordSheet
        } else {
            pane
        };
        // Delete while recording throws away the take so far instead of deleting a selection.
        if id == "edit.delete" && self.discard_take_notes() {
            return Some(Vec::new());
        }
        // The device browser's search field takes copy, cut and paste for its text.
        let field_has_keys = pane == Pane::Rack && self.view.search_has_focus();
        if !field_has_keys && let Some(actions) = self.clipboard_command(pane, id) {
            return Some(actions);
        }
        let doc = self.document.doc();
        let outcome = match pane {
            Pane::Rack => self.view.command(id, arg, doc, &self.registry),
            Pane::Arrangement => self.arrangement.command(id, arg, doc, &self.registry),
            Pane::PianoRoll => self.piano_roll.command(id, arg, doc, &self.registry),
            Pane::TabEditor => self.tab_editor.command(id, arg, doc, &self.registry),
            Pane::ChordSheet => self.chord_sheet.command(id, arg, doc, &self.registry),
            Pane::ChordTrainer => self.chord_trainer.command(id, arg, doc, &self.registry),
            Pane::StepEditor => self.step_editor.command(id, arg, doc, &self.registry),
            Pane::SampleEditor => self.sample_editor.command(id, arg, doc, &self.registry),
            Pane::SliceEditor => self.slice_editor.command(id, arg, doc, &self.registry),
            Pane::AudioEditor => self.audio_editor.command(id, arg, doc, &self.registry),
            Pane::Console => self.console.command(id, arg, doc, &self.registry),
            Pane::Launcher => self.launcher_view.command(id, arg),
            _ => CommandOutcome::Declined,
        };
        match outcome {
            CommandOutcome::Declined => None,
            CommandOutcome::NotApplicable(message) => {
                self.report(message);
                Some(Vec::new())
            }
            CommandOutcome::Handled(actions) => {
                if pane == Pane::TabEditor {
                    self.sync_fretboard();
                }
                for action in &actions {
                    self.handle_action(action.clone());
                }
                self.after_view_change();
                Some(actions)
            }
        }
    }

    /// Moves the playhead to the next bar line (`bars > 0`) or the previous one (`bars < 0`),
    /// `|bars|` times, never before the start. From the middle of a bar, one step back goes to
    /// the start of that bar.
    pub fn locate_bars(&mut self, bars: i64) {
        let table = self.doc().song.meter_table();
        let meter = table.map();
        let mut tick = self.position;
        for _ in 0..bars.unsigned_abs() {
            tick = if bars > 0 {
                meter.next_bar_line(tick)
            } else {
                meter.prev_bar_line(tick)
            };
        }
        self.transport_action(TransportAction::Locate(tick.max(0)));
    }

    /// Jumps to the left or the right locator (the song loop's ends).
    pub fn go_locator(&mut self, right: bool) {
        let (start, end) = self.doc().song.loop_range;
        self.transport_action(TransportAction::Locate(if right { end } else { start }));
    }

    /// Moves the loop by `bars` bar lines (its length stays), or changes its length by `bars`
    /// bars (the right end moves, the loop keeps at least one bar), as one undo step. The loop
    /// does not go before the first bar; a change that would is not made. The enabled flag
    /// stays.
    pub fn move_loop(&mut self, bars: i64, resize: bool) {
        let table = self.doc().song.meter_table();
        let meter = table.map();
        let (start, end) = self.doc().song.loop_range;
        let enabled = self.doc().song.loop_enabled;
        let shift = |tick: i64| -> Option<i64> {
            let bar = i64::from(meter.bar_at(tick)) + bars;
            let bar = u32::try_from(bar).ok().filter(|b| *b >= 1)?;
            Some(meter.bar_start(bar))
        };
        let range = if resize {
            let end = shift(end).filter(|e| *e >= meter.next_bar_line(start));
            end.map(|e| (start, e))
        } else {
            shift(start).map(|s| (s, end + (s - start)))
        };
        let Some(range) = range.filter(|r| *r != (start, end)) else {
            return;
        };
        // A rejection is already reported.
        let _ = self.apply_command(Command::Song(SongCommand::SetLoop { range, enabled }));
    }

    /// Releases every sounding note: all-notes-off to the Piano Keys' held targets and to every
    /// device that takes notes (a stuck note from a MIDI keyboard, an audition or a plugin).
    pub fn all_notes_off(&mut self) {
        let current = self.notes_target();
        let mut sends = Vec::new();
        self.keys_router
            .route(NoteKind::AllOff, current, |target, kind| {
                sends.push((target, kind));
            });
        for (target, kind) in sends {
            let result = self.sink.play_note(target, kind);
            self.engine_result(result);
        }
        let mut targets: Vec<Target> = Vec::new();
        for d in &self.doc().devices {
            if let Some(t) = self.target_of(&d.key)
                && !targets.contains(&t)
            {
                targets.push(t);
            }
        }
        for target in targets {
            let result = self.sink.live_note(target, NoteKind::AllOff);
            self.engine_result(result);
        }
    }

    /// Stop with a second press: stops while playing or recording, returns to the start when
    /// already stopped (Numpad 0, Shift+Return).
    pub fn stop_or_rewind(&mut self) {
        if self.playing || self.take.is_some() {
            self.transport_action(TransportAction::Stop);
        } else {
            self.transport_action(TransportAction::ReturnToZero);
        }
    }

    /// The index of the tempo event in effect at the playhead (what the tempo readout edits).
    pub(super) fn tempo_event_at_playhead(&self) -> usize {
        let at = self.position.max(0);
        self.doc()
            .song
            .tempo
            .partition_point(|e| e.tick <= at)
            .saturating_sub(1)
    }

    /// The tempo map with the event in effect at the playhead set to `bpm` (clamped); `None`
    /// when nothing changes.
    fn tempo_map_at_playhead(&self, bpm: f64) -> Option<Vec<atomik_model::TempoEvent>> {
        let mut map = self.doc().song.tempo.clone();
        let event = map.get_mut(self.tempo_event_at_playhead())?;
        let bpm = bpm.clamp(atomik_model::TEMPO_MIN, atomik_model::TEMPO_MAX);
        if !bpm.is_finite() || (bpm - event.bpm).abs() < 1e-9 {
            return None;
        }
        event.bpm = bpm;
        Some(map)
    }

    /// Changes the tempo in effect at the playhead by `delta` beats per minute, undoable like
    /// the tempo field (which edits the same event).
    pub fn nudge_tempo(&mut self, delta: f64) {
        let Some(event) = self.doc().song.tempo.get(self.tempo_event_at_playhead()) else {
            return;
        };
        let bpm = event.bpm + delta;
        if let Some(map) = self.tempo_map_at_playhead(bpm) {
            let _ = self.apply_command(Command::Song(SongCommand::SetTempoMap(map)));
        }
    }

    /// A tap of the tap-tempo button: with two taps or more the tempo in effect at the
    /// playhead becomes their average. The taps of one sequence are one undo step.
    pub fn tap_tempo(&mut self) {
        let bpm = self.tap.tap(self.now_seconds);
        if self.tap.len() == 1 {
            self.tap_merge += 1;
        }
        let Some(map) = bpm.and_then(|b| self.tempo_map_at_playhead(b)) else {
            return;
        };
        let merge = TAP_MERGE_BASE + self.tap_merge;
        let _ = self.apply_command(Command::Song(SongCommand::DragTempoMap { map, merge }));
    }

    /// Per-frame work of the transport bar at `now_seconds` (any monotonic clock): the held
    /// Rewind and Forward repeat, and the taps of tap tempo are timed by it.
    pub fn transport_frame(&mut self, now_seconds: f64) {
        self.now_seconds = now_seconds;
        self.feed_clip_preview(now_seconds);
        self.poll_patch_preview();
        self.poll_kick_bass();
        self.snapshot_morph_tick(now_seconds);
        self.macro_glide_tick(now_seconds);
        self.practice_tick();
        self.chord_trainer_frame(now_seconds);
        for action in self.transport_bar.tick(now_seconds) {
            self.handle_action(action);
        }
    }

    /// Stop returns to where playback started (Workflow preference); the second Stop goes to
    /// the start.
    pub fn set_return_to_start_on_stop(&mut self, on: bool) {
        self.return_to_start_on_stop = on;
    }

    /// Where playback last started from.
    pub fn last_start(&self) -> Option<i64> {
        self.last_start
    }

    /// What the running take has captured, per armed track (`None` when not recording): shown
    /// as a growing red clip. Nothing here is saved or undoable.
    pub fn take_preview(&self) -> Option<Vec<atomik_ui::arrangement::TakeGhost>> {
        let take = self.take.as_ref()?;
        let start = take.origin()?.0;
        let now = self.position;
        let mut ghosts: Vec<_> = take
            .track_previews(now)
            .into_iter()
            .map(|(device, lane, notes)| atomik_ui::arrangement::TakeGhost {
                device,
                lane,
                start,
                notes: notes.iter().map(|n| (n.tick, n.length, n.key)).collect(),
            })
            .collect();
        // An audio take shows its span only, on the track's own row.
        ghosts.extend(self.armed_audio_tracks().into_iter().map(|device| {
            atomik_ui::arrangement::TakeGhost {
                device,
                lane: 0,
                start,
                notes: Vec::new(),
            }
        }));
        Some(ghosts)
    }

    /// Drops the notes the running take captured so far; the transport and the take go on.
    /// False when nothing is recording.
    pub fn discard_take_notes(&mut self) -> bool {
        if self.take.is_none() {
            return false;
        }
        let state = self.sink.transport_state();
        self.feed_take(&state);
        if let Some(take) = &mut self.take {
            take.discard_notes();
        }
        self.show_transport();
        true
    }

    /// Gives the time views the modifier role table of the keymap (the alternate tool, snap
    /// off while dragging).
    pub fn set_roles(&mut self, roles: &Roles) {
        self.arrangement.set_roles(roles.clone());
        self.piano_roll.set_roles(roles.clone());
        self.audio_editor.set_roles(roles.clone());
        self.view.set_roles(roles.clone());
        self.console.set_roles(roles.clone());
        self.spectrum_eq.set_roles(roles.clone());
    }

    /// Sets the start state of follow in the arrangement and the piano roll (the Workflow
    /// preference "Follow song while playing").
    pub fn set_follow(&mut self, follow: bool) {
        self.arrangement.set_follow(follow);
        self.piano_roll.set_follow(follow);
        self.tab_editor.set_follow(follow);
    }

    /// Adds an audio track (Create Audio Track): one undo step.
    pub fn add_audio_track(&mut self) {
        let _ = self.apply_command(Command::Song(SongCommand::AddAudioTrack { name: None }));
    }

    /// Opens the device browser in create mode (Create Instrument, Create Effect).
    pub fn open_create_browser(&mut self, kind: CreateKind) {
        self.view.open_browser_create(kind, &self.registry);
    }

    /// [`Self::open_create_browser`] from the rack's right-click menu: the device chosen goes to
    /// the slot that was clicked on the empty rack, if any, or a new column when the click was
    /// past the last one (a note player still joins the stack of the selection).
    pub fn open_create_browser_from_menu(&mut self, kind: CreateKind) {
        let slot = self
            .view
            .take_create_slot()
            .filter(|_| kind != CreateKind::Player);
        self.view.open_browser_create_at(kind, &self.registry, slot);
    }

    /// Closes the editor that shows in place of the arrangement (piano roll, sample, step,
    /// slice, sequencer, container or plugin parameter pane); false when none is open.
    pub fn close_open_editor(&mut self) -> bool {
        if self.chord_trainer_open() {
            self.close_chord_trainer();
        } else if self.chord_sheet_open() {
            self.close_chord_sheet();
        } else if self.tab_editor_open() {
            self.close_tab_editor();
        } else if self.piano_roll_open() {
            self.close_piano_roll();
        } else if self.sample_editor_device().is_some() {
            self.close_sample_editor();
        } else if self.step_editor_device().is_some() {
            self.close_step_editor();
        } else if self.slice_editor_device().is_some() {
            self.close_slice_editor();
        } else if self.audio_editor_clip().is_some() {
            self.close_audio_editor();
        } else if self.seq_editor_device().is_some() {
            self.close_seq_editor();
        } else if self.container_editor_device().is_some() {
            self.close_container_editor();
        } else if self.plugin_params_device().is_some() {
            self.close_plugin_params();
        } else {
            return false;
        }
        true
    }
}

// ------------------------------------------------------------------ stretching a clip edge

impl<S: EngineSink> AppCore<S> {
    /// One step of an edge dragged with the stretch role: the document is put back to what it
    /// was before the drag and the clips are stretched by `percent` from there, so the preview
    /// is exact however the pointer wandered. Nothing is recorded in the undo history until
    /// [`AppCore::end_stretch`] accepts the drag (one step), and the engine follows each step.
    pub(super) fn stretch_step(&mut self, ids: Vec<ClipId>, percent: f64, from_start: bool) {
        self.trial_step(WorkflowCommand::StretchClips {
            ids,
            percent,
            from_start,
        });
    }

    /// One step of an edge of a clip dragged with the scale-selection role: the document
    /// is put back to what it was before the drag and `ids` scale about their earliest start (or,
    /// with `from_end`, their latest end) to `percent` of their tempo from there (the same
    /// preview rules as
    /// [`AppCore::stretch_step`]; [`AppCore::end_stretch`] ends the drag).
    pub(super) fn scale_step(&mut self, ids: Vec<ClipId>, percent: f64, from_end: bool) {
        self.trial_step(WorkflowCommand::ScaleTempo {
            ids,
            percent,
            from_end,
        });
    }

    /// One step of a crossfade zone dragged: the document is put back to what it was before
    /// the drag and the crossfade of `later` moves by `delta` ticks from there (the same
    /// preview rules as [`AppCore::stretch_step`]; [`AppCore::end_stretch`] ends the drag).
    pub(super) fn crossfade_step(&mut self, later: ClipId, delta: i64) {
        self.trial_step(WorkflowCommand::MoveCrossfade { later, delta });
    }

    /// One step of a crossfade length handle dragged: the crossfade of `later` is `delta` ticks
    /// longer than it was before the drag (the same preview rules as
    /// [`AppCore::crossfade_step`]).
    pub(super) fn crossfade_length_step(&mut self, later: ClipId, delta: i64) {
        self.trial_step(WorkflowCommand::ResizeCrossfade { later, delta });
    }

    /// Puts the document back to before the open preview, then applies `command` as a new one
    /// that adds no undo step until it is accepted.
    fn trial_step(&mut self, command: WorkflowCommand) {
        self.end_assist_preview();
        self.rewind_stretch();
        self.trial_next = true;
        let _ = self.apply_command(Command::Workflow(command));
        self.trial_next = false;
        self.stretch_open = self.document.in_trial();
    }

    /// What the Scale Tempo panel says under its title (the selected clips), and whether there
    /// is anything to apply it to.
    pub fn scale_target(&self) -> (String, bool) {
        match self.arrangement.selected_clips().len() {
            0 => (String::new(), false),
            1 => ("1 clip".to_owned(), true),
            n => (format!("{n} clips"), true),
        }
    }

    /// The Scale Tempo panel's preview: the selected clips shown at `percent` of their tempo
    /// (`None`: as they were). Nothing is recorded in the undo history until
    /// [`AppCore::scale_apply`] accepts it.
    pub fn scale_preview(&mut self, percent: Option<f64>) {
        match percent {
            Some(percent) => {
                let ids = self.arrangement.selected_clips();
                if !ids.is_empty() {
                    self.trial_step(WorkflowCommand::ScaleTempo {
                        ids,
                        percent,
                        from_end: false,
                    });
                }
            }
            None => self.end_stretch(false),
        }
    }

    /// Makes `percent` the tempo of the selected clips as one undo step (a rejection says why
    /// in a message and leaves the clips as they were).
    pub fn scale_apply(&mut self, percent: f64) {
        self.scale_preview(Some(percent));
        self.commit_stretch();
    }

    /// Sets what Reverse Clips does with notes when no mode is named (the Interface
    /// preference): `true` mirrors each note as a bar, `false` mirrors only the starts.
    pub fn set_reverse_mode(&mut self, graphical: bool) {
        self.arrangement.set_reverse_graphical(graphical);
    }

    /// The stretch drag ended: `commit` keeps what the last step made as one undo step, else the
    /// document goes back to before the drag (Esc, or the pointer back at the start).
    pub(super) fn end_stretch(&mut self, commit: bool) {
        if commit {
            self.commit_stretch();
        } else {
            self.rewind_stretch();
        }
    }

    /// Accepts an open stretch as one undo step (every other command does this first).
    pub(super) fn commit_stretch(&mut self) {
        if std::mem::take(&mut self.stretch_open) {
            self.document.commit_trial();
            self.release_dropped_assets();
        }
    }

    /// Puts the document back to before the open stretch, if there is one.
    fn rewind_stretch(&mut self) {
        if !std::mem::take(&mut self.stretch_open) {
            return;
        }
        match catch_unwind(AssertUnwindSafe(|| self.document.cancel_trial())) {
            Ok(Ok(ops)) => self.sync_ops(&ops),
            Ok(Err(e)) => {
                log::error!("cancelling a stretch failed: {e}");
                self.reject(format!("Cannot put the clips back: {e}"));
            }
            Err(_) => {
                self.after_internal_error("a stretch");
            }
        }
    }
}
