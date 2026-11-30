//! A bare ARA host for the VST3 tests: a test plugin library loaded as a host loads it (module
//! entry, factory, classes), the ARA entry points of its component, and a document controller
//! made through the `ARAFactory` of its ARA class, with a host that has no sources and no
//! model. The plug-in is strict: the misuses it recorded are read through the library's test
//! hooks. Items are `pub` for the test files that use them.
#![allow(dead_code)] // Justification: each test file uses a different subset of the helpers.

use ::vst3::Steinberg::{
    FUnknown, FUnknownVtbl, IPluginFactory, IPluginFactoryTrait, PClassInfo, TUID, kResultOk,
};
use ::vst3::{ComPtr, uid};
use atomik_ara_api::*;
use atomik_plugin_host::paths::Os;
use atomik_plugin_host::testing::{build_cdylib, vst3_bundle_binary};
use libloading::Library;
use std::ffi::{c_char, c_void};
use std::path::Path;

/// The module of the test library: loaded, entered, with its factory.
pub struct Module {
    /// Dropped first: the factory's code is in the library.
    pub factory: ComPtr<IPluginFactory>,
    pub lib: Library,
}

// The function types of the ARA entry point tables and of the module's exports, named once.
// SAFETY: pointer types only; every call is inside an `unsafe` block that says why it is valid.
pub type GetFactoryFn = unsafe extern "system" fn(*mut c_void) -> *const c_void;
// SAFETY: as above.
pub type BindAllFn = unsafe extern "system" fn(*mut c_void, *mut c_void) -> *const c_void;
// SAFETY: as above.
pub type BindFn = unsafe extern "system" fn(*mut c_void, *mut c_void, i32, i32) -> *const c_void;
// SAFETY: as above.
pub type InitFn = unsafe extern "system" fn() -> bool;
// SAFETY: as above.
pub type InitWithArgFn = unsafe extern "system" fn(*mut c_void) -> bool;
// SAFETY: as above.
pub type GetPluginFactoryFn = unsafe extern "system" fn() -> *mut IPluginFactory;
// SAFETY: as above.
pub type HookFn = unsafe extern "C" fn() -> u64;

#[repr(C)]
pub struct EntryVtbl {
    pub base: FUnknownVtbl,
    pub get_factory: GetFactoryFn,
    pub bind_all: BindAllFn,
}

#[repr(C)]
pub struct Entry2Vtbl {
    pub base: FUnknownVtbl,
    pub bind: BindFn,
}

#[repr(C)]
pub struct MainVtbl {
    pub base: FUnknownVtbl,
    pub get_factory: GetFactoryFn,
}

impl Module {
    /// Builds the library of `package`, loads it, enters it and takes its factory.
    pub fn open(package: &str) -> Self {
        let path = build_cdylib(package).expect("the library is built");
        Self::load(&path, true)
    }

    /// Loads the library behind the plugin file or bundle at `path` (the file a backend loaded:
    /// the operating system gives the same instance, so the plug-in's records are shared) and
    /// takes its factory without entering the module again.
    pub fn open_path(path: &Path) -> Self {
        let binary = if path.is_dir() {
            let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
            path.join(
                vst3_bundle_binary(Os::current(), std::env::consts::ARCH, &stem).expect("layout"),
            )
        } else {
            path.to_path_buf()
        };
        Self::load(&binary, false)
    }

    fn load(path: &Path, enter: bool) -> Self {
        // SAFETY: loading the test library runs its entry code; it is a test plugin of this
        // repository.
        let lib = unsafe { Library::new(path) }.expect("loads");
        // SAFETY: the symbols are the documented module entry points of the platform.
        let factory = unsafe {
            if enter && cfg!(windows) {
                let init: libloading::Symbol<InitFn> = lib.get(b"InitDll\0").expect("InitDll");
                assert!(init());
            } else if enter && cfg!(target_os = "macos") {
                let init: libloading::Symbol<InitWithArgFn> =
                    lib.get(b"bundleEntry\0").expect("bundleEntry");
                assert!(init(std::ptr::null_mut()));
            } else if enter {
                let init: libloading::Symbol<InitWithArgFn> =
                    lib.get(b"ModuleEntry\0").expect("ModuleEntry");
                assert!(init(std::ptr::null_mut()));
            }
            let get: libloading::Symbol<GetPluginFactoryFn> =
                lib.get(b"GetPluginFactory\0").expect("GetPluginFactory");
            ComPtr::from_raw(get()).expect("a factory")
        };
        Self { factory, lib }
    }

