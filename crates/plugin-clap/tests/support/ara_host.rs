//! A bare ARA host for the CLAP tests: the test plugin library loaded a second time to read its
//! strict plug-in's records through the library's test hooks, and a document controller made
//! through the `ARAFactory` a backend gave, with a host that has no sources and no model. Items
//! are `pub` for the test files that use them.
#![allow(dead_code)] // Justification: each test file uses a different subset of the helpers.

use atomik_ara_api::*;
use libloading::Library;
use std::ffi::{c_char, c_void};
use std::path::Path;

/// The function type of the library's counting hooks.
// SAFETY: a pointer type only; every call is inside an `unsafe` block that says why it is valid.
pub type HookFn = unsafe extern "C" fn() -> u64;

/// The test hooks of the ARA test library: the file a backend loaded, loaded again (the operating
/// system gives the same instance, so the plug-in's records are shared).
pub struct Hooks {
    lib: Library,
}

impl Hooks {
    /// Opens the library behind the plugin file at `path`.
    pub fn open(path: &Path) -> Self {
        // SAFETY: loading the test library runs its entry code; it is a test plugin of this
        // repository.
        let lib = unsafe { Library::new(path) }.expect("loads");
        Self { lib }
    }

    fn hook(&self, name: &[u8]) -> u64 {
        // SAFETY: the symbol is the library's test hook with this signature.
        unsafe {
            let f: libloading::Symbol<HookFn> = self.lib.get(name).expect("hook");
            f()
        }
    }

    /// How many misuses of the ARA interface the plug-in has recorded.
    pub fn violations(&self) -> u64 {
        self.hook(b"atomik_ara_violation_count\0")
    }

    /// Calls of `initializeARA` not yet matched by `uninitializeARA`.
    pub fn init_count(&self) -> u64 {
        self.hook(b"atomik_ara_init_count\0")
    }
}

// ----- the bare host --------------------------------------------------------------------------------

// SAFETY: a host function the plug-in may call; this host has no sources, so no reader opens.
unsafe extern "C" fn no_reader(
    _c: ARAAudioAccessControllerHostRef,
    _s: ARAAudioSourceHostRef,
    _wide: ARABool,
) -> ARAAudioReaderHostRef {
    ARAAudioReaderHostRef::NULL
}

// SAFETY: a host function the plug-in may call; there is nothing to read.
unsafe extern "C" fn no_read(
    _c: ARAAudioAccessControllerHostRef,
    _r: ARAAudioReaderHostRef,
    _p: ARASamplePosition,
    _n: ARASampleCount,
    _b: *const *mut c_void,
) -> ARABool {
    kARAFalse
}

// SAFETY: a host function the plug-in may call.
unsafe extern "C" fn no_close(_c: ARAAudioAccessControllerHostRef, _r: ARAAudioReaderHostRef) {}

// SAFETY: a host function the plug-in may call; the archive is empty.
unsafe extern "C" fn archive_size(
    _c: ARAArchivingControllerHostRef,
    _r: ARAArchiveReaderHostRef,
) -> ARASize {
    0
}

// SAFETY: a host function the plug-in may call; the archive is empty.
unsafe extern "C" fn archive_read(
    _c: ARAArchivingControllerHostRef,
    _r: ARAArchiveReaderHostRef,
    _p: ARASize,
    _n: ARASize,
    _b: *mut ARAByte,
) -> ARABool {
    kARAFalse
}

// SAFETY: a host function the plug-in may call; nothing is kept.
unsafe extern "C" fn archive_write(
    _c: ARAArchivingControllerHostRef,
    _w: ARAArchiveWriterHostRef,
    _p: ARASize,
    _n: ARASize,
    _b: *const ARAByte,
) -> ARABool {
    kARATrue
}

// SAFETY: a host function the plug-in may call.
unsafe extern "C" fn progress(_c: ARAArchivingControllerHostRef, _v: f32) {}

pub static AUDIO: ARAAudioAccessControllerInterface = ARAAudioAccessControllerInterface {
    structSize: size_of::<ARAAudioAccessControllerInterface>(),
    createAudioReaderForSource: Some(no_reader),
    readAudioSamples: Some(no_read),
    destroyAudioReader: Some(no_close),
};

