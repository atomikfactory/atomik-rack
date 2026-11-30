//! Audio access through the host's interface table, as the plug-in uses it: reads return exactly
//! the asset's samples inside, across and outside the file (silence outside), as 32-bit and as
//! 64-bit floats, from two reader threads at once, while the plug-in's own analysis thread reads
//! the same source. The test plays the plug-in's part of the table (it reads the function
//! pointers out of the tables the host gave the plug-in); the plug-in under it is the strict ARA
//! test plugin in this process, and must find nothing wrong.

use atomik_ara_api::*;
use atomik_plugin_ara::*;
use atomik_test_ara_core::{Flavor, factory, take_violations};
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::{Arc, Barrier};
use std::time::Duration;

const RATE: u32 = 48_000;
const FRAMES: usize = 10_000;

fn sample(channel: usize, frame: usize) -> f32 {
    ((frame * 13 + channel * 7) % 4001) as f32 / 4001.0 - 0.5
}

fn file() -> Vec<Vec<f32>> {
    (0..2)
        .map(|c| (0..FRAMES).map(|f| sample(c, f)).collect())
        .collect()
}

/// The functions of the audio access table, by value, and the plug-in's reference to it.
#[derive(Clone, Copy)]
struct Access {
    controller: usize,
    // SAFETY: a function pointer type only; every call is in a block that says why it is valid.
    create: unsafe extern "C" fn(
        ARAAudioAccessControllerHostRef,
        ARAAudioSourceHostRef,
        ARABool,
    ) -> ARAAudioReaderHostRef,
    // SAFETY: as above.
    read: unsafe extern "C" fn(
        ARAAudioAccessControllerHostRef,
        ARAAudioReaderHostRef,
        ARASamplePosition,
        ARASampleCount,
        *const *mut c_void,
    ) -> ARABool,
    // SAFETY: as above.
    destroy: unsafe extern "C" fn(ARAAudioAccessControllerHostRef, ARAAudioReaderHostRef),
}

/// A pointer a test is about to read through: a null one fails the test here.
fn live<T>(p: *const T) -> *const T {
    std::ptr::NonNull::new(p.cast_mut())
        .expect("a live object, not null")
        .as_ptr()
        .cast_const()
}

fn access_of(doc: &DocumentController) -> Access {
    let instance = live(doc.host_instance());
    // SAFETY: the host instance is the controller's, valid while it lives; its members are read
    // by value, as the plug-in reads them.
    unsafe {
        let table = live(read_member!(
            instance,
            ARADocumentControllerHostInstance,
            audioAccessControllerInterface
        ));
        Access {
            controller: read_member!(
                instance,
                ARADocumentControllerHostInstance,
                audioAccessControllerHostRef
            )
            .0 as usize,
            create: read_member!(
                table,
                ARAAudioAccessControllerInterface,
                createAudioReaderForSource
            )
            .expect("createAudioReaderForSource"),
            read: read_member!(table, ARAAudioAccessControllerInterface, readAudioSamples)
                .expect("readAudioSamples"),
            destroy: read_member!(table, ARAAudioAccessControllerInterface, destroyAudioReader)
                .expect("destroyAudioReader"),
        }
    }
}

impl Access {
    fn controller(&self) -> ARAAudioAccessControllerHostRef {
        ARAAudioAccessControllerHostRef(self.controller as *mut c_void)
    }

    fn open(&self, source: usize, wide: bool) -> usize {
        // SAFETY: the plug-in's way of calling the host: the references are the host's own.
        unsafe {
            (self.create)(
                self.controller(),
                ARAAudioSourceHostRef(source as *mut c_void),
                if wide { kARATrue } else { kARAFalse },
            )
        }
        .0 as usize
    }

    fn close(&self, reader: usize) {
        // SAFETY: as above.
        unsafe {
            (self.destroy)(
                self.controller(),
                ARAAudioReaderHostRef(reader as *mut c_void),
            )
        };
    }

    /// Reads `count` frames from `position` as 32-bit samples.
    fn read_f32(&self, reader: usize, position: i64, count: usize) -> Option<[Vec<f32>; 2]> {
        let mut out = [vec![9.0f32; count], vec![9.0f32; count]];
        let pointers = [
            out[0].as_mut_ptr().cast::<c_void>(),
            out[1].as_mut_ptr().cast::<c_void>(),
        ];
        // SAFETY: two buffers of `count` 32-bit samples for the two channels of the source.
        let ok = unsafe {
            (self.read)(
                self.controller(),
                ARAAudioReaderHostRef(reader as *mut c_void),
                position,
                count as i64,
                pointers.as_ptr(),
            )
        };
        (ok == kARATrue).then_some(out)
    }

    /// Reads `count` frames from `position` as 64-bit samples.
    fn read_f64(&self, reader: usize, position: i64, count: usize) -> Option<[Vec<f64>; 2]> {
        let mut out = [vec![9.0f64; count], vec![9.0f64; count]];
        let pointers = [
            out[0].as_mut_ptr().cast::<c_void>(),
            out[1].as_mut_ptr().cast::<c_void>(),
        ];
        // SAFETY: two buffers of `count` 64-bit samples for the two channels of the source.
        let ok = unsafe {
            (self.read)(
                self.controller(),
                ARAAudioReaderHostRef(reader as *mut c_void),
                position,
                count as i64,
                pointers.as_ptr(),
            )
        };
        (ok == kARATrue).then_some(out)
    }
}

