//! Which channels of the audio interface are switched off.
//!
//! A project can switch single host inputs and outputs off: a switched-off input reads silence
//! and a switched-off output sends silence, and a stream is not opened for the channels after the
//! last one that is on. Channels are numbered from 1, like the `in_k` and `out_k` sockets; a
//! channel is one bit of a mask, so the interface's 64 channels fit one `u64` per direction.

/// The most channels a direction of the audio interface has.
pub const MAX_INTERFACE_CHANNELS: u16 = 64;

/// The switched-off channels of the audio interface: a set bit is a channel that is off (bit 0 is
/// channel 1). The default switches nothing off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ChannelsOff {
    /// The host inputs that are off.
    pub inputs: u64,
    /// The host outputs that are off.
    pub outputs: u64,
}

impl ChannelsOff {
    /// Every channel on.
    pub const NONE: Self = Self {
        inputs: 0,
        outputs: 0,
    };

    /// Whether no channel is off.
    pub const fn is_none(self) -> bool {
        self.inputs == 0 && self.outputs == 0
    }

    /// Whether host input `channel` (from 1) is off. A channel outside 1..=64 is not.
    pub const fn input_off(self, channel: u16) -> bool {
        bit(self.inputs, channel)
    }

    /// Whether host output `channel` (from 1) is off. A channel outside 1..=64 is not.
    pub const fn output_off(self, channel: u16) -> bool {
        bit(self.outputs, channel)
    }

    /// The mask of one direction with `channel` (from 1) set off or on again; a channel outside
    /// 1..=64 leaves it as it is.
    pub const fn with(mask: u64, channel: u16, off: bool) -> u64 {
        if channel == 0 || channel > MAX_INTERFACE_CHANNELS {
            return mask;
        }
        let b = 1u64 << (channel - 1);
        if off { mask | b } else { mask & !b }
    }

    /// How many host inputs a stream needs for a document with `count` inputs: up to the last one
    /// that is on, 0 when none is.
    pub const fn host_inputs(self, count: u16) -> u16 {
        last_on(self.inputs, count)
    }

    /// How many host outputs a stream needs for a document with `count` outputs: up to the last
    /// one that is on, at least one (a stream has no fewer) while the document has any.
    pub const fn host_outputs(self, count: u16) -> u16 {
        let n = last_on(self.outputs, count);
        if n == 0 && count > 0 { 1 } else { n }
    }

    /// The channels (from 1) a direction's mask switches off, in order.
    pub fn list(mask: u64) -> Vec<u16> {
        (1..=MAX_INTERFACE_CHANNELS)
            .filter(|c| bit(mask, *c))
            .collect()
    }
}

const fn bit(mask: u64, channel: u16) -> bool {
    channel >= 1 && channel <= MAX_INTERFACE_CHANNELS && mask & (1u64 << (channel - 1)) != 0
}

const fn last_on(mask: u64, count: u16) -> u16 {
    let mut n = count;
    while n > 0 && bit(mask, n) {
        n -= 1;
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_channel_is_one_bit_from_one() {
        let m = ChannelsOff {
            inputs: ChannelsOff::with(0, 3, true),
            outputs: ChannelsOff::with(0, 64, true),
        };
        assert!(m.input_off(3) && !m.input_off(2) && !m.input_off(4));
        assert!(m.output_off(64) && !m.output_off(63));
        assert!(!m.input_off(0) && !m.input_off(65));
        assert_eq!(ChannelsOff::with(m.inputs, 3, false), 0);
        assert_eq!(ChannelsOff::with(5, 0, true), 5, "channel 0 does not exist");
        assert_eq!(ChannelsOff::with(5, 65, true), 5);
        assert_eq!(ChannelsOff::list(0b1010), [2, 4]);
        assert!(ChannelsOff::NONE.is_none() && !m.is_none());
    }

    #[test]
    fn a_stream_is_opened_up_to_the_last_channel_that_is_on() {
        let m = ChannelsOff {
            inputs: 0b1100,
            outputs: 0b1110,
        };
        // Inputs 3 and 4 are off: of four inputs two are needed, of eight six (5 to 8 are on).
        assert_eq!(m.host_inputs(4), 2);
        assert_eq!(m.host_inputs(8), 8);
        assert_eq!(m.host_inputs(0), 0);
        // Outputs 2 to 4 are off: of four outputs one is needed.
        assert_eq!(m.host_outputs(4), 1);
        assert_eq!(m.host_outputs(2), 1);
        // Every output off still leaves one, every input off leaves none.
        let all = ChannelsOff {
            inputs: u64::MAX,
            outputs: u64::MAX,
        };
        assert_eq!((all.host_inputs(64), all.host_outputs(64)), (0, 1));
        assert_eq!(ChannelsOff::NONE.host_outputs(2), 2);
        assert_eq!(ChannelsOff::NONE.host_inputs(2), 2);
    }
}