    /// `(class id, category, name)` of every class of the factory.
    pub fn classes(&self) -> Vec<(TUID, String, String)> {
        // SAFETY: plain calls of the factory's methods with a struct that lives for each call.
        unsafe {
            (0..self.factory.countClasses())
                .map(|i| {
                    let mut info: PClassInfo = std::mem::zeroed();
                    assert_eq!(self.factory.getClassInfo(i, &mut info), kResultOk);
                    (info.cid, text(&info.category), text(&info.name))
                })
                .collect()
        }
    }

    pub fn create(&self, cid: &TUID, iid: &TUID) -> *mut c_void {
        let mut obj = std::ptr::null_mut();
        // SAFETY: the ids are 16 bytes; the out pointer lives for the call.
        let r = unsafe {
            self.factory
                .createInstance(cid.as_ptr(), iid.as_ptr(), &mut obj)
        };
        assert_eq!(r, kResultOk, "createInstance");
        obj
    }

    pub fn violations(&self) -> u64 {
        // SAFETY: the symbol is the library's test hook with this signature.
        unsafe {
            let f: libloading::Symbol<HookFn> =
                self.lib.get(b"atomik_ara_violation_count\0").expect("hook");
            f()
        }
    }

    pub fn init_count(&self) -> u64 {
        // SAFETY: as above.
        unsafe {
            let f: libloading::Symbol<HookFn> =
                self.lib.get(b"atomik_ara_init_count\0").expect("hook");
            f()
        }
    }
}

pub fn text(chars: &[c_char]) -> String {
    chars
        .iter()
        .take_while(|c| **c != 0)
        .map(|c| *c as u8 as char)
        .collect()
}

/// Asks an object for an interface; null when it does not answer.
pub fn query(obj: *mut c_void, iid: &TUID) -> *mut c_void {
    let obj = live(obj);
    let mut out = std::ptr::null_mut();
    // SAFETY: a live COM object starts with its `FUnknown` table; the id is 16 bytes.
    let r = unsafe {
        let table = obj.cast::<*const FUnknownVtbl>().read();
        ((*table).queryInterface)(obj.as_ptr().cast::<FUnknown>(), iid, &mut out)
    };
    if r == kResultOk {
        out
    } else {
        std::ptr::null_mut()
    }
}

pub fn release(obj: *mut c_void) {
    let obj = live(obj);
    // SAFETY: a live COM object whose reference this test owns; it starts with its `FUnknown`
    // table.
    unsafe {
        let table = obj.cast::<*const FUnknownVtbl>().read();
        ((*table).release)(obj.as_ptr().cast::<FUnknown>());
    }
}

/// A COM object a test is about to call: a null one fails the test here, not in a call.
pub fn live(obj: *mut c_void) -> std::ptr::NonNull<c_void> {
    std::ptr::NonNull::new(obj).expect("a live COM object, not null")
}

pub fn tuid(words: [u32; 4]) -> TUID {
    uid(words[0], words[1], words[2], words[3])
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

pub fn atomik_test_ara_name(p: *const c_char) -> String {
    // SAFETY: a null-terminated string of the plug-in's static data.
    unsafe { std::ffi::CStr::from_ptr(p) }
        .to_string_lossy()
        .into_owned()
}

pub fn tuid_of(bytes: [u8; 16]) -> TUID {
    let mut t = [0 as ::vst3::Steinberg::int8; 16];
    for (d, s) in t.iter_mut().zip(bytes) {
        *d = s as ::vst3::Steinberg::int8;
    }
    t
}

impl Module {
    /// The `ARAFactory` of the `index`th class of the factory, which must be an ARA main factory
    /// class: created as `ARA::IMainFactory` and asked for its factory (static data of the
    /// plug-in, valid while the library is loaded).
    pub fn ara_factory(&self, index: usize) -> *const ARAFactory {
        let cid = self.classes()[index].0;
        let obj = live(self.create(&cid, &tuid(atomik_ara_api::vst3::IMAIN_FACTORY_IID)));
        // SAFETY: the object answered `IMainFactory`: its table is `MainVtbl`.
        let factory = unsafe {
            let table = obj.cast::<*const MainVtbl>().read();
            ((*table).get_factory)(obj.as_ptr())
        };
        release(obj.as_ptr());
        factory.cast::<ARAFactory>()
    }
}
