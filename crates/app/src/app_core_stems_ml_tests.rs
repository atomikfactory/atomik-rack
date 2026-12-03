//! The Spleeter model in the Separate Stems dialog: the remembered method, the consent that comes
//! before anything is fetched, the download with its progress and cancel, the hash check before a
//! load and the whole run through the core on a tiny model made by the test. No network, no real
//! weights: the model is a fake, or a synthetic checkpoint served from memory.

use super::*;
use crate::sink::RecordingSink;
use crate::stems_link::FakeStems;
use crate::stems_ml_link::{FakeStemModel, StemModel, SystemStemModel, memory_plan};
use atomik_audio_file::{AudioData, write_wav_f32};
use atomik_download::{FakeFetcher, ModelFile, ModelStore, sha256_hex};
use atomik_model::empty_doc;
use atomik_stems_ml::Spec;
use atomik_stems_ml::testing::synthetic_archive;
use atomik_ui::{
    ImportTarget, StemsDialogChoice as Choice, StemsDialogState as State, StemsMethod,
    StemsModelState,
};
use std::sync::atomic::{AtomicU64, Ordering};

const SR: u32 = 48_000;
/// The fake runs at another rate, so the resampling there and back is part of every test.
const FAKE_RATE: u32 = 24_000;

struct Tmp(PathBuf);

