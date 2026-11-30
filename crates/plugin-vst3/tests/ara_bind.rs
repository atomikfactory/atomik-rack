//! Binding an instance to an ARA document at creation, against the strict ARA test plugin: the
//! instance is bound before it is activated and reports the roles it was given; binding a plugin
//! without ARA fails with a clear error and the instance is torn down by the book (a component
//! that initialised is terminated and released); a binding that cannot be made leaves nothing
//! behind; and the plug-in records no misuse through a whole life (bind, activate, deactivate,
//! destroy, then the document).

mod support;

use atomik_device_sdk::{PluginRef, RunMode};
use atomik_plugin_host::{
    AraBinding, AraDocumentId, AraRoles, BackendError, HostHandle, InstanceId, InstantiateOptions,
    ManagerEnd, PluginBackend, PluginInstance, forget_ara_controller, mark_main_thread,
    plugin_channel, register_ara_controller,
};
use atomik_plugin_vst3::Vst3Backend;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use support::ara_host::{Document, Module};
use support::*;

const ARA: &str = "atomik-test-vst3-ara";
const PLAIN: &str = "atomik-test-vst3";

/// The library keeps process-wide records: the tests of this file take turns.
static SERIAL: Mutex<()> = Mutex::new(());

static NEXT: AtomicU64 = AtomicU64::new(7_000);

fn turn() -> std::sync::MutexGuard<'static, ()> {
    SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The first plugin of the ARA library.
fn ara_plugin() -> PluginRef {
    vst3_ref(&format!(
        "{:08x}{:08x}{:08x}{:08x}",
        0xA70F_1C10u32, 0x4A5B_4C01u32, 0x8D2E_1F00u32, 1
    ))
}

/// The ARA library scanned by a backend of its own, its strict plug-in's hooks, and one open
/// document (its controller registered for binding).
struct Rig {
    backend: Vst3Backend,
    module: Module,
    lib: TestLib,
    document: Option<Document>,
    id: AraDocumentId,
}

impl Rig {
    fn open() -> Self {
        mark_main_thread();
        let path = Format::Vst3.install(ARA);
        let backend = Vst3Backend::new();
        backend.scan_file(&path).expect("the library scans");
        // The same library as the backend loaded: the operating system gives one instance.
        let module = Module::open_path(&path);
        assert_eq!(module.violations(), 0, "a clean start");
        // The ARA class follows its audio class: the first plugin's is the second class.
        let document = Document::create(module.ara_factory(1));
        let id = register_ara_controller(document.controller.0 as usize);
        Self {
            backend,
            module,
            lib: TestLib::open_path(&path),
            document: Some(document),
            id,
        }
    }

    fn binding(&self, known: AraRoles, assigned: AraRoles) -> InstantiateOptions {
        InstantiateOptions {
            ara: Some(AraBinding {
                document: self.id,
                known,
                assigned,
            }),
        }
    }

    /// The process-wide counts of components created, released, initialised and terminated.
    fn counts(lib: &TestLib) -> [u64; 4] {
        [
            counter::CREATED,
            counter::DESTROYED,
            counter::COMPONENT_INITS,
            counter::COMPONENT_TERMS,
        ]
        .map(|c| lib.counter(c))
    }

    /// Ends the document the way a host does, after every instance is gone.
    fn close(mut self) {
        forget_ara_controller(self.id);
        self.document.take().expect("open").destroy();
        assert_eq!(self.module.init_count(), 0, "ARA was uninitialised");
        assert_eq!(
            self.module.violations(),
            0,
            "the plug-in found nothing wrong with the host: bound before activation, instances \
             gone before their controller"
        );
    }
}

/// Creates an instance with `options`; the channel end that keeps it alive comes back.
fn create(
    backend: &dyn PluginBackend,
    plugin: &PluginRef,
    options: InstantiateOptions,
) -> Result<(Box<dyn PluginInstance>, ManagerEnd), BackendError> {
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let (_device_end, manager) = plugin_channel(InstanceId(n));
    let instance =
        backend.instantiate_with(plugin, HostHandle::new(manager.messenger()), options)?;
    Ok((instance, manager))
}

