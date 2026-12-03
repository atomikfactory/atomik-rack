//! The seam between the app and the optional learned stem separation (Spleeter).
//!
//! [`StemModel`] is everything the app asks of the outside world for it: whether the model file
//! is on the computer, how big it is and where it comes from (for the consent dialog), the
//! one-time download, and the separation backend made from the downloaded file. The real model
//! ([`SystemStemModel`]) wraps `atomik-stems-ml` and the model store of `atomik-download`; tests
//! use [`FakeStemModel`], which needs no file and no network.
//!
//! Nothing is fetched before the user said Download in the consent dialog, and the file is
//! checked against its pinned size and SHA-256 after the download and before every separation.
//! The built-in separator ([`crate::stems_link::DspStems`]) stays the default and is never
//! touched by anything here.

use crate::platform::memory::MemoryInfo;
use crate::stems_link::StemBackend;
use atomik_download::{Fetcher, ModelStore, Progress, Status, UreqFetcher};
use atomik_stems::{Stem, StemError, StemSink};
use atomik_stems_ml::model;
use atomik_stems_ml::{Spec, Spleeter};
use atomik_ui::StemsModelState;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// The memory the model needs on top of the song: the weights, and the room to build the four
/// networks from the file (which holds the file's bytes and the networks at the same time).
const LOAD_BYTES: u64 = 400 << 20;
/// Under this much free memory the separation is refused (the four networks cannot be held).
const REFUSE_BELOW: u64 = 700 << 20;
/// From this much free memory the four networks run at once on four threads.
const PARALLEL_FROM: u64 = 1536 << 20;

/// What the app asks of the model file and the network.
pub trait StemModel: Send + Sync {
    /// Whether the model file is on the computer and good (the file is checked, not trusted).
    fn state(&self) -> StemsModelState;
    /// The bytes a download fetches.
    fn bytes(&self) -> u64;
    /// Where the file comes from, as text for the consent dialog.
    fn source(&self) -> String;
    /// The statements about the licence, as the authors wrote them.
    fn licence(&self) -> Vec<String>;
    /// Downloads the file (blocking: the app calls it on a worker); `progress` gets the bytes
    /// received and the bytes expected, `cancel` stops it.
    ///
    /// # Errors
    /// The words for the user when the download did not finish (a cancel included).
    fn download(
        &self,
        progress: &mut dyn FnMut(u64, u64),
        cancel: &AtomicBool,
    ) -> Result<(), String>;
    /// The separation made from the downloaded file. The file is checked first.
    ///
    /// # Errors
    /// The file is missing or damaged.
    fn backend(&self) -> Result<Arc<dyn StemBackend>, String>;
    /// Deletes the downloaded file.
    ///
    /// # Errors
    /// The file could not be deleted.
    fn delete(&self) -> Result<(), String>;
}

/// A model that is not there and cannot be fetched: what a shell that is not the application
/// window has.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoStemModel;

impl StemModel for NoStemModel {
    fn state(&self) -> StemsModelState {
        StemsModelState::Missing
    }

    fn bytes(&self) -> u64 {
        0
    }

    fn source(&self) -> String {
        String::new()
    }

    fn licence(&self) -> Vec<String> {
        Vec::new()
    }

    fn download(
        &self,
        _progress: &mut dyn FnMut(u64, u64),
        _cancel: &AtomicBool,
    ) -> Result<(), String> {
        Err("The Spleeter model is not available here".to_owned())
    }

    fn backend(&self) -> Result<Arc<dyn StemBackend>, String> {
        Err("The Spleeter model is not available here".to_owned())
    }

    fn delete(&self) -> Result<(), String> {
        Ok(())
    }
}

/// The real model: the file in the app data folder (`models/spleeter-4stems/`) and the one HTTPS
/// client of the download.
pub struct SystemStemModel {
    store: ModelStore,
    fetcher: Arc<dyn Fetcher>,
    spec: Spec,
}

impl SystemStemModel {
    /// The model that keeps its file under `data_dir`.
    pub fn new(data_dir: &Path) -> Self {
        Self::with(model::store(data_dir), Arc::new(UreqFetcher))
    }

    /// A model over `store`, fetched with `fetcher` (tests give them in memory).
    pub fn with(store: ModelStore, fetcher: Arc<dyn Fetcher>) -> Self {
        Self {
            store,
            fetcher,
            spec: Spec::SPLEETER,
        }
    }

