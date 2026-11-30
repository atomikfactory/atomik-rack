//! The host of one ARA plug-in: its factory, the negotiated API generation and the counted
//! initialisation of the interface.
//!
//! An [`AraHost`] is made from the `ARAFactory` a plug-in publishes (the format backend finds it:
//! VST3 reads it from the ARA class of the plug-in's factory). Opening one checks the factory,
//! agrees on the API generation (the host's highest the plug-in speaks, never below 2.0 final),
//! and initialises ARA in the plug-in: once per factory in this process, however many hosts and
//! documents use it, and `uninitializeARA` when the last of them is gone. Every initialisation
//! gives the plug-in the host's assert function, which writes what the plug-in reports to the
//! list [`take_asserts`] returns.

use crate::access::SourceOpener;
use crate::controller::DocumentController;
use crate::error::AraError;
use atomik_ara_api::{
    ARAAPIGeneration, ARAAssertCategory, ARAAssertFunction, ARAContentType, ARAFactory,
    ARAInterfaceConfiguration, implemented_struct_size, kARAAPIGeneration_2_0_Final,
    kARAAPIGeneration_2_3_Final, kARAFactoryMinSize, read_member,
};
use atomik_plugin_host::AraFactoryHandle;
use std::cell::UnsafeCell;
use std::collections::BTreeMap;
use std::ffi::{CStr, c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};

/// The longest text read from the plug-in's static description, in bytes.
const MAX_TEXT: usize = 1024;
/// The most content types read from the factory.
const MAX_CONTENT_TYPES: usize = 256;
/// The most older archive ids read from the factory.
const MAX_COMPATIBLE_IDS: usize = 64;
/// The most asserts kept; later ones are dropped.
const MAX_ASSERTS: usize = 256;

/// What the plug-in reported through the host's assert function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AraAssert {
    /// The interface's assert category (`kARAAssert...`: 0, -1 invalid argument, -2 invalid
    /// state, -3 invalid thread).
    pub category: ARAAssertCategory,
    /// The plug-in's diagnosis.
    pub text: String,
}

static ASSERTS: Mutex<Vec<AraAssert>> = Mutex::new(Vec::new());

/// Takes what plug-ins reported through the host's assert function since the last call. The
/// list is process-wide: the assert function is one for every document of every plug-in.
pub fn take_asserts() -> Vec<AraAssert> {
    std::mem::take(&mut *ASSERTS.lock().unwrap_or_else(PoisonError::into_inner))
}

/// How many asserts the list holds now: a mark for [`asserts_since`].
pub(crate) fn asserts_mark() -> usize {
    ASSERTS.lock().unwrap_or_else(PoisonError::into_inner).len()
}

/// The diagnoses the plug-in reported after `mark` (a best effort: a call of [`take_asserts`]
/// in between moves the mark, and then fewer are found).
pub(crate) fn asserts_since(mark: usize) -> Vec<String> {
    ASSERTS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(mark..)
        .map(|list| list.iter().map(|a| a.text.clone()).collect())
        .unwrap_or_default()
}

// SAFETY: the assert function the plug-in may call from any thread; the diagnosis is a
// null-terminated string valid for the call, or null.
unsafe extern "C" fn on_assert(
    category: ARAAssertCategory,
    _arg: *const c_void,
    text: *const c_char,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let text = if text.is_null() {
            String::new()
        } else {
            // SAFETY: a non-null diagnosis is null-terminated and valid for the call.
            unsafe { CStr::from_ptr(text) }
                .to_string_lossy()
                .into_owned()
        };
        let mut list = ASSERTS.lock().unwrap_or_else(PoisonError::into_inner);
        if list.len() < MAX_ASSERTS {
            list.push(AraAssert { category, text });
        }
    }));
}

/// The address of the assert function pointer the plug-in is given: one slot for the life of
/// the process, as the interface asks.
struct AssertSlot(UnsafeCell<Option<ARAAssertFunction>>);
// SAFETY: the slot is written once, at its creation, and only read after.
unsafe impl Sync for AssertSlot {}

