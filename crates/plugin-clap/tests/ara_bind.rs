//! Binding an instance to an ARA document at creation, against the strict ARA test plugin: the
//! instance is bound before it is activated and reports the roles it was given; binding a plugin
//! without ARA fails with a clear error and the instance is torn down by the book (a plugin that
//! initialised is destroyed); a binding that cannot be made leaves nothing behind; the factory the
//! backend opens carries the description the scan read; and the plug-in records no misuse
//! through a whole life (bind, activate, deactivate, destroy, then the document).

#[path = "support/ara_host.rs"]
mod ara_host;
mod support;

use ara_host::{Document, Hooks};
use atomik_ara_api::ARAFactory;
use atomik_device_sdk::RunMode;
use atomik_plugin_clap::ClapBackend;
use atomik_plugin_host::{
    AraBinding, AraDocumentId, AraFactoryHandle, AraRoles, BackendError, HostHandle, InstanceId,
    InstantiateOptions, ManagerEnd, PluginBackend, PluginInstance, forget_ara_controller,
    mark_main_thread, plugin_channel, register_ara_controller,
};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use support::*;

const ARA: &str = "atomik-test-clap-ara";
const ARA_ID: &str = "atomik.test.ara";
const PLAIN: &str = "atomik-test-clap";

/// The library keeps process-wide records: the tests of this file take turns.
static SERIAL: Mutex<()> = Mutex::new(());

static NEXT: AtomicU64 = AtomicU64::new(7_000);

fn turn() -> std::sync::MutexGuard<'static, ()> {
    SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The ARA library scanned by a backend of its own, its strict plug-in's hooks, and one open
/// document (its controller registered for binding).
struct Rig {
    backend: ClapBackend,
    hooks: Hooks,
    lib: TestLib,
    document: Option<Document>,
    factory: Option<AraFactoryHandle>,
    id: AraDocumentId,
}

impl Rig {
    fn open() -> Self {
        let (backend, path) = backend_for(ARA);
        // The same library as the backend loaded: the operating system gives one instance.
        let hooks = Hooks::open(&path);
        assert_eq!(hooks.violations(), 0, "a clean start");
        let factory = backend
            .open_ara_factory(&clap_ref(ARA_ID))
            .expect("the plugin's ARA factory");
        let document = Document::create(factory.factory() as *const ARAFactory);
        let id = register_ara_controller(document.controller.0 as usize);
        Self {
            backend,
            hooks,
            lib: TestLib::open(ARA),
            document: Some(document),
            factory: Some(factory),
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

    /// The process-wide counts of plugins created, destroyed, activated and deactivated.
    fn counts(lib: &TestLib) -> [u64; 4] {
        [
            counter::CREATED,
            counter::DESTROYED,
            counter::ACTIVATED,
            counter::DEACTIVATED,
        ]
        .map(|c| lib.counter(c))
    }

    /// Ends the document the way a host does, after every instance is gone.
    fn close(mut self) {
        forget_ara_controller(self.id);
        self.document.take().expect("open").destroy();
        drop(self.factory.take());
        assert_eq!(self.hooks.init_count(), 0, "ARA was uninitialised");
        assert_eq!(
            self.hooks.violations(),
            0,
            "the plug-in found nothing wrong with the host: bound before activation, instances \
             gone before their controller"
        );
    }
}

/// Creates an instance of `id` with `options`; the channel end that keeps it alive comes back.
fn create(
    backend: &dyn PluginBackend,
    id: &str,
    options: InstantiateOptions,
) -> Result<(Box<dyn PluginInstance>, ManagerEnd), BackendError> {
    mark_main_thread();
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let (_device_end, manager) = plugin_channel(InstanceId(n));
    let instance =
        backend.instantiate_with(&clap_ref(id), HostHandle::new(manager.messenger()), options)?;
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
        let (mut instance, manager) =
            create(&rig.backend, ARA_ID, options).expect("an instance bound to the document");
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
    let (instance, _manager) =
        create(&rig.backend, ARA_ID, InstantiateOptions::default()).expect("a plain instance");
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
        match create(&rig.backend, ARA_ID, options) {
            Err(BackendError::Failed(text)) => assert!(text.contains("ARA"), "{text}"),
            Err(other) => panic!("{other}"),
            Ok(_) => panic!("a binding that cannot be made gave an instance"),
        }
    }
    let after = Rig::counts(&rig.lib);
    let d = |i: usize| after[i] - before[i];
    assert_eq!(d(0), 3, "each refusal created the plugin once");
    assert_eq!(d(0), d(1), "and destroyed it again");
    assert_eq!(d(2), 0, "and nothing was activated");
    rig.close();
}

#[test]
fn binding_a_plugin_without_ara_fails_clearly_and_the_instance_is_torn_down_by_the_book() {
    let _t = turn();
    let rig = Rig::open();
    // A plain plugin from another library, scanned by a backend of its own.
    let (plain, _path) = backend_for(PLAIN);
    let lib = TestLib::open(PLAIN);
    let before = Rig::counts(&lib);
    let options = rig.binding(AraRoles::ALL, AraRoles::PLAYBACK);
    match create(&plain, "atomik.test.gain", options) {
        Err(BackendError::Unsupported(text)) => assert!(text.contains("ARA"), "{text}"),
        Err(other) => panic!("{other}"),
        Ok(_) => panic!("a plugin without ARA was bound"),
    }
    let after = Rig::counts(&lib);
    assert_eq!(after[0] - before[0], 1, "the plugin was created");
    assert_eq!(after[1] - before[1], 1, "and destroyed");
    assert_eq!(after[2] - before[2], 0, "never activated");
    // The same plugin without a binding is an ordinary instance.
    let (instance, _manager) = create(&plain, "atomik.test.gain", InstantiateOptions::default())
        .expect("a plain instance");
    assert_eq!(instance.ara_roles(), None);
    drop(instance);
    rig.close();
}