/// The reads the threads make: inside, across either end, outside on both sides, the whole file
/// and more, one frame, and none.
fn cases() -> Vec<(i64, usize)> {
    vec![
        (100, 50),
        (0, FRAMES),
        (-30, 100),
        (FRAMES as i64 - 20, 100),
        (-500, 100),
        (FRAMES as i64 + 10, 64),
        (-100, FRAMES + 300),
        (FRAMES as i64 - 1, 1),
        (-1, 1),
        (7, 0),
        (4_000, 4_097),
    ]
}

fn expected(channel: usize, position: i64, i: usize) -> f32 {
    let at = position + i as i64;
    if (0..FRAMES as i64).contains(&at) {
        sample(channel, at as usize)
    } else {
        0.0
    }
}

fn source() -> SourceSpec {
    SourceSpec {
        persistent: "src".into(),
        name: "Source".into(),
        path: PathBuf::from("source.wav"),
        frames: FRAMES as u64,
        rate: RATE,
        channels: 2,
        dormant: false,
    }
}

#[test]
fn reads_are_exact_inside_across_and_outside_as_f32_and_f64_from_two_threads() {
    let opener = Arc::new(MemoryOpener::new());
    opener.insert("source.wav", file());
    // SAFETY: the factory is the test plug-in's static data, valid for the process.
    let host = unsafe { AraHost::open(factory(Flavor::Normal)) }.expect("the host opens");
    let mut doc = host
        .create_document(DocumentConfig {
            name: "Access".into(),
            rate: RATE,
            opener: opener.clone(),
        })
        .expect("a document");
    let mut graph = GraphSpec {
        name: "Access".into(),
        context: Some(ContextSpec {
            name: "Song".into(),
            tempo: vec![],
            bars: vec![],
        }),
        ..GraphSpec::default()
    };
    graph.sources.insert(SourceId(1), source());
    doc.apply(&plan(doc.graph(), &graph)).unwrap();
    let access = access_of(&doc);
    let token = doc.source_host_ref(SourceId(1)).expect("a source").0 as usize;

    // Access is off: no reader.
    assert_eq!(
        access.open(token, false),
        0,
        "no reader while access is off"
    );
    let events = doc.poll().unwrap();
    assert!(
        events
            .iter()
            .any(|e| matches!(e, AraEvent::Log(t) if t.contains("access is off")))
    );

    // On: two threads, one reading 32-bit and one 64-bit samples, while the plug-in's analysis
    // thread reads the same source. Both threads exist before either is joined.
    doc.set_access(SourceId(1), true).unwrap();
    let barrier = Arc::new(Barrier::new(2));
    let mut threads = Vec::new();
    for wide in [false, true] {
        let barrier = Arc::clone(&barrier);
        threads.push(std::thread::spawn(move || {
            let reader = access.open(token, wide);
            assert_ne!(reader, 0, "a reader opens while access is on");
            barrier.wait();
            for round in 0..40 {
                for (position, count) in cases() {
                    if wide {
                        let out = access
                            .read_f64(reader, position, count)
                            .expect("a 64-bit read");
                        for (channel, samples) in out.iter().enumerate() {
                            for (i, got) in samples.iter().enumerate() {
                                assert_eq!(
                                    *got,
                                    f64::from(expected(channel, position, i)),
                                    "f64 channel {channel} at {position}+{i} round {round}"
                                );
                            }
                        }
                    } else {
                        let out = access
                            .read_f32(reader, position, count)
                            .expect("a 32-bit read");
                        for (channel, samples) in out.iter().enumerate() {
                            for (i, got) in samples.iter().enumerate() {
                                assert_eq!(
                                    *got,
                                    expected(channel, position, i),
                                    "f32 channel {channel} at {position}+{i} round {round}"
                                );
                            }
                        }
                    }
                }
            }
            access.close(reader);
        }));
    }
    for t in threads {
        t.join()
            .expect("a reader thread finished without a failed read");
    }

    // The plug-in's own analysis read the whole source through the same tables.
    let mut events = Vec::new();
    for _ in 0..6_000 {
        events.extend(doc.poll().unwrap());
        if events.iter().any(|e| {
            matches!(
                e,
                AraEvent::AnalysisProgress {
                    state: AnalysisState::Completed,
                    ..
                }
            )
        }) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(
        events.iter().any(|e| matches!(
            e,
            AraEvent::AnalysisProgress {
                state: AnalysisState::Completed,
                ..
            }
        )),
        "the analysis did not finish"
    );
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, AraEvent::ReadErrors { .. })),
        "{events:?}"
    );

    // A read on a reader that is closed fails and the host says so.
    let reader = access.open(token, false);
    access.close(reader);
    assert!(access.read_f32(reader, 0, 10).is_none());
    let events = doc.poll().unwrap();
    assert!(
        events
            .iter()
            .any(|e| matches!(e, AraEvent::Log(t) if t.contains("not a reader")))
    );

    // Off: the plug-in closed its readers; nothing is left open.
    doc.set_access(SourceId(1), false).unwrap();
    assert_eq!(doc.open_readers(), 0);
    doc.destroy().expect("the document ends");
    assert_eq!(
        take_violations(),
        vec![],
        "the plug-in found something wrong with the host"
    );
    assert_eq!(take_asserts(), vec![]);
}
