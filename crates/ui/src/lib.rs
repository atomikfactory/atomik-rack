//! Atomik Rack UI toolkit.
//!
//! A platform-independent rack UI: a retained view tree, widgets, generated panels, cables
//! and a procedural vector theme, drawn through the [`Canvas`] trait. There is no window-system
//! dependency and no time source: the app feeds [`UiEvent`]s and applies the returned
//! [`UiAction`]s.
//!
//! # Hosting contract (for the app shell)
//!
//! ```text
//! let mut view = RackView::new(Theme::dark());
//! view.set_layout_provider(atomik_devices::panel_layout);       // optional hand-made panels
//! view.handle(&UiEvent::ScaleChanged(window.scale_factor()), doc, &registry);
//! view.handle(&UiEvent::Resize(logical_size), doc, &registry);
//! view.sync(document.doc(), &registry);
//!
//! // For each window event:
//! for action in view.handle(&translated_event, document.doc(), &registry) {
//!     match action {
//!         UiAction::Command(c) => match document.apply(c, &registry) {
//!             Ok(ops) => engine_sync(ops),
//!             Err(e) => view.notify_rejected(e.to_string()),
//!         },
//!         UiAction::EndMerge => document.end_merge(),
//!         UiAction::Undo => { document.undo(); }
//!         UiAction::Redo => { document.redo(); }
//!         UiAction::Select(_) | UiAction::OpenBrowser => {}  // menus, status bar…
//!         _ => {}  // `UiAction` is non-exhaustive; see the sequencer views below
//!     }
//! }
//! view.sync(document.doc(), &registry);
//! if view.needs_repaint() { window.request_redraw(); }
//!
//! // On redraw:
//! scene.reset();
//! let mut canvas = SceneCanvas::new(&mut scene, &mut text_engine).with_cache(&mut scene_cache);
//! view.paint(&mut canvas, document.doc(), &registry);
//! scene_cache.trim();
//! renderer.render_to_texture(.., &scene, .., RenderParams { width, height, .. });
//! ```
//!
//! - **Units.** Events are in *logical* pixels (physical / scale factor). [`RackView::paint`]
//!   emits *physical* pixels: it applies the scale factor itself, so the app renders the scene
//!   with an identity transform at [`RackView::physical_size`]. Forward winit
//!   `ScaleFactorChanged` as [`UiEvent::ScaleChanged`] and `Resized` (converted to logical)
//!   as [`UiEvent::Resize`].
//! - **Event translation (winit):** `CursorMoved` → `PointerMove` (logical position, current
//!   modifiers); `MouseInput` → `PointerDown`/`PointerUp` with a click count the app computes
//!   (same button within ~400 ms and 4 px → 2); `MouseWheel` → `Wheel` in notches
//!   (`LineDelta` as is, `PixelDelta` / 40, positive y = away from the user); `CursorLeft` →
//!   `PointerLeave`; `KeyboardInput` → `Key` (`Key::Character(s)` → [`Key::Char`], named keys
//!   to the matching [`Key`] variant, the numpad by its physical code to [`Key::Numpad`],
//!   everything else [`Key::Other`]; releases are delivered for every key); `ModifiersChanged`
//!   updates the modifiers the app attaches to events and is also sent as
//!   [`UiEvent::ModifiersChanged`]. Views keep the lenient [`Modifiers::command`] (Ctrl or Cmd)
//!   for pointer gestures; keyboard chords are matched strictly by the [`keymap`] router
//!   (command registry, keymap profiles, contexts), which the app runs before it
//!   forwards a key to a view.
//! - **Shortcuts handled by the view:** Esc cancels a drag (a knob drag restores its start value),
//!   arrows/PageUp/PageDown step the focused control, Space/Enter press a focused button or
//!   selector, Home/End scroll, Backspace with nothing selected leaves a container. Undo, redo and
//!   Delete are commands of the [`keymap`] registry (`edit.undo`, `edit.redo`, `edit.delete`), and
//!   Tab is bound to `view.toggle_flip`: the router runs before the view sees a key, so the view's
//!   own Tab/Shift+Tab focus movement between controls is reached only by a host that does not
//!   route keys.
//! - **Rack interactions:** drag a knob or fader vertically ([`widget`] documents the
//!   numbers); double-click resets; wheel steps; Ctrl/Cmd+wheel zooms (0.5×–2×) around the
//!   pointer; wheel elsewhere scrolls (Shift = horizontal); middle-drag pans; click a name plate
//!   to select, drag it to reorder; the chevron folds a device to a 0.5 U strip; the BYPASS
//!   button of a built-in effect's name strip toggles its `bypass` param and veils the panel
//!   body while on ([`autolayout::has_strip_bypass`]; plugins have their own BYPASS in the
//!   panel); on the back,
//!   drag between jacks to patch (dragging a connected input picks its cable up, and it is
//!   cut only when released, so Esc leaves it; dropping on an occupied input replaces its
//!   cable; an `_l` jack dropped on an `_l` jack cables the `_r` pair too, Alt makes it one
//!   cable; right-click a jack for the menu of [`JackMenu`]); double-click empty rack space opens
//!   the browser, where typing filters and double-click/Enter adds a device below the
//!   selection.
//! - **The document is the single source of truth.** The view never mutates it; after
//!   applying commands call [`RackView::sync`] (also called by `handle` and `paint`).
//! - **Interface strip.** The top strip (key [`atomik_model::INTERFACE_KEY`]) shows
//!   `out_1..out_N` (from `RackDoc::output_channels`) on its back, matching the engine's
//!   interface sockets.
//! - **Caching.** Each device panel is recorded into a [`DisplayList`] stamped with
//!   `(id, revision)`; the revision changes only when that device's data changes. The vello
//!   backend keeps one encoded [`vello::Scene`] per list in a [`SceneCache`] and appends it.
//!   Cables, highlights, tooltips and the browser are a per-frame overlay.
//!
//! # Sequencer views
//!
//! [`ArrangementView`], [`PianoRollView`] and [`TransportBar`] share the same contract:
//! `new(theme)`, `set_bounds(rect)` (a sub-rectangle of the window, logical pixels; events use
//! the same window-logical coordinates), `sync`, `handle` → [`UiAction`]s, `paint` (scaled by
//! the scale factor like [`RackView::paint`], drawing only inside the bounds), `needs_repaint`,
//! `set_scale` / [`UiEvent::ScaleChanged`]. `Resize` is ignored by them: the app lays out
//! the window (rack on top, then the transport bar, then the arrangement or the piano roll)
//! and calls `set_bounds`.
//!
//! - **Routing.** Send a pointer event to the view whose bounds contain it, except while a
//!   view `is_dragging()`: keep sending it every pointer event until the button is released.
//!   Send key events to the focused view (the last one clicked; call `set_focused`). While
//!   [`TransportBar::is_editing_tempo`], [`TransportBar::is_editing_meter`] or
//!   [`TransportBar::is_editing_inspector`] is true, send keys to the transport bar. Feed the bar
//!   the selection with [`TransportBar::set_inspector`] (from
//!   [`ArrangementView::audio_inspector`]) whenever the views sync.
//! - **Actions.** `Command` / `EndMerge` / `Undo` / `Redo` as for the rack.
//!   [`UiAction::OpenPianoRoll`]: call [`PianoRollView::open`] and show it in place of the
//!   arrangement; [`UiAction::ClosePianoRoll`]: show the arrangement again.
//!   [`UiAction::Transport`]: map [`TransportAction`] to the engine transport
//!   (`ToggleLoop` = apply `SongCommand::SetLoop` with the current range and the flag
//!   inverted). [`UiAction::Audition`]: send note on/off to the device live.
//! - **Time.** The app passes the transport position in (`set_playhead`,
//!   [`TransportBar::set_state`]) every frame while playing; nothing here reads a clock.
//! - **Merge ids.** Arrangement drags use ids from 2⁴⁰, piano-roll drags from 2·2⁴⁰, so they
//!   never collide with the rack view's knob drags.
//!
//! # Console view
//!
//! [`ConsoleView`] follows the same contract as the sequencer views (`set_bounds`, `sync`,
//! `handle`, `paint`, `is_dragging`, `set_focused`). It shares the lower pane with the
//! arrangement: show one or the other, swap on [`UiAction::ToggleConsole`] (F5, see
//! [`console_shortcut`]) and maximise / restore on [`UiAction::MaximiseConsole`] (Shift+F5).
//! Tell the view the pane state with [`ConsoleView::set_maximised`] (lights the MAX button).
//! Each frame the app passes `set_meters` (engine readings, linear amplitude) then
//! `set_frame_time` (monotonic seconds); after a routing change, `set_latency_readouts` and
//! `set_pdc_warning`. Console edits arrive as `Command::Console(..)`. The rack always shows the
//! console devices (a channel or bus as a compact mix channel panel, see [`mix_panel`]), draws
//! the channel to master links only while [`RackView::set_show_console_links`] is on (a channel
//! then reads "Output: Master", see [`RackView::output_display`]) and locks the Master Section
//! while it is the first device ([`RackView::is_locked`]).
//!
//! # Sample editor
//!
//! [`SampleEditorView`] follows the same contract (`set_bounds`, `sync`, `handle`, `paint`,
//! `is_dragging`, `set_focused`) and shares the lower pane with the arrangement.
//! [`UiAction::OpenSampleEditor`] (the Edit button or a double-click on a sampler panel):
//! call [`SampleEditorView::open`] and show it; [`UiAction::CloseSampleEditor`] (or
//! [`SampleEditorView::is_present`] turning false): show the arrangement again. Feed it the
//! asset peaks ([`SampleEditorView::set_peaks`]) and the assets whose audio is missing
//! ([`SampleEditorView::set_missing_assets`]). Edits arrive as `Command::SetZones` (drags
//! with merge ids from 4·2⁴⁰), previews as [`UiAction::AuditionVelocity`], drops as
//! [`UiAction::ImportSamples`] (also emitted by [`RackView`] for a drop on a sampler panel;
//! route `FileHover` and `FileDrop` to the view under the pointer and `FileHoverCancel` to
//! both; the editor uses window-logical coordinates, the rack its own, as for the other views).
//!
//! # Step editor and drum panel
//!
//! [`StepEditorView`] follows the same contract (`set_bounds`, `sync`, `handle`, `paint`,
//! `is_dragging`, `set_focused`) and shares the lower pane with the arrangement.
//! [`UiAction::OpenStepEditor`] (the drum panel's Edit button or a double-click on its pad
//! grid background; its `clip` is `None` from the rack, so resolve it with
//! [`StepEditorView::resolve_clip`]): call [`StepEditorView::open`] and show it;
//! [`UiAction::CloseStepEditor`] (or [`StepEditorView::is_present`] turning false): show the
//! arrangement again. [`UiAction::CreateStepClip`] asks the app to create the one-bar clip with a
//! `16 x 1/16` grid in one undo step and open it. Edits arrive as `Command::Song`
//! (`SetClipContent`, `SetClipGrid`) and `Command::Batch` (grid and length), drags with merge ids
//! from 5·2⁴⁰, previews as [`UiAction::AuditionVelocity`], drops as [`UiAction::ImportSamples`]
//! (`at_key: Some(pad key)` over a row header or a pad of the rack panel, `None` elsewhere; the
//! app interprets `at_key` per device type). The drum panel is part of [`RackView`]; the selected
//! pad is view state ([`RackView::selected_pad`]).
//!
//! # Slice editor and slicer panel
//!
//! [`SliceEditorView`] follows the same contract (`set_bounds`, `sync`, `handle`, `paint`,
//! `is_dragging`, `set_focused`, `set_peaks`, `set_missing_assets`) and shares the lower pane
//! with the arrangement. [`UiAction::OpenSliceEditor`] (the slicer panel's Edit button or a
//! double-click on its overview strip): call [`SliceEditorView::open`] and show it;
//! [`UiAction::CloseSliceEditor`] (or [`SliceEditorView::is_present`] turning false): show the
//! arrangement again. Marker, field and `loop.beats` edits arrive as `Command::SetZones` /
//! `Command::SetParam` (drags with merge ids from 6·2⁴⁰), previews as
//! [`UiAction::AuditionVelocity`], drops as [`UiAction::ImportSamples`] with `at_key: None`.
//! The UI has no samples: [`UiAction::SliceLoop`] ([`SliceMode`]) asks the app to compute the
//! markers (onset detection or `grid_markers`) and apply one `SetZones`, and
//! [`UiAction::SlicesToTrack`] asks it to build the clip. The sensitivity is view state
//! ([`RackView::slice_sensitivity`], [`SliceEditorView::sensitivity`]).
//!
//! # Players: step sequencer and arpeggiator
//!
//! Both devices have hand-made panels in [`RackView`] ([`seq_panel`], [`arp_panel`]); the
//! sequencer also has the grid editor [`SeqEditorView`], which follows the same contract
//! (`set_bounds`, `sync`, `handle`, `paint`, `is_dragging`, `set_focused`) and shares the lower
//! pane with the arrangement. [`UiAction::OpenSeqEditor`] (the panel's Edit button or a
//! double-click on its preview): call [`SeqEditorView::open`], then
//! [`SeqEditorView::set_pattern_index`] with [`RackView::edited_pattern`], and show it;
//! [`UiAction::CloseSeqEditor`] (or [`SeqEditorView::is_present`] turning false): show the
//! arrangement again. [`UiAction::SelectPattern`] reports the edited pattern (view state): mirror
//! it into the other view. Every edit is a `Command::SetPattern` (drags with merge ids from
//! 6·2⁴⁰), `AddPattern`, `DuplicatePattern`, `RemovePattern` or a `SetParam`; copy, paste and
//! clear are `SetPattern`s, the pattern clipboard is view state ([`RackView::pattern_clipboard`],
//! [`SeqEditorView::clipboard`]). Previews are [`UiAction::AuditionVelocity`]. Each frame the app
//! passes the device's published meter values to [`RackView::set_device_meter_values`] (and
//! [`SeqEditorView::set_meter_values`]): sequencer `[playing pattern, step, running]`,
//! arpeggiator `[held keys, next 8 keys]`; panels repaint only when a displayed value changes. The
//! browser lists the two players together as the "Players" group
//! ([`browser::PLAYER_TYPE_IDS`]).
//!
//! # Analysers
//!
//! The spectrum and phase meter devices (`atomik.spectrum`, `atomik.phase-meter`, effect panels
//! like the others, [`fx::FxKind::Spectrum`] and [`fx::FxKind::PhaseMeter`]) show more than 32
//! published numbers: the app analyses the frames of the device's scope tap (FFT, decimation)
//! and passes the result with [`RackView::set_analyser`] ([`analyser::AnalyserData`]: the spectrum
//! trace, its held peaks and the loudest bin, and the decimated scope frames), next to the
//! ordinary [`RackView::set_device_meter_values`] (peaks, correlation, loudness). A panel
//! repaints only when its data changed and it is on screen; a bypassed device keeps its last
//! picture and says `BYPASSED`. The pure maths (axes, goniometer mapping, texts) is in
//! [`analyser`].
//!
//! # Containers
//!
//! A container is a device with a rack inside. [`RackView`] shows the inside of one when its
//! **scope** is set ([`RackView::set_scope`]; a double-click on a container panel or its OPEN
//! button emits [`UiAction::EnterContainer`] and has already switched the scope): the inner
//! devices and cables with the two boundary panels (INPUT at the top, OUTPUT at the bottom) and
//! a breadcrumb bar ([`breadcrumb`]; the Back button, a segment, Esc or Backspace with nothing
//! selected emit [`UiAction::ExitContainer`] and have already gone up). Inside a scope every
//! command and action carries **path keys** (`layer/synth`; the boundary is `layer/boundary`):
//! `AddDevice` becomes `ContainerCommand::AddInner`, the browser offers the allowed types, and a
//! right-click on a control offers "Map to macro" (`ContainerCommand::SetMacro`). A scope whose
//! container disappears is left for the nearest one that exists (reported as `ExitContainer` by
//! the next event). Pass path keys to [`RackView::set_device_meter_values`] and the other
//! per-device accessors; they accept the local key too.
//!
//! [`ContainerEditorView`] (the panel's EDIT button, or "Edit range" in the macro menu, both
//! [`UiAction::OpenContainerEditor`]) follows the editor contract (`set_bounds`, `sync`,
//! `handle`, `paint`, `is_dragging`, `set_focused`) and shares the lower pane with the
//! arrangement: call [`ContainerEditorView::open`] (then [`ContainerEditorView::set_tab`] and
//! [`ContainerEditorView::select_macro`] for `macros: Some(i)`), show it, and hide it on
//! [`UiAction::CloseContainerEditor`] or when [`ContainerEditorView::is_present`] turns false.
//! Edits are `Command::Container` (`SetSplits`, `SetMacro`, `RemoveMacroTarget`,
//! `RenameMacro`) and `SetParam` of the container's `macroN` (drags with merge ids from
//! 7·2⁴⁰); the audition is [`UiAction::AuditionVelocity`] on the container, which the app plays
//! through its splits.
//!
//! # Third-party plugins
//!
//! The plugin views take **plain data** from the app ([`plugin_data`]); this crate depends on
//! neither the plugin host nor a backend.
//!
//! - **Rack panel.** A plugin device has a hand-made 2 U panel in [`RackView`] ([`plugin_panel`]):
//!   pinned knobs, POWER, BYPASS, AUDIO THR, OPEN GUI, PARAMS, TO CH, RELOAD and RELINK. Tell the
//!   view what the app knows about each instance with [`RackView::set_plugin_status`] (editor,
//!   MISSING, FAILED, loading) and feed the plugin's meter values to
//!   [`RackView::set_device_meter_values`]. The panel emits `PluginCommand`s,
//!   `SetParam`s and [`UiAction::OpenPluginGui`], [`UiAction::OpenPluginParams`] and
//!   [`UiAction::ReloadPlugin`] (path keys).
//! - **Browser.** [`RackView::set_plugin_catalog`] fills the browser's Plugins group and the
//!   RELINK menu; adding emits `PluginCommand::Add`.
//! - **Parameter pane.** [`PluginParamsView`] follows the editor contract (`open`,
//!   `set_bounds`, `sync`, `handle`, `paint`, `is_present`) and shares the lower pane with
//!   the arrangement: show it on [`UiAction::OpenPluginParams`], hide it on
//!   [`UiAction::ClosePluginParams`]. It asks for display texts ([`UiAction::PluginParamTexts`],
//!   answered with [`PluginParamsView::set_texts`]); slider drags use merge ids from
//!   `PLUGIN_GESTURE_MERGE_BASE`. [`PluginGestureMerger`] turns the gestures made in the plugin's
//!   own window into the same merged commands.
//! - **Settings and banner.** [`PluginSettingsView`] (the Plugins section of the settings dialog,
//!   emitting [`UiAction::PluginSettings`]) and [`PluginBannerView`] (the project and unclean-exit
//!   banner, emitting [`UiAction::PluginBanner`]) take their data from the app and show the
//!   native-code warning before anything is enabled.
//! - **Export.** [`ExportView`] is the options and the progress of File > Export Song / Loop as
//!   Audio File; it emits [`UiAction::Export`] (`EXPORT` with the [`ExportValues`], `CANCEL`).
//! - **Relink.** [`RelinkView`] lists the audio files a project lost and emits
//!   [`UiAction::Relink`] (`LOCATE...` per file, `SEARCH FOLDER...`, `CLOSE`); the app feeds it with
//!   [`RelinkView::set_missing`].
//! - **Quantize.** [`QuantizeView`] is the modal panel of grid, strength, swing, groove and humanize
//!   settings and the groove library; it emits [`UiAction::Quantize`] (`APPLY`, `EXTRACT GROOVE FROM
//!   CLIP`, `DELETE`, `CLOSE`) and the app feeds it with [`QuantizeView::set_target`] and
//!   [`QuantizeView::set_grooves`].
//! - **Strip silence.** [`SilenceView`] is the modal panel of threshold, minimum silence, padding
//!   and fade settings; it emits [`UiAction::StripSilence`] (`APPLY`, `CLOSE`) and the app feeds it
//!   with [`SilenceView::set_target`].
//! - **Colour picker.** [`ColorPickerView`] is the modal panel that picks any colour for a track
//!   or a folder (a saturation/value square, a hue strip, a hex text and the six palette colours
//!   as quick picks); it emits [`UiAction::ColorPicker`] (`APPLY`, `CLOSE`), and the arrangement
//!   asks for it with [`UiAction::PickColor`].
//! - **Scale Tempo.** [`ScaleView`] is the modal panel of one free percentage for the selected
//!   clips; it emits [`UiAction::ScaleTempo`] (`Preview` while the text changes, `APPLY`,
//!   `CLOSE`) and the app feeds it with [`ScaleView::set_target`].
//! - **Kick and bass check.** [`KickBassView`] is the modal panel of the check of a kick and a
//!   bass track (the strip of cancellation and build-up, the fixes); it emits
//!   [`UiAction::KickBass`].
//! - **Reverb send wizard.** [`ReverbSendView`] is the modal panel of Track > Add Reverb Send: the
//!   de-esser, the duck, the send position, the decay, the high-pass, the low-pass and the send
//!   level; it emits [`UiAction::ReverbSend`] (`ADD`, `CLOSE`) and the app feeds it with
//!   [`ReverbSendView::set_target`].
//! - **Song information.** [`SongInfoView`] is the modal panel of the title, author, e-mail, web
//!   address and notes; it emits [`UiAction::SongInfo`] (`APPLY`, `CLOSE`). Its texts are
//!   [`TextField`]s (caret, selection, clipboard, input-method composition): the host sends
//!   [`UiEvent::Ime`] for the window system's input method and installs the system clipboard with
//!   [`clipboard::install`] on the UI thread (without one the text stays inside the app).
//! - **Restore from Backup.** [`BackupView`] is the modal list of the backup copies of the open
//!   project (date and size, newest first); the host gives it the rows with
//!   [`BackupView::set_rows`] and handles [`UiAction::Backup`] (`RESTORE`, `CLOSE`).
//! - **Share.** [`ShareView`] is the modal panel of File > Share Project: the title, author and
//!   note, three check boxes (preview, stems, plugin list) and the size the share would have; it
//!   emits [`UiAction::Share`] (`SHARE`, a changed box, `CLOSE`).
//! - **References and decision zone.** [`ZoneView`] is the modal panel that lists the song's
//!   reference tracks and draws, for each attribute of the mix, the range the references span with
//!   the mix as a marker; the app feeds it a [`ZoneData`] and handles [`UiAction::Zone`]
//!   (`Select`, `Refresh`, `Listen`, `Close`).
//! - **Versions.** [`VersionsView`] is the modal panel of the project's version history: a name
//!   and SAVE VERSION to keep the song as it is, the versions newest first, RESTORE and
//!   PROTECT and COMPARE; it emits [`UiAction::Versions`] and the host replaces the rows with
//!   [`VersionsView::set_items`] after each answer, or shows a comparison with
//!   [`VersionsView::show_report`].
//! - **Masking map.** [`MaskingView`] is the modal panel of the masking analysis: the worst pairs of
//!   tracks, the two spectra of the chosen pair with the clash bands shaded, the time ranges that
//!   locate the playhead and DE-MASK; it emits [`UiAction::Masking`] and the host feeds it a
//!   [`MaskingData`] and the progress of the analysis.
//! - **Mix check.** [`MixCheckView`] is the modal panel of the mix check: the findings of the analysis of
//!   the song with the track, the measured number, a line on why, a one-click fix button and a button that
//!   opens the tool; it emits [`UiAction::MixCheck`] and the host feeds it a [`MixCheckData`] and the progress.
//! - **Bass read.** [`BassReadView`] is the modal panel of "Will the bass read?": a list of the strips (the master
//!   and the tracks), a meter of how much of the low note a small speaker still plays through its harmonics and the
//!   verdict; it emits [`UiAction::BassRead`] and the host feeds it a [`BassReadData`].
//! - **Delivery.** [`DeliveryView`] is the modal panel of the delivery targets and the Peak Surgeon: what common
//!   loudness targets would do to the measured master with a warning for a quiet master that would be turned up into
//!   a limiter, and the highest peaks of an audio clip ranked with a threshold, a step and a width; it emits
//!   [`UiAction::Delivery`] and the host feeds it a [`DeliveryData`].
//! - **Sound Analyst.** [`SoundAnalystView`] is the modal panel of "recreate this sound": the measured level, brightness
//!   and pitch curves of an audio file with the numbers, the proposed patch and the distances between the target and
//!   the patch's render; it emits [`UiAction::SoundAnalyst`] and the host feeds it a [`SoundAnalystData`].
//! - **Wavetable editor.** [`WavetableView`] is the modal panel of the Wavetable Synth's table: the key frames, a box
//!   to draw the selected one in, a bar for each harmonic, whole-frame processes, the phase-safe morph and the cleanup
//!   of a table made from a sample; it emits [`UiAction::Wavetable`] (one commit per gesture) and the host feeds it a
//!   [`WavetableData`].
//! - **Repetition.** [`RepetitionView`] is the modal panel of the repetition finder: the ideas the song plays
//!   three times or more unchanged, where they are, and three suggested variations per idea, an edit one button
//!   away or advice; it emits [`UiAction::Repetition`] and the host feeds it a [`RepetitionData`].
//! - **Modulation matrix.** [`ModMatrixView`] is the modal panel of a device's eight modulation
//!   slots (source, target and via pickers on a [`context_menu::ContextMenu`], an amount bar); the host feeds it
//!   [`ModMatrixInfo`] and its edits are ordinary [`UiAction::Command`]s, with
//!   [`UiAction::ModMatrix`] to close it.
//! - **Audio to notes.** [`NotesView`] is the modal panel of mode (pitched voice or drums),
//!   sensitivity, minimum note, range, pitch drift, open hats, Beats timing and target; it emits
//!   [`UiAction::AudioToNotes`] (`EXTRACT`, `CLOSE`) and the app feeds it with
//!   [`NotesView::set_target`].
//! - **Warp.** [`WarpView`] is the modal panel of warp on or off, mode, source tempo and
//!   transposition; it emits [`UiAction::Warp`] (`APPLY`, `DETECT TEMPO`, `CLOSE`) and the app feeds
//!   it with [`WarpView::set_target`] and [`WarpView::set_values`].
//!
//! # Backends
//! - [`SceneCanvas`]: vello GPU scene (text shaped with parley, system fonts via fontique).
//! - [`DisplayList`]: deterministic recorder; [`DisplayList::to_json`] feeds the snapshot tests.
//! - A `vello_cpu` canvas for PNG previews and screenshots is [`cpu_canvas::CpuCanvas`] (feature
//!   `cpu-canvas`).

