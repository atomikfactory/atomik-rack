//! The ARA wiring of the VST3 test plugin library, through the VST3 COM interfaces as a host
//! sees it: the factory lists an ARA main factory class beside each audio class, that class
//! answers `ARA::IMainFactory` with the plug-in's `ARAFactory`, and the component answers both
//! entry point interfaces and binds to a document controller made by that factory. The plug-in
//! is strict: the number of misuses it recorded is read through the library's test hook and must
//! stay at zero. The host here is a bare minimum (no sources, no model); the real one is built
//! on this wiring.

use ::vst3::Steinberg::Vst::{IComponent, IComponentTrait};
use ::vst3::Steinberg::{
    FUnknown, FUnknownVtbl, IPluginBaseTrait, IPluginFactory, IPluginFactoryTrait, PClassInfo,
    TUID, kResultOk,
};
use ::vst3::{ComPtr, Interface, uid};
use atomik_ara_api::vst3 as ids;
use atomik_ara_api::*;
use atomik_plugin_host::testing::build_cdylib;
use libloading::Library;
use std::ffi::{c_char, c_void};
use std::sync::Mutex;

/// The library keeps process-wide records: the tests of this file take turns.
static SERIAL: Mutex<()> = Mutex::new(());

/// The module of the test library: loaded, entered, with its factory.
struct Module {
    /// Dropped first: the factory's code is in the library.
    factory: ComPtr<IPluginFactory>,
    lib: Library,
}

// The function types of the ARA entry point tables and of the module's exports, named once.
// SAFETY: pointer types only; every call is inside an `unsafe` block that says why it is valid.
type GetFactoryFn = unsafe extern "system" fn(*mut c_void) -> *const c_void;
// SAFETY: as above.
type BindAllFn = unsafe extern "system" fn(*mut c_void, *mut c_void) -> *const c_void;
// SAFETY: as above.
type BindFn = unsafe extern "system" fn(*mut c_void, *mut c_void, i32, i32) -> *const c_void;
// SAFETY: as above.
type InitFn = unsafe extern "system" fn() -> bool;
// SAFETY: as above.
type InitWithArgFn = unsafe extern "system" fn(*mut c_void) -> bool;
// SAFETY: as above.
type GetPluginFactoryFn = unsafe extern "system" fn() -> *mut IPluginFactory;
// SAFETY: as above.
type HookFn = unsafe extern "C" fn() -> u64;

#[repr(C)]
struct EntryVtbl {
    base: FUnknownVtbl,
    get_factory: GetFactoryFn,
    bind_all: BindAllFn,
}

#[repr(C)]
struct Entry2Vtbl {
    base: FUnknownVtbl,
    bind: BindFn,
}

#[repr(C)]
struct MainVtbl {
    base: FUnknownVtbl,
    get_factory: GetFactoryFn,
}

