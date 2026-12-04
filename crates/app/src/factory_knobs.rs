//! Factory knob pages: the order in which a control surface's knobs reach the parameters of a
//! built-in device.
//!
//! The knobs of a surface drive the parameters of the device it follows, eight at a time (a
//! page). Without help the order is the one the device lists its parameters in, which starts
//! with oscillator waves and octaves on a synth. A device type that has a factory mapping puts
//! the parameters that matter most first, so the first page is the one to reach for: the
//! cutoff, the resonance, the envelope, the level. The rest follow in the device's own order.
//! A device type with no factory mapping keeps its own order. Keys the device does not have are
//! skipped, so a mapping never breaks when a device changes.

use atomik_core::ParamDescriptor;

/// The parameters of a built-in device type to put first, most useful first.
pub fn factory_order(type_id: &str) -> &'static [&'static str] {
    match type_id {
        "atomik.poly-synth" => &[
            "filter.cutoff",
            "filter.resonance",
            "filter.env_amount",
            "osc.mix",
            "env.amp.attack",
            "env.amp.release",
            "chorus.mix",
            "master.level",
            "env.amp.decay",
            "env.amp.sustain",
            "lfo.rate",
            "lfo.to_cutoff",
            "glide",
            "delay.mix",
            "delay.time",
            "delay.feedback",
        ],
        "atomik.compressor" => &[
            "threshold",
            "ratio",
            "attack",
            "release",
            "makeup",
            "mix",
            "knee",
            "lookahead",
        ],
        "atomik.reverb" => &[
            "mix", "decay", "size", "predelay", "damping", "lowcut", "width", "early",
        ],
        "atomik.echo" => &[
            "time.ms",
            "feedback",
            "mix",
            "color.drive",
            "color.low",
            "color.high",
            "wobble.depth",
            "ping_pong",
        ],
        "atomik.stereo-delay" => &[
            "time.ms",
            "feedback",
            "mix",
            "ping_pong",
            "time.mode",
            "time.sync",
        ],
        "atomik.distortion" => &[
            "drive",
            "tone",
            "output",
            "mix",
            "bias",
            "curve",
            "crush.bits",
            "crush.rate",
        ],
        _ => &[],
    }
}

/// `params` (the ones the knobs may reach, in the device's order) with the factory parameters of
/// `type_id` first, in the factory order, and the others after them in their own order.
pub fn ordered<'a>(
    type_id: &str,
    params: impl Iterator<Item = &'a ParamDescriptor>,
) -> Vec<&'a ParamDescriptor> {
    let all: Vec<&ParamDescriptor> = params.collect();
    let first = factory_order(type_id);
    if first.is_empty() {
        return all;
    }
    let mut out: Vec<&ParamDescriptor> = first
        .iter()
        .filter_map(|key| all.iter().copied().find(|p| p.key == *key))
        .collect();
    out.extend(all.iter().copied().filter(|p| !first.contains(&p.key)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_factory_page_puts_the_useful_parameters_first_and_keeps_the_rest() {
        let registry = crate::app_core::default_registry();
        let desc = registry.get("atomik.poly-synth").unwrap().descriptor;
        let all: Vec<&str> = desc.params.iter().map(|p| p.key).collect();
        let ordered: Vec<&str> = ordered("atomik.poly-synth", desc.params.iter())
            .iter()
            .map(|p| p.key)
            .collect();
        assert_eq!(ordered.len(), all.len(), "nothing is lost");
        assert_eq!(ordered[0], "filter.cutoff");
        assert_eq!(ordered[1], "filter.resonance");
        let mut a = all.clone();
        let mut b = ordered.clone();
        a.sort_unstable();
        b.sort_unstable();
        assert_eq!(a, b);
    }

    #[test]
    fn every_factory_key_is_a_parameter_of_its_device() {
        let registry = crate::app_core::default_registry();
        for id in [
            "atomik.poly-synth",
            "atomik.compressor",
            "atomik.reverb",
            "atomik.echo",
            "atomik.stereo-delay",
            "atomik.distortion",
        ] {
            let desc = registry.get(id).unwrap().descriptor;
            for key in factory_order(id) {
                assert!(desc.param_by_key(key).is_some(), "{id} has no {key}");
            }
        }
    }

    #[test]
    fn a_device_with_no_factory_page_keeps_its_own_order() {
        let registry = crate::app_core::default_registry();
        let desc = registry.get("atomik.eq").unwrap().descriptor;
        let same: Vec<&str> = ordered("atomik.eq", desc.params.iter())
            .iter()
            .map(|p| p.key)
            .collect();
        let own: Vec<&str> = desc.params.iter().map(|p| p.key).collect();
        assert_eq!(same, own);
    }
}