static ASSERT_SLOT: AssertSlot = AssertSlot(UnsafeCell::new(Some(on_assert)));

/// Hosts using each factory (by address) in this process.
static INITS: Mutex<BTreeMap<usize, usize>> = Mutex::new(BTreeMap::new());

/// What the host needs of a document it opens: its name, the rate of the song (frames to seconds)
/// and where the audio of its sources comes from.
pub struct DocumentConfig {
    /// The document's name.
    pub name: String,
    /// The sample rate of the song and of every source, in hertz.
    pub rate: u32,
    /// Opens the audio of a source for the plug-in's readers.
    pub opener: Arc<dyn SourceOpener>,
}

/// One ARA plug-in's factory, initialised.
pub struct AraHost {
    factory: *const ARAFactory,
    name: String,
    factory_id: String,
    archive_id: String,
    compatible_ids: Vec<String>,
    generation: ARAAPIGeneration,
    content_types: Vec<ARAContentType>,
    /// What keeps the plug-in's library loaded, when the host was opened from a
    /// [`AraFactoryHandle`]. Declared last: it is dropped after the host's own `Drop` has
    /// uninitialised the plug-in.
    keeper: Option<Box<dyn std::any::Any>>,
}

/// The bounded text behind a string of the plug-in's static description.
///
/// # Safety
/// `p` is null or points at readable bytes up to a NUL or [`MAX_TEXT`] bytes, whichever is first.
unsafe fn text(p: *const c_char, what: &str) -> Result<String, AraError> {
    if p.is_null() {
        return Ok(String::new());
    }
    let mut len = 0;
    // SAFETY: the caller promises the bytes up to the NUL or the bound are readable.
    while len < MAX_TEXT && unsafe { p.add(len).read() } != 0 {
        len += 1;
    }
    if len == MAX_TEXT {
        return Err(AraError::Refused(format!(
            "{what} is not terminated within {MAX_TEXT} bytes"
        )));
    }
    // SAFETY: `len` bytes up to a NUL were just read.
    let bytes = unsafe { std::slice::from_raw_parts(p.cast::<u8>(), len) };
    Ok(String::from_utf8_lossy(bytes).into_owned())
}