impl Module {
    fn open(package: &str) -> Self {
        let path = build_cdylib(package).expect("the library is built");
        // SAFETY: loading the test library runs its entry code; it is a test plugin of this
        // repository.
        let lib = unsafe { Library::new(&path) }.expect("loads");
        // SAFETY: the symbols are the documented module entry points of the platform.
        let factory = unsafe {
            if cfg!(windows) {
                let init: libloading::Symbol<InitFn> = lib.get(b"InitDll\0").expect("InitDll");
                assert!(init());
            } else if cfg!(target_os = "macos") {
                let init: libloading::Symbol<InitWithArgFn> =
                    lib.get(b"bundleEntry\0").expect("bundleEntry");
                assert!(init(std::ptr::null_mut()));
            } else {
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
    fn classes(&self) -> Vec<(TUID, String, String)> {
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

    fn create(&self, cid: &TUID, iid: &TUID) -> *mut c_void {
        let mut obj = std::ptr::null_mut();
        // SAFETY: the ids are 16 bytes; the out pointer lives for the call.
        let r = unsafe {
            self.factory
                .createInstance(cid.as_ptr(), iid.as_ptr(), &mut obj)
        };
        assert_eq!(r, kResultOk, "createInstance");
        obj
    }

    fn violations(&self) -> u64 {
        // SAFETY: the symbol is the library's test hook with this signature.
        unsafe {
            let f: libloading::Symbol<HookFn> =
                self.lib.get(b"atomik_ara_violation_count\0").expect("hook");
            f()
        }
    }

    fn init_count(&self) -> u64 {
        // SAFETY: as above.
        unsafe {
            let f: libloading::Symbol<HookFn> =
                self.lib.get(b"atomik_ara_init_count\0").expect("hook");
            f()
        }
    }
}

fn text(chars: &[c_char]) -> String {
    chars
        .iter()
        .take_while(|c| **c != 0)
        .map(|c| *c as u8 as char)
        .collect()
}

/// Asks an object for an interface; null when it does not answer.
fn query(obj: *mut c_void, iid: &TUID) -> *mut c_void {
    let unknown = obj.cast::<FUnknown>();
    let mut out = std::ptr::null_mut();
    // SAFETY: a live COM object; the id is 16 bytes.
    let r = unsafe { ((*(*unknown).vtbl).queryInterface)(unknown, iid, &mut out) };
    if r == kResultOk {
        out
    } else {
        std::ptr::null_mut()
    }
}

fn release(obj: *mut c_void) {
    let unknown = obj.cast::<FUnknown>();
    // SAFETY: a live COM object whose reference this test owns.
    unsafe { ((*(*unknown).vtbl).release)(unknown) };
}

fn tuid(words: [u32; 4]) -> TUID {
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

static AUDIO: ARAAudioAccessControllerInterface = ARAAudioAccessControllerInterface {
    structSize: size_of::<ARAAudioAccessControllerInterface>(),
    createAudioReaderForSource: Some(no_reader),
    readAudioSamples: Some(no_read),
    destroyAudioReader: Some(no_close),
};

static ARCHIVING: ARAArchivingControllerInterface = ARAArchivingControllerInterface {
    structSize: kARAArchivingControllerInterfaceMinSize,
    getArchiveSize: Some(archive_size),
    readBytesFromArchive: Some(archive_read),
    writeBytesToArchive: Some(archive_write),
    notifyDocumentArchivingProgress: Some(progress),
    notifyDocumentUnarchivingProgress: Some(progress),
    getDocumentArchiveID: None,
};

/// The address of the assert function pointer the plug-in is given.
struct Slot(std::cell::UnsafeCell<Option<ARAAssertFunction>>);
// SAFETY: the slot is written once at its creation and only read after.
unsafe impl Sync for Slot {}

// SAFETY: the host's assert function: it records nothing, the test reads the violation count.
unsafe extern "C" fn on_assert(_c: ARAAssertCategory, _a: *const c_void, _d: *const c_char) {}

static SLOT: Slot = Slot(std::cell::UnsafeCell::new(Some(on_assert)));

/// A document controller of the plug-in made through the `ARAFactory` the library gave.
struct Document {
    factory: *const ARAFactory,
    controller: ARADocumentControllerRef,
    table: *const ARADocumentControllerInterface,
}

impl Document {
    fn create(factory: *const ARAFactory) -> Self {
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

    fn destroy(self) {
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
fn roles(block: *const ARAPlugInExtensionInstance) -> (bool, bool, bool) {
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

// ----- the tests ------------------------------------------------------------------------------------------

const PACKAGE: &str = "atomik-test-vst3-ara";

#[test]
fn the_factory_lists_an_ara_class_beside_each_audio_class() {
    let _s = SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let m = Module::open(PACKAGE);
    let classes = m.classes();
    let categories: Vec<&str> = classes.iter().map(|c| c.1.as_str()).collect();
    assert_eq!(
        categories,
        [
            "Audio Module Class",
            ids::MAIN_FACTORY_CLASS,
            "Audio Module Class",
            ids::MAIN_FACTORY_CLASS
        ]
    );
    // The ARA class has the name of its audio class: that is how a host pairs them.
    assert_eq!(classes[0].2, classes[1].2);
    assert_eq!(classes[2].2, classes[3].2);
    assert_eq!(classes[0].2, "Atomik Test ARA");
    assert_eq!(classes[2].2, "Atomik Test ARA Legacy");
}

#[test]
fn the_ara_class_and_the_component_give_the_same_factory_and_the_component_binds() {
    let _s = SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let m = Module::open(PACKAGE);
    let classes = m.classes();
    let main = tuid(ids::IMAIN_FACTORY_IID);
    let main_obj = m.create(&classes[1].0, &main);
    // SAFETY: the object answered `IMainFactory`: its table is `MainVtbl`.
    let factory = unsafe { ((*(*main_obj.cast::<*const MainVtbl>())).get_factory)(main_obj) }
        .cast::<ARAFactory>();
    assert!(!factory.is_null());
    // SAFETY: the factory is the plug-in's static data.
    let (name, generations) = unsafe {
        (
            atomik_test_ara_name(read_member!(factory, ARAFactory, plugInName)),
            (
                read_member!(factory, ARAFactory, lowestSupportedApiGeneration),
                read_member!(factory, ARAFactory, highestSupportedApiGeneration),
            ),
        )
    };
    assert_eq!(name, classes[0].2, "plugInName equals the audio class name");
    assert_eq!(
        generations,
        (kARAAPIGeneration_2_0_Final, kARAAPIGeneration_2_3_Final)
    );

    let doc = Document::create(factory);
    let component_iid = IComponent::IID;
    let component_tuid: TUID = tuid_of(component_iid);
    let comp = m.create(&classes[0].0, &component_tuid);
    let entry = query(comp, &tuid(ids::IPLUGIN_ENTRY_POINT_IID));
    let entry2 = query(comp, &tuid(ids::IPLUGIN_ENTRY_POINT2_IID));
    assert!(
        !entry.is_null() && !entry2.is_null(),
        "the component answers both entry points"
    );
    // Both entry points return the same factory.
    // SAFETY: `entry` answered `IPlugInEntryPoint`: its table is `EntryVtbl`.
    let again = unsafe { ((*(*entry.cast::<*const EntryVtbl>())).get_factory)(entry) };
    assert_eq!(again.cast::<ARAFactory>(), factory);

    // Bound before it is activated, with the roles asked for.
    // SAFETY: `entry2` answered `IPlugInEntryPoint2`: its table is `Entry2Vtbl`.
    let block = unsafe {
        ((*(*entry2.cast::<*const Entry2Vtbl>())).bind)(
            entry2,
            doc.controller.0,
            7,
            kARAPlaybackRendererRole,
        )
    };
    assert_eq!(roles(block.cast()), (true, false, false));

    // A second component, bound through the deprecated entry point: every role.
    let comp2 = m.create(&classes[0].0, &component_tuid);
    let entry_b = query(comp2, &tuid(ids::IPLUGIN_ENTRY_POINT_IID));
    // SAFETY: as above.
    let block_b =
        unsafe { ((*(*entry_b.cast::<*const EntryVtbl>())).bind_all)(entry_b, doc.controller.0) };
    assert_eq!(roles(block_b.cast()), (true, true, true));

    // The component is still a plain effect: it initialises and activates after the binding.
    // SAFETY: calls of the component's own methods.
    unsafe {
        let c = ComPtr::<IComponent>::from_raw(comp.cast()).unwrap();
        assert_eq!(c.initialize(std::ptr::null_mut()), kResultOk);
        assert_eq!(c.setActive(1), kResultOk);
        assert_eq!(c.setActive(0), kResultOk);
        assert_eq!(c.terminate(), kResultOk);
    }
    assert_eq!(
        m.violations(),
        0,
        "the plug-in found nothing wrong with the host's calls"
    );

    // A component activated before it is bound is a misuse the plug-in reports.
    let comp3 = m.create(&classes[0].0, &component_tuid);
    // SAFETY: calls of the component's own methods and of its entry point.
    unsafe {
        let c = ComPtr::<IComponent>::from_raw(comp3.cast()).unwrap();
        assert_eq!(c.setActive(1), kResultOk);
        let entry2_c = query(comp3, &tuid(ids::IPLUGIN_ENTRY_POINT2_IID));
        let late = ((*(*entry2_c.cast::<*const Entry2Vtbl>())).bind)(
            entry2_c,
            doc.controller.0,
            7,
            kARAEditorViewRole,
        );
        assert!(!late.is_null());
        release(entry2_c);
        drop(c);
    }
    assert_eq!(m.violations(), 1, "bound after activation");
    // SAFETY: the plug-in's hook with this signature.
    unsafe {
        let clear: libloading::Symbol<HookFn> =
            m.lib.get(b"atomik_ara_clear_violations\0").unwrap();
        assert_eq!(clear(), 1);
    }

    for o in [entry, entry2, entry_b, comp2, main_obj] {
        release(o);
    }
    doc.destroy();
    assert_eq!(m.init_count(), 0);
    assert_eq!(
        m.violations(),
        0,
        "teardown was clean: instances first, then the controller"
    );
}

fn atomik_test_ara_name(p: *const c_char) -> String {
    // SAFETY: a null-terminated string of the plug-in's static data.
    unsafe { std::ffi::CStr::from_ptr(p) }
        .to_string_lossy()
        .into_owned()
}

fn tuid_of(bytes: [u8; 16]) -> TUID {
    let mut t = [0 as ::vst3::Steinberg::int8; 16];
    for (d, s) in t.iter_mut().zip(bytes) {
        *d = s as ::vst3::Steinberg::int8;
    }
    t
}
