//! Short names for the things of a song: how the assistant talks about them.
//!
//! The model that reads the song summary never sees a device key or a clip id. It sees
//! **aliases** and writes them back in its ops:
//!
//! | alias | names | example |
//! |---|---|---|
//! | `t<n>` | a track (its instrument's key) | `t3` |
//! | `d<n>` | a device of the rack | `d12` |
//! | `c<n>` | a clip, or a take of a take group | `c41` |
//! | `s<n>` | a section (a named range) | `s2` |
//! | `m<n>` | a marker | `m1` |
//! | `t<n>.l<k>` | lane `k` (1-based) of a track, in lane order | `t3.l2` |
//!
//! An [`AliasMap`] belongs to one conversation. [`AliasMap::sync`] reads a document and gives
//! the things it has not seen a new alias, in document order, so a conversation that goes on
//! keeps its numbers; an alias is **never reused**: when its thing goes away the alias is
//! retired, and naming it is an error that says so (a stale proposal fails with a reason
//! instead of landing on something else). A name that was never given is an error too.
//!
//! The map is pure and holds no document. The song summary (a later part of the assistant) is
//! built on top of it.

use crate::{ClipId, DeviceKey, RackDoc};
use std::collections::{BTreeMap, BTreeSet};

/// Why an alias could not be resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AliasError {
    /// Not an alias of the shape this place takes (`t3` where a clip was needed).
    Malformed(String),
    /// Never given in this conversation.
    Unknown(String),
    /// Given once, and its thing is gone from the song.
    Gone(String),
}

impl std::fmt::Display for AliasError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AliasError::Malformed(a) => write!(f, "`{a}` is not a valid name here"),
            AliasError::Unknown(a) => write!(f, "`{a}` does not exist (it was never in the song)"),
            AliasError::Gone(a) => write!(f, "`{a}` is no longer in the song"),
        }
    }
}

impl std::error::Error for AliasError {}

/// The aliases of one kind of thing.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Names<K: Ord + Clone> {
    prefix: char,
    forward: BTreeMap<u32, K>,
    back: BTreeMap<K, u32>,
    retired: BTreeSet<u32>,
    next: u32,
}

impl<K: Ord + Clone> Names<K> {
    fn new(prefix: char) -> Self {
        Self {
            prefix,
            forward: BTreeMap::new(),
            back: BTreeMap::new(),
            retired: BTreeSet::new(),
            next: 1,
        }
    }

    /// Gives every thing of `present` that has no alias the next one; retires the aliases of
    /// things that are not in `present` any more.
    fn sync(&mut self, present: &[K]) {
        let here: BTreeSet<&K> = present.iter().collect();
        let gone: Vec<u32> = self
            .forward
            .iter()
            .filter(|(_, k)| !here.contains(k))
            .map(|(n, _)| *n)
            .collect();
        for n in gone {
            if let Some(k) = self.forward.remove(&n) {
                self.back.remove(&k);
            }
            self.retired.insert(n);
        }
        for k in present {
            if !self.back.contains_key(k) {
                let n = self.next;
                self.next += 1;
                self.forward.insert(n, k.clone());
                self.back.insert(k.clone(), n);
            }
        }
    }

    fn alias(&self, key: &K) -> Option<String> {
        self.back.get(key).map(|n| format!("{}{n}", self.prefix))
    }

    fn resolve(&self, text: &str) -> Result<&K, AliasError> {
        let n = number_after(text, self.prefix)
            .ok_or_else(|| AliasError::Malformed(text.to_owned()))?;
        match self.forward.get(&n) {
            Some(k) => Ok(k),
            None if self.retired.contains(&n) => Err(AliasError::Gone(text.to_owned())),
            None => Err(AliasError::Unknown(text.to_owned())),
        }
    }
}

/// The number of `<prefix><digits>` (no sign, no leading zero, no other text).
fn number_after(text: &str, prefix: char) -> Option<u32> {
    let digits = text.strip_prefix(prefix)?;
    if digits.is_empty() || digits.starts_with('0') || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// The aliases of a conversation (see the module documentation).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AliasMap {
    tracks: Names<DeviceKey>,
    devices: Names<DeviceKey>,
    clips: Names<ClipId>,
    sections: Names<u32>,
    markers: Names<u32>,
}

impl Default for AliasMap {
    fn default() -> Self {
        Self {
            tracks: Names::new('t'),
            devices: Names::new('d'),
            clips: Names::new('c'),
            sections: Names::new('s'),
            markers: Names::new('m'),
        }
    }
}

