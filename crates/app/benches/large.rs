//! The interactive side of a big producer project (`producer_song_doc`: 64 tracks in 4 folders,
//! about 1,500 clips, 40,000 notes, two inserts on every channel, 8 FX returns), headless, at a
//! 1920 x 1080 window: one edit with the view sync that follows it (`edit/large/move-clip+sync`)
//! and a frame of the arrangement, the console and the rack painted into a recording canvas
//! (`ui/large/arrangement-paint`, `ui/large/console-paint`, `ui/large/rack-paint`; the
//! arrangement and the console row are a scrolling frame, which no cache can serve, the rack
//! row is a frame after a change of the document). Run: `cargo bench -p atomik-app --bench large`;
//! a filter argument selects rows (`-- ui/large/console`). `ATOMIK_BENCH_ONCE` runs each row once.
#![allow(
    clippy::disallowed_methods,
    reason = "wall-clock timing is the point of a benchmark"
)]

use atomik_app::AppCore;
use atomik_app::app_core::Pane;
use atomik_app::commands::AppCommand;
use atomik_app::session::{LiveSession, NullBackend};
use atomik_app::settings::AudioSettings;
use atomik_app::shell::{Shell, ShellOptions};
use atomik_model::stress::producer_song_doc;
use atomik_model::{ClipId, Command, SongCommand};
use atomik_testkit::bench::{Recorder, SAMPLES, once_mode, time_once};
use atomik_ui::kurbo::Size;
use atomik_ui::{DisplayList, UiEvent};
use criterion::Criterion;
use std::time::Duration;

type Case = (String, Box<dyn FnMut() -> usize>);

fn shell() -> Shell<NullBackend> {
    let session = LiveSession::new(NullBackend, AudioSettings::default(), false);
    let mut s = Shell::new(
        AppCore::new(session),
        ShellOptions {
            os: Some(atomik_ui::keymap::Os::Windows),
            profile: None,
            in_window_menu: true,
            settings_path: None,
            ui_state_path: None,
            library_path: None,
            library_root: None,
        },
    );
    s.handle(&UiEvent::ScaleChanged(1.0));
    s.handle(&UiEvent::Resize(Size::new(1920.0, 1080.0)));
    let mut reg = atomik_device_sdk::Registry::new();
    atomik_devices::register_all(&mut reg).expect("built-in devices register");
    s.core_mut().open_doc(producer_song_doc(&reg, 1));
    s.frame_at(0.0);
    s
}

fn main() {
    let mut all: Vec<Case> = Vec::new();
    {
        let mut s = shell();
        let id = s
            .core()
            .document()
            .doc()
            .song
            .tracks
            .first()
            .and_then(|t| t.lanes.first())
            .and_then(|l| l.clips.first())
            .map(|c| (c.id, c.length))
            .expect("the first track has a clip");
        let mut n = 0i64;
        all.push((
            "edit/large/move-clip+sync".into(),
            Box::new(move || {
                n += 1;
                let applied =
                    s.core_mut()
                        .apply_command(Command::Song(SongCommand::SetClipGeometry {
                            id: id.0,
                            start: 1_920 * 64 * (1 + n % 2),
                            length: id.1,
                            offset: 0,
                            loop_length: None,
                            muted: false,
                            merge: None,
                        }));
                usize::from(applied.is_ok())
            }),
        ));
    }
    {
        let mut s = shell();
        let mut n = 0u32;
        all.push((
            "ui/large/arrangement-paint".into(),
            Box::new(move || {
                n += 1;
                s.core_mut()
                    .arrangement_mut()
                    .set_scroll_ticks(f64::from(n % 64) * 480.0);
                let mut list = DisplayList::new();
                s.core_mut().paint_pane(Pane::Arrangement, &mut list);
                list.len()
            }),
        ));
    }
    {
        let mut s = shell();
        let _ = s.execute(AppCommand::ToggleConsole);
        s.frame_at(0.1);
        let mut n = 0u32;
        all.push((
            "ui/large/console-paint".into(),
            Box::new(move || {
                n += 1;
                s.core_mut()
                    .console_mut()
                    .set_scroll_x(f64::from(n % 64) * 8.0);
                let mut list = DisplayList::new();
                s.core_mut().paint_pane(Pane::Console, &mut list);
                list.len()
            }),
        ));
    }
    {
        let mut s = shell();
        let mut n = 0u32;
        all.push((
            "ui/large/rack-paint".into(),
            Box::new(move || {
                n += 1;
                s.core_mut().view_mut().set_scroll(f64::from(n % 64) * 8.0);
                let mut list = DisplayList::new();
                s.core_mut().paint_pane(Pane::Rack, &mut list);
                list.len()
            }),
        ));
    }
    if once_mode() {
        for (name, f) in &mut all {
            println!("{name}: once {:.6} s", time_once(f));
        }
        return;
    }
    let mut c = Criterion::default()
        .sample_size(SAMPLES)
        .warm_up_time(Duration::from_millis(100))
        .measurement_time(Duration::from_millis(500))
        .configure_from_args();
    for (name, f) in &mut all {
        let rec = Recorder::new();
        c.bench_function(name, |b| b.iter_custom(rec.runner(&mut *f)));
        rec.report(name);
    }
    c.final_summary();
}
