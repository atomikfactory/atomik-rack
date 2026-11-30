//! The strict checks bite: each misuse of the interface is recorded with its category and reaches
//! the host's assert function. Together with `lifecycle.rs`, which asserts that correct use
//! raises nothing, this is the specification of what a host must not do.

mod support;

use atomik_ara_api::*;
use atomik_test_ara_core::{Flavor, take_violations};
use std::ffi::{CString, c_void};
use support::{ASSERTS, Session, bind, serial, signal};

const ALL: i32 = kARAPlaybackRendererRole | kARAEditorRendererRole | kARAEditorViewRole;

/// Takes the violations a step raised: exactly `categories` in order, the same ones reaching the
/// host's assert function. Returns their texts.
fn expect(step: &str, categories: &[i32]) -> Vec<String> {
    let v = take_violations();
    let asserts: Vec<(i32, String)> = std::mem::take(&mut *ASSERTS.lock().unwrap());
    let got: Vec<i32> = v.iter().map(|x| x.category).collect();
    assert_eq!(got, categories, "{step}: {v:?}");
    let reported: Vec<i32> = asserts.iter().map(|a| a.0).collect();
    assert_eq!(
        reported, categories,
        "{step}: the host's assert function was told differently"
    );
    v.into_iter().map(|x| x.text).collect()
}

/// A session with a context, a sequence, a source, a modification and a region, access off.
fn small() -> (
    Session,
    ARAMusicalContextRef,
    ARARegionSequenceRef,
    ARAAudioSourceRef,
    ARAAudioModificationRef,
    ARAPlaybackRegionRef,
) {
    let s = Session::open(Flavor::Normal, "strict");
    let (c, q, src, m, r) = s.edit(|s| {
        let c = s.context(1, "song");
        let q = s.sequence(2, "track", c);
        let src = s.source(3, "src", signal(1_000, 1, 1), 48_000.0, false);
        let m = s.modification(4, "mod", src);
        let r = s.region(5, m, q, 0.0, 0.01, 0.0);
        (c, q, src, m, r)
    });
    assert!(take_violations().is_empty());
    (s, c, q, src, m, r)
}

/// Like [`expect`] for a step that comes while no host assert function is registered (before
/// `initializeARA` or after the last `uninitializeARA`): the plug-in records it, nobody is called.
fn expect_unreported(step: &str, categories: &[i32]) -> Vec<String> {
    let v = take_violations();
    let got: Vec<i32> = v.iter().map(|x| x.category).collect();
    assert_eq!(got, categories, "{step}: {v:?}");
    assert!(
        ASSERTS.lock().unwrap().is_empty(),
        "{step}: nobody was registered to hear it"
    );
    v.into_iter().map(|x| x.text).collect()
}

const INVALID_ARGUMENT: i32 = kARAAssertInvalidArgument;
const INVALID_STATE: i32 = kARAAssertInvalidState;
const INVALID_THREAD: i32 = kARAAssertInvalidThread;

#[test]
fn graph_changes_need_an_edit_cycle() {
    let _g = serial();
    let (s, c, ..) = small();
    let none = s.context(9, "outside");
    assert!(none.is_null());
    expect("create outside", &[INVALID_STATE]);
    support::ctl!(s, destroyMusicalContext(c));
    expect("destroy outside", &[INVALID_STATE]);
    // Nested and unmatched cycles.
    s.begin();
    s.begin();
    expect("nested begin", &[INVALID_STATE]);
    s.end();
    s.end();
    expect("end without begin", &[INVALID_STATE]);
}

#[test]
fn storing_needs_no_cycle_restoring_needs_one_and_updates_come_after() {
    let _g = serial();
    let (s, ..) = small();
    s.begin();
    assert!(s.store().is_none());
    expect("store inside a cycle", &[INVALID_STATE]);
    s.end();
    assert!(!s.restore(vec![0; 32], None));
    expect("restore outside a cycle", &[INVALID_STATE]);
    s.begin();
    s.notify();
    expect("notifyModelUpdates inside a cycle", &[INVALID_STATE]);
    s.end();
}

