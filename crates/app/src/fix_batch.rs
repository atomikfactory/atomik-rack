//! One code path for fixes: a fix is **built** as a list of commands, then applied.
//!
//! The one-click fixes of Check Mix, the dynamic cut of the Masking Map and the kick and bass
//! check each have a pure builder here (or in [`crate::kick_bass`]) that reads the song and a
//! finding and returns a [`FixBatch`]: the commands, in order, and the sentence the status line
//! shows. Nothing is applied by the builder. The buttons apply the commands as one undo step, and
//! the assistant's `apply_fix` op compiles the very same commands on a copy of the song
//! ([`FindingFix`] names what a finding fixes), so the button and the assistant cannot drift
//! apart.
//!
//! A builder works on a scratch copy of the song ([`Recorder`]): it applies each command there as
//! it makes it (a new device's key is only known after the model has added it) and keeps the
//! commands. Applying them in order to a song in the state the scratch started in gives the
//! state the scratch ended in. The commands are not one `Command::Batch`: a `Batch` cannot hold
//! the insert commands a fix needs, so the first command starts the undo step and the others
//! join it, as the buttons always did.
//!
//! No fix removes anything of the user's: they add a device or change a parameter of one, so none
//! is destructive.

use crate::kick_bass::{self, Setup, Steps};
use atomik_device_sdk::Registry;
use atomik_dsp::masking::{BANDS, PairScore, band_centre, band_label};
use atomik_dsp::mixcheck::{LOW_MID_CUT_DB, LOW_MID_CUT_Q};
use atomik_model::{
    Cable, Command, ConsoleCommand, DeviceKey, Document, INSERT_SLOTS, InsertEffect, ModelError,
    RackDoc, SocketRef, insert_chain,
};
use atomik_render::mixcheck::Fix as MixFix;

/// The Clipper's type id.
const CLIPPER: &str = "atomik.clipper";
/// How far under the loudest master peak the Clipper's ceiling is set (dB): the Clipper limits sample peaks, so this margin keeps the true peak of the result at or under -1 dBTP.
const CLIPPER_TRIM_DB: f32 = 1.5;
/// The lowest ceiling the Clipper offers (dB).
const CLIPPER_MIN_CEILING: f32 = -24.0;
/// The highest ceiling the Clipper is set to (dB), so it always takes something off.
const CLIPPER_MAX_CEILING: f32 = -0.1;
/// The Gain Tool's type id.
const GAIN_TOOL: &str = "atomik.gain-tool";
/// The Stereo Tool's type id.
const STEREO_TOOL: &str = "atomik.stereo-tool";
/// The Dynamic EQ's type id.
pub(crate) const DYNAMIC_EQ: &str = "atomik.dynamic-eq";
/// The first and last band of the Dynamic EQ a cut may use (the bells).
pub(crate) const BELLS: std::ops::RangeInclusive<usize> = 2..=4;
/// The width of a de-mask band, as a Q (a third of an octave is about 4.3; a little wider is
/// gentler).
const CUT_Q: f32 = 3.0;
/// The shallowest and the deepest cut a de-mask asks for, dB.
const MIN_CUT_DB: f32 = 2.0;
const MAX_CUT_DB: f32 = 6.0;
/// How far under the covering track's average level in the band the cut starts, dB.
const THRESHOLD_BELOW_DB: f32 = 6.0;

/// A fix, built: the commands to apply in order (the first starts the undo step, the others join
/// it) and what the status line says.
#[derive(Debug, Clone, PartialEq)]
pub struct FixBatch {
    /// The commands, in order.
    pub commands: Vec<Command>,
    /// What the fix does, in a sentence.
    pub message: String,
}

/// The scratch copy a fix is built on: a document that takes each command as it is made, and the
/// list of what it took.
pub struct Recorder<'a> {
    document: Document,
    registry: &'a Registry,
    commands: Vec<Command>,
}

impl<'a> Recorder<'a> {
    /// A recorder on a copy of `doc`.
    pub fn new(doc: &RackDoc, registry: &'a Registry) -> Self {
        Self {
            document: Document::new(doc.clone()),
            registry,
            commands: Vec::new(),
        }
    }

    /// The scratch song as it is now.
    pub fn doc(&self) -> &RackDoc {
        self.document.doc()
    }

    /// The registry.
    pub fn registry(&self) -> &Registry {
        self.registry
    }

