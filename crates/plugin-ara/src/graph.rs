//! The graph of an ARA document and the planner that turns a change of the song into an ordered
//! list of edits for the plug-in.
//!
//! A [`GraphSpec`] describes everything the plug-in is told about: the document's name, one
//! musical context (the song's tempo and meter), the region sequences (tracks), the audio
//! sources (files), the audio modifications (the plug-in's edit state of one source) and the
//! playback regions (a span of a modification placed on a sequence). Every object has an id of
//! the caller's choosing; the plug-in never sees those ids.
//!
//! [`plan`] compares the graph the plug-in holds with the graph the song now has and returns the
//! [`GraphOp`]s that turn one into the other, in an order the interface accepts:
//!
//! 1. regions that go away or must be made again, then modifications and sources that are
//!    destroyed, then sequences and the context (children before their parents);
//! 2. the context, sequences, sources, modifications and regions that are new or changed
//!    (parents before their children);
//! 3. objects that live on only in the undo history are deactivated last, modifications before
//!    their source.
//!
//! An object whose identity cannot change in place (the persistent id of a source or a
//! modification, the source of a modification, the modification of a region) is destroyed and
//! made again, with everything that hangs from it. [`apply_ops`] is the pure twin of the plug-in:
//! it applies the edits to a graph and refuses any that the interface would refuse, so the order
//! of a plan is checked by applying it. No `unsafe`, no plug-in.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

macro_rules! id_type {
    ($(#[$m:meta])* $name:ident) => {
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        pub struct $name(pub u64);
    };
}

id_type!(
    /// The caller's id of a region sequence.
    SequenceId
);
id_type!(
    /// The caller's id of an audio source.
    SourceId
);
id_type!(
    /// The caller's id of an audio modification.
    ModificationId
);
id_type!(
    /// The caller's id of a playback region.
    RegionId
);

/// A colour: red, green and blue, one byte each.
pub type Color = [u8; 3];

/// The longest persistent id, in bytes.
pub const MAX_PERSISTENT_ID: usize = 1024;

/// One point of the tempo map: the quarter note position reached at a frame of the song.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TempoPoint {
    /// The frame, at the document's rate.
    pub frame: i64,
    /// The position in quarter notes.
    pub quarter: f64,
}

/// A time signature from a quarter note position on.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BarPoint {
    /// Where it starts, in quarter notes.
    pub quarter: f64,
    /// Beats per bar.
    pub numerator: u32,
    /// The note value of a beat.
    pub denominator: u32,
}

/// The song's musical context: its tempo and meter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContextSpec {
    /// The context's name.
    pub name: String,
    /// The tempo map, in frame order.
    pub tempo: Vec<TempoPoint>,
    /// The meter map, in quarter note order.
    pub bars: Vec<BarPoint>,
}

/// A region sequence: an ordered group of regions, a track of the song.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SequenceSpec {
    /// The sequence's name.
    pub name: String,
    /// Its position among the sequences.
    pub order: i32,
    /// Its colour, when it has one.
    pub color: Option<Color>,
}

/// An audio source: one audio file the plug-in may read.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceSpec {
    /// The id that stays the same across saves: 7-bit ASCII, unique among the sources.
    pub persistent: String,
    /// The source's name.
    pub name: String,
    /// Where the file is, for the host's own [`crate::SourceOpener`]: the plug-in never sees it.
    pub path: PathBuf,
    /// The length in frames.
    pub frames: u64,
    /// The sample rate in hertz.
    pub rate: u32,
    /// The number of channels.
    pub channels: u16,
    /// The source lives on only in the undo history: the plug-in was told to deactivate it.
    pub dormant: bool,
}

/// An audio modification: the plug-in's edit state of one source.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModificationSpec {
    /// The source it edits.
    pub source: SourceId,
    /// The id that stays the same across saves: 7-bit ASCII, unique among the modifications.
    pub persistent: String,
    /// The modification's name.
    pub name: String,
    /// A hint for a new modification: it starts as a copy of this one. Read by [`plan`] only
    /// when the modification is new; the graph the plug-in holds never carries a hint.
    pub clone_of: Option<ModificationId>,
    /// The modification lives on only in the undo history.
    pub dormant: bool,
}

