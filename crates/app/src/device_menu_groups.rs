//! How the device types of the Create and Replace Device submenus are grouped by purpose: one
//! table per family, keyed by type id. A family with no table is listed flat, by name.

/// One group of a family: its heading and its type ids, the most used first.
pub struct MenuGroup {
    /// The heading of the group, in English.
    pub label: &'static str,
    /// The type ids, in the order they are listed.
    pub types: &'static [&'static str],
}

/// The instrument groups, listed under headings in one panel.
pub const INSTRUMENT_GROUPS: &[MenuGroup] = &[
    MenuGroup {
        label: "Synths",
        types: &[
            "atomik.poly-synth",
            "atomik.mono-bass",
            "atomik.dual-layer",
            "atomik.semi-modular",
            "atomik.wavetable-synth",
            "atomik.fm-synth",
            "atomik.fm6-synth",
        ],
    },
    MenuGroup {
        label: "Samplers and Drums",
        types: &[
            "atomik.drum-machine",
            "atomik.sampler",
            "atomik.loop-slicer",
            "atomik.granular",
            "atomik.graintable",
        ],
    },
    MenuGroup {
        label: "Keys and Strings",
        types: &["atomik.organ", "atomik.plucked", "atomik.physical"],
    },
];

/// The effect groups, each a submenu.
pub const EFFECT_GROUPS: &[MenuGroup] = &[
    MenuGroup {
        label: "Dynamics",
        types: &[
            "atomik.compressor",
            "atomik.gate",
            "atomik.dynamics",
            "atomik.de-esser",
            "atomik.transient-shaper",
            "atomik.clipper",
            "atomik.duck",
        ],
    },
    MenuGroup {
        label: "EQ and Filters",
        types: &[
            "atomik.eq",
            "atomik.dynamic-eq",
            "atomik.auto-filter",
            "atomik.env-filter",
            "atomik.gated-filter",
        ],
    },
    MenuGroup {
        label: "Reverb and Delay",
        types: &[
            "atomik.reverb",
            "atomik.stereo-delay",
            "atomik.echo",
            "atomik.space-reverb",
            "atomik.convolver",
        ],
    },
    MenuGroup {
        label: "Modulation and Pitch",
        types: &[
            "atomik.modulation",
            "atomik.ensemble",
            "atomik.rotary-speaker",
            "atomik.pitch-correction",
            "atomik.pitch-shifter",
            "atomik.vocoder",
        ],
    },
    MenuGroup {
        label: "Distortion and Amps",
        types: &[
            "atomik.saturation",
            "atomik.distortion",
            "atomik.guitar-amp",
            "atomik.bass-amp",
            "atomik.character",
            "atomik.crusher",
        ],
    },
    MenuGroup {
        label: "Stereo and Mastering",
        types: &["atomik.stereo-tool", "atomik.mastering"],
    },
    MenuGroup {
        label: "Meters and Tools",
        types: &[
            "atomik.spectrum",
            "atomik.loudness-meter",
            "atomik.tuner",
            "atomik.gain-tool",
            "atomik.phase-meter",
            "atomik.tonal-balance",
            "atomik.headphone-correction",
        ],
    },
];

/// A device type as a menu lists it: type id and name.
type Type = (&'static str, &'static str);

/// `types` sorted into the groups of `table`, in the table's order, empty groups left out; the
/// second list is what no group names, in the order given.
pub fn split(table: &[MenuGroup], types: &[Type]) -> (Vec<(&'static str, Vec<Type>)>, Vec<Type>) {
    let groups = table
        .iter()
        .filter_map(|g| {
            let found: Vec<Type> = g
                .types
                .iter()
                .filter_map(|id| types.iter().find(|t| t.0 == *id).copied())
                .collect();
            (!found.is_empty()).then_some((g.label, found))
        })
        .collect();
    let rest = types
        .iter()
        .filter(|t| !table.iter().any(|g| g.types.contains(&t.0)))
        .copied()
        .collect();
    (groups, rest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use atomik_ui::browser::device_groups;

    #[test]
    fn every_offered_instrument_and_effect_is_in_exactly_one_group() {
        let registry = crate::app_core::default_registry();
        let families = device_groups(&registry, |_| true);
        for (name, table) in [
            ("Instruments", INSTRUMENT_GROUPS),
            ("Effects", EFFECT_GROUPS),
        ] {
            let family = families.iter().find(|f| f.name == name).expect("family");
            let (groups, rest) = split(table, &family.types);
            assert!(rest.is_empty(), "{name} in no group: {rest:?}");
            let listed: usize = groups.iter().map(|g| g.1.len()).sum();
            assert_eq!(listed, family.types.len(), "{name}");
            let named: usize = table.iter().map(|g| g.types.len()).sum();
            assert_eq!(named, listed, "{name}: a stale or doubled id in the table");
        }
    }

    #[test]
    fn an_unknown_type_is_left_over_and_empty_groups_are_dropped() {
        let types = [("atomik.zzz", "Zzz"), ("atomik.organ", "Organ")];
        let (groups, rest) = split(INSTRUMENT_GROUPS, &types);
        assert_eq!(groups, [("Keys and Strings", vec![types[1]])]);
        assert_eq!(rest, [types[0]]);
    }
}
