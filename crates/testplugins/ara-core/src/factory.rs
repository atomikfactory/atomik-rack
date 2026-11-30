//! The factories of the test plug-in library: the static `ARAFactory` of each flavor, the
//! counted `initializeARA` / `uninitializeARA`, and the creation of a document controller.

use crate::archive::{ARCHIVE_ID_V1, ARCHIVE_ID_V2};
use crate::check::{assert_address, report, set_assert_address};
use crate::controller;
use crate::doc::{Flavor, lock};
use atomik_ara_api::*;
use std::ffi::{CStr, c_char};
use std::sync::Mutex;

/// What `initializeARA` calls have set up.
struct Init {
    /// Calls not yet matched by `uninitializeARA`.
    count: usize,
    /// The generation the first call asked for.
    generation: i32,
}

static INIT: Mutex<Init> = Mutex::new(Init {
    count: 0,
    generation: 0,
});

/// `initializeARA` calls not yet matched by `uninitializeARA`.
pub fn init_count() -> usize {
    lock(&INIT).count
}

/// The `ARAFactory` of a flavor, as the host reads it from the VST3 factory.
pub struct SyncFactory(ARAFactory);
// SAFETY: the factory is immutable static data: function pointers, integers and pointers to
// string literals and static arrays.
unsafe impl Sync for SyncFactory {}

/// A static array of persistent id pointers.
struct SyncIds([ARAPersistentID; 1]);
// SAFETY: the pointers are to string literals.
unsafe impl Sync for SyncIds {}

static COMPAT_V1: SyncIds = SyncIds([c"atomik.test.ara.archive.1".as_ptr()]);
static ANALYZEABLE_TYPES: [ARAContentType; 1] = [kARAContentTypeNotes];

const NAMES: [&CStr; 7] = [
    c"Atomik Test ARA",
    c"Atomik Test ARA Legacy",
    c"Atomik Test ARA Crash In Restore",
    c"Atomik Test ARA Crash On Reader",
    c"Atomik Test ARA Hang In Edit",
    c"Atomik Test ARA Old Generation",
    c"Atomik Test ARA Short Table",
];

const FACTORY_IDS: [&CStr; 7] = [
    c"org.atomik.test.ara.normal",
    c"org.atomik.test.ara.legacy",
    c"org.atomik.test.ara.crash-restore",
    c"org.atomik.test.ara.crash-reader",
    c"org.atomik.test.ara.hang-edit",
    c"org.atomik.test.ara.old-generation",
    c"org.atomik.test.ara.short-table",
];

/// The generations a flavor speaks, `(lowest, highest)`.
const fn generations(flavor: u8) -> (ARAAPIGeneration, ARAAPIGeneration) {
    if flavor == Flavor::OldGenerationOnly as u8 {
        (kARAAPIGeneration_1_0_Final, kARAAPIGeneration_1_0_Final)
    } else {
        (kARAAPIGeneration_2_0_Final, kARAAPIGeneration_2_3_Final)
    }
}

/// The text of the archive id a flavor writes.
const fn archive_id(flavor: u8) -> &'static CStr {
    if flavor == Flavor::Legacy as u8 {
        c"atomik.test.ara.archive.1"
    } else {
        c"atomik.test.ara.archive.2"
    }
}

fn checked_config(flavor: u8, config: *const ARAInterfaceConfiguration) -> Option<(i32, usize)> {
    if config.is_null() {
        report(
            kARAAssertInvalidArgument,
            "initializeARAWithConfiguration: null configuration",
        );
        return None;
    }
    // SAFETY: a non-null configuration is the host's struct, valid for reads of its size.
    let size = unsafe { read_member!(config, ARAInterfaceConfiguration, structSize) };
    if size < kARAInterfaceConfigurationMinSize {
        report(
            kARAAssertInvalidArgument,
            "initializeARAWithConfiguration: configuration shorter than its first version",
        );
        return None;
    }
    // SAFETY: the struct reaches its last member (checked).
    let (generation, address) = unsafe {
        (
            read_member!(config, ARAInterfaceConfiguration, desiredApiGeneration),
            read_member!(config, ARAInterfaceConfiguration, assertFunctionAddress) as usize,
        )
    };
    let (lowest, highest) = generations(flavor);
    if generation < lowest || generation > highest {
        report(
            kARAAssertInvalidArgument,
            format!(
                "initializeARAWithConfiguration: generation {generation} is outside {lowest} to {highest}"
            ),
        );
        return None;
    }
    if address == 0 {
        report(
            kARAAssertInvalidArgument,
            "initializeARAWithConfiguration: the assert function address must always be given",
        );
        return None;
    }
    Some((generation, address))
}

/// `initializeARAWithConfiguration`, counted: one call per user of the plug-in.
// SAFETY: a C entry point the host calls with a configuration it owns.
unsafe extern "C" fn initialize<const F: u8>(config: *const ARAInterfaceConfiguration) {
    let Some((generation, address)) = checked_config(F, config) else {
        return;
    };
    let mut init = lock(&INIT);
    if init.count > 0 {
        if generation != init.generation {
            report(
                kARAAssertInvalidArgument,
                "initializeARAWithConfiguration: a different generation than the first call's",
            );
        }
        if address != assert_address() {
            report(
                kARAAssertInvalidArgument,
                "initializeARAWithConfiguration: a different assert function address than the first call's",
            );
        }
    } else {
        init.generation = generation;
        set_assert_address(address);
    }
    init.count += 1;
}