pub mod action;
pub mod analyser;
mod analyser_paint;
pub mod arp_panel;
pub mod arrangement;
pub mod assistant_panel;
pub mod audio;
pub mod audio_editor;
pub mod autolayout;
pub mod backup_panel;
pub mod bass_read_panel;
pub mod big_meter;
pub mod blind_panel;
pub mod breadcrumb;
pub mod browser;
pub mod cables;
pub mod camera_panel;
pub mod canvas;
pub mod character_panel;
pub mod character_screen;
pub mod chord_diagram;
pub mod chord_edit;
pub mod chord_sheet;
pub mod chord_trainer;
pub mod chord_wheel_panel;
pub mod chords_panel;
pub mod clip_strip;
pub mod clipboard;
pub mod color_picker;
pub mod command_palette;
pub mod console;
mod console_gang;
pub mod console_layout;
pub mod console_meter;
mod console_snapshots;
mod console_vca;
pub mod container_edit;
pub mod container_editor;
pub mod container_panel;
pub mod context_menu;
pub mod controller_lane;
#[cfg(feature = "cpu-canvas")]
pub mod cpu_canvas;
pub mod cursor;
pub mod delivery_panel;
pub mod device_blurb;
pub mod display_list;
pub mod drum_gen_panel;
pub mod duck_panel;
pub mod editor_tabs;
pub mod eq_panel;
pub mod event;
pub mod export_panel;
pub mod file_browser;
pub mod film_panel;
pub mod fm6_panel;
pub mod fm_panel;
pub mod fretboard;
pub mod fx;
pub mod fx_layout;
pub mod fx_paint;
pub mod gain_panel;
pub mod glow;
pub mod grading;
pub mod graintable_panel;
pub mod granular_panel;
pub mod harmony_picker;
pub mod headphone_panel;
pub mod help_panel;
pub mod history_panel;
pub mod i18n;
pub mod inline_assist;
pub mod interface;
pub mod io_panel;
pub mod key_chord_panel;
pub mod key_rows;
pub mod keymap;
pub mod kick_bass_panel;
pub mod launcher;
mod library_drop;
pub mod loudness_panel;
pub mod macro_marks;
pub mod macros_panel;
pub mod manual;
pub mod marker_edit;
pub mod masking_panel;
pub mod master_panel;
pub mod menu_layout;
pub mod meter_panels;
pub mod midi_lane;
pub mod midi_maps_panel;
pub mod midi_marks;
pub mod mix_panel;
pub mod mixcheck_panel;
pub mod mod_matrix_panel;
pub mod modsrc_panel;
pub mod note_tool_args;
pub mod notes_panel;
pub mod organ_panel;
pub mod overview;
pub mod paint;
pub mod palette_rank;
pub mod param_search_panel;
pub mod physical_panel;
pub mod piano_keys;
pub mod piano_roll;
pub mod pick_list;
pub mod plucked_panel;
pub mod plugin_banner;
pub mod plugin_data;
pub mod plugin_learn;
pub mod plugin_manager;
pub mod plugin_panel;
pub mod plugin_params;
pub mod plugin_preset_popup;
pub mod plugin_settings;
pub mod practice_bar;
pub mod project_dialog;
pub mod quantize_panel;
pub mod rack;
pub mod recording_meter;
pub mod relink_panel;
pub mod repetition_panel;
pub mod resonance_marks;
pub mod reverb_send_panel;
pub mod sample_editor;
pub mod saturation_panel;
pub mod scale_panel;
pub mod scale_strip;
pub mod scene_canvas;
pub mod search_field;
pub mod segment_field;
pub mod seq_edit;
pub mod seq_editor;
pub mod seq_paint;
pub mod seq_panel;
pub mod share_panel;
pub mod sidechain;
pub mod silence_panel;
pub mod skin;
mod skin_paint;
mod skins;
pub mod slice_editor;
pub mod song_info_panel;
pub mod sound_analyst_panel;
pub mod spectrum_eq;
pub mod stems_dialog;
pub mod step_drag;
pub mod step_editor;
pub mod stereo_panel;
pub mod tab_editor;
pub mod tempo_lane;
pub mod text;
pub mod text_field;
pub mod theme;
pub mod theme_doc;
pub mod theme_editor;
pub mod timeline;
pub mod tonal_panel;
pub mod tooltip;
pub mod track_panel;
pub mod transport;
pub mod tree;
pub mod tuner_panel;
pub mod versions_panel;
pub mod video_view;
pub mod viewport;
pub mod warp_panel;
pub mod wave_paint;
pub mod wavetable_editor;
pub mod wavetable_panel;
pub mod widget;
pub mod zone_edit;
pub mod zone_panel;