/// A playback region: a span of a modification placed on a sequence.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RegionSpec {
    /// The modification it plays.
    pub modification: ModificationId,
    /// The sequence it belongs to.
    pub sequence: SequenceId,
    /// Where it starts in the modification, in frames.
    pub mod_start: u64,
    /// Its length in frames (the same in the modification and in the song: no time stretch).
    pub frames: u64,
    /// Where it starts in the song, in frames.
    pub play_start: u64,
    /// The region's name.
    pub name: String,
    /// Its colour, when it has one.
    pub color: Option<Color>,
}

/// Everything the plug-in is told about, or everything the song says.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GraphSpec {
    /// The document's name.
    pub name: String,
    /// The musical context; none while the plug-in holds none.
    pub context: Option<ContextSpec>,
    /// The region sequences.
    pub sequences: BTreeMap<SequenceId, SequenceSpec>,
    /// The audio sources.
    pub sources: BTreeMap<SourceId, SourceSpec>,
    /// The audio modifications.
    pub modifications: BTreeMap<ModificationId, ModificationSpec>,
    /// The playback regions.
    pub regions: BTreeMap<RegionId, RegionSpec>,
}

/// One edit of the document, in the order the interface needs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum GraphOp {
    /// Renames the document.
    SetDocument {
        /// The new name.
        name: String,
    },
    /// Creates the musical context, or updates it (its name, tempo and meter).
    PutContext {
        /// The context.
        spec: ContextSpec,
    },
    /// Destroys the musical context (no sequence may be left).
    DropContext,
    /// Creates a region sequence or updates its properties.
    PutSequence {
        /// The sequence.
        id: SequenceId,
        /// Its properties.
        spec: SequenceSpec,
    },
    /// Destroys a region sequence (no region may be left on it).
    DropSequence {
        /// The sequence.
        id: SequenceId,
    },
    /// Creates an audio source, updates its properties, or brings a deactivated one back. A
    /// change of nothing but the path makes no call to the plug-in.
    PutSource {
        /// The source.
        id: SourceId,
        /// Its properties (never dormant).
        spec: SourceSpec,
    },
    /// Tells the plug-in the samples of a source changed.
    SourceContentChanged {
        /// The source.
        id: SourceId,
    },
    /// Destroys an audio source, or deactivates it for the undo history.
    DropSource {
        /// The source.
        id: SourceId,
        /// Deactivate instead of destroy: the source and its modifications live on in the
        /// undo history.
        keep_for_undo: bool,
    },
    /// Creates an audio modification, updates it, or brings a deactivated one back.
    PutModification {
        /// The modification.
        id: ModificationId,
        /// Its properties (never dormant).
        spec: ModificationSpec,
    },
    /// Creates an audio modification as a copy of another.
    CloneModification {
        /// The new modification.
        id: ModificationId,
        /// The one it copies.
        from: ModificationId,
        /// Its properties; the source is the source of `from`.
        spec: ModificationSpec,
    },
    /// Destroys an audio modification, or deactivates it for the undo history.
    DropModification {
        /// The modification.
        id: ModificationId,
        /// Deactivate instead of destroy.
        keep_for_undo: bool,
    },
    /// Creates a playback region or updates its properties.
    PutRegion {
        /// The region.
        id: RegionId,
        /// Its properties.
        spec: RegionSpec,
    },
    /// Destroys a playback region.
    DropRegion {
        /// The region.
        id: RegionId,
    },
}

/// True for a persistent id the interface accepts: not empty, 7-bit ASCII, no NUL, bounded.
pub fn valid_persistent(text: &str) -> bool {
    !text.is_empty() && text.len() <= MAX_PERSISTENT_ID && text.is_ascii() && !text.contains('\0')
}

impl GraphSpec {
    /// The graph without the creation hints of its modifications: what the plug-in holds after
    /// the edits that make this graph have been applied.
    pub fn without_hints(&self) -> GraphSpec {
        let mut g = self.clone();
        for m in g.modifications.values_mut() {
            m.clone_of = None;
        }
        g
    }