/// `uninitializeARA`: undoes one initialisation.
// SAFETY: a C entry point with no arguments.
unsafe extern "C" fn uninitialize() {
    let mut init = lock(&INIT);
    if init.count == 0 {
        report(
            kARAAssertInvalidState,
            "uninitializeARA without initializeARA",
        );
        return;
    }
    if init.count == 1 && controller::live_documents() > 0 {
        report(
            kARAAssertInvalidState,
            "uninitializeARA with document controllers still alive",
        );
    }
    init.count -= 1;
    if init.count == 0 {
        set_assert_address(0);
    }
}

/// `createDocumentControllerWithDocument` of flavor `F`.
// SAFETY: a C entry point the host calls with tables and properties it owns for the call.
unsafe extern "C" fn create_document<const F: u8>(
    host: *const ARADocumentControllerHostInstance,
    properties: *const ARADocumentProperties,
) -> *const ARADocumentControllerInstance {
    let generation = {
        let init = lock(&INIT);
        if init.count == 0 {
            drop(init);
            report(
                kARAAssertInvalidState,
                "createDocumentControllerWithDocument before initializeARAWithConfiguration",
            );
            return std::ptr::null();
        }
        init.generation
    };
    controller::create(Flavor::from_index(F), host, properties, generation)
}

const fn build<const F: u8>() -> SyncFactory {
    let (lowest, highest) = generations(F);
    let legacy = F == Flavor::Legacy as u8;
    SyncFactory(ARAFactory {
        structSize: implemented_struct_size!(ARAFactory, supportsStoringAudioFileChunks),
        lowestSupportedApiGeneration: lowest,
        highestSupportedApiGeneration: highest,
        factoryID: FACTORY_IDS[F as usize].as_ptr(),
        initializeARAWithConfiguration: Some(initialize::<F>),
        uninitializeARA: Some(uninitialize),
        plugInName: NAMES[F as usize].as_ptr(),
        manufacturerName: c"Atomik".as_ptr(),
        informationURL: c"https://example.invalid/ara".as_ptr(),
        version: c"1.0.0".as_ptr(),
        createDocumentControllerWithDocument: Some(create_document::<F>),
        documentArchiveID: archive_id(F).as_ptr(),
        compatibleDocumentArchiveIDsCount: if legacy { 0 } else { 1 },
        compatibleDocumentArchiveIDs: if legacy {
            std::ptr::null()
        } else {
            COMPAT_V1.0.as_ptr()
        },
        analyzeableContentTypesCount: 1,
        analyzeableContentTypes: ANALYZEABLE_TYPES.as_ptr(),
        supportedPlaybackTransformationFlags: kARAPlaybackTransformationNoChanges,
        supportsStoringAudioFileChunks: kARAFalse,
    })
}

static FACTORIES: [SyncFactory; 7] = [
    build::<0>(),
    build::<1>(),
    build::<2>(),
    build::<3>(),
    build::<4>(),
    build::<5>(),
    build::<6>(),
];

/// The `ARAFactory` of a flavor: static data, valid for the life of the process.
pub fn factory(flavor: Flavor) -> *const ARAFactory {
    &FACTORIES[flavor as usize].0
}

pub(crate) fn factory_for(flavor: Flavor) -> *const ARAFactory {
    factory(flavor)
}

/// The persistent id text of the archive ids a flavor writes and accepts (for tests).
pub fn archive_ids(flavor: Flavor) -> (&'static str, Vec<&'static str>) {
    match flavor {
        Flavor::Legacy => (ARCHIVE_ID_V1, Vec::new()),
        _ => (ARCHIVE_ID_V2, vec![ARCHIVE_ID_V1]),
    }
}

/// A persistent id pointer as text (for tests).
pub fn persistent_id_text(p: *const c_char) -> Option<String> {
    crate::host::cstr(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_names_and_ids_of_the_tables_agree_with_the_flavors() {
        for f in Flavor::ALL {
            assert_eq!(NAMES[f as usize].to_str().unwrap(), f.name());
            let (id, compat) = archive_ids(f);
            assert_eq!(archive_id(f as u8).to_str().unwrap(), id);
            let reachable = if f == Flavor::Legacy { 0 } else { compat.len() };
            // SAFETY: the factory is a static of this process.
            let n =
                unsafe { read_member!(factory(f), ARAFactory, compatibleDocumentArchiveIDsCount) };
            assert_eq!(n, reachable);
        }
    }

    #[test]
    fn a_factory_reaches_its_min_size_and_names_its_generations() {
        for f in Flavor::ALL {
            let p = factory(f);
            // SAFETY: the factory is a static of this process.
            let (size, lo, hi) = unsafe {
                (
                    read_member!(p, ARAFactory, structSize),
                    read_member!(p, ARAFactory, lowestSupportedApiGeneration),
                    read_member!(p, ARAFactory, highestSupportedApiGeneration),
                )
            };
            assert!(size >= kARAFactoryMinSize);
            assert!(lo <= hi);
            if f == Flavor::OldGenerationOnly {
                assert_eq!(
                    (lo, hi),
                    (kARAAPIGeneration_1_0_Final, kARAAPIGeneration_1_0_Final)
                );
            } else {
                assert_eq!(
                    (lo, hi),
                    (kARAAPIGeneration_2_0_Final, kARAAPIGeneration_2_3_Final)
                );
            }
        }
    }
}
