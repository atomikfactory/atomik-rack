//! `WorkflowCommand::SortChannels`: reorders the selected channel strips, their source devices
//! in the rack and their tracks in the sequencer by name, by type or by track order, in one
//! undo step.
//!
//! The selected strips keep the set of places they hold: they are permuted among those places
//! and no other strip moves. The same rule holds for the sources in the rack (a source keeps the
//! column of the place it lands on, so a device never changes column) and for the tracks (they
//! are permuted among the places the tracks of their own folder hold, so a track never leaves
//! its folder). A strip whose track is frozen stays where it is, with its device and track.
//! A sort that changes nothing is refused, so it leaves no empty undo step.
//!
//! The whole plan is made on a scratch copy of the document: all or nothing.

use crate::console_cmd::Planner;
use crate::history::Edit;
use crate::rumble::DRUM_MACHINE_TYPE;
use crate::song::AUDIO_TRACK_TYPE;
use crate::{DeviceKey, ModelError, RackDoc};
use atomik_device_sdk::{DeviceKind, Registry};
use std::cmp::Ordering;

/// What [`crate::WorkflowCommand::SortChannels`] sorts by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SortKey {
    /// The name the strip shows, case-insensitive, with numbers in natural order ("Synth 2"
    /// before "Synth 10").
    Name,
    /// The type of the strip's source (instruments, drum machines, audio tracks, effect
    /// returns, the rest), then the name.
    Type,
    /// The order of the tracks in the sequencer; strips without a track come last.
    TrackOrder,
}

/// One selected strip with what the sort needs to know.
struct Entry {
    /// Console index.
    index: usize,
    channel: DeviceKey,
    source: Option<DeviceKey>,
    name: String,
    family: u8,
    /// Index of the source's track in the song, if it has one.
    track: Option<usize>,
}

/// Natural, case-insensitive order: runs of digits compare by value, the rest by lower-case
/// text.
pub(crate) fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.trim().chars().peekable(), b.trim().chars().peekable());
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let run = |it: &mut std::iter::Peekable<std::str::Chars<'_>>| {
                    let mut s = String::new();
                    while let Some(c) = it.next_if(char::is_ascii_digit) {
                        s.push(c);
                    }
                    s.trim_start_matches('0').to_owned()
                };
                let (na, nb) = (run(&mut a), run(&mut b));
                let order = na.len().cmp(&nb.len()).then_with(|| na.cmp(&nb));
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(x), Some(y)) => {
                let order = x.to_lowercase().cmp(y.to_lowercase());
                if order != Ordering::Equal {
                    return order;
                }
                a.next();
                b.next();
            }
        }
    }
}

/// The family rank of a strip's source: instrument, drum machine, audio track, effect return,
/// other.
fn family(doc: &RackDoc, registry: &Registry, source: Option<&DeviceKey>) -> u8 {
    let Some(device) = source.and_then(|k| doc.device(k)) else {
        return 4;
    };
    if device.type_id == DRUM_MACHINE_TYPE {
        1
    } else if device.type_id == AUDIO_TRACK_TYPE {
        2
    } else if doc.console.return_slot(&device.key).is_some() {
        3
    } else {
        match registry.get(&device.type_id).map(|f| f.descriptor.kind) {
            Some(DeviceKind::Instrument) => 0,
            Some(DeviceKind::Effect) => 3,
            _ => 4,
        }
    }
}

