//! What a channel strip and a convolution reverb hold on the heap: memory that depends on what the
//! user does (a long `latency.adjust`, a long impulse response) is made when it is asked for, not
//! up front for the longest case. Measured with the testkit's counting allocator (the bytes the
//! allocator was asked for, whether or not they were ever written), the figures are in
//! `perf/BASELINE.md`.
atomik_testkit::install_alloc_guard!();

use atomik_core::SampleRate;
use atomik_device_sdk::{
    Device, LoopMode, PrepareInfo, SampleBuffer, SampleMap, SampleMapRef, TriggerMode, Zone,
    ZoneExt, apply_param, reserve_samples,
};
use atomik_devices::{channel, convolver};
use atomik_testkit::no_alloc::held_heap_of;
use std::sync::Arc;

const KIB: usize = 1024;
const MIB: usize = 1024 * KIB;
const SR: f64 = 48_000.0;

fn prepared(mut device: Box<dyn Device>) -> Box<dyn Device> {
    device.prepare(&PrepareInfo {
        sample_rate: SampleRate::new(SR).unwrap(),
        seed: 0,
    });
    device
}

/// A mono impulse response map of `frames` frames (the map itself is not counted: it is the
/// project's audio).
fn ir_map(frames: usize) -> SampleMapRef {
    let buffer = Arc::new(SampleBuffer::new(vec![vec![0.01f32; frames]].into()).unwrap());
    let zone = Zone {
        buffer: 0,
        key_lo: 0,
        key_hi: 127,
        vel_lo: 1,
        vel_hi: 127,
        root_key: 60,
        transpose: 0,
        tune_cents: 0.0,
        gain_db: 0.0,
        pan: 0.0,
        start: 0,
        end: frames as u64,
        loop_mode: LoopMode::Off,
        loop_start: 0,
        loop_end: 0,
        crossfade: 0,
        trigger: TriggerMode::OneShot,
        reverse: false,
        ext: ZoneExt::NONE,
    };
    Arc::new(SampleMap::new(vec![buffer], vec![zone]).unwrap())
}

fn strip() -> Box<dyn Device> {
    prepared((channel::factory().create)())
}

/// The reverb with `map` loaded the way a device that is not on the audio thread takes it.
fn reverb(map: Option<&SampleMapRef>) -> Box<dyn Device> {
    let mut d = prepared((convolver::factory().create)());
    if let Some(map) = map {
        reserve_samples(&mut *d, Some(map));
        drop(d.swap_samples(Some(map.clone())));
    }
    d
}

fn held(f: impl FnOnce() -> Box<dyn Device>) -> usize {
    let (device, bytes) = held_heap_of(f);
    drop(device);
    usize::try_from(bytes).unwrap()
}

#[test]
fn a_strip_holds_the_latency_lines_it_needs_and_not_the_longest_ones() {
    let one = held(strip);
    println!("one prepared strip: {:.1} KiB", one as f64 / KIB as f64);
    // The two lines of the 10 s adjust alone were 4 MiB.
    assert!(one < 512 * KIB, "{one}");
    let (strips, bytes) = held_heap_of(|| (0..64).map(|_| strip()).collect::<Vec<_>>());
    println!("64 prepared strips: {:.2} MiB", bytes as f64 / MIB as f64);
    assert!(usize::try_from(bytes).unwrap() < 32 * MIB);
    drop(strips);
    // A long adjust is paid for by the strip that has it: two lines of 20 000 samples round up
    // to a ring of 32 768 samples each.
    let with_adjust = held(|| {
        let mut d = strip();
        let id = channel::factory()
            .descriptor
            .param_by_key("latency.adjust")
            .unwrap()
            .id;
        apply_param(&mut *d, id, 20_000.0);
        d
    });
    println!(
        "one strip with an adjust of 20 000: {:.1} KiB",
        with_adjust as f64 / KIB as f64
    );
    assert!(with_adjust > one);
    assert!(with_adjust - one < 512 * KIB, "{} {one}", with_adjust);
}

#[test]
fn a_reverb_holds_what_its_impulse_needs() {
    let none = held(|| reverb(None));
    println!("reverb, no impulse: {:.2} MiB", none as f64 / MIB as f64);
    assert!(none < MIB, "{none}");
    let mut last = none;
    let mut by_length = Vec::new();
    for seconds in [1usize, 3, 5] {
        let map = ir_map(seconds * SR as usize);
        let bytes = held(|| reverb(Some(&map)));
        println!(
            "reverb, {seconds} s impulse: {:.2} MiB",
            bytes as f64 / MIB as f64
        );
        assert!(bytes > last, "{seconds} s");
        last = bytes;
        by_length.push(bytes);
    }
    // The device always took 5 s at most: a longer impulse is cut and costs no more.
    let long = ir_map(6 * SR as usize);
    let six = held(|| reverb(Some(&long)));
    println!(
        "reverb, 6 s impulse (cut at 5 s): {:.2} MiB",
        six as f64 / MIB as f64
    );
    assert_eq!(six, by_length[2]);
    // It was 11.2 MiB for any impulse.
    assert!(
        by_length[0] < 3 * MIB && by_length[1] < 7 * MIB,
        "{by_length:?}"
    );
}

#[test]
fn growing_for_a_longer_impulse_ends_where_a_device_prepared_with_it_is() {
    let map = ir_map(3 * SR as usize);
    let direct = held(|| reverb(Some(&map)));
    let grown = held(|| {
        let mut d = reverb(Some(&ir_map(SR as usize)));
        reserve_samples(&mut *d, Some(&map));
        drop(d.swap_samples(Some(map.clone())));
        d
    });
    // What the 1 s impulse needed went back when the longer convolvers took over.
    assert_eq!(grown, direct);
}
