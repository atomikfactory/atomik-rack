//! The skins, one module per instrument: its palettes and theme tokens, its panel styles and
//! its pictures. The shared toolkit is in [`crate::skin`] (tokens and parts) and `skin_paint`
//! (painters and materials).

use crate::skin::{Look, SkinId};

pub(crate) mod drum_machine;
pub(crate) mod dual_layer;
pub(crate) mod fm;
pub(crate) mod fm6;
pub(crate) mod graintable;
pub(crate) mod granular;
pub(crate) mod loop_slicer;
pub(crate) mod mono_bass;
pub(crate) mod organ;
pub(crate) mod physical;
pub(crate) mod plucked;
pub(crate) mod poly_synth;
pub(crate) mod sampler;
pub(crate) mod semi_modular;
pub(crate) mod wavetable;

/// The look of `skin` on a device of `type_id`.
pub(crate) fn look(skin: SkinId, type_id: &str) -> Option<Look> {
    let look: fn(SkinId) -> Option<Look> = match type_id {
        drum_machine::TYPE => drum_machine::look,
        dual_layer::TYPE => dual_layer::look,
        fm::TYPE => fm::look,
        fm6::TYPE => fm6::look,
        graintable::TYPE => graintable::look,
        granular::TYPE => granular::look,
        loop_slicer::TYPE => loop_slicer::look,
        mono_bass::TYPE => mono_bass::look,
        organ::TYPE => organ::look,
        physical::TYPE => physical::look,
        plucked::TYPE => plucked::look,
        poly_synth::TYPE => poly_synth::look,
        sampler::TYPE => sampler::look,
        semi_modular::TYPE => semi_modular::look,
        wavetable::TYPE => wavetable::look,
        _ => return None,
    };
    look(skin)
}