impl AraHost {
    /// Opens a plug-in's factory: checks it, agrees on the API generation and initialises ARA in
    /// the plug-in (once for every host of this factory in the process).
    ///
    /// # Errors
    /// The factory is shorter than the first version of the interface, lacks a function the host
    /// needs, has an unterminated string or no id, or speaks no generation this host speaks.
    ///
    /// # Safety
    /// `factory` is null or points at the `ARAFactory` the plug-in published, valid for reads
    /// (with the strings and tables it points at) for as long as the plug-in's module stays
    /// loaded, which the caller keeps longer than the returned host and every document made
    /// from it.
    pub unsafe fn open(factory: *const ARAFactory) -> Result<Rc<AraHost>, AraError> {
        if factory.is_null() {
            return Err(AraError::Refused("the plug-in gave no factory".to_string()));
        }
        // SAFETY: a non-null factory is readable for its first member.
        let size = unsafe { read_member!(factory, ARAFactory, structSize) };
        if size < kARAFactoryMinSize {
            return Err(AraError::Refused(format!(
                "the factory is {size} bytes, shorter than the {kARAFactoryMinSize} of its first version"
            )));
        }
        // SAFETY: the struct reaches every member up to `supportedPlaybackTransformationFlags`
        // (checked above); the strings and tables are the plug-in's static data.
        let (lowest, highest, init, uninit, create) = unsafe {
            (
                read_member!(factory, ARAFactory, lowestSupportedApiGeneration),
                read_member!(factory, ARAFactory, highestSupportedApiGeneration),
                read_member!(factory, ARAFactory, initializeARAWithConfiguration),
                read_member!(factory, ARAFactory, uninitializeARA),
                read_member!(factory, ARAFactory, createDocumentControllerWithDocument),
            )
        };
        if init.is_none() || uninit.is_none() || create.is_none() {
            return Err(AraError::Refused(
                "the factory lacks an initialisation or creation function".to_string(),
            ));
        }
        let desired = highest.min(kARAAPIGeneration_2_3_Final);
        if lowest > highest || desired < kARAAPIGeneration_2_0_Final || lowest > desired {
            return Err(AraError::Refused(format!(
                "the plug-in speaks ARA API generation {lowest} to {highest}, this host needs one \
                 between {kARAAPIGeneration_2_0_Final} and {kARAAPIGeneration_2_3_Final}"
            )));
        }
        // SAFETY: the strings are the plug-in's static data, read within their bounds.
        let (name, factory_id, archive_id) = unsafe {
            (
                text(read_member!(factory, ARAFactory, plugInName), "the name")?,
                text(
                    read_member!(factory, ARAFactory, factoryID),
                    "the factory id",
                )?,
                text(
                    read_member!(factory, ARAFactory, documentArchiveID),
                    "the archive id",
                )?,
            )
        };
        if factory_id.is_empty() || archive_id.is_empty() {
            return Err(AraError::Refused(
                "the factory has no id or no archive id".to_string(),
            ));
        }
        // SAFETY: as above for the list of older archive ids, bounded by its count.
        let compatible_ids = unsafe {
            let count = read_member!(factory, ARAFactory, compatibleDocumentArchiveIDsCount);
            let ids = read_member!(factory, ARAFactory, compatibleDocumentArchiveIDs);
            if count > MAX_COMPATIBLE_IDS || (count > 0 && ids.is_null()) {
                return Err(AraError::Refused(
                    "the factory's list of older archive ids is not valid".to_string(),
                ));
            }
            let mut out = Vec::with_capacity(count);
            for i in 0..count {
                out.push(text(ids.add(i).read_unaligned(), "an older archive id")?);
            }
            out
        };
        // SAFETY: as above for the content type table, bounded by its count.
        let content_types = unsafe {
            let count = read_member!(factory, ARAFactory, analyzeableContentTypesCount);
            let types = read_member!(factory, ARAFactory, analyzeableContentTypes);
            if count > MAX_CONTENT_TYPES || (count > 0 && types.is_null()) {
                return Err(AraError::Refused(
                    "the factory's content type list is not valid".to_string(),
                ));
            }
            (0..count).map(|i| types.add(i).read_unaligned()).collect()
        };
        // Initialise once per factory in this process.
        let mut inits = INITS.lock().unwrap_or_else(PoisonError::into_inner);
        let uses = inits.entry(factory as usize).or_insert(0);
        if *uses == 0 {
            let config = ARAInterfaceConfiguration {
                structSize: implemented_struct_size!(
                    ARAInterfaceConfiguration,
                    assertFunctionAddress
                ),
                desiredApiGeneration: desired,
                assertFunctionAddress: ASSERT_SLOT.0.get(),
            };
            if let Some(init) = init {
                // SAFETY: the plug-in's own function, called with a configuration that lives for
                // the call; the assert function slot lives for the process.
                unsafe { init(&raw const config) };
            }
        }
        *uses += 1;
        drop(inits);
        Ok(Rc::new(AraHost {
            factory,
            name,
            factory_id,
            archive_id,
            compatible_ids,
            generation: desired,
            content_types,
            keeper: None,
        }))
    }

