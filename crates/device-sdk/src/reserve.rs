//! Memory a device asks for later, made off the audio thread.
//!
//! A device allocates only in [`Device::prepare`], yet some of its memory depends on what the
//! user does afterwards: a channel strip's `latency.adjust` needs a delay line as long as the
//! adjust, a convolution reverb needs partitions as many as its impulse response has. Holding
//! the maximum for every instance up front costs memory nobody uses, so a device can instead
//! start small and describe its needs through a [`Reserver`]:
//!
//! * [`Device::reserver`] (non-RT) hands out the reserver once, when the device is inserted. It
//!   remembers what the device already holds and is owned by the control side.
//! * Before a param change or a sample map that needs more memory, the control side asks the
//!   reserver ([`Reserver::for_param`], [`Reserver::for_samples`]), which allocates it on that
//!   (non-RT) thread and answers a [`Spare`].
//! * The spare travels to the audio thread ahead of the change it serves, in queue order;
//!   [`Device::install_spare`] swaps it in without allocating and answers the spare it replaces
//!   (or the one it did not need), which goes back to the control side to be dropped there.
//!
//! A device that is still in the control side's hands ([`reserve_param`], [`reserve_samples`],
//! [`apply_param`]) takes the spare directly. A param or a map that reaches a device without
//! its spare is never an error: the device keeps working within the memory it has (it clamps).

use crate::{Device, SampleMapRef};
use atomik_core::ParamId;
use std::any::Any;

/// Memory made off the audio thread, on its way to a device. The device that asked for it
/// knows the type inside ([`Spare::get_mut`]); the audio thread swaps contents with it, so the
/// box itself is never allocated or freed there.
pub struct Spare(Box<dyn Any + Send>);

impl Spare {
    /// Wraps `value`. Non-RT.
    pub fn new<T: Any + Send>(value: T) -> Self {
        Self(Box::new(value))
    }

    /// The wrapped value, if it is a `T`.
    pub fn get_mut<T: Any + Send>(&mut self) -> Option<&mut T> {
        self.0.downcast_mut::<T>()
    }
}

impl std::fmt::Debug for Spare {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Spare(..)")
    }
}

/// What a device asks of the control side before a change that needs more memory. Non-RT: it
/// runs on the thread that sends the change.
pub trait Reserver: Send {
    /// The memory param `id` needs to take `plain` (already clamped), or `None` when the device
    /// holds enough. Called before every change of the param, so it remembers what it asked.
    fn for_param(&mut self, _id: ParamId, _plain: f32) -> Option<Spare> {
        None
    }

    /// The memory the sample map `map` (or no map) needs, or `None` when the device holds enough.
    fn for_samples(&mut self, _map: Option<&SampleMapRef>) -> Option<Spare> {
        None
    }
}

/// Gives `device`, which is not on the audio thread, the memory `plain` of param `id` needs.
/// Call it before [`Device::set_param`].
pub fn reserve_param(device: &mut dyn Device, id: ParamId, plain: f32) {
    let spare = device
        .reserver()
        .and_then(|mut reserver| reserver.for_param(id, plain));
    if let Some(spare) = spare {
        drop(device.install_spare(spare));
    }
}

/// Gives `device`, which is not on the audio thread, the memory the sample map `map` needs.
/// Call it before [`Device::swap_samples`].
pub fn reserve_samples(device: &mut dyn Device, map: Option<&SampleMapRef>) {
    let spare = device
        .reserver()
        .and_then(|mut reserver| reserver.for_samples(map));
    if let Some(spare) = spare {
        drop(device.install_spare(spare));
    }
}

/// [`reserve_param`] then [`Device::set_param`]: how a device that is not on the audio thread
/// takes a param.
pub fn apply_param(device: &mut dyn Device, id: ParamId, plain: f32) {
    reserve_param(device, id, plain);
    device.set_param(id, plain);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spare_hands_out_its_contents_by_type_only() {
        let mut spare = Spare::new(vec![1u32, 2, 3]);
        assert!(spare.get_mut::<String>().is_none());
        spare.get_mut::<Vec<u32>>().unwrap().push(4);
        assert_eq!(spare.get_mut::<Vec<u32>>().unwrap(), &[1, 2, 3, 4]);
        // The audio thread swaps contents, so the box is reused.
        let mut other = vec![9u32];
        std::mem::swap(spare.get_mut::<Vec<u32>>().unwrap(), &mut other);
        assert_eq!(other, [1, 2, 3, 4]);
        assert_eq!(format!("{spare:?}"), "Spare(..)");
    }

    #[test]
    fn a_reserver_asks_for_nothing_by_default() {
        struct None_;
        impl Reserver for None_ {}
        let mut r = None_;
        assert!(r.for_param(ParamId(0), 1.0).is_none());
        assert!(r.for_samples(None).is_none());
    }
}