    /// The same model with networks of another size (tests use tiny ones).
    #[cfg(test)]
    pub(crate) fn with_spec(mut self, spec: Spec) -> Self {
        self.spec = spec;
        self
    }

    /// The model file's place.
    pub fn dir(&self) -> &Path {
        self.store.dir()
    }
}

fn describe(e: &atomik_download::DownloadError) -> String {
    match e {
        atomik_download::DownloadError::Cancelled => "The download was cancelled".to_owned(),
        other => other.to_string(),
    }
}

impl StemModel for SystemStemModel {
    /// A quick look at the file (it is there and has the pinned size). The SHA-256 is checked by
    /// [`StemModel::backend`], before every load, not on every look.
    fn state(&self) -> StemsModelState {
        let mut missing = false;
        for f in self.store.files() {
            match std::fs::metadata(self.store.dir().join(f.name)) {
                Err(_) => missing = true,
                Ok(m) if m.len() != f.size => return StemsModelState::Corrupt,
                Ok(_) => {}
            }
        }
        if missing {
            StemsModelState::Missing
        } else {
            StemsModelState::Ready
        }
    }

    fn bytes(&self) -> u64 {
        self.store.total_bytes()
    }

    fn source(&self) -> String {
        format!("{} ({})", model::SOURCE_NAME, model::SOURCE_PAGE)
    }

    fn licence(&self) -> Vec<String> {
        vec![
            format!("{} \u{2014} {}", model::LICENCE_STATEMENT, model::LICENCE),
            model::README_STATEMENT.to_owned(),
        ]
    }

    fn download(
        &self,
        progress: &mut dyn FnMut(u64, u64),
        cancel: &AtomicBool,
    ) -> Result<(), String> {
        self.store
            .download(
                self.fetcher.as_ref(),
                &mut |p: Progress| progress(p.received, p.total),
                cancel,
            )
            .map_err(|e| describe(&e))
    }

    fn backend(&self) -> Result<Arc<dyn StemBackend>, String> {
        // The size and SHA-256 are checked now, whatever was checked before in this run.
        match self.store.status() {
            Status::Ready => {}
            Status::Missing => return Err("The Spleeter model is not downloaded".to_owned()),
            Status::Corrupt => {
                return Err("The Spleeter model file is damaged: download it again".to_owned());
            }
        }
        let path = model::verified_archive(&self.store).map_err(|e| e.to_string())?;
        Ok(Arc::new(MlStems {
            archive: path,
            spec: self.spec.clone(),
        }))
    }

    fn delete(&self) -> Result<(), String> {
        let dir = self.store.dir();
        for f in self.store.files() {
            let path: PathBuf = dir.join(f.name);
            if path.exists() {
                std::fs::remove_file(&path).map_err(|e| e.to_string())?;
            }
        }
        // The folder goes when nothing else is in it.
        let _ = std::fs::remove_dir(dir);
        Ok(())
    }
}

/// The separation with the Spleeter model. The file is read and the networks are built at the
/// start of each separation, on the worker, and dropped at its end, so the model does not stay in
/// memory between songs.
#[derive(Debug, Clone)]
pub struct MlStems {
    archive: PathBuf,
    spec: Spec,
}

impl MlStems {
    /// A backend that loads the model from `archive` (a checked file) when it separates.
    pub fn new(archive: PathBuf) -> Self {
        Self {
            archive,
            spec: Spec::SPLEETER,
        }
    }
}

/// How the separation of `samples` samples per channel runs given the memory there is: an error
/// to refuse, or whether the four networks run at once.
pub(crate) fn memory_plan(available: Option<u64>, samples: usize) -> Result<bool, StemError> {
    let serial = LOAD_BYTES + Spleeter::working_bytes_for(samples, false);
    let parallel = LOAD_BYTES + Spleeter::working_bytes_for(samples, true);
    match available {
        // The machine does not say: go on, one network at a time to be safe.
        None => Ok(false),
        Some(free) if free < REFUSE_BELOW.max(serial) => Err(StemError::Unavailable(
            "There is not enough free memory for the Spleeter model: close some programs or use the built-in split"
                .to_owned(),
        )),
        Some(free) => Ok(free >= PARALLEL_FROM.max(parallel)),
    }
}

impl StemBackend for MlStems {
    fn rate(&self) -> u32 {
        atomik_stems_ml::pipeline::RATE
    }