    /// Applies `command` to the scratch and keeps it.
    ///
    /// # Errors
    /// The model refuses it; nothing is kept.
    pub fn run(&mut self, command: Command) -> Result<(), ModelError> {
        self.document
            .apply(command.clone(), self.registry)
            .map(drop)?;
        self.commands.push(command);
        Ok(())
    }

    /// The finished fix, with its sentence.
    pub fn finish(self, message: String) -> FixBatch {
        FixBatch {
            commands: self.commands,
            message,
        }
    }
}

impl Steps for Recorder<'_> {
    fn doc(&self) -> &RackDoc {
        Recorder::doc(self)
    }

    fn registry(&self) -> &Registry {
        self.registry
    }

    fn run(&mut self, command: Command, _join: bool) -> Result<(), String> {
        Recorder::run(self, command).map_err(|e| e.to_string())
    }
}

/// The name a strip goes by in a message: its source's name, else its key.
pub(crate) fn strip_label(doc: &RackDoc, strip: &DeviceKey) -> String {
    let device = doc
        .console
        .channels
        .iter()
        .find(|c| c.channel == *strip)
        .and_then(|c| c.source.clone())
        .unwrap_or_else(|| strip.clone());
    doc.device(&device)
        .map(|d| d.name.trim().to_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| strip.0.clone())
}

/// Adds a new `type_id` effect at the end of the insert chain of `strip`; the first step of a
/// fix.
fn add_insert(
    rec: &mut Recorder<'_>,
    strip: &DeviceKey,
    type_id: &str,
) -> Result<DeviceKey, String> {
    let name = strip_label(rec.doc(), strip);
    let doc = rec.doc();
    if doc.console.channel_index(strip).is_none()
        && doc.console.bus_index(strip).is_none()
        && doc.console.master.as_ref() != Some(strip)
    {
        return Err(format!(
            "{name} is no longer on the mixer: run the check again"
        ));
    }
    let chain = insert_chain(doc, rec.registry, strip);
    if chain.len() >= INSERT_SLOTS {
        return Err(format!(
            "The insert chain of {name} is full: free a slot first"
        ));
    }
    let before: Vec<DeviceKey> = doc.devices.iter().map(|d| d.key.clone()).collect();
    rec.run(Command::Console(ConsoleCommand::SetInsert {
        channel: strip.clone(),
        slot: chain.len(),
        effect: Some(InsertEffect::New {
            type_id: type_id.to_owned(),
        }),
    }))
    .map_err(|e| format!("Cannot add a device to {name}: {e}"))?;
    rec.doc()
        .devices
        .iter()
        .find(|d| d.type_id == type_id && !before.contains(&d.key))
        .map(|d| d.key.clone())
        .ok_or_else(|| "The device was not added".to_owned())
}

/// Runs the commands after the first step of a fix.
fn run_all(rec: &mut Recorder<'_>, commands: Vec<Command>) -> Result<(), String> {
    for command in commands {
        rec.run(command)
            .map_err(|e| format!("The fix was refused: {e}"))?;
    }
    Ok(())
}

fn set(key: &DeviceKey, param: impl Into<String>, value: f32) -> Command {
    Command::SetParam {
        key: key.clone(),
        param: param.into(),
        value,
        merge: None,
    }
}

// ---------------------------------------------------------------------------- Check Mix

/// Builds the fix of a Check Mix finding on `doc` (see [`crate`]'s mix check: trim, cut the low
/// mids, make mono).
///
/// # Errors
/// The track or device the finding names is gone, the chain is full or the model refuses a step
/// (a sentence for the user; "run the check again" when the song moved on).
pub fn mixcheck_fix_batch(
    doc: &RackDoc,
    registry: &Registry,
    fix: &MixFix,
) -> Result<FixBatch, String> {
    let mut rec = Recorder::new(doc, registry);
    let message = match fix {
        MixFix::Trim { strip, device, db } => fix_trim(&mut rec, strip, device, *db)?,
        MixFix::CutLowMids { channel, hz } => fix_cut(&mut rec, channel, *hz)?,
        MixFix::MonoLow { channel } => fix_mono(&mut rec, channel)?,
    };
    Ok(rec.finish(message))
}

