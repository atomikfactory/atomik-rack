//! `Command::ConvertSampleRate`: moves a project to another sample rate in one undo step.
//!
//! The audio itself is converted by the app (it owns the files): every asset the song uses is
//! resampled and registered as a new pool asset first. This plan then switches the document
//! rate and points every clip, take, frozen render and zone at the converted asset, scaling
//! every position that counts source or clip frames by the rate ratio. Positions in ticks
//! (clip starts and lengths, comps) do not change, so the arrangement stays where it is.

use crate::container::join;
use crate::history::Edit;
use crate::song::{AudioClipContent, ClipContent, Track};
use crate::{
    AssetMeta, ClipSnapshot, DeviceKey, DeviceSnapshot, ModelError, RackDevice, RackDoc,
    SAMPLE_RATES, TakeSnapshot, ZoneDoc, zones,
};
use std::collections::BTreeMap;

/// `x * to / from`, rounded to the nearest frame.
pub(crate) fn scale(x: u64, to: u32, from: u32) -> u64 {
    let (to, from) = (u128::from(to), u128::from(from.max(1)));
    ((u128::from(x) * to + from / 2) / from).min(u128::from(u64::MAX)) as u64
}

struct Ctx<'a> {
    /// The pool the old and the converted assets are looked up in.
    assets: &'a BTreeMap<String, AssetMeta>,
    rate: u32,
    map: BTreeMap<&'a str, &'a str>,
    /// An asset the pool does not know and no copy replaces is left as it is (a snapshot may
    /// name audio its pool entries do not list, a frozen render for one); a document names only
    /// assets it holds.
    lenient: bool,
}

impl Ctx<'_> {
    /// The asset a reference becomes and its source rate: the converted asset when mapped,
    /// the asset itself when it already has the new rate.
    fn target(&self, asset: &str) -> Result<Option<(String, u64, u32)>, ModelError> {
        let Some(old) = self.assets.get(asset) else {
            return if self.lenient && !self.map.contains_key(asset) {
                Ok(None)
            } else {
                Err(ModelError::MissingAsset(asset.to_owned()))
            };
        };
        match self.map.get(asset) {
            Some(to) => {
                let new = self
                    .assets
                    .get(*to)
                    .ok_or_else(|| ModelError::MissingAsset((*to).to_owned()))?;
                if new.sample_rate != self.rate || new.channels != old.channels {
                    return Err(ModelError::BadSong(format!(
                        "converted asset {to} must have {} channels at {} Hz",
                        old.channels, self.rate
                    )));
                }
                Ok(Some(((*to).to_owned(), new.frames, old.sample_rate)))
            }
            None if old.sample_rate == self.rate => {
                Ok(Some((asset.to_owned(), old.frames, self.rate)))
            }
            None => Err(ModelError::BadSong(format!(
                "asset {asset} is used but has no converted asset at {} Hz",
                self.rate
            ))),
        }
    }

    fn audio(&self, a: &AudioClipContent) -> Result<AudioClipContent, ModelError> {
        let Some((to, frames, from_rate)) = self.target(&a.asset)? else {
            return Ok(a.clone());
        };
        let s = |x: u64| scale(x, self.rate, from_rate);
        let mut n = a.clone();
        n.asset = to;
        n.source_offset = s(a.source_offset).min(frames);
        n.fade_in = s(a.fade_in);
        n.fade_out = s(a.fade_out);
        let mut last: Option<u64> = None;
        for p in &mut n.envelope {
            // Strictly increasing stays so when two points land on one frame.
            let f = s(p.frame).max(last.map_or(0, |l| l + 1));
            p.frame = f;
            last = Some(f);
        }
        let mut last: Option<u64> = None;
        for m in &mut n.warp.markers {
            let f = s(m.source).max(last.map_or(0, |l| l + 1));
            m.source = f;
            last = Some(f);
        }
        Ok(n)
    }

    fn zone(&self, z: &ZoneDoc) -> Result<ZoneDoc, ModelError> {
        let Some((to, frames, from_rate)) = self.target(&z.asset)? else {
            return Ok(z.clone());
        };
        let s = |x: u64| scale(x, self.rate, from_rate);
        let mut n = z.clone();
        n.asset = to;
        n.end = s(z.end).min(frames);
        n.start = s(z.start).min(n.end.saturating_sub(1));
        n.loop_end = s(z.loop_end).min(frames);
        n.loop_start = s(z.loop_start).min(n.loop_end.saturating_sub(1));
        n.crossfade = s(z.crossfade);
        Ok(n)
    }

    fn clip(&self, c: &crate::song::Clip) -> Result<Option<crate::song::Clip>, ModelError> {
        let ClipContent::Audio(a) = &c.content else {
            return Ok(None);
        };
        let mut new = c.clone();
        new.content = ClipContent::Audio(self.audio(a)?);
        Ok(Some(new))
    }

    fn zone_edits(
        &self,
        devices: &[RackDevice],
        parent: Option<&DeviceKey>,
        out: &mut Vec<Edit>,
    ) -> Result<(), ModelError> {
        for d in devices {
            let path = join(parent, &d.key);
            if !d.zones.is_empty() {
                let new = d
                    .zones
                    .iter()
                    .map(|z| self.zone(z))
                    .collect::<Result<Vec<_>, _>>()?;
                out.push(Edit::Zones {
                    key: path.clone(),
                    old: d.zones.clone(),
                    new,
                });
            }
            if let Some(inner) = &d.inner {
                self.zone_edits(&inner.devices, Some(&path), out)?;
            }
        }
        Ok(())
    }
}

