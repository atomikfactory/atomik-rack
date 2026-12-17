//! Reason 12 to 14 songs (`.reason`): the sequencer, the device list and the embedded audio.
//!
//! The file is an [`crate::x15`] container. Stream 1 is the song, an IFF `FORM X15S`: text song
//! info (`CAT WWWI`), then a `BODY` that starts `RS1300` and holds, after 0x80 bytes, the song
//! proper (`CAT RS10`): the device list (`CAT DEVL`), the cables (`CAT CCTL`) and the sequencer
//! (`CAT SQCT`). Every other stream is a recording or a sample of the song: a 1 KiB header and
//! interleaved little-endian `f32` frames. Times are ticks at [`crate::PPQ`] per quarter note.
//!
//! What is read (milestone 1, the arrangement): tempo and meter automation of the transport
//! track, the loop, each track's device (name and type), note clips and audio clips, and the
//! recordings the audio clips play. Mixer settings, device parameters, other automation and
//! blocks are counted for the report, not read. The format notes are in the project's
//! interchange documentation.

use crate::iff::{self, Chunk, container, kids, leaf};
use crate::x15::{Container, Reader, Stream};
use crate::{Error, PPQ, Result, bad};
use std::path::Path;

/// Limits on what a song may make the reader allocate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Largest song stream, in bytes.
    pub song_bytes: u64,
    /// Most samples (frames times channels) of one recording.
    pub blob_samples: u64,
    /// Most notes in one clip.
    pub clip_notes: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            song_bytes: 256 << 20,
            blob_samples: 1 << 31,
            clip_notes: 1 << 20,
        }
    }
}

/// The transport track's device id.
pub const TRANSPORT: u32 = 0;
/// Lane parameter of the tempo (BPM times 1000).
pub const TEMPO_PARAM: u16 = 0x80;
/// Lane parameter of the time signature (`denominator << 8 | numerator`).
pub const METER_PARAM: u16 = 0x81;
/// Device type of a mixer channel that plays audio clips.
pub const DISK_CHANNEL: &str = "X15 Main Mixer Disk Channel";

const BLOB_HEADER: u64 = 0x400;

/// A rack device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    /// Device id (what tracks and cables name).
    pub id: u32,
    /// Container byte of the descriptor (0xFF at the top level).
    pub parent: u8,
    /// The name the user gave it (may be empty: an unnamed mixer channel).
    pub name: String,
    /// Its type: a Reason device name (`SubTractor Analog Synth`), a Rack Extension id
    /// (`se.propellerheads.Europa`) or a plugin (`vst3.<class id>.<name>`, `vst.<id>.<name>`,
    /// `clap.<id>.<name>`, `au.<id>.<name>`; a dot in an id is written `_`). A DAWproject
    /// built-in device is just its name.
    pub type_name: String,
    /// A VST3 plugin's saved state: the `.vstpreset` its patch holds (`None` for other devices,
    /// or when the patch holds none).
    pub vst3_preset: Option<Vec<u8>>,
}

impl Device {
    /// True for a plugin: VST2 (`vst.`), VST3 (`vst3.`), CLAP (`clap.`) or Audio Unit (`au.`)
    /// in the `<format>.<id>.<name>` form of [`Self::type_name`].
    pub fn is_plugin(&self) -> bool {
        ["vst3.", "vst.", "clap.", "au."]
            .iter()
            .any(|p| self.type_name.starts_with(p))
    }

    /// The VST3 class id of a VST3 plugin device: 32 lowercase hex digits.
    pub fn vst3_class(&self) -> Option<String> {
        let rest = self.type_name.strip_prefix("vst3.")?;
        let id = rest.split('.').next()?;
        (id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()))
            .then(|| id.to_ascii_lowercase())
    }

    /// The plugin name of a VST device (after the second dot), else the type.
    pub fn display_type(&self) -> &str {
        if self.is_plugin() {
            self.type_name
                .splitn(3, '.')
                .nth(2)
                .unwrap_or(&self.type_name)
        } else {
            &self.type_name
        }
    }
}

/// A note of a note clip, relative to the clip start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Note {
    /// Start tick relative to the clip start.
    pub tick: i64,
    /// Length in ticks (at least 1).
    pub length: i64,
    /// MIDI key.
    pub key: u8,
    /// Velocity 1..=127.
    pub velocity: u8,
}

