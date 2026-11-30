//! A document dropped while an instance is bound to it does not pull its controller from under
//! the instance: the document is kept alive on purpose (it leaks) and the instance is still torn
//! down by the book. This is a binary of its own because the leak is for the life of the process:
//! the plug-in library is never unloaded here, and ARA stays initialised.

mod support;

use atomik_plugin_ara::*;
use atomik_plugin_host::AraRoles;
use support::*;

#[test]
fn a_document_dropped_under_a_bound_instance_leaves_it_alone() {
    let rig = Rig::open(ARA);
    let (host, mut doc) = open_document(&rig, "Atomik Test ARA", files());
    go(&mut doc, &base());
    doc.set_access(SourceId(1), true).unwrap();
    let (bound, manager, guard) = instance(&rig, &doc, AraRoles::PLAYBACK);
    // The document is dropped first by mistake: it must not pull the controller from under the
    // instance, nor stop the readers the plug-in has open.
    drop(doc);
    assert_eq!(
        rig.module.init_count(),
        1,
        "the kept document keeps ARA initialised"
    );
    drop(bound);
    drop(manager);
    drop(guard);
    drop(host);
    assert_eq!(rig.module.init_count(), 1, "and it still does");
    assert_eq!(rig.module.violations(), 0);
    assert_eq!(take_asserts(), vec![]);
    // The library stays loaded for the rest of the process: the kept document uses its code.
    std::mem::forget(rig);
}