pub static ARCHIVING: ARAArchivingControllerInterface = ARAArchivingControllerInterface {
    structSize: kARAArchivingControllerInterfaceMinSize,
    getArchiveSize: Some(archive_size),
    readBytesFromArchive: Some(archive_read),
    writeBytesToArchive: Some(archive_write),
    notifyDocumentArchivingProgress: Some(progress),
    notifyDocumentUnarchivingProgress: Some(progress),
    getDocumentArchiveID: None,
};

/// The address of the assert function pointer the plug-in is given.
pub struct Slot(std::cell::UnsafeCell<Option<ARAAssertFunction>>);
// SAFETY: the slot is written once at its creation and only read after.
unsafe impl Sync for Slot {}

// SAFETY: the host's assert function: it records nothing, the test reads the violation count.
unsafe extern "C" fn on_assert(_c: ARAAssertCategory, _a: *const c_void, _d: *const c_char) {}

pub static SLOT: Slot = Slot(std::cell::UnsafeCell::new(Some(on_assert)));

/// A document controller of the plug-in made through the `ARAFactory` the library gave.
pub struct Document {
    pub factory: *const ARAFactory,
    pub controller: ARADocumentControllerRef,
    pub table: *const ARADocumentControllerInterface,
}

impl Document {
    pub fn create(factory: *const ARAFactory) -> Self {
        let config = ARAInterfaceConfiguration {
            structSize: size_of::<ARAInterfaceConfiguration>(),
            desiredApiGeneration: kARAAPIGeneration_2_3_Final,
            assertFunctionAddress: SLOT.0.get(),
        };
        let host = ARADocumentControllerHostInstance {
            structSize: kARADocumentControllerHostInstanceMinSize,
            audioAccessControllerHostRef: ARAAudioAccessControllerHostRef::NULL,
            audioAccessControllerInterface: &AUDIO,
            archivingControllerHostRef: ARAArchivingControllerHostRef::NULL,
            archivingControllerInterface: &ARCHIVING,
            contentAccessControllerHostRef: ARAContentAccessControllerHostRef::NULL,
            contentAccessControllerInterface: std::ptr::null(),
            modelUpdateControllerHostRef: ARAModelUpdateControllerHostRef::NULL,
            modelUpdateControllerInterface: std::ptr::null(),
            playbackControllerHostRef: ARAPlaybackControllerHostRef::NULL,
            playbackControllerInterface: std::ptr::null(),
        };
        let props = ARADocumentProperties {
            structSize: size_of::<ARADocumentProperties>(),
            name: c"ara entry test".as_ptr(),
        };
        // SAFETY: the factory is the plug-in's static data; the configuration, host instance and
        // properties live for the calls.
        unsafe {
            let init = read_member!(factory, ARAFactory, initializeARAWithConfiguration).unwrap();
            init(&config);
            let create =
                read_member!(factory, ARAFactory, createDocumentControllerWithDocument).unwrap();
            let block = create(&host, &props);
            assert!(!block.is_null(), "the plug-in made a document controller");
            Self {
                factory,
                controller: read_member!(
                    block,
                    ARADocumentControllerInstance,
                    documentControllerRef
                ),
                table: read_member!(
                    block,
                    ARADocumentControllerInstance,
                    documentControllerInterface
                ),
            }
        }
    }

    pub fn destroy(self) {
        // SAFETY: the plug-in's own table and the controller it gave; no instance is left.
        unsafe {
            let destroy = read_member!(
                self.table,
                ARADocumentControllerInterface,
                destroyDocumentController
            )
            .unwrap();
            destroy(self.controller);
            read_member!(self.factory, ARAFactory, uninitializeARA).unwrap()();
        }
    }
}

/// The roles a bound instance was given, read from the extension instance by value.
pub fn roles(block: *const ARAPlugInExtensionInstance) -> (bool, bool, bool) {
    assert!(!block.is_null(), "the plug-in answered a binding");
    // SAFETY: the block is the plug-in's, valid until the instance is released.
    unsafe {
        (
            !read_member!(block, ARAPlugInExtensionInstance, playbackRendererRef).is_null(),
            !read_member!(block, ARAPlugInExtensionInstance, editorRendererRef).is_null(),
            !read_member!(block, ARAPlugInExtensionInstance, editorViewRef).is_null(),
        )
    }
}
