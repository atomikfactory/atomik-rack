//! The effect of the ARA test plugin libraries over CLAP: a stereo effect that passes its input
//! through until a host binds it to an ARA document, and then renders what ARA says it is (see
//! `atomik-test-ara-core`). `clap-ara-bad` includes this file by path, so both libraries wrap the
//! plug-in the same way.
//!
//! The plug-in has the six parameters of the VST3 one, the editor's controls
//! (`atomik_test_ara_core::instance::params`). CLAP has no sample position in its transport, so
//! the plug-in takes the frame of a block from the song position in seconds and the sample rate
//! it was activated with (rounded to the nearest frame, which is exact for a host that states the
//! position as `frame / rate`).

use atomik_ara_api::ARADocumentControllerRef;
use atomik_test_ara_core::instance::params;
use atomik_test_ara_core::{AraInstance, Transport};
use atomik_test_clap_shell::{Dsp, Io, ParamSpec, Ports, Status};
use atomik_test_plugin_core::Event;
use std::ffi::c_void;

/// The DSP of one instance.
pub struct AraFx {
    instance: AraInstance,
    rate: f64,
}

impl AraFx {
    /// A new, unbound instance.
    pub fn new() -> Self {
        Self {
            instance: AraInstance::new(),
            rate: 48_000.0,
        }
    }
}

fn spec(id: u32, name: &str, max: f64, default: f64) -> ParamSpec {
    ParamSpec {
        id,
        name: name.to_string(),
        module: "Edit".to_string(),
        min: 0.0,
        max,
        default,
        stepped: true,
    }
}

impl Dsp for AraFx {
    fn ports(&self) -> Ports {
        Ports::effect(false)
    }

    fn params(&self) -> Vec<ParamSpec> {
        vec![
            spec(params::SEL_START, "Edit start", params::MAX_FRAME, 0.0),
            spec(params::SEL_END, "Edit end", params::MAX_FRAME, 0.0),
            spec(params::GAIN, "Edit gain", 4000.0, 1000.0),
            spec(params::FLIP, "Edit invert", 1.0, 0.0),
            spec(params::APPLY, "Apply to selection", 1.0, 0.0),
            spec(params::APPLY_ALL, "Apply to all", 1.0, 0.0),
        ]
    }

    fn activate(&mut self, sample_rate: f64) -> bool {
        self.rate = sample_rate;
        self.instance.setup(sample_rate);
        self.instance.set_active(true);
        true
    }

    fn deactivate(&mut self) -> bool {
        self.instance.set_active(false);
        false
    }

    fn load(&mut self, _bytes: &[u8]) -> bool {
        self.instance.state_loaded();
        true
    }

    fn set_param(&mut self, id: u32, value: f64) {
        self.instance.set_param(id, value);
    }

    fn param(&self, id: u32) -> f64 {
        self.instance.param(id)
    }

    fn ara_bind(&mut self, controller: *mut c_void, known: i32, assigned: i32) -> *const c_void {
        self.instance
            .bind(ARADocumentControllerRef(controller), known, assigned)
            .cast()
    }

    fn process(&mut self, io: &mut Io<'_>) -> Status {
        for e in io.events {
            if let Event::Param { id, value } = e.event {
                self.instance.set_param(id, value);
            }
        }
        let transport = Transport {
            playing: io.transport.playing,
            time: (io.transport.song_pos_seconds * self.rate).round() as i64,
        };
        let [left, right] = &mut io.output;
        self.instance.process(
            [&io.input[0][..], &io.input[1][..]],
            [&mut left[..], &mut right[..]],
            transport,
        );
        Status::Continue
    }
}

/// Exports the test hooks of the ARA plug-in from a library: the pause between the chunks of an
/// analysis, and the record of what the plug-in found wrong in the calls of the host.
macro_rules! ara_exports {
    () => {
        /// Test hook: milliseconds the analysis of a source sleeps between chunks (0: none).
        #[unsafe(no_mangle)]
        pub extern "C" fn atomik_ara_set_analysis_delay_ms(ms: u32) {
            atomik_test_ara_core::set_analysis_delay_ms(ms);
        }

        /// Test hook: how many misuses of the ARA interface the plug-in has recorded.
        #[unsafe(no_mangle)]
        pub extern "C" fn atomik_ara_violation_count() -> u64 {
            atomik_test_ara_core::violations().len() as u64
        }

        /// Test hook: the assert category of the `index`th recorded misuse (0 when there is none).
        #[unsafe(no_mangle)]
        pub extern "C" fn atomik_ara_violation_category(index: u32) -> i32 {
            atomik_test_ara_core::violations()
                .get(index as usize)
                .map_or(0, |v| v.category)
        }

        /// Test hook: writes the text of the `index`th recorded misuse to `buffer` (an address of
        /// `capacity` bytes) and returns the length of the text; 0 when there is none.
        #[unsafe(no_mangle)]
        pub extern "C" fn atomik_ara_violation_text(
            index: u32,
            buffer: usize,
            capacity: usize,
        ) -> usize {
            let violations = atomik_test_ara_core::violations();
            let Some(v) = violations.get(index as usize) else {
                return 0;
            };
            let n = v.text.len().min(capacity);
            if n > 0 && buffer != 0 {
                // SAFETY: the caller passes the address of a writable buffer of `capacity` bytes.
                unsafe { std::ptr::copy_nonoverlapping(v.text.as_ptr(), buffer as *mut u8, n) };
            }
            v.text.len()
        }

        /// Test hook: forgets the recorded misuses and returns how many there were.
        #[unsafe(no_mangle)]
        pub extern "C" fn atomik_ara_clear_violations() -> u64 {
            atomik_test_ara_core::take_violations().len() as u64
        }

        /// Test hook: calls of `initializeARA` not yet matched by `uninitializeARA`.
        #[unsafe(no_mangle)]
        pub extern "C" fn atomik_ara_init_count() -> u64 {
            atomik_test_ara_core::init_count() as u64
        }
    };
}
pub(crate) use ara_exports;
