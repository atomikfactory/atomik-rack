//! The skins, one module per device: its palettes and theme tokens, its panel styles and
//! its pictures. The shared toolkit is in [`crate::skin`] (tokens and parts) and `skin_paint`
//! (painters and materials).

use crate::skin::{Look, SkinId};

pub(crate) mod auto_filter;
pub(crate) mod bass_amp;
pub(crate) mod character;
pub(crate) mod clipper;
pub(crate) mod compressor;
pub(crate) mod convolver;
pub(crate) mod crusher;
pub(crate) mod de_esser;
pub(crate) mod distortion;
pub(crate) mod drum_machine;
pub(crate) mod dual_layer;
pub(crate) mod duck;
pub(crate) mod dynamic_eq;
pub(crate) mod dynamics;
pub(crate) mod echo;
pub(crate) mod ensemble;
pub(crate) mod env_filter;
pub(crate) mod eq;
pub(crate) mod fm;
pub(crate) mod fm6;
pub(crate) mod gain_tool;
pub(crate) mod gate;
pub(crate) mod gated_filter;
pub(crate) mod graintable;
pub(crate) mod granular;
pub(crate) mod guitar_amp;
pub(crate) mod headphone_correction;
pub(crate) mod loop_slicer;
pub(crate) mod loudness_meter;
pub(crate) mod mastering;
pub(crate) mod modulation;
pub(crate) mod mono_bass;
pub(crate) mod organ;
pub(crate) mod phase_meter;
pub(crate) mod physical;
pub(crate) mod pitch_correction;
pub(crate) mod pitch_shifter;
pub(crate) mod plucked;
pub(crate) mod poly_synth;
pub(crate) mod reverb;
pub(crate) mod rotary_speaker;
pub(crate) mod sampler;
pub(crate) mod saturation;
pub(crate) mod semi_modular;
pub(crate) mod space_reverb;
pub(crate) mod spectrum;
pub(crate) mod stereo_delay;
pub(crate) mod stereo_tool;
pub(crate) mod tonal_balance;
pub(crate) mod transient_shaper;
pub(crate) mod tuner;
pub(crate) mod vocoder;
pub(crate) mod wavetable;

/// The look of `skin` on a device of `type_id`.
pub(crate) fn look(skin: SkinId, type_id: &str) -> Option<Look> {
    let look: fn(SkinId) -> Option<Look> = match type_id {
        auto_filter::TYPE => auto_filter::look,
        bass_amp::TYPE => bass_amp::look,
        character::TYPE => character::look,
        clipper::TYPE => clipper::look,
        compressor::TYPE => compressor::look,
        convolver::TYPE => convolver::look,
        crusher::TYPE => crusher::look,
        de_esser::TYPE => de_esser::look,
        distortion::TYPE => distortion::look,
        drum_machine::TYPE => drum_machine::look,
        dual_layer::TYPE => dual_layer::look,
        duck::TYPE => duck::look,
        dynamic_eq::TYPE => dynamic_eq::look,
        dynamics::TYPE => dynamics::look,
        echo::TYPE => echo::look,
        ensemble::TYPE => ensemble::look,
        env_filter::TYPE => env_filter::look,
        eq::TYPE => eq::look,
        fm::TYPE => fm::look,
        fm6::TYPE => fm6::look,
        gain_tool::TYPE => gain_tool::look,
        gate::TYPE => gate::look,
        gated_filter::TYPE => gated_filter::look,
        graintable::TYPE => graintable::look,
        granular::TYPE => granular::look,
        guitar_amp::TYPE => guitar_amp::look,
        headphone_correction::TYPE => headphone_correction::look,
        loop_slicer::TYPE => loop_slicer::look,
        loudness_meter::TYPE => loudness_meter::look,
        mastering::TYPE => mastering::look,
        modulation::TYPE => modulation::look,
        mono_bass::TYPE => mono_bass::look,
        organ::TYPE => organ::look,
        phase_meter::TYPE => phase_meter::look,
        physical::TYPE => physical::look,
        pitch_correction::TYPE => pitch_correction::look,
        pitch_shifter::TYPE => pitch_shifter::look,
        plucked::TYPE => plucked::look,
        poly_synth::TYPE => poly_synth::look,
        reverb::TYPE => reverb::look,
        rotary_speaker::TYPE => rotary_speaker::look,
        sampler::TYPE => sampler::look,
        saturation::TYPE => saturation::look,
        semi_modular::TYPE => semi_modular::look,
        space_reverb::TYPE => space_reverb::look,
        spectrum::TYPE => spectrum::look,
        stereo_delay::TYPE => stereo_delay::look,
        stereo_tool::TYPE => stereo_tool::look,
        tonal_balance::TYPE => tonal_balance::look,
        transient_shaper::TYPE => transient_shaper::look,
        tuner::TYPE => tuner::look,
        vocoder::TYPE => vocoder::look,
        wavetable::TYPE => wavetable::look,
        _ => return None,
    };
    look(skin)
}