fn fix_trim(
    rec: &mut Recorder<'_>,
    strip: &DeviceKey,
    device: &DeviceKey,
    db: f32,
) -> Result<String, String> {
    let name = strip_label(rec.doc(), strip);
    let chain = insert_chain(rec.doc(), rec.registry, strip);
    let slot = chain.iter().position(|k| k == device).ok_or_else(|| {
        format!("The device is no longer on the chain of {name}: run the check again")
    })?;
    let device_name = rec
        .doc()
        .device(device)
        .map_or_else(|| device.0.clone(), |d| d.name.clone());
    let gain = add_insert(rec, strip, GAIN_TOOL)?;
    let moved = vec![
        set(&gain, "gain", db),
        Command::Console(ConsoleCommand::MoveInsert {
            channel: strip.clone(),
            from: chain.len(),
            to: slot,
        }),
    ];
    run_all(rec, moved)?;
    Ok(format!(
        "Trimmed {db:+.1} dB before {device_name} on {name}: a Gain Tool is insert {} of the chain",
        slot + 1
    ))
}

/// A Dynamic EQ on the chain of `channel` with a free bell band.
fn free_bell(rec: &Recorder<'_>, channel: &DeviceKey) -> Option<(DeviceKey, usize)> {
    let doc = rec.doc();
    insert_chain(doc, rec.registry, channel)
        .into_iter()
        .filter(|k| doc.device(k).is_some_and(|d| d.type_id == DYNAMIC_EQ))
        .find_map(|k| {
            let band = BELLS.clone().find(|b| {
                doc.param_value(&k, &format!("band{b}.on"), rec.registry)
                    .is_some_and(|v| v < 0.5)
            })?;
            Some((k, band))
        })
}

fn fix_cut(rec: &mut Recorder<'_>, channel: &DeviceKey, hz: f32) -> Result<String, String> {
    let name = strip_label(rec.doc(), channel);
    let (device, band, added) = match free_bell(rec, channel) {
        Some((device, band)) => (device, band, false),
        None => (add_insert(rec, channel, DYNAMIC_EQ)?, *BELLS.start(), true),
    };
    let p = |param: &str| format!("band{band}.{param}");
    let commands = vec![
        set(&device, p("freq"), hz.clamp(20.0, 20_000.0)),
        set(&device, p("q"), LOW_MID_CUT_Q),
        set(&device, p("gain"), LOW_MID_CUT_DB),
        set(&device, p("range"), 0.0),
        set(&device, p("source"), 0.0),
        set(&device, p("channel"), 0.0),
        set(&device, p("on"), 1.0),
    ];
    run_all(rec, commands)?;
    Ok(format!(
        "Cut {:.0} dB at {hz:.0} Hz on {name}: Dynamic EQ band {band}{}",
        -LOW_MID_CUT_DB,
        if added { " (new device)" } else { "" }
    ))
}

fn fix_mono(rec: &mut Recorder<'_>, channel: &DeviceKey) -> Result<String, String> {
    let name = strip_label(rec.doc(), channel);
    let tool = add_insert(rec, channel, STEREO_TOOL)?;
    run_all(rec, vec![set(&tool, "mono", 1.0)])?;
    Ok(format!(
        "Made {name} mono: a Stereo Tool with Mono on is at the end of its inserts"
    ))
}

/// Builds the Clipper the peaks finding offers: one on the end of the master's inserts, its
/// ceiling 1.5 dB under the loudest peak the check found (`peak_db`; hard curve, 4x
/// oversampling). A master that has a Clipper already gets no command (the sentence says so).
///
/// # Errors
/// The song has no master or its chain is full.
pub fn clipper_fix_batch(
    doc: &RackDoc,
    registry: &Registry,
    peak_db: f32,
) -> Result<FixBatch, String> {
    let master = doc
        .console
        .master
        .clone()
        .ok_or("The song has no master: run the check again")?;
    let chain = insert_chain(doc, registry, &master);
    let mut rec = Recorder::new(doc, registry);
    if chain
        .iter()
        .any(|k| doc.device(k).is_some_and(|d| d.type_id == CLIPPER))
    {
        return Ok(rec.finish("The master has a Clipper already: set its ceiling there".to_owned()));
    }
    let ceiling = (peak_db - CLIPPER_TRIM_DB).clamp(CLIPPER_MIN_CEILING, CLIPPER_MAX_CEILING);
    let clipper = add_insert(&mut rec, &master, CLIPPER)?;
    run_all(
        &mut rec,
        vec![
            set(&clipper, "ceiling", ceiling),
            set(&clipper, "curve", 0.0),
            set(&clipper, "oversample", 2.0),
        ],
    )?;
    Ok(rec.finish(format!(
        "Added a Clipper to the master: ceiling {ceiling:.1} dB, hard curve, 4x oversampling"
    )))
}

// ---------------------------------------------------------------------------- Masking Map

/// A track of a masking pair: its channel and the name it was listed under.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaskSide {
    /// The channel strip.
    pub channel: DeviceKey,
    /// The name of the track.
    pub name: String,
}