    /// Why the graph is not one the interface can hold, when it is not: a missing parent, a
    /// persistent id that is empty, not ASCII or used twice, a region on a deactivated
    /// modification, a deactivated source with a modification still active, a number that is
    /// not finite or a source with no channel or no rate.
    ///
    /// # Errors
    /// The first problem found, in words.
    pub fn check(&self) -> Result<(), String> {
        if self.context.is_none() && !self.sequences.is_empty() {
            return Err("a region sequence needs the musical context".to_string());
        }
        if let Some(c) = &self.context {
            if c.tempo.iter().any(|t| !t.quarter.is_finite()) {
                return Err("a tempo point is not finite".to_string());
            }
            if c.bars
                .iter()
                .any(|b| !b.quarter.is_finite() || b.numerator == 0 || b.denominator == 0)
            {
                return Err("a bar signature is not valid".to_string());
            }
        }
        let mut seen = BTreeSet::new();
        for (id, s) in &self.sources {
            if !valid_persistent(&s.persistent) {
                return Err(format!("source {} has no valid persistent id", id.0));
            }
            if !seen.insert(&s.persistent) {
                return Err(format!(
                    "persistent id {} is used by two sources",
                    s.persistent
                ));
            }
            if s.rate == 0 || s.channels == 0 {
                return Err(format!("source {} has no rate or no channel", id.0));
            }
        }
        let mut seen = BTreeSet::new();
        for (id, m) in &self.modifications {
            if !valid_persistent(&m.persistent) {
                return Err(format!("modification {} has no valid persistent id", id.0));
            }
            if !seen.insert(&m.persistent) {
                return Err(format!(
                    "persistent id {} is used by two modifications",
                    m.persistent
                ));
            }
            let Some(s) = self.sources.get(&m.source) else {
                return Err(format!("modification {} has no source", id.0));
            };
            if s.dormant && !m.dormant {
                return Err(format!(
                    "modification {} is active on a deactivated source",
                    id.0
                ));
            }
        }
        for (id, r) in &self.regions {
            match self.modifications.get(&r.modification) {
                None => return Err(format!("region {} has no modification", id.0)),
                Some(m) if m.dormant => {
                    return Err(format!("region {} is on a deactivated modification", id.0));
                }
                Some(_) => {}
            }
            if !self.sequences.contains_key(&r.sequence) {
                return Err(format!("region {} has no sequence", id.0));
            }
        }
        Ok(())
    }
}

/// An edit the interface would refuse, with the place of the edit in its list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphError {
    /// The index of the edit in the list.
    pub index: usize,
    /// What was wrong.
    pub text: String,
}

impl std::fmt::Display for GraphError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "edit {}: {}", self.index, self.text)
    }
}

impl std::error::Error for GraphError {}