#[test]
fn sample_access_is_not_an_edit_and_its_format_changes_only_while_off() {
    let _g = serial();
    let (s, _, _, src, ..) = small();
    s.begin();
    s.enable_access(src, true);
    expect("access inside a cycle", &[INVALID_STATE]);
    s.end();
    // Changing the sample count with access on.
    let (n, i) = (CString::new("src").unwrap(), CString::new("src").unwrap());
    let longer = ARAAudioSourceProperties {
        structSize: size_of::<ARAAudioSourceProperties>(),
        name: n.as_ptr(),
        persistentID: i.as_ptr(),
        sampleCount: 2_000,
        sampleRate: 48_000.0,
        channelCount: 1,
        merits64BitSamples: kARAFalse,
        channelArrangementDataType: kARAChannelArrangementUndefined,
        channelArrangement: std::ptr::null(),
    };
    s.edit(|s| support::ctl!(s, updateAudioSourceProperties(src, &longer)));
    expect("format change with access on", &[INVALID_STATE]);
    s.enable_access(src, false);
    s.edit(|s| support::ctl!(s, updateAudioSourceProperties(src, &longer)));
    expect("format change with access off", &[]);
}

#[test]
fn ids_are_unique_and_structs_are_as_long_as_their_first_version() {
    let _g = serial();
    let (s, _, _, src, ..) = small();
    s.begin();
    let dup = s.source_props(30, "src", 10, 48_000.0, 1, false);
    assert!(dup.is_null());
    let dup = s.modification(31, "mod", src);
    assert!(dup.is_null());
    expect("duplicate ids", &[INVALID_ARGUMENT, INVALID_ARGUMENT]);
    let short = ARADocumentProperties {
        structSize: 8,
        name: std::ptr::null(),
    };
    support::ctl!(s, updateDocumentProperties(&short));
    expect("short document properties", &[INVALID_ARGUMENT]);
    let n = CString::new("x").unwrap();
    let bad = ARAAudioSourceProperties {
        structSize: 8,
        name: n.as_ptr(),
        persistentID: n.as_ptr(),
        sampleCount: 1,
        sampleRate: 48_000.0,
        channelCount: 1,
        merits64BitSamples: kARAFalse,
        channelArrangementDataType: 0,
        channelArrangement: std::ptr::null(),
    };
    let r = support::ctl!(
        s,
        createAudioSource(ARAAudioSourceHostRef(0x77 as *mut c_void), &bad)
    );
    assert!(r.is_null());
    expect("short source properties", &[INVALID_ARGUMENT]);
    // A source of no channels, a negative length.
    let none = s.source_props(32, "empty", 10, 48_000.0, 0, false);
    assert!(none.is_null());
    expect("no channels", &[INVALID_ARGUMENT]);
    // A reference that is not an object of the document.
    support::ctl!(
        s,
        destroyAudioSource(ARAAudioSourceRef(0x10 as *mut c_void))
    );
    expect("unknown reference", &[INVALID_ARGUMENT]);
    s.end();
}

#[test]
fn objects_are_destroyed_children_first() {
    let _g = serial();
    let (s, c, q, src, m, r) = small();
    s.begin();
    support::ctl!(s, destroyMusicalContext(c));
    expect("context with a sequence", &[INVALID_STATE]);
    support::ctl!(s, destroyRegionSequence(q));
    expect("sequence with a region", &[INVALID_STATE]);
    support::ctl!(s, destroyAudioModification(m));
    expect("modification with a region", &[INVALID_STATE]);
    support::ctl!(s, destroyAudioSource(src));
    expect("source with a modification", &[INVALID_STATE]);
    support::ctl!(s, deactivateAudioSourceForUndoHistory(src, kARATrue));
    expect(
        "source deactivated after its modification",
        &[INVALID_STATE],
    );
    support::ctl!(s, deactivateAudioModificationForUndoHistory(m, kARATrue));
    expect(
        "modification deactivated with a region alive",
        &[INVALID_STATE],
    );
    let _ = r;
    s.end();
}

#[test]
fn a_region_with_a_transformation_it_was_not_offered_is_refused() {
    let _g = serial();
    let (s, _, q, _, m, _) = small();
    let n = CString::new("r").unwrap();
    let mut p = support::region_props(n.as_ptr(), q, 0.0, 0.01, 0.0);
    p.transformationFlags = kARAPlaybackTransformationTimestretch;
    s.begin();
    let r = support::ctl!(
        s,
        createPlaybackRegion(m, ARAPlaybackRegionHostRef(0x9 as *mut c_void), &p)
    );
    assert!(r.is_null());
    expect("flags the factory does not list", &[INVALID_ARGUMENT]);
    // Time-stretch off: the two durations must agree.
    let mut p = support::region_props(n.as_ptr(), q, 0.0, 0.01, 0.0);
    p.durationInPlaybackTime = 0.02;
    let r = support::ctl!(
        s,
        createPlaybackRegion(m, ARAPlaybackRegionHostRef(0x9 as *mut c_void), &p)
    );
    assert!(r.is_null());
    expect("different durations", &[INVALID_ARGUMENT]);
    s.end();
}

