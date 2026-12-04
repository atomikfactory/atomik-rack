//! The live view of the Graintable's panel in the app core.
//!
//! A slot that reads the live input draws the peaks of its recent audio in the panel's position
//! view. The device writes them (one per `atomik_devices::graintable::LIVE_BIN_MS`) into its scope
//! tap, but only while the tap is live, so this feed switches the tap on while it is wanted and off
//! again when it is not: wanted means a slot uses the live source and, in the windowed app
//! ([`AppCore::set_analyse_only_shown`]), the panel is on screen
//! ([`atomik_ui::RackView::is_panel_visible`]). A hidden panel, or a device that reads only its
//! sample or a table, therefore costs the audio thread one relaxed load per batch and the UI
//! thread nothing: no tap read, no copy. The tap's ring is made on this thread when it is first
//! switched on (see `atomik_device_sdk::ScopeTap`); the audio thread allocates nothing.
//!
//! Once a frame the feed reads the newest bins of every wanted tap and hands them to the rack
//! view ([`atomik_ui::RackView::set_graintable_live`]); a tap whose write position did not move
//! since the last read (a stopped engine, a frozen input) is skipped, so the panel keeps what it
//! last showed. The peaks of the sample are not read here: the panel draws them from the pool's
//! peak pyramids the app already feeds every panel that draws a waveform.

use super::*;
use atomik_devices::graintable::{DESCRIPTOR, LIVE_BINS};

/// The engine numbers that read a source (`grain`, `spectral`, `pitch sync`).
const SOURCE_ENGINES: [f32; 3] = [1.0, 3.0, 4.0];

/// The Graintable devices of the rack and what the feed told their taps.
#[derive(Default)]
pub(super) struct GrainViews {
    devices: Vec<DeviceKey>,
    /// The live flag as the engine has it: the device's engine id and the value (absent: off).
    live: BTreeMap<DeviceKey, (DeviceInstanceId, bool)>,
    /// The write position of each tap at the last read.
    heads: BTreeMap<DeviceKey, u64>,
    left: Vec<f32>,
    right: Vec<f32>,
}

impl GrainViews {
    /// Sets the devices of the new expansion and forgets what was sent to the ones that left.
    pub(super) fn set_devices(&mut self, expanded: &ExpandedRack) {
        self.devices = expanded
            .devices
            .iter()
            .filter(|d| !d.frozen && d.type_id == DESCRIPTOR.type_id)
            .map(|d| d.key.clone())
            .collect();
        let devices = &self.devices;
        self.live.retain(|k, _| devices.contains(k));
        self.heads.retain(|k, _| devices.contains(k));
    }

    /// A new engine: every tap is new and off.
    pub(super) fn restart(&mut self) {
        self.live.clear();
        self.heads.clear();
    }

    /// The Graintable devices (flat keys).
    pub(super) fn devices(&self) -> &[DeviceKey] {
        &self.devices
    }
}

/// Whether a slot of the device reads the live input.
fn reads_live(dev: &RackDevice, desc: &DeviceDescriptor) -> bool {
    let get = |key: &str| {
        desc.params
            .iter()
            .find(|p| p.key == key)
            .map_or(0.0, |p| atomik_ui::widget::current_value(dev, p))
    };
    ["slot_a", "slot_b"].iter().any(|slot| {
        SOURCE_ENGINES.contains(&get(&format!("{slot}.engine")).round())
            && get(&format!("{slot}.source")).round() >= 1.0
    })
}

impl<S: EngineSink> AppCore<S> {
    /// Switches the live peaks of the Graintable taps on or off and feeds the rack view with what
    /// they hold (module docs); once per frame from [`Self::frame`]. Allocation-free once the
    /// scratch buffers are sized.
    pub(super) fn feed_graintable_views(&mut self) {
        if self.grain_views.devices.is_empty() {
            return;
        }
        let mut state = std::mem::take(&mut self.grain_views);
        state.left.resize(LIVE_BINS, 0.0);
        state.right.resize(LIVE_BINS, 0.0);
        for key in &state.devices {
            let Some(id) = self.ids.get(key).copied() else {
                continue;
            };
            let wants = self.doc().resolve(key).is_some_and(|dev| {
                self.registry
                    .descriptor(&dev.type_id)
                    .is_some_and(|desc| reads_live(dev, desc))
            }) && (!self.analyse_only_shown() || self.view.is_panel_visible(key));
            let sent = state
                .live
                .get(key)
                .filter(|(sent_id, _)| *sent_id == id)
                .is_some_and(|(_, v)| *v);
            if sent != wants && self.sink.set_device_scope_live(id, wants) {
                state.live.insert(key.clone(), (id, wants));
                // A tap switched on starts a new history.
                state.heads.remove(key);
            }
            if !wants {
                continue;
            }
            let Some((n, head)) =
                self.sink
                    .read_device_scope(id, &mut state.left, &mut state.right)
            else {
                continue;
            };
            if state.heads.get(key) == Some(&head) {
                continue;
            }
            state.heads.insert(key.clone(), head);
            self.view.set_graintable_live(key, &state.left[..n]);
        }
        self.grain_views = state;
    }

    /// Whether the live peaks of the Graintable at `key` are being written (its tap was switched
    /// on and not off again).
    pub fn graintable_live_on(&self, key: &DeviceKey) -> bool {
        let Some(id) = self.ids.get(key) else {
            return false;
        };
        self.grain_views
            .live
            .get(key)
            .is_some_and(|(sent_id, on)| sent_id == id && *on)
    }

    /// The Graintable devices of the rack (flat keys).
    pub fn graintable_devices(&self) -> &[DeviceKey] {
        self.grain_views.devices()
    }
}
