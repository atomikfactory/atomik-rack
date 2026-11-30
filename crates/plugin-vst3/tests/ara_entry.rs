//! The ARA wiring of the VST3 test plugin library, through the VST3 COM interfaces as a host
//! sees it: the factory lists an ARA main factory class beside each audio class, that class
//! answers `ARA::IMainFactory` with the plug-in's `ARAFactory`, and the component answers both
//! entry point interfaces and binds to a document controller made by that factory. The plug-in
//! is strict: the number of misuses it recorded is read through the library's test hook and must
//! stay at zero. The host here is a bare minimum (no sources, no model); the real one is built
//! on this wiring.

mod support;

use ::vst3::Steinberg::Vst::{IComponent, IComponentTrait};
use ::vst3::Steinberg::{IPluginBaseTrait, TUID, kResultOk};
use ::vst3::{ComPtr, Interface};
use atomik_ara_api::vst3 as ids;
use atomik_ara_api::*;
use std::sync::Mutex;
use support::ara_host::*;

/// The library keeps process-wide records: the tests of this file take turns.
static SERIAL: Mutex<()> = Mutex::new(());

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