/// Plans the conversion to `rate`. `assets` pairs each used asset with its converted copy
/// (both in the pool). Fails when a used asset has no copy, a copy has the wrong rate or
/// channel count, or a zone no longer fits.
pub(crate) fn plan(
    doc: &RackDoc,
    rate: u32,
    assets: &[(String, String)],
) -> Result<Edit, ModelError> {
    if !SAMPLE_RATES.contains(&rate) {
        return Err(ModelError::OutOfRange(format!(
            "{rate} Hz is not a supported sample rate"
        )));
    }
    if rate == doc.sample_rate {
        return Err(ModelError::BadSong(format!(
            "the project already runs at {rate} Hz"
        )));
    }
    let mut map = BTreeMap::new();
    for (from, to) in assets {
        if map.insert(from.as_str(), to.as_str()).is_some() {
            return Err(ModelError::BadSong(format!(
                "asset {from} is converted twice"
            )));
        }
    }
    let cx = Ctx {
        assets: &doc.assets,
        rate,
        map,
        lenient: false,
    };
    let mut edits = vec![Edit::SampleRate {
        old: doc.sample_rate,
        new: rate,
    }];
    for track in &doc.song.tracks {
        if let Some(f) = &track.frozen {
            let mut new = f.clone();
            new.audio = cx.audio(&f.audio)?;
            edits.push(Edit::Frozen {
                device: track.device.clone(),
                old: Some(f.clone()),
                new: Some(new),
            });
        }
        for (lane_index, lane) in track.lanes.iter().enumerate() {
            for clip in &lane.clips {
                if let Some(new) = cx.clip(clip)? {
                    edits.push(Edit::Clip {
                        device: track.device.clone(),
                        lane: lane_index,
                        old: Some(clip.clone()),
                        new: Some(new),
                    });
                }
            }
            if lane.take_groups.iter().any(|g| !g.takes.is_empty()) {
                let mut groups = lane.take_groups.clone();
                for c in groups.iter_mut().flat_map(|g| &mut g.takes) {
                    if let Some(n) = cx.clip(c)? {
                        *c = n;
                    }
                }
                if groups != lane.take_groups {
                    edits.push(Edit::TakeGroups {
                        device: track.device.clone(),
                        lane: lane_index,
                        old: lane.take_groups.clone(),
                        new: groups,
                    });
                }
            }
        }
    }
    // The audio clips in launcher slots are converted like the clips of a lane.
    {
        let old = &doc.song.launcher;
        let mut new = old.clone();
        for slot in new.slots.values_mut().flat_map(|l| l.iter_mut().flatten()) {
            if let Some(c) = cx.clip(&slot.clip)? {
                slot.clip = c;
            }
        }
        if new != *old {
            edits.push(Edit::Launcher {
                old: Box::new(old.clone()),
                new: Box::new(new),
            });
        }
    }
    let mut zone_edits = Vec::new();
    cx.zone_edits(&doc.devices, None, &mut zone_edits)?;
    for edit in &zone_edits {
        if let Edit::Zones { new, .. } = edit {
            zones::check_zones(&doc.assets, new).map_err(|(i, m)| {
                ModelError::BadZones(format!("zone {i} after conversion: {m}"))
            })?;
        }
    }
    edits.extend(zone_edits);
    // The ARA edits follow their source to the converted copy; a render made at the old rate is
    // dropped and the generation goes up, so the app renders again.
    let mut change = crate::ara_cmd::AraChange {
        next_edit: doc.ara.next_edit,
        ..Default::default()
    };
    for (id, edit) in &doc.ara.edits {
        let Some((to, _, _)) = cx.target(&edit.asset)? else {
            continue;
        };
        let mut new = edit.clone();
        new.asset = to;
        new.render = None;
        new.generation = new.generation.saturating_add(1);
        if new != *edit {
            change.edits.push((*id, Some(edit.clone()), Some(new)));
        }
    }
    if !change.edits.is_empty() {
        edits.push(Edit::Ara(Box::new(change)));
    }
    Ok(Edit::Compound(edits))
}