#[test]
fn an_instance_is_bound_before_activation_and_reports_the_roles_it_was_given() {
    let _t = turn();
    let rig = Rig::open();
    for assigned in [
        AraRoles::PLAYBACK,
        AraRoles::EDITOR_VIEW,
        AraRoles::EDITOR_RENDERER | AraRoles::EDITOR_VIEW,
        AraRoles::ALL,
    ] {
        let options = rig.binding(AraRoles::ALL, assigned);
        let (mut instance, manager) = create(&rig.backend, &ara_plugin(), options)
            .expect("an instance bound to the document");
        assert_eq!(instance.ara_roles(), Some(assigned));
        // It lives a whole life after the binding: activated, then deactivated.
        let processor = instance
            .activate(&activate_config(RunMode::Offline))
            .expect("activates");
        instance.deactivate(processor);
        drop(instance);
        drop(manager);
    }
    rig.close();
}

#[test]
fn an_instance_made_without_a_binding_reports_no_roles() {
    let _t = turn();
    let rig = Rig::open();
    let (instance, _manager) = create(&rig.backend, &ara_plugin(), InstantiateOptions::default())
        .expect("a plain instance");
    assert_eq!(instance.ara_roles(), None);
    drop(instance);
    rig.close();
}

#[test]
fn a_binding_that_cannot_be_made_is_refused_and_leaves_nothing_behind() {
    let _t = turn();
    let rig = Rig::open();
    let before = Rig::counts(&rig.lib);
    // No role, a role the document does not know, and a document that is not open.
    let bad = [
        rig.binding(AraRoles::ALL, AraRoles::NONE),
        rig.binding(AraRoles::PLAYBACK, AraRoles::EDITOR_VIEW),
        InstantiateOptions {
            ara: Some(AraBinding {
                document: AraDocumentId(u64::MAX),
                known: AraRoles::ALL,
                assigned: AraRoles::PLAYBACK,
            }),
        },
    ];
    for options in bad {
        match create(&rig.backend, &ara_plugin(), options) {
            Err(BackendError::Failed(text)) => assert!(text.contains("ARA"), "{text}"),
            Err(other) => panic!("{other}"),
            Ok(_) => panic!("a binding that cannot be made gave an instance"),
        }
    }
    let after = Rig::counts(&rig.lib);
    let d = |i: usize| after[i] - before[i];
    assert_eq!(d(2), 3, "each refusal initialised the plugin once");
    assert_eq!(
        d(0),
        d(1),
        "every component the refusals created was released"
    );
    assert_eq!(d(2), d(3), "and terminated after it initialised");
    rig.close();
}

#[test]
fn binding_a_plugin_without_ara_fails_clearly_and_the_instance_is_torn_down_by_the_book() {
    let _t = turn();
    let rig = Rig::open();
    // A plain plugin from another library, scanned by a backend of its own.
    let plain = kit_of(Format::Vst3, PLAIN);
    let lib = TestLib::open_path(&plain.path);
    let before = Rig::counts(&lib);
    let options = rig.binding(AraRoles::ALL, AraRoles::PLAYBACK);
    match create(&*plain.backend, &plain.plugin(Plug::Gain), options) {
        Err(BackendError::Unsupported(text)) => assert!(text.contains("ARA"), "{text}"),
        Err(other) => panic!("{other}"),
        Ok(_) => panic!("a plugin without ARA was bound"),
    }
    let after = Rig::counts(&lib);
    assert_eq!(after[0] - before[0], 1, "the plugin was created");
    assert_eq!(after[1] - before[1], 1, "and released");
    assert_eq!(after[2] - before[2], 1, "it initialised");
    assert_eq!(after[3] - before[3], 1, "and was terminated");
    // The same plugin without a binding is an ordinary instance.
    let (instance, _manager) = create(
        &*plain.backend,
        &plain.plugin(Plug::Gain),
        InstantiateOptions::default(),
    )
    .expect("a plain instance");
    assert_eq!(instance.ara_roles(), None);
    drop(instance);
    rig.close();
}