impl AliasMap {
    /// A map for `doc`: every track, device, clip, section and marker has its alias.
    pub fn from_doc(doc: &RackDoc) -> Self {
        let mut map = Self::default();
        map.sync(doc);
        map
    }

    /// Takes in what `doc` has now: new things get the next aliases (tracks in display order,
    /// devices in rack order, clips by track, lane and start, sections and markers by
    /// position), things that went away retire theirs.
    pub fn sync(&mut self, doc: &RackDoc) {
        let song = &*doc.song;
        let tracks: Vec<DeviceKey> = song.tracks.iter().map(|t| t.device.clone()).collect();
        self.tracks.sync(&tracks);
        let devices: Vec<DeviceKey> = doc.devices.iter().map(|d| d.key.clone()).collect();
        self.devices.sync(&devices);
        let mut clips: Vec<ClipId> = Vec::new();
        for track in &song.tracks {
            for lane in &track.lanes {
                clips.extend(lane.clips.iter().map(|c| c.id));
                for group in &lane.take_groups {
                    clips.extend(group.takes.iter().map(|c| c.id));
                }
            }
        }
        self.clips.sync(&clips);
        let sections: Vec<u32> = song.ranges.iter().map(|r| r.id).collect();
        self.sections.sync(&sections);
        let markers: Vec<u32> = song.markers.iter().map(|m| m.id).collect();
        self.markers.sync(&markers);
    }

    /// The alias of a track, if it has one.
    pub fn track_alias(&self, device: &DeviceKey) -> Option<String> {
        self.tracks.alias(device)
    }

    /// The alias of a device, if it has one.
    pub fn device_alias(&self, device: &DeviceKey) -> Option<String> {
        self.devices.alias(device)
    }

    /// The alias of a clip, if it has one.
    pub fn clip_alias(&self, clip: ClipId) -> Option<String> {
        self.clips.alias(&clip)
    }

    /// The alias of a section (a range, by its id), if it has one.
    pub fn section_alias(&self, id: u32) -> Option<String> {
        self.sections.alias(&id)
    }

    /// The alias of a marker (by its id), if it has one.
    pub fn marker_alias(&self, id: u32) -> Option<String> {
        self.markers.alias(&id)
    }

    /// The alias of lane `index` (0-based) of the track with alias `track`: `t3.l2` for index 1.
    pub fn lane_alias(track: &str, index: usize) -> String {
        format!("{track}.l{}", index + 1)
    }

    /// The device key of a track alias.
    ///
    /// # Errors
    /// [`AliasError`] when the text is not a track alias, was never given, or is gone.
    pub fn track(&self, alias: &str) -> Result<&DeviceKey, AliasError> {
        self.tracks.resolve(alias)
    }

    /// The device key of a device alias.
    ///
    /// # Errors
    /// As [`AliasMap::track`].
    pub fn device(&self, alias: &str) -> Result<&DeviceKey, AliasError> {
        self.devices.resolve(alias)
    }

    /// The id of a clip alias.
    ///
    /// # Errors
    /// As [`AliasMap::track`].
    pub fn clip(&self, alias: &str) -> Result<ClipId, AliasError> {
        self.clips.resolve(alias).copied()
    }

    /// The id of a section alias (a range's id).
    ///
    /// # Errors
    /// As [`AliasMap::track`].
    pub fn section(&self, alias: &str) -> Result<u32, AliasError> {
        self.sections.resolve(alias).copied()
    }

    /// The id of a marker alias.
    ///
    /// # Errors
    /// As [`AliasMap::track`].
    pub fn marker(&self, alias: &str) -> Result<u32, AliasError> {
        self.markers.resolve(alias).copied()
    }

    /// The track and lane index (0-based) of a lane alias such as `t3.l2`. The lane itself is
    /// checked against the song by whoever uses it (a lane number is not an identity: lanes
    /// come and go).
    ///
    /// # Errors
    /// As [`AliasMap::track`]; [`AliasError::Malformed`] for a lane number that is not 1 or more.
    pub fn lane(&self, alias: &str) -> Result<(&DeviceKey, usize), AliasError> {
        let (track, lane) = alias
            .split_once(".l")
            .ok_or_else(|| AliasError::Malformed(alias.to_owned()))?;
        let n = lane
            .parse::<usize>()
            .ok()
            .filter(|n| *n >= 1 && !lane.starts_with('0') && !lane.starts_with('+'))
            .ok_or_else(|| AliasError::Malformed(alias.to_owned()))?;
        Ok((self.tracks.resolve(track)?, n - 1))
    }

    /// Every live track alias with its device key, in alias order.
    pub fn tracks(&self) -> impl Iterator<Item = (String, &DeviceKey)> {
        self.tracks
            .forward
            .iter()
            .map(|(n, k)| (format!("t{n}"), k))
    }

