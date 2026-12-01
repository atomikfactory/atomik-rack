//! The CLAP test plugin library of the ARA test plugin (`atomik-test-clap-ara`): a stereo effect
//! that is also an ARA 2 plug-in. The library has two plugins, `Atomik Test ARA` and
//! `Atomik Test ARA Legacy` (which writes the older archive format), each listed in the library's
//! ARA factory and answering the ARA plug-in extension on its instances. Without a binding to an
//! ARA document the effect passes its input through, so it also loads as a plain CLAP effect. The
//! plug-in side is `atomik-test-ara-core`.

mod fx;

use atomik_ara_api::clap::FEATURE_ARA_SUPPORTED;
use atomik_test_ara_core::{Flavor, factory};
use atomik_test_clap_shell::{
    AraPlugin, Info, LibraryDef, PluginDef, clap_library, sys::plugin_features as feat,
};
use fx::AraFx;

static INFO_NORMAL: Info = Info {
    id: c"atomik.test.ara",
    name: c"Atomik Test ARA",
    features: &[
        feat::CLAP_PLUGIN_FEATURE_AUDIO_EFFECT,
        feat::CLAP_PLUGIN_FEATURE_STEREO,
        FEATURE_ARA_SUPPORTED,
    ],
    gui: false,
    remote_page: None,
};

static INFO_LEGACY: Info = Info {
    id: c"atomik.test.ara.legacy",
    name: c"Atomik Test ARA Legacy",
    features: &[
        feat::CLAP_PLUGIN_FEATURE_AUDIO_EFFECT,
        feat::CLAP_PLUGIN_FEATURE_STEREO,
        FEATURE_ARA_SUPPORTED,
    ],
    gui: false,
    remote_page: None,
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

// The ARA factory list goes in a different order from the plugin factory's on purpose: a host
// must map an entry to its plugin by id.
static ARA: [AraPlugin; 2] = [
    AraPlugin {
        plugin: 1,
        factory: || factory(Flavor::Legacy).cast(),
    },
    AraPlugin {
        plugin: 0,
        factory: || factory(Flavor::Normal).cast(),
    },
];

clap_library!(LibraryDef::new(&PLUGINS, || true).with_ara(&ARA));

fx::ara_exports!();
