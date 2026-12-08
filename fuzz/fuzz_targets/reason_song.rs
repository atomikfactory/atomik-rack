//! The song stream of a Reason song (stream 1 of its container): any bytes must parse or be
//! refused, and what parses must give its tempo and meter maps without a panic.
#![no_main]

use atomik_interchange::reason::{Limits, parse_song};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(song) = parse_song(data, Vec::new(), Limits::default()) {
        let map = song.tempo_map(20.0, 999.0);
        let _ = atomik_interchange::reason::seconds_at(&map, i64::from(u32::MAX));
        let mut warnings = Vec::new();
        let _ = song.meter_map(&mut warnings);
    }
});