#[test]
fn a_call_from_another_thread_is_refused() {
    let _g = serial();
    let (s, ..) = small();
    let (r, iface) = (s.r.0 as usize, s.iface as usize);
    std::thread::spawn(move || {
        let iface = iface as *const ARADocumentControllerInterface;
        // SAFETY: the plug-in's static table; the controller reference is the one it gave.
        unsafe {
            let begin = read_member!(iface, ARADocumentControllerInterface, beginEditing).unwrap();
            let end = read_member!(iface, ARADocumentControllerInterface, endEditing).unwrap();
            begin(ARADocumentControllerRef(r as *mut c_void));
            end(ARADocumentControllerRef(r as *mut c_void));
        }
    })
    .join()
    .unwrap();
    expect(
        "calls from a second thread",
        &[INVALID_THREAD, INVALID_THREAD],
    );
}

#[test]
fn an_instance_is_bound_once_before_it_is_activated_with_roles_it_may_have() {
    let _g = serial();
    let (s, ..) = small();
    let mut a = atomik_test_ara_core::AraInstance::new();
    assert!(!a.bind(s.r, ALL, kARAPlaybackRendererRole).is_null());
    assert!(a.bind(s.r, ALL, kARAPlaybackRendererRole).is_null());
    expect("bound twice", &[INVALID_STATE]);
    // Bound after it was activated, and after it was given a state.
    let mut b = atomik_test_ara_core::AraInstance::new();
    b.set_active(true);
    assert!(!b.bind(s.r, ALL, kARAEditorViewRole).is_null());
    expect("bound after activation", &[INVALID_STATE]);
    let mut c = atomik_test_ara_core::AraInstance::new();
    c.state_loaded();
    assert!(!c.bind(s.r, ALL, kARAEditorViewRole).is_null());
    expect("bound after setState", &[INVALID_STATE]);
    // Roles outside what is known, and no role at all.
    let mut d = atomik_test_ara_core::AraInstance::new();
    assert!(
        d.bind(s.r, kARAEditorViewRole, kARAPlaybackRendererRole)
            .is_null()
    );
    assert!(d.bind(s.r, ALL, 0).is_null());
    expect(
        "roles that do not fit",
        &[INVALID_ARGUMENT, INVALID_ARGUMENT],
    );
    // A reference that is not a document controller.
    assert!(
        d.bind(
            ARADocumentControllerRef(0x40 as *mut c_void),
            ALL,
            kARAEditorViewRole
        )
        .is_null()
    );
    expect("not a controller", &[INVALID_ARGUMENT]);
    // Destroyed on another thread than the document's.
    std::thread::spawn(move || drop(a)).join().unwrap();
    expect("a bound instance dies on another thread", &[INVALID_THREAD]);
}

#[test]
fn regions_of_a_renderer_follow_the_rules_of_its_role() {
    let _g = serial();
    let (s, _, q, _, _, r) = small();
    let mut p = bind(&s, ALL, kARAPlaybackRendererRole);
    p.instance.set_active(true);
    p.add_region(r);
    expect("playback region added while active", &[INVALID_STATE]);
    p.instance.set_active(false);
    p.remove_region(r);
    expect("removing a region that is held", &[]);
    p.remove_region(r);
    expect("removing a region that is not held", &[INVALID_STATE]);
    p.add_region(r);
    p.add_region(r);
    expect("the same region twice", &[INVALID_STATE]);
    // An editor renderer is given regions or sequences, never both.
    let e = bind(&s, ALL, kARAEditorRendererRole);
    e.editor_add_region(r);
    e.editor_add_sequence(q);
    expect("regions then sequences", &[INVALID_STATE]);
    // A selection of an object that is not there.
    let v = bind(&s, ALL, kARAEditorViewRole);
    v.select(&[ARAPlaybackRegionRef(0x20 as *mut c_void)], &[]);
    expect("selecting a stranger", &[INVALID_ARGUMENT]);
    // A role that was not assigned: the table is null, and a call through a stolen reference is refused.
    assert!(p.editor.is_none() && p.view.is_none() && e.playback.is_none());
}

