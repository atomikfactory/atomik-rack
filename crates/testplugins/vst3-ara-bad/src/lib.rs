//! A VST3 library of ARA plug-ins that misbehave (`atomik-test-vst3-ara-bad`): one that aborts
//! the process inside `restoreObjectsFromArchive`, one that aborts on a reader thread, one that
//! never returns from `endEditing`, one that reports API generation 1.0 only (a host must not
//! list it as ARA), and one whose document controller table ends early (a host must refuse it).
//! Each is a stereo effect with an ARA class, like the plugins of `atomik-test-vst3-ara`, and
//! loads as a plain VST3 effect.

#[path = "../../vst3-ara/src/fx.rs"]
mod fx;

use atomik_test_ara_core::{Flavor, factory};
use atomik_test_vst3_shell::{AraClass, Info, LibraryDef, PluginDef, vst3_library};
use fx::AraFx;

macro_rules! plugin {
    ($info:ident, $flavor:expr, $n:expr) => {
        static $info: Info = Info {
            name: $flavor.name(),
            cid: [0xA70F_1C20, 0x4A5B_4C01, 0x8D2E_1F00, $n],
            controller_cid: None,
            sub_categories: "Fx",
            gui: false,
            midi: false,
        };
    };
}

plugin!(INFO_CRASH_RESTORE, Flavor::CrashInRestore, 1);
plugin!(INFO_CRASH_READER, Flavor::CrashOnReader, 2);
plugin!(INFO_HANG_EDIT, Flavor::HangInEndEditing, 3);
plugin!(INFO_OLD_GENERATION, Flavor::OldGenerationOnly, 4);
plugin!(INFO_SHORT_TABLE, Flavor::ShortTable, 5);

macro_rules! def {
    ($info:ident) => {
        PluginDef {
            info: &$info,
            create: || Box::new(AraFx::new()),
        }
    };
}

static PLUGINS: [PluginDef; 5] = [
    def!(INFO_CRASH_RESTORE),
    def!(INFO_CRASH_READER),
    def!(INFO_HANG_EDIT),
    def!(INFO_OLD_GENERATION),
    def!(INFO_SHORT_TABLE),
];

macro_rules! class {
    ($plugin:expr, $flavor:expr) => {
        AraClass {
            plugin: $plugin,
            cid: [
                0xA70F_1C20,
                0x4A5B_4C01,
                0x8D2E_1F00,
                0x100 + $plugin as u32 + 1,
            ],
            factory: || factory($flavor).cast(),
        }
    };
}

static ARA: [AraClass; 5] = [
    class!(0, Flavor::CrashInRestore),
    class!(1, Flavor::CrashOnReader),
    class!(2, Flavor::HangInEndEditing),
    class!(3, Flavor::OldGenerationOnly),
    class!(4, Flavor::ShortTable),
];

vst3_library!(LibraryDef::new(&PLUGINS, || true).with_ara(&ARA));

fx::ara_exports!();