/// A note clip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteClip {
    /// Song tick of the clip start.
    pub start: i64,
    /// Length in ticks (at least 1).
    pub length: i64,
    /// Notes, sorted by tick.
    pub notes: Vec<Note>,
}

/// An audio clip: a window on one of its track's recordings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioClip {
    /// Song tick of the clip start.
    pub start: i64,
    /// Length in ticks (at least 1).
    pub length: i64,
    /// Ticks into the recording where the clip starts playing (the recording starts this long
    /// before the clip; negative when it starts after the clip start).
    pub offset: i64,
    /// Where the clip starts playing the recording as a time, in microseconds, when the song
    /// says it in seconds (the DAWproject reader does): it then replaces [`Self::offset`]
    /// (which that reader leaves 0), so no tempo is involved. `None` for a song that says
    /// ticks.
    pub offset_micros: Option<i64>,
    /// The recording it plays: an index into [`Track::recordings`], `None` when the song does
    /// not say which.
    pub recording: Option<usize>,
    /// The recording name the clip gives (empty when it names it by index).
    pub recording_name: String,
}

/// A recording of a track: the audio its clips play.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recording {
    /// Name (the clips name it).
    pub name: String,
    /// Index into [`Song::blobs`]; `None` when the song does not hold the audio.
    pub blob: Option<usize>,
}

/// A sequencer track.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Track {
    /// The device it plays.
    pub device: u32,
    /// Note clips of the song lanes, by start.
    pub note_clips: Vec<NoteClip>,
    /// Audio clips, by start.
    pub audio_clips: Vec<AudioClip>,
    /// Recordings of the track.
    pub recordings: Vec<Recording>,
    /// Automation clips (not imported yet).
    pub automation_clips: usize,
    /// Clips on block lanes and block references (not imported yet).
    pub block_clips: usize,
}

/// An automation point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Point {
    /// Song tick.
    pub tick: i64,
    /// Raw value.
    pub value: i32,
    /// Index of the clip it belongs to, in lane order (points of one clip ramp to each other).
    pub clip: usize,
}

/// A step or ramp of the tempo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TempoChange {
    /// Song tick.
    pub tick: i64,
    /// Tempo in BPM.
    pub bpm: f64,
    /// Ramps linearly to the next change.
    pub ramp: bool,
}

/// A time signature from the start of a bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MeterChange {
    /// Bar, 1-based.
    pub bar: u32,
    /// Beats per bar.
    pub num: u8,
    /// Beat unit.
    pub den: u8,
}

/// An audio stream of the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Blob {
    /// Container stream id.
    pub stream: u32,
    /// Channels (1 or 2).
    pub channels: u16,
    /// Sample rate in Hz.
    pub sample_rate: u32,
    /// Frames.
    pub frames: u64,
    /// The id the song names it by.
    pub id: [u8; 16],
}

/// A Reason song.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Song {
    /// The Reason version that saved it (`14.1.0`).
    pub version: String,
    /// Song tempo of the transport (BPM) when no automation says otherwise.
    pub tempo_bpm: f64,
    /// Song time signature.
    pub signature: (u8, u8),
    /// Loop locators `[left, right)`.
    pub loop_range: (i64, i64),
    /// Tempo automation points (BPM times 1000), in clip and point order.
    pub tempo: Vec<Point>,
    /// Time signature automation points (`den << 8 | num`), in clip and point order.
    pub meter: Vec<Point>,
    /// The rack devices.
    pub devices: Vec<Device>,
    /// The sequencer tracks, top to bottom (the transport track left out).
    pub tracks: Vec<Track>,
    /// The audio streams.
    pub blobs: Vec<Blob>,
    /// Things that were read with a guess, for the import report.
    pub warnings: Vec<String>,
}

/// An open Reason song: the parsed song and the container its audio is read from.
#[derive(Debug)]
pub struct ReasonFile {
    container: Container,
    limits: Limits,
    /// The song.
    pub song: Song,
}

impl ReasonFile {
    /// Opens and parses the song at `path`.
    ///
    /// # Errors
    /// [`Error::Unsupported`] for a file that is not a Reason 12 to 14 song, [`Error::Format`]
    /// for a damaged one, [`Error::TooLarge`] past `limits`.
    pub fn open(path: &Path, limits: Limits) -> Result<Self> {
        let mut container = Container::open(path)?;
        let song_stream = container
            .stream(1)
            .cloned()
            .ok_or_else(|| Error::Format("no song stream".into()))?;
        let data = container.read_all(&song_stream, limits.song_bytes)?;
        let mut blobs = Vec::new();
        let streams: Vec<Stream> = container
            .streams
            .iter()
            .filter(|s| s.id != 1)
            .cloned()
            .collect();
        for s in &streams {
            if let Some(b) = read_blob_header(&mut container, s)? {
                blobs.push(b);
            }
        }
        let song = parse_song(&data, blobs, limits)?;
        Ok(Self {
            container,
            limits,
            song,
        })
    }

