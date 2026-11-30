//! What the plugin seam knows of ARA (Audio Random Access), the extension that lets a plugin read
//! the audio of a song at any position and edit it in place.
//!
//! This is plain data and a registry, no format code:
//!
//! * [`AraInfo`] is what a scan learns of a plugin's ARA side (the static description its format
//!   publishes); a plugin without one has none.
//! * [`AraRoles`] are the jobs an instance may be given, [`AraBinding`] names the document an
//!   instance is bound to and the roles it gets, and [`InstantiateOptions`] carries a binding to
//!   [`crate::PluginBackend::instantiate_with`].
//! * [`register_ara_controller`] and its two companions tie an [`AraDocumentId`] to the document
//!   controller that the code owning the document created, so a backend that binds an instance
//!   can find the controller by id without the seam naming a format's types. The registered
//!   value is opaque to this crate.
//!
//! Nothing here starts ARA: a scan reads the static description only, and an instance is bound
//! only when a caller asks for it with an [`AraBinding`].

use serde::{Deserialize, Serialize};
use std::any::Any;
use std::collections::BTreeMap;
use std::ops::BitOr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};

/// What a scan learned of a plugin's ARA side: the static description its factory publishes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AraInfo {
    /// The factory's stable identifier.
    pub factory_id: String,
    /// The plugin's name as the factory states it.
    pub name: String,
    /// The maker's name.
    pub vendor: String,
    /// The plugin's version text.
    pub version: String,
    /// Where to read about the plugin.
    pub url: String,
    /// The lowest and the highest ARA API generation the plugin speaks.
    pub generation: (u32, u32),
    /// The id the plugin writes in the archives of its documents.
    pub archive_id: String,
    /// The older archive ids the plugin can still read.
    pub compatible_archive_ids: Vec<String>,
    /// The playback transformations the plugin supports, as the format's flag bits.
    pub transformations: u32,
    /// The content types the plugin can analyse, as the format's numbers.
    pub content_types: Vec<u32>,
}

/// The jobs an ARA instance of a plugin may be given: a set of the three role bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct AraRoles(u32);

impl AraRoles {
    /// No role.
    pub const NONE: Self = Self(0);
    /// Renders the playback of the regions it is given.
    pub const PLAYBACK: Self = Self(1);
    /// Renders previews (audition) while editing.
    pub const EDITOR_RENDERER: Self = Self(2);
    /// Is the editor's view: shows the selection and the window.
    pub const EDITOR_VIEW: Self = Self(4);
    /// Every role.
    pub const ALL: Self = Self(7);

    /// The role bits (`1` playback, `2` editor renderer, `4` editor view).
    pub const fn bits(self) -> u32 {
        self.0
    }

    /// The roles of `bits`; `None` when a bit is not a role.
    pub const fn from_bits(bits: u32) -> Option<Self> {
        if bits & !Self::ALL.0 == 0 {
            Some(Self(bits))
        } else {
            None
        }
    }

    /// True when no role is set.
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// True when every role of `other` is set here.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}

impl BitOr for AraRoles {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

/// A playback region of an ARA document, as the owner of the document knows it: an opaque value
/// (the address of the plug-in's region) that only a format backend turns back into a
/// reference. Instances are told which regions to render by these.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AraRegionRef(pub usize);

/// A region sequence of an ARA document (one track of the song), as the owner of the document
/// knows it: an opaque value like [`AraRegionRef`]. The editor's renderer is told which sequences
/// it may preview, and the editor's view which are selected, by these.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AraSequenceRef(pub usize);

/// What the host has selected, for the editor's view: ordered by importance, the focused object
/// first. An empty selection is valid and is sent as well.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AraSelection {
    /// The selected playback regions (clips).
    pub regions: Vec<AraRegionRef>,
    /// The selected region sequences (tracks).
    pub sequences: Vec<AraSequenceRef>,
    /// A selected time range `(start, duration)` in seconds of song time; `None` for a selection
    /// of objects.
    pub range: Option<(f64, f64)>,
}

/// Names an ARA document whose controller was registered with [`register_ara_controller`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AraDocumentId(pub u64);

/// How an instance is bound to an ARA document when it is created.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AraBinding {
    /// The document to bind to.
    pub document: AraDocumentId,
    /// Every role the song's design gives to some instance of the document.
    pub known: AraRoles,
    /// The roles of this instance: a non-empty part of `known`.
    pub assigned: AraRoles,
}

impl AraBinding {
    /// Why the binding cannot be made, when it cannot: no assigned role, or an assigned role that
    /// is not known.
    pub fn problem(&self) -> Option<&'static str> {
        if self.assigned.is_empty() {
            Some("an ARA binding needs at least one role")
        } else if !self.known.contains(self.assigned) {
            Some("an ARA binding assigns a role the document does not know")
        } else {
            None
        }
    }
}

/// What an instance is created with besides its plugin (see
/// [`crate::PluginBackend::instantiate_with`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct InstantiateOptions {
    /// Bind the instance to an ARA document: before its first activation or state load.
    pub ara: Option<AraBinding>,
}

