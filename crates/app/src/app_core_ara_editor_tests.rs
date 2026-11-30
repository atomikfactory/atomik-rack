//! The plugin's editor in the app core (see `app_core_ara_editor.rs` and `ara_monitor.rs`): the
//! editor instance and its thread, the scope and the selection the plugin is told, the transport
//! the plugin asks for, and the plugin's audition sound on the preview voice. The sessions run
//! against the in-repo ARA test plugin in this process, or the scripted document where the test
//! decides what the plugin reports.

use super::*;
use atomik_plugin_ara::PlaybackRequest;
use atomik_render::project::{ProjectOptions, render_doc_ara};

/// The editor's trigger for the host's selection: the edit goes to what is selected, not to
/// everything. A gain of 1 000 thousandths is unity, which leaves the audio as it was.
fn apply_to_selection(
    core: &mut AppCore<OfflineSink>,
    editor: &mut Editor,
    span: (u64, u64),
    gain_milli: u32,
) {
    let param = |id: u32, value: f64| PluginEvent {
        offset: 0,
        kind: PluginEventKind::Param { id, value },
    };
    editor.send(
        core,
        vec![
            param(params::SEL_START, span.0 as f64),
            param(params::SEL_END, span.1 as f64),
            param(params::GAIN, f64::from(gain_milli)),
            param(params::FLIP, 0.0),
            param(params::APPLY, 0.0),
        ],
    );
    editor.send(core, vec![param(params::APPLY, 1.0)]);
    editor.settle(core);
}

/// Waits until the render of `edit` reaches `frames` frames at its generation and nothing is
/// calculating any more.
fn rendered(core: &mut AppCore<OfflineSink>, edit: atomik_model::ara::AraEditId, frames: u64) {
    until(core, "the render to land", |c| {
        c.ara_valid_ranges(edit).iter().any(|r| r.end >= frames)
            && c.ara_calculating().is_empty()
            && !c.ara_jobs_active()
    });
}