#[test]
fn initialisation_is_counted_and_its_configuration_checked() {
    let _g = serial();
    let flavor = Flavor::Normal;
    let f = atomik_test_ara_core::factory(flavor);
    // SAFETY: the factory is static data of the plug-in.
    let (init, uninit) = unsafe {
        (
            read_member!(f, ARAFactory, initializeARAWithConfiguration).unwrap(),
            read_member!(f, ARAFactory, uninitializeARA).unwrap(),
        )
    };
    // SAFETY: the plug-in's entry points.
    unsafe { uninit() };
    expect_unreported("uninitialise without initialise", &[INVALID_STATE]);
    // A configuration without an assert function address.
    let mut c = support::config(kARAAPIGeneration_2_3_Final);
    c.assertFunctionAddress = std::ptr::null_mut();
    // SAFETY: the configuration lives for the call.
    unsafe { init(&c) };
    let texts = expect_unreported("no assert address", &[INVALID_ARGUMENT]);
    assert!(texts[0].contains("assert function"));
    // A configuration shorter than the first version, and a generation out of range.
    let mut c = support::config(kARAAPIGeneration_2_3_Final);
    c.structSize = 8;
    // SAFETY: as above.
    unsafe { init(&c) };
    expect_unreported("short configuration", &[INVALID_ARGUMENT]);
    let c = support::config(kARAAPIGeneration_2_0_Draft);
    // SAFETY: as above.
    unsafe { init(&c) };
    expect_unreported("generation 2.0 draft", &[INVALID_ARGUMENT]);
    assert_eq!(atomik_test_ara_core::init_count(), 0);
    // Two users: the second must agree with the first.
    support::initialise(flavor, kARAAPIGeneration_2_3_Final);
    support::initialise(flavor, kARAAPIGeneration_2_0_Final);
    expect("a second user with another generation", &[INVALID_ARGUMENT]);
    assert_eq!(atomik_test_ara_core::init_count(), 2);
    support::uninitialise(flavor);
    support::uninitialise(flavor);
    assert_eq!(atomik_test_ara_core::init_count(), 0);
    // Creating a document controller before ARA is initialised.
    let host = support::FakeHost::new();
    let hi = host.instance();
    let props = ARADocumentProperties {
        structSize: size_of::<ARADocumentProperties>(),
        name: c"x".as_ptr(),
    };
    // SAFETY: the plug-in's entry point with a host instance and properties that live for the call.
    let block = unsafe {
        read_member!(f, ARAFactory, createDocumentControllerWithDocument).unwrap()(&hi, &props)
    };
    assert!(block.is_null());
    expect_unreported("create before initialise", &[INVALID_STATE]);
}

#[test]
fn the_deprecated_whole_document_archive_functions_are_refused() {
    let _g = serial();
    let (s, ..) = small();
    let reader = ARAArchiveReaderHostRef(std::ptr::null_mut());
    let writer = ARAArchiveWriterHostRef(std::ptr::null_mut());
    assert_eq!(
        support::ctl!(s, beginRestoringDocumentFromArchive(reader)),
        kARAFalse
    );
    assert_eq!(
        support::ctl!(s, endRestoringDocumentFromArchive(reader)),
        kARAFalse
    );
    assert_eq!(support::ctl!(s, storeDocumentToArchive(writer)), kARAFalse);
    expect(
        "deprecated functions",
        &[INVALID_STATE, INVALID_STATE, INVALID_STATE],
    );
}

#[test]
fn a_content_reader_with_no_events_refuses_an_event_and_unknown_readers() {
    let _g = serial();
    let (s, _, _, src, ..) = small();
    s.enable_access(src, true);
    // The analysis finds the source done once notified; wait for it through the notify loop.
    for _ in 0..2_000 {
        s.notify();
        if support::ctl!(s, isAudioSourceContentAvailable(src, kARAContentTypeNotes)) == kARATrue {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(
        support::ctl!(s, isAudioSourceContentAvailable(src, kARAContentTypeNotes)),
        kARATrue
    );
    assert_eq!(
        support::ctl!(s, getAudioSourceContentGrade(src, kARAContentTypeNotes)),
        kARAContentGradeDetected
    );
    // Content of a type the plug-in does not analyse is not there.
    assert_eq!(
        support::ctl!(
            s,
            isAudioSourceContentAvailable(src, kARAContentTypeSheetChords)
        ),
        kARAFalse
    );
    let reader = support::ctl!(
        s,
        createAudioSourceContentReader(src, kARAContentTypeNotes, std::ptr::null())
    );
    assert!(!reader.is_null());
    assert_eq!(support::ctl!(s, getContentReaderEventCount(reader)), 0);
    assert!(support::ctl!(s, getContentReaderDataForEvent(reader, 0)).is_null());
    expect("an event of an empty reader", &[INVALID_ARGUMENT]);
    support::ctl!(s, destroyContentReader(reader));
    support::ctl!(s, destroyContentReader(reader));
    expect("a reader destroyed twice", &[INVALID_ARGUMENT]);
    s.enable_access(src, false);
}