/// A plugin's ARA factory, found and kept loaded by the format backend that owns the plugin's
/// library: the address of the static description the plugin published and what keeps the
/// library loaded for as long as the handle lives. The code that owns the document turns it into
/// a host (`AraHost` in the ARA crate); the seam itself reads nothing from it.
pub struct AraFactoryHandle {
    factory: usize,
    info: AraInfo,
    keep: Box<dyn Any>,
}

impl AraFactoryHandle {
    /// A handle on the factory at `factory` whose library `keep` keeps loaded, with the plugin's
    /// description as the scan reads it.
    ///
    /// Only a format backend that owns the library makes one (this crate holds no `unsafe`, so
    /// the promise cannot be a contract of the function): `factory` is the address of the
    /// plugin's `ARAFactory`, valid for reads, with the strings and tables it points at, for as
    /// long as `keep` is alive, and `keep` keeps at least the library alive.
    pub fn new(factory: usize, info: AraInfo, keep: Box<dyn Any>) -> Self {
        Self {
            factory,
            info,
            keep,
        }
    }

    /// The address of the plugin's factory description.
    pub fn factory(&self) -> usize {
        self.factory
    }

    /// What the plugin's factory says of itself.
    pub fn info(&self) -> &AraInfo {
        &self.info
    }

    /// The handle in parts: the factory's address, its description and the keeper, which the
    /// owner of the host holds until the host is gone.
    pub fn into_parts(self) -> (usize, AraInfo, Box<dyn Any>) {
        (self.factory, self.info, self.keep)
    }
}

impl std::fmt::Debug for AraFactoryHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AraFactoryHandle")
            .field("name", &self.info.name)
            .finish()
    }
}

/// The registered controllers: id to the opaque value the owner of the document gave.
static CONTROLLERS: Mutex<BTreeMap<u64, usize>> = Mutex::new(BTreeMap::new());
/// The next id to hand out (0 is never an id).
static NEXT_DOCUMENT: AtomicU64 = AtomicU64::new(1);

/// Registers a document controller (an opaque value: the address of the format's controller
/// reference) and returns the id an [`AraBinding`] names it with. The registration lasts until
/// [`forget_ara_controller`]; the caller keeps the controller alive at least as long, and longer
/// than every instance bound to it.
pub fn register_ara_controller(controller: usize) -> AraDocumentId {
    let id = NEXT_DOCUMENT.fetch_add(1, Ordering::Relaxed);
    CONTROLLERS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(id, controller);
    AraDocumentId(id)
}

/// The controller registered under `id`.
pub fn ara_controller(id: AraDocumentId) -> Option<usize> {
    CONTROLLERS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&id.0)
        .copied()
}

/// Ends the registration of `id`; an instance created afterwards cannot bind to it.
pub fn forget_ara_controller(id: AraDocumentId) {
    CONTROLLERS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(&id.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roles_are_the_three_bits_and_nothing_else() {
        assert_eq!(AraRoles::PLAYBACK.bits(), 1);
        assert_eq!(AraRoles::EDITOR_RENDERER.bits(), 2);
        assert_eq!(AraRoles::EDITOR_VIEW.bits(), 4);
        assert_eq!(
            AraRoles::PLAYBACK | AraRoles::EDITOR_VIEW,
            AraRoles::from_bits(5).unwrap()
        );
        assert_eq!(AraRoles::from_bits(8), None);
        assert_eq!(AraRoles::from_bits(7), Some(AraRoles::ALL));
        assert!(AraRoles::ALL.contains(AraRoles::EDITOR_RENDERER));
        assert!(!AraRoles::PLAYBACK.contains(AraRoles::ALL));
        assert!(AraRoles::NONE.is_empty() && !AraRoles::PLAYBACK.is_empty());
    }

    #[test]
    fn a_binding_assigns_known_roles_and_at_least_one() {
        let doc = AraDocumentId(1);
        let ok = AraBinding {
            document: doc,
            known: AraRoles::PLAYBACK | AraRoles::EDITOR_VIEW,
            assigned: AraRoles::PLAYBACK,
        };
        assert_eq!(ok.problem(), None);
        let none = AraBinding {
            assigned: AraRoles::NONE,
            ..ok
        };
        assert!(none.problem().is_some());
        let unknown = AraBinding {
            assigned: AraRoles::EDITOR_RENDERER,
            ..ok
        };
        assert!(unknown.problem().is_some());
    }

    #[test]
    fn a_registered_controller_is_found_until_it_is_forgotten() {
        let a = register_ara_controller(0x1000);
        let b = register_ara_controller(0x2000);
        assert_ne!(a, b);
        assert_eq!(ara_controller(a), Some(0x1000));
        assert_eq!(ara_controller(b), Some(0x2000));
        forget_ara_controller(a);
        assert_eq!(ara_controller(a), None);
        assert_eq!(ara_controller(b), Some(0x2000));
        forget_ara_controller(b);
    }
}