    fn separate(
        &self,
        left: &[f32],
        right: &[f32],
        wanted: &[Stem],
        sink: &mut dyn StemSink,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(f32),
    ) -> Result<(), StemError> {
        if wanted.is_empty() {
            return Err(StemError::NothingWanted);
        }
        progress(0.0);
        let samples = left.len().min(right.len());
        let parallel = memory_plan(MemoryInfo::read().available, samples)?;
        let mut model = Spleeter::load_spec(&self.archive, &self.spec).map_err(|e| {
            StemError::Unavailable(format!("The Spleeter model could not be loaded: {e}"))
        })?;
        model.set_parallel(parallel);
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(StemError::Cancelled);
        }
        // Loading is the first few percent; the patches are the rest.
        progress(0.04);
        model.separate(left, right, wanted, sink, cancel, &mut |p| {
            progress(0.04 + 0.96 * p);
        })
    }
}

#[cfg(test)]
pub(crate) use fake::FakeStemModel;

#[cfg(test)]
mod fake {
    use super::*;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A model for tests: its state, the bytes a download "fetches" in a few steps, and the
    /// backend it hands out. It counts the downloads and can hold a download until it is
    /// cancelled or released.
    #[derive(Clone)]
    pub(crate) struct FakeStemModel {
        inner: Arc<Inner>,
    }

    struct Inner {
        state: Mutex<StemsModelState>,
        backend: Arc<dyn StemBackend>,
        downloads: AtomicUsize,
        hold: AtomicBool,
        fail: Mutex<Option<String>>,
    }

    impl FakeStemModel {
        /// A model in `state` whose backend is `backend`.
        pub(crate) fn new(state: StemsModelState, backend: Arc<dyn StemBackend>) -> Self {
            Self {
                inner: Arc::new(Inner {
                    state: Mutex::new(state),
                    backend,
                    downloads: AtomicUsize::new(0),
                    hold: AtomicBool::new(false),
                    fail: Mutex::new(None),
                }),
            }
        }

        /// How many downloads started.
        pub(crate) fn downloads(&self) -> usize {
            self.inner.downloads.load(Ordering::SeqCst)
        }

        /// Makes a download wait until it is cancelled or [`Self::release`] is called.
        pub(crate) fn hold(&self) {
            self.inner.hold.store(true, Ordering::SeqCst);
        }

        /// Lets a held download go on.
        pub(crate) fn release(&self) {
            self.inner.hold.store(false, Ordering::SeqCst);
        }

        /// Makes the next downloads fail with `message`.
        pub(crate) fn fail_with(&self, message: &str) {
            *self.inner.fail.lock().unwrap() = Some(message.to_owned());
        }

        /// Puts the model file in `state`.
        pub(crate) fn set_state(&self, state: StemsModelState) {
            *self.inner.state.lock().unwrap() = state;
        }
    }

    impl StemModel for FakeStemModel {
        fn state(&self) -> StemsModelState {
            *self.inner.state.lock().unwrap()
        }

        fn bytes(&self) -> u64 {
            146_308_147
        }

        fn source(&self) -> String {
            "Deezer Research (https://example.invalid/spleeter)".to_owned()
        }

        fn licence(&self) -> Vec<String> {
            vec!["distributed under a MIT license".to_owned()]
        }

        fn download(
            &self,
            progress: &mut dyn FnMut(u64, u64),
            cancel: &AtomicBool,
        ) -> Result<(), String> {
            self.inner.downloads.fetch_add(1, Ordering::SeqCst);
            let total = self.bytes();
            progress(total / 4, total);
            while self.inner.hold.load(Ordering::SeqCst) {
                if cancel.load(Ordering::SeqCst) {
                    return Err("The download was cancelled".to_owned());
                }
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            if cancel.load(Ordering::SeqCst) {
                return Err("The download was cancelled".to_owned());
            }
            if let Some(m) = self.inner.fail.lock().unwrap().clone() {
                return Err(m);
            }
            progress(total, total);
            self.set_state(StemsModelState::Ready);
            Ok(())
        }

        fn backend(&self) -> Result<Arc<dyn StemBackend>, String> {
            match self.state() {
                StemsModelState::Ready => Ok(Arc::clone(&self.inner.backend)),
                _ => Err("The Spleeter model is not downloaded".to_owned()),
            }
        }

        fn delete(&self) -> Result<(), String> {
            self.set_state(StemsModelState::Missing);
            Ok(())
        }
    }
}
