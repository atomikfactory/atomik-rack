//! One line about what a built-in device does, for the browser rows (instead of the type id a
//! developer reads). The lines are short, plain English; each has a French translation in the
//! catalogue (`locales/fr.txt`, keyed by the English line).

/// The one-line description of the device `type_id`, `None` for a device without one (the row then
/// shows no second line, never the type id).
pub fn blurb(type_id: &str) -> Option<&'static str> {
    Some(match type_id {
        "atomik.poly-synth" => "Classic 16-voice synth: oscillators, filter, envelopes",
        "atomik.dual-layer" => "Two poly synth layers played together",
        "atomik.macro-bank" => "Macro knobs that move many parameters at once",
        "atomik.container" => "A box that holds a few devices as one",
        "atomik.mono-bass" => "Fat one-note bass synth",
        "atomik.wavetable-synth" => "Synth that sweeps through wavetables",
        "atomik.fm-synth" => "Four-operator FM synth: bells, keys, basses",
        "atomik.fm6-synth" => "Six-operator FM synth with detailed envelopes",
        "atomik.semi-modular" => "Build a synth from slots of sources and modifiers",
        "atomik.organ" => "Drawbar organ with rotary speaker",
        "atomik.physical" => "Strings, bars and tubes that resonate like real objects",
        "atomik.plucked" => "Plucked strings: guitars, basses, banjos",
        "atomik.sampler" => "Play your own samples across the keyboard",
        "atomik.drum-machine" => "16 pads for drum kits and one-shot samples",
        "atomik.graintable" => "Sample-based synth with two sound engines per voice",
        "atomik.granular" => "Turns a sample into a cloud of tiny grains",
        "atomik.loop-slicer" => "Plays the slices of a loop from the keys",
        "atomik.eq" => "Seven-band parametric equaliser",
        "atomik.dynamic-eq" => "Equaliser whose bands react to the level",
        "atomik.compressor" => "Evens out loud and quiet parts, with sidechain",
        "atomik.dynamics" => "Gate and compressor in one",
        "atomik.gate" => "Silences the signal below a level",
        "atomik.de-esser" => "Tames harsh \"s\" sounds in a voice",
        "atomik.transient-shaper" => "More or less punch and sustain",
        "atomik.clipper" => "Cuts peaks for loudness",
        "atomik.reverb" => "Room, hall and plate reverb",
        "atomik.space-reverb" => "Reverb for big and strange spaces",
        "atomik.convolver" => "Reverb from a recorded space (impulse response)",
        "atomik.echo" => "Echo with colour, wobble and diffusion",
        "atomik.stereo-delay" => "Stereo delay in milliseconds or tempo",
        "atomik.modulation" => "Chorus, flanger and phaser",
        "atomik.ensemble" => "Thick multi-voice chorus",
        "atomik.rotary-speaker" => "Spinning speaker cabinet",
        "atomik.distortion" => "Saturation, waveshaping and bit crushing",
        "atomik.saturation" => "One-knob warm saturation",
        "atomik.crusher" => "Squash, distort and crush for hard sounds",
        "atomik.character" => "Sixteen flavours of colour in one effect",
        "atomik.bass-amp" => "Bass amplifier sound",
        "atomik.guitar-amp" => "Guitar amp with cabinet, chorus, delay and reverb",
        "atomik.auto-filter" => "Filter swept by an LFO and the level",
        "atomik.env-filter" => "Filter swept by an envelope",
        "atomik.gated-filter" => "Three filter bands, each chopped by a gate",
        "atomik.pitch-shifter" => "Moves the pitch up or down by up to an octave",
        "atomik.pitch-correction" => "Tunes a voice or an instrument to a scale",
        "atomik.vocoder" => "Makes an instrument speak with a voice",
        "atomik.duck" => "Sidechain pumping and ducking",
        "atomik.stereo-tool" => "Stereo width, balance, mono and mid/side",
        "atomik.gain-tool" => "Level, polarity and mono for a stereo signal",
        "atomik.mastering" => "Multiband compression, width and a limiter",
        "atomik.headphone-correction" => "Corrects the sound of your headphones",
        "atomik.feedback" => "Sends audio back on itself, safely",
        "atomik.line-mixer" => "Mixes six stereo lines into one",
        "atomik.spectrum" => "Shows the frequencies of the sound",
        "atomik.phase-meter" => "Shows stereo phase and level",
        "atomik.loudness-meter" => "Measures loudness against a target",
        "atomik.tonal-balance" => "Shows the tonal balance of the mix",
        "atomik.tuner" => "Chromatic tuner",
        "atomik.midi-out" => "Plays an outside synth over MIDI",
        "atomik.arpeggiator" => "Turns held keys into a rhythmic figure",
        "atomik.chord-wheel" => "Plays a chord progression from eight slots",
        "atomik.key-chord" => "Keeps notes in a scale and plays chords from one key",
        "atomik.note-delay" => "Plays every note a little later",
        "atomik.note-filter" => "Transposes notes and filters which ones pass",
        "atomik.note-repeater" => "Repeats each note like an echo",
        "atomik.step-sequencer" => "Plays a pattern of notes in time",
        "atomik.drum-generator" => "Plays drum patterns that vary as they go",
        "atomik.cv-sequencer" => "Notes plus two rows of control voltages",
        "atomik.mod-source" => "Two LFOs and an envelope to move knobs",
        "atomik.cv-math" => "Adds, multiplies and combines two control signals",
        "atomik.cv-quantizer" => "Snaps a pitch signal to the notes of a scale",
        "atomik.envelope-follower" => "Turns the level of a sound into a control signal",
        "atomik.sample-hold" => "Samples a control signal and holds it",
        "atomik.slew-limiter" => "Smooths how fast a control signal can change",
        "atomik.gate-processor" => "Turns gates into triggers, and divides or delays them",
        "atomik.spider-audio" => "Merges and splits audio cables",
        "atomik.spider-cv" => "Merges and splits control cables",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const KNOWN: &[&str] = &[
        "atomik.poly-synth",
        "atomik.drum-machine",
        "atomik.reverb",
        "atomik.cv-math",
        "atomik.spider-cv",
    ];

    #[test]
    fn a_known_device_has_a_short_plain_line_and_an_unknown_one_none() {
        for id in KNOWN {
            let line = blurb(id).unwrap_or_else(|| panic!("{id} has no line"));
            assert!(line.chars().count() <= 60, "{id}: {line}");
            assert!(!line.contains("atomik."), "{id}: {line}");
        }
        assert_eq!(blurb("clap.some-plugin"), None);
    }
}