    /// The audio of blob `index` as one `Vec` per channel, at [`Blob::sample_rate`].
    ///
    /// # Errors
    /// I/O errors, a blob over the limits, or one shorter than its header says.
    pub fn read_audio(&mut self, index: usize) -> Result<Vec<Vec<f32>>> {
        let blob = self
            .song
            .blobs
            .get(index)
            .cloned()
            .ok_or_else(|| Error::Format(format!("no audio {index}")))?;
        let samples = blob.frames * u64::from(blob.channels);
        if samples > self.limits.blob_samples {
            return Err(Error::TooLarge(format!(
                "a recording of {samples} samples (the limit is {})",
                self.limits.blob_samples
            )));
        }
        let stream = self
            .container
            .stream(blob.stream)
            .cloned()
            .ok_or_else(|| Error::Format(format!("stream {} is gone", blob.stream)))?;
        let bytes = self
            .container
            .read(&stream, BLOB_HEADER, samples * 4, samples * 4)?;
        if (bytes.len() as u64) < samples * 4 {
            return bad(format!("recording in stream {} is short", blob.stream));
        }
        let ch = usize::from(blob.channels);
        let frames = blob.frames as usize;
        let mut out = vec![Vec::with_capacity(frames); ch];
        for (i, s) in bytes.as_chunks::<4>().0.iter().enumerate() {
            let v = f32::from_le_bytes(*s);
            out[i % ch].push(v);
        }
        Ok(out)
    }
}

fn read_blob_header(c: &mut Container, s: &Stream) -> Result<Option<Blob>> {
    if s.len < BLOB_HEADER {
        return Ok(None);
    }
    let h = c.read(s, 0, BLOB_HEADER, BLOB_HEADER)?;
    if h[0..4] != [0x05, 0x13, 0xA9, 0x97] {
        return Ok(None);
    }
    let channels = u16::from(h[12]);
    let sample_rate = u32::from_be_bytes([h[13], h[14], h[15], h[16]]);
    if !(1..=2).contains(&channels) || !(8_000..=384_000).contains(&sample_rate) {
        return bad(format!(
            "stream {}: {channels} channels at {sample_rate} Hz",
            s.id
        ));
    }
    let frames = (s.len - BLOB_HEADER) / (4 * u64::from(channels));
    let mut id = [0u8; 16];
    id.copy_from_slice(&h[37..53]);
    Ok(Some(Blob {
        stream: s.id,
        channels,
        sample_rate,
        frames,
        id,
    }))
}

/// Parses the song stream `data` (stream 1 of the container).
///
/// # Errors
/// [`Error::Format`] for a damaged song.
pub fn parse_song(data: &[u8], blobs: Vec<Blob>, limits: Limits) -> Result<Song> {
    let top = iff::children(data, 0, data.len())?;
    let x15s = top
        .iter()
        .find(|c| c.is(b"X15S"))
        .ok_or_else(|| Error::Unsupported("no X15S song form".into()))?;
    let parts = kids(data, x15s)?;
    let mut song = Song {
        blobs,
        tempo_bpm: 120.0,
        signature: (4, 4),
        ..Song::default()
    };
    if let Some(info) = container(&parts, b"WWWI") {
        read_info(data, info, &mut song)?;
    }
    let body = leaf(&parts, b"BODY").ok_or_else(|| Error::Format("no song body".into()))?;
    let payload = body.payload(data);
    if !payload.starts_with(b"RS1") {
        return Err(Error::Unsupported("the song body is not RS13".into()));
    }
    if payload.len() < 0x80 {
        return bad("the song body is short");
    }
    let inner = iff::children(data, body.start + 0x80, body.end)?;
    let rs10 = container(&inner, b"RS10").ok_or_else(|| Error::Format("no RS10".into()))?;
    let rs = kids(data, rs10)?;
    if let Some(devl) = container(&rs, b"DEVL") {
        for d in kids(data, devl)? {
            if d.is(b"DEVI") {
                song.devices.push(read_device(data, &d)?);
            }
        }
    }
    let sq = container(&rs, b"SQCT").ok_or_else(|| Error::Format("no sequencer".into()))?;
    read_sequencer(data, sq, &mut song, limits)?;
    Ok(song)
}

