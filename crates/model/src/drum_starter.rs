//! The starter kit of a new Drum machine: the app gives it to a machine the user creates, the
//! assistant compiler to one a proposal adds (unless the proposal sets the pads itself).

/// One pad of the starter kit: `(pad, module, [(param without the `padN.` prefix, value)])`.
/// Modules: 1 kick, 2 snare, 3 hat, 4 tom, 5 tone, 6 noise.
type StarterPad = (u8, u8, &'static [(&'static str, f32)]);

/// The kit a new drum machine plays with no sample: synthesised pads on the GM keys (kick on
/// pad 1, rim 2, snare 3, clap 4, low tom 6, closed hat 7, mid tom 10, open hat 11, crash 14),
/// so a pattern sounds right away and any drum pattern lands on the usual drums. The closed and
/// the open hat share a choke group, as in the factory kits.
const STARTER_KIT: &[StarterPad] = &[
    (
        1,
        1,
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
        &[
            ("body", 0.6),
            ("snap", 0.7),
            ("decay", 900.0),
            ("level", -8.0),
        ],
    ),
];

/// The params that give a new drum machine the starter kit.
pub fn starter_kit_params() -> Vec<(String, f32)> {
    let mut out = Vec::new();
    for (pad, module, params) in STARTER_KIT {
        out.push((format!("pad{pad}.module"), f32::from(*module)));
        for (name, value) in *params {
            out.push((format!("pad{pad}.{name}"), *value));
        }
    }
    out
}