/// A copy of an asset at another rate: what a snapshot's audio becomes when it is pasted into a
/// song that runs at that rate (the app makes the copy; see [`DeviceSnapshot::at_rate`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RateCopy {
    /// The asset the snapshot names.
    pub from: String,
    /// Its copy at the new rate.
    pub to: String,
    /// What the pool stores about the copy.
    pub meta: AssetMeta,
}

/// The assets of `assets` that are not at `rate`: the ones a paste into a song at that rate has
/// to convert first. Sorted by id.
pub fn assets_off_rate(assets: &BTreeMap<String, AssetMeta>, rate: u32) -> Vec<String> {
    assets
        .iter()
        .filter(|(_, m)| m.sample_rate != rate)
        .map(|(h, _)| h.clone())
        .collect()
}

/// The pool of a converted snapshot: `assets` with each copied asset swapped for its copy (a
/// copy of an asset the snapshot does not list is not added).
fn pool_after(
    assets: &BTreeMap<String, AssetMeta>,
    copies: &[RateCopy],
) -> BTreeMap<String, AssetMeta> {
    let mut pool: BTreeMap<String, AssetMeta> = assets
        .iter()
        .filter(|(h, _)| !copies.iter().any(|c| &c.from == *h))
        .map(|(h, m)| (h.clone(), m.clone()))
        .collect();
    for c in copies.iter().filter(|c| assets.contains_key(&c.from)) {
        pool.insert(c.to.clone(), c.meta.clone());
    }
    pool
}

/// A pool and the map of a snapshot conversion; fails when a copy is listed twice.
fn snapshot_ctx<'a>(
    pool: &'a BTreeMap<String, AssetMeta>,
    rate: u32,
    copies: &'a [RateCopy],
) -> Result<Ctx<'a>, ModelError> {
    if !SAMPLE_RATES.contains(&rate) {
        return Err(ModelError::OutOfRange(format!(
            "{rate} Hz is not a supported sample rate"
        )));
    }
    let mut map = BTreeMap::new();
    for c in copies {
        if map.insert(c.from.as_str(), c.to.as_str()).is_some() {
            return Err(ModelError::BadSong(format!(
                "asset {} is converted twice",
                c.from
            )));
        }
    }
    Ok(Ctx {
        assets: pool,
        rate,
        map,
        lenient: true,
    })
}

