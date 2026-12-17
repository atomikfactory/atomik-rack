//! How a host opens the ARA document of a plugin: a capability of the backend, not a question the
//! caller answers by looking at where plugins run.
//!
//! The owner of a document asks an [`AraOpener`] and is given either the document, ready at once
//! (a plugin in this process), or an opening in progress that it polls from its main thread each
//! frame (a plugin in a child process of its own, which the interface never waits for). What the
//! backend is made of stays behind the seam: [`LocalAraOpener`] opens the plugin's factory in this
//! process, the sandbox's backend starts a child, and a test hands in a fake of its own.

use crate::access::SourceOpener;
use crate::document::{AraDocument, LocalAraDocument};
use crate::error::AraError;
use atomik_device_sdk::PluginRef;
use atomik_plugin_host::PluginBackend;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

/// What a document of an ARA plugin is opened with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AraOpenConfig {
    /// The document's name.
    pub name: String,
    /// The sample rate of the song and of every source, in hertz.
    pub rate: u32,
    /// The folders the plugin may read the audio of its sources from. A path outside them is
    /// refused by a child; a document in this process reads through the opener it is given.
    pub folders: Vec<PathBuf>,
}

/// A document that is being opened somewhere else: polled until it is there.
pub trait PendingAraOpen {
    /// The document, or why it could not be opened, once; `None` while the plugin has not
    /// answered. Never waits.
    fn poll(&mut self) -> Option<Result<Box<dyn AraDocument>, AraError>>;
}

/// What opening a document gave.
pub enum AraOpening {
    /// The document is open already (a plugin in this process).
    Ready(Box<dyn AraDocument>),
    /// The document is being opened in a process of its own; poll it. The folders of the
    /// [`AraOpenConfig`] are the ones the child may read from.
    Pending(Box<dyn PendingAraOpen>),
}

/// A backend that can open the ARA document of a plugin of its format.
pub trait AraOpener {
    /// Starts opening the document of `plugin`. `files` is how the plugin reads the audio of the
    /// song's sources when it runs in this process (a child reads the folders of `config`).
    ///
    /// # Errors
    /// The backend cannot run ARA for this plugin, or its process cannot be started.
    fn begin_open(
        &self,
        plugin: &PluginRef,
        config: &AraOpenConfig,
        files: Arc<dyn SourceOpener>,
    ) -> Result<AraOpening, AraError>;
}

/// The opener of a backend whose plugins run in this process: the plugin's factory is loaded by
/// the backend and the document is made on the calling thread.
pub struct LocalAraOpener {
    backend: Rc<dyn PluginBackend>,
}

impl LocalAraOpener {
    /// An opener over `backend`, which hands out the plugin's ARA factory
    /// ([`PluginBackend::open_ara_factory`]).
    pub fn new(backend: Rc<dyn PluginBackend>) -> Self {
        Self { backend }
    }
}

impl AraOpener for LocalAraOpener {
    fn begin_open(
        &self,
        plugin: &PluginRef,
        config: &AraOpenConfig,
        files: Arc<dyn SourceOpener>,
    ) -> Result<AraOpening, AraError> {
        let handle = self
            .backend
            .open_ara_factory(plugin)
            .map_err(|e| AraError::Refused(e.to_string()))?;
        let doc = LocalAraDocument::open(handle, &config.name, config.rate, files)?;
        Ok(AraOpening::Ready(Box::new(doc)))
    }
}