/// Runs `n` frames, each with a step of the frame clock and a moment for the plugin's threads.
fn frames(core: &mut AppCore<OfflineSink>, n: usize) {
    for _ in 0..n {
        tick(core, 0.01);
        core.frame();
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn selections(core: &AppCore<OfflineSink>, plugin: &PluginRef) -> u64 {
    core.ara_stats(plugin).unwrap().selections
}

/// An app core with `names` attached to the test plugin and the session ready.
fn session(tag: &str, names: &[&str]) -> (Tmp, AppCore<OfflineSink>, Vec<ClipId>, PluginRef) {
    let t = Tmp::new(tag);
    let mut core = ara_core();
    let clips = song(&mut core, &t, names);
    let plugin = ara_plugin(&core);
    attach(&mut core, &clips, &plugin);
    ready(&mut core, &plugin);
    (t, core, clips, plugin)
}

// ------------------------------------------------------------------ the instance and its thread

#[test]
fn opening_the_editor_makes_the_instance_scopes_it_selects_the_clip_and_closing_stops_the_thread() {
    let (_t, mut core, clips, plugin) = session("open", &["a.wav", "b.wav"]);
    assert_eq!(core.ara_editor_state(&plugin), AraEditorState::Closed);
    assert!(core.ara_editor_instance(&plugin).is_none());
    assert!(
        !core.ara_monitor_running(&plugin),
        "no thread before the editor"
    );

    assert!(core.ara_open_editor(AraEditorTarget::Clip(clips[1])));
    until(&mut core, "the editor to run", |c| {
        c.ara_monitor_running(&plugin) && c.ara_editor_state(&plugin) == AraEditorState::Open
    });
    assert!(core.ara_editor_instance(&plugin).is_some());
    assert_eq!(
        core.arrangement.selected_clips(),
        vec![clips[1]],
        "the clip is selected where the editor opens"
    );
    let stats = core.ara_stats(&plugin).unwrap();
    assert_eq!(stats.monitors, 1);
    assert_eq!(
        stats.scopes, 1,
        "the editor renderer was told the two tracks"
    );
    assert_eq!(
        core.ara_editor_scope_sent(&plugin).map(|s| s.len()),
        Some(2)
    );
    assert!(stats.selections >= 1, "and the view what is selected");
    // The thread runs the plugin: blocks go by.
    let blocks = core.ara_monitor_blocks(&plugin).unwrap();
    until(&mut core, "the thread to run blocks", |c| {
        c.ara_monitor_blocks(&plugin).unwrap_or(0) > blocks + 8
    });

    // Asking again raises the window and starts nothing more.
    assert!(core.ara_open_editor(AraEditorTarget::Clip(clips[1])));
    frames(&mut core, 3);
    assert_eq!(core.ara_stats(&plugin).unwrap().monitors, 1);

    // Closing ends the thread and leaves the instance idle for the next time.
    core.ara_close_editor(&plugin);
    until(&mut core, "the thread to end", |c| {
        !c.ara_monitor_running(&plugin)
    });
    assert_eq!(core.ara_editor_state(&plugin), AraEditorState::Closed);
    assert!(
        core.ara_editor_instance(&plugin).is_some(),
        "the instance stays"
    );
    assert!(core.ara_open_editor(AraEditorTarget::Clip(clips[0])));
    until(&mut core, "the editor to run again", |c| {
        c.ara_monitor_running(&plugin)
    });
    assert_eq!(core.ara_stats(&plugin).unwrap().monitors, 2);
    core.ara_close_editor(&plugin);
    until(&mut core, "the thread to end", |c| {
        !c.ara_monitor_running(&plugin)
    });
}

#[test]
fn an_edit_without_a_plugin_or_a_session_that_is_not_ready_opens_nothing_and_says_why() {
    let t = Tmp::new("refused");
    let mut core = ara_core();
    let clips = song(&mut core, &t, &["a.wav"]);
    // A clip with no ARA edit.
    assert!(!core.ara_open_editor(AraEditorTarget::Clip(clips[0])));
    assert!(core.last_rejection().is_some_and(|r| r.contains("ARA")));
    let plugin = ara_plugin(&core);
    let s = script();
    s.borrow_mut().lost = None;
    script_documents(&mut core, vec![s.clone()]);
    attach(&mut core, &clips, &plugin);
    // The plugin's process ends: the session is crashed, and its editor cannot open.
    ready(&mut core, &plugin);
    let edit = edit_of(&core, clips[0]);
    s.borrow_mut().lost = Some("the process ended".to_string());
    until(&mut core, "the session to crash", |c| {
        matches!(
            c.ara_session_state(&plugin),
            Some(AraSessionState::Crashed(_))
        )
    });
    assert!(!core.ara_open_editor(AraEditorTarget::Edit(edit)));
    assert!(
        core.last_rejection()
            .is_some_and(|r| r.contains("the process ended"))
    );
    assert!(!core.ara_editor_wanted(&plugin));
}

// ------------------------------------------------------------------ scope and selection

#[test]
fn the_selection_reaches_the_plugin_and_an_edit_made_for_it_goes_to_what_is_selected() {
    let (_t, mut core, clips, plugin) = session("select", &["a.wav", "b.wav"]);
    let (edit_a, edit_b) = (edit_of(&core, clips[0]), edit_of(&core, clips[1]));
    assert!(core.ara_open_editor(AraEditorTarget::Clip(clips[1])));
    let mut editor = Editor {
        plugin: plugin.clone(),
    };
    until(&mut core, "the editor to run", |c| {
        c.ara_monitor_running(&plugin)
    });
    until(&mut core, "the selection to be sent", |c| {
        c.ara_editor_selection_sent(&plugin) == Some((1, 0, None))
    });

    // Clip b is selected: an edit made for the selection reaches its edit only.
    apply_to_selection(&mut core, &mut editor, (100, 900), 500);
    wait_touched(&mut core, edit_b);
    frames(&mut core, 10);
    assert_eq!(
        core.doc().ara.edits[&edit_a].generation,
        0,
        "the other clip's edit was not touched"
    );

    // The selection moves to clip a: the next edit reaches it.
    core.arrangement.set_selected_clips(&[clips[0]]);
    until(&mut core, "the new selection to be sent", |c| {
        c.arrangement.selected_clips() == vec![clips[0]]
            && c.ara_editor_selection_sent(&plugin) == Some((1, 0, None))
    });
    frames(&mut core, 3);
    apply_to_selection(&mut core, &mut editor, (100, 900), 500);
    wait_touched(&mut core, edit_a);
    editor.close(&mut core);
}

#[test]
fn a_track_and_a_lane_range_are_sent_as_sequences_and_a_time_range() {
    let (_t, mut core, clips, plugin) = session("track", &["a.wav", "b.wav"]);
    let track = |core: &AppCore<OfflineSink>, clip: ClipId| {
        core.doc()
            .song
            .clip(clip)
            .map(|(t, _, _)| t.device.clone())
            .unwrap()
    };
    let (dev_a, dev_b) = (track(&core, clips[0]), track(&core, clips[1]));
    let editor = Editor::open(&mut core, &plugin);
    frames(&mut core, 3);

    // A selected track: its sequence, no regions, no range.
    core.arrangement.set_selected_track(Some(dev_a.clone()));
    until(&mut core, "the track to be sent", |c| {
        c.ara_editor_selection_sent(&plugin) == Some((0, 1, None))
    });

    // A range of lanes of two tracks, one second in length from the second second: both tracks and
    // the range in seconds.
    let rate = core.doc().sample_rate;
    let clock = core.doc().song.frame_clock(rate);
    let (from, to) = (
        clock.tick_at(u64::from(rate) * 2),
        clock.tick_at(u64::from(rate) * 3),
    );
    core.arrangement
        .set_lane_ranges(vec![(dev_a.clone(), 0), (dev_b.clone(), 0)], from, to);
    until(&mut core, "the range to be sent", |c| {
        matches!(c.ara_editor_selection_sent(&plugin), Some((0, 2, Some(_))))
    });
    let (_, _, range) = core.ara_editor_selection_sent(&plugin).unwrap();
    let (start, duration) = range.unwrap();
    assert!(
        (start - 2.0).abs() < 1e-3 && (duration - 1.0).abs() < 1e-3,
        "{range:?}"
    );

    // Nothing selected: an empty selection is sent as well.
    core.arrangement.set_selected_clips(&[]);
    core.arrangement.clear_lane_range();
    core.arrangement.set_selected_track(None);
    until(&mut core, "the empty selection to be sent", |c| {
        c.ara_editor_selection_sent(&plugin) == Some((0, 0, None))
    });
    editor.close(&mut core);
}

#[test]
fn the_selection_goes_when_it_changes_at_most_once_per_frame_and_only_while_the_editor_is_open() {
    let (_t, mut core, clips, plugin) = session("once", &["a.wav", "b.wav"]);
    let editor = Editor::open(&mut core, &plugin);
    frames(&mut core, 4);
    let base = selections(&core, &plugin);
    frames(&mut core, 4);
    assert_eq!(
        selections(&core, &plugin),
        base,
        "nothing changed: nothing sent"
    );

    // Two changes before one frame: one send, of the later one.
    core.arrangement.set_selected_clips(&[clips[0]]);
    core.arrangement.set_selected_clips(&[clips[0], clips[1]]);
    core.frame();
    assert_eq!(selections(&core, &plugin), base + 1);
    assert_eq!(core.ara_editor_selection_sent(&plugin), Some((2, 0, None)));
    // The same selection again in the next frames: nothing.
    core.frame();
    core.frame();
    assert_eq!(selections(&core, &plugin), base + 1);

    // A change in each of two frames: two sends. (A frame is the app's frame; the polls between
    // frames do not count.)
    core.arrangement.set_selected_clips(&[clips[1]]);
    core.frame();
    core.arrangement.set_selected_clips(&[clips[0]]);
    core.frame();
    assert_eq!(selections(&core, &plugin), base + 3);

    // Closed: the arrangement's changes are not the plugin's business.
    editor.close(&mut core);
    let closed = selections(&core, &plugin);
    core.arrangement.set_selected_clips(&[clips[1]]);
    frames(&mut core, 5);
    assert_eq!(selections(&core, &plugin), closed);

    // Opened again, the selection goes at once, an empty one included.
    core.arrangement.set_selected_clips(&[]);
    let editor = Editor::open(&mut core, &plugin);
    until(&mut core, "the selection to be sent again", |c| {
        c.ara_editor_selection_sent(&plugin) == Some((0, 0, None))
            && selections(c, &plugin) > closed
    });
    editor.close(&mut core);
}

#[test]
fn the_scope_follows_the_tracks_and_a_track_goes_out_of_it_before_it_goes_out_of_the_plugin() {
    let (t, mut core, clips, plugin) = session("scope", &["a.wav", "b.wav"]);
    let editor = Editor::open(&mut core, &plugin);
    until(&mut core, "the scope", |c| {
        c.ara_editor_scope_sent(&plugin).map(|s| s.len()) == Some(2)
    });
    core.arrangement.set_selected_clips(&[clips[0]]);
    until(&mut core, "the selection", |c| {
        c.ara_editor_selection_sent(&plugin) == Some((1, 0, None))
    });
    let scopes = core.ara_stats(&plugin).unwrap().scopes;

    // The clip goes: the plugin's graph loses a region and a sequence. The editor renderer lets
    // go of the sequence and the view of the clip, and the plugin's own checks find nothing wrong.
    core.apply_command(Command::Ara(AraCommand::Detach {
        clips: vec![clips[0]],
        keep_sound: false,
    }))
    .unwrap();
    until(&mut core, "the track to leave the scope", |c| {
        c.ara_editor_scope_sent(&plugin).map(|s| s.len()) == Some(1)
    });
    assert!(core.ara_stats(&plugin).unwrap().scopes > scopes);
    until(&mut core, "the clip to leave the selection", |c| {
        c.ara_editor_selection_sent(&plugin) == Some((0, 0, None))
    });
    assert_eq!(
        core.ara_graph(&plugin).unwrap().sequences.len(),
        1,
        "and the plugin followed"
    );

    // A track that comes later is in the scope again.
    let more: Vec<ClipId> = song(&mut core, &t, &["c.wav"])
        .into_iter()
        .filter(|c| !clips.contains(c))
        .collect();
    assert_eq!(more.len(), 1);
    attach(&mut core, &more, &plugin);
    until(&mut core, "the new track in the scope", |c| {
        c.ara_editor_scope_sent(&plugin).map(|s| s.len()) == Some(2)
    });
    editor.close(&mut core);
}

// ------------------------------------------------------------------ the transport

#[test]
fn the_plugins_requests_move_the_transport_unless_the_setting_turns_them_away() {
    let t = Tmp::new("transport");
    let mut core = ara_core();
    let clips = song(&mut core, &t, &["a.wav"]);
    let plugin = ara_plugin(&core);
    let s = script();
    script_documents(&mut core, vec![s.clone()]);
    attach(&mut core, &clips, &plugin);
    ready(&mut core, &plugin);
    assert!(core.ara_transport_enabled(), "on by default");
    let rate = core.doc().sample_rate;
    let tick_at = |core: &AppCore<OfflineSink>, seconds: f64| {
        core.doc()
            .song
            .frame_clock(rate)
            .tick_at((seconds * f64::from(rate)).round() as u64)
    };
    let ask = |core: &mut AppCore<OfflineSink>, request: PlaybackRequest| {
        s.borrow_mut().events.push(AraEvent::Playback(request));
        tick(core, 0.01);
        core.frame();
    };

    ask(&mut core, PlaybackRequest::Start);
    assert!(core.is_playing(), "start");
    ask(&mut core, PlaybackRequest::Stop);
    assert!(!core.is_playing(), "stop");
    ask(&mut core, PlaybackRequest::SetPosition(1.0));
    assert_eq!(core.position(), tick_at(&core, 1.0), "locate");
    ask(
        &mut core,
        PlaybackRequest::SetCycle {
            start: 2.0,
            duration: 1.0,
        },
    );
    assert_eq!(
        core.doc().song.loop_range,
        (tick_at(&core, 2.0), tick_at(&core, 3.0)),
        "the cycle range"
    );
    assert!(
        !core.doc().song.loop_enabled,
        "which does not turn the loop on"
    );
    ask(&mut core, PlaybackRequest::EnableCycle(true));
    assert!(core.doc().song.loop_enabled, "loop on");
    ask(&mut core, PlaybackRequest::EnableCycle(false));
    assert!(!core.doc().song.loop_enabled, "loop off");
    assert_eq!(core.ara_transport_counts(), (6, 0));

    // With the setting off, none of them does anything; the setting is kept with the others.
    core.set_ara_transport_enabled(false);
    assert!(!core.plugin_settings().ara_transport);
    let (position, range) = (core.position(), core.doc().song.loop_range);
    ask(&mut core, PlaybackRequest::Start);
    assert!(!core.is_playing());
    ask(&mut core, PlaybackRequest::SetPosition(5.0));
    assert_eq!(core.position(), position);
    ask(&mut core, PlaybackRequest::EnableCycle(true));
    assert!(!core.doc().song.loop_enabled);
    ask(
        &mut core,
        PlaybackRequest::SetCycle {
            start: 0.5,
            duration: 0.25,
        },
    );
    assert_eq!(core.doc().song.loop_range, range);
    assert_eq!(core.ara_transport_counts(), (6, 4));
    core.set_ara_transport_enabled(true);
    ask(&mut core, PlaybackRequest::Start);
    assert!(core.is_playing(), "and on again");
}

// ------------------------------------------------------------------ the audition

/// The loudest sample of the interface outputs the engine renders for `frames` frames.
fn engine_peak(core: &mut AppCore<OfflineSink>, frames: usize) -> f32 {
    core.sink_mut()
        .render(frames)
        .iter()
        .flatten()
        .fold(0.0f32, |m, s| m.max(s.abs()))
}

/// What a bounce of the document makes now.
fn bounce(core: &AppCore<OfflineSink>) -> Vec<Vec<f32>> {
    render_doc_ara(
        core.doc(),
        &default_registry(),
        &ProjectOptions::default(),
        core.bundle_root(),
        &core.ara_live(),
    )
    .expect("the document bounces")
    .channels
}

#[test]
fn the_plugins_audition_reaches_the_preview_voice_while_stopped_and_a_bounce_never_has_it() {
    let (_t, mut core, clips, plugin) = session("audition", &["a.wav"]);
    let edit = edit_of(&core, clips[0]);
    let before = bounce(&core);
    assert!(!core.sink().preview_active(), "no voice before the editor");
    assert_eq!(core.ara_stats(&plugin).unwrap().monitors, 0);
    assert_eq!(
        bounce(&core),
        before,
        "a bounce starts no thread and changes nothing"
    );
    assert_eq!(core.ara_stats(&plugin).unwrap().monitors, 0);

    let mut editor = Editor::open(&mut core, &plugin);
    assert!(!core.is_playing());
    assert_eq!(core.ara_stats(&plugin).unwrap().voices, 0);
    // An edit with unity gain leaves the audio as it was; the plugin sounds its tick for it all
    // the same, because the song is stopped.
    editor.edit(&mut core, (100, 5_000), 1_000, false);
    until(
        &mut core,
        "the plugin's sound to take the preview voice",
        |c| c.ara_stats(&plugin).unwrap().voices > 0,
    );
    // The engine plays it: the interface outputs are not silent while nothing else sounds.
    let started = Instant::now();
    let mut peak = 0.0f32;
    while peak < 0.01 && started.elapsed() < BOUND {
        peak = engine_peak(&mut core, 480);
        frames(&mut core, 1);
    }
    assert!(peak >= 0.01, "the tick was not heard: {peak}");
    assert!(core.sink().preview_active(), "the voice is the plugin's");
    assert_eq!(
        core.ara_monitor_dropped(&plugin),
        0,
        "and all of it went in"
    );

    // A bounce made at that moment, and after the render landed, has none of it.
    assert_eq!(bounce(&core), before, "no audition in a bounce");
    rendered(&mut core, edit, 19_990);
    assert_eq!(bounce(&core), before, "unity gain: the same audio, no tick");
    editor.close(&mut core);
    assert!(!core.ara_monitor_running(&plugin));
    // The voice is let go of when the editor closes.
    until(&mut core, "the voice to be free", |c| {
        engine_peak(c, 64);
        !c.sink().preview_active()
    });
    // What was left in the stream fades out; then nothing more comes, and no second stream began.
    engine_peak(&mut core, 4_800);
    assert_eq!(engine_peak(&mut core, 4_800), 0.0, "and silence follows");
    assert_eq!(
        core.ara_stats(&plugin).unwrap().voices,
        1,
        "one stream carried it"
    );
}

#[test]
fn a_song_that_plays_is_heard_through_the_clips_and_not_through_the_plugins_preview() {
    let (_t, mut core, clips, plugin) = session("playing", &["a.wav"]);
    let _ = clips;
    let mut editor = Editor::open(&mut core, &plugin);
    core.transport_action(atomik_ui::TransportAction::Play);
    assert!(core.is_playing());
    editor.edit(&mut core, (100, 5_000), 1_000, false);
    frames(&mut core, 60);
    assert_eq!(
        core.ara_stats(&plugin).unwrap().voices,
        0,
        "no voice while it plays"
    );
    assert!(!core.sink().preview_active());
    core.transport_action(atomik_ui::TransportAction::Stop);
    editor.close(&mut core);
}

#[test]
fn another_preview_keeps_the_voice_and_the_plugin_takes_it_when_that_one_ends() {
    let (_t, mut core, clips, plugin) = session("newest", &["a.wav"]);
    let asset = audio_of(&core, clips[0]).asset;
    let mut editor = Editor::open(&mut core, &plugin);
    // The speaker tool owns the voice.
    core.audition_span(clips[0], &asset, (0, 19_000), false, 0.0);
    // The engine takes the stream with its next batch.
    engine_peak(&mut core, 480);
    assert!(core.sink().preview_active());
    editor.edit(&mut core, (100, 5_000), 1_000, false);
    until(&mut core, "the plugin to make sound", |c| {
        c.ara_monitor_sounding(&plugin)
    });
    frames(&mut core, 10);
    assert_eq!(
        core.ara_stats(&plugin).unwrap().voices,
        0,
        "the newest user wins: the speaker keeps it"
    );
    // The speaker lets go; the plugin's sound is still there to be heard.
    core.stop_audition();
    until(&mut core, "the plugin to take the voice back", |c| {
        engine_peak(c, 64);
        c.ara_stats(&plugin).unwrap().voices > 0
    });
    editor.close(&mut core);
}

// ------------------------------------------------------------------ the window

use atomik_plugin_host::{NativeParent, NullBackend, NullBehavior, NullPlugin, NullStats};
use atomik_plugin_sandbox::HostCommand;
use atomik_render::plugins::{PluginHost, PluginIsolation};
use atomik_ui::UiAction;
use atomik_ui::plugin_data::{PluginEditorHome, PluginSettingsAction};

fn owner() -> NativeParent {
    if cfg!(windows) {
        NativeParent::Win32(0xA11C_E000)
    } else if cfg!(target_os = "macos") {
        NativeParent::Cocoa(0xA11C_E000)
    } else {
        NativeParent::X11(0x00A1_1CE0)
    }
}

/// A core whose plugin backend is a null backend that takes ARA bindings (the plugin keeps the
/// roles and records what its editor renderer and view are told), with a plugin in its own
/// process whose editor is a window of that process, a scripted document, and one clip attached.
fn null_editor_core() -> (
    Tmp,
    AppCore<OfflineSink>,
    Arc<NullStats>,
    Vec<ClipId>,
    PluginRef,
    Shared,
) {
    let t = Tmp::new("window");
    let mut config = config(true, &[PKG_ARA]);
    let scanned = config
        .cache
        .files()
        .flat_map(|f| f.plugins.iter())
        .find(|p| p.ara.is_some())
        .expect("the ARA test plugin is scanned")
        .clone();
    let backend = NullBackend::new()
        .with_plugin(NullPlugin {
            path: PathBuf::from("null.vst3"),
            plugin: scanned.plugin,
            layout: scanned.layout,
            behavior: NullBehavior::Silent,
            latency: 0,
        })
        .with_ara();
    let stats = backend.stats();
    stats.set_external_editor(true);
    config.isolation = None;
    let mut core = AppCore::with_doc(OfflineSink::new(), empty_doc(), None);
    core.plugins.host = PluginHost::with_backends(
        PluginIsolation::Sandbox {
            command: HostCommand::new("atomik-plugin-host"),
            bounce: false,
        },
        vec![Box::new(backend)],
    );
    core.configure_plugins(config);
    core.set_plugin_editor_owner(Some(owner()));
    let clips = song(&mut core, &t, &["a.wav", "b.wav"]);
    let plugin = ara_plugin(&core);
    let s = script();
    s.borrow_mut().handles = true;
    script_documents(&mut core, vec![s.clone()]);
    attach(&mut core, &clips, &plugin);
    ready(&mut core, &plugin);
    (t, core, stats, clips, plugin, s)
}

#[test]
fn the_editor_of_a_plugin_in_its_own_process_opens_through_the_external_editor_owned_by_the_app() {
    let (_t, mut core, stats, clips, plugin, _s) = null_editor_core();
    assert!(core.ara_open_editor(AraEditorTarget::Clip(clips[1])));
    until(&mut core, "the editor to open", |c| {
        c.ara_editor_state(&plugin) == AraEditorState::Open
    });
    assert_eq!(stats.external_opens(), 1, "the plugin's own window");
    assert_eq!(
        core.take_plugin_window_requests(),
        vec![],
        "no window of the app is involved"
    );
    assert!(core.ara_monitor_running(&plugin));

    // The plugin's editor view was told the selection, its renderer the tracks.
    until(&mut core, "the plugin to be told", |_| {
        !stats.ara_scopes().is_empty() && !stats.ara_selections().is_empty()
    });
    assert_eq!(stats.ara_scopes()[0].len(), 2);
    let told = stats.ara_selections();
    let last = told.last().unwrap();
    assert_eq!((last.regions.len(), last.sequences.len()), (1, 0));
    assert_eq!(
        last.regions[0].0 as u64, clips[1].0,
        "the clip that was opened"
    );

    // The selection follows the arrangement: another clip, another selection.
    core.arrangement.set_selected_clips(&[clips[0], clips[1]]);
    until(&mut core, "the new selection to arrive", |c| {
        let _ = c;
        stats
            .ara_selections()
            .last()
            .is_some_and(|s| s.regions.len() == 2)
    });

    // Asking again raises the plugin's window.
    assert!(core.ara_open_editor(AraEditorTarget::Clip(clips[0])));
    until(&mut core, "the window to be raised", |_| {
        stats.external_opens() == 2
    });

    // The plugin closes its own window: the editor is over, the thread ends and the instance
    // waits.
    let id = core.ara_editor_instance(&plugin).expect("the instance");
    let slot = core.plugin_host().manager_ref().slot(id).unwrap();
    assert!(
        slot.messenger()
            .post(atomik_plugin_host::PluginMessage::GuiClosed)
    );
    until(&mut core, "the editor to close", |c| {
        c.ara_editor_state(&plugin) == AraEditorState::Closed && !c.ara_monitor_running(&plugin)
    });
    assert_eq!(stats.external_closes(), 1);
    assert_eq!(core.take_plugin_window_requests(), vec![]);
}

#[test]
fn closing_the_editor_from_the_app_closes_the_plugins_window_and_a_slow_plugin_is_waited_for() {
    let (_t, mut core, stats, clips, plugin, _s) = null_editor_core();
    // The plugin shows its own dialogs first: the editor is opening for a few polls.
    stats.set_external_editor_delay(5);
    assert!(core.ara_open_editor(AraEditorTarget::Clip(clips[0])));
    until(&mut core, "the window to be asked for", |c| {
        c.ara_editor_state(&plugin) == AraEditorState::Opening
    });
    assert_eq!(stats.external_opens(), 0, "not open yet");
    until(&mut core, "the editor to open", |c| {
        c.ara_editor_state(&plugin) == AraEditorState::Open
    });
    assert_eq!(stats.external_opens(), 1);
    core.ara_close_editor(&plugin);
    assert_eq!(stats.external_closes(), 1, "the plugin's window was closed");
    until(&mut core, "the thread to end", |c| {
        !c.ara_monitor_running(&plugin)
    });
    assert_eq!(core.ara_editor_state(&plugin), AraEditorState::Closed);
}

#[test]
fn where_the_dock_setting_is_on_the_editor_goes_into_the_app_windows_frame() {
    let (_t, mut core, stats, clips, plugin, _s) = null_editor_core();
    core.set_plugin_docking_available(true);
    core.handle_action(UiAction::PluginSettings(
        PluginSettingsAction::SetEditorHome(PluginEditorHome::InApp),
    ));
    assert!(core.ara_open_editor(AraEditorTarget::Clip(clips[0])));
    let mut requests = Vec::new();
    until(&mut core, "the frame to be asked for", |c| {
        requests.extend(c.take_plugin_dock_requests());
        !requests.is_empty()
    });
    let [DockRequest::Create { device, .. }] = &requests[..] else {
        panic!("{requests:?}")
    };
    assert_eq!(
        stats.external_opens(),
        0,
        "nothing opens before the frame exists"
    );
    // The platform made the frame: the plugin's process opens its editor inside it.
    core.plugin_dock_created(device, owner());
    assert_eq!(stats.embedded_opens(), 1);
    until(&mut core, "the editor to be open", |c| {
        c.ara_editor_state(&plugin) == AraEditorState::Open
    });
    // Closing takes the frame away.
    core.ara_close_editor(&plugin);
    assert!(
        core.take_plugin_dock_requests()
            .contains(&DockRequest::Close {
                device: device.clone()
            })
    );
}

#[test]
fn a_crash_of_the_plugins_process_ends_the_editor_with_its_window_thread_and_instance() {
    let (_t, mut core, stats, clips, plugin, s) = null_editor_core();
    assert!(core.ara_open_editor(AraEditorTarget::Clip(clips[0])));
    until(&mut core, "the editor to open", |c| {
        c.ara_editor_state(&plugin) == AraEditorState::Open && c.ara_monitor_running(&plugin)
    });
    assert_eq!(stats.created(), 1, "the editor instance");

    // The process ends: the session is crashed, the editor goes with it, and its instance is let
    // go of before the document is.
    s.borrow_mut().lost = Some("the process ended".to_string());
    until(&mut core, "the session to crash", |c| {
        matches!(
            c.ara_session_state(&plugin),
            Some(AraSessionState::Crashed(_))
        )
    });
    assert!(!core.ara_monitor_running(&plugin));
    assert!(core.ara_editor_instance(&plugin).is_none());
    assert_eq!(core.ara_editor_state(&plugin), AraEditorState::Closed);
    assert_eq!(stats.destroyed(), 1, "no instance of the plugin is left");
    // The window is gone with it: asking for the editor of a crashed session says why it cannot.
    assert!(!core.ara_open_editor(AraEditorTarget::Clip(clips[0])));
    assert!(
        core.last_rejection()
            .is_some_and(|r| r.contains("the process ended"))
    );
}

#[test]
fn the_editor_view_is_kept_when_the_editor_closes_and_the_next_editor_opens_with_it() {
    let (t, mut core, clips, plugin) = session("view", &["a.wav"]);
    assert!(
        core.doc()
            .ara
            .session(&plugin)
            .unwrap()
            .view_state
            .is_none(),
        "nothing before the editor was open"
    );
    assert!(core.ara_open_editor(AraEditorTarget::Clip(clips[0])));
    until(&mut core, "the editor to run", |c| {
        c.ara_monitor_running(&plugin)
    });
    core.ara_close_editor(&plugin);
    until(&mut core, "the thread to end", |c| {
        !c.ara_monitor_running(&plugin)
    });
    let view = core
        .doc()
        .ara
        .session(&plugin)
        .unwrap()
        .view_state
        .clone()
        .expect("the view went into the project");
    assert!(!view.0.is_empty());

    // Saved with the archive, it comes back with the project and the next editor opens with it.
    let file = save_as(&mut core, &t.path("song.atomik"));
    let again = core.doc().ara.session(&plugin).unwrap().view_state.clone();
    assert_eq!(again, Some(view.clone()), "a save keeps it");
    drop(core);
    let mut with = ara_core();
    with.open(&file).unwrap();
    with.wait_background();
    ready(&mut with, &plugin);
    assert_eq!(
        with.doc().ara.session(&plugin).unwrap().view_state,
        Some(view)
    );
    assert!(with.ara_open_editor(AraEditorTarget::Clip(clips[0])));
    until(&mut with, "the editor to open with its view", |c| {
        c.ara_editor_state(&plugin) == AraEditorState::Open
    });
    with.ara_close_editor(&plugin);
    until(&mut with, "the thread to end", |c| {
        !c.ara_monitor_running(&plugin)
    });
}
