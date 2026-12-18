//! The starter kit of a new Drum machine: the app gives it to a machine the user creates, the
//! assistant compiler to one a proposal adds (unless the proposal sets the pads itself).

/// One pad of the starter kit: `(pad, module, name, [(param without the `padN.` prefix, value)])`.
/// Modules: 1 kick, 2 snare, 3 hat, 4 tom, 5 tone, 6 noise.
type StarterPad = (u8, u8, &'static str, &'static [(&'static str, f32)]);

/// The kit a new drum machine plays with no sample: synthesised pads on the GM keys (kick on
/// pad 1, rim 2, snare 3, clap 4, low tom 6, closed hat 7, mid tom 10, open hat 11, crash 14),
/// so a pattern sounds right away and any drum pattern lands on the usual drums. The closed and
/// the open hat share a choke group, as in the factory kits.
const STARTER_KIT: &[StarterPad] = &[
    (
        1,
        1,
        "Kick",
        &[
            ("body", 0.65),
            ("snap", 0.3),
            ("sweep", 0.55),
            ("tune", -2.0),
            ("decay", 420.0),
        ],
    ),
    (
        2,
        5,
        "Rim",
        &[
            ("body", 0.9),
            ("snap", 0.95),
            ("sweep", 0.0),
            ("tune", 17.0),
            ("decay", 70.0),
            ("level", -4.0),
        ],
    ),
    (
        3,
        2,
        "Snare",
        &[
            ("body", 0.65),
            ("snap", 0.5),
            ("tune", -3.0),
            ("decay", 240.0),
        ],
    ),
    (
        4,
        6,
        "Clap",
        &[
            ("body", 0.45),
            ("snap", 0.35),
            ("sweep", 0.3),
            ("decay", 170.0),
            ("level", -2.0),
        ],
    ),
    (
        6,
        4,
        "Low Tom",
        &[
            ("body", 0.5),
            ("snap", 0.3),
            ("sweep", 0.5),
            ("tune", -3.0),
            ("decay", 320.0),
            ("pan", -0.25),
        ],
    ),
    (
        7,
        3,
        "Closed Hat",
        &[
            ("body", 0.45),
            ("snap", 0.5),
            ("decay", 55.0),
            ("level", -5.0),
            ("pan", 0.2),
            ("choke", 1.0),
        ],
    ),
    (
        10,
        4,
        "Mid Tom",
        &[
            ("body", 0.5),
            ("snap", 0.3),
            ("sweep", 0.5),
            ("tune", 4.0),
            ("decay", 280.0),
            ("pan", 0.25),
        ],
    ),
    (
        11,
        3,
        "Open Hat",
        &[
            ("body", 0.45),
            ("snap", 0.55),
            ("decay", 300.0),
            ("level", -6.0),
            ("pan", 0.2),
            ("choke", 1.0),
        ],
    ),
    (
        14,
        3,
        "Crash",
        &[
            ("body", 0.6),
            ("snap", 0.7),
            ("decay", 900.0),
            ("level", -8.0),
        ],
    ),
];

/// The level of a new drum machine's output, in dB (the device default is -6 dB). With the Mono
/// Bass at [`STARTER_BASS_LEVEL_DB`] a first beat of kick, snare, hats and four bass notes lands
/// near -16 LUFS with its peak under -1 dBFS, not 14 LU under the example songs.
pub const STARTER_DRUM_LEVEL_DB: f32 = 0.0;

/// The level of a new Mono Bass's output, in dB (the device default is -6 dB, its top is +6 dB).
pub const STARTER_BASS_LEVEL_DB: f32 = 6.0;

/// The params that give a new drum machine the starter kit.
pub fn starter_kit_params() -> Vec<(String, f32)> {
    let mut out = vec![("master.level".to_owned(), STARTER_DRUM_LEVEL_DB)];
    for (pad, module, _, params) in STARTER_KIT {
        out.push((format!("pad{pad}.module"), f32::from(*module)));
        for (name, value) in *params {
            out.push((format!("pad{pad}.{name}"), *value));
        }
    }
    out
}

/// The name of the pad `pad` playing synthesised module `module` (1 kick, 2 snare, 3 hat, 4 tom,
/// 5 tone, 6 noise) when that is what the starter kit puts there ("Closed Hat", "Low Tom"), so
/// the rows of the step editor tell the three hats and the two toms apart. `None` for any other
/// pad or module: the caller then names the pad after its module.
pub fn starter_pad_name(pad: u8, module: u8) -> Option<&'static str> {
    STARTER_KIT
        .iter()
        .find(|(p, m, _, _)| *p == pad && *m == module)
        .map(|(_, _, name, _)| *name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_starter_pads_have_distinct_names() {
        let mut names: Vec<&str> = STARTER_KIT.iter().map(|p| p.2).collect();
        names.sort_unstable();
        let n = names.len();
        names.dedup();
        assert_eq!(names.len(), n, "{names:?}");
        assert_eq!(starter_pad_name(7, 3), Some("Closed Hat"));
        assert_eq!(starter_pad_name(11, 3), Some("Open Hat"));
        assert_eq!(starter_pad_name(6, 4), Some("Low Tom"));
        assert_eq!(starter_pad_name(10, 4), Some("Mid Tom"));
        assert_eq!(
            starter_pad_name(7, 1),
            None,
            "another module keeps its own name"
        );
    }
}