/// Applies one edit to a graph the way the plug-in would, refusing what the interface refuses.
///
/// # Errors
/// The edit names an object that does not exist, makes one that does, puts an object under a
/// parent that is missing or deactivated, destroys or deactivates an object whose children are
/// alive, changes an identity in place, or repeats a persistent id.
pub fn apply_op(g: &mut GraphSpec, op: &GraphOp) -> Result<(), String> {
    match op {
        GraphOp::SetDocument { name } => g.name.clone_from(name),
        GraphOp::PutContext { spec } => g.context = Some(spec.clone()),
        GraphOp::DropContext => {
            if g.context.is_none() {
                return Err("there is no musical context".to_string());
            }
            if !g.sequences.is_empty() {
                return Err("the musical context still has region sequences".to_string());
            }
            g.context = None;
        }
        GraphOp::PutSequence { id, spec } => {
            if g.context.is_none() {
                return Err("a region sequence needs the musical context".to_string());
            }
            g.sequences.insert(*id, spec.clone());
        }
        GraphOp::DropSequence { id } => {
            if !g.sequences.contains_key(id) {
                return Err(format!("sequence {} does not exist", id.0));
            }
            if g.regions.values().any(|r| r.sequence == *id) {
                return Err(format!("sequence {} still has regions", id.0));
            }
            g.sequences.remove(id);
        }
        GraphOp::PutSource { id, spec } => {
            if spec.dormant {
                return Err("a put of a source makes it active".to_string());
            }
            if !valid_persistent(&spec.persistent) {
                return Err(format!("source {} has no valid persistent id", id.0));
            }
            match g.sources.get(id) {
                Some(old) if old.persistent != spec.persistent => {
                    return Err(format!("the persistent id of source {} changed", id.0));
                }
                Some(_) => {}
                None => {
                    if g.sources.values().any(|s| s.persistent == spec.persistent) {
                        return Err(format!("persistent id {} is in use", spec.persistent));
                    }
                }
            }
            g.sources.insert(*id, spec.clone());
        }
        GraphOp::SourceContentChanged { id } => match g.sources.get(id) {
            None => return Err(format!("source {} does not exist", id.0)),
            Some(s) if s.dormant => return Err(format!("source {} is deactivated", id.0)),
            Some(_) => {}
        },
        GraphOp::DropSource { id, keep_for_undo } => {
            let Some(s) = g.sources.get(id) else {
                return Err(format!("source {} does not exist", id.0));
            };
            let mods = g.modifications.values().filter(|m| m.source == *id);
            if *keep_for_undo {
                if s.dormant {
                    return Err(format!("source {} is already deactivated", id.0));
                }
                if mods.into_iter().any(|m| !m.dormant) {
                    return Err(format!("source {} still has an active modification", id.0));
                }
                if let Some(s) = g.sources.get_mut(id) {
                    s.dormant = true;
                }
            } else {
                if mods.into_iter().next().is_some() {
                    return Err(format!("source {} still has modifications", id.0));
                }
                g.sources.remove(id);
            }
        }
        GraphOp::PutModification { id, spec } => {
            check_modification(g, spec, "put")?;
            match g.modifications.get(id) {
                Some(old) if old.source != spec.source || old.persistent != spec.persistent => {
                    return Err(format!(
                        "modification {} changed its identity in place",
                        id.0
                    ));
                }
                Some(_) => {}
                None => unique_modification(g, &spec.persistent)?,
            }
            let mut spec = spec.clone();
            spec.clone_of = None;
            g.modifications.insert(*id, spec);
        }
        GraphOp::CloneModification { id, from, spec } => {
            check_modification(g, spec, "clone")?;
            if g.modifications.contains_key(id) {
                return Err(format!("modification {} exists", id.0));
            }
            match g.modifications.get(from) {
                None => return Err(format!("modification {} does not exist", from.0)),
                Some(f) if f.dormant => {
                    return Err(format!("modification {} is deactivated", from.0));
                }
                Some(f) if f.source != spec.source => {
                    return Err("a clone is on the source of its original".to_string());
                }
                Some(_) => {}
            }
            unique_modification(g, &spec.persistent)?;
            let mut spec = spec.clone();
            spec.clone_of = None;
            g.modifications.insert(*id, spec);
        }
        GraphOp::DropModification { id, keep_for_undo } => {
            let Some(m) = g.modifications.get(id) else {
                return Err(format!("modification {} does not exist", id.0));
            };
            if g.regions.values().any(|r| r.modification == *id) {
                return Err(format!("modification {} still has regions", id.0));
            }
            if *keep_for_undo {
                if m.dormant {
                    return Err(format!("modification {} is already deactivated", id.0));
                }
                if let Some(m) = g.modifications.get_mut(id) {
                    m.dormant = true;
                }
            } else {
                g.modifications.remove(id);
            }
        }
        GraphOp::PutRegion { id, spec } => {
            match g.modifications.get(&spec.modification) {
                None => {
                    return Err(format!(
                        "modification {} does not exist",
                        spec.modification.0
                    ));
                }
                Some(m) if m.dormant => {
                    return Err(format!(
                        "modification {} is deactivated",
                        spec.modification.0
                    ));
                }
                Some(_) => {}
            }
            if !g.sequences.contains_key(&spec.sequence) {
                return Err(format!("sequence {} does not exist", spec.sequence.0));
            }
            if let Some(old) = g.regions.get(id)
                && old.modification != spec.modification
            {
                return Err(format!("region {} changed its modification in place", id.0));
            }
            g.regions.insert(*id, spec.clone());
        }
        GraphOp::DropRegion { id } => {
            if g.regions.remove(id).is_none() {
                return Err(format!("region {} does not exist", id.0));
            }
        }
    }
    Ok(())
}