    /// Opens the host of a factory a format backend found and keeps loaded: as [`AraHost::open`],
    /// with the handle's keeper held until the host is gone, so no `unsafe` is needed where the
    /// plug-in is hosted.
    ///
    /// # Errors
    /// As [`AraHost::open`].
    pub fn open_handle(handle: AraFactoryHandle) -> Result<Rc<AraHost>, AraError> {
        let (address, _info, keeper) = handle.into_parts();
        // SAFETY: the backend that made the handle promised the address is the plug-in's
        // factory, valid while the keeper lives; the keeper is stored in the host, which is
        // dropped before the library goes.
        let host = unsafe { Self::open(address as *const ARAFactory) }?;
        // The host was just made: nobody else holds it yet.
        let mut host = host;
        match Rc::get_mut(&mut host) {
            Some(h) => h.keeper = Some(keeper),
            None => std::mem::forget(keeper),
        }
        Ok(host)
    }

    /// The plug-in's name as the factory states it.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The factory's stable id.
    pub fn factory_id(&self) -> &str {
        &self.factory_id
    }

    /// The id the plug-in writes in the archives of its documents.
    pub fn archive_id(&self) -> &str {
        &self.archive_id
    }

    /// The older archive ids the plug-in lists as ones it can still read.
    pub fn compatible_archive_ids(&self) -> &[String] {
        &self.compatible_ids
    }

    /// True when the plug-in reads archives written under `id`: its own archive id or one it
    /// lists as readable.
    pub fn accepts_archive_id(&self, id: &str) -> bool {
        self.archive_id == id || self.compatible_ids.iter().any(|c| c == id)
    }

    /// The API generation agreed with the plug-in (the interface's `kARAAPIGeneration_...`).
    pub fn generation(&self) -> u32 {
        u32::try_from(self.generation).unwrap_or(0)
    }

    pub(crate) fn factory(&self) -> *const ARAFactory {
        self.factory
    }

    pub(crate) fn content_types(&self) -> &[ARAContentType] {
        &self.content_types
    }

    /// Makes the plug-in's document controller for a new document on the calling thread, which
    /// becomes the document's model thread: every later call on it, and the creation and
    /// destruction of the instances bound to it, happen there.
    ///
    /// # Errors
    /// The plug-in refuses to make a controller, or its controller lacks a function the host
    /// needs (its table must reach `storeObjectsToArchive`).
    pub fn create_document(
        self: &Rc<Self>,
        config: DocumentConfig,
    ) -> Result<DocumentController, AraError> {
        DocumentController::create(Rc::clone(self), config)
    }
}

impl Drop for AraHost {
    fn drop(&mut self) {
        let last = {
            let mut inits = INITS.lock().unwrap_or_else(PoisonError::into_inner);
            match inits.get_mut(&(self.factory as usize)) {
                Some(uses) if *uses > 1 => {
                    *uses -= 1;
                    false
                }
                Some(_) => {
                    inits.remove(&(self.factory as usize));
                    true
                }
                None => false,
            }
        };
        if last {
            // SAFETY: the factory is valid while the module is loaded (the caller of `open`
            // promised), and this is the call that matches the last initialisation.
            unsafe {
                if let Some(uninit) = read_member!(self.factory, ARAFactory, uninitializeARA) {
                    uninit();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_plugin_reports_after_a_mark_is_found_without_taking_it() {
        // The assert list is process-wide and this is the only test of the library that fills it.
        let _ = take_asserts();
        // SAFETY: the diagnoses are NUL-terminated strings that live for the calls.
        unsafe {
            on_assert(-1, std::ptr::null(), c"before".as_ptr());
        }
        let mark = asserts_mark();
        assert_eq!(mark, 1);
        // SAFETY: as above.
        unsafe {
            on_assert(-2, std::ptr::null(), c"first".as_ptr());
            on_assert(-3, std::ptr::null(), std::ptr::null());
        }
        assert_eq!(asserts_since(mark), ["first", ""]);
        assert_eq!(asserts_since(0).len(), 3);
        assert!(asserts_since(99).is_empty());
        let taken = take_asserts();
        assert_eq!(taken.len(), 3, "looking took nothing");
        assert_eq!(taken[0].category, -1);
        assert!(asserts_since(mark).is_empty(), "and a take moves the mark");
    }
}
