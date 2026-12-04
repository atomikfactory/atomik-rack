//! The browser index and the palette in the app core: All Locations, the incremental walk, the
//! saved index of an unreachable drive, the cached waveform, hidden devices, MIDI file previews
//! and the drop placement. Fixtures are generated files in temporary folders.

use super::browser::ViewCall;
use super::*;
use crate::browser_index::{SharedIndex, walk_files};
use crate::browser_workers::detail_with_index;
use crate::import_warp::ImportPlacement;
use crate::sink::{RecordingSink, SinkCall};
use atomik_audio_file::{AudioData, write_wav_f32};
use atomik_library::{FileKind, FileRow, LibrarySection, device_type_of};
use atomik_model::empty_doc;
use atomik_ui::kurbo::Rect;
use atomik_ui::{BrowseAction, ImportTarget, Place};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

struct Tmp(PathBuf);

impl Tmp {
    fn new(tag: &str) -> Self {
        static N: AtomicU64 = AtomicU64::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("atomik-app-index-{tag}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.0.join(rel)
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn wav(path: &Path, frames: usize) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let data: Vec<f32> = (0..frames).map(|i| (i as f32 * 0.05).sin() * 0.5).collect();
    write_wav_f32(path, &AudioData::new(48_000, vec![data]).unwrap()).unwrap();
}

/// A format 0 MIDI file with one half-second note (middle C, 120 BPM).
fn midi_bytes() -> Vec<u8> {
    let mut b = Vec::new();
    b.extend(*b"MThd");
    b.extend([0, 0, 0, 6, 0, 0, 0, 1, 0x01, 0xE0]);
    b.extend(*b"MTrk");
    b.extend([0, 0, 0, 20]);
    b.extend([0, 0xFF, 0x51, 3, 0x07, 0xA1, 0x20]);
    b.extend([0, 0x90, 60, 100]);
    b.extend([0x83, 0x60, 0x80, 60, 64]);
    b.extend([0, 0xFF, 0x2F, 0]);
    b
}

fn core() -> AppCore<RecordingSink> {
    let mut c = AppCore::with_doc(RecordingSink::new(), empty_doc(), None);
    c.file_browser_mut()
        .set_bounds(Rect::new(0.0, 0.0, 300.0, 600.0));
    c
}

/// A core with the library file in `cfg` and the library folder `lib` (both temporary).
fn core_in(cfg: &Tmp, lib: &Path) -> AppCore<RecordingSink> {
    let mut c = core();
    c.set_library_path(Some(cfg.path("config/library.json")));
    c.set_library_root(Some(lib.to_path_buf()));
    c
}

fn wait_browser<S: EngineSink>(c: &mut AppCore<S>) {
    for _ in 0..3_000 {
        c.frame();
        if !c.browser_busy() {
            c.frame();
            return;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    panic!("the browser stayed busy");
}

fn rows(c: &AppCore<impl EngineSink>) -> Vec<FileRow> {
    let mut out = Vec::new();
    for call in &c.browser.trace {
        match call {
            ViewCall::SetRows(r) => out.clone_from(r),
            ViewCall::AppendRows(r) => out.extend(r.iter().cloned()),
            _ => {}
        }
    }
    out
}

fn names(c: &AppCore<impl EngineSink>) -> Vec<String> {
    let mut n: Vec<String> = rows(c).into_iter().map(|r| r.name).collect();
    n.sort();
    n
}

fn show_all(c: &mut AppCore<RecordingSink>) {
    c.browse(BrowseAction::Show(Place::AllLocations));
    wait_browser(c);
}

/// `lib/{kick.wav, riff.mid, notes.txt, deep/snare.wav}` and `other/hat.wav`.
fn fixtures() -> (Tmp, Tmp) {
    let lib = Tmp::new("lib");
    wav(&lib.path("kick.wav"), 4_800);
    std::fs::write(lib.path("riff.mid"), midi_bytes()).unwrap();
    std::fs::write(lib.path("notes.txt"), "no").unwrap();
    wav(&lib.path("deep/snare.wav"), 4_800);
    let other = Tmp::new("other");
    wav(&other.path("hat.wav"), 4_800);
    (lib, other)
}

// ------------------------------------------------------------------------------ All Locations

#[test]
fn all_locations_lists_the_files_of_every_followed_location_at_once() {
    let (lib, other) = fixtures();
    let cfg = Tmp::new("cfg");
    let mut c = core_in(&cfg, &lib.0);
    c.browse(BrowseAction::AddPlace(other.0.clone()));
    show_all(&mut c);
    assert_eq!(
        names(&c),
        ["hat.wav", "kick.wav", "riff.mid", "snare.wav"],
        "the library folder and the bookmark, nested folders too, no text file"
    );
    assert_eq!(c.file_browser().location(), Some(&Place::AllLocations));
    let riff = rows(&c).into_iter().find(|r| r.name == "riff.mid").unwrap();
    assert_eq!(riff.kind, FileKind::Midi, "MIDI files have their own rows");
}

#[test]
fn the_index_is_saved_and_a_new_session_lists_it_before_the_walk() {
    let (lib, other) = fixtures();
    let cfg = Tmp::new("saved");
    let mut c = core_in(&cfg, &lib.0);
    c.browse(BrowseAction::AddPlace(other.0.clone()));
    wait_browser(&mut c);
    show_all(&mut c);
    assert!(cfg.path("config/browser-index.json").is_file());
    drop(c);

    let mut again = core_in(&cfg, &lib.0);
    again.browse(BrowseAction::AddPlace(other.0.clone()));
    wait_browser(&mut again);
    show_all(&mut again);
    assert_eq!(names(&again).len(), 4);
    let index = again.index_snapshot().expect("the index is loaded");
    assert!(
        index
            .rows()
            .any(|r| r.name == "kick.wav" && r.info.is_some()),
        "the header read in the first session is kept"
    );
}

#[test]
fn a_walk_is_incremental_and_refresh_picks_up_changes() {
    let (lib, _other) = fixtures();
    let cfg = Tmp::new("incr");
    let mut c = core_in(&cfg, &lib.0);
    show_all(&mut c);
    assert_eq!(names(&c), ["kick.wav", "riff.mid", "snare.wav"]);
    wav(&lib.path("new.wav"), 480);
    std::fs::remove_file(lib.path("kick.wav")).unwrap();
    c.browse(BrowseAction::Refresh);
    wait_browser(&mut c);
    assert_eq!(names(&c), ["new.wav", "riff.mid", "snare.wav"]);
}

#[test]
fn an_unreachable_location_keeps_its_files_and_is_reported() {
    let (lib, other) = fixtures();
    let cfg = Tmp::new("drive");
    let mut c = core_in(&cfg, &lib.0);
    c.browse(BrowseAction::AddPlace(other.0.clone()));
    wait_browser(&mut c);
    show_all(&mut c);
    drop(c);
    // The drive is unplugged.
    std::fs::remove_dir_all(&other.0).unwrap();

    let mut again = core_in(&cfg, &lib.0);
    again.browse(BrowseAction::AddPlace(other.0.clone()));
    wait_browser(&mut again);
    show_all(&mut again);
    assert!(
        names(&again).contains(&"hat.wav".to_owned()),
        "the indexed file stays listed: {:?}",
        names(&again)
    );
    let said = again.last_rejection().unwrap_or_default();
    assert!(said.contains("cannot reach"), "{said}");
    // Nothing broke: the rest of the index is intact.
    assert_eq!(names(&again).len(), 4);
}

#[test]
fn dropping_a_bookmark_forgets_its_files() {
    let (lib, other) = fixtures();
    let cfg = Tmp::new("forget");
    let mut c = core_in(&cfg, &lib.0);
    c.browse(BrowseAction::AddPlace(other.0.clone()));
    wait_browser(&mut c);
    show_all(&mut c);
    assert!(names(&c).contains(&"hat.wav".to_owned()));
    c.browse(BrowseAction::RemovePlace(other.0.clone()));
    wait_browser(&mut c);
    show_all(&mut c);
    assert!(!names(&c).contains(&"hat.wav".to_owned()));
}

#[test]
fn the_ui_thread_only_submits_the_walk_and_reads_answers() {
    // The walk runs on the index thread: showing the place returns before anything is listed,
    // and the job is counted as in flight until its answer is applied.
    let (lib, _other) = fixtures();
    let cfg = Tmp::new("async");
    let mut c = core_in(&cfg, &lib.0);
    c.browse(BrowseAction::Show(Place::AllLocations));
    assert!(c.browser_busy());
    wait_browser(&mut c);
    assert!(!c.browser_busy());
    assert_eq!(names(&c).len(), 3);
}

#[test]
fn the_walk_lists_rows_the_browser_lists_and_stops_when_cancelled() {
    let (lib, _other) = fixtures();
    std::fs::write(lib.path(".hidden.wav"), b"x").unwrap();
    let walked = walk_files(&lib.0, &|| false);
    assert!(walked.complete);
    let mut found: Vec<String> = walked
        .files
        .iter()
        .map(|f| f.path.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    found.sort();
    assert_eq!(found, ["kick.wav", "riff.mid", "snare.wav"], "no dot names");
    assert!(walked.files.iter().all(|f| f.size > 0 && f.mtime > 0));
    let cancelled = walk_files(&lib.0, &|| true);
    assert!(!cancelled.complete && cancelled.files.is_empty());
    let none = walk_files(&lib.path("missing"), &|| false);
    assert!(none.files.is_empty());
}

// ------------------------------------------------------------------------- preview waveform

#[test]
fn a_waveform_is_kept_in_the_index_and_served_from_it() {
    let (lib, _other) = fixtures();
    let shared = SharedIndex::new();
    let walked = walk_files(&lib.0, &|| false);
    {
        let mut index = shared.lock().unwrap();
        index.set_roots(std::slice::from_ref(&lib.0));
        index.apply_listing(&lib.0, &walked.files);
    }
    let file = lib.path("kick.wav");
    let first = detail_with_index(&shared, &file);
    assert!(
        first.2.len() > atomik_library::WAVE_COLUMNS,
        "decoded: {}",
        first.2.len()
    );
    assert!(shared.lock().unwrap().has_wave(&file), "and kept");
    let again = detail_with_index(&shared, &file);
    assert_eq!(
        again.2.len(),
        atomik_library::WAVE_COLUMNS,
        "the second picture comes from the index"
    );
    // A file that is not in the index is decoded every time and cached nowhere.
    let outside = Tmp::new("outside");
    wav(&outside.path("x.wav"), 4_800);
    let read = detail_with_index(&shared, &outside.path("x.wav"));
    assert!(!read.2.is_empty());
    assert!(!shared.lock().unwrap().has_wave(&outside.path("x.wav")));
}

// ------------------------------------------------------------------------------- the palette

fn device_ids(c: &AppCore<impl EngineSink>) -> Vec<String> {
    rows(c)
        .iter()
        .filter_map(|r| device_type_of(&r.path).map(str::to_owned))
        .collect()
}

fn show_devices(c: &mut AppCore<RecordingSink>) {
    c.browse(BrowseAction::Show(Place::Library(LibrarySection::Devices)));
    wait_browser(c);
}

#[test]
fn a_hidden_device_leaves_the_list_and_comes_back_with_show_hidden() {
    let cfg = Tmp::new("palette");
    let lib = Tmp::new("palette-lib");
    let mut c = core_in(&cfg, &lib.0);
    show_devices(&mut c);
    let all = device_ids(&c);
    assert!(all.len() > 3);
    let victim = all[0].clone();
    let path = atomik_library::device_uri(&victim);
    c.browse(BrowseAction::HideDevices {
        paths: vec![path.clone()],
        hide: true,
    });
    wait_browser(&mut c);
    let now = device_ids(&c);
    assert_eq!(now.len(), all.len() - 1);
    assert!(!now.contains(&victim));
    assert!(c.hidden_devices().contains(&victim));

    c.browse(BrowseAction::ShowHiddenDevices(true));
    wait_browser(&mut c);
    assert_eq!(device_ids(&c).len(), all.len(), "listed again, to unhide");

    c.browse(BrowseAction::ShowHiddenDevices(false));
    c.browse(BrowseAction::HideDevices {
        paths: vec![path, PathBuf::from("/not/a/device.wav")],
        hide: false,
    });
    wait_browser(&mut c);
    assert_eq!(device_ids(&c).len(), all.len());
    assert!(c.hidden_devices().is_empty());
}

#[test]
fn hidden_devices_are_saved_in_the_app_data_folder_and_load_back() {
    let cfg = Tmp::new("palette-saved");
    let lib = Tmp::new("palette-saved-lib");
    let mut c = core_in(&cfg, &lib.0);
    c.browse(BrowseAction::HideDevices {
        paths: vec![atomik_library::device_uri("atomik.eq")],
        hide: true,
    });
    c.flush_library();
    let file = cfg.path("config/device-palette.json");
    assert!(file.is_file());
    drop(c);

    let mut again = core_in(&cfg, &lib.0);
    assert!(again.hidden_devices().contains("atomik.eq"));
    show_devices(&mut again);
    assert!(!device_ids(&again).contains(&"atomik.eq".to_owned()));
}

#[test]
fn a_palette_file_that_cannot_be_used_is_left_alone() {
    let cfg = Tmp::new("palette-bad");
    let lib = Tmp::new("palette-bad-lib");
    std::fs::create_dir_all(cfg.path("config")).unwrap();
    let file = cfg.path("config/device-palette.json");
    std::fs::write(&file, r#"{"version": 9}"#).unwrap();
    let mut c = core_in(&cfg, &lib.0);
    assert!(c.last_rejection().unwrap().contains("device palette"));
    c.browse(BrowseAction::HideDevices {
        paths: vec![atomik_library::device_uri("atomik.eq")],
        hide: true,
    });
    c.flush_library();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), r#"{"version": 9}"#);
}

#[test]
fn the_racks_device_browser_leaves_out_hidden_devices() {
    let cfg = Tmp::new("palette-rack");
    let lib = Tmp::new("palette-rack-lib");
    let mut c = core_in(&cfg, &lib.0);
    let registry = default_registry();
    let before = c.view.browser().rows(&registry).len();
    c.browse(BrowseAction::HideDevices {
        paths: vec![atomik_library::device_uri("atomik.eq")],
        hide: true,
    });
    let rows_now = c.view.browser().rows(&registry);
    assert_eq!(rows_now.len(), before - 1);
    assert!(rows_now.iter().all(|d| d.type_id != "atomik.eq"));
    c.browse(BrowseAction::ShowHiddenDevices(true));
    assert_eq!(c.view.browser().rows(&registry).len(), before);
}

// ----------------------------------------------------------------------------- plugins in the palette

use crate::plugin_test_support::{GAIN, PKG, SYNTH, config as plugin_config};

fn plugin_core_in(cfg: &Tmp, lib: &Path) -> AppCore<RecordingSink> {
    let mut c = core_in(cfg, lib);
    c.configure_plugins(plugin_config(true, &[PKG]));
    c
}

fn last_places(c: &AppCore<impl EngineSink>) -> atomik_ui::PlacesData {
    c.browser
        .trace
        .iter()
        .rev()
        .find_map(|t| match t {
            ViewCall::SetPlaces(p) => Some(p.clone()),
            _ => None,
        })
        .expect("places were set")
}

fn row_of(c: &AppCore<impl EngineSink>, id: &str) -> Option<FileRow> {
    rows(c)
        .into_iter()
        .find(|r| device_type_of(&r.path) == Some(id))
}

#[test]
fn the_devices_section_lists_the_installed_plugins_by_their_id() {
    let cfg = Tmp::new("palette-plugins");
    let lib = Tmp::new("palette-plugins-lib");
    let mut c = plugin_core_in(&cfg, &lib.0);
    show_devices(&mut c);
    let ids = device_ids(&c);
    assert!(
        ids.contains(&SYNTH.to_owned()) && ids.contains(&GAIN.to_owned()),
        "{ids:?}"
    );
    assert!(
        ids.contains(&"atomik.eq".to_owned()),
        "the built-in devices stay"
    );
    let row = row_of(&c, SYNTH).unwrap();
    assert_eq!(row.kind, FileKind::Device);
    assert_eq!(row.item.as_ref().unwrap().category, "INSTRUMENT PLUGIN");
}

#[test]
fn a_plugin_is_hidden_starred_and_tagged_like_a_built_in_device() {
    let cfg = Tmp::new("palette-plugin-marks");
    let lib = Tmp::new("palette-plugin-marks-lib");
    let mut c = plugin_core_in(&cfg, &lib.0);
    show_devices(&mut c);
    let synth = atomik_library::device_uri(SYNTH);
    let gain = atomik_library::device_uri(GAIN);

    c.browse(BrowseAction::ToggleFavorite(vec![synth.clone()]));
    c.browse(BrowseAction::AddTag {
        paths: vec![synth.clone(), gain.clone()],
        tag: "Warm".into(),
    });
    wait_browser(&mut c);
    // The marks are the Plugin Manager's: one star and one set of tags per plugin id.
    assert!(c.plugins_user().is_favourite(SYNTH));
    assert_eq!(c.plugins_user().tags_of(GAIN), ["Warm"]);
    show_devices(&mut c);
    let row = row_of(&c, SYNTH).unwrap();
    assert!(row.favorite && row.tags == ["Warm"]);
    assert!(!row_of(&c, GAIN).unwrap().favorite);
    // The Favourites and the tag place list them (with the places' counts).
    c.browse(BrowseAction::Show(Place::Favorites));
    wait_browser(&mut c);
    assert_eq!(device_ids(&c), [SYNTH]);
    c.browse(BrowseAction::Show(Place::Tag("Warm".into())));
    wait_browser(&mut c);
    assert_eq!(device_ids(&c).len(), 2);
    assert_eq!(last_places(&c).favorites, 1);
    assert_eq!(last_places(&c).tags, [("Warm".to_owned(), 2)]);

    // Hiding keeps it out of the list and out of the rack's browser; Show Hidden brings it back.
    c.browse(BrowseAction::HideDevices {
        paths: vec![synth.clone()],
        hide: true,
    });
    assert!(c.hidden_devices().contains(SYNTH));
    show_devices(&mut c);
    assert!(row_of(&c, SYNTH).is_none() && row_of(&c, GAIN).is_some());
    let registry = default_registry();
    let listed = |c: &AppCore<RecordingSink>| {
        c.view
            .browser()
            .list(&registry)
            .iter()
            .filter_map(|r| match r {
                atomik_ui::browser::BrowserRow::Plugin(n) => Some(*n),
                _ => None,
            })
            .collect::<std::collections::BTreeSet<_>>()
            .len()
    };
    c.frame();
    let shown = listed(&c);
    c.browse(BrowseAction::ShowHiddenDevices(true));
    assert_eq!(listed(&c), shown + 1);
    c.browse(BrowseAction::ShowHiddenDevices(false));
    assert_eq!(listed(&c), shown);

    // Removing a tag and the star works from the same rows.
    c.browse(BrowseAction::RemoveTag {
        paths: vec![gain],
        tag: "warm".into(),
    });
    c.browse(BrowseAction::ToggleFavorite(vec![synth]));
    assert!(c.plugins_user().tags_of(GAIN).is_empty());
    assert!(!c.plugins_user().is_favourite(SYNTH));
}

#[test]
fn a_built_in_device_is_starred_and_tagged_in_the_palette_and_leads_the_racks_browser() {
    let cfg = Tmp::new("palette-built-in-marks");
    let lib = Tmp::new("palette-built-in-marks-lib");
    let mut c = core_in(&cfg, &lib.0);
    show_devices(&mut c);
    let registry = default_registry();
    let last = c.view.browser().rows(&registry)[1].type_id.to_owned();
    assert!(device_ids(&c).contains(&last));
    let uri = atomik_library::device_uri(&last);
    let first_rack_row =
        |c: &AppCore<RecordingSink>| c.view.browser().rows(&registry)[0].type_id.to_owned();
    assert_ne!(first_rack_row(&c), last);

    // The star: the row, the Favourites place and the rack's device browser all show it.
    c.browse(BrowseAction::ToggleFavorite(vec![uri.clone()]));
    wait_browser(&mut c);
    show_devices(&mut c);
    assert!(row_of(&c, &last).unwrap().favorite);
    c.browse(BrowseAction::Show(Place::Favorites));
    wait_browser(&mut c);
    assert_eq!(device_ids(&c), std::slice::from_ref(&last));
    assert_eq!(last_places(&c).favorites, 1);
    assert_eq!(first_rack_row(&c), last, "a star leads the group");

    // A tag lists it in its place.
    c.browse(BrowseAction::AddTag {
        paths: vec![uri.clone()],
        tag: "Mine".into(),
    });
    wait_browser(&mut c);
    c.browse(BrowseAction::Show(Place::Tag("Mine".into())));
    wait_browser(&mut c);
    assert_eq!(device_ids(&c), std::slice::from_ref(&last));

    // Taking the star off puts it back in its place.
    c.browse(BrowseAction::ToggleFavorite(vec![uri]));
    assert_ne!(first_rack_row(&c), last);
}

#[test]
fn a_hidden_plugin_stays_hidden_after_a_rescan_and_across_sessions() {
    let cfg = Tmp::new("palette-plugin-rescan");
    let lib = Tmp::new("palette-plugin-rescan-lib");
    let mut c = plugin_core_in(&cfg, &lib.0);
    c.browse(BrowseAction::HideDevices {
        paths: vec![atomik_library::device_uri(SYNTH)],
        hide: true,
    });
    c.flush_library();
    // A rescan replaces the catalog; the choice is keyed by the plugin id, not by the entry.
    c.configure_plugins(plugin_config(true, &[PKG]));
    show_devices(&mut c);
    assert!(row_of(&c, SYNTH).is_none());
    assert!(row_of(&c, GAIN).is_some());
    drop(c);
    let mut again = plugin_core_in(&cfg, &lib.0);
    assert!(again.hidden_devices().contains(SYNTH));
    show_devices(&mut again);
    assert!(row_of(&again, SYNTH).is_none());
}

#[test]
fn a_disabled_plugin_is_not_offered_and_a_plugin_row_adds_the_device() {
    let cfg = Tmp::new("palette-plugin-add");
    let lib = Tmp::new("palette-plugin-add-lib");
    let mut c = plugin_core_in(&cfg, &lib.0);
    c.frame();
    c.load_library_item(&atomik_library::device_uri(SYNTH), LoadTarget::Default);
    c.wait_plugins();
    let added: Vec<String> = c
        .doc()
        .plugin_devices()
        .into_iter()
        .filter_map(|(_, d)| Some(d.plugin.as_ref()?.type_id()))
        .collect();
    assert_eq!(added, [SYNTH], "{:?}", c.last_rejection());

    let mut disabled = c.plugins_user().clone();
    disabled.set_disabled(GAIN, true);
    c.set_plugins_user(disabled);
    show_devices(&mut c);
    assert!(
        row_of(&c, GAIN).is_none(),
        "Disable stays the Plugin Manager's own switch"
    );
    assert!(row_of(&c, SYNTH).is_some());
}

// ----------------------------------------------------------------------------- MIDI previews

fn preview_calls(c: &AppCore<RecordingSink>) -> Vec<SinkCall> {
    c.sink()
        .calls
        .iter()
        .filter(|call| matches!(call, SinkCall::PreviewStart { .. } | SinkCall::PreviewStop))
        .cloned()
        .collect()
}

#[test]
fn a_midi_file_previews_its_notes_and_a_file_without_notes_says_so() {
    let lib = Tmp::new("midi-preview");
    std::fs::write(lib.path("riff.mid"), midi_bytes()).unwrap();
    let mut empty = midi_bytes();
    // Turn the note on into a controller change: the file has no notes any more.
    let at = empty.iter().position(|b| *b == 0x90).unwrap();
    empty[at] = 0xB0;
    std::fs::write(lib.path("empty.mid"), empty).unwrap();
    std::fs::write(lib.path("broken.mid"), b"MThd").unwrap();
    let mut c = core();
    c.browse(BrowseAction::Preview(lib.path("riff.mid")));
    for _ in 0..500 {
        c.frame();
        if !preview_calls(&c).is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(
        matches!(preview_calls(&c)[..], [SinkCall::PreviewStart { .. }, ..]),
        "{:?}",
        c.last_rejection()
    );
    c.browse(BrowseAction::StopPreview);

    c.browse(BrowseAction::Preview(lib.path("empty.mid")));
    assert!(c.last_rejection().unwrap().contains("no notes"));
    c.browse(BrowseAction::Preview(lib.path("broken.mid")));
    assert!(c.last_rejection().unwrap().contains("cannot be read"));
}

// ----------------------------------------------------------------------------- drop placement

#[test]
fn the_drop_placement_decides_where_dropped_audio_starts() {
    assert_eq!(ImportPlacement::default(), ImportPlacement::Drop);
    assert_eq!(ImportPlacement::Drop.tick(960, 480), 960);
    assert_eq!(ImportPlacement::Playhead.tick(960, 480), 480);
    assert_eq!(ImportPlacement::Start.tick(960, 480), 0);
    for m in ImportPlacement::ALL {
        assert_eq!(ImportPlacement::from_id(m.id()), Some(m));
    }
    assert_eq!(ImportPlacement::Start.next(), ImportPlacement::Drop);
    assert_eq!(ImportPlacement::from_id("nope"), None);

    let t = Tmp::new("placement");
    let file = t.path("a.wav");
    wav(&file, 4_800);
    let start_of = |placement: ImportPlacement| -> i64 {
        let mut c = core();
        c.set_warp_imports(crate::import_warp::WarpImports::Off);
        c.set_import_placement(placement);
        assert_eq!(c.import_placement(), placement);
        c.handle_action(atomik_ui::UiAction::ImportAudio {
            paths: vec![file.clone()],
            target: ImportTarget::NewTracks,
            tick: 3 * atomik_core::PPQ,
        });
        c.wait_background();
        c.doc()
            .song
            .tracks
            .iter()
            .flat_map(|t| t.lanes.iter().flat_map(|l| l.clips.iter()))
            .map(|clip| clip.start)
            .next()
            .expect("a clip was placed")
    };
    assert_eq!(start_of(ImportPlacement::Drop), 3 * atomik_core::PPQ);
    assert_eq!(start_of(ImportPlacement::Start), 0);
    assert_eq!(
        start_of(ImportPlacement::Playhead),
        0,
        "the playhead is at 0"
    );
}

// ----------------------------------------------------------------------------- undo history note

#[test]
fn the_first_trim_of_the_undo_history_says_so_once_per_session() {
    use atomik_model::Command;
    let mut c = core();
    c.document.set_undo_limits(2, usize::MAX);
    c.apply_command(Command::SetMasterTune(1.0)).unwrap();
    c.apply_command(Command::SetMasterTune(2.0)).unwrap();
    c.frame();
    assert_eq!(c.last_rejection(), None, "nothing was dropped yet");
    c.apply_command(Command::SetMasterTune(3.0)).unwrap();
    c.frame();
    assert_eq!(
        c.last_rejection(),
        Some("Older undo steps were dropped to keep memory in check")
    );
    c.rejection = None;
    c.apply_command(Command::SetMasterTune(4.0)).unwrap();
    c.apply_command(Command::SetMasterTune(5.0)).unwrap();
    c.frame();
    assert_eq!(
        c.last_rejection(),
        None,
        "once per session, not on every drop"
    );
}