/// What a de-mask did (see [`demask_fix_batch`]).
#[derive(Debug, Clone, PartialEq)]
pub struct DemaskReport {
    /// The Dynamic EQ that got the band.
    pub device: DeviceKey,
    /// Its band (2 to 4).
    pub band: usize,
    /// Whether the device was added (it was already on the chain otherwise).
    pub added: bool,
    /// The centre of the band, Hz.
    pub freq: f32,
    /// The cut, dB (negative).
    pub range_db: f32,
    /// Where the cut starts, dB.
    pub threshold_db: f32,
}

/// The Dynamic EQ on the insert chain of `channel` that can take a band keyed from `masker`: the
/// free bell band (2 to 4) it has, with the device.
fn demask_target(
    rec: &Recorder<'_>,
    channel: &DeviceKey,
    masker: &DeviceKey,
) -> Option<(DeviceKey, usize)> {
    let doc = rec.doc();
    insert_chain(doc, rec.registry, channel)
        .into_iter()
        .filter(|k| doc.device(k).is_some_and(|d| d.type_id == DYNAMIC_EQ))
        .filter(|k| {
            // The key is free or already the masker's.
            let keyed = |socket: &str| {
                doc.cables
                    .iter()
                    .find(|c| c.to.device == *k && c.to.socket == socket)
            };
            keyed("sc_in_l").is_none_or(|c| c.from.device == *masker)
        })
        .find_map(|k| {
            let band = BELLS.clone().find(|n| {
                doc.param_value(&k, &format!("band{n}.on"), rec.registry)
                    .is_some_and(|v| v < 0.5)
            })?;
            Some((k, band))
        })
}

/// Builds the dynamic cut that makes `covered` yield to `covering` in `band` of the pair `pair`:
/// a Dynamic EQ on the covered channel's chain (one with a free bell band and a free or the same
/// key, else a new one at the end), its key cabled from the covering channel's insert send, and a
/// free bell band switched on at the centre of the band, listening to the key, with a cut of half
/// the lead the covering track has there (2 to 6 dB) that starts 6 dB under the covering track's
/// average level in the band.
///
/// # Errors
/// There is no such band, a track is no longer a channel, the insert chain is full or the model
/// refuses a step.
pub fn demask_fix_batch(
    doc: &RackDoc,
    registry: &Registry,
    (covered, covering): (&MaskSide, &MaskSide),
    pair: &PairScore,
    band: usize,
) -> Result<(FixBatch, DemaskReport), String> {
    if band >= BANDS {
        return Err("There is no such band".to_owned());
    }
    for t in [covered, covering] {
        if doc.console.channel_index(&t.channel).is_none() {
            return Err(format!(
                "{} is no longer a channel: run the analysis again",
                t.name
            ));
        }
    }
    let freq = band_centre(band).clamp(20.0, 20_000.0);
    let lead = pair.masker_db[band] - pair.masked_db[band];
    let range_db = -(lead * 0.5).clamp(MIN_CUT_DB, MAX_CUT_DB);
    let threshold_db = (pair.masker_db[band] - THRESHOLD_BELOW_DB).clamp(-60.0, -6.0);
    let mut rec = Recorder::new(doc, registry);
    // The device: one on the chain with a free bell and a free (or this) key, else a new one.
    let (device, eq_band, added) = match demask_target(&rec, &covered.channel, &covering.channel) {
        Some((device, eq_band)) => (device, eq_band, false),
        None => {
            let chain = insert_chain(rec.doc(), registry, &covered.channel);
            if chain.len() >= INSERT_SLOTS {
                return Err(format!(
                    "The insert chain of {} is full: free a slot first",
                    covered.name
                ));
            }
            let before: Vec<DeviceKey> = rec.doc().devices.iter().map(|d| d.key.clone()).collect();
            rec.run(Command::Console(ConsoleCommand::SetInsert {
                channel: covered.channel.clone(),
                slot: chain.len(),
                effect: Some(InsertEffect::New {
                    type_id: DYNAMIC_EQ.to_owned(),
                }),
            }))
            .map_err(|e| format!("Cannot add a Dynamic EQ to {}: {e}", covered.name))?;
            let device = rec
                .doc()
                .devices
                .iter()
                .find(|d| d.type_id == DYNAMIC_EQ && !before.contains(&d.key))
                .map(|d| d.key.clone())
                .ok_or("The Dynamic EQ was not added")?;
            (device, *BELLS.start(), true)
        }
    };
    let command = demask_commands(
        rec.doc(),
        &device,
        &covering.channel,
        eq_band,
        [freq, range_db, threshold_db],
    );
    rec.run(command)
        .map_err(|e| format!("Cannot key {} from {}: {e}", covered.name, covering.name))?;
    let report = DemaskReport {
        device,
        band: eq_band,
        added,
        freq,
        range_db,
        threshold_db,
    };
    let message = format!(
        "De-masked {} under {}: Dynamic EQ band {} cuts {:.0} dB at {} when {} is above {:.0} dB{}",
        covered.name,
        covering.name,
        report.band,
        -report.range_db,
        band_label(band),
        covering.name,
        report.threshold_db,
        if added { " (new device)" } else { "" },
    );
    Ok((rec.finish(message), report))
}

