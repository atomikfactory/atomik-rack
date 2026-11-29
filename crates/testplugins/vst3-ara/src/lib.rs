//! The VST3 test plugin library of the ARA test plugin (`atomik-test-vst3-ara`): a stereo effect
//! that is also an ARA 2 plug-in. The library has two plugins, `Atomik Test ARA` and
//! `Atomik Test ARA Legacy` (which writes the older archive format), each with an ARA main factory
//! class beside its audio class and the ARA entry point interfaces on its component. Without a
//! binding to an ARA document the effect passes its input through, so it also loads as a plain
//! VST3 effect. The plug-in side is `atomik-test-ara-core`.

mod fx;

use atomik_test_ara_core::{Flavor, factory};
use atomik_test_vst3_shell::{AraClass, Info, LibraryDef, PluginDef, vst3_library};
use fx::AraFx;

static INFO_NORMAL: Info = Info {
    name: Flavor::Normal.name(),
    cid: [0xA70F_1C10, 0x4A5B_4C01, 0x8D2E_1F00, 1],
    controller_cid: None,
    sub_categories: "Fx",
    gui: false,
    midi: false,
};

static INFO_LEGACY: Info = Info {
    name: Flavor::Legacy.name(),
    cid: [0xA70F_1C10, 0x4A5B_4C01, 0x8D2E_1F00, 2],
    controller_cid: None,
    sub_categories: "Fx",
    gui: false,
    midi: false,
};

static PLUGINS: [PluginDef; 2] = [
    PluginDef {
        info: &INFO_NORMAL,
        create: || Box::new(AraFx::new()),
    },
    PluginDef {
        info: &INFO_LEGACY,
        create: || Box::new(AraFx::new()),
    },
];

static ARA: [AraClass; 2] = [
    AraClass {
        plugin: 0,
        cid: [0xA70F_1C10, 0x4A5B_4C01, 0x8D2E_1F00, 0x101],
        factory: || factory(Flavor::Normal).cast(),
    },
    AraClass {
        plugin: 1,
        cid: [0xA70F_1C10, 0x4A5B_4C01, 0x8D2E_1F00, 0x102],
        factory: || factory(Flavor::Legacy).cast(),
    },
];

vst3_library!(LibraryDef::new(&PLUGINS, || true).with_ara(&ARA));

fx::ara_exports!();
