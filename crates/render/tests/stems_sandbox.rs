//! The sandbox half of the stems criterion: the stems of a project with plugins are the same bits
//! with the plugins in this process and in the sandbox's child processes, for the strips as they
//! sound and before their fader. (Bounce Channels to Tracks renders exactly these stems.)
//!
//! The child program (`atomik-plugin-host`) is found beside `atomik-render`. When it has not been
//! built (`cargo build -p atomik-plugin-hostd`) the test prints a note and passes, as the bounce
//! tests of the sandbox do.

use atomik_model::{load_project, register_stand_ins, stem_sources};
use atomik_plugin_host::testing::{clap_test_plugin, vst3_test_plugin};
use atomik_plugin_sandbox::HostCommand;
use atomik_render::export::ExportSpan;
use atomik_render::plugin_pass::RenderControl;
use atomik_render::plugins::{
    MissingPlugins, PluginHost, PluginIsolation, bounce_settings, host_program_name,
    scan_in_process,
};
use atomik_render::project::{PluginBounce, ProjectOptions};
use atomik_render::stems::{Stem, StemRequest, StemStrip, render_stems};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};

fn render_exe() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_atomik-render"))
}

fn stems_with(isolation: PluginIsolation, strip: StemStrip) -> Vec<Vec<u32>> {
    let cache = scan_in_process(&[
        clap_test_plugin("atomik-test-clap").expect("the CLAP test plugin builds"),
        vst3_test_plugin("atomik-test-vst3").expect("the VST3 test plugin builds"),
    ]);
    let mut registry = atomik_render::default_registry();
    let mut host = PluginHost::with_isolation(isolation);
    host.set_catalog(&cache, &bounce_settings(), &mut registry);
    let text = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/projects/plugin-demo/plugin-demo.atomik"),
    )
    .expect("the plugin demo project");
    let doc = load_project(&text, &registry).expect("loads");
    register_stand_ins(&doc, &mut registry).expect("stand-ins");
    let request = StemRequest {
        span: ExportSpan::Song,
        tail_seconds: 0.0,
        strip,
        sources: stem_sources(&doc, &registry),
    };
    let mut out: Vec<Vec<u32>> = Vec::new();
    let mut take = |s: Stem| {
        out.push(
            s.audio
                .channels
                .iter()
                .flatten()
                .map(|x| x.to_bits())
                .collect(),
        );
        Ok(())
    };
    render_stems(
        &doc,
        &registry,
        (
            &ProjectOptions {
                host_block: NonZeroUsize::new(512).unwrap(),
                workers: 0,
                loop_count: None,
            },
            None,
        ),
        &mut PluginBounce {
            host: Some(&mut host),
            mode: atomik_device_sdk::RunMode::Offline,
            missing: MissingPlugins::Error,
        },
        &request,
        (RenderControl::default(), &mut take),
    )
    .expect("renders")
    .expect("not stopped");
    out
}

#[test]
fn the_stems_of_a_plugin_project_are_the_same_bits_sandboxed_or_not() {
    let child = render_exe().with_file_name(host_program_name());
    if !child.is_file() {
        eprintln!(
            "skipped: {} is not built (cargo build -p atomik-plugin-hostd)",
            child.display()
        );
        return;
    }
    for strip in [StemStrip::Full, StemStrip::PreFader] {
        let inside = stems_with(PluginIsolation::InProcess, strip);
        let outside = stems_with(
            PluginIsolation::Sandbox {
                command: HostCommand::new(child.clone()),
                bounce: true,
            },
            strip,
        );
        assert!(!inside.is_empty() && inside.iter().flatten().any(|b| *b != 0));
        assert!(
            inside == outside,
            "{strip:?}: the sandboxed stems differ from the in-process ones"
        );
    }
}