pub use action::{
    AbRequest, AbSide, BrowseAction, ContextTarget, ImportTarget, PatchOp, Place, SampleOp,
    SliceMode, TransportAction, UiAction,
};
pub use arrangement::{
    ArrangementView, AudioHandle, ClipField, CornerButton, HEIGHT_LARGE, HEIGHT_SMALL,
    INSPECTOR_HEIGHT, LaneButton, LaneMenu, MARKER_LIST_WIDTH, MARKER_STRIP_HEIGHT, MeterSource,
    PatternOffsetShown, PointField, PointShown, TrackButton, TrackLevel, TrackMeterInfo,
};
pub use assistant_panel::{
    ASSISTANT_PANEL_WIDTH, AssistantAction, AssistantModel, AssistantView, AudioConfirm,
    AudioControl, Card, CardItem, CardState, Line as AssistantLine, Notice as AssistantNotice,
    PaneStatus as AssistantStatus, SourceLink, TouchChip, TouchKind,
};
pub use audio_editor::{AudioEditorView, AudioMode};
pub use backup_panel::{BackupAction, BackupItem, BackupView};
pub use bass_read_panel::{BassLevel, BassReadAction, BassReadData, BassReadView, BassReadingRow};
pub use blind_panel::{BlindAction, BlindInfo, BlindView};
pub use browser::{device_rows, plugin_device_rows};
pub use camera_panel::{
    CameraBar, CameraControlsState, CameraDialogChoice, CameraDialogState, CameraDialogView,
    CameraLamp, CameraPicture, CameraPreviewState, CameraPreviewView,
    PREVIEW_HEIGHT as CAMERA_PREVIEW_HEIGHT, PREVIEW_WIDTH as CAMERA_PREVIEW_WIDTH,
};
pub use canvas::{Align, Canvas, CanvasExt, Geom, TextRun};
pub use chord_sheet::{ChordSheetView, SheetButton, SpellPref};
pub use chord_trainer::{ChordTrainerView, Source as TrainerSource, TrainerButton};
pub use chords_panel::{
    ChordChanges, ChordsAction, ChordsPreview, ChordsRow, ChordsValues, ChordsView, PreviewChord,
};
pub use color_picker::{ColorPickerAction, ColorPickerView, ColorTarget};
pub use command_palette::{CommandPaletteView, PaletteAction};
pub use console::{ConsoleButton, ConsoleView, console_shortcut, fader_db, is_console_device};
pub use console_meter::ChannelMeters;
pub use console_vca::VcaPart;
pub use container_editor::{ContainerEditorView, ContainerTab};
pub use cursor::CursorHint;
pub use delivery_panel::{
    DeliveryAction, DeliveryData, DeliveryPage, DeliveryView, PeakRow, PeaksData, TargetMark,
    TargetRow, TargetsData,
};
pub use display_list::{DisplayList, Op};
pub use editor_tabs::{EDITOR_TABS_HEIGHT, EditorTab, EditorTabItem, EditorTabsView};
pub use event::{ImeEvent, Key, Modifiers, NumpadKey, PointerButton, UiEvent};
pub use export_panel::{
    AAC_BITRATES, ALSO_MP3_KBPS, CEILING_CHOICES, CEILING_TENTHS, CUSTOM_LUFS_TENTHS,
    DEFAULT_CEILING_TENTHS, EXPORT_RATES, EncoderState, ExportAction, ExportDepth, ExportDither,
    ExportFile, ExportLoudness, ExportQuality, ExportScope, ExportValues, ExportView, MP3_BITRATES,
    MP3_VBR, OPUS_BITRATES, PresetChoice, parse_tenths, tenths_text,
};
pub use file_browser::{
    DetailData, FileBrowserView, PREVIEW_DB_MAX, PREVIEW_DB_MIN, PlacesData, TreeChild,
};
pub use film_panel::{
    FilmAction, FilmCover, FilmPictureChoice, FilmQualityChoice, FilmSoundChoice, FilmValues,
    FilmView,
};
pub use fretboard::{FRETBOARD_HEIGHT, FretLabels, FretboardFeed, FretboardOptions, FretboardView};
pub use glow::Glow;
pub use grading::{FretGrade, GradeMark};
pub use harmony_picker::{HarmonyPickerAction, HarmonyPickerView, HarmonyTarget, PickerValue};
pub use help_panel::{HELP_PANEL_HEIGHT, HelpCard};
pub use history_panel::{HISTORY_PANEL_WIDTH, HistoryRow, HistoryView};
pub use i18n::{Lang, LanguageChoice};
pub use inline_assist::{
    BOX_LIMIT as INLINE_BOX_LIMIT, InlineBoxOutcome, InlineBoxView, InlineCardAction,
    InlineCardModel, InlineCardView,
};
pub use io_panel::{IoFocus, IoSocketState, SongFocus};
pub use kick_bass_panel::{
    FixView, KickBassAction, KickBassInfo, KickBassView, RunView, StripHit, StripView,
};
pub use launcher::{LauncherAction, LauncherFeed, LauncherView, TrackLaunch};
pub use macros_panel::{
    EntryUnit, MacroAssignRow, MacroBankRow, MacroRow, MacrosAction, MacrosView,
};
pub use manual::{Manual, ManualAction, ManualView};
pub use marker_edit::MarkSel;
pub use masking_panel::{MaskingAction, MaskingData, MaskingPair, MaskingView};
pub use meter_panels::{
    CurveSource, MeterKind, MeterPanelAction, MeterPanelState, MeterPanelsView, PANEL_HEIGHT,
    PANEL_WIDTH,
};
pub use midi_maps_panel::{MidiMapRow, MidiMapsAction, MidiMapsView};
pub use midi_marks::MidiMarks;
pub use mixcheck_panel::{MixCheckAction, MixCheckData, MixCheckRow, MixCheckView};
pub use mod_matrix_panel::{ModMatrixAction, ModMatrixInfo, ModMatrixView};
pub use notes_panel::{
    DrumKit, DrumMap, NotesAction, NotesMode, NotesProgress, NotesRow, NotesValues, NotesView,
};
pub use paint::NoticeKind;
pub use palette_rank::{PaletteEntry, Ranked};
pub use param_search_panel::{ParamSearchAction, ParamSearchRow, ParamSearchView};
pub use piano_keys::{
    DEFAULT_OCTAVE, DEFAULT_VELOCITY, KeysButton, KeysMode, OCTAVES, PIANO_KEYS_HEIGHT,
    PianoKeysView,
};
pub use piano_roll::{NOTE_INSPECTOR_HEIGHT, NoteField, PianoRollView};
pub use plugin_banner::{BannerKind, PluginBannerView};
pub use plugin_learn::{
    DockStripHit, PluginDockRequest, PluginDockUi, PluginLearnMode, PluginLearnRequest,
    PluginLearnState, PluginLearnStatus, PluginLearnStrip, PluginPresetsUi, PresetRects,
    STRIP_HEIGHT as LEARN_STRIP_HEIGHT,
};
pub use plugin_manager::{
    PluginManagerAction, PluginManagerData, PluginManagerRow, PluginManagerView, StatusFilter,
};
pub use plugin_params::{PluginGestureMerger, PluginParamsView};
pub use plugin_preset_popup::{
    POPUP_ROW_H, POPUP_ROWS, POPUP_W, PluginPresetPopup, PresetPopupOutcome,
};
pub use plugin_settings::PluginSettingsView;
pub use practice_bar::{
    HISTORY_SHOWN, ListenState, MAX_SPEED_PERCENT, MIN_SPEED_PERCENT, PracticeBar, PracticeItem,
    PracticeState, SPEED_STEP_PERCENT, TrainerState, TrainerValue, input_label,
};
pub use project_dialog::{
    ProjectDialogChoice, ProjectDialogState, ProjectDialogTrack, ProjectDialogView,
};
pub use quantize_panel::{GrooveEntry, QuantizeAction, QuantizeRow, QuantizeValues, QuantizeView};
pub use rack::{
    COLUMN_GAP, CableVisibility, Flip, InsertAreaInfo, JackChoice, JackGroup, JackMenu, JackOp,
    JackPeer, LayoutProvider, NAVIGATOR_WIDTH, RackView, SocketHighlight,
};
pub use recording_meter::{RecMeterInput, RecMeterRow, RecordingMeterView};
pub use relink_panel::{RelinkAction, RelinkEntry, RelinkView};
pub use repetition_panel::{
    RepetitionAction, RepetitionChoice, RepetitionData, RepetitionRow, RepetitionView,
};
pub use reverb_send_panel::{ReverbSendAction, ReverbSendRow, ReverbSendValues, ReverbSendView};
pub use sample_editor::SampleEditorView;
pub use scale_panel::{ScaleAction, ScaleView, parse_percent};
pub use scene_canvas::{SceneCache, SceneCanvas};
pub use search_field::{SEARCH_MAX_CHARS, SearchField, SearchKey};
pub use seq_editor::SeqEditorView;
pub use seq_paint::SeqTheme;
pub use seq_panel::SeqButton;
pub use share_panel::{ShareAction, ShareBox, ShareField, ShareValues, ShareView};
pub use silence_panel::{SilenceAction, SilenceRow, SilenceValues, SilenceView};
pub use skin::SkinId;
pub use slice_editor::SliceEditorView;
pub use song_info_panel::{InfoField, SongInfoAction, SongInfoView};
pub use sound_analyst_panel::{
    Curve, Distance, MatchRow, SoundAnalystAction, SoundAnalystData, SoundAnalystView,
};
pub use stems_dialog::{
    STEM_COUNT, STEM_LABELS, StemsDialogChoice, StemsDialogState, StemsDialogView, StemsMethod,
    StemsModelState, StemsPhase,
};
pub use step_editor::{StepEditorView, ToolButton, ToolKind, VelocityLevel};
pub use tab_editor::{NoteValue, TabEditorView};
pub use text::{ShapedGlyph, ShapedRun, SharedText, TextEngine};
pub use text_field::{
    FieldColors, FieldKey, FieldMenuState, HISTORY_LIMIT, TEXT_COMMANDS, TextField,
    is_text_command, take_field_menu,
};
pub use theme::{Theme, ThemeChoice};
pub use theme_editor::{ThemeEditorAction, ThemeEditorView};
pub use tooltip::{HELP_DELAY, Help, TipTracker};
pub use track_panel::{TRACK_PANEL_WIDTH, TrackPanelView};
pub use transport::{
    ClusterPart, FadeUnit, InspClip, InspectorField, InspectorSource, REPEAT_DELAY, REPEAT_EVERY,
    RecInput, RecInputPart, TransportBar, TransportButton, TransportState, transport_shortcut,
};
pub use vello;
pub use vello::{kurbo, peniko};
pub use versions_panel::{REPORT_LINES, VersionItem, VersionsAction, VersionsView};
pub use video_view::{
    VideoFrame, VideoImage, VideoOverlay, VideoPrefs, VideoScreen, VideoSize, VideoView,
};
pub use viewport::{SnapMode, Tool, ViewportState};
pub use warp_panel::{WarpAction, WarpRow, WarpValues, WarpView};
pub use wavetable_editor::{WavetableAction, WavetableData, WavetableView};
pub use zone_panel::{Standing, ZoneAction, ZoneData, ZoneReference, ZoneRowData, ZoneView};
