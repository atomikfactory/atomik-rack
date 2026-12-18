//! The factory library in the app core: its own root in the browser, the marks of its manifest,
//! read-only items, and (the content test) every shipped patch loads, renders and stays bounded.

use super::browser::ViewCall;
use super::*;
use crate::factory::{Factory, MANIFEST};
use crate::sink::RecordingSink;
use atomik_library::{FileRow, LibrarySection};
use atomik_model::empty_doc;
use atomik_ui::kurbo::Rect;
use atomik_ui::{BrowseAction, Place};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

struct Tmp(PathBuf);

impl Tmp {
    fn new(tag: &str) -> Self {
        static N: AtomicU64 = AtomicU64::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "atomik-app-factory-core-{tag}-{}-{n}",
            std::process::id()
        ));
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

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// `root/Patches/{Warm.atomikpatch, Cold.atomikpatch}` and a manifest that marks `Warm`.
fn factory_folder(tmp: &Tmp) -> PathBuf {
    let root = tmp.path("Factory");
    write(&root.join("Patches/Warm.atomikpatch"), "{}");
    write(&root.join("Patches/Cold.atomikpatch"), "{}");
    write(
        &root.join(MANIFEST),
        r#"{ "version": 1, "items": { "Patches/Warm.atomikpatch":
            { "author": "Atomik", "categories": ["Pad"], "tags": ["warm"] } } }"#,
    );
    root
}

fn core(tmp: &Tmp) -> AppCore<RecordingSink> {
    let mut c = AppCore::with_doc(RecordingSink::new(), empty_doc(), None);
    c.file_browser_mut()
        .set_bounds(Rect::new(0.0, 0.0, 300.0, 600.0));
    c.set_library_root(Some(tmp.path("Library")));
    c
}

/// Shows the panel (the first show lists an empty folder, never the home folder).
fn shown(tmp: &Tmp) -> AppCore<RecordingSink> {
    let mut c = core(tmp);
    let empty = tmp.path("Empty");
    std::fs::create_dir_all(&empty).unwrap();
    c.set_file_browser_folder(Some(empty));
    c.set_file_browser_visible(true);
    wait(&mut c);
    c
}