/// Plans the sort (see the module docs).
pub(crate) fn plan(
    doc: &RackDoc,
    registry: &Registry,
    channels: &[DeviceKey],
    key: SortKey,
) -> Result<Edit, ModelError> {
    if channels.len() < 2 {
        return Err(ModelError::BadScope(
            "sorting needs at least two channels".to_owned(),
        ));
    }
    for (i, c) in channels.iter().enumerate() {
        if channels[..i].contains(c) {
            return Err(ModelError::BadScope(format!("{c} is listed twice")));
        }
        if doc.console.channel_index(c).is_none() {
            return Err(ModelError::BadScope(format!("{c} is not a channel strip")));
        }
    }
    let console = &doc.console;
    // The selected strips in console order, without the ones whose track is frozen.
    let mut entries: Vec<Entry> = Vec::new();
    for (index, c) in console.channels.iter().enumerate() {
        if !channels.contains(&c.channel) {
            continue;
        }
        let track = c
            .source
            .as_ref()
            .and_then(|s| doc.song.tracks.iter().position(|t| &t.device == s));
        if track.is_some_and(|t| doc.song.tracks[t].frozen.is_some()) {
            continue;
        }
        // A second channel of one source (a drum pad's own channel) shows its own name.
        let extra = c.source.is_some()
            && console.channels[..index]
                .iter()
                .any(|o| o.source == c.source);
        let shown = c.source.as_ref().filter(|_| !extra).unwrap_or(&c.channel);
        let name = doc
            .device(shown)
            .map_or_else(|| c.channel.0.clone(), |d| d.name.clone());
        entries.push(Entry {
            index,
            channel: c.channel.clone(),
            source: c.source.clone(),
            name,
            family: family(doc, registry, c.source.as_ref()),
            track,
        });
    }
    if entries.len() < 2 {
        return Err(ModelError::BadScope(
            "there are fewer than two channels that can move".to_owned(),
        ));
    }
    let held: Vec<usize> = entries.iter().map(|e| e.index).collect();
    let mut sorted: Vec<&Entry> = entries.iter().collect();
    sorted.sort_by(|a, b| match key {
        SortKey::Name => natural_cmp(&a.name, &b.name),
        SortKey::Type => a
            .family
            .cmp(&b.family)
            .then_with(|| natural_cmp(&a.name, &b.name)),
        SortKey::TrackOrder => a
            .track
            .unwrap_or(usize::MAX)
            .cmp(&b.track.unwrap_or(usize::MAX)),
    });

    let mut p = Planner::new(doc, registry);
    // Console: the sorted strips take the held places in turn.
    let mut want: Vec<DeviceKey> = console.channels.iter().map(|c| c.channel.clone()).collect();
    for (place, e) in held.iter().zip(&sorted) {
        want[*place] = e.channel.clone();
    }
    for (to, channel) in want.iter().enumerate() {
        let from = p.doc().console.channels[to..]
            .iter()
            .position(|c| &c.channel == channel)
            .map(|i| i + to);
        if let Some(from) = from.filter(|&from| from != to) {
            p.push(Edit::ConsoleMove { from, to });
        }
    }
    if !p.is_empty() {
        crate::console_vca::keep_member_order(&mut p)?;
    }

    // The sources, in the order the sorted strips give (a source once).
    let mut sources: Vec<&DeviceKey> = Vec::new();
    for e in &sorted {
        if let Some(s) = &e.source
            && !sources.contains(&s)
        {
            sources.push(s);
        }
    }
    // Rack: the places the top-level sources hold, each keeping its column.
    let old: Vec<(DeviceKey, u16)> = doc
        .devices
        .iter()
        .map(|d| (d.key.clone(), d.column))
        .collect();
    let top: Vec<&DeviceKey> = sources
        .iter()
        .copied()
        .filter(|s| old.iter().any(|(k, _)| k == *s))
        .collect();
    let places: Vec<usize> = old
        .iter()
        .enumerate()
        .filter(|(_, (k, _))| top.contains(&k))
        .map(|(i, _)| i)
        .collect();
    let mut new = old.clone();
    for (place, s) in places.iter().zip(&top) {
        new[*place].0 = (*s).clone();
    }
    if new != old {
        p.push(Edit::Layout { old, new });
    }

    // Tracks: inside each folder, the places its selected tracks hold.
    let song = &doc.song;
    let org = song.normalised_org();
    let order: Vec<DeviceKey> = song.tracks.iter().map(|t| t.device.clone()).collect();
    let with_track: Vec<&DeviceKey> = sources
        .iter()
        .copied()
        .filter(|s| order.contains(s))
        .collect();
    let mut new_order = order.clone();
    let folders: Vec<Option<u32>> = {
        let mut f: Vec<Option<u32>> = Vec::new();
        for s in &with_track {
            let g = org.members.get(*s).copied();
            if !f.contains(&g) {
                f.push(g);
            }
        }
        f
    };
    for folder in folders {
        let own: Vec<&DeviceKey> = with_track
            .iter()
            .copied()
            .filter(|s| org.members.get(*s).copied() == folder)
            .collect();
        let places: Vec<usize> = order
            .iter()
            .enumerate()
            .filter(|(_, d)| own.contains(d))
            .map(|(i, _)| i)
            .collect();
        for (place, s) in places.iter().zip(&own) {
            new_order[*place] = (*s).clone();
        }
    }
    if new_order != order {
        p.push(crate::organise_cmd::layout_edit(
            song,
            new_order,
            &song.normalised_org(),
        ));
    }

    if p.is_empty() {
        return Err(ModelError::BadScope(
            "the channels are in that order already".to_owned(),
        ));
    }
    Ok(p.finish())
}