fn read_info(data: &[u8], info: &Chunk, song: &mut Song) -> Result<()> {
    for f in kids(data, info)? {
        if !f.is(b"WWWI") {
            continue;
        }
        let k = kids(data, &f)?;
        let (Some(id), Some(body)) = (leaf(&k, b"WWID"), leaf(&k, b"BODY")) else {
            continue;
        };
        let key = id.payload(data).get(10..).unwrap_or_default();
        let key: String = key
            .split(|&c| c == 0)
            .next()
            .unwrap_or_default()
            .iter()
            .map(|&c| char::from(c))
            .collect();
        let value = Reader::new(body.payload(data)).pstr().unwrap_or_default();
        if key == "PROGRAMVERSION" {
            song.version = value;
        }
    }
    Ok(())
}

fn read_device(data: &[u8], d: &Chunk) -> Result<Device> {
    let k = kids(data, d)?;
    let desc = leaf(&k, b"DESC").ok_or_else(|| Error::Format("a device without DESC".into()))?;
    let p = desc.payload(data);
    let mut r = Reader::at(p, 5);
    let parent = r.u8()?;
    let id = r.u32()?;
    let name = r.pstr()?;
    r.skip(9)?;
    let type_name = r.pstr()?;
    // A VST3 device's patch body holds the plugin's state as a .vstpreset after 5 bytes.
    let mut vst3_preset = None;
    if type_name.starts_with("vst3.") {
        for c in &k {
            if !c.is(b"PTCH") {
                continue;
            }
            for b in kids(data, c)? {
                let p = b.payload(data);
                if &b.tag == b"BODY" && p.len() > 5 + 48 && &p[5..9] == b"VST3" {
                    vst3_preset = Some(p[5..].to_vec());
                }
            }
        }
    }
    Ok(Device {
        id,
        parent,
        name,
        type_name,
        vst3_preset,
    })
}

fn read_sequencer(data: &[u8], sq: &Chunk, song: &mut Song, limits: Limits) -> Result<()> {
    let k = kids(data, sq)?;
    if let Some(h) = leaf(&k, b"TRDC") {
        let p = h.payload(data);
        let mut r = Reader::at(p, 23);
        let bpm = r.u32()?;
        let num = r.u8()?;
        let den = r.u8()?;
        let mut r = Reader::at(p, 30);
        let left = r.u32()?;
        let right = r.u32()?;
        if bpm > 0 {
            song.tempo_bpm = f64::from(bpm) / 1000.0;
        }
        if num > 0 && den > 0 {
            song.signature = (num, den);
        }
        song.loop_range = (i64::from(left), i64::from(right));
    }
    let ttct = container(&k, b"TTCT").ok_or_else(|| Error::Format("no track list".into()))?;
    let tffm = kids(data, ttct)?;
    let root = container(&tffm, b"TFFM").ok_or_else(|| Error::Format("no track root".into()))?;
    let rk = kids(data, root)?;
    let tfct = container(&rk, b"TFCT").ok_or_else(|| Error::Format("no tracks".into()))?;
    for t in kids(data, tfct)? {
        if t.is(b"TRFM") {
            read_track(data, &t, song, limits)?;
        }
    }
    Ok(())
}

