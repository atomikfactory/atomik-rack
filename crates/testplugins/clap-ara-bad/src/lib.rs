//! A CLAP library of ARA plug-ins that misbehave (`atomik-test-clap-ara-bad`): one that aborts the
//! process inside `restoreObjectsFromArchive`, one that aborts on a reader thread, one that never
//! returns from `endEditing`, one that reports API generation 1.0 only (a host must not list it as
//! ARA), and one whose document controller table ends early (a host must refuse it). Each is a
//! stereo effect listed in the library's ARA factory, like the plugins of `atomik-test-clap-ara`,
//! and loads as a plain CLAP effect.

#[path = "../../clap-ara/src/fx.rs"]
mod fx;

use atomik_ara_api::clap::FEATURE_ARA_SUPPORTED;
use atomik_test_ara_core::{Flavor, factory};
use atomik_test_clap_shell::{
    AraPlugin, Info, LibraryDef, PluginDef, clap_library, sys::plugin_features as feat,
};
use fx::AraFx;

macro_rules! plugin {
    ($info:ident, $id:literal, $name:literal) => {
        static $info: Info = Info {
            id: $id,
            name: $name,
            features: &[
                feat::CLAP_PLUGIN_FEATURE_AUDIO_EFFECT,
                feat::CLAP_PLUGIN_FEATURE_STEREO,
                FEATURE_ARA_SUPPORTED,
            ],
            gui: false,
            remote_page: None,
        };
    };
}

plugin!(
    INFO_CRASH_RESTORE,
    c"atomik.test.ara.crash-restore",
    c"Atomik Test ARA Crash In Restore"
);
plugin!(
    INFO_CRASH_READER,
    c"atomik.test.ara.crash-reader",
    c"Atomik Test ARA Crash On Reader"
);
plugin!(
    INFO_HANG_EDIT,
    c"atomik.test.ara.hang-edit",
    c"Atomik Test ARA Hang In Edit"
);
plugin!(
    INFO_OLD_GENERATION,
    c"atomik.test.ara.old-generation",
    c"Atomik Test ARA Old Generation"
);
plugin!(
    INFO_SHORT_TABLE,
    c"atomik.test.ara.short-table",
    c"Atomik Test ARA Short Table"
);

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

macro_rules! ara {
    ($plugin:expr, $flavor:expr) => {
        AraPlugin {
            plugin: $plugin,
            factory: || factory($flavor).cast(),
        }
    };
}

static ARA: [AraPlugin; 5] = [
    ara!(0, Flavor::CrashInRestore),
    ara!(1, Flavor::CrashOnReader),
    ara!(2, Flavor::HangInEndEditing),
    ara!(3, Flavor::OldGenerationOnly),
    ara!(4, Flavor::ShortTable),
];

clap_library!(LibraryDef::new(&PLUGINS, || true).with_ara(&ARA));

fx::ara_exports!();
