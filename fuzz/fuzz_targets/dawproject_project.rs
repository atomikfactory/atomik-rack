//! A DAWproject file, as a zip and as its bare `project.xml`: any bytes must read or be refused,
//! and what reads must give its tempo map, meter map and recordings without a panic.
#![no_main]

use atomik_interchange::dawproject::{DawProjectFile, Limits, parse_xml};
use libfuzzer_sys::fuzz_target;
use std::io::Cursor;

fuzz_target!(|data: &[u8]| {
    let limits = Limits {
        // Small caps keep one input fast; the readers' own limits are what is under test.
        xml_bytes: 1 << 20,
        elements: 50_000,
        notes: 50_000,
        clips: 20_000,
        loop_repeats: 500,
        ..Limits::default()
    };
    if let Ok(song) = parse_xml(data, limits) {
        let map = song.tempo_map(20.0, 999.0);
        let _ = atomik_interchange::reason::seconds_at(&map, i64::from(u32::MAX));
        let mut warnings = Vec::new();
        let _ = song.meter_map(&mut warnings);
    }
    if let Ok(mut file) = DawProjectFile::from_reader(Cursor::new(data), None, limits) {
        for i in 0..file.song.blobs.len() {
            let _ = file.audio(i);
        }
    }
});