    /// Every live device alias with its key, in alias order.
    pub fn devices(&self) -> impl Iterator<Item = (String, &DeviceKey)> {
        self.devices
            .forward
            .iter()
            .map(|(n, k)| (format!("d{n}"), k))
    }

    /// Every live clip alias with its id, in alias order.
    pub fn clips(&self) -> impl Iterator<Item = (String, ClipId)> + '_ {
        self.clips
            .forward
            .iter()
            .map(|(n, k)| (format!("c{n}"), *k))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assist_compile::tests::default_registry;
    use crate::{Command, Document, SongCommand, empty_doc};

    fn key(k: &str) -> DeviceKey {
        DeviceKey(k.to_owned())
    }

    fn doc_with_two_tracks() -> Document {
        let reg = default_registry();
        let mut d = Document::new(empty_doc());
        for (i, k) in ["a", "b"].iter().enumerate() {
            d.apply(
                Command::AddDevice {
                    index: i,
                    type_id: "atomik.poly-synth".into(),
                    key: Some(key(k)),
                },
                &reg,
            )
            .unwrap();
            d.apply(
                Command::Song(SongCommand::AddTrack { device: key(k) }),
                &reg,
            )
            .unwrap_or_default();
        }
        d
    }

    #[test]
    fn aliases_are_given_in_document_order_and_resolve_both_ways() {
        let d = doc_with_two_tracks();
        let map = AliasMap::from_doc(d.doc());
        let t1 = map.track_alias(&d.doc().song.tracks[0].device).unwrap();
        let t2 = map.track_alias(&d.doc().song.tracks[1].device).unwrap();
        assert_eq!((t1.as_str(), t2.as_str()), ("t1", "t2"));
        assert_eq!(map.track("t2").unwrap(), &d.doc().song.tracks[1].device);
        assert!(map.device("d1").is_ok());
    }

    #[test]
    fn an_unknown_alias_is_an_error_and_so_is_the_wrong_shape() {
        let d = doc_with_two_tracks();
        let map = AliasMap::from_doc(d.doc());
        assert_eq!(map.track("t99"), Err(AliasError::Unknown("t99".into())));
        assert_eq!(map.track("d1"), Err(AliasError::Malformed("d1".into())));
        assert_eq!(map.track("t01"), Err(AliasError::Malformed("t01".into())));
        assert_eq!(map.track("t"), Err(AliasError::Malformed("t".into())));
        assert_eq!(map.clip("c1"), Err(AliasError::Unknown("c1".into())));
        assert_eq!(map.section("s1"), Err(AliasError::Unknown("s1".into())));
    }

    #[test]
    fn aliases_survive_a_sync_and_are_never_reused() {
        let reg = default_registry();
        let mut d = doc_with_two_tracks();
        let mut map = AliasMap::from_doc(d.doc());
        let removed = d.doc().song.tracks[0].device.clone();
        d.apply(
            Command::RemoveDevice {
                key: removed.clone(),
            },
            &reg,
        )
        .unwrap();
        map.sync(d.doc());
        assert_eq!(map.track("t1"), Err(AliasError::Gone("t1".into())));
        assert_eq!(map.track("t2").unwrap(), &d.doc().song.tracks[0].device);
        // A new thing with the removed one's key gets a new alias.
        d.apply(
            Command::AddDevice {
                index: 0,
                type_id: "atomik.poly-synth".into(),
                key: Some(removed.clone()),
            },
            &reg,
        )
        .unwrap();
        d.apply(
            Command::Song(SongCommand::AddTrack {
                device: removed.clone(),
            }),
            &reg,
        )
        .unwrap_or_default();
        map.sync(d.doc());
        assert_eq!(map.track("t1"), Err(AliasError::Gone("t1".into())));
        assert_eq!(map.track_alias(&removed).as_deref(), Some("t3"));
    }

    #[test]
    fn lanes_are_a_track_alias_and_a_one_based_number() {
        let d = doc_with_two_tracks();
        let map = AliasMap::from_doc(d.doc());
        let (device, index) = map.lane("t2.l1").unwrap();
        assert_eq!(device, &d.doc().song.tracks[1].device);
        assert_eq!(index, 0);
        assert_eq!(AliasMap::lane_alias("t2", 2), "t2.l3");
        assert!(map.lane("t2.l0").is_err());
        assert!(map.lane("t2").is_err());
        assert!(map.lane("t2.lx").is_err());
        assert_eq!(map.lane("t9.l1"), Err(AliasError::Unknown("t9".into())));
    }
}