/// The batch that cables the key and sets the band.
fn demask_commands(
    doc: &RackDoc,
    device: &DeviceKey,
    masker: &DeviceKey,
    band: usize,
    [freq, range_db, threshold_db]: [f32; 3],
) -> Command {
    let mut batch = Vec::new();
    for (side, to) in [("l", "sc_in_l"), ("r", "sc_in_r")] {
        let want = Cable {
            from: SocketRef {
                device: masker.clone(),
                socket: format!("insert_send_{side}"),
            },
            to: SocketRef {
                device: device.clone(),
                socket: to.to_owned(),
            },
        };
        if !doc.cables.contains(&want) {
            batch.push(Command::Connect(want));
        }
    }
    let p = |name: &str| format!("band{band}.{name}");
    batch.extend([
        set(device, p("freq"), freq),
        set(device, p("q"), CUT_Q),
        set(device, p("gain"), 0.0),
        set(device, p("threshold"), threshold_db),
        set(device, p("range"), range_db),
        set(device, p("source"), 1.0),
        set(device, p("channel"), 0.0),
        set(device, p("on"), 1.0),
    ]);
    Command::Batch(batch)
}

// ---------------------------------------------------------------------------- the three together

/// What a finding of an analysis fixes: the one place the assistant's `apply_fix` and the
/// buttons meet. The analysis store holds one of these for every finding that has a fix.
#[derive(Debug, Clone, PartialEq)]
pub enum FindingFix {
    /// A Check Mix finding's fix.
    MixCheck(MixFix),
    /// The dynamic cut of a masking pair: the covered and the covering track and the pair's
    /// scores. The band is the request's, or the pair's worst.
    Masking {
        /// The track that yields.
        covered: MaskSide,
        /// The track that covers it.
        covering: MaskSide,
        /// The pair's scores.
        pair: Box<PairScore>,
    },
    /// The Clipper on the master the peaks finding offers; `peak_db` is the loudest peak found.
    MasterClipper {
        /// The loudest peak of the master, dB.
        peak_db: f32,
    },
    /// A kick and bass check's fix.
    KickBass {
        /// The two tracks.
        setup: Setup,
        /// The fix.
        fix: kick_bass::Fix,
    },
}

/// Builds the fix of `finding` on `doc`: the same commands the finding's button applies. `band`
/// is only read by a masking finding.
///
/// # Errors
/// The song moved on so the fix no longer applies, or the model refuses a step (a sentence).
pub fn fix_batch(
    doc: &RackDoc,
    registry: &Registry,
    finding: &FindingFix,
    band: Option<usize>,
) -> Result<FixBatch, String> {
    match finding {
        FindingFix::MixCheck(fix) => mixcheck_fix_batch(doc, registry, fix),
        FindingFix::Masking {
            covered,
            covering,
            pair,
        } => demask_fix_batch(
            doc,
            registry,
            (covered, covering),
            pair,
            band.unwrap_or(pair.worst),
        )
        .map(|(batch, _)| batch),
        FindingFix::MasterClipper { peak_db } => clipper_fix_batch(doc, registry, *peak_db),
        FindingFix::KickBass { setup, fix } => {
            kick_bass::fix_batch(doc, registry, setup, fix, doc.sample_rate)
        }
    }
}

/// The commands of a fix applied the way the buttons apply them: the first starts the undo step
/// and each of the others joins it (tests).
#[cfg(test)]
pub(crate) fn replay(doc: &RackDoc, registry: &Registry, commands: &[Command]) -> Document {
    let mut document = Document::new(doc.clone());
    for (i, command) in commands.iter().enumerate() {
        if i == 0 {
            document.apply(command.clone(), registry).unwrap();
        } else {
            document.apply_joined(command.clone(), registry).unwrap();
        }
    }
    document
}