fn wait<S: EngineSink>(c: &mut AppCore<S>) {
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

/// The rows the panel holds: the last `SetRows` plus the `AppendRows` after it.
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

fn row_named(rows: &[FileRow], name: &str) -> FileRow {
    rows.iter()
        .find(|r| r.name == name)
        .unwrap_or_else(|| panic!("{name} is not listed: {rows:?}"))
        .clone()
}

fn says(c: &AppCore<RecordingSink>, text: &str) {
    let message = c.last_rejection().unwrap_or_default().to_lowercase();
    assert!(message.contains(text), "{text:?}: {message}");
}

#[test]
fn the_factory_is_a_root_of_its_own_with_the_sections_it_has() {
    let tmp = Tmp::new("places");
    let mut c = shown(&tmp);
    assert!(c.factory_root().is_none());
    c.set_factory_root(Some(factory_folder(&tmp)));
    let places = c
        .browser
        .trace
        .iter()
        .rev()
        .find_map(|t| match t {
            ViewCall::SetPlaces(p) => Some(p.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(places.factory, [LibrarySection::Patches]);
    assert_eq!(c.factory_root(), Some(tmp.path("Factory")));
    assert!(c.in_factory(&tmp.path("Factory/Patches/Warm.atomikpatch")));
    assert!(!c.in_factory(&tmp.path("Library/Patches/Warm.atomikpatch")));
    c.set_factory_root(None);
    assert!(c.factory_root().is_none());
}

#[test]
fn a_factory_section_lists_its_items_with_the_marks_of_the_manifest() {
    let tmp = Tmp::new("list");
    let mut c = core(&tmp);
    c.set_factory_root(Some(factory_folder(&tmp)));
    // The user library has a patch of the same name: only the factory one is listed here.
    write(&tmp.path("Library/Patches/Other.atomikpatch"), "{}");
    c.browse(BrowseAction::Show(Place::Factory(LibrarySection::Patches)));
    wait(&mut c);
    let listed = rows(&c);
    let names: Vec<&str> = listed.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names.len(), 2, "{names:?}");
    let warm = row_named(&listed, "Warm.atomikpatch");
    assert_eq!(warm.tags, ["warm"]);
    assert_eq!(warm.categories, ["Pad"]);
    assert_eq!(warm.author, "Atomik");
    let cold = row_named(&listed, "Cold.atomikpatch");
    assert!(cold.tags.is_empty() && cold.categories.is_empty() && cold.author.is_empty());
    // A section the factory has no folder for lists nothing.
    c.browse(BrowseAction::Show(Place::Factory(LibrarySection::Clips)));
    wait(&mut c);
    assert!(rows(&c).is_empty());
}

#[test]
fn favourites_and_user_tags_work_on_factory_items_and_keep_the_factory_marks() {
    let tmp = Tmp::new("marks");
    let mut c = core(&tmp);
    c.set_factory_root(Some(factory_folder(&tmp)));
    c.browse(BrowseAction::Show(Place::Factory(LibrarySection::Patches)));
    wait(&mut c);
    let warm = tmp.path("Factory/Patches/Warm.atomikpatch");
    c.browse(BrowseAction::ToggleFavorite(vec![warm.clone()]));
    let marks = c
        .browser
        .trace
        .iter()
        .rev()
        .find_map(|t| match t {
            ViewCall::PatchMarks(m) => Some(m.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(marks, [(warm.clone(), true, vec!["warm".to_string()])]);
    assert!(c.library_mark(&warm).favorite);
    // The user's own database holds only what the user did.
    assert!(c.library_mark(&warm).tags.is_empty());
    // A fresh listing shows both: the star and the factory tag.
    c.browse(BrowseAction::Show(Place::Factory(LibrarySection::Patches)));
    wait(&mut c);
    let row = row_named(&rows(&c), "Warm.atomikpatch");
    assert!(row.favorite);
    assert_eq!(row.tags, ["warm"]);
}

#[test]
fn factory_items_cannot_be_deleted_or_renamed_and_the_files_stay() {
    let tmp = Tmp::new("readonly");
    let mut c = core(&tmp);
    c.set_factory_root(Some(factory_folder(&tmp)));
    let warm = tmp.path("Factory/Patches/Warm.atomikpatch");
    c.browse(BrowseAction::DeleteItem(warm.clone()));
    says(&c, "factory content");
    assert!(warm.is_file());
    c.browse(BrowseAction::RenameItem {
        path: warm.clone(),
        to: "Hot".into(),
    });
    says(&c, "factory content");
    assert!(warm.is_file());
    assert!(!tmp.path("Factory/Patches/Hot.atomikpatch").exists());
}

#[test]
fn losing_the_factory_while_it_is_shown_falls_back_to_the_library_section() {
    let tmp = Tmp::new("lost");
    let mut c = shown(&tmp);
    c.set_factory_root(Some(factory_folder(&tmp)));
    c.browse(BrowseAction::Show(Place::Factory(LibrarySection::Patches)));
    wait(&mut c);
    c.set_factory_root(None);
    wait(&mut c);
    assert_eq!(
        c.file_browser_mut().location(),
        Some(&Place::Library(LibrarySection::Patches))
    );
}

#[test]
fn an_unreadable_manifest_still_opens_the_folder_without_marks() {
    let tmp = Tmp::new("badmanifest");
    let root = factory_folder(&tmp);
    write(&root.join(MANIFEST), "{ nope");
    assert!(Factory::open(&root).is_err());
    let mut c = core(&tmp);
    c.set_factory_root(Some(root));
    c.browse(BrowseAction::Show(Place::Factory(LibrarySection::Patches)));
    wait(&mut c);
    let warm = row_named(&rows(&c), "Warm.atomikpatch");
    assert!(warm.tags.is_empty() && warm.author.is_empty());
}

// ------------------------------------------------------------------------------ the shipped content

use super::factory_build::examples::{
    EXAMPLES, ExampleDef, Source, build_example, build_example_boosted, project_path,
};
use super::factory_build::kits::{Built as KitBuilt, MAX_SECONDS, RATE, key_of, render_hit};
use super::factory_build::loops::{LoopDef, clip_of, loop_frames, render_loop};
use super::factory_build::tables::{TableDef, table_audio, table_keys};
use super::factory_build::write_examples;
use super::factory_build::{
    AUTHOR, CLIPS, CONTAINERS, ClipDef, ContainerDef, DEFS, DUCK, Def, EXERCISES, KITS, KitDef,
    LOOPS, TABLES, clip_notes, clip_path, clip_text, container_path, container_text, item_text,
    loop_path, manifest_text, marks, patch_path, write_all,
};
use super::patch_preview_ops::preview_doc;
use atomik_audio_file::{AudioData, content_hash, read_wav_f32, write_wav_f32};
use atomik_core::PPQ;
use atomik_library::{AudioFormat, FileKind};
use atomik_model::{
    ClipContent, ItemKind, ModelError, load_clip_file, load_device_item, summarize_item,
};
use atomik_render::default_registry;
use atomik_render::project::{ProjectOptions, render_doc_in};

/// The factory folder of this source checkout.
fn shipped() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../factory")
}

fn patch_file(def: &Def) -> PathBuf {
    shipped().join(patch_path(def.name))
}

fn kit_file(kit: &KitDef) -> PathBuf {
    shipped().join(patch_path(kit.name))
}

fn table_file(def: &TableDef) -> PathBuf {
    shipped().join(patch_path(def.name))
}

fn container_file(def: &ContainerDef) -> PathBuf {
    shipped().join(container_path(def.name))
}

fn clip_file(def: &ClipDef) -> PathBuf {
    shipped().join(clip_path(def.name))
}

/// The names in `dir`, sorted.
fn names_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// What a rendered phrase looks like: peak and RMS in dB, the share of the energy in the
/// first difference (a rough brightness) and whether every sample is a number.
struct Stats {
    peak: f32,
    rms_db: f32,
    brightness: f32,
    finite: bool,
    seconds: f32,
}

fn stats_of(planes: &[Vec<f32>], rate: u32) -> Stats {
    let all = planes.iter().flatten().copied();
    let finite = all.clone().all(f32::is_finite);
    let peak = all.clone().fold(0.0f32, |p, s| p.max(s.abs()));
    let (mut energy, mut diff, mut n) = (0.0f64, 0.0f64, 0usize);
    for plane in planes {
        for pair in plane.windows(2) {
            energy += f64::from(pair[1]).powi(2);
            diff += f64::from(pair[1] - pair[0]).powi(2);
            n += 1;
        }
    }
    let rms = (energy / n.max(1) as f64).sqrt() as f32;
    Stats {
        peak,
        rms_db: 20.0 * rms.max(1e-9).log10(),
        brightness: (diff / energy.max(1e-12)).sqrt() as f32,
        finite,
        seconds: planes.first().map_or(0, Vec::len) as f32 / rate as f32,
    }
}

/// The preview phrase of the item file `path` (what Space plays in the browser), rendered the
/// way the preview does, with the audio of the item beside it when it has some.
fn render_item(path: &Path) -> (Vec<Vec<f32>>, u32, Stats) {
    let registry = default_registry();
    let text = std::fs::read_to_string(path).unwrap();
    let snapshot = load_device_item(&text, &registry).unwrap();
    let doc = preview_doc(&snapshot, &registry).unwrap();
    let root = path.with_extension("");
    let root = root.is_dir().then_some(root);
    let rendered =
        render_doc_in(&doc, &registry, &ProjectOptions::default(), root.as_deref()).unwrap();
    let rate = rendered.sample_rate;
    let planes = rendered.channels;
    let stats = stats_of(&planes, rate);
    (planes, rate, stats)
}

fn render_phrase(def: &Def) -> (Vec<Vec<f32>>, u32, Stats) {
    render_item(&patch_file(def))
}

#[test]
fn every_table_row_has_its_file_and_a_manifest_entry_and_the_folders_hold_nothing_else() {
    let unique = |names: Vec<&str>| {
        let mut sorted = names.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), names.len(), "names are unique");
    };
    unique(
        DEFS.iter()
            .map(|d| d.name)
            .chain(KITS.iter().map(|k| k.name))
            .chain(TABLES.iter().map(|t| t.name))
            .collect(),
    );
    unique(CONTAINERS.iter().map(|c| c.name).collect());
    unique(CLIPS.iter().map(|c| c.name).collect());
    assert!((20..=120).contains(&DEFS.len()), "{}", DEFS.len());
    assert_eq!(KITS.len(), 8);
    assert_eq!(CLIPS.len(), 36);
    assert_eq!(LOOPS.len(), 12);
    unique(LOOPS.iter().map(|l| l.name).collect());
    let chains = CONTAINERS.iter().filter(|c| c.chain).count();
    assert_eq!(chains, 14, "effect chains");
    assert_eq!(CONTAINERS.len() - chains, 3, "modular containers");
    // Patches: one file per patch and kit, and a folder per kit that holds only its audio.
    let mut patches: Vec<String> = DEFS
        .iter()
        .map(|d| format!("{}.atomikpatch", d.name))
        .chain(KITS.iter().map(|k| format!("{}.atomikpatch", k.name)))
        .chain(KITS.iter().map(|k| k.name.to_owned()))
        .chain(TABLES.iter().map(|t| format!("{}.atomikpatch", t.name)))
        .chain(TABLES.iter().map(|t| t.name.to_owned()))
        .collect();
    patches.sort();
    assert_eq!(names_in(&shipped().join("Patches")), patches);
    for kit in KITS {
        let folder = shipped().join("Patches").join(kit.name);
        assert_eq!(names_in(&folder), ["Audio"], "{}", kit.name);
        let text = std::fs::read_to_string(kit_file(kit)).unwrap();
        let snapshot = load_device_item(&text, &default_registry()).unwrap();
        let mut wanted: Vec<String> = snapshot.assets.keys().map(|h| format!("{h}.wav")).collect();
        wanted.sort();
        assert_eq!(names_in(&folder.join("Audio")), wanted, "{}", kit.name);
    }
    for def in TABLES {
        let folder = shipped().join("Patches").join(def.name);
        assert_eq!(names_in(&folder), ["Audio"], "{}", def.name);
        let text = std::fs::read_to_string(table_file(def)).unwrap();
        let snapshot = load_device_item(&text, &default_registry()).unwrap();
        let mut wanted: Vec<String> = snapshot.assets.keys().map(|h| format!("{h}.wav")).collect();
        wanted.sort();
        assert_eq!(names_in(&folder.join("Audio")), wanted, "{}", def.name);
    }
    let mut containers: Vec<String> = CONTAINERS
        .iter()
        .map(|c| format!("{}.atomikcontainer", c.name))
        .collect();
    containers.sort();
    assert_eq!(names_in(&shipped().join("Containers")), containers);
    let mut clips: Vec<String> = CLIPS
        .iter()
        .map(|c| format!("{}.atomikclip", c.name))
        .collect();
    clips.extend(LOOPS.iter().map(|l| format!("{}.flac", l.name)));
    clips.sort();
    assert_eq!(names_in(&shipped().join("Clips")), clips);
    // The manifest on disk is the one the tables give, and marks every item.
    let manifest = std::fs::read_to_string(shipped().join(MANIFEST)).unwrap();
    assert_eq!(manifest, manifest_text(), "run write_the_factory_library");
    let factory = Factory::open(&shipped()).unwrap();
    assert_eq!(
        factory.sections(),
        [
            LibrarySection::Patches,
            LibrarySection::Containers,
            LibrarySection::Clips,
            LibrarySection::Projects
        ]
    );
    let marks = marks();
    assert_eq!(
        marks.len(),
        DEFS.len()
            + KITS.len()
            + TABLES.len()
            + CONTAINERS.len()
            + CLIPS.len()
            + LOOPS.len()
            + EXAMPLES.len()
            + EXERCISES.len()
    );
    for mark in marks {
        let (mut tags, mut categories, mut author) = (Vec::new(), Vec::new(), String::new());
        factory.merge(
            &shipped().join(&mark.path),
            &mut tags,
            &mut categories,
            &mut author,
        );
        assert_eq!(categories, [mark.category], "{}", mark.path);
        assert_eq!(author, AUTHOR);
        assert!(tags.len() >= 3, "{}: {tags:?}", mark.path);
    }
    for def in DEFS {
        assert!(!def.sound.is_empty());
    }
    for kit in KITS {
        assert!(!kit.sound.is_empty());
    }
    for def in TABLES {
        assert!(!def.sound.is_empty());
    }
    for def in CONTAINERS {
        assert!(!def.sound.is_empty());
    }
    for def in CLIPS {
        assert!(!def.sound.is_empty());
    }
    for def in LOOPS {
        assert!(!def.sound.is_empty());
    }
}

#[test]
fn every_factory_patch_is_a_single_device_item_for_its_device_and_matches_its_table() {
    let registry = default_registry();
    for def in DEFS {
        let text = std::fs::read_to_string(patch_file(def)).unwrap();
        let snapshot = load_device_item(&text, &registry).unwrap();
        assert_eq!(ItemKind::of(&snapshot), ItemKind::Patch, "{}", def.name);
        let device = snapshot.single_device().unwrap();
        assert_eq!(device.type_id, def.device, "{}", def.name);
        assert_eq!(device.patch_name, def.name);
        assert!(snapshot.assets.is_empty(), "{} needs no audio", def.name);
        for &(param, value) in def.params {
            let stored = device.params.get(param).copied();
            assert_eq!(stored, Some(value), "{}: {param}", def.name);
        }
        let slots = device.mods.iter().filter(|m| m.is_some()).count();
        assert_eq!(slots, def.mods.len(), "{}: modulation slots", def.name);
        // The file is what the table writes (up to the format version of the day).
        assert_eq!(
            summary_of(&text),
            summary_of(&item_text(def)),
            "{}: run write_the_factory_library",
            def.name
        );
    }
}

/// The device list of an item text, as JSON (the part the table decides).
fn summary_of(text: &str) -> serde_json::Value {
    let v: serde_json::Value = serde_json::from_str(text).unwrap();
    v["devices"].clone()
}

#[test]
fn every_factory_patch_plays_a_phrase_with_audible_bounded_sound() {
    for def in DEFS {
        let (_, _, s) = render_phrase(def);
        assert!(s.finite, "{}: not a number somewhere", def.name);
        assert!(s.peak > 0.05, "{}: peak {} is too quiet", def.name, s.peak);
        assert!(s.peak <= 1.0, "{}: peak {} clips", def.name, s.peak);
        assert!(s.rms_db > -45.0, "{}: {} dB RMS", def.name, s.rms_db);
        assert!(s.seconds > 3.0, "{}: {} s", def.name, s.seconds);
    }
}

/// A phrase in the range of the instrument a Plucked Strings patch is: `(beat, beats, key)` of
/// single notes and chords, then one long final note whose fall is measured.
fn plucked_phrase(name: &str) -> (&'static [(f64, f64, u8)], u8) {
    match name {
        "Electric Bass Finger" | "Electric Bass Pick" | "Upright Bass" => (
            &[
                (0.0, 0.9, 28),
                (1.0, 0.9, 33),
                (2.0, 0.9, 38),
                (3.0, 0.9, 43),
                (4.0, 1.0, 40),
                (4.0, 1.0, 47),
            ],
            31,
        ),
        "Ukulele" => (
            &[
                (0.0, 0.9, 60),
                (1.0, 0.9, 64),
                (2.0, 0.9, 67),
                (3.0, 0.9, 72),
                (4.0, 1.0, 60),
                (4.0, 1.0, 64),
                (4.0, 1.0, 67),
                (4.0, 1.0, 72),
            ],
            69,
        ),
        "Banjo" | "Bouzouki" => (
            &[
                (0.0, 0.9, 50),
                (1.0, 0.9, 55),
                (2.0, 0.9, 59),
                (3.0, 0.9, 62),
                (4.0, 1.0, 50),
                (4.0, 1.0, 55),
                (4.0, 1.0, 59),
                (4.0, 1.0, 62),
            ],
            57,
        ),
        "Mandolin" => (
            &[
                (0.0, 0.9, 55),
                (1.0, 0.9, 62),
                (2.0, 0.9, 69),
                (3.0, 0.9, 76),
                (4.0, 1.0, 55),
                (4.0, 1.0, 62),
                (4.0, 1.0, 69),
                (4.0, 1.0, 76),
            ],
            64,
        ),
        "Harp Pluck" => (
            &[
                (0.0, 0.9, 48),
                (0.5, 0.9, 55),
                (1.0, 0.9, 60),
                (1.5, 0.9, 67),
                (2.0, 0.9, 72),
                (2.5, 0.9, 79),
                (4.0, 1.0, 48),
                (4.0, 1.0, 60),
                (4.0, 1.0, 67),
            ],
            72,
        ),
        _ => (
            &[
                (0.0, 0.9, 40),
                (1.0, 0.9, 47),
                (2.0, 0.9, 52),
                (3.0, 0.9, 59),
                (4.0, 1.0, 40),
                (4.0, 1.0, 47),
                (4.0, 1.0, 52),
                (4.0, 1.0, 59),
                (4.0, 1.0, 64),
                (4.0, 1.0, 67),
            ],
            52,
        ),
    }
}

/// The patch `def` playing `notes` (`(beat, beats, key)`) at velocity `vel`, rendered for `beats`
/// beats at 120 bpm: the left plane and the sample rate.
fn render_plucked(def: &Def, notes: &[(f64, f64, u8)], vel: f32, beats: f64) -> (Vec<f32>, f32) {
    let registry = default_registry();
    let text = item_text(def);
    let snapshot = load_device_item(&text, &registry).unwrap();
    let mut doc = preview_doc(&snapshot, &registry).unwrap();
    let ticks = |beats: f64| (beats * PPQ as f64).round() as i64;
    let list: Vec<atomik_model::Note> = notes
        .iter()
        .map(|&(at, len, key)| atomik_model::Note::new(ticks(at), ticks(len), key, vel))
        .collect();
    let song = doc.song_mut();
    song.end = ticks(beats);
    song.tracks[0].lanes[0].clips[0].length = ticks(beats);
    song.tracks[0].lanes[0].clips[0].content = ClipContent::Notes(list.into());
    let rendered = render_doc_in(&doc, &registry, &ProjectOptions::default(), None).unwrap();
    (rendered.channels[0].clone(), rendered.sample_rate as f32)
}

/// The peak of the patch's phrase at velocity `vel` in dBFS, and the seconds its last note,
/// played alone, takes to fall 30 dB below its loudest 50 ms.
fn plucked_levels(def: &Def, vel: f32) -> (f32, f32) {
    let (notes, last) = plucked_phrase(def.name);
    let (plane, _) = render_plucked(def, notes, vel, 8.0);
    let peak = plane.iter().fold(0.0f32, |p, s| p.max(s.abs()));
    let (plane, rate) = render_plucked(def, &[(0.0, 14.0, last)], vel, 16.0);
    let block = (0.05 * rate) as usize;
    let env: Vec<f32> = plane
        .chunks(block)
        .map(|c| c.iter().fold(0.0f32, |p, s| p.max(s.abs())))
        .collect();
    let top = env.iter().copied().fold(0.0f32, f32::max);
    let top_at = env.iter().position(|e| *e >= top).unwrap_or(0);
    let fall = env[top_at..]
        .iter()
        .position(|e| *e < top * 0.0316)
        .map_or(f32::INFINITY, |n| n as f32 * 0.05);
    (20.0 * peak.max(1e-9).log10(), fall)
}
#[test]
fn every_plucked_patch_peaks_between_minus_six_and_minus_one_dbfs_and_falls_away() {
    let mut bad = Vec::new();
    for def in DEFS
        .iter()
        .filter(|d| d.device == super::factory_build::PLUCKED)
    {
        let (peak_db, fall) = plucked_levels(def, 1.0);
        let (soft_db, _) = plucked_levels(def, 0.4);
        eprintln!(
            "{:22} peak {peak_db:6.2} dBFS  soft {soft_db:6.2}  fall30 {fall:5.2} s",
            def.name
        );
        if !(-6.0..=-1.0).contains(&peak_db) {
            bad.push(format!("{}: peak {peak_db} dBFS", def.name));
        }
        if soft_db >= peak_db - 3.0 {
            bad.push(format!("{}: velocity does not shape the level", def.name));
        }
        if !(0.1..=8.0).contains(&fall) {
            bad.push(format!("{}: falls in {fall} s", def.name));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// The phrase of an item text, rendered like [`render_item`] (an item with no audio of its own).
fn render_text(text: &str) -> Stats {
    let registry = default_registry();
    let snapshot = load_device_item(text, &registry).unwrap();
    let doc = preview_doc(&snapshot, &registry).unwrap();
    let rendered = render_doc_in(&doc, &registry, &ProjectOptions::default(), None).unwrap();
    stats_of(&rendered.channels, rendered.sample_rate)
}

#[test]
fn the_chord_wheel_patches_are_complete_valid_progressions_that_play() {
    use atomik_core::progression::{BEATS, Chord, Key, KeyMode, symbol_in};
    let registry = default_registry();
    let desc = registry.descriptor(super::factory_build::WHEEL).unwrap();
    let defs: Vec<&Def> = DEFS
        .iter()
        .filter(|d| d.device == super::factory_build::WHEEL)
        .collect();
    assert_eq!(defs.len(), 16);
    let mut seen = std::collections::BTreeSet::new();
    for def in defs {
        let text = std::fs::read_to_string(patch_file(def)).unwrap();
        let snapshot = load_device_item(&text, &registry).unwrap();
        let device = snapshot.single_device().unwrap();
        // The value of a param of the patch, or the device's default.
        let value = |key: &str| {
            let p = desc.param_by_key(key).unwrap();
            let v = device.params.get(key).copied().unwrap_or(p.default);
            assert!((p.min..=p.max).contains(&v), "{}: {key} = {v}", def.name);
            v
        };
        for p in desc.params {
            value(p.key);
        }
        let slots = value("slots") as usize;
        assert!((1..=8).contains(&slots), "{}: {slots} slots", def.name);
        let key = Key::new(
            value("key.root") as u8,
            if value("key.mode") < 0.5 {
                KeyMode::Major
            } else {
                KeyMode::Minor
            },
        );
        let (mut chords, mut beats) = (Vec::new(), 0u32);
        for n in 1..=slots {
            let at = |f: &str| value(&format!("slot.{n}.{f}"));
            let kind = atomik_model::theory::ChordKind::ALL[at("quality") as usize];
            let bass = at("bass") as u8;
            let chord = Chord {
                root: at("root") as u8,
                kind,
                bass: (bass > 0).then(|| bass - 1),
            };
            chords.push(symbol_in(key, chord));
            beats += u32::from(BEATS[at("beats") as usize]);
        }
        // Whole bars, at least two, and no patch repeats another's key and chords.
        assert_eq!(beats % 4, 0, "{}: {beats} beats", def.name);
        assert!(beats >= 8, "{}: {beats} beats", def.name);
        assert!(
            seen.insert((key.root, key.mode == KeyMode::Minor, chords.clone())),
            "{}: {chords:?} again",
            def.name
        );
        // It plays: the preview scene has the wheel cabled into a synth and is long enough
        // for the whole progression (up to its cap).
        let doc = preview_doc(&snapshot, &registry).unwrap();
        let wheel = doc
            .devices
            .iter()
            .find(|d| d.type_id == super::factory_build::WHEEL)
            .unwrap();
        assert!(
            doc.cables.iter().any(|c| c.from.device == wheel.key),
            "{}: the wheel is cabled on",
            def.name
        );
        assert!(
            doc.song.end >= i64::from(beats.min(32)) * PPQ,
            "{}: the song is {} ticks",
            def.name,
            doc.song.end
        );
        let (_, _, s) = render_phrase(def);
        assert!(s.rms_db > -45.0 && s.peak > 0.05, "{}", def.name);
    }
}

#[test]
fn the_duck_patches_pull_the_phrase_down_and_draw_their_own_curve() {
    let ducks: Vec<&Def> = DEFS.iter().filter(|d| d.device == DUCK).collect();
    assert_eq!(ducks.len(), 4);
    for def in ducks {
        // The same patch with no depth is the phrase untouched.
        let flat: Vec<(&'static str, f32)> = def
            .params
            .iter()
            .map(|&(k, v)| if k == "depth" { (k, 0.0) } else { (k, v) })
            .collect();
        let off = Def {
            name: def.name,
            device: def.device,
            category: def.category,
            tags: def.tags,
            sound: def.sound,
            params: Box::leak(flat.into_boxed_slice()),
            mods: &[],
        };
        let (ducked, plain) = (render_text(&item_text(def)), render_text(&item_text(&off)));
        if def.params.contains(&("band", 1.0)) {
            // Only the low band is ducked: a phrase well above it hardly changes.
            let change = plain.rms_db - ducked.rms_db;
            assert!((0.0..1.0).contains(&change), "{}: {change} dB", def.name);
        } else {
            assert!(
                ducked.rms_db < plain.rms_db - 0.5,
                "{}: {} dB against {} dB",
                def.name,
                ducked.rms_db,
                plain.rms_db
            );
        }
        // Every one of them plays the drawn curve with points of its own.
        let value = |k: &str| def.params.iter().find(|(p, _)| *p == k).map(|(_, v)| *v);
        assert_eq!(value("mode"), Some(3.0), "{}", def.name);
        let n = value("hidden.curve_n").unwrap() as usize;
        assert!((2..=8).contains(&n), "{}: {n} points", def.name);
        assert_eq!(value("hidden.curve_p1_x"), Some(0.0), "{}", def.name);
        assert_eq!(
            value(&format!("hidden.curve_p{n}_x")),
            Some(1.0),
            "{}",
            def.name
        );
    }
}

// ----------------------------------------------------------------------------------- containers

#[test]
fn every_factory_container_is_one_container_with_its_parts_cables_and_macros() {
    let registry = default_registry();
    for def in CONTAINERS {
        let text = std::fs::read_to_string(container_file(def)).unwrap();
        let snapshot = load_device_item(&text, &registry).unwrap();
        assert_eq!(ItemKind::of(&snapshot), ItemKind::Container, "{}", def.name);
        let container = snapshot.single_device().unwrap();
        assert_eq!(container.name, def.name);
        assert_eq!(container.patch_name, def.name);
        let inner = container.inner.as_ref().unwrap();
        let types: Vec<&str> = inner.devices.iter().map(|d| d.type_id.as_str()).collect();
        let wanted: Vec<&str> = def.parts.iter().map(|p| p.device).collect();
        assert_eq!(types, wanted, "{}", def.name);
        let keys: Vec<&str> = inner.devices.iter().map(|d| d.key.0.as_str()).collect();
        let wanted: Vec<&str> = def.parts.iter().map(|p| p.key).collect();
        assert_eq!(keys, wanted, "{}", def.name);
        for (device, part) in inner.devices.iter().zip(def.parts) {
            for &(param, value) in part.params {
                assert_eq!(
                    device.params.get(param).copied(),
                    Some(value),
                    "{}: {}.{param}",
                    def.name,
                    part.key
                );
            }
        }
        // A chain has a cable pair into, between and out of its stages; the others say theirs.
        let cables = if def.chain {
            2 * (def.parts.len() + 1)
        } else {
            def.wires.len()
        };
        assert_eq!(inner.cables.len(), cables, "{}", def.name);
        let named = inner.macros.iter().filter(|m| !m.name.is_empty()).count();
        assert_eq!(named, def.macros.len(), "{}", def.name);
        assert!(!def.macros.is_empty(), "{}", def.name);
        for (m, wanted) in inner.macros.iter().zip(def.macros) {
            assert_eq!(m.name, wanted.name);
            assert_eq!(m.targets.len(), wanted.targets.len(), "{}", def.name);
        }
        assert_eq!(
            summarize_item(ItemKind::Container, &text).unwrap().detail,
            format!("Container, {} inside", def.parts.len())
        );
        assert_eq!(
            summary_of(&text),
            summary_of(&container_text(def)),
            "{}: run write_the_factory_library",
            def.name
        );
    }
}

#[test]
fn every_factory_container_plays_audible_bounded_sound() {
    for def in CONTAINERS {
        let (_, _, s) = render_item(&container_file(def));
        assert!(s.finite, "{}: not a number somewhere", def.name);
        assert!(s.peak > 0.05, "{}: peak {} is too quiet", def.name, s.peak);
        assert!(s.peak <= 1.0, "{}: peak {} clips", def.name, s.peak);
        assert!(s.rms_db > -45.0, "{}: {} dB RMS", def.name, s.rms_db);
        assert!(s.seconds > 3.0, "{}: {} s", def.name, s.seconds);
    }
}

#[test]
fn the_macros_of_a_factory_container_change_the_sound() {
    // Moving the first macro of an effect chain from one end to the other must change what
    // comes out: a macro that drives nothing audible would be a dead knob.
    let registry = default_registry();
    for def in CONTAINERS.iter().filter(|c| c.chain) {
        let text = std::fs::read_to_string(container_file(def)).unwrap();
        let snapshot = load_device_item(&text, &registry).unwrap();
        let render = |value: f32| {
            let mut snapshot = snapshot.clone();
            let container = &mut snapshot.devices[0];
            container.params.insert("macro1".to_owned(), value);
            let doc = preview_doc(&snapshot, &registry).unwrap();
            render_doc_in(&doc, &registry, &ProjectOptions::default(), None)
                .unwrap()
                .channels
        };
        let (low, high) = (render(0.0), render(1.0));
        let frames = low[0].len().min(high[0].len());
        let diff: f32 = (0..frames)
            .map(|i| (low[0][i] - high[0][i]).abs())
            .fold(0.0, f32::max);
        assert!(diff > 1.0e-3, "{}: macro 1 changes nothing", def.name);
    }
}

// ------------------------------------------------------------------------------------- drum kits

#[test]
fn every_kit_is_a_drum_machine_with_a_zone_per_pad_and_its_audio_beside_it() {
    let registry = default_registry();
    for kit in KITS {
        let text = std::fs::read_to_string(kit_file(kit)).unwrap();
        let snapshot = load_device_item(&text, &registry).unwrap();
        assert_eq!(ItemKind::of(&snapshot), ItemKind::Patch, "{}", kit.name);
        let device = snapshot.single_device().unwrap();
        assert_eq!(device.type_id, "atomik.drum-machine", "{}", kit.name);
        assert_eq!(device.patch_name, kit.name);
        assert_eq!(device.zones.len(), kit.hits.len(), "{}", kit.name);
        assert_eq!(snapshot.assets.len(), kit.hits.len(), "{}", kit.name);
        let audio = shipped().join("Patches").join(kit.name).join("Audio");
        for (hit, zone) in kit.hits.iter().zip(&device.zones) {
            let what = format!("{}: {}", kit.name, hit.name);
            let key = key_of(hit.pad);
            assert_eq!(
                (zone.key_lo, zone.key_hi, zone.root_key),
                (key, key, key),
                "{what}"
            );
            let meta = &snapshot.assets[&zone.asset];
            assert_eq!(meta.original_name, hit.name);
            assert_eq!((meta.channels, meta.sample_rate), (1, RATE), "{what}: mono");
            assert!(
                meta.frames as f64 <= MAX_SECONDS * f64::from(RATE),
                "{what}: short"
            );
            assert!(meta.frames > 480, "{what}: not a click");
            assert_eq!(zone.end, meta.frames, "{what}: the whole sample");
            let pad = |name: &str| {
                device
                    .params
                    .get(&format!("pad{}.{name}", hit.pad))
                    .copied()
            };
            assert_eq!(pad("level"), Some(hit.level), "{what}");
            assert_eq!(pad("pan"), Some(hit.pan), "{what}");
            assert_eq!(pad("choke"), Some(f32::from(hit.choke)), "{what}");
            // The file is the audio the pool entry names.
            let data = read_wav_f32(&audio.join(format!("{}.wav", zone.asset))).unwrap();
            assert_eq!(
                content_hash(&data),
                zone.asset,
                "{what}: the id is the content"
            );
            assert_eq!(data.channels.len(), 1, "{what}");
            assert_eq!(data.frames() as u64, meta.frames, "{what}");
            let peak = data.channels[0].iter().fold(0.0f32, |p, s| p.max(s.abs()));
            assert!((0.85..=0.95).contains(&peak), "{what}: peak {peak}");
            assert!(data.channels[0].iter().all(|s| s.is_finite()), "{what}");
        }
    }
}

#[test]
fn every_kit_plays_a_drum_pattern_with_audible_bounded_sound() {
    for kit in KITS {
        let (_, _, s) = render_item(&kit_file(kit));
        assert!(s.finite, "{}: not a number somewhere", kit.name);
        assert!(s.peak > 0.2, "{}: peak {} is too quiet", kit.name, s.peak);
        assert!(s.peak <= 1.0, "{}: peak {} clips", kit.name, s.peak);
        assert!(s.rms_db > -40.0, "{}: {} dB RMS", kit.name, s.rms_db);
    }
}

#[test]
fn every_pad_of_a_kit_sounds_alone() {
    // Each pad's own hit, struck once through the kit item with its audio: nothing is silent
    // and nothing clips (the pad level and pan are part of the kit).
    let registry = default_registry();
    for kit in KITS {
        let text = std::fs::read_to_string(kit_file(kit)).unwrap();
        let snapshot = load_device_item(&text, &registry).unwrap();
        let root = shipped().join("Patches").join(kit.name);
        for hit in kit.hits {
            // The preview phrase of a drum machine plays the keys 36 to 46 only; the other pads
            // are heard through the hit render (levelled, audible) the item test checks.
            if ![36, 37, 38, 39, 41, 42, 43, 45, 46].contains(&key_of(hit.pad)) {
                continue;
            }
            let mut one = snapshot.clone();
            // The preview's track plays the pad keys of its phrase; a copy of the kit with only
            // this pad's zone makes every other note silent.
            let key = key_of(hit.pad);
            one.devices[0].zones.retain(|z| z.key_lo == key);
            let doc = preview_doc(&one, &registry).unwrap();
            let rendered =
                render_doc_in(&doc, &registry, &ProjectOptions::default(), Some(&root)).unwrap();
            let s = stats_of(&rendered.channels, rendered.sample_rate);
            assert!(
                s.finite && s.peak > 0.02,
                "{}: {}: {}",
                kit.name,
                hit.name,
                s.peak
            );
            assert!(s.peak <= 1.0, "{}: {}: {}", kit.name, hit.name, s.peak);
        }
    }
}

#[test]
fn a_hit_renders_to_a_short_mono_levelled_sample_on_any_platform() {
    let kit = &KITS[0];
    for hit in kit.hits.iter().take(3) {
        let data = render_hit(kit, hit);
        assert_eq!(data.sample_rate, RATE);
        assert_eq!(data.channels.len(), 1);
        let peak = data.channels[0].iter().fold(0.0f32, |p, s| p.max(s.abs()));
        assert!((peak - 0.9).abs() < 1.0e-4, "{}: {peak}", hit.name);
        assert!(data.frames() as f64 <= MAX_SECONDS * f64::from(RATE));
        let tail = data.channels[0][data.frames() - 1];
        assert!(tail.abs() < 0.01, "{}: the end is faded out", hit.name);
    }
}

#[test]
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
fn the_kits_are_the_exact_bytes_the_generator_renders() {
    use super::factory_build::build_kit;
    // The renders are deterministic: writing the library again gives the same item text and
    // the same audio (compared exactly on the platform the library was written on, since the
    // maths of another platform may differ in the last bit of a sample).
    for kit in KITS {
        let built = build_kit(kit);
        let on_disk = std::fs::read_to_string(kit_file(kit)).unwrap();
        assert_eq!(
            on_disk, built.text,
            "{}: run write_the_factory_library",
            kit.name
        );
        let audio = shipped().join("Patches").join(kit.name).join("Audio");
        for (hash, data) in &built.audio {
            let stored = read_wav_f32(&audio.join(format!("{hash}.wav"))).unwrap();
            assert_eq!(&stored, data, "{}", kit.name);
        }
    }
}

#[test]
fn a_kit_item_of_any_audio_keeps_its_shape() {
    // The item writer around the samples is pure: the same samples give the same text, and a
    // zone names the audio it plays.
    let kit = &KITS[1];
    let samples = |level: f32| -> Vec<AudioData> {
        (0..kit.hits.len())
            .map(|i| {
                let wave: Vec<f32> = (0..2_000)
                    .map(|n| level * ((n + i * 7) as f32 * 0.05).sin())
                    .collect();
                AudioData::new(RATE, vec![wave]).unwrap()
            })
            .collect()
    };
    let a = super::factory_build::kit_item(kit, samples(0.5));
    let b = super::factory_build::kit_item(kit, samples(0.5));
    assert_eq!(a.text, b.text);
    assert_eq!(a.audio.len(), kit.hits.len());
    let c = super::factory_build::kit_item(kit, samples(0.25));
    assert_ne!(a.text, c.text, "other audio is another asset");
}

// ----------------------------------------------------------------------------------------- clips

#[test]
fn every_factory_clip_is_a_note_clip_of_its_table_and_plays_audible_bounded_sound() {
    for def in CLIPS {
        let text = std::fs::read_to_string(clip_file(def)).unwrap();
        let file = load_clip_file(&text).unwrap();
        assert_eq!(file.clip.name.as_deref(), Some(def.name));
        assert_eq!(file.tempo_bpm, def.bpm, "{}", def.name);
        assert_eq!(file.meter, (4, 4));
        // The file is what the table writes (the writer is pure: on every platform alike).
        assert_eq!(
            text,
            clip_text(def),
            "{}: run write_the_factory_library",
            def.name
        );
        let ClipContent::Notes(notes) = &file.clip.content else {
            panic!("{}: not a note clip", def.name);
        };
        assert_eq!(notes.to_vec(), clip_notes(def), "{}", def.name);
        assert!(notes.len() >= 8, "{}: {} notes", def.name, notes.len());
        assert_eq!(file.clip.length, def.bars * 4 * PPQ, "{}", def.name);
        for n in notes.iter() {
            assert!(
                n.tick >= 0 && n.tick + n.length <= file.clip.length,
                "{}",
                def.name
            );
            assert!((24..=96).contains(&n.key), "{}: key {}", def.name, n.key);
            assert!(n.velocity > 0.0 && n.velocity <= 1.0);
        }
        let summary = summarize_item(ItemKind::Clip, &text).unwrap().detail;
        assert_eq!(
            summary,
            format!(
                "{} {}, {} notes",
                def.bars,
                if def.bars == 1 { "bar" } else { "bars" },
                notes.len()
            ),
            "{}",
            def.name
        );
        // The built-in voice of the clip preview plays it: audible and inside full scale.
        let timed = super::clip_preview_ops::timed_notes(&file.clip, file.tempo_bpm);
        assert_eq!(
            timed.len(),
            notes.len(),
            "{}: every note is inside the clip",
            def.name
        );
        let mono = super::clip_preview_ops::render_notes(&timed);
        let s = stats_of(&[mono], 44_100);
        assert!(
            s.finite && s.peak > 0.05 && s.peak <= 1.0,
            "{}: {}",
            def.name,
            s.peak
        );
    }
}

fn loop_file(def: &LoopDef) -> PathBuf {
    shipped().join(loop_path(def.name))
}

#[test]
fn every_factory_loop_is_a_stereo_flac_of_whole_bars_at_its_tagged_tempo() {
    let factory = Factory::open(&shipped()).unwrap();
    for def in LOOPS {
        let clip = clip_of(def);
        let data = atomik_audio_file::decode_file(&loop_file(def)).unwrap();
        assert_eq!(data.sample_rate, RATE, "{}", def.name);
        assert_eq!(data.channels.len(), 2, "{}", def.name);
        assert_eq!(data.frames(), loop_frames(clip), "{}: whole bars", def.name);
        let s = stats_of(&data.channels, data.sample_rate);
        assert!(s.finite, "{}", def.name);
        assert!(
            (0.65..=0.72).contains(&s.peak),
            "{}: peak {}",
            def.name,
            s.peak
        );
        assert!(s.rms_db > -35.0, "{}: {} dB RMS", def.name, s.rms_db);
        // The tags carry the tempo of the clip and, for a pitched loop, a key.
        let (mut tags, mut categories, mut author) = (Vec::new(), Vec::new(), String::new());
        factory.merge(&loop_file(def), &mut tags, &mut categories, &mut author);
        let tempo = format!("{} bpm", clip.bpm);
        assert!(tags.contains(&tempo), "{}: {tags:?}", def.name);
        assert!(def.tags.contains(&tempo.as_str()), "{}", def.name);
        let pitched = clip.category != "Drums";
        let keyed = def
            .tags
            .iter()
            .any(|t| t.ends_with(" minor") || t.ends_with(" major") || t.ends_with(" dorian"));
        assert_eq!(
            keyed, pitched,
            "{}: a key tag on pitched loops only",
            def.name
        );
    }
}

#[test]
fn a_factory_loop_is_the_render_the_generator_makes() {
    // One loop is rendered again and compared with its file (the others would take as long
    // again): the 24-bit file is the render up to the quantising step, and another platform's
    // maths may differ in the last bits of a sample.
    let def = LOOPS
        .iter()
        .find(|l| l.name == "Marimba Triplets Loop")
        .unwrap();
    let planes = render_loop(def);
    let stored = atomik_audio_file::decode_file(&loop_file(def)).unwrap();
    assert_eq!(stored.channels.len(), planes.len());
    for (a, b) in stored.channels.iter().zip(&planes) {
        assert_eq!(a.len(), b.len());
        let worst = a
            .iter()
            .zip(b)
            .fold(0.0f32, |m, (x, y)| m.max((x - y).abs()));
        assert!(worst < 2.0e-3, "{}: {worst}", def.name);
    }
}

#[test]
fn the_factory_patches_are_spread_over_the_instruments_and_the_effects() {
    let mut per_device = std::collections::BTreeMap::new();
    for def in DEFS {
        *per_device.entry(def.device).or_insert(0usize) += 1;
    }
    for instrument in [
        "atomik.poly-synth",
        "atomik.mono-bass",
        "atomik.dual-layer",
        "atomik.fm-synth",
        "atomik.granular",
        "atomik.wavetable-synth",
        "atomik.organ",
        "atomik.semi-modular",
        "atomik.plucked",
    ] {
        let n = per_device.get(instrument).copied().unwrap_or(0);
        assert!(n >= 5, "{instrument} has {n} factory patches");
    }
    assert!(per_device.len() >= 17, "{per_device:?}");
    // The first four kits have nine pads; the later ones have a full set.
    for kit in KITS.iter().skip(4) {
        assert!((12..=16).contains(&kit.hits.len()), "{}", kit.name);
    }
}

#[test]
fn the_drum_clips_play_the_pad_keys_of_the_kits() {
    for def in CLIPS.iter().filter(|c| c.category == "Drums") {
        for n in clip_notes(def) {
            assert!(
                [36, 37, 38, 39, 41, 42, 43, 45, 46].contains(&n.key),
                "{}: key {} is not a pad of the kits",
                def.name,
                n.key
            );
        }
    }
}

#[test]
fn a_clip_whose_pattern_does_not_fill_it_stops_the_writer() {
    let broken = ClipDef {
        name: "Short Lane",
        category: "Drums",
        tags: &[],
        sound: "",
        bpm: 120.0,
        bars: 1,
        pattern: super::factory_build::clips::Pattern::Drums {
            step: 0.25,
            lanes: &[(36, "X...")],
        },
    };
    let caught = std::panic::catch_unwind(|| clip_notes(&broken));
    assert!(caught.is_err());
}

#[test]
fn a_clip_file_that_is_not_an_atomik_clip_is_refused_by_the_reader_the_writer_uses() {
    let result: Result<_, ModelError> = load_clip_file("{}");
    assert!(result.is_err());
}

// --------------------------------------------------------------------------------- drawn tables

#[test]
fn every_drawn_table_is_a_wavetable_patch_with_its_baked_table_beside_it() {
    let registry = default_registry();
    assert_eq!(TABLES.len(), 3);
    for def in TABLES {
        let text = std::fs::read_to_string(table_file(def)).unwrap();
        let snapshot = load_device_item(&text, &registry).unwrap();
        assert_eq!(ItemKind::of(&snapshot), ItemKind::Patch, "{}", def.name);
        let device = snapshot.single_device().unwrap();
        assert_eq!(device.type_id, "atomik.wavetable-synth", "{}", def.name);
        assert_eq!(device.patch_name, def.name);
        assert_eq!(device.zones.len(), 1, "{}: the one table", def.name);
        assert_eq!(snapshot.assets.len(), 1, "{}", def.name);
        for &(param, value) in def.params {
            assert_eq!(
                device.params.get(param).copied(),
                Some(value),
                "{}: {param}",
                def.name
            );
        }
        assert_eq!(
            device.params.get("osc1.table").copied(),
            Some(12.0),
            "{}: oscillator 1 plays the drawn table",
            def.name
        );
        let zone = &device.zones[0];
        let meta = &snapshot.assets[&zone.asset];
        let aligned = if def.phase_safe { "aligned" } else { "plain" };
        assert_eq!(
            meta.original_name,
            format!("Table frames {} {aligned}", def.keys.len()),
            "{}: the name the editor reads the key frames back by",
            def.name
        );
        assert_eq!((meta.channels, meta.sample_rate), (1, RATE), "{}", def.name);
        assert_eq!(meta.frames, 16 * 2048, "{}: sixteen frames", def.name);
        assert_eq!((zone.start, zone.end), (0, meta.frames), "{}", def.name);
        let audio = shipped().join("Patches").join(def.name).join("Audio");
        let data = read_wav_f32(&audio.join(format!("{}.wav", zone.asset))).unwrap();
        assert_eq!(
            content_hash(&data),
            zone.asset,
            "{}: the id is the content",
            def.name
        );
        assert!(
            data.channels[0].iter().all(|s| s.is_finite()),
            "{}",
            def.name
        );
        // The file is the table the recipes bake to (exact bytes on the reference platform).
        #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
        assert_eq!(
            data,
            table_audio(def),
            "{}: run write_the_factory_library",
            def.name
        );
        let again = table_audio(def);
        assert_eq!(again.frames(), data.frames());
    }
}

#[test]
fn opening_the_editor_on_a_drawn_table_shows_its_key_frames() {
    let tmp = Tmp::new("table-load");
    let mut c = core(&tmp);
    for def in TABLES {
        c.load_library_item(&table_file(def), LoadTarget::Default);
        c.wait_background();
        assert!(c.missing_assets().is_empty(), "{:?}", c.missing_assets());
        let device = c
            .doc()
            .devices
            .iter()
            .rev()
            .find(|d| d.type_id == "atomik.wavetable-synth" && d.patch_name == def.name)
            .unwrap_or_else(|| panic!("{} was added", def.name))
            .key
            .clone();
        let data = c
            .wavetable_data(&device)
            .expect("the editor reads the device");
        assert!(data.stored && !data.imported, "{}", def.name);
        assert_eq!(data.keys.len(), def.keys.len(), "{}", def.name);
        assert_eq!(data.phase_safe, def.phase_safe, "{}", def.name);
        assert!(data.plays, "{}: oscillator 1 plays the table", def.name);
        // The frames are the recipes' (aligned when the table is).
        for (got, want) in data.keys.iter().zip(table_keys(def)) {
            let want = if def.phase_safe {
                atomik_dsp::wavetable::edit::align_fundamental(&want)
            } else {
                want
            };
            for n in (0..2048).step_by(41) {
                assert!(
                    (got[n] - want[n]).abs() < 2.0e-3,
                    "{}: sample {n}",
                    def.name
                );
            }
        }
    }
}

#[test]
fn every_drawn_table_plays_a_phrase_with_audible_bounded_sound() {
    for def in TABLES {
        let (_, _, s) = render_item(&table_file(def));
        assert!(s.finite, "{}: not a number somewhere", def.name);
        assert!(s.peak > 0.05, "{}: peak {} is too quiet", def.name, s.peak);
        assert!(s.peak <= 1.0, "{}: peak {} clips", def.name, s.peak);
        assert!(s.rms_db > -45.0, "{}: {} dB RMS", def.name, s.rms_db);
        assert!(s.seconds > 3.0, "{}: {} s", def.name, s.seconds);
    }
}

#[test]
fn a_drawn_table_morph_keeps_its_level_where_the_plain_morph_would_dip() {
    // The pad's second frame starts its fundamental half a cycle after the first: the plain
    // morph cancels the fundamental half way, the aligned one does not.
    let pad = TABLES.iter().find(|t| t.name == "Aligned Saw Pad").unwrap();
    let keys = table_keys(pad);
    let plain = atomik_dsp::wavetable::edit::morph_dip_db(&keys[0], &keys[1], false, 16);
    let safe = atomik_dsp::wavetable::edit::morph_dip_db(&keys[0], &keys[1], true, 16);
    assert!(plain > 3.0, "the plain morph dips {plain} dB");
    assert!(safe < 1.0, "the phase-safe morph dips {safe} dB");
    assert!(pad.phase_safe);
}

// ------------------------------------------------------------------------------------- the folder

#[test]
fn the_factory_folder_stays_small() {
    let total: u64 = walk_sizes(&shipped());
    assert!(total < 25 * 1024 * 1024, "{total} bytes");
    // The audio of the kits is nearly all of it: beside each kit, and in the example that plays one.
    let audio: u64 = KITS
        .iter()
        .map(|k| walk_sizes(&shipped().join("Patches").join(k.name)))
        .chain(
            TABLES
                .iter()
                .map(|t| walk_sizes(&shipped().join("Patches").join(t.name))),
        )
        .chain(LOOPS.iter().map(|l| {
            std::fs::metadata(shipped().join(loop_path(l.name)))
                .unwrap()
                .len()
        }))
        .chain(EXAMPLES.iter().filter_map(|e| {
            let audio = example_root(e).join("Audio");
            audio.is_dir().then(|| walk_sizes(&audio))
        }))
        .sum();
    assert!(audio < total, "{audio} of {total} bytes");
    assert!(
        total - audio < 1280 * 1024,
        "{} bytes of items",
        total - audio
    );
}

fn walk_sizes(dir: &Path) -> u64 {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|e| {
            let e = e.unwrap();
            let meta = e.metadata().unwrap();
            if meta.is_dir() {
                walk_sizes(&e.path())
            } else {
                meta.len()
            }
        })
        .sum()
}

/// The file names of a section and the category each is marked with.
type Listed = Vec<(String, &'static str)>;

#[test]
fn the_factory_items_list_from_the_shipped_folder_with_their_categories() {
    let tmp = Tmp::new("shipped");
    let mut c = core(&tmp);
    c.set_factory_root(Some(shipped()));
    let sections: [(LibrarySection, Listed, FileKind); 4] = [
        (
            LibrarySection::Patches,
            DEFS.iter()
                .map(|d| (format!("{}.atomikpatch", d.name), d.category))
                .chain(
                    KITS.iter()
                        .map(|k| (format!("{}.atomikpatch", k.name), k.category)),
                )
                .chain(
                    TABLES
                        .iter()
                        .map(|d| (format!("{}.atomikpatch", d.name), d.category)),
                )
                .collect(),
            FileKind::Patch,
        ),
        (
            LibrarySection::Containers,
            CONTAINERS
                .iter()
                .map(|d| (format!("{}.atomikcontainer", d.name), d.category))
                .collect(),
            FileKind::Container,
        ),
        (
            LibrarySection::Clips,
            CLIPS
                .iter()
                .map(|d| (format!("{}.atomikclip", d.name), d.category))
                .chain(
                    LOOPS
                        .iter()
                        .map(|l| (format!("{}.flac", l.name), l.category)),
                )
                .collect(),
            FileKind::Clip,
        ),
        (
            LibrarySection::Projects,
            EXAMPLES
                .iter()
                .map(|d| (format!("{}.atomik", d.name), "Example"))
                .chain(
                    EXERCISES
                        .iter()
                        .map(|d| (format!("{}.atomik", d.name), "Exercise")),
                )
                .collect(),
            FileKind::Project,
        ),
    ];
    for (section, wanted, kind) in sections {
        c.browse(BrowseAction::Show(Place::Factory(section)));
        wait(&mut c);
        let listed = rows(&c);
        // The audio of a kit is no row of its own.
        assert_eq!(listed.len(), wanted.len(), "{section:?}: {listed:?}");
        for (name, category) in wanted {
            let row = row_named(&listed, &name);
            assert_eq!(row.categories, [category], "{name}");
            assert_eq!(row.author, AUTHOR);
            if name.ends_with(".flac") {
                assert_eq!(row.kind, FileKind::Audio(AudioFormat::Flac), "{name}");
                assert!(
                    row.tags.iter().any(|t| t.ends_with(" bpm")),
                    "{name}: {:?}",
                    row.tags
                );
            } else {
                assert_eq!(row.kind, kind, "{name}");
            }
        }
    }
}

#[test]
fn loading_a_factory_kit_brings_its_audio_into_the_project() {
    let tmp = Tmp::new("kit-load");
    let mut c = core(&tmp);
    let kit = &KITS[0];
    c.load_library_item(&kit_file(kit), LoadTarget::Default);
    c.wait_background();
    assert!(c.missing_assets().is_empty(), "{:?}", c.missing_assets());
    let drum = c
        .doc()
        .devices
        .iter()
        .find(|d| d.type_id == "atomik.drum-machine")
        .expect("the kit's drum machine");
    assert_eq!(drum.zones.len(), kit.hits.len());
    for zone in &drum.zones {
        assert!(c.doc().assets.contains_key(&zone.asset), "the pool entry");
        assert!(
            c.song_assets().contains_key(&zone.asset),
            "loaded for the engine"
        );
    }
    // The factory folder itself is untouched by loading from it.
    assert!(
        kit_file(kit).is_file()
            && shipped()
                .join("Patches")
                .join(kit.name)
                .join("Audio")
                .is_dir()
    );
}

#[test]
fn loading_a_factory_container_adds_it_with_its_inside() {
    let tmp = Tmp::new("container-load");
    let mut c = core(&tmp);
    let def = CONTAINERS.iter().find(|d| !d.chain).unwrap();
    c.load_library_item(&container_file(def), LoadTarget::Default);
    c.wait_background();
    let container = c
        .doc()
        .devices
        .iter()
        .find(|d| d.type_id == atomik_model::CONTAINER_TYPE)
        .expect("the container");
    assert_eq!(
        container.inner.as_ref().unwrap().devices.len(),
        def.parts.len()
    );
    assert_eq!(container.name, def.name);
}

/// Rewrites the shipped files from the tables (see `app_core_factory_build.rs`).
#[test]
#[ignore = "writes the factory folder: ATOMIK_WRITE_FACTORY=1"]
fn write_the_factory_library() {
    assert!(
        std::env::var_os("ATOMIK_WRITE_FACTORY").is_some(),
        "set ATOMIK_WRITE_FACTORY=1 to rewrite the factory folder"
    );
    write_all(&shipped());
}

/// The kits of the shipped folder as the writer builds them: the item text and the audio beside
/// it. Reading them (instead of rendering them again) makes an example's text the same on every
/// platform.
fn shipped_kits() -> Vec<(&'static str, KitBuilt)> {
    let registry = default_registry();
    KITS.iter()
        .map(|kit| {
            let text = std::fs::read_to_string(kit_file(kit)).unwrap();
            let snapshot = load_device_item(&text, &registry).unwrap();
            let audio = snapshot
                .assets
                .keys()
                .map(|hash| {
                    let path = shipped()
                        .join("Patches")
                        .join(kit.name)
                        .join("Audio")
                        .join(format!("{hash}.wav"));
                    (hash.clone(), read_wav_f32(&path).unwrap())
                })
                .collect();
            (kit.name, KitBuilt { text, audio })
        })
        .collect()
}

/// Rewrites only the example projects of the shipped folder from the tables and the shipped kits
/// (the quick way to work on an example: `write_the_factory_library` renders the kits again).
#[test]
#[ignore = "writes the factory folder: ATOMIK_WRITE_FACTORY=1"]
fn write_the_example_projects() {
    assert!(
        std::env::var_os("ATOMIK_WRITE_FACTORY").is_some(),
        "set ATOMIK_WRITE_FACTORY=1 to rewrite the factory folder"
    );
    write_examples(&shipped(), &shipped_kits());
    std::fs::write(shipped().join(MANIFEST), manifest_text()).unwrap();
}

/// Renders the preview phrase of every factory patch, kit and container into
/// `ATOMIK_FACTORY_RENDER_DIR` as `<name>.wav`, with a `report.txt` of the levels: the way to
/// listen to the library.
#[test]
#[ignore = "writes files: ATOMIK_FACTORY_RENDER_DIR=<folder>"]
fn render_the_factory_library_to_wav() {
    let dir = PathBuf::from(
        std::env::var_os("ATOMIK_FACTORY_RENDER_DIR")
            .expect("set ATOMIK_FACTORY_RENDER_DIR to a folder"),
    );
    std::fs::create_dir_all(&dir).unwrap();
    let mut report = String::new();
    let mut items: Vec<(&str, &str, PathBuf)> = Vec::new();
    for def in DEFS {
        items.push((def.name, def.device, patch_file(def)));
    }
    for kit in KITS {
        items.push((kit.name, "drum kit", kit_file(kit)));
    }
    for def in CONTAINERS {
        items.push((def.name, "container", container_file(def)));
    }
    for (name, what, path) in items {
        let (planes, rate, s) = render_item(&path);
        let data = AudioData::new(rate, planes).unwrap();
        write_wav_f32(&dir.join(format!("{name}.wav")), &data).unwrap();
        report.push_str(&format!(
            "{:<20} {:<18} peak {:6.3} rms {:6.1} dB bright {:5.3} {:4.1} s\n",
            name, what, s.peak, s.rms_db, s.brightness, s.seconds
        ));
    }
    // The example projects, bounced whole.
    for def in EXAMPLES {
        let doc = load_example(def);
        let rendered = render_doc_in(
            &doc,
            &default_registry(),
            &ProjectOptions::default(),
            Some(&example_root(def)),
        )
        .unwrap();
        let rate = rendered.sample_rate;
        let s = stats_of(&rendered.channels, rate);
        let data = AudioData::new(rate, rendered.channels).unwrap();
        write_wav_f32(&dir.join(format!("{}.wav", def.name)), &data).unwrap();
        report.push_str(&format!(
            "{:<20} {:<18} peak {:6.3} rms {:6.1} dB bright {:5.3} {:4.1} s
",
            def.name, "example", s.peak, s.rms_db, s.brightness, s.seconds
        ));
    }
    // Each track of each example heard alone, to balance the mix.
    for def in EXAMPLES {
        for voice in def.voices {
            let mut doc = Document::new(load_example(def));
            let registry = default_registry();
            let heard = doc
                .doc()
                .devices
                .iter()
                .find(|d| d.name == voice.name)
                .map(|d| d.key.clone())
                .unwrap();
            for track in doc.doc().song.tracks.clone() {
                if track.device != heard && !track.is_automation_only() {
                    doc.apply(
                        Command::Song(SongCommand::SetTrackFlags {
                            device: track.device.clone(),
                            muted: true,
                            solo: false,
                            armed: false,
                        }),
                        &registry,
                    )
                    .unwrap();
                }
            }
            let rendered = render_doc_in(
                doc.doc(),
                &registry,
                &ProjectOptions::default(),
                Some(&example_root(def)),
            )
            .unwrap();
            let s = stats_of(&rendered.channels, rendered.sample_rate);
            report.push_str(&format!(
                "{:<20} {:<18} peak {:6.3} rms {:6.1} dB bright {:5.3} {:4.1} s
",
                def.name, voice.name, s.peak, s.rms_db, s.brightness, s.seconds
            ));
            let data = AudioData::new(rendered.sample_rate, rendered.channels).unwrap();
            let file = format!("{} - {}.wav", def.name, voice.name);
            write_wav_f32(&dir.join(file), &data).unwrap();
        }
    }
    // And every sample of every kit, with the same figures.
    for kit in KITS {
        for hit in kit.hits {
            let data = render_hit(kit, hit);
            write_wav_f32(&dir.join(format!("{}.wav", hit.name)), &data).unwrap();
            let s = stats_of(&data.channels, data.sample_rate);
            report.push_str(&format!(
                "{:<20} {:<18} peak {:6.3} rms {:6.1} dB bright {:5.3} {:4.2} s\n",
                hit.name, "kit sample", s.peak, s.rms_db, s.brightness, s.seconds
            ));
        }
    }
    std::fs::write(dir.join("report.txt"), report).unwrap();
}

#[test]
fn every_factory_patch_applies_in_place_to_a_device_of_its_type() {
    let registry = default_registry();
    for def in DEFS {
        let mut doc = Document::new(empty_doc());
        let key = DeviceKey("d".to_string());
        doc.apply(
            Command::AddDevice {
                index: usize::MAX,
                type_id: def.device.to_string(),
                key: Some(key.clone()),
            },
            &registry,
        )
        .unwrap();
        let text = std::fs::read_to_string(patch_file(def)).unwrap();
        let snapshot = load_device_item(&text, &registry).unwrap();
        doc.apply(
            Command::Workflow(WorkflowCommand::ApplyPatch {
                device: key.clone(),
                snapshot,
            }),
            &registry,
        )
        .unwrap_or_else(|e| panic!("{}: {e}", def.name));
        let device = doc.doc().resolve(&key).unwrap();
        assert_eq!(device.patch_name, def.name);
        for &(param, value) in def.params {
            assert_eq!(
                device.params.get(param).copied(),
                Some(value),
                "{}",
                def.name
            );
        }
    }
}

// ------------------------------------------------------------------------ the example projects

fn example_file(def: &ExampleDef) -> PathBuf {
    shipped().join(project_path(def.name))
}

fn example_root(def: &ExampleDef) -> PathBuf {
    shipped().join("Projects").join(def.name)
}

fn load_example(def: &ExampleDef) -> atomik_model::RackDoc {
    let text = std::fs::read_to_string(example_file(def)).unwrap();
    atomik_model::load_project(&text, &default_registry())
        .unwrap_or_else(|e| panic!("{}: {e}", def.name))
}

/// Whether the device or anything inside it is a plugin.
fn holds_plugin(device: &atomik_model::RackDevice) -> bool {
    device.plugin.is_some()
        || device
            .inner
            .as_ref()
            .is_some_and(|i| i.devices.iter().any(holds_plugin))
}

/// The clips of every lane of a document's song.
fn all_clips(doc: &atomik_model::RackDoc) -> Vec<atomik_model::Clip> {
    doc.song
        .tracks
        .iter()
        .flat_map(|t| t.lanes.iter())
        .flat_map(|l| l.clips.iter().cloned())
        .collect()
}

/// The params the automation lanes of a document drive.
fn lane_params(doc: &atomik_model::RackDoc) -> Vec<String> {
    doc.song
        .tracks
        .iter()
        .flat_map(|t| t.lanes.iter())
        .filter_map(|l| match &l.kind {
            atomik_model::LaneKind::Automation(p) => Some(p.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn the_example_files_are_what_the_tables_build() {
    assert_eq!(EXAMPLES.len(), 3);
    let kits = shipped_kits();
    for def in EXAMPLES {
        let built = build_example(def, &kits);
        let on_disk = std::fs::read_to_string(example_file(def)).unwrap();
        assert_eq!(
            on_disk, built.text,
            "{}: run write_the_example_projects",
            def.name
        );
        // The folder holds the project and, when it has samples, exactly their audio.
        let mut audio: Vec<String> = built
            .audio
            .iter()
            .map(|(hash, _)| format!("{hash}.wav"))
            .collect();
        audio.sort();
        let project = format!("{}.atomik", def.name);
        if audio.is_empty() {
            assert_eq!(names_in(&example_root(def)), [project], "{}", def.name);
        } else {
            assert_eq!(
                names_in(&example_root(def)),
                ["Audio".to_owned(), project],
                "{}",
                def.name
            );
            assert_eq!(
                names_in(&example_root(def).join("Audio")),
                audio,
                "{}",
                def.name
            );
        }
    }
    // The Projects folder holds the examples and the folder of the exercises, nothing else.
    let mut folders: Vec<String> = EXAMPLES.iter().map(|d| d.name.to_owned()).collect();
    folders.push("Exercises".to_owned());
    folders.sort();
    assert_eq!(names_in(&shipped().join("Projects")), folders);
}

#[test]
fn every_example_is_short_and_uses_only_built_in_devices_and_factory_content() {
    let registry = default_registry();
    let kit_samples: std::collections::BTreeSet<String> = shipped_kits()
        .iter()
        .flat_map(|(_, kit)| kit.audio.iter().map(|(hash, _)| hash.clone()))
        .collect();
    for def in EXAMPLES {
        let doc = load_example(def);
        let bars = doc.song.end / (4 * PPQ);
        assert!((16..=32).contains(&bars), "{}: {bars} bars", def.name);
        assert_eq!(doc.song.end % (4 * PPQ), 0, "{}", def.name);
        assert!((doc.tempo_bpm - def.bpm).abs() < 1e-9, "{}", def.name);
        assert_eq!(doc.info.title, def.name);
        assert_eq!(doc.info.author, AUTHOR);
        assert!(doc.info.notes.len() > 100, "{}: a description", def.name);
        assert!(doc.song.tracks.len() >= 4, "{}", def.name);
        for d in &doc.devices {
            assert!(!holds_plugin(d), "{}: {} is a plugin", def.name, d.name);
            assert!(
                registry.descriptor(&d.type_id).is_some(),
                "{}: {} is not a built-in device",
                def.name,
                d.type_id
            );
        }
        // Every sample is one of a factory kit's, and the folder holds each.
        for hash in doc.assets.keys() {
            assert!(kit_samples.contains(hash), "{}: {hash}", def.name);
            let file = example_root(def).join("Audio").join(format!("{hash}.wav"));
            assert!(file.is_file(), "{}: {hash}", def.name);
        }
        // Nothing plays past the end of the song.
        for clip in all_clips(&doc) {
            assert!(clip.start + clip.length <= doc.song.end, "{}", def.name);
        }
        for track in &doc.song.tracks {
            let any = track.lanes.iter().any(|l| !l.clips.is_empty());
            assert!(any, "{}: {} is empty", def.name, track.device);
        }
    }
}

#[test]
fn each_example_shows_its_own_side_of_the_program() {
    let by_name = |name: &str| {
        let def = EXAMPLES.iter().find(|d| d.name == name).unwrap();
        load_example(def)
    };
    let beat = by_name("Basalt Beat");
    assert!(
        beat.devices
            .iter()
            .any(|d| d.type_id == "atomik.drum-machine" && !d.zones.is_empty())
    );
    assert!(!beat.assets.is_empty(), "a sampled kit");
    assert!(all_clips(&beat).iter().any(|c| c.loop_length.is_some()));
    assert!(beat.console.master.is_some());

    let modular = by_name("Moonrise Modular");
    let containers = modular
        .devices
        .iter()
        .filter(|d| d.type_id == atomik_model::CONTAINER_TYPE)
        .count();
    assert!(
        containers >= 5,
        "modular instruments and send effects: {containers}"
    );
    assert!(
        modular.console.returns.iter().flatten().count() >= 2,
        "two send effects"
    );
    let lanes = lane_params(&modular);
    assert!(lanes.iter().any(|p| p.starts_with("macro")), "{lanes:?}");

    let mix = by_name("Bus Room");
    assert!(mix.console.buses.len() >= 2, "buses");
    assert!(mix.console.vcas.len() >= 2, "groups");
    assert!(!mix.song.org.groups.is_empty(), "a track folder");
    assert!(
        !mix.console.folder_routes.is_empty(),
        "a folder that plays into a bus"
    );
    let lanes = lane_params(&mix);
    assert!(lanes.iter().any(|p| p.starts_with("vca.")), "{lanes:?}");
    assert!(lanes.iter().any(|p| p == "fader"), "{lanes:?}");
    assert!(lanes.iter().any(|p| p == "filter.cutoff"), "{lanes:?}");
}

#[test]
fn every_example_bounces_to_audible_bounded_sound() {
    let registry = default_registry();
    for def in EXAMPLES {
        let doc = load_example(def);
        let root = example_root(def);
        let rendered =
            render_doc_in(&doc, &registry, &ProjectOptions::default(), Some(&root)).unwrap();
        let rate = rendered.sample_rate;
        let stats = stats_of(&rendered.channels, rate);
        let (peak, rms) = (stats.peak, stats.rms_db);
        eprintln!(
            "{}: peak {peak:.3} rms {rms:.1} dB {:.1} s",
            def.name, stats.seconds
        );
        assert!(stats.finite, "{}", def.name);
        assert!(peak > 0.2 && peak <= 1.0, "{}: peak {peak}", def.name);
        assert!(rms > -30.0, "{}: rms {rms} dB", def.name);
        // The song's length plus a bounded tail.
        let song = (def.bars * 4) as f32 * 60.0 / def.bpm as f32;
        assert!(
            stats.seconds >= song && stats.seconds < song + 12.0,
            "{}: {} s for a song of {song} s",
            def.name,
            stats.seconds
        );
        // The whole song sounds: no four seconds of silence in it.
        let song_frames = (song * rate as f32) as usize;
        let left = &rendered.channels[0];
        for (n, chunk) in left[..song_frames.min(left.len())]
            .chunks(rate as usize * 4)
            .enumerate()
        {
            let level = chunk.iter().fold(0.0f32, |p, s| p.max(s.abs()));
            assert!(level > 0.01, "{}: silent from second {}", def.name, n * 4);
        }
    }
}

#[test]
fn an_example_opens_as_a_new_unsaved_song_and_the_factory_copy_stays() {
    let tmp = Tmp::new("example-open");
    for def in EXAMPLES {
        let mut c = core(&tmp);
        // A factory path has no `..` in it, as the one the program finds has not.
        let root = std::fs::canonicalize(shipped()).unwrap();
        c.set_factory_root(Some(root.clone()));
        let file = root.join(project_path(def.name));
        let before = std::fs::read(&file).unwrap();
        c.open(&file).unwrap();
        assert_eq!(c.file(), None, "{}", def.name);
        assert!(!c.is_dirty());
        assert!(c.title().contains(def.name), "{}", c.title());
        assert!(c.doc().song.tracks.len() >= 4);
        says(&c, "new song");
        // The audio of a sampled kit came along.
        c.wait_background();
        assert!(c.missing_assets().is_empty(), "{:?}", c.missing_assets());
        // Save has no file to write to, and an edit and Save As elsewhere leave the copy alone.
        assert!(matches!(c.save(), Err(AppError::NoPath)));
        c.apply_command(Command::SetTempo(100.0)).unwrap();
        c.save_as(&tmp.path("mine.atomik")).unwrap();
        c.wait_background();
        assert_eq!(std::fs::read(&file).unwrap(), before, "{}", def.name);
        assert!(c.recent().iter().all(|p| p != &file));
    }
}

#[test]
fn the_factory_projects_list_and_a_pick_asks_the_shell_to_open_them() {
    let tmp = Tmp::new("example-list");
    let mut c = core(&tmp);
    c.set_factory_root(Some(shipped()));
    c.browse(BrowseAction::Show(Place::Factory(LibrarySection::Projects)));
    wait(&mut c);
    let listed = rows(&c);
    assert_eq!(listed.len(), EXAMPLES.len() + EXERCISES.len(), "{listed:?}");
    for def in EXAMPLES {
        let row = row_named(&listed, &format!("{}.atomik", def.name));
        assert_eq!(row.kind, FileKind::Project);
        assert_eq!(row.categories, ["Example"]);
        assert_eq!(row.author, AUTHOR);
        c.load_library_item(&row.path, LoadTarget::Default);
        assert_eq!(c.take_open_request(), Some(row.path.clone()));
    }
}

// ------------------------------------------------------------------------ the genre templates

use super::factory_build::templates::{
    BARS, TEMPLATE_AUTHOR, TEMPLATES, TemplateDef, build_template, build_with, template_path,
};
use super::factory_build::write_templates;
use atomik_model::{StemKind, stem_sources};
use atomik_render::export::{ExportRequest, ExportSpan, render_export};
use atomik_render::loudness::{LoudnessReport, measure};
use atomik_render::plugin_pass::RenderControl;
use atomik_render::project::PluginBounce;
use atomik_render::stems::{StemRequest, StemStrip, render_stems};

fn template_file(def: &TemplateDef) -> PathBuf {
    shipped().join(template_path(def.name))
}

fn load_template(def: &TemplateDef) -> atomik_model::RackDoc {
    let text = std::fs::read_to_string(template_file(def)).unwrap();
    atomik_model::load_project(&text, &default_registry())
        .unwrap_or_else(|e| panic!("{}: {e}", def.name))
}

/// The tick where bar `bar` (the first is 1) starts, in 4/4.
fn bar_ticks(bar: i64) -> i64 {
    (bar - 1) * 4 * PPQ
}

/// Rewrites only the template projects of the shipped folder from the tables.
#[test]
#[ignore = "writes the factory folder: ATOMIK_WRITE_FACTORY=1"]
fn write_the_template_projects() {
    assert!(
        std::env::var_os("ATOMIK_WRITE_FACTORY").is_some(),
        "set ATOMIK_WRITE_FACTORY=1 to rewrite the factory folder"
    );
    write_templates(&shipped());
}

#[test]
fn the_template_files_are_what_the_tables_build() {
    assert_eq!(TEMPLATES.len(), 6);
    for def in TEMPLATES {
        let on_disk = std::fs::read_to_string(template_file(def)).unwrap();
        assert_eq!(
            on_disk,
            build_template(def),
            "{}: run write_the_template_projects",
            def.name
        );
        // A template holds its project and nothing else: no audio of its own.
        assert_eq!(
            names_in(&shipped().join("Templates").join(def.name)),
            [format!("{}.atomik", def.name)],
            "{}",
            def.name
        );
    }
    let mut folders: Vec<String> = TEMPLATES.iter().map(|d| d.name.to_owned()).collect();
    folders.sort();
    assert_eq!(names_in(&shipped().join("Templates")), folders);
    // The build is deterministic.
    for def in TEMPLATES {
        assert_eq!(build_template(def), build_template(def), "{}", def.name);
    }
}

#[test]
fn every_template_has_a_tempo_a_key_sections_tracks_scenes_a_mix_and_song_information() {
    let registry = default_registry();
    let names: Vec<&str> = TEMPLATES.iter().map(|d| d.name).collect();
    assert_eq!(
        names,
        [
            "Hip-Hop Boom Bap",
            "House",
            "Techno",
            "Synthwave",
            "Lo-fi",
            "Ambient"
        ]
    );
    for def in TEMPLATES {
        let doc = load_template(def);
        let name = def.name;
        assert!(doc.validate().is_ok(), "{name}: {:?}", doc.validate());
        // The tempo, the key and the length.
        assert!((doc.tempo_bpm - def.bpm).abs() < 1e-9, "{name}");
        assert_eq!(doc.song.end, bar_ticks(BARS + 1 + def.end_bars), "{name}");
        let key = doc
            .song
            .harmony
            .key
            .unwrap_or_else(|| panic!("{name}: a key"));
        assert_eq!((key.root, key.scale), def.key, "{name}");
        // The sections: ranges on the 8-bar grid that follow each other to the end.
        let ranges = &doc.song.ranges;
        assert!(
            (5..=8).contains(&ranges.len()),
            "{name}: {} sections",
            ranges.len()
        );
        let mut at = 0;
        for r in ranges {
            assert_eq!(r.start, at, "{name}: {}", r.name);
            assert_eq!((r.end - r.start) % (8 * 4 * PPQ), 0, "{name}: {}", r.name);
            assert!(
                [
                    "Intro", "Verse", "Build", "Chorus", "Drop", "Break", "Swell", "Outro"
                ]
                .contains(&r.name.as_str()),
                "{name}: {}",
                r.name
            );
            assert!(r.color.is_some(), "{name}");
            at = r.end;
        }
        assert_eq!(at, bar_ticks(BARS + 1), "{name}");
        assert_eq!(
            ranges.first().map(|r| r.name.as_str()),
            Some("Intro"),
            "{name}"
        );
        assert_eq!(
            ranges.last().map(|r| r.name.as_str()),
            Some("Outro"),
            "{name}"
        );
        assert!(ranges.iter().any(|r| r.name == "Break"), "{name}");
        // The tracks: 4 to 7, named, coloured, each with clips, on built-in devices only.
        let tracks = &doc.song.tracks;
        assert!(
            (4..=7).contains(&tracks.len()),
            "{name}: {} tracks",
            tracks.len()
        );
        for track in tracks {
            let label = doc.device(&track.device).map(|d| d.name.clone()).unwrap();
            assert!(label.len() > 1, "{name}");
            assert!(
                doc.song.shown_color(&track.device).is_some(),
                "{name}: {label}"
            );
            assert!(
                track.lanes.iter().any(|l| !l.clips.is_empty()),
                "{name}: {label} has no clips"
            );
        }
        for d in &doc.devices {
            assert!(!holds_plugin(d), "{name}: {} is a plugin", d.name);
            assert!(
                registry.descriptor(&d.type_id).is_some(),
                "{name}: {}",
                d.type_id
            );
        }
        // The drums are the drum machine, with no audio of its own.
        let drum_machines = doc
            .devices
            .iter()
            .filter(|d| d.type_id == "atomik.drum-machine")
            .count();
        assert_eq!(drum_machines, 2, "{name}: a kick and a kit");
        assert!(doc.assets.is_empty(), "{name}: no audio");
        // Nothing plays past the end, and every note clip holds notes.
        for clip in all_clips(&doc) {
            assert!(clip.start + clip.length <= doc.song.end, "{name}");
            if let atomik_model::ClipContent::Notes(n) = &clip.content {
                assert!(!n.is_empty(), "{name}");
            }
        }
        // The sends: a space reverb and an echo on two returns, and tracks that send to them.
        let returns: Vec<&str> = doc
            .console
            .returns
            .iter()
            .flatten()
            .filter_map(|k| doc.device(k))
            .map(|d| d.type_id.as_str())
            .collect();
        assert_eq!(returns, ["atomik.space-reverb", "atomik.echo"], "{name}");
        let sending = |param: &str| {
            doc.console
                .channels
                .iter()
                .filter(|c| {
                    doc.device(&c.channel)
                        .is_some_and(|d| d.params.get(param).is_some_and(|v| *v > 0.5))
                })
                .count()
        };
        assert!(sending("send1.on") >= 3, "{name}");
        assert!(sending("send2.on") >= 1, "{name}");
        // The master: a glue compressor and a limiter at -1 dBTP.
        let master = doc.console.master.clone().unwrap();
        let chain = atomik_model::insert_chain(&doc, &registry, &master);
        let types: Vec<&str> = chain
            .iter()
            .filter_map(|k| doc.device(k))
            .map(|d| d.type_id.as_str())
            .collect();
        assert_eq!(types, ["atomik.compressor", "atomik.mastering"], "{name}");
        let limiter = doc.device(&chain[1]).unwrap();
        assert!((limiter.params["ceiling"] + 1.0).abs() < 1e-6, "{name}");
        // The bass has the strip EQ on and ducks from the kick.
        let by_name = |wanted: &str| {
            doc.devices
                .iter()
                .find(|d| d.name == wanted)
                .unwrap_or_else(|| panic!("{name}: no device named {wanted}"))
        };
        let bass = by_name(def.bass);
        let channel = doc.console.channel_of(&bass.key).unwrap().channel.clone();
        assert!(
            doc.device(&channel).unwrap().params["eq.on"] > 0.5,
            "{name}"
        );
        let duckers = atomik_model::duck_from::duckers_of(&doc, &registry, &bass.key);
        assert_eq!(duckers.len(), 1, "{name}");
        assert_eq!(
            duckers[0].source.as_ref(),
            Some(&by_name(def.kick).key),
            "{name}"
        );
        // The launcher is filled: three scenes or more, each with slots, all named.
        let launcher = &doc.song.launcher;
        assert!(launcher.scenes.len() >= 3, "{name}");
        for (row, scene) in launcher.scenes.iter().enumerate() {
            assert!(!scene.name.is_empty(), "{name}");
            assert!(
                launcher.clips().any(|(_, r, _)| r == row),
                "{name}: scene {row}"
            );
        }
        // The song information.
        assert_eq!(doc.info.title, def.name);
        assert_eq!(doc.info.author, TEMPLATE_AUTHOR);
        assert!(doc.info.notes.len() > 200, "{name}: a note");
    }
}

/// The RMS in dBFS of the blocks of 50 ms of `audio` between the frames `from` and `to` that
/// sound (above -60 dBFS), both channels together: the level of a track while it plays.
fn sounding_rms_db(audio: &AudioData, from: usize, to: usize) -> f32 {
    let block = (audio.sample_rate as usize / 20).max(1);
    let (mut sum, mut blocks) = (0.0f64, 0usize);
    let mut at = from;
    while at + block <= to.min(audio.frames()) {
        let power: f64 = audio
            .channels
            .iter()
            .map(|c| {
                c[at..at + block]
                    .iter()
                    .map(|s| f64::from(*s).powi(2))
                    .sum::<f64>()
            })
            .sum::<f64>()
            / (block * audio.channels.len()) as f64;
        if power > 1e-6 {
            sum += power;
            blocks += 1;
        }
        at += block;
    }
    if blocks == 0 {
        return -120.0;
    }
    (10.0 * (sum / blocks as f64).log10()) as f32
}

/// What the levels window of a template measured: the sounding level of each channel in the
/// second half of the 16 bars, and the loudness of the master over all of them.
struct Levels {
    tracks: Vec<(String, f32)>,
    master: LoudnessReport,
}

fn measure_levels(def: &TemplateDef) -> Levels {
    measure_doc(def, &load_template(def))
}

fn measure_doc(def: &TemplateDef, doc: &atomik_model::RackDoc) -> Levels {
    let doc = doc.clone();
    let registry = default_registry();
    let sources: Vec<_> = stem_sources(&doc, &registry)
        .into_iter()
        .filter(|s| matches!(s.kind, StemKind::Channel | StemKind::Master))
        .collect();
    let request = StemRequest {
        span: ExportSpan::Range(bar_ticks(def.loud), bar_ticks(def.loud + 16)),
        tail_seconds: 0.0,
        strip: StemStrip::Full,
        sources,
    };
    let mut stems = Vec::new();
    render_stems(
        &doc,
        &registry,
        (&ProjectOptions::default(), None),
        &mut PluginBounce::default(),
        &request,
        (RenderControl::default(), &mut |stem| {
            stems.push(stem);
            Ok(())
        }),
    )
    .unwrap()
    .unwrap();
    let mut tracks = Vec::new();
    let mut master = LoudnessReport::default();
    for stem in &stems {
        assert!(
            stem.audio.channels.iter().flatten().all(|s| s.is_finite()),
            "{}: {}",
            def.name,
            stem.source.name
        );
        if stem.source.kind == StemKind::Master {
            master = measure(&stem.audio);
        } else {
            let half = stem.audio.frames() / 2;
            tracks.push((
                stem.source.name.clone(),
                sounding_rms_db(&stem.audio, half, stem.audio.frames()),
            ));
        }
    }
    Levels { tracks, master }
}

/// Where each track of a template (kick, drums, bass, chords, lead, texture) is aimed: near
/// -18 dBFS RMS, the kick and the bass a little above, the texture a little below.
const TARGETS: [f32; 6] = [-16.0, -19.0, -17.0, -19.0, -18.0, -21.0];
/// Where the master of a template is aimed.
const TARGET_LUFS: f32 = -14.0;

/// Tries levels on every template and prints the `(fader, trim)` of every track and the limiter
/// input that land on [`TARGETS`] and [`TARGET_LUFS`]: the numbers the tables are set from.
#[test]
#[ignore = "prints the levels of the templates: ATOMIK_CALIBRATE_ROUNDS=3"]
fn calibrate_the_template_levels() {
    let rounds: usize = std::env::var("ATOMIK_CALIBRATE_ROUNDS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(3);
    for def in TEMPLATES {
        let mut mix: Vec<(f32, f32)> = def.tracks.iter().map(|t| (t.voice.level, t.trim)).collect();
        let mut master = def.master_input;
        for round in 0..=rounds {
            let text = build_with(def, &mix, master);
            let doc = atomik_model::load_project(&text, &default_registry()).unwrap();
            let levels = measure_doc(def, &doc);
            let lufs = levels.master.integrated_lufs.unwrap_or(-99.0);
            eprintln!("{} round {round}: {}", def.name, levels.master.summary());
            for (i, (name, db)) in levels.tracks.iter().enumerate() {
                eprintln!(
                    "    {name}: {db:.1} dBFS RMS (fader {:.1}, trim {:.1})",
                    mix[i].0, mix[i].1
                );
            }
            if round == rounds {
                break;
            }
            for (i, (_, db)) in levels.tracks.iter().enumerate() {
                let total = mix[i].0 + mix[i].1 + (TARGETS[i] - db);
                let fader = total.clamp(-30.0, 0.0);
                mix[i] = (fader, (total - fader).clamp(-24.0, 24.0));
            }
            master = (master + (TARGET_LUFS - lufs)).clamp(-24.0, 24.0);
        }
        eprintln!("RESULT {}: master_input {master:.1}", def.name);
        for (track, (fader, trim)) in def.tracks.iter().zip(&mix) {
            eprintln!(
                "RESULT   {}: level {fader:.1} trim {trim:.1}",
                track.voice.name
            );
        }
    }
}

#[test]
fn the_tracks_of_a_template_sit_near_minus_18_dbfs_and_the_master_near_minus_14_lufs() {
    for def in TEMPLATES {
        let levels = measure_levels(def);
        let name = def.name;
        for (track, db) in &levels.tracks {
            assert!(
                (-23.0..=-13.0).contains(db),
                "{name}: {track} is at {db:.1} dBFS RMS"
            );
        }
        let lufs = levels.master.integrated_lufs.unwrap_or(-99.0);
        assert!(
            (-20.0..=-10.0).contains(&lufs),
            "{name}: {lufs:.1} LUFS ({})",
            levels.master.summary()
        );
        assert!(
            (-16.5..=-12.0).contains(&lufs),
            "{name}: aimed at -14 LUFS, got {lufs:.1}"
        );
        let peak = levels.master.true_peak_dbtp.unwrap_or(0.0);
        assert!(peak <= -0.9, "{name}: {peak:.2} dBTP");
    }
}

#[test]
fn every_template_renders_its_first_eight_bars_to_a_finite_audible_master() {
    let registry = default_registry();
    for def in TEMPLATES {
        let doc = load_template(def);
        let rendered = render_export(
            &doc,
            &registry,
            (&ProjectOptions::default(), None),
            &mut PluginBounce::default(),
            &ExportRequest {
                span: ExportSpan::Range(0, bar_ticks(9)),
                tail_seconds: 0.0,
            },
            RenderControl::default(),
        )
        .unwrap()
        .unwrap();
        assert!(
            rendered.warnings.is_empty(),
            "{}: {:?}",
            def.name,
            rendered.warnings
        );
        let stats = stats_of(&rendered.audio.channels, rendered.audio.sample_rate);
        assert!(stats.finite, "{}", def.name);
        assert!(
            stats.peak > 0.05 && stats.peak <= 1.0,
            "{}: {}",
            def.name,
            stats.peak
        );
        assert!(stats.rms_db > -45.0, "{}: {} dB", def.name, stats.rms_db);
        let seconds = 8.0 * 4.0 * 60.0 / def.bpm;
        assert!(
            (f64::from(stats.seconds) - seconds).abs() < 0.05,
            "{}",
            def.name
        );
    }
}

#[test]
fn the_genre_templates_lead_the_template_list_and_open_as_new_songs() {
    let tmp = Tmp::new("genre-list");
    let mut c = core(&tmp);
    assert!(c.templates().is_empty());
    let root = std::fs::canonicalize(shipped()).unwrap();
    c.set_factory_root(Some(root.clone()));
    assert!(c.reload_templates());
    let listed: Vec<String> = c.templates().iter().map(|t| t.name.clone()).collect();
    assert_eq!(
        listed,
        [
            "Ambient",
            "Hip-Hop Boom Bap",
            "House",
            "Lo-fi",
            "Synthwave",
            "Techno"
        ]
    );
    // A template of the user's own folder comes after them.
    let dir = c.templates_dir().unwrap();
    write(&dir.join("Mine.atomik"), &build_template(&TEMPLATES[1]));
    assert!(c.reload_templates());
    assert_eq!(c.templates().len(), 7);
    assert_eq!(c.templates()[6].name, "Mine");
    // Each shows its card and opens as a new, unsaved song with its six tracks.
    let genre: Vec<TemplateEntry> = c.templates()[..6].to_vec();
    for entry in genre {
        let def = TEMPLATES.iter().find(|d| d.name == entry.name).unwrap();
        let card = c.template_preview(&entry.path).unwrap();
        assert_eq!(card.tracks.len(), 6, "{}", def.name);
        assert!((card.tempo_bpm - def.bpm).abs() < 1e-9);
        assert_eq!(card.meter, (4, 4));
        if def.name == "Techno" {
            // The card of the start screen golden.
            assert_eq!(
                card.tracks,
                ["Kick", "Drums", "Acid Bass", "Stabs", "Lead", "Pulse"]
            );
        }
        let before = std::fs::read(&entry.path).unwrap();
        c.open_template(&entry.path).unwrap();
        assert_eq!(c.file(), None);
        assert_eq!(c.doc().song.tracks.len(), 6);
        assert_eq!(c.doc().info.title, def.name);
        assert!(matches!(c.save(), Err(AppError::NoPath)));
        assert_eq!(std::fs::read(&entry.path).unwrap(), before);
    }
}

#[test]
fn every_tab_instrument_maps_to_a_factory_plucked_patch() {
    let plucked: Vec<&str> = DEFS
        .iter()
        .filter(|d| d.device == super::factory_build::PLUCKED)
        .map(|d| d.name)
        .collect();
    assert_eq!(plucked.len(), 14, "{plucked:?}");
    for (id, patch) in atomik_devices::plucked::INSTRUMENT_PATCHES {
        assert!(plucked.contains(&patch), "{id}: no factory patch {patch}");
    }
    assert!(plucked.contains(&atomik_devices::plucked::DEFAULT_PATCH));
    for def in DEFS
        .iter()
        .filter(|d| d.device == super::factory_build::PLUCKED)
    {
        assert_eq!(def.category, "Plucked", "{}", def.name);
    }
}

// ------------------------------------------------------------------------------ the exercises

use super::factory_build::exercises::build_exercise_at;
use super::factory_build::exercises::{ExerciseDef, build_exercise, exercise_score};
use super::factory_build::{exercise_path, write_exercises};

fn exercise_file(def: &ExerciseDef) -> PathBuf {
    shipped().join(exercise_path(def.name))
}

fn load_exercise(def: &ExerciseDef) -> atomik_model::RackDoc {
    let text = std::fs::read_to_string(exercise_file(def)).unwrap();
    atomik_model::load_project(&text, &default_registry())
        .unwrap_or_else(|e| panic!("{}: {e}", def.name))
}

/// Rewrites only the exercise projects of the shipped folder from the table and the shipped
/// patches.
#[test]
#[ignore = "writes the factory folder: ATOMIK_WRITE_FACTORY=1"]
fn write_the_exercise_projects() {
    assert!(
        std::env::var_os("ATOMIK_WRITE_FACTORY").is_some(),
        "set ATOMIK_WRITE_FACTORY=1 to rewrite the factory folder"
    );
    write_exercises(&shipped());
    std::fs::write(shipped().join(MANIFEST), manifest_text()).unwrap();
}

#[test]
fn the_exercise_files_are_what_the_table_builds() {
    assert_eq!(EXERCISES.len(), 11);
    for def in EXERCISES {
        let built = build_exercise(def, &shipped());
        let on_disk = std::fs::read_to_string(exercise_file(def)).unwrap();
        assert_eq!(
            on_disk, built,
            "{}: run write_the_exercise_projects",
            def.name
        );
        assert_eq!(
            names_in(exercise_file(def).parent().unwrap()),
            [format!("{}.atomik", def.name)]
        );
    }
    let mut folders: Vec<String> = EXERCISES.iter().map(|d| d.name.to_owned()).collect();
    folders.sort();
    assert_eq!(
        names_in(&shipped().join("Projects").join("Exercises")),
        folders
    );
}

#[test]
fn every_exercise_is_a_tab_clip_on_plucked_strings_with_the_patch_of_its_instrument() {
    let mut names = std::collections::BTreeSet::new();
    for def in EXERCISES {
        assert!(names.insert(def.name), "{}: a name twice", def.name);
        let doc = load_exercise(def);
        assert_eq!(doc.info.title, def.name);
        assert_eq!(doc.info.author, AUTHOR);
        assert!((doc.tempo_bpm - def.bpm).abs() < 1e-9, "{}", def.name);
        assert!(doc.info.notes.contains("Tab Editor"), "{}", def.name);
        assert_eq!(doc.song.tracks.len(), 1, "{}", def.name);
        let track = &doc.song.tracks[0];
        let device = doc.resolve(&track.device).unwrap();
        assert_eq!(device.type_id, "atomik.plucked", "{}", def.name);
        assert_eq!(
            device.patch_name,
            atomik_devices::plucked::factory_patch_for(def.instrument),
            "{}",
            def.name
        );
        let clips = &track.lanes[0].clips;
        assert_eq!(clips.len(), 1, "{}", def.name);
        let midi = &clips[0].midi;
        let tab = midi.tab.as_ref().expect("a tab sidecar");
        assert_eq!(tab.instrument_id, def.instrument, "{}", def.name);
        assert!(tab.check(doc.song.end).is_ok(), "{}", def.name);
        assert!(!tab.notes.is_empty());
        // Every string and fret exists on the neck of the instrument.
        for n in &tab.notes {
            assert!(usize::from(n.string) < tab.tuning.len(), "{}", def.name);
            assert!(n.fret <= tab.tuning.frets, "{}", def.name);
            assert!(
                tab.tuning
                    .pitch(usize::from(n.string), n.fret, tab.capo)
                    .is_some(),
                "{}: string {} fret {}",
                def.name,
                n.string,
                n.fret
            );
        }
        // Chord exercises carry chord diagrams, a chord lane and a sheet; the others do not
        // need a sheet.
        assert_eq!(
            def.sheet.is_empty(),
            doc.song.sheets.is_empty(),
            "{}",
            def.name
        );
        if !def.sheet.is_empty() {
            assert!(!doc.song.harmony.chords.is_empty(), "{}", def.name);
        }
        assert!(doc.song.end % (4 * PPQ) == 0 && doc.song.end >= 4 * PPQ);
        assert!(doc.song.end <= 16 * 4 * PPQ, "{}: short", def.name);
    }
}

#[test]
fn the_scales_play_the_notes_of_the_scale() {
    let keys = |name: &str| -> Vec<u8> {
        let def = EXERCISES.iter().find(|d| d.name == name).unwrap();
        let score = exercise_score(def);
        let track = &score.tracks[0];
        track
            .notes
            .iter()
            .map(|n| track.key_of(n).unwrap())
            .collect()
    };
    // C major, C3 to G4 and back down to C3 (the top note once).
    let up = [48, 50, 52, 53, 55, 57, 59, 60, 62, 64, 65, 67];
    let expected: Vec<u8> = up.iter().chain(up.iter().rev().skip(1)).copied().collect();
    assert_eq!(keys("Guitar C Major Scale"), expected);
    // A minor pentatonic box 1: A, C, D, E, G up two octaves from E2.
    let pent = keys("Guitar Minor Pentatonic Box");
    assert_eq!(
        &pent[..12],
        [45, 48, 50, 52, 55, 57, 60, 62, 64, 67, 69, 72]
    );
    // G major on the mandolin from G3 to D5.
    let man = keys("Mandolin G Major Scale");
    assert_eq!(&man[..12], [55, 57, 59, 60, 62, 64, 66, 67, 69, 71, 72, 74]);
    // The banjo rolls pick strings 1, 2, 3 and the short fifth (drone) string.
    let def = EXERCISES.iter().find(|d| d.name == "Banjo Rolls").unwrap();
    let strings: std::collections::BTreeSet<u8> = exercise_score(def).tracks[0]
        .notes
        .iter()
        .map(|n| n.string)
        .collect();
    assert_eq!(strings.into_iter().collect::<Vec<_>>(), [0, 1, 2, 4]);
}

#[test]
fn every_exercise_renders_audible_and_finite_through_plucked_strings() {
    for def in EXERCISES {
        let doc = load_exercise(def);
        let out = render_doc_in(&doc, &default_registry(), &ProjectOptions::default(), None)
            .unwrap_or_else(|e| panic!("{}: {e}", def.name));
        let (mut peak, mut ok) = (0.0_f32, true);
        for s in out.channels.iter().flatten() {
            ok &= s.is_finite();
            peak = peak.max(s.abs());
        }
        assert!(ok, "{}: a sample is not a number", def.name);
        assert!((0.03..=1.0).contains(&peak), "{}: peak {peak}", def.name);
    }
}

#[test]
fn the_exercises_list_in_the_projects_section_and_open_as_projects() {
    let tmp = Tmp::new("exercise-list");
    let mut c = core(&tmp);
    c.set_factory_root(Some(shipped()));
    c.browse(BrowseAction::Show(Place::Factory(LibrarySection::Projects)));
    wait(&mut c);
    let listed = rows(&c);
    for def in EXERCISES {
        let row = row_named(&listed, &format!("{}.atomik", def.name));
        assert_eq!(row.kind, FileKind::Project);
        assert_eq!(row.categories, ["Exercise"]);
        assert_eq!(row.author, AUTHOR);
        c.load_library_item(&row.path, LoadTarget::Default);
        assert_eq!(c.take_open_request(), Some(row.path.clone()));
    }
    // The start screen's example cards are the example songs, not the exercises.
    let cards: Vec<String> = c.examples().into_iter().map(|e| e.name).collect();
    assert!(
        EXERCISES.iter().all(|d| !cards.iter().any(|n| n == d.name)),
        "{cards:?}"
    );
}

// ------------------------------------------------------------------------- loudness of the songs

/// The loudness of bars `from` up to (not including) `to` (the first bar is 1) of a bounce.
fn bars_loudness(audio: &AudioData, bpm: f64, from: i64, to: i64) -> LoudnessReport {
    let frames_per_bar = 4.0 * 60.0 / bpm * f64::from(audio.sample_rate);
    let a = ((from - 1) as f64 * frames_per_bar) as usize;
    let b = (((to - 1) as f64 * frames_per_bar) as usize).min(audio.frames());
    let channels = audio.channels.iter().map(|c| c[a..b].to_vec()).collect();
    measure(&AudioData::new(audio.sample_rate, channels).unwrap())
}

/// The RMS in dBFS of the last 250 ms of a bounce, both channels together.
fn tail_db(audio: &AudioData) -> f32 {
    let n = (audio.sample_rate as usize / 4).min(audio.frames());
    let from = audio.frames() - n;
    let power: f64 = audio
        .channels
        .iter()
        .map(|c| c[from..].iter().map(|s| f64::from(*s).powi(2)).sum::<f64>())
        .sum::<f64>()
        / (n * audio.channels.len()) as f64;
    (10.0 * power.max(1e-12).log10()) as f32
}

/// The bounce of an example built from its table.
fn bounce_example(def: &ExampleDef) -> (atomik_model::RackDoc, AudioData) {
    let built = build_example(def, &shipped_kits());
    let doc = atomik_model::load_project(&built.text, &default_registry()).unwrap();
    let rendered = render_doc_in(
        &doc,
        &default_registry(),
        &ProjectOptions::default(),
        Some(&example_root(def)),
    )
    .unwrap();
    let audio = AudioData::new(rendered.sample_rate, rendered.channels).unwrap();
    (doc, audio)
}

/// The bounce of a template built from its table.
fn bounce_template(def: &TemplateDef) -> (atomik_model::RackDoc, AudioData) {
    let doc = atomik_model::load_project(&build_template(def), &default_registry()).unwrap();
    let rendered =
        render_doc_in(&doc, &default_registry(), &ProjectOptions::default(), None).unwrap();
    let audio = AudioData::new(rendered.sample_rate, rendered.channels).unwrap();
    (doc, audio)
}

/// The tick where the last note of a song stops sounding (a looped or repeated clip counts to its
/// own end).
fn last_note_end(doc: &atomik_model::RackDoc) -> i64 {
    all_clips(doc)
        .iter()
        .filter_map(|c| match &c.content {
            ClipContent::Notes(notes) if !notes.is_empty() && c.loop_length.is_some() => {
                Some(c.start + c.length)
            }
            ClipContent::Notes(notes) if !notes.is_empty() => {
                Some(c.start + c.length.min(notes.iter().map(|n| n.tick + n.length).max()?))
            }
            _ => None,
        })
        .max()
        .unwrap_or(0)
}

/// Prints the loudness, the length, the ending and the level of each stretch of the songs.
#[test]
#[ignore = "prints the loudness of the factory songs: ATOMIK_FACTORY_ONLY=<name> to pick one"]
fn report_the_factory_songs() {
    let only = std::env::var("ATOMIK_FACTORY_ONLY").ok();
    let wanted = |name: &str| only.as_deref().is_none_or(|o| name.contains(o));
    for def in EXAMPLES.iter().filter(|d| wanted(d.name)) {
        let (doc, audio) = bounce_example(def);
        eprintln!("{} ends at {:.1} dBFS RMS", def.name, tail_db(&audio));
        let bars = (audio.frames() as f64 / f64::from(audio.sample_rate) * def.bpm / 240.0).ceil();
        let r = bars_loudness(&audio, def.bpm, 1, 1000);
        eprintln!(
            "EXAMPLE {}: {} | {bars} bars rendered, song end bar {:.2}, last note ends bar {:.2}",
            def.name,
            r.summary(),
            1.0 + doc.song.end as f64 / (4 * PPQ) as f64,
            1.0 + last_note_end(&doc) as f64 / (4 * PPQ) as f64
        );
        let mut at = 1;
        while at <= bars as i64 {
            let r = bars_loudness(&audio, def.bpm, at, at + 4);
            eprintln!("    bars {at}-{}: {}", at + 3, r.summary());
            at += 4;
        }
    }
    for def in TEMPLATES.iter().filter(|d| wanted(d.name)) {
        let (doc, audio) = bounce_template(def);
        eprintln!("{} ends at {:.1} dBFS RMS", def.name, tail_db(&audio));
        let r = bars_loudness(&audio, def.bpm, 1, 1000);
        eprintln!(
            "TEMPLATE {}: {} | song end bar {:.2}, last note ends bar {:.2}",
            def.name,
            r.summary(),
            1.0 + doc.song.end as f64 / (4 * PPQ) as f64,
            1.0 + last_note_end(&doc) as f64 / (4 * PPQ) as f64
        );
        let mut at = 1;
        while at <= 64 {
            let r = bars_loudness(&audio, def.bpm, at, at + 4);
            eprintln!("    bars {at}-{}: {}", at + 3, r.summary());
            at += 4;
        }
    }
}

/// Tries other input gains on the channels of every example and prints the loudness of each.
#[test]
#[ignore = "prints levels: ATOMIK_BOOSTS=0,3,6 ATOMIK_FACTORY_ONLY=<name>"]
fn calibrate_the_example_levels() {
    let boosts: Vec<f32> = std::env::var("ATOMIK_BOOSTS")
        .unwrap_or_else(|_| "0,3,6".to_owned())
        .split(',')
        .filter_map(|v| v.parse().ok())
        .collect();
    let only = std::env::var("ATOMIK_FACTORY_ONLY").ok();
    let kits = shipped_kits();
    for def in EXAMPLES
        .iter()
        .filter(|d| only.as_deref().is_none_or(|o| d.name.contains(o)))
    {
        for &boost in &boosts {
            let built = build_example_boosted(def, &kits, boost);
            let doc = atomik_model::load_project(&built.text, &default_registry()).unwrap();
            let rendered = render_doc_in(
                &doc,
                &default_registry(),
                &ProjectOptions::default(),
                Some(&example_root(def)),
            )
            .unwrap();
            let audio = AudioData::new(rendered.sample_rate, rendered.channels).unwrap();
            let r = bars_loudness(&audio, def.bpm, 1, 1000);
            eprintln!(
                "BOOST {} {boost:+.1}: {} (tail {:.1} dBFS)",
                def.name,
                r.summary(),
                tail_db(&audio)
            );
        }
    }
}

/// Tries kick trims and limiter inputs on the Techno template and prints the loudness of bars
/// 1-4, 5-8 and the drop (`ATOMIK_TECHNO=trim:input,...`).
#[test]
#[ignore = "prints levels: ATOMIK_TECHNO=3.7:1.5,0:1.5"]
fn calibrate_the_techno_gain_staging() {
    let tries = std::env::var("ATOMIK_TECHNO").unwrap_or_else(|_| "3.7:1.5".to_owned());
    let def = TEMPLATES.iter().find(|d| d.name == "Techno").unwrap();
    for t in tries.split(',') {
        let (trim, input) = t.split_once(':').unwrap();
        let (trim, input): (f32, f32) = (trim.parse().unwrap(), input.parse().unwrap());
        let mut mix: Vec<(f32, f32)> = def.tracks.iter().map(|t| (t.voice.level, t.trim)).collect();
        mix[0].1 = trim;
        let doc =
            atomik_model::load_project(&build_with(def, &mix, input), &default_registry()).unwrap();
        let rendered =
            render_doc_in(&doc, &default_registry(), &ProjectOptions::default(), None).unwrap();
        let audio = AudioData::new(rendered.sample_rate, rendered.channels).unwrap();
        let l = |a, b| bars_loudness(&audio, def.bpm, a, b).summary();
        eprintln!(
            "TECHNO trim {trim} input {input}: bars 1-4 {} | 5-8 {} | 9-16 {} | drop {} | all {}",
            l(1, 5),
            l(5, 9),
            l(9, 17),
            l(25, 41),
            l(1, 1000)
        );
    }
}

/// Prints the DC offset (the mean) of every channel strip of a template, whole song.
#[test]
#[ignore = "prints levels: ATOMIK_FACTORY_ONLY=House"]
fn report_the_dc_offset_of_the_template_tracks() {
    let only = std::env::var("ATOMIK_FACTORY_ONLY").unwrap_or_else(|_| "House".to_owned());
    for def in TEMPLATES.iter().filter(|d| d.name.contains(&only)) {
        let doc = load_template(def);
        let registry = default_registry();
        let sources: Vec<_> = stem_sources(&doc, &registry)
            .into_iter()
            .filter(|s| matches!(s.kind, StemKind::Channel | StemKind::Master))
            .collect();
        let request = StemRequest {
            span: ExportSpan::Range(bar_ticks(1), bar_ticks(33)),
            tail_seconds: 0.0,
            strip: StemStrip::Full,
            sources,
        };
        render_stems(
            &doc,
            &registry,
            (&ProjectOptions::default(), None),
            &mut PluginBounce::default(),
            &request,
            (RenderControl::default(), &mut |stem| {
                let means: Vec<f64> = stem
                    .audio
                    .channels
                    .iter()
                    .map(|c| c.iter().map(|s| f64::from(*s)).sum::<f64>() / c.len() as f64)
                    .collect();
                eprintln!("DC {} {}: {means:.5?}", def.name, stem.source.name);
                Ok(())
            }),
        )
        .unwrap()
        .unwrap();
    }
}

/// Prints, for every exercise, its loudness, its peak and the input gain that would bring it
/// near -18 LUFS with the peak at -1.5 dBFS or below.
#[test]
#[ignore = "prints levels"]
fn calibrate_the_exercise_levels() {
    for def in EXERCISES {
        let text = build_exercise_at(def, &shipped(), 0.0);
        let doc = atomik_model::load_project(&text, &default_registry()).unwrap();
        let rendered =
            render_doc_in(&doc, &default_registry(), &ProjectOptions::default(), None).unwrap();
        let audio = AudioData::new(rendered.sample_rate, rendered.channels).unwrap();
        let r = measure(&audio);
        let lufs = r.integrated_lufs.unwrap_or(-99.0);
        let peak = r.sample_peak_dbfs.unwrap_or(0.0);
        let gain = (-18.0 - lufs).min(-1.5 - peak);
        eprintln!(
            "EXERCISE {}: {} gain {gain:.1} ({:.1} s, end bar {})",
            def.name,
            r.summary(),
            audio.frames() as f64 / f64::from(audio.sample_rate),
            doc.song.end / (4 * PPQ)
        );
    }
}

// ------------------------------------------------------------------------- the factory songs

/// The sound of bars `from` up to `to` of a template or an example, as the master plays it.
fn render_bars(doc: &atomik_model::RackDoc, from: i64, to: i64, root: Option<&Path>) -> AudioData {
    let rendered = render_export(
        doc,
        &default_registry(),
        (&ProjectOptions::default(), root),
        &mut PluginBounce::default(),
        &ExportRequest {
            span: ExportSpan::Range(bar_ticks(from), bar_ticks(to)),
            tail_seconds: 0.0,
        },
        RenderControl::default(),
    )
    .unwrap()
    .unwrap();
    rendered.audio
}

/// The bars after the last note of a song: where the song ends, counted from the end of the
/// last clip with notes (a looped clip counts to its own end).
fn bars_after_the_last_note(doc: &atomik_model::RackDoc) -> f64 {
    (doc.song.end - last_note_end(doc)) as f64 / (4 * PPQ) as f64
}

#[test]
fn the_start_screen_shows_the_best_demo_first_and_never_an_exercise() {
    let tmp = Tmp::new("card-order");
    let mut c = core(&tmp);
    c.set_factory_root(Some(shipped()));
    let cards: Vec<String> = c.examples().into_iter().map(|e| e.name).collect();
    assert_eq!(cards, ["Bus Room", "Moonrise Modular", "Basalt Beat"]);
    assert_eq!(cards.len(), super::MAX_EXAMPLES);
}

#[test]
fn every_example_is_about_minus_12_lufs_with_a_true_peak_under_minus_1_and_ends_on_silence() {
    for def in EXAMPLES {
        let doc = load_example(def);
        let end_bar = doc.song.end / (4 * PPQ) + 1;
        let audio = render_bars(&doc, 1, end_bar, Some(&example_root(def)));
        let r = measure(&audio);
        let lufs = r.integrated_lufs.unwrap_or(-99.0);
        let peak = r.true_peak_dbtp.unwrap_or(0.0);
        eprintln!("{}: {}", def.name, r.summary());
        assert!(
            (-13.0..=-11.0).contains(&lufs),
            "{}: {lufs:.1} LUFS aimed at -12",
            def.name
        );
        assert!(peak <= -0.9, "{}: {peak:.2} dBTP", def.name);
        // The song goes on for a bar or more after the last note, and the last quarter of a
        // second is nearly silent: nothing is cut off.
        assert!(
            bars_after_the_last_note(&doc) >= 1.0,
            "{}: {:.2} bars after the last note",
            def.name,
            bars_after_the_last_note(&doc)
        );
        assert!(
            tail_db(&audio) < -50.0,
            "{}: ends at {:.1} dBFS",
            def.name,
            tail_db(&audio)
        );
    }
}

#[test]
fn every_example_has_its_key_and_its_sections_and_names_what_it_automates() {
    for def in EXAMPLES {
        let doc = load_example(def);
        let key = doc.song.harmony.key_at(0).expect("a song key");
        assert_eq!((key.root, key.scale), def.key, "{}", def.name);
        let ranges = &doc.song.ranges;
        assert_eq!(ranges.len(), def.sections.len(), "{}", def.name);
        assert_eq!(ranges[0].start, 0, "{}", def.name);
        assert_eq!(
            ranges.last().unwrap().end,
            def.bars * 4 * PPQ,
            "{}: the sections fill the music",
            def.name
        );
        assert_eq!(def.sections.iter().map(|s| s.1).sum::<i64>(), def.bars);
        // No two devices share a name, and none keeps the generic channel name.
        let mut names = std::collections::BTreeSet::new();
        for d in &doc.devices {
            assert!(
                names.insert(d.name.clone()),
                "{}: {} twice",
                def.name,
                d.name
            );
            assert!(
                !d.name.starts_with("Console Channel"),
                "{}: {}",
                def.name,
                d.name
            );
        }
        for bus in &doc.console.buses {
            assert!(
                doc.device(&bus.bus).is_some_and(|d| d.name != "Drums"),
                "{}",
                def.name
            );
        }
    }
}

#[test]
fn every_template_ends_after_its_last_note_and_in_silence_and_none_drops_when_the_hats_come_in() {
    // One thread for each template: the bounces of whole songs are the slow part.
    std::thread::scope(|scope| {
        let runs: Vec<_> = TEMPLATES
            .iter()
            .map(|def| scope.spawn(move || check_template_song(def)))
            .collect();
        for run in runs {
            if let Err(e) = run.join() {
                std::panic::resume_unwind(e);
            }
        }
    });
}

fn check_template_song(def: &TemplateDef) {
    let doc = load_template(def);
    assert!(
        bars_after_the_last_note(&doc) >= 1.0,
        "{}: {:.2} bars after the last note",
        def.name,
        bars_after_the_last_note(&doc)
    );
    let end_bar = doc.song.end / (4 * PPQ) + 1;
    let tail = render_bars(&doc, end_bar - 3, end_bar, None);
    assert!(
        tail_db(&tail) < -45.0,
        "{}: ends at {:.1} dBFS",
        def.name,
        tail_db(&tail)
    );
    // The next four bars are not more than 1.5 dB under the first four (Techno: the same to
    // within 1.5 dB): a kick that already fills the limiter would make the track drop when
    // the hats come in.
    let eight = render_bars(&doc, 1, 9, None);
    let first = bars_loudness(&eight, def.bpm, 1, 5)
        .integrated_lufs
        .unwrap();
    let second = bars_loudness(&eight, def.bpm, 5, 9)
        .integrated_lufs
        .unwrap();
    assert!(
        second >= first - 1.5,
        "{}: bars 1-4 at {first:.1} LUFS, bars 5-8 at {second:.1}",
        def.name
    );
    if def.name == "Techno" {
        assert!(
            (first - second).abs() <= 1.5,
            "bars 1-4 at {first:.1} LUFS, bars 5-8 at {second:.1}"
        );
    }
    // No DC offset, whatever the bass does.
    let dc = eight
        .channels
        .iter()
        .map(|c| c.iter().map(|s| f64::from(*s)).sum::<f64>() / c.len() as f64)
        .fold(0.0f64, |m, x| m.max(x.abs()));
    assert!(dc < 0.001, "{}: DC offset {dc:.4}", def.name);
}

#[test]
fn the_templates_spread_over_several_keys_and_play_in_the_key_they_name() {
    let mut roots = std::collections::BTreeSet::new();
    for def in TEMPLATES {
        roots.insert(def.key.0);
        let doc = load_template(def);
        let key = doc.song.harmony.key_at(0).expect("a song key");
        assert_eq!((key.root, key.scale), def.key, "{}", def.name);
        assert!(
            doc.info
                .notes
                .contains(&super::factory_build::templates::key_name(def)),
            "{}: the note names the key",
            def.name
        );
        // Nearly every pitched note is in the scale of the key (a drum kit plays pads, not
        // pitches).
        let scale: Vec<u8> = [0u8, 2, 3, 5, 7, 8, 10]
            .iter()
            .map(|d| (def.key.0 + d) % 12)
            .collect();
        let (mut inside, mut all) = (0usize, 0usize);
        for track in def.tracks {
            if matches!(track.voice.source, Source::Pads(_) | Source::Kit(_)) {
                continue;
            }
            let device = doc
                .devices
                .iter()
                .find(|d| d.name == track.voice.name)
                .unwrap();
            let t = doc.song.track(&device.key).unwrap();
            for clip in t.lanes.iter().flat_map(|l| l.clips.iter()) {
                if let ClipContent::Notes(notes) = &clip.content {
                    for n in notes {
                        all += 1;
                        inside += usize::from(scale.contains(&(n.key % 12)));
                    }
                }
            }
        }
        assert!(all > 30, "{}", def.name);
        assert!(
            inside as f64 >= 0.95 * all as f64,
            "{}: {inside} of {all} notes are in {}",
            def.name,
            super::factory_build::templates::key_name(def)
        );
    }
    assert!(roots.len() >= 5, "{roots:?}");
}

#[test]
fn the_template_sends_carry_the_names_of_their_patches() {
    for def in TEMPLATES {
        let doc = load_template(def);
        let names: Vec<String> = doc
            .console
            .returns
            .iter()
            .flatten()
            .filter_map(|k| doc.device(k))
            .map(|d| d.name.clone())
            .collect();
        assert_eq!(names, [def.sends.0, def.sends.1], "{}", def.name);
    }
}

#[test]
fn the_ambient_intro_and_break_are_quieter_than_the_swells() {
    let def = TEMPLATES.iter().find(|d| d.name == "Ambient").unwrap();
    let doc = load_template(def);
    let audio = render_bars(&doc, 1, 57, None);
    let level = |a, b| {
        bars_loudness(&audio, def.bpm, a, b)
            .integrated_lufs
            .unwrap()
    };
    let swell = level(25, 41).max(level(49, 57));
    let (intro, brk) = (level(1, 9), level(41, 49));
    eprintln!("ambient: intro {intro:.1}, swell {swell:.1}, break {brk:.1}");
    assert!(swell - intro >= 4.0, "intro {intro:.1} vs swell {swell:.1}");
    assert!(swell - brk >= 4.0, "break {brk:.1} vs swell {swell:.1}");
}

#[test]
fn every_exercise_ends_one_bar_after_its_last_note_and_sits_near_minus_18_lufs() {
    for def in EXERCISES {
        let doc = load_exercise(def);
        let last = exercise_score(def).tracks[0]
            .notes
            .iter()
            .map(|n| n.tick + n.len)
            .max()
            .unwrap();
        let bars = (doc.song.end - last) as f64 / (4 * PPQ) as f64;
        assert!(
            (1.0..2.0).contains(&bars) || doc.song.end == 16 * 4 * PPQ,
            "{}: {bars:.2} bars after the last note",
            def.name
        );
        let out = render_doc_in(&doc, &default_registry(), &ProjectOptions::default(), None)
            .unwrap_or_else(|e| panic!("{}: {e}", def.name));
        let audio = AudioData::new(out.sample_rate, out.channels).unwrap();
        let r = measure(&audio);
        let lufs = r.integrated_lufs.unwrap_or(-99.0);
        assert!(
            (-21.5..=-16.5).contains(&lufs),
            "{}: {lufs:.1} LUFS",
            def.name
        );
        assert!(
            r.true_peak_dbtp.unwrap_or(0.0) <= -0.9,
            "{}: {}",
            def.name,
            r.summary()
        );
    }
}

// ------------------------------------------------------------------------- browse patches

/// The texts a painted file browser draws.
fn browser_texts(c: &mut AppCore<RecordingSink>) -> Vec<String> {
    let mut dl = atomik_ui::DisplayList::new();
    c.file_browser_mut().paint(&mut dl);
    dl.texts().iter().map(|t| (*t).to_owned()).collect()
}

#[test]
fn browse_patches_on_a_fresh_install_lists_the_factory_kits_for_the_device_and_no_error() {
    let tmp = Tmp::new("browse-fresh");
    let mut c = shown(&tmp);
    for (k, ty) in [
        ("drums", "atomik.drum-machine"),
        ("lead", "atomik.poly-synth"),
    ] {
        c.apply_command(Command::AddDevice {
            index: usize::MAX,
            type_id: ty.into(),
            key: Some(DeviceKey(k.into())),
        })
        .unwrap();
    }
    // A factory with a kit, a synth patch and the folder of the kit's samples; the user's
    // library folder does not exist yet (a fresh install).
    let factory = tmp.path("Factory");
    std::fs::create_dir_all(factory.join("Patches/Warm Kit")).unwrap();
    c.save_device_patch(
        &DeviceKey("drums".into()),
        &factory.join("Patches/Warm Kit.atomikpatch"),
    );
    c.save_device_patch(
        &DeviceKey("lead".into()),
        &factory.join("Patches/Glass Lead.atomikpatch"),
    );
    write(&factory.join(MANIFEST), r#"{ "version": 1, "items": {} }"#);
    c.set_factory_root(Some(factory));
    assert!(!tmp.path("Library/Patches").exists());

    c.begin_patch_browse(&DeviceKey("drums".into()));
    wait(&mut c);
    assert_eq!(c.last_rejection(), None, "an empty user folder is no error");
    assert_eq!(
        c.file_browser().location(),
        Some(&Place::Factory(LibrarySection::Patches))
    );
    let t = browser_texts(&mut c);
    assert!(
        t.iter().any(|x| x == "Warm Kit"),
        "the kit, no extension: {t:?}"
    );
    assert!(
        !t.iter().any(|x| x.contains("Glass Lead")),
        "a synth patch is no kit: {t:?}"
    );
    assert!(!t.iter().any(|x| x.contains("atomikpatch")), "{t:?}");
}

#[test]
fn browse_patches_without_any_folder_says_nothing_red() {
    let tmp = Tmp::new("browse-none");
    let mut c = shown(&tmp);
    c.apply_command(Command::AddDevice {
        index: usize::MAX,
        type_id: "atomik.drum-machine".into(),
        key: Some(DeviceKey("drums".into())),
    })
    .unwrap();
    c.begin_patch_browse(&DeviceKey("drums".into()));
    wait(&mut c);
    assert_eq!(c.last_rejection(), None);
}

#[test]
fn browse_patches_opens_the_users_own_patches_for_the_device_before_the_factory() {
    let tmp = Tmp::new("browse-own");
    let mut c = shown(&tmp);
    for (k, ty) in [
        ("drums", "atomik.drum-machine"),
        ("lead", "atomik.poly-synth"),
    ] {
        c.apply_command(Command::AddDevice {
            index: usize::MAX,
            type_id: ty.into(),
            key: Some(DeviceKey(k.into())),
        })
        .unwrap();
    }
    let factory = tmp.path("Factory");
    std::fs::create_dir_all(factory.join("Patches")).unwrap();
    c.save_device_patch(
        &DeviceKey("drums".into()),
        &factory.join("Patches/Warm Kit.atomikpatch"),
    );
    write(&factory.join(MANIFEST), r#"{ "version": 1, "items": {} }"#);
    c.set_factory_root(Some(factory));
    // The user has saved a patch of a synth: the drum machine still gets the factory kits.
    c.save_device_patch(
        &DeviceKey("lead".into()),
        &tmp.path("Library/Patches/Mine.atomikpatch"),
    );
    c.begin_patch_browse(&DeviceKey("drums".into()));
    wait(&mut c);
    assert_eq!(
        c.file_browser().location(),
        Some(&Place::Factory(LibrarySection::Patches))
    );
    c.cancel_patch_browse();
    // With a kit of their own they get that folder.
    c.save_device_patch(
        &DeviceKey("drums".into()),
        &tmp.path("Library/Patches/My Kit.atomikpatch"),
    );
    c.begin_patch_browse(&DeviceKey("drums".into()));
    wait(&mut c);
    assert_eq!(
        c.file_browser().location(),
        Some(&Place::Folder(tmp.path("Library/Patches")))
    );
}