fn check_modification(g: &GraphSpec, spec: &ModificationSpec, what: &str) -> Result<(), String> {
    if spec.dormant {
        return Err(format!("a {what} of a modification makes it active"));
    }
    if !valid_persistent(&spec.persistent) {
        return Err("a modification needs a valid persistent id".to_string());
    }
    match g.sources.get(&spec.source) {
        None => Err(format!("source {} does not exist", spec.source.0)),
        Some(s) if s.dormant => Err(format!("source {} is deactivated", spec.source.0)),
        Some(_) => Ok(()),
    }
}

fn unique_modification(g: &GraphSpec, persistent: &str) -> Result<(), String> {
    if g.modifications.values().any(|m| m.persistent == persistent) {
        Err(format!("persistent id {persistent} is in use"))
    } else {
        Ok(())
    }
}

/// Applies a list of edits to a graph, in order.
///
/// # Errors
/// The first edit [`apply_op`] refuses, with its index.
pub fn apply_ops(start: &GraphSpec, ops: &[GraphOp]) -> Result<GraphSpec, GraphError> {
    let mut g = start.clone();
    for (index, op) in ops.iter().enumerate() {
        apply_op(&mut g, op).map_err(|text| GraphError { index, text })?;
    }
    Ok(g)
}

/// The edits that turn the graph `old` the plug-in holds into the graph `new` the song has, in
/// an order the interface accepts (see the module docs). Both graphs must pass
/// [`GraphSpec::check`]. Applying the result to `old` gives `new` without its creation hints.
pub fn plan(old: &GraphSpec, new: &GraphSpec) -> Vec<GraphOp> {
    let mut ops = Vec::new();
    if old.name != new.name {
        ops.push(GraphOp::SetDocument {
            name: new.name.clone(),
        });
    }

    // What cannot change in place is destroyed and made again, with its children.
    let source_gone: BTreeSet<SourceId> = old
        .sources
        .iter()
        .filter(|(id, s)| {
            new.sources
                .get(id)
                .is_none_or(|n| n.persistent != s.persistent)
        })
        .map(|(id, _)| *id)
        .collect();
    let modification_gone: BTreeSet<ModificationId> = old
        .modifications
        .iter()
        .filter(|(id, m)| {
            new.modifications.get(id).is_none_or(|n| {
                n.source != m.source
                    || n.persistent != m.persistent
                    || source_gone.contains(&m.source)
            })
        })
        .map(|(id, _)| *id)
        .collect();
    let region_gone: BTreeSet<RegionId> = old
        .regions
        .iter()
        .filter(|(id, r)| {
            new.regions.get(id).is_none_or(|n| {
                n.modification != r.modification
                    || modification_gone.contains(&r.modification)
                    || (n.sequence != r.sequence && !new.sequences.contains_key(&r.sequence))
            })
        })
        .map(|(id, _)| *id)
        .collect();

    // Children are destroyed before their parents.
    for id in &region_gone {
        ops.push(GraphOp::DropRegion { id: *id });
    }
    for id in &modification_gone {
        ops.push(GraphOp::DropModification {
            id: *id,
            keep_for_undo: false,
        });
    }
    for id in &source_gone {
        ops.push(GraphOp::DropSource {
            id: *id,
            keep_for_undo: false,
        });
    }
    for id in old
        .sequences
        .keys()
        .filter(|id| !new.sequences.contains_key(id))
    {
        ops.push(GraphOp::DropSequence { id: *id });
    }
    if old.context.is_some() && new.context.is_none() {
        ops.push(GraphOp::DropContext);
    }

    // What the plug-in still holds of the old graph.
    let old_source = |id: &SourceId| old.sources.get(id).filter(|_| !source_gone.contains(id));
    let old_modification = |id: &ModificationId| {
        old.modifications
            .get(id)
            .filter(|_| !modification_gone.contains(id))
    };

    // Which modifications must be put: new ones, changed ones, ones that come back, and ones
    // that stay deactivated but changed (they are brought back for the update and put away
    // again).
    let modification_put: BTreeSet<ModificationId> = new
        .modifications
        .iter()
        .filter(|(id, n)| match old_modification(id) {
            None => true,
            Some(o) => (o.dormant && !n.dormant) || o.name != n.name,
        })
        .map(|(id, _)| *id)
        .collect();
    // Sources likewise; a deactivated source is also brought back for a modification to be put
    // under it.
    let source_put: BTreeSet<SourceId> = new
        .sources
        .iter()
        .filter(|(id, n)| match old_source(id) {
            None => true,
            Some(o) if !o.dormant => source_props_differ(o, n),
            Some(o) => {
                !n.dormant
                    || source_props_differ(o, n)
                    || new
                        .modifications
                        .iter()
                        .any(|(m, nm)| nm.source == **id && modification_put.contains(m))
            }
        })
        .map(|(id, _)| *id)
        .collect();

    if let Some(c) = &new.context
        && old.context.as_ref() != Some(c)
    {
        ops.push(GraphOp::PutContext { spec: c.clone() });
    }
    for (id, n) in &new.sequences {
        if old.sequences.get(id) != Some(n) {
            ops.push(GraphOp::PutSequence {
                id: *id,
                spec: n.clone(),
            });
        }
    }
    for id in &source_put {
        let n = &new.sources[id];
        ops.push(GraphOp::PutSource {
            id: *id,
            spec: SourceSpec {
                dormant: false,
                ..n.clone()
            },
        });
        if let Some(o) = old_source(id)
            && (o.frames, o.rate, o.channels) != (n.frames, n.rate, n.channels)
        {
            ops.push(GraphOp::SourceContentChanged { id: *id });
        }
    }
    for id in &modification_put {
        let n = &new.modifications[id];
        let spec = ModificationSpec {
            dormant: false,
            ..n.clone()
        };
        let original = n.clone_of.filter(|from| {
            from != id
                && old_modification(from).is_some_and(|f| !f.dormant && f.source == n.source)
                && new.modifications.contains_key(from)
        });
        match (old_modification(id), original) {
            (None, Some(from)) => ops.push(GraphOp::CloneModification {
                id: *id,
                from,
                spec,
            }),
            _ => ops.push(GraphOp::PutModification { id: *id, spec }),
        }
    }
    for (id, n) in &new.regions {
        let kept = old.regions.get(id).filter(|_| !region_gone.contains(id));
        if kept != Some(n) {
            ops.push(GraphOp::PutRegion {
                id: *id,
                spec: n.clone(),
            });
        }
    }

    // What lives on only in the undo history is put away last, modifications first.
    for (id, n) in &new.modifications {
        if n.dormant
            && (modification_put.contains(id) || old_modification(id).is_some_and(|o| !o.dormant))
        {
            ops.push(GraphOp::DropModification {
                id: *id,
                keep_for_undo: true,
            });
        }
    }
    for (id, n) in &new.sources {
        if n.dormant && (source_put.contains(id) || old_source(id).is_some_and(|o| !o.dormant)) {
            ops.push(GraphOp::DropSource {
                id: *id,
                keep_for_undo: true,
            });
        }
    }
    ops
}