fn read_track(data: &[u8], t: &Chunk, song: &mut Song, limits: Limits) -> Result<()> {
    let k = kids(data, t)?;
    let trdc = leaf(&k, b"TRDC").ok_or_else(|| Error::Format("a track without TRDC".into()))?;
    let device = Reader::at(trdc.payload(data), 9).u32()?;
    let mut track = Track {
        device,
        ..Track::default()
    };
    let transport = device == TRANSPORT;
    if let Some(lanes) = container(&k, b"LNCT") {
        for lane in kids(data, lanes)? {
            if !lane.is(b"LANF") {
                continue;
            }
            let lk = kids(data, &lane)?;
            let param = leaf(&lk, b"LASC").and_then(|c| {
                let p = c.payload(data);
                (p.len() >= 2).then(|| u16::from_be_bytes([p[0], p[1]]))
            });
            let Some(lcct) = container(&lk, b"LCCT") else {
                continue;
            };
            for lcfm in kids(data, lcct)? {
                let ck = kids(data, &lcfm)?;
                let block_lane =
                    leaf(&ck, b"LCAI").is_some_and(|c| c.payload(data).first() == Some(&1));
                let Some(snct) = container(&ck, b"SNCT") else {
                    continue;
                };
                for clip in kids(data, snct)? {
                    read_clip(
                        data, &clip, param, block_lane, transport, &mut track, song, limits,
                    )?;
                }
            }
        }
    }
    if let Some(trrf) = container(&k, b"TRRF") {
        read_recordings(data, trrf, &mut track, &song.blobs)?;
    }
    let recordings = track.recordings.clone();
    for c in &mut track.audio_clips {
        c.recording = if c.recording_name.is_empty() {
            c.recording.filter(|&i| i < recordings.len())
        } else {
            recordings.iter().position(|r| r.name == c.recording_name)
        }
        .or_else(|| (recordings.len() == 1).then_some(0));
    }
    track.note_clips.sort_by_key(|c| c.start);
    track.audio_clips.sort_by_key(|c| c.start);
    if !transport {
        song.tracks.push(track);
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn read_clip(
    data: &[u8],
    clip: &Chunk,
    param: Option<u16>,
    block_lane: bool,
    transport: bool,
    track: &mut Track,
    song: &mut Song,
    limits: Limits,
) -> Result<()> {
    let ck = kids(data, clip)?;
    let Some(snic) = leaf(&ck, b"SNIC") else {
        return Ok(());
    };
    let mut r = Reader::at(snic.payload(data), 5);
    let start = i64::from(r.u32()?);
    let length = i64::from(r.u32()?).max(1);
    if block_lane || leaf(&ck, b"SBLK").is_some() {
        track.block_clips += 1;
        return Ok(());
    }
    if let Some(notes) = leaf(&ck, b"SNTE") {
        let notes = read_notes(notes.payload(data), limits)?;
        track.note_clips.push(NoteClip {
            start,
            length,
            notes,
        });
    } else if let Some(auto) = leaf(&ck, b"SAUT") {
        let points = read_points(auto.payload(data))?;
        match (transport, param) {
            (true, Some(TEMPO_PARAM)) => {
                let index = song.tempo.last().map_or(0, |p| p.clip + 1);
                song.tempo.extend(points.into_iter().map(|(t, v)| Point {
                    tick: start + t,
                    value: v,
                    clip: index,
                }));
            }
            (true, Some(METER_PARAM)) => {
                let index = song.meter.last().map_or(0, |p| p.clip + 1);
                song.meter.extend(points.into_iter().map(|(t, v)| Point {
                    tick: start + t,
                    value: v,
                    clip: index,
                }));
            }
            _ => track.automation_clips += 1,
        }
    } else if let Some(sasf) = container(&ck, b"SASF") {
        // SASF > SCRF > CRCF > ACRC: i32 at 5 = where the recording starts relative to the
        // clip (ticks), then the recording's name at 13, else its index (the last u32).
        let mut found = None;
        for c in kids(data, sasf)? {
            if c.is(b"SCRF") {
                for f in kids(data, &c)? {
                    if f.is(b"CRCF") {
                        let fk = kids(data, &f)?;
                        if let Some(acrc) = leaf(&fk, b"ACRC") {
                            let p = acrc.payload(data);
                            let rel = Reader::at(p, 5).i32()?;
                            let name = Reader::at(p, 13).pstr()?;
                            let index = (p.len() >= 4).then(|| {
                                u32::from_be_bytes([
                                    p[p.len() - 4],
                                    p[p.len() - 3],
                                    p[p.len() - 2],
                                    p[p.len() - 1],
                                ])
                            });
                            found = Some((rel, name, index));
                        }
                    }
                }
            }
        }
        if let Some((rel, recording_name, index)) = found {
            track.audio_clips.push(AudioClip {
                start,
                length,
                offset: -i64::from(rel),
                offset_micros: None,
                // Resolved against the track's recordings once they are read.
                recording: index.map(|i| i as usize),
                recording_name,
            });
        }
    }
    Ok(())
}

/// Notes: u16 count at 7, then per note `varint delta, key, velocity, varint length, byte`.
fn read_notes(p: &[u8], limits: Limits) -> Result<Vec<Note>> {
    let mut r = Reader::at(p, 7);
    let count = usize::from(u16::from_be_bytes([r.u8()?, r.u8()?]));
    if count > limits.clip_notes {
        return Err(Error::TooLarge(format!("a clip of {count} notes")));
    }
    let mut notes = Vec::with_capacity(count);
    let mut tick = 0i64;
    for _ in 0..count {
        tick += r.varint(false)?;
        let key = r.u8()?;
        let velocity = r.u8()?.clamp(1, 127);
        let length = r.varint(false)?.max(1);
        r.skip(1)?;
        if key > 127 {
            return bad(format!("note key {key}"));
        }
        notes.push(Note {
            tick,
            length,
            key,
            velocity,
        });
    }
    Ok(notes)
}

/// Automation points: u32 min, u32 max at 6, u32 count at 14, then per point
/// `signed varint delta, i32 value, 10 bytes`.
fn read_points(p: &[u8]) -> Result<Vec<(i64, i32)>> {
    let mut r = Reader::at(p, 14);
    let count = r.u32()? as usize;
    if count > p.len() {
        return bad(format!("{count} automation points in {} bytes", p.len()));
    }
    let mut out = Vec::with_capacity(count);
    let mut tick = 0i64;
    for _ in 0..count {
        tick += r.varint(true)?;
        let v = r.i32()?;
        r.skip(10)?;
        out.push((tick, v));
    }
    Ok(out)
}

fn read_recordings(data: &[u8], trrf: &Chunk, track: &mut Track, blobs: &[Blob]) -> Result<()> {
    for c in kids(data, trrf)? {
        if !c.is(b"TRRL") {
            continue;
        }
        for e in kids(data, &c)? {
            if !e.is(b"TREF") {
                continue;
            }
            let ek = kids(data, &e)?;
            let Some(info) = leaf(&ek, b"TRRI") else {
                continue;
            };
            let p = info.payload(data);
            let stream = Reader::at(p, 13).u32()?;
            let name = Reader::at(p, 29).pstr()?;
            let blob = blobs
                .iter()
                .position(|b| b.stream == stream)
                .or_else(|| blobs.iter().position(|b| p.windows(16).any(|w| w == b.id)));
            track.recordings.push(Recording { name, blob });
        }
    }
    Ok(())
}

impl Song {
    /// The device with `id`.
    pub fn device(&self, id: u32) -> Option<&Device> {
        self.devices.iter().find(|d| d.id == id)
    }

    /// The tempo map: the song tempo at tick 0, then the automation. Points of one clip ramp to
    /// each other; between clips the last value holds; two points on one tick are a step.
    /// BPM is kept within `min..=max`.
    pub fn tempo_map(&self, min: f64, max: f64) -> Vec<TempoChange> {
        let bpm = |v: i32| (f64::from(v) / 1000.0).clamp(min, max);
        let mut out = vec![TempoChange {
            tick: 0,
            bpm: self.tempo_bpm.clamp(min, max),
            ramp: false,
        }];
        let mut points: Vec<Point> = self.tempo.iter().copied().filter(|p| p.tick >= 0).collect();
        points.sort_by_key(|p| p.tick);
        for (i, p) in points.iter().enumerate() {
            let next = points.get(i + 1);
            let ramp =
                next.is_some_and(|n| n.clip == p.clip && n.tick > p.tick && n.value != p.value);
            let change = TempoChange {
                tick: p.tick,
                bpm: bpm(p.value),
                ramp,
            };
            match out.last_mut() {
                Some(last) if last.tick == p.tick => *last = change,
                _ => out.push(change),
            }
        }
        // Drop changes that change nothing.
        let mut tidy: Vec<TempoChange> = Vec::with_capacity(out.len());
        for c in out {
            let same = tidy
                .last()
                .is_some_and(|l| !l.ramp && !c.ramp && (l.bpm - c.bpm).abs() < 1e-9);
            if !same {
                tidy.push(c);
            }
        }
        if let Some(last) = tidy.last_mut() {
            last.ramp = false;
        }
        tidy
    }

    /// The meter map: the song signature at bar 1, then each automation value from the bar
    /// it starts in (a change inside a bar moves to the next bar line, noted in `warnings`).
    pub fn meter_map(&self, warnings: &mut Vec<String>) -> Vec<MeterChange> {
        let (num, den) = self.signature;
        let mut out = vec![MeterChange { bar: 1, num, den }];
        let mut points: Vec<Point> = self.meter.iter().copied().filter(|p| p.tick >= 0).collect();
        points.sort_by_key(|p| p.tick);
        // Walk bar by bar: `at` is the tick where bar `bar` starts under the current meter.
        let (mut bar, mut at) = (1u32, 0i64);
        for p in points {
            let num = (p.value & 0xFF) as u8;
            let den = ((p.value >> 8) & 0xFF) as u8;
            if num == 0 || !matches!(den, 1 | 2 | 4 | 8 | 16 | 32) {
                warnings.push(format!("a time signature of {num}/{den} was left out"));
                continue;
            }
            let cur = *out.last().unwrap_or(&MeterChange {
                bar: 1,
                num: 4,
                den: 4,
            });
            let bar_len = bar_ticks(cur.num, cur.den);
            let skip = (p.tick - at).max(0);
            let whole = skip.div_euclid(bar_len);
            let mut target_bar = bar.saturating_add(u32::try_from(whole).unwrap_or(u32::MAX));
            let mut target_at = at.saturating_add(whole.saturating_mul(bar_len));
            if target_at < p.tick {
                target_bar = target_bar.saturating_add(1);
                target_at = target_at.saturating_add(bar_len);
                warnings.push(format!(
                    "the change to {num}/{den} inside bar {} starts at bar {target_bar}",
                    target_bar - 1
                ));
            }
            bar = target_bar;
            at = target_at;
            match out.last_mut() {
                Some(last) if last.bar == bar => {
                    last.num = num;
                    last.den = den;
                }
                Some(last) if last.num == num && last.den == den => {}
                _ => out.push(MeterChange { bar, num, den }),
            }
        }
        out
    }
}

/// Seconds from tick 0 to `tick` under `map` (a tempo map as [`Song::tempo_map`] makes it).
pub fn seconds_at(map: &[TempoChange], tick: i64) -> f64 {
    let mut secs = 0.0;
    for (i, c) in map.iter().enumerate() {
        if tick <= c.tick {
            break;
        }
        let end = map.get(i + 1).map_or(tick, |n| n.tick.min(tick));
        let beats = (end - c.tick) as f64 / PPQ as f64;
        let b1 = match map.get(i + 1) {
            Some(n) if c.ramp => {
                // Linear in BPM over ticks: the BPM at `end`.
                let span = (n.tick - c.tick) as f64;
                c.bpm + (n.bpm - c.bpm) * ((end - c.tick) as f64 / span)
            }
            _ => c.bpm,
        };
        secs += if (b1 - c.bpm).abs() < 1e-9 {
            beats * 60.0 / c.bpm
        } else {
            // Integral of 60 / bpm(x) over the beats of a linear ramp.
            beats * 60.0 * (b1 / c.bpm).ln() / (b1 - c.bpm)
        };
    }
    secs
}

/// Ticks in a bar of `num/den`.
pub fn bar_ticks(num: u8, den: u8) -> i64 {
    i64::from(num) * PPQ * 4 / i64::from(den.max(1))
}

/// The Atomik instrument a Reason instrument device is closest to (a type id), or `None` for
/// a device that is not an instrument (a mixer channel, an effect).
pub fn closest_instrument(device: &Device) -> Option<&'static str> {
    let t = device.type_name.to_ascii_lowercase();
    let has = |s: &str| t.contains(s);
    if device.type_name == DISK_CHANNEL || has("mixer") {
        return None;
    }
    Some(
        if has("redrum") || has("kong") || has("umpf") || has("drum") || has("beat") {
            "atomik.drum-machine"
        } else if has("nnxt")
            || has("nn19")
            || has("nn-19")
            || has("mimic")
            || has("sampler")
            || has("dr. octo")
            || has("rex")
        {
            "atomik.sampler"
        } else if has("europa") || has("malstr") || has("wavetable") || has("grain") {
            "atomik.wavetable-synth"
        } else if has("px7") || has(" fm ") || has("fm synth") {
            "atomik.fm-synth"
        } else if has("organ") || has("radical piano") || has("piano") {
            "atomik.organ"
        } else {
            "atomik.poly-synth"
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song_with_tempo(points: &[(i64, i32, usize)]) -> Song {
        Song {
            tempo_bpm: 120.0,
            signature: (4, 4),
            tempo: points
                .iter()
                .map(|&(tick, value, clip)| Point { tick, value, clip })
                .collect(),
            ..Song::default()
        }
    }

    #[test]
    fn tempo_steps_and_ramps_like_the_fixture() {
        // Fixture 03: 120 until bar 3, step to 140, then a ramp 140 -> 100 from bar 5.
        let bar = 4 * PPQ;
        let s = song_with_tempo(&[
            (3840, 120_000, 0),
            (2 * bar, 120_000, 0),
            (2 * bar, 140_000, 0),
            (4 * bar, 140_000, 1),
            (6 * bar + 3 * PPQ, 100_000, 1),
        ]);
        let map = s.tempo_map(20.0, 999.0);
        assert_eq!(
            map,
            vec![
                TempoChange {
                    tick: 0,
                    bpm: 120.0,
                    ramp: false
                },
                TempoChange {
                    tick: 2 * bar,
                    bpm: 140.0,
                    ramp: false
                },
                TempoChange {
                    tick: 4 * bar,
                    bpm: 140.0,
                    ramp: true
                },
                TempoChange {
                    tick: 6 * bar + 3 * PPQ,
                    bpm: 100.0,
                    ramp: false
                },
            ]
        );
    }

    #[test]
    fn a_meter_change_inside_a_bar_moves_to_the_next_bar() {
        let s = Song {
            signature: (4, 4),
            meter: vec![Point {
                tick: 6 * 4 * PPQ + 3 * PPQ,
                value: (4 << 8) | 3,
                clip: 0,
            }],
            ..Song::default()
        };
        let mut w = Vec::new();
        let map = s.meter_map(&mut w);
        assert_eq!(
            map,
            vec![
                MeterChange {
                    bar: 1,
                    num: 4,
                    den: 4
                },
                MeterChange {
                    bar: 8,
                    num: 3,
                    den: 4
                }
            ]
        );
        assert_eq!(w.len(), 1);
    }

    #[test]
    fn notes_decode_like_fixture_02() {
        let p = [
            0xBC, 0x02, 0, 0, 0, 0, 0, 0, 4, 0x00, 0x3C, 0x64, 0x87, 0xC0, 0x00, 0x00, 0xF8, 0x00,
            0x3E, 0x40, 0x86, 0xC8, 0x00, 0x00, 0xF8, 0x00, 0x40, 0x7F, 0x85, 0xD0, 0x00, 0x00,
            0xF8, 0x00, 0x43, 0x01, 0x84, 0xD8, 0x00, 0x00, 0, 0, 0, 0, 0,
        ];
        let n = read_notes(&p, Limits::default()).unwrap();
        let got: Vec<(i64, u8, u8, i64)> = n
            .iter()
            .map(|n| (n.tick, n.key, n.velocity, n.length))
            .collect();
        assert_eq!(
            got,
            vec![
                (0, 60, 100, 122_880),
                (15_360, 62, 64, 107_520),
                (30_720, 64, 127, 92_160),
                (46_080, 67, 1, 76_800)
            ]
        );
    }

    #[test]
    fn seconds_follow_steps_and_ramps() {
        let map = [
            TempoChange {
                tick: 0,
                bpm: 120.0,
                ramp: false,
            },
            TempoChange {
                tick: 4 * PPQ,
                bpm: 60.0,
                ramp: true,
            },
            TempoChange {
                tick: 8 * PPQ,
                bpm: 120.0,
                ramp: false,
            },
        ];
        assert!((seconds_at(&map, 4 * PPQ) - 2.0).abs() < 1e-9);
        // 4 beats ramping 60 -> 120 BPM: 4 * 60 * ln(2) / 60 seconds.
        assert!((seconds_at(&map, 8 * PPQ) - (2.0 + 4.0 * 2f64.ln())).abs() < 1e-9);
        assert!((seconds_at(&map, 9 * PPQ) - (2.5 + 4.0 * 2f64.ln())).abs() < 1e-9);
    }

    #[test]
    fn instruments_map_to_their_closest_atomik_type() {
        let d = |t: &str| Device {
            id: 1,
            parent: 0xFF,
            name: String::new(),
            type_name: t.into(),
            vst3_preset: None,
        };
        assert_eq!(
            closest_instrument(&d("SubTractor Analog Synth")),
            Some("atomik.poly-synth")
        );
        assert_eq!(
            closest_instrument(&d("Redrum Drum Computer")),
            Some("atomik.drum-machine")
        );
        assert_eq!(
            closest_instrument(&d("NNXT Digital Sampler")),
            Some("atomik.sampler")
        );
        assert_eq!(
            closest_instrument(&d("se.propellerheads.Europa")),
            Some("atomik.wavetable-synth")
        );
        assert_eq!(closest_instrument(&d(DISK_CHANNEL)), None);
    }
}