impl Ctx<'_> {
    fn devices(&self, devices: &[RackDevice]) -> Result<Vec<RackDevice>, ModelError> {
        devices
            .iter()
            .map(|d| {
                let mut n = d.clone();
                n.zones = d
                    .zones
                    .iter()
                    .map(|z| self.zone(z))
                    .collect::<Result<_, _>>()?;
                if let Some(inner) = &mut n.inner {
                    inner.devices = self.devices(&inner.devices)?;
                }
                Ok(n)
            })
            .collect()
    }

    fn track(&self, t: &Track) -> Result<Track, ModelError> {
        let mut n = t.clone();
        if let Some(f) = &mut n.frozen {
            f.audio = self.audio(&f.audio)?;
        }
        for lane in &mut n.lanes {
            for c in &mut lane.clips {
                if let Some(new) = self.clip(c)? {
                    *c = new;
                }
            }
            for c in lane.take_groups.iter_mut().flat_map(|g| &mut g.takes) {
                if let Some(new) = self.clip(c)? {
                    *c = new;
                }
            }
        }
        Ok(n)
    }
}

impl DeviceSnapshot {
    /// The snapshot with every zone and audio clip that uses an asset of `copies` pointed at its
    /// copy at `rate`, positions that count source frames scaled by the rate ratio (see
    /// [`crate::WorkflowCommand::PasteDevices`]). Fails when a used asset is at another rate and
    /// has no copy, or a copy has another channel count or rate.
    pub fn at_rate(&self, rate: u32, copies: &[RateCopy]) -> Result<Self, ModelError> {
        let pool = pool_with(&self.assets, copies);
        let cx = snapshot_ctx(&pool, rate, copies)?;
        Ok(Self {
            devices: cx.devices(&self.devices)?,
            cables: self.cables.clone(),
            tracks: self
                .tracks
                .iter()
                .map(|t| cx.track(t))
                .collect::<Result<_, _>>()?,
            plain: self
                .plain
                .iter()
                .map(|(id, p)| Ok((*id, cx.audio(p)?)))
                .collect::<Result<_, ModelError>>()?,
            assets: pool_after(&self.assets, copies),
        })
    }
}

impl ClipSnapshot {
    /// The snapshot with its audio clips pointed at the copies of `copies` (see
    /// [`DeviceSnapshot::at_rate`]).
    pub fn at_rate(&self, rate: u32, copies: &[RateCopy]) -> Result<Self, ModelError> {
        let pool = pool_with(&self.assets, copies);
        let cx = snapshot_ctx(&pool, rate, copies)?;
        let mut entries = self.entries.clone();
        for e in &mut entries {
            if let Some(new) = cx.clip(&e.clip)? {
                e.clip = new;
            }
            if let Some(p) = &e.plain {
                e.plain = Some(cx.audio(p)?);
            }
        }
        Ok(Self {
            entries,
            origin: self.origin,
            span: self.span,
            assets: pool_after(&self.assets, copies),
        })
    }
}

impl TakeSnapshot {
    /// The snapshot with its audio takes pointed at the copies of `copies` (see
    /// [`DeviceSnapshot::at_rate`]).
    pub fn at_rate(&self, rate: u32, copies: &[RateCopy]) -> Result<Self, ModelError> {
        let pool = pool_with(&self.assets, copies);
        let cx = snapshot_ctx(&pool, rate, copies)?;
        let mut takes = self.takes.clone();
        for c in &mut takes {
            if let Some(new) = cx.clip(c)? {
                *c = new;
            }
        }
        Ok(Self {
            takes,
            span: self.span,
            assets: pool_after(&self.assets, copies),
        })
    }
}

/// The lookup pool of a conversion: the snapshot's assets and the copies.
fn pool_with(
    assets: &BTreeMap<String, AssetMeta>,
    copies: &[RateCopy],
) -> BTreeMap<String, AssetMeta> {
    let mut pool = assets.clone();
    for c in copies {
        pool.insert(c.to.clone(), c.meta.clone());
    }
    pool
}

#[cfg(test)]
mod tests {
    use super::scale;

    #[test]
    fn scale_rounds_to_the_nearest_frame() {
        assert_eq!(scale(44_100, 48_000, 44_100), 48_000);
        assert_eq!(scale(1, 48_000, 44_100), 1);
        assert_eq!(scale(0, 96_000, 44_100), 0);
        assert_eq!(scale(48_000, 44_100, 48_000), 44_100);
    }
}
