//! How the host core gets samples for the plug-in: the source opener the owner of the document
//! gives, and an in-memory one.
//!
//! The plug-in reads the audio of a source from its own threads, one thread per reader at a time,
//! at any position and in any size. The core answers every read itself: it clamps the request to
//! the file, fills what lies outside (before the start, past the end) with silence, and converts
//! to 64-bit samples when the reader was opened for them. A [`SourceRead`] therefore only ever
//! reads inside the file.

use crate::graph::SourceSpec;
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// Opens the audio of a source for reading.
pub trait SourceOpener: Send + Sync {
    /// Opens a reader on the source, from the file its [`SourceSpec::path`] names or from
    /// wherever the owner keeps the audio. One reader is made for each reader the plug-in opens.
    ///
    /// # Errors
    /// The audio cannot be opened; the plug-in's read fails and the failure is counted.
    fn open(&self, source: &SourceSpec) -> io::Result<Box<dyn SourceRead>>;
}

/// A reader on one source, used by one thread at a time.
pub trait SourceRead: Send {
    /// Fills one buffer per channel with the frames from `position`, as many as the buffers are
    /// long. The span always lies inside the file: the core never asks for a frame the source
    /// does not have.
    ///
    /// # Errors
    /// The audio cannot be read.
    fn read(&mut self, position: u64, out: &mut [&mut [f32]]) -> io::Result<()>;
}

/// A source opener over audio held in memory, by path: for tests and for callers that keep the
/// samples themselves.
#[derive(Default)]
pub struct MemoryOpener {
    files: Mutex<BTreeMap<PathBuf, Arc<Vec<Vec<f32>>>>>,
    opened: AtomicUsize,
}

impl MemoryOpener {
    /// An opener with no file.
    pub fn new() -> Self {
        Self::default()
    }

    /// Puts a file (one vector of samples per channel) under a path.
    pub fn insert(&self, path: impl Into<PathBuf>, channels: Vec<Vec<f32>>) {
        self.files
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(path.into(), Arc::new(channels));
    }

    /// Takes a file away: a later open of it fails.
    pub fn remove(&self, path: &Path) {
        self.files
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(path);
    }

    /// How many readers were opened so far.
    pub fn opened(&self) -> usize {
        self.opened.load(Ordering::SeqCst)
    }
}

struct MemoryReader(Arc<Vec<Vec<f32>>>);

impl SourceRead for MemoryReader {
    fn read(&mut self, position: u64, out: &mut [&mut [f32]]) -> io::Result<()> {
        let start = usize::try_from(position)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "position"))?;
        for (channel, buffer) in self.0.iter().zip(out.iter_mut()) {
            let end = start + buffer.len();
            let Some(from) = channel.get(start..end) else {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "a read past the end of the file",
                ));
            };
            buffer.copy_from_slice(from);
        }
        Ok(())
    }
}

impl SourceOpener for MemoryOpener {
    fn open(&self, source: &SourceSpec) -> io::Result<Box<dyn SourceRead>> {
        let file = self
            .files
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&source.path)
            .cloned()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no such file"))?;
        self.opened.fetch_add(1, Ordering::SeqCst);
        Ok(Box::new(MemoryReader(file)))
    }
}