impl Tmp {
    fn new(tag: &str) -> Self {
        static N: AtomicU64 = AtomicU64::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "atomik-app-stems-ml-{tag}-{}-{n}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A core whose built-in separation is `fake` and whose model is `model`.
fn core(fake: &FakeStems, model: Arc<dyn StemModel>) -> AppCore<RecordingSink> {
    let mut c = AppCore::with_doc(RecordingSink::new(), empty_doc(), None);
    c.set_warp_imports(crate::import_warp::WarpImports::Off);
    c.set_stems(Arc::new(fake.clone()));
    c.set_stem_model(model);
    c.sink_mut().take();
    c
}

fn import_clip(c: &mut AppCore<RecordingSink>, dir: &Tmp, seconds: f64) {
    let x: Vec<f32> = (0..(seconds * f64::from(SR)) as usize)
        .map(|i| 0.4 * (i as f32 * 0.02).sin() + 0.2 * (i as f32 * 0.31).sin())
        .collect();
    let path = dir.0.join("song.wav");
    write_wav_f32(
        &path,
        &AudioData::new(SR, vec![x.clone(), x.iter().map(|v| v * 0.8).collect()]).unwrap(),
    )
    .unwrap();
    c.import_audio(vec![path], ImportTarget::NewTracks, 0);
    c.wait_background();
    let id = c.doc().song.tracks.last().unwrap().lanes[0].clips[0].id;
    c.arrangement_mut().set_selected_clips(&[id]);
}

fn tracks(c: &AppCore<RecordingSink>) -> usize {
    c.doc().song.tracks.len()
}

/// Runs frames until `done` or about ten seconds.
fn until(c: &mut AppCore<RecordingSink>, done: impl Fn(&AppCore<RecordingSink>) -> bool) {
    for _ in 0..5000 {
        // Not `wait_background`: a held worker would never let it return.
        c.frame();
        if done(c) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!("it did not finish: {:?}", c.stems_dialog());
}

fn fake_model(state: StemsModelState, backend: &FakeStems) -> FakeStemModel {
    FakeStemModel::new(state, Arc::new(backend.clone()))
}

#[test]
fn the_built_in_split_is_the_default_and_touches_no_model() {
    let dir = Tmp::new("default");
    let builtin = FakeStems::new(FAKE_RATE);
    let model = fake_model(StemsModelState::Missing, &FakeStems::new(FAKE_RATE));
    let mut c = core(&builtin, Arc::new(model.clone()));
    import_clip(&mut c, &dir, 1.0);
    assert_eq!(c.stems_method(), StemsMethod::Builtin);
    c.separate_stems().unwrap();
    assert!(matches!(
        c.stems_dialog(),
        Some(State::Options {
            method: StemsMethod::Builtin,
            model: StemsModelState::Missing,
            ..
        })
    ));
    c.stems_dialog_choice(Choice::Separate);
    c.wait_background();
    assert_eq!(builtin.separations(), 1);
    assert_eq!(model.downloads(), 0, "nothing was fetched");
    assert_eq!(c.take_stems_method_changed(), None);
}

#[test]
fn the_first_use_of_the_model_asks_before_anything_is_fetched() {
    let dir = Tmp::new("consent");
    let builtin = FakeStems::new(FAKE_RATE);
    let spleeter = FakeStems::new(FAKE_RATE);
    let model = fake_model(StemsModelState::Missing, &spleeter);
    let mut c = core(&builtin, Arc::new(model.clone()));
    import_clip(&mut c, &dir, 1.0);
    c.separate_stems().unwrap();
    c.stems_dialog_choice(Choice::SetMethod(StemsMethod::Spleeter));
    assert_eq!(c.stems_method(), StemsMethod::Spleeter);
    assert_eq!(
        c.take_stems_method_changed(),
        Some(StemsMethod::Spleeter),
        "the shell remembers it"
    );
    assert_eq!(c.take_stems_method_changed(), None, "once");
    c.stems_dialog_choice(Choice::Separate);
    // The consent says what, where from, how big and the licence; nothing runs, nothing is fetched.
    match c.stems_dialog() {
        Some(State::Consent {
            source,
            bytes,
            licence,
            again,
        }) => {
            assert!(source.contains("Deezer Research"), "{source}");
            assert_eq!(bytes, 146_308_147);
            assert!(licence.iter().any(|l| l.contains("MIT")), "{licence:?}");
            assert!(!again);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(model.downloads(), 0);
    assert_eq!(builtin.separations() + spleeter.separations(), 0);
    assert!(!c.stems_running());
    // The frames that pass fetch nothing either.
    for _ in 0..20 {
        c.frame();
    }
    assert_eq!(model.downloads(), 0);
    assert!(matches!(c.stems_dialog(), Some(State::Consent { .. })));
}

#[test]
fn no_keeps_the_built_in_split_and_is_remembered() {
    let dir = Tmp::new("decline");
    let builtin = FakeStems::new(FAKE_RATE);
    let model = fake_model(StemsModelState::Missing, &FakeStems::new(FAKE_RATE));
    let mut c = core(&builtin, Arc::new(model.clone()));
    import_clip(&mut c, &dir, 1.0);
    c.set_stems_method(StemsMethod::Spleeter); // as the settings said
    assert_eq!(c.take_stems_method_changed(), Some(StemsMethod::Spleeter));
    c.separate_stems().unwrap();
    c.stems_dialog_choice(Choice::Separate);
    assert!(matches!(c.stems_dialog(), Some(State::Consent { .. })));
    c.stems_dialog_choice(Choice::Decline);
    assert!(matches!(
        c.stems_dialog(),
        Some(State::Options {
            method: StemsMethod::Builtin,
            ..
        })
    ));
    assert_eq!(c.stems_method(), StemsMethod::Builtin);
    assert_eq!(c.take_stems_method_changed(), Some(StemsMethod::Builtin));
    assert_eq!(model.downloads(), 0);
    // The built-in split now runs.
    c.stems_dialog_choice(Choice::Separate);
    c.wait_background();
    assert_eq!(builtin.separations(), 1);
}

#[test]
fn download_fetches_the_model_once_then_separates_with_it_and_never_asks_again() {
    let dir = Tmp::new("download");
    let builtin = FakeStems::new(FAKE_RATE);
    let spleeter = FakeStems::new(FAKE_RATE);
    let model = fake_model(StemsModelState::Missing, &spleeter);
    let mut c = core(&builtin, Arc::new(model.clone()));
    import_clip(&mut c, &dir, 1.0);
    let before = tracks(&c);
    c.set_stems_method(StemsMethod::Spleeter);
    c.separate_stems().unwrap();
    c.stems_dialog_choice(Choice::Separate);
    c.stems_dialog_choice(Choice::Download);
    assert!(matches!(c.stems_dialog(), Some(State::Downloading { .. })));
    // The model downloads, then the separation the user asked for runs on the model's backend.
    until(&mut c, |c| tracks(c) == before + 4);
    assert_eq!(model.downloads(), 1);
    assert_eq!(spleeter.separations(), 1);
    assert_eq!(builtin.separations(), 0, "the built-in split did not run");
    assert_eq!(c.stem_model_state(), StemsModelState::Ready);
    assert!(c.stems_dialog().is_none());
    // The next time there is no consent and no download.
    let id = c.doc().song.tracks[before - 1].lanes[0].clips[0].id;
    c.arrangement_mut().set_selected_clips(&[id]);
    c.separate_stems().unwrap();
    assert!(matches!(
        c.stems_dialog(),
        Some(State::Options {
            method: StemsMethod::Spleeter,
            model: StemsModelState::Ready,
            ..
        })
    ));
    c.stems_dialog_choice(Choice::Separate);
    c.wait_background();
    assert_eq!(model.downloads(), 1);
    assert_eq!(spleeter.separations(), 2);
}

#[test]
fn the_download_shows_progress_and_cancel_goes_back_to_the_consent_with_nothing_kept() {
    let dir = Tmp::new("cancel");
    let model = fake_model(StemsModelState::Missing, &FakeStems::new(FAKE_RATE));
    model.hold();
    let builtin = FakeStems::new(FAKE_RATE);
    let mut c = core(&builtin, Arc::new(model.clone()));
    import_clip(&mut c, &dir, 1.0);
    let before = tracks(&c);
    c.set_stems_method(StemsMethod::Spleeter);
    c.separate_stems().unwrap();
    c.stems_dialog_choice(Choice::Separate);
    c.stems_dialog_choice(Choice::Download);
    until(
        &mut c,
        |c| matches!(c.stems_dialog(), Some(State::Downloading { received, .. }) if received > 0),
    );
    let Some(State::Downloading { received, total }) = c.stems_dialog() else {
        panic!("downloading")
    };
    assert_eq!((received, total), (146_308_147 / 4, 146_308_147));
    c.stems_dialog_choice(Choice::Cancel);
    until(&mut c, |c| {
        matches!(c.stems_dialog(), Some(State::Consent { .. }))
    });
    assert_eq!(c.stem_model_state(), StemsModelState::Missing);
    assert_eq!(tracks(&c), before, "nothing was added");
    assert!(
        c.last_rejection().is_some_and(|m| m.contains("cancelled")),
        "{:?}",
        c.last_rejection()
    );
    // Asked again, it downloads this time.
    model.release();
    c.stems_dialog_choice(Choice::Download);
    until(&mut c, |c| tracks(c) == before + 4);
    assert_eq!(model.downloads(), 2);
}

#[test]
fn a_failed_download_says_why_and_closes() {
    let dir = Tmp::new("failed");
    let model = fake_model(StemsModelState::Missing, &FakeStems::new(FAKE_RATE));
    model.fail_with("the server answered 503");
    let mut c = core(&FakeStems::new(FAKE_RATE), Arc::new(model.clone()));
    import_clip(&mut c, &dir, 1.0);
    c.set_stems_method(StemsMethod::Spleeter);
    c.separate_stems().unwrap();
    c.stems_dialog_choice(Choice::Separate);
    c.stems_dialog_choice(Choice::Download);
    until(&mut c, |c| {
        matches!(c.stems_dialog(), Some(State::Failed { .. }))
    });
    let Some(State::Failed { message }) = c.stems_dialog() else {
        panic!("failed")
    };
    assert!(message.contains("503"), "{message}");
    assert_eq!(c.stem_model_state(), StemsModelState::Missing);
    c.stems_dialog_choice(Choice::Close);
    assert!(c.stems_dialog().is_none());
}

#[test]
fn a_damaged_model_asks_to_download_again() {
    let dir = Tmp::new("corrupt");
    let model = fake_model(StemsModelState::Corrupt, &FakeStems::new(FAKE_RATE));
    let mut c = core(&FakeStems::new(FAKE_RATE), Arc::new(model.clone()));
    import_clip(&mut c, &dir, 1.0);
    c.set_stems_method(StemsMethod::Spleeter);
    c.separate_stems().unwrap();
    c.stems_dialog_choice(Choice::Separate);
    assert!(matches!(
        c.stems_dialog(),
        Some(State::Consent { again: true, .. })
    ));
}

#[test]
fn a_shell_without_a_model_cannot_download_and_says_so() {
    let dir = Tmp::new("none");
    let builtin = FakeStems::new(FAKE_RATE);
    let mut c = AppCore::with_doc(RecordingSink::new(), empty_doc(), None);
    c.set_warp_imports(crate::import_warp::WarpImports::Off);
    c.set_stems(Arc::new(builtin.clone()));
    c.sink_mut().take();
    import_clip(&mut c, &dir, 1.0);
    c.set_stems_method(StemsMethod::Spleeter);
    c.separate_stems().unwrap();
    c.stems_dialog_choice(Choice::Separate);
    c.stems_dialog_choice(Choice::Download);
    until(&mut c, |c| {
        matches!(c.stems_dialog(), Some(State::Failed { .. }))
    });
    assert_eq!(builtin.separations(), 0);
}

#[test]
fn closing_the_project_stops_a_download_that_runs() {
    let dir = Tmp::new("reset");
    let model = fake_model(StemsModelState::Missing, &FakeStems::new(FAKE_RATE));
    model.hold();
    let mut c = core(&FakeStems::new(FAKE_RATE), Arc::new(model.clone()));
    import_clip(&mut c, &dir, 1.0);
    c.set_stems_method(StemsMethod::Spleeter);
    c.separate_stems().unwrap();
    c.stems_dialog_choice(Choice::Separate);
    c.stems_dialog_choice(Choice::Download);
    // Installing the model again resets the dialog: the held download is cancelled and joined.
    c.set_stem_model(Arc::new(model.clone()));
    assert!(c.stems_dialog().is_none());
    assert_eq!(model.downloads(), 1);
}

#[test]
fn the_label_of_the_model_says_the_size_the_file_has() {
    let label = atomik_ui::StemsDialogChoice::SetMethod(StemsMethod::Spleeter).label();
    let mb = (atomik_stems_ml::model::ARCHIVE.size as f64 / 1_000_000.0).round();
    assert!(label.contains(&format!("~{mb:.0} MB")), "{label}");
}

#[test]
fn the_memory_plan_runs_four_networks_at_once_only_with_room_and_refuses_with_none() {
    let three_minutes = 180 * 44_100;
    // The machine says nothing: go on, one network at a time.
    assert!(!memory_plan(None, three_minutes).unwrap());
    // A little: refused, with the words for the user.
    let err = memory_plan(Some(400 << 20), three_minutes).unwrap_err();
    assert!(err.to_string().contains("not enough free memory"), "{err}");
    // Enough for one network, not for four.
    assert!(!memory_plan(Some(1200 << 20), three_minutes).unwrap());
    // Plenty.
    assert!(memory_plan(Some(8 << 30), three_minutes).unwrap());
    // A song ten times as long needs more room for the same answer.
    assert!(memory_plan(Some(1200 << 20), 30 * 60 * 44_100).is_err());
}

/// A model made of a synthetic checkpoint served from memory, with tiny networks: the real code
/// path (the store, the hash check, the loading, the four networks, the masks) end to end.
fn tiny_model(tag: &str, dir: &Tmp) -> (SystemStemModel, Arc<FakeFetcher>, Vec<u8>) {
    let spec = Spec {
        frames: 64,
        bins: 64,
        channels: [2, 2, 2, 2, 2, 2],
    };
    let body = synthetic_archive(&spec, 21);
    let url: &'static str =
        Box::leak(format!("https://example.invalid/{tag}.tar.gz").into_boxed_str());
    let mut fetcher = FakeFetcher::new();
    fetcher.serve(url, body.clone());
    let sha: &'static str = Box::leak(sha256_hex(&body).into_boxed_str());
    let file = ModelFile {
        name: "4stems.tar.gz",
        url,
        size: body.len() as u64,
        sha256: sha,
        redirect_hosts: &["release-assets.githubusercontent.com"],
    };
    let fetcher = Arc::new(fetcher);
    let model = SystemStemModel::with(
        ModelStore::with_files(dir.0.join("models"), vec![file]),
        fetcher.clone(),
    )
    .with_spec(spec);
    (model, fetcher, body)
}

#[test]
fn the_whole_run_through_the_real_store_and_loader_on_a_tiny_model() {
    let dir = Tmp::new("tiny");
    let (model, fetcher, _) = tiny_model("whole", &dir);
    let model = Arc::new(model);
    let mut c = core(&FakeStems::new(FAKE_RATE), model.clone());
    import_clip(&mut c, &dir, 2.0);
    let before = tracks(&c);
    c.set_stems_method(StemsMethod::Spleeter);
    c.separate_stems().unwrap();
    c.stems_dialog_choice(Choice::Separate);
    assert!(matches!(c.stems_dialog(), Some(State::Consent { .. })));
    assert_eq!(fetcher.requests(), 0, "nothing before the click");
    c.stems_dialog_choice(Choice::Download);
    until(&mut c, |c| tracks(c) == before + 4);
    assert_eq!(fetcher.requests(), 1);
    assert_eq!(model.state(), StemsModelState::Ready);
    // The four stems add up to the clip (two resamplings are the only loss).
    let bundle = c.import_bundle().unwrap();
    let asset = |t: usize| match &c.doc().song.tracks[t].lanes[0].clips[0].content {
        ClipContent::Audio(a) => a.asset.clone(),
        _ => panic!("audio"),
    };
    let original = bundle.load(&asset(before - 1)).unwrap();
    let mut sum = vec![vec![0f32; original.channels[0].len()]; 2];
    for t in before..before + 4 {
        let stem = bundle.load(&asset(t)).unwrap();
        assert_eq!(stem.channels[0].len(), original.channels[0].len());
        for (s, x) in sum.iter_mut().zip(&stem.channels) {
            for (s, v) in s.iter_mut().zip(x) {
                *s += v;
            }
        }
    }
    for (s, o) in sum.iter().zip(&original.channels) {
        let worst = s
            .iter()
            .zip(o)
            .skip(3000)
            .take(o.len() - 6000)
            .map(|(a, b)| (a - b).abs())
            .fold(0f32, f32::max);
        assert!(worst < 0.03, "the stems add up to the clip: {worst}");
    }
}

#[test]
fn a_model_file_changed_after_the_download_is_refused_before_it_is_loaded() {
    let dir = Tmp::new("tamper");
    let (model, _, _) = tiny_model("tamper", &dir);
    let model = Arc::new(model);
    let mut c = core(&FakeStems::new(FAKE_RATE), model.clone());
    import_clip(&mut c, &dir, 1.0);
    let before = tracks(&c);
    c.set_stems_method(StemsMethod::Spleeter);
    c.separate_stems().unwrap();
    c.stems_dialog_choice(Choice::Separate);
    c.stems_dialog_choice(Choice::Download);
    until(&mut c, |c| tracks(c) == before + 4);
    // One byte changes on disk, the size stays: the quick look still says Ready, the check before
    // the load does not let it through.
    let path = dir.0.join("models").join("4stems.tar.gz");
    let mut bytes = std::fs::read(&path).unwrap();
    let mid = bytes.len() / 2;
    bytes[mid] ^= 0x01;
    std::fs::write(&path, bytes).unwrap();
    assert_eq!(model.state(), StemsModelState::Ready);
    let id = c.doc().song.tracks[before - 1].lanes[0].clips[0].id;
    c.arrangement_mut().set_selected_clips(&[id]);
    c.separate_stems().unwrap();
    c.stems_dialog_choice(Choice::Separate);
    let Some(State::Failed { message }) = c.stems_dialog() else {
        panic!("refused: {:?}", c.stems_dialog())
    };
    assert!(message.contains("damaged"), "{message}");
    assert_eq!(tracks(&c), before + 4, "nothing more was added");
}

#[test]
fn a_cancel_during_the_model_separation_adds_nothing() {
    // The model's backend holds until it is cancelled (the pipeline's own cancel between patches
    // is tested in `atomik-stems-ml`).
    let dir = Tmp::new("cancel-run");
    let spleeter = FakeStems::new(FAKE_RATE);
    spleeter.hold();
    let model = fake_model(StemsModelState::Ready, &spleeter);
    let mut c = core(&FakeStems::new(FAKE_RATE), Arc::new(model));
    import_clip(&mut c, &dir, 2.0);
    let before = tracks(&c);
    c.set_stems_method(StemsMethod::Spleeter);
    c.separate_stems().unwrap();
    c.stems_dialog_choice(Choice::Separate);
    until(&mut c, |c| c.stems_running());
    c.stems_dialog_choice(Choice::Cancel);
    until(&mut c, |c| c.stems_dialog().is_none());
    assert_eq!(tracks(&c), before);
}
