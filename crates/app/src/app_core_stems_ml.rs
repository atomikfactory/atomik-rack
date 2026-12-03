//! The Spleeter model in the Separate Stems dialog: the remembered method, the consent that comes
//! before the one download, and the download on its worker.
//!
//! Nothing is fetched until the user presses **Download** in the consent dialog. The download
//! runs on a worker with progress and **Cancel**; a cancel goes back to the consent, a failure
//! says why, and a good download starts the separation the user asked for. The file is checked
//! against its pinned size and SHA-256 by the model ([`crate::stems_ml_link::StemModel`]) after
//! the download and before every load.

use super::*;
use std::sync::Mutex;

/// The download on its worker.
pub(super) struct DownloadJob {
    pub(super) cancel: Arc<AtomicBool>,
    progress: Arc<Mutex<Option<(u64, u64)>>>,
    result: Arc<Mutex<Option<Result<(), String>>>>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl Drop for DownloadJob {
    fn drop(&mut self) {
        // The job stops (the download deletes what it wrote when it is cancelled).
        self.cancel.store(true, Ordering::SeqCst);
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}

impl<S: EngineSink> AppCore<S> {
    /// Installs the Spleeter model (its file, its download and its separation). A core starts with
    /// a model that is never there and cannot be fetched.
    pub fn set_stem_model(&mut self, model: Arc<dyn StemModel>) {
        self.stems.reset();
        self.stems.model = model;
        self.stems.model_state = self.stems.model.state();
    }

    /// How the stems are made.
    pub fn stems_method(&self) -> StemsMethod {
        self.stems.method
    }

    /// Sets the method (the settings do at start; the dialog does when the user chooses).
    pub fn set_stems_method(&mut self, method: StemsMethod) {
        if method != self.stems.method {
            self.stems.method = method;
            self.stems.method_changed = Some(method);
        }
    }

    /// The method the user chose since the last call, once, for the shell to save.
    pub fn take_stems_method_changed(&mut self) -> Option<StemsMethod> {
        self.stems.method_changed.take()
    }

    /// Whether the Spleeter model file is there (as the dialog last looked).
    pub fn stem_model_state(&self) -> StemsModelState {
        self.stems.model_state
    }

    /// Deletes the downloaded model (the next use asks again).
    ///
    /// # Errors
    /// The file could not be deleted.
    pub fn delete_stem_model(&mut self) -> Result<(), String> {
        self.stems.model.delete()?;
        self.stems.model_state = self.stems.model.state();
        Ok(())
    }

    /// Starts the download on its worker.
    pub(super) fn start_model_download(&mut self) {
        let cancel = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(Mutex::new(None));
        let result = Arc::new(Mutex::new(None));
        let model = Arc::clone(&self.stems.model);
        let (c, p, r) = (
            Arc::clone(&cancel),
            Arc::clone(&progress),
            Arc::clone(&result),
        );
        let worker = std::thread::Builder::new()
            .name("atomik-stems-download".into())
            .spawn(move || {
                let outcome = model.download(
                    &mut |received, total| {
                        *p.lock().unwrap_or_else(|e| e.into_inner()) = Some((received, total));
                    },
                    &c,
                );
                *r.lock().unwrap_or_else(|e| e.into_inner()) = Some(outcome);
            })
            .ok();
        if worker.is_none() {
            let message = "The download could not be started".to_owned();
            self.reject(message.clone());
            if let Some(d) = &mut self.stems.dialog {
                d.stage = Stage::Failed { message };
            }
            return;
        }
        self.stems.downloaded = (0, self.stems.model.bytes());
        self.stems.download = Some(DownloadJob {
            cancel,
            progress,
            result,
            worker,
        });
        if let Some(d) = &mut self.stems.dialog {
            d.stage = Stage::Downloading;
        }
    }

    /// Once a frame: the download's progress and answer.
    pub(crate) fn stems_frame(&mut self) {
        let Some(job) = &self.stems.download else {
            return;
        };
        let answer = job.result.lock().unwrap_or_else(|e| e.into_inner()).take();
        let progress = *job.progress.lock().unwrap_or_else(|e| e.into_inner());
        match answer {
            None => {
                if let Some(p) = progress {
                    self.stems.downloaded = p;
                }
            }
            Some(Ok(())) => {
                self.stems.download = None;
                self.stems.model_state = self.stems.model.state();
                if let Some(d) = &mut self.stems.dialog {
                    d.stage = Stage::Options;
                }
                // The user asked to separate: go on with it.
                self.start_stems();
            }
            Some(Err(message)) => {
                let cancelled = job.cancel.load(Ordering::SeqCst);
                self.stems.download = None;
                self.stems.model_state = self.stems.model.state();
                if let Some(d) = &mut self.stems.dialog {
                    d.stage = if cancelled {
                        Stage::Consent
                    } else {
                        Stage::Failed {
                            message: message.clone(),
                        }
                    };
                }
                self.reject(if cancelled {
                    "The model download was cancelled".to_owned()
                } else {
                    format!("Stem separation failed: {message}")
                });
            }
        }
    }
}