/// True when two states of a source differ in what the plug-in or the host's opener sees.
fn source_props_differ(a: &SourceSpec, b: &SourceSpec) -> bool {
    a.name != b.name
        || a.path != b.path
        || a.frames != b.frames
        || a.rate != b.rate
        || a.channels != b.channels
}

/// The edits that destroy a whole graph: [`plan`] against the empty graph.
pub fn plan_teardown(graph: &GraphSpec) -> Vec<GraphOp> {
    plan(graph, &GraphSpec::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context() -> ContextSpec {
        ContextSpec {
            name: "Song".into(),
            tempo: vec![TempoPoint {
                frame: 0,
                quarter: 0.0,
            }],
            bars: vec![BarPoint {
                quarter: 0.0,
                numerator: 4,
                denominator: 4,
            }],
        }
    }

    fn source(persistent: &str) -> SourceSpec {
        SourceSpec {
            persistent: persistent.into(),
            name: persistent.into(),
            path: PathBuf::from(format!("{persistent}.wav")),
            frames: 1000,
            rate: 48_000,
            channels: 2,
            dormant: false,
        }
    }

    fn modification(source: u64, persistent: &str) -> ModificationSpec {
        ModificationSpec {
            source: SourceId(source),
            persistent: persistent.into(),
            name: persistent.into(),
            clone_of: None,
            dormant: false,
        }
    }

    fn region(m: u64, q: u64) -> RegionSpec {
        RegionSpec {
            modification: ModificationId(m),
            sequence: SequenceId(q),
            mod_start: 0,
            frames: 100,
            play_start: 50,
            name: "r".into(),
            color: None,
        }
    }

    fn graph() -> GraphSpec {
        let mut g = GraphSpec {
            name: "doc".into(),
            context: Some(context()),
            ..GraphSpec::default()
        };
        g.sequences.insert(
            SequenceId(1),
            SequenceSpec {
                name: "t".into(),
                order: 0,
                color: None,
            },
        );
        g.sources.insert(SourceId(1), source("s1"));
        g.modifications
            .insert(ModificationId(1), modification(1, "m1"));
        g.regions.insert(RegionId(1), region(1, 1));
        g
    }

    #[test]
    fn nothing_changed_plans_nothing() {
        assert!(plan(&graph(), &graph()).is_empty());
    }

    #[test]
    fn a_new_graph_is_made_parents_first_and_torn_down_children_first() {
        let g = graph();
        let make = plan(&GraphSpec::default(), &g);
        let kinds: Vec<&str> = make
            .iter()
            .map(|op| match op {
                GraphOp::SetDocument { .. } => "doc",
                GraphOp::PutContext { .. } => "context",
                GraphOp::PutSequence { .. } => "sequence",
                GraphOp::PutSource { .. } => "source",
                GraphOp::PutModification { .. } => "modification",
                GraphOp::PutRegion { .. } => "region",
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(
            kinds,
            [
                "doc",
                "context",
                "sequence",
                "source",
                "modification",
                "region"
            ]
        );
        assert_eq!(apply_ops(&GraphSpec::default(), &make).unwrap(), g);
        let down = plan_teardown(&g);
        assert_eq!(
            down,
            [
                GraphOp::SetDocument {
                    name: String::new()
                },
                GraphOp::DropRegion { id: RegionId(1) },
                GraphOp::DropModification {
                    id: ModificationId(1),
                    keep_for_undo: false
                },
                GraphOp::DropSource {
                    id: SourceId(1),
                    keep_for_undo: false
                },
                GraphOp::DropSequence { id: SequenceId(1) },
                GraphOp::DropContext,
            ]
        );
        assert_eq!(apply_ops(&g, &down).unwrap(), GraphSpec::default());
    }

    #[test]
    fn a_changed_persistent_id_makes_the_object_and_its_children_again() {
        let a = graph();
        let mut b = graph();
        b.sources.get_mut(&SourceId(1)).unwrap().persistent = "s1-new".into();
        let ops = plan(&a, &b);
        let dropped = ops
            .iter()
            .filter(|op| {
                matches!(
                    op,
                    GraphOp::DropRegion { .. }
                        | GraphOp::DropModification { .. }
                        | GraphOp::DropSource { .. }
                )
            })
            .count();
        assert_eq!(dropped, 3);
        assert_eq!(apply_ops(&a, &ops).unwrap(), b);
    }

    #[test]
    fn a_path_change_alone_is_one_put_and_no_content_change() {
        let a = graph();
        let mut b = graph();
        b.sources.get_mut(&SourceId(1)).unwrap().path = PathBuf::from("moved.wav");
        let ops = plan(&a, &b);
        assert_eq!(ops.len(), 1);
        assert!(matches!(ops[0], GraphOp::PutSource { .. }));
    }

    #[test]
    fn a_changed_length_says_the_content_changed() {
        let a = graph();
        let mut b = graph();
        b.sources.get_mut(&SourceId(1)).unwrap().frames = 2000;
        let ops = plan(&a, &b);
        assert_eq!(ops.len(), 2);
        assert!(matches!(ops[1], GraphOp::SourceContentChanged { .. }));
    }

    #[test]
    fn a_new_modification_with_a_hint_is_a_clone_of_a_live_one() {
        let a = graph();
        let mut b = graph();
        b.modifications.insert(
            ModificationId(2),
            ModificationSpec {
                clone_of: Some(ModificationId(1)),
                ..modification(1, "m2")
            },
        );
        let ops = plan(&a, &b);
        assert!(matches!(ops[0], GraphOp::CloneModification { .. }));
        assert_eq!(apply_ops(&a, &ops).unwrap(), b.without_hints());
        // A hint at something that is not there is a plain creation.
        b.modifications
            .get_mut(&ModificationId(2))
            .unwrap()
            .clone_of = Some(ModificationId(9));
        assert!(matches!(plan(&a, &b)[0], GraphOp::PutModification { .. }));
    }

    #[test]
    fn a_removed_edit_that_the_history_holds_is_deactivated_not_destroyed() {
        let a = graph();
        let mut b = graph();
        b.regions.clear();
        b.modifications.get_mut(&ModificationId(1)).unwrap().dormant = true;
        b.sources.get_mut(&SourceId(1)).unwrap().dormant = true;
        let ops = plan(&a, &b);
        assert_eq!(
            ops,
            [
                GraphOp::DropRegion { id: RegionId(1) },
                GraphOp::DropModification {
                    id: ModificationId(1),
                    keep_for_undo: true
                },
                GraphOp::DropSource {
                    id: SourceId(1),
                    keep_for_undo: true
                },
            ]
        );
        assert_eq!(apply_ops(&a, &ops).unwrap(), b);
        // And back: the source first, then the modification, then the region.
        let back = plan(&b, &a);
        assert!(matches!(back[0], GraphOp::PutSource { .. }));
        assert!(matches!(back[1], GraphOp::PutModification { .. }));
        assert!(matches!(back[2], GraphOp::PutRegion { .. }));
        assert_eq!(apply_ops(&b, &back).unwrap(), a);
    }

    #[test]
    fn the_twin_of_the_plug_in_refuses_what_the_interface_refuses() {
        let g = graph();
        let refuse = |op: GraphOp| apply_ops(&g, &[op]).unwrap_err();
        // Children alive.
        refuse(GraphOp::DropSequence { id: SequenceId(1) });
        refuse(GraphOp::DropModification {
            id: ModificationId(1),
            keep_for_undo: false,
        });
        refuse(GraphOp::DropSource {
            id: SourceId(1),
            keep_for_undo: false,
        });
        refuse(GraphOp::DropSource {
            id: SourceId(1),
            keep_for_undo: true,
        });
        refuse(GraphOp::DropContext);
        // Identity in place.
        refuse(GraphOp::PutSource {
            id: SourceId(1),
            spec: source("other"),
        });
        refuse(GraphOp::PutRegion {
            id: RegionId(1),
            spec: region(2, 1),
        });
        // A persistent id twice, a missing parent, a dormant put.
        refuse(GraphOp::PutSource {
            id: SourceId(2),
            spec: source("s1"),
        });
        refuse(GraphOp::PutModification {
            id: ModificationId(2),
            spec: modification(9, "m9"),
        });
        refuse(GraphOp::PutSource {
            id: SourceId(2),
            spec: SourceSpec {
                dormant: true,
                ..source("s2")
            },
        });
        refuse(GraphOp::DropRegion { id: RegionId(7) });
    }
}
