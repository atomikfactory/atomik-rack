//! Song data and song commands.
//!
//! All times are in ticks ([`atomik_core::PPQ`] per quarter note). The song references rack
//! devices by [`DeviceKey`]; a track belongs to exactly one device: one with a Notes input (a note
//! track), an `atomik.audio-track` (an audio track) or any other device, a console channel or an
//! effect (an automation track, see [`Track::is_automation_only`]).
//!
//! Public types are a stable contract: changes need review.

use crate::DeviceKey;
use crate::automation_rec::WriteMode;
use crate::controller::ControllerLane;
use crate::freeze::Frozen;
use crate::groove::{Groove, QuantizeParams, builtin_groove};
use crate::lane_split::LaneSplit;
use crate::midi_data::MidiData;
use crate::organise::Organisation;
use crate::param_lane::ParamLane;
use crate::takes::TakeGroup;
use crate::theory::Scale;
use crate::warp::WarpSettings;
pub use atomik_core::{BEAT_UNITS, MAX_BEATS_PER_BAR, MeterEvent};
use atomik_core::{MeterTable, Tempo, TempoPoint, TempoTable};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Stable, unique id of a clip within a song (never reused while the song lives).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ClipId(pub u64);

/// One note in a note clip, relative to the clip's content start.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Note {
    /// Start tick relative to the clip content (0 = clip content start).
    pub tick: i64,
    /// Length in ticks (> 0).
    pub length: i64,
    /// MIDI key 0..=127.
    pub key: u8,
    /// Velocity in (0, 1].
    pub velocity: f32,
    /// A muted note stays in the clip (and the editors) but is never played.
    pub muted: bool,
}

impl Note {
    /// An unmuted note.
    pub const fn new(tick: i64, length: i64, key: u8, velocity: f32) -> Self {
        Self {
            tick,
            length,
            key,
            velocity,
            muted: false,
        }
    }
}

/// Interpolation from one automation point to the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Curve {
    /// Linear ramp to the next point.
    Linear,
    /// Hold this value until the next point.
    Step,
    /// A power-curve ramp to the next point: `bend` in `-64..=64` (see
    /// [`atomik_core::bend`]); positive eases in, negative eases out, 0 is a straight line.
    Bend(i8),
}

impl Curve {
    /// True when the segment ramps towards the next point (`Linear` or `Bend`).
    pub fn ramps(self) -> bool {
        !matches!(self, Curve::Step)
    }

    /// The value `x` of the way (`0..=1`) from `v0` to `v1` along a segment of this shape; a
    /// `Step` stays at `v0`. The one place the shapes are evaluated: the player, the display
    /// overlay and the flattening all call it, so they cannot disagree.
    pub fn blend(self, v0: f64, v1: f64, x: f64) -> f64 {
        match self {
            Curve::Linear => v0 + (v1 - v0) * x,
            Curve::Bend(n) => v0 + (v1 - v0) * atomik_core::bend::bend_shape(x, n),
            Curve::Step => v0,
        }
    }
}

/// One automation point, relative to the clip content start.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AutomationPoint {
    /// Tick relative to the clip content.
    pub tick: i64,
    /// Plain parameter value (clamped by the descriptor).
    pub value: f32,
    /// Segment shape towards the next point.
    pub curve: Curve,
}

/// The shape of an audio fade (and of a crossfade).
///
/// `eval(t)` is the gain of a fade-in at position `t` in `[0, 1]` (0 at its start, 1 at its
/// end); a fade-out mirrors it (`eval(1 - t)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FadeCurve {
    /// Gain ramps linearly with position.
    Linear,
    /// Gain follows a quarter sine (`sin(t * pi / 2)` in, mirrored out), so two crossfading
    /// clips keep constant power.
    EqualPower,
    /// Gain follows `t * t`: a slow start and a fast finish in, the natural decay out.
    Exponential,
    /// Gain follows `t * t * (3 - 2 * t)`: slow at both ends, fastest in the middle.
    SCurve,
}

impl FadeCurve {
    /// Every curve, in menu order.
    pub const ALL: [FadeCurve; 4] = [
        FadeCurve::Linear,
        FadeCurve::EqualPower,
        FadeCurve::Exponential,
        FadeCurve::SCurve,
    ];

    /// The reference gain at position `t` (clamped to `[0, 1]`). The engine evaluates the same
    /// curves with platform-independent arithmetic (`sin_quarter` for the quarter sine), so it
    /// differs from this only in the last bit of an equal-power fade.
    pub fn eval(self, t: f64) -> f64 {
        let t = t.clamp(0.0, 1.0);
        match self {
            FadeCurve::Linear => t,
            FadeCurve::EqualPower => (t * std::f64::consts::FRAC_PI_2).sin(),
            FadeCurve::Exponential => t * t,
            FadeCurve::SCurve => t * t * (3.0 - 2.0 * t),
        }
    }

    /// The name used in the project file and by the commands.
    pub fn id(self) -> &'static str {
        match self {
            FadeCurve::Linear => "linear",
            FadeCurve::EqualPower => "equal_power",
            FadeCurve::Exponential => "exponential",
            FadeCurve::SCurve => "s_curve",
        }
    }

    /// The curve called `id` (see [`FadeCurve::id`]).
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.id() == id)
    }

    /// A short label for menus and the inspector.
    pub fn label(self) -> &'static str {
        match self {
            FadeCurve::Linear => "Linear",
            FadeCurve::EqualPower => "Equal power",
            FadeCurve::Exponential => "Exponential",
            FadeCurve::SCurve => "S-curve",
        }
    }
}

/// One breakpoint of a clip's gain envelope.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GainPoint {
    /// Frames from the clip start (audio does not stretch, so it is a time, like a fade).
    pub frame: u64,
    /// Gain in dB at that frame ([`AUDIO_GAIN_DB_MIN`]..=[`AUDIO_GAIN_DB_MAX`]); it multiplies
    /// the clip gain and the fades.
    pub gain_db: f32,
}

/// Most breakpoints of one gain envelope.
pub const MAX_GAIN_POINTS: usize = 512;

/// What an audio clip plays.
///
/// The clip's `start` and `length` stay in ticks; playback runs from `source_offset` for the
/// clip's duration in real time (no stretch unless [`AudioClipContent::warp`] says so), cut at
/// the clip end or the asset end. The
/// clip's own `offset` is always 0 and its `loop_length` always `None`.
///
/// The fades, the gain envelope and the reverse flag all work in *clip time* (frames from the
/// clip start), so reversing a clip leaves its fades and envelope where they are.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioClipContent {
    /// Asset id in [`crate::RackDoc::assets`] (64 lowercase hex digits).
    pub asset: String,
    /// First asset frame played (`<=` the asset's frame count); with `reverse` the lowest
    /// frame played (the clip plays the frames from here up to `source_offset + length`
    /// backwards).
    pub source_offset: u64,
    /// Clip gain in dB (finite, [`AUDIO_GAIN_DB_MIN`]..=[`AUDIO_GAIN_DB_MAX`]).
    pub gain_db: f32,
    /// Fade-in length in frames, from the clip start.
    pub fade_in: u64,
    /// Fade-out length in frames, ending at the clip end.
    pub fade_out: u64,
    /// Shape of the fade-in, and of the fade-out too unless `fade_out_curve` is set.
    pub fade_curve: FadeCurve,
    /// Shape of the fade-out when it differs from `fade_curve`; `None` follows `fade_curve`.
    pub fade_out_curve: Option<FadeCurve>,
    /// Plays the clip's span of the asset backwards.
    pub reverse: bool,
    /// Gain breakpoints in clip time: strictly increasing frames, at most
    /// [`MAX_GAIN_POINTS`]; empty means no envelope. Linear between points, held before the
    /// first and after the last.
    pub envelope: Vec<GainPoint>,
    /// The crossfade this clip makes with the clip it overlaps at its start (see
    /// [`flatten_audio`]): `Some(curve)` crossfades, `None` is a hard cut.
    pub xfade: Option<FadeCurve>,
    /// Warp: follow the song tempo and transpose without changing length (see
    /// [`crate::warp`]). The default plays the asset in real time. A reversed clip can be
    /// warped: the stretched span plays backwards.
    pub warp: WarpSettings,
    /// Per-note pitch edits of the Vocal mode, sorted and disjoint, in asset frames (see
    /// [`crate::pitch_edit`]); empty for none. A clip with edits is always rendered.
    pub pitch_edits: Vec<crate::PitchEdit>,
    /// The ARA edit the clip plays through (see [`crate::ara`]); `None` for a plain clip. Clips
    /// that point at the same edit share it. What the clip plays is [`crate::RackDoc::playing_source`],
    /// not always [`AudioClipContent::asset`].
    pub ara: Option<crate::ara::AraEditId>,
}

impl AudioClipContent {
    /// A plain clip of `asset` from `source_offset`: no gain, fades, envelope or reverse, and
    /// an equal-power crossfade where it overlaps an earlier clip.
    pub fn new(asset: impl Into<String>, source_offset: u64) -> Self {
        Self {
            asset: asset.into(),
            source_offset,
            gain_db: 0.0,
            fade_in: 0,
            fade_out: 0,
            fade_curve: FadeCurve::Linear,
            fade_out_curve: None,
            reverse: false,
            envelope: Vec::new(),
            xfade: Some(FadeCurve::EqualPower),
            warp: WarpSettings::default(),
            pitch_edits: Vec::new(),
            ara: None,
        }
    }

    /// The shape of the fade-out: its own curve, else the fade-in's.
    pub fn out_curve(&self) -> FadeCurve {
        self.fade_out_curve.unwrap_or(self.fade_curve)
    }

    /// The clip with both fades shaped `curve`.
    pub fn with_fade_curve(mut self, curve: FadeCurve) -> Self {
        self.fade_curve = curve;
        self.fade_out_curve = None;
        self
    }

    /// The clip with the fade-in or the fade-out (`out`) shaped `curve`, the other fade keeping
    /// its shape. A fade-out that ends up shaped like the fade-in follows it again.
    pub fn with_fade_shape(mut self, out: bool, curve: FadeCurve) -> Self {
        let keep_out = self.out_curve();
        if out {
            self.fade_out_curve = (curve != self.fade_curve).then_some(curve);
        } else {
            self.fade_curve = curve;
            self.fade_out_curve = (keep_out != curve).then_some(keep_out);
        }
        self
    }

    /// The envelope's linear gain at clip frame `n`, or `None` without an envelope. This is
    /// the reference the engine follows: the points' dB values become amplitudes and the
    /// gain ramps linearly in amplitude between them (a drawn dB curve bends a little between
    /// two points for that reason), held before the first and after the last.
    pub fn envelope_gain_at(&self, n: u64) -> Option<f32> {
        envelope_gain(&self.envelope_linear(), n)
    }

    /// The gain the clip plays frame by frame: see [`PlayedGain`].
    pub fn played_gain(&self, clip_frames: u64) -> PlayedGain {
        PlayedGain {
            gain: atomik_core::db_to_gain(self.gain_db),
            fades: (self.fade_in, self.fade_out),
            curves: (self.fade_curve, self.out_curve()),
            envelope: self.envelope_linear(),
            clip_frames,
        }
    }

    /// The envelope as `(frame, linear gain)` pairs.
    pub fn envelope_linear(&self) -> Vec<(u64, f32)> {
        self.envelope
            .iter()
            .map(|p| (p.frame, atomik_core::db_to_gain(p.gain_db)))
            .collect()
    }
}

/// The reference value of a gain envelope given as `(frame, linear gain)` pairs at frame `n`
/// (see [`AudioClipContent::envelope_gain_at`]); evaluated in `f64`, rounded to `f32`.
pub fn envelope_gain(points: &[(u64, f32)], n: u64) -> Option<f32> {
    let first = points.first()?;
    let k = points.partition_point(|q| q.0 <= n);
    if k == 0 {
        return Some(first.1);
    }
    let a = points[k - 1];
    let Some(b) = points.get(k) else {
        return Some(a.1);
    };
    let t = (n - a.0) as f64 / (b.0 - a.0) as f64;
    Some((f64::from(a.1) + (f64::from(b.1) - f64::from(a.1)) * t) as f32)
}

/// The linear gain an audio clip plays at each frame of its own time: the clip gain times the
/// fades times the envelope (the crossfade with a neighbour is not part of it). Built once with
/// [`AudioClipContent::played_gain`] so a pass over many frames does not rebuild the envelope.
/// This is what a peak of the source reaches at the output.
#[derive(Debug, Clone)]
pub struct PlayedGain {
    gain: f32,
    fades: (u64, u64),
    curves: (FadeCurve, FadeCurve),
    envelope: Vec<(u64, f32)>,
    clip_frames: u64,
}

impl PlayedGain {
    /// The linear gain at clip frame `n`.
    pub fn at(&self, n: u64) -> f32 {
        let fade = flatten::fade_gain_of(n, self.clip_frames, self.fades, self.curves);
        let gain = self.gain * fade;
        envelope_gain(&self.envelope, n).map_or(gain, |e| gain * e)
    }
}

/// The notes of a note clip, shared between copies of the clip: cloning a `NoteList` (and so a
/// [`Clip`], a [`Song`] and the document) copies no note. It reads as a `Vec<Note>`; the first
/// write through a shared list copies it, so a copy is never changed by an edit of another.
#[derive(Clone, Default)]
pub struct NoteList(Arc<Vec<Note>>);

impl NoteList {
    /// An empty list.
    pub fn new() -> Self {
        Self::default()
    }

    /// The notes as an owned `Vec` (without a copy when the list is not shared).
    pub fn into_vec(self) -> Vec<Note> {
        Arc::try_unwrap(self.0).unwrap_or_else(|shared| (*shared).clone())
    }

    /// Whether two lists are the very same allocation (a clone of one another).
    pub fn ptr_eq(a: &Self, b: &Self) -> bool {
        Arc::ptr_eq(&a.0, &b.0)
    }
}

impl std::ops::Deref for NoteList {
    type Target = Vec<Note>;

    fn deref(&self) -> &Vec<Note> {
        &self.0
    }
}

impl std::ops::DerefMut for NoteList {
    fn deref_mut(&mut self) -> &mut Vec<Note> {
        Arc::make_mut(&mut self.0)
    }
}

impl std::fmt::Debug for NoteList {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl PartialEq for NoteList {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || *self.0 == *other.0
    }
}

impl PartialEq<Vec<Note>> for NoteList {
    fn eq(&self, other: &Vec<Note>) -> bool {
        *self.0 == *other
    }
}

impl PartialEq<NoteList> for Vec<Note> {
    fn eq(&self, other: &NoteList) -> bool {
        *self == *other.0
    }
}

impl From<Vec<Note>> for NoteList {
    fn from(notes: Vec<Note>) -> Self {
        Self(Arc::new(notes))
    }
}

impl From<&[Note]> for NoteList {
    fn from(notes: &[Note]) -> Self {
        Self(Arc::new(notes.to_vec()))
    }
}

impl From<NoteList> for Vec<Note> {
    fn from(list: NoteList) -> Self {
        list.into_vec()
    }
}

impl FromIterator<Note> for NoteList {
    fn from_iter<I: IntoIterator<Item = Note>>(iter: I) -> Self {
        Self(Arc::new(iter.into_iter().collect()))
    }
}

impl<'a> IntoIterator for &'a NoteList {
    type Item = &'a Note;
    type IntoIter = std::slice::Iter<'a, Note>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl IntoIterator for NoteList {
    type Item = Note;
    type IntoIter = std::vec::IntoIter<Note>;

    fn into_iter(self) -> Self::IntoIter {
        self.into_vec().into_iter()
    }
}

/// What a clip contains.
#[derive(Debug, Clone, PartialEq)]
pub enum ClipContent {
    /// Notes, sorted by (tick, key).
    Notes(NoteList),
    /// Automation points, sorted by tick, for the lane's parameter.
    Automation(Vec<AutomationPoint>),
    /// Audio from the sample pool (audio lanes only).
    Audio(AudioClipContent),
}

/// A clip placed on a lane.
#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    /// Stable id.
    pub id: ClipId,
    /// Song tick where the clip starts.
    pub start: i64,
    /// Clip length in ticks (> 0).
    pub length: i64,
    /// Content offset in ticks (content tick shown at the clip start).
    pub offset: i64,
    /// If `Some(n)`, the content loops every `n` ticks inside the clip.
    pub loop_length: Option<i64>,
    /// Muted clips do not play.
    pub muted: bool,
    /// The clip's own name (see [`clip_name_ok`]); `None` shows the generated label. Cosmetic.
    pub name: Option<String>,
    /// The clip's own colour; `None` draws it in its track's colour. Cosmetic.
    pub color: Option<[u8; 3]>,
    /// The step grid: `Some` only on a note clip (the model rejects it
    /// on audio and automation clips). It drives swing in [`flatten_notes`] and the step
    /// editor; it never changes the clip's length or notes.
    pub grid: Option<StepGrid>,
    /// The scale the note editors highlight and snap to: `Some` only on a note clip and never
    /// chromatic (no scale is `None`). It never changes the clip's notes or how they play.
    pub scale: Option<Scale>,
    /// Whether a clip without a scale of its own follows the song key in the note editors
    /// (highlight and snap). `true` for every clip unless it opted out; only a note clip can
    /// opt out. It changes nothing about how the clip plays. Saved only when `false`.
    pub follow_song_key: bool,
    /// How many steps a pattern clip rotates the pattern its device plays. Always `0` on a clip
    /// that is not a pattern-select automation clip (a clip of the `pattern` lane of a step
    /// sequencer, a CV sequencer or a drum generator). While the clip plays the device starts
    /// its pattern this many steps in: a clip that begins on a bar line with a 16-step pattern
    /// starts at step `pattern_offset`. At most [`PATTERN_OFFSET_MAX`]; saved only when not zero
    /// (project format 49).
    pub pattern_offset: u8,
    /// Pitch bend, aftertouch and controller lanes, in content ticks: non-empty only on a note
    /// clip (see [`crate::controller`]). Sorted by kind, one lane per kind. They follow the
    /// clip's offset, loop and audible span like its notes do.
    pub controllers: Vec<ControllerLane>,
    /// Device-parameter lanes, in content ticks: non-empty only on a note clip (see
    /// [`crate::param_lane`]). Sorted by `(device, param)`, one lane per param. They follow the
    /// clip like its notes and controller lanes; a track lane of the same param overrides them.
    pub param_lanes: Vec<ParamLane>,
    /// Program changes and SysEx messages a MIDI file import kept, in content ticks: non-empty
    /// only on a note clip (see [`crate::midi_data`]). Nothing plays them; a MIDI file export
    /// writes them back. Shared, so a clip without any costs one pointer.
    pub midi: Arc<MidiData>,
    /// A live groove of the clip's own: its notes play moved and accented by a groove template
    /// of the song and the track's [`Track::groove`] does not touch them. `Some` only on a note
    /// clip. Like the track's, it is applied when the song is flattened, so the stored notes never
    /// change (see [`crate::groove`]). Renaming the groove renames it here; deleting the groove
    /// takes it off the clips.
    pub groove: Option<Arc<TrackGroove>>,
    /// Content.
    pub content: ClipContent,
}

/// The largest [`Clip::pattern_offset`]: a pattern has at most 64 steps, so 63 steps in reach every
/// step of it.
pub const PATTERN_OFFSET_MAX: u8 = 63;

/// The longest clip name, in characters.
pub const MAX_CLIP_NAME_CHARS: usize = 64;

/// True for a name a clip may carry: trimmed, not empty, at most [`MAX_CLIP_NAME_CHARS`]
/// characters, without control characters.
pub fn clip_name_ok(name: &str) -> bool {
    !name.is_empty()
        && name == name.trim()
        && name.chars().count() <= MAX_CLIP_NAME_CHARS
        && !name.chars().any(char::is_control)
}

/// One field of [`SongCommand::SetClipMeta`]: leave it, set it or clear it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum MetaChange<T> {
    /// The clips keep what they have.
    #[default]
    Keep,
    /// Every listed clip gets this value.
    Set(T),
    /// Every listed clip loses its own value (back to the generated label or the track colour).
    Clear,
}

impl<T: Clone> MetaChange<T> {
    /// The value a clip holding `old` has after the change.
    pub fn apply(&self, old: &Option<T>) -> Option<T> {
        match self {
            MetaChange::Keep => old.clone(),
            MetaChange::Set(v) => Some(v.clone()),
            MetaChange::Clear => None,
        }
    }
}

/// The length of one step of a [`StepGrid`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum StepResolution {
    /// 1/8 note: `PPQ / 2` ticks.
    Eighth,
    /// 1/16 note: `PPQ / 4` ticks.
    Sixteenth,
    /// 1/32 note: `PPQ / 8` ticks.
    ThirtySecond,
}

impl StepResolution {
    /// The step length in ticks: 7 680, 3 840 or 1 920 at PPQ 15 360.
    pub fn ticks(self) -> i64 {
        match self {
            StepResolution::Eighth => atomik_core::PPQ / 2,
            StepResolution::Sixteenth => atomik_core::PPQ / 4,
            StepResolution::ThirtySecond => atomik_core::PPQ / 8,
        }
    }
}

/// Fewest steps of a [`StepGrid`].
pub const GRID_STEPS_MIN: u16 = 16;
/// Most steps of a [`StepGrid`].
pub const GRID_STEPS_MAX: u16 = 64;
/// Largest swing of a [`StepGrid`], in percent.
pub const GRID_SWING_MAX: u8 = 75;

/// A step grid on a note clip: the step length, the number of steps the step editor
/// shows and the swing. Swing delays the notes in odd steps; see [`flatten_notes`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StepGrid {
    /// Step length.
    pub resolution: StepResolution,
    /// Number of steps, [`GRID_STEPS_MIN`]..=[`GRID_STEPS_MAX`].
    pub steps: u16,
    /// Swing in percent of half a step, 0..=[`GRID_SWING_MAX`].
    pub swing: u8,
}

impl StepGrid {
    /// Checks the ranges; `Err` says what is wrong.
    pub fn validate(&self) -> Result<(), String> {
        if !(GRID_STEPS_MIN..=GRID_STEPS_MAX).contains(&self.steps) {
            return Err(format!(
                "grid steps {} is outside {GRID_STEPS_MIN}..={GRID_STEPS_MAX}",
                self.steps
            ));
        }
        if self.swing > GRID_SWING_MAX {
            return Err(format!(
                "grid swing {} is outside 0..={GRID_SWING_MAX}",
                self.swing
            ));
        }
        Ok(())
    }

    /// The swing delay in ticks of a note in an odd step: `(swing * s + 100) / 200` with
    /// `s` the step length (swing percent of half a step, rounded half up).
    pub fn swing_ticks(&self) -> i64 {
        (i64::from(self.swing) * self.resolution.ticks() + 100) / 200
    }

    /// The swung start of a note whose content tick is `t`: `t` plus [`StepGrid::swing_ticks`]
    /// when `t mod 2s` lies in `[s, 2s)`, else `t`.
    pub fn swung(&self, t: i64) -> i64 {
        let s = self.resolution.ticks();
        if t.rem_euclid(2 * s) >= s {
            t + self.swing_ticks()
        } else {
            t
        }
    }
}

/// A lane: the note lane, or an automation lane for one parameter of the track's device.
#[derive(Debug, Clone, PartialEq)]
pub enum LaneKind {
    /// Notes into the device's notes input.
    Notes,
    /// Automation of the parameter with this key.
    Automation(String),
    /// Audio clips (the only lane of a track on an `atomik.audio-track` device).
    Audio,
}

/// The most note lanes a track can have.
pub const MAX_NOTE_LANES: usize = 64;

/// The longest note lane name, in characters.
pub const MAX_LANE_NAME_CHARS: usize = 32;

/// A lane with its clips (sorted by start; clips may overlap: later clips win).
#[derive(Debug, Clone, PartialEq)]
pub struct Lane {
    /// Lane kind.
    pub kind: LaneKind,
    /// The name of a note or audio lane (`None` shows the default, see [`Track::lane_label`]).
    /// Always `None` on automation lanes. On an audio lane this is an optional field of
    /// project format 51.
    pub name: Option<String>,
    /// A muted note or audio lane plays nothing (its clips stay and stay editable). A muted
    /// automation lane drives nothing: its param keeps the value it has (muting through the app
    /// first holds the value the lane gave at that moment). On an audio lane this is an
    /// optional field of project format 51.
    pub muted: bool,
    /// A soloed note or audio lane: while any such lane of the track is soloed, only the soloed
    /// lanes play (a muted lane still plays nothing). Always `false` on automation lanes.
    /// Written only when set (an optional field of project format 43; format 51 on an audio
    /// lane).
    pub solo: bool,
    /// The colour of a note or audio lane's clips, over the track's colour and under a clip's
    /// own (`None`: the track's). Always `None` on automation lanes. Written only when set (an
    /// optional field of project format 43; format 51 on an audio lane).
    pub color: Option<[u8; 3]>,
    /// The live groove of a note lane: every note clip of the lane plays moved and accented by
    /// the template of the song, clips added later included. A clip's own groove
    /// ([`Clip::groove`]) wins over it, and it wins over the track's ([`Track::groove`]): the
    /// most specific one plays, they never add up. `None` (the default) leaves the lane to the
    /// track's. Always `None` on automation and audio lanes. Written only when set (an optional
    /// field of project format 51).
    pub groove: Option<TrackGroove>,
    /// The value an automation lane gives its param wherever no clip is audible: before the
    /// first clip, between clips and after the last one (see [`flatten_automation`]). With no
    /// clips the lane holds it for the whole song. `None` (the default) holds the first value
    /// before the first point and the last after the last, as a lane always did. Always `None`
    /// on note and audio lanes.
    ///
    /// [`flatten_automation`]: crate::song::flatten_automation
    pub static_value: Option<f32>,
    /// Clips, sorted by (start, id).
    pub clips: Vec<Clip>,
    /// Stacked takes and their comps (notes and audio lanes only; see [`crate::takes`]). Each
    /// group's compiled comp clips are in `clips`; its takes are not.
    pub take_groups: Vec<TakeGroup>,
}

/// A track bound to one rack device.
#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    /// The device this track plays.
    pub device: DeviceKey,
    /// Track mute.
    pub muted: bool,
    /// Track solo.
    pub solo: bool,
    /// Armed for recording.
    pub armed: bool,
    /// Notes that span the play position start sounding on play, locate and loop wrap. On by
    /// default; a track that plays only from its note starts turns it off.
    pub chase: bool,
    /// Where the track's notes enter, when not at its own device: the top of a stack of note
    /// players above the instrument (see [`crate::WorkflowCommand::CreatePlayer`]). `None` (the
    /// default, and the only value of a track written before project format 31) is the track's
    /// own device. The track stays the instrument's: its channel, its automation and its freeze.
    /// A device that is not in the document any more counts as `None`
    /// ([`crate::RackDoc::notes_entry`]).
    pub notes_to: Option<DeviceKey>,
    /// Direct Record: while recording, the track records the notes its player stack generates
    /// (what the instrument receives) instead of the notes played into the top of the stack. Off
    /// by default; written only when set (project format 39, an optional field).
    pub direct_record: bool,
    /// A live groove: the track plays its notes moved and accented by a groove template of the
    /// song, applied when the song is flattened (see [`crate::groove::groove_notes`]). The notes
    /// stay as they are, and changing the template changes every track that names it. `None` is
    /// the default, and the only value of a track written before project format 43.
    pub groove: Option<TrackGroove>,
    /// How a take played into two armed note lanes is shared between them: the rule of the
    /// track (see [`crate::lane_split`]). `None` (the default) writes the whole take to every
    /// armed lane. Saved with the song (an optional field of project format 51) and always `None`
    /// on audio and automation tracks.
    pub lane_split: Option<LaneSplit>,
    /// The track's own controller data: pitch bend, aftertouch and CC lanes that belong to the
    /// track and not to a note clip, in song ticks (see [`crate::controller`]). They play with the
    /// controllers of the clips ([`flatten_controllers`]) and are edited, recorded and saved like
    /// a clip's lanes; a track that has none is the common case. Always empty on audio and
    /// automation tracks. Written only when set (project format 44).
    pub controllers: Vec<ControllerLane>,
    /// The track is frozen: its instrument and the first effects of its channel's insert chain
    /// are rendered to the audio held here, which plays instead of them (see
    /// [`crate::freeze`]). The clips, the instrument and the effects stay as they were.
    pub frozen: Option<Frozen>,
    /// Lanes: the note lanes first (at least one, up to [`MAX_NOTE_LANES`]; lane 0 is "the"
    /// note lane), then the automation lanes; an audio track has its audio lane alone, and an
    /// automation track (a device without a Notes input) has automation lanes alone. All the
    /// note lanes play the track's device.
    pub lanes: Vec<Lane>,
}

/// The live groove of a track: which template and how much of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackGroove {
    /// A groove of the song or a built-in one ([`Song::groove`]). Renaming the groove renames it
    /// here; deleting the groove takes it off the tracks.
    pub name: String,
    /// How much of the template is applied, in percent: `0..=`[`crate::groove::GROOVE_STRENGTH_MAX`]
    /// (0 plays the notes as they are).
    pub strength: u8,
}

/// A tempo change at a tick: a step to `bpm`, or with `ramp` a linear ramp (in BPM, over ticks)
/// to the next event's BPM. `ramp` on the last event has no meaning and is rejected.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TempoEvent {
    /// Tick where the tempo takes effect.
    pub tick: i64,
    /// Tempo in BPM (20..=999).
    pub bpm: f64,
    /// The tempo ramps linearly to the next event's BPM instead of holding.
    pub ramp: bool,
}

impl TempoEvent {
    /// A step to `bpm` at `tick`.
    pub const fn step(tick: i64, bpm: f64) -> Self {
        Self {
            tick,
            bpm,
            ramp: false,
        }
    }
}

/// A song's tick-to-frame conversion with its tempo map compiled once (see
/// [`Song::frame_clock`]).
#[derive(Debug, Clone)]
pub struct FrameClock {
    table: TempoTable,
    sample_rate: f64,
}

impl FrameClock {
    /// The tick at a song frame (rounded to the nearest tick): the inverse of [`Self::at`].
    pub fn tick_at(&self, frame: u64) -> i64 {
        self.table
            .map()
            .tick(frame as f64, self.sample_rate)
            .round() as i64
    }

    /// The song frame of a tick: what [`Song::frame_at`] returns.
    pub fn at(&self, tick: i64) -> u64 {
        self.table.map().song_frame(tick, self.sample_rate)
    }
}

/// The song: tracks, tempo map, meter, loop.
#[derive(Debug, Clone, PartialEq)]
pub struct Song {
    /// Tracks in display order.
    pub tracks: Vec<Track>,
    /// Tempo changes, sorted by tick; the first is at tick 0 and mirrors `RackDoc::tempo_bpm`.
    pub tempo: Vec<TempoEvent>,
    /// Meter changes, sorted by bar; the first is at bar 1. Changes happen on bar lines.
    pub meter: Vec<MeterEvent>,
    /// Loop range `[start, end)` in ticks.
    pub loop_range: (i64, i64),
    /// Loop enabled.
    pub loop_enabled: bool,
    /// Song End (the length of a render and of the arrangement), in ticks; see
    /// [`Song::end_tick`]. A clip drawn, moved or stretched past it moves it out to the next
    /// bar line, in the same undo step.
    pub end: i64,
    /// Next clip id to allocate.
    pub next_clip_id: u64,
    /// Point markers, sorted by `(tick, id)`. Ticks, not time: they follow the bars when the
    /// tempo changes.
    pub markers: Vec<Marker>,
    /// Named ranges (sections), sorted by `(start, id)`; they may overlap.
    pub ranges: Vec<RangeMarker>,
    /// Height of a track's first lane in the arrangement, in pixels at vertical zoom 1 (view
    /// state saved with the project): `MIN_TRACK_HEIGHT..=MAX_TRACK_HEIGHT`. A track without an
    /// entry has `DEFAULT_TRACK_HEIGHT`. Entries of devices without a track are dropped.
    pub track_heights: BTreeMap<DeviceKey, u16>,
    /// The write mode of an automation lane, by `(device, param)`: how a recording pass writes
    /// into it. A lane without an entry has the default mode, [`WriteMode::Touch`] (an entry
    /// never holds the default). Entries of lanes that do not exist are dropped when saving.
    pub lane_write: BTreeMap<(DeviceKey, String), WriteMode>,
    /// The song's groove templates, shared by every track (see [`crate::groove`]); the built-in
    /// grooves are not stored here. Names are unique and never a built-in name.
    pub grooves: Vec<Groove>,
    /// Folders of tracks, track colours and comments, folded lanes (see [`crate::organise`]).
    pub org: Organisation,
    /// Note tails: a note plays to its own end even where its clip ends, a loop repeats or a
    /// later clip takes over, and only the note *starts* are held to the audible span (see
    /// [`flatten_notes_with`]). Off keeps the older rule that cuts a note at the end of its
    /// piece, so a project written before the flag plays and bounces as it did.
    /// [`empty_song`] has it off; a new project turns it on.
    pub tails: bool,
    /// The clip launcher: scenes, slots and the launch quantize (see [`crate::launcher`]).
    /// Empty by default, and written only when it holds something (project format 44, an
    /// optional field older readers skip).
    pub launcher: crate::launcher::Launcher,
    /// The song key, the key changes and the chord lane (see [`crate::harmony`]). Empty by
    /// default, and written only when it holds something (project format 45, optional fields
    /// an older reader skips).
    pub harmony: crate::harmony::Harmony,
    /// The chord sheets: chords over lyrics, one per song or section of the repertoire (see
    /// [`crate::chord_sheets`]). Empty by default, and written only when it holds something
    /// (project format 45, an optional field an older reader skips).
    pub sheets: Vec<atomik_tab::sheet::ChordSheet>,
}

/// A named point in the song. The id is only for telling markers apart while editing; files do
/// not store it (a loaded song numbers its markers from 1 in file order).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Marker {
    /// Unique among the markers.
    pub id: u32,
    /// Song tick, `0..=MAX_TICK`.
    pub tick: i64,
    /// Trimmed, non-empty, at most [`MAX_MARKER_NAME`] characters.
    pub name: String,
    /// Optional colour.
    pub color: Option<[u8; 3]>,
}

/// A named section `[start, end)` of the song (Intro, Verse, ...).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RangeMarker {
    /// Unique among the ranges.
    pub id: u32,
    /// Start tick, `0..end`.
    pub start: i64,
    /// End tick, at most `MAX_TICK`.
    pub end: i64,
    /// Trimmed, non-empty, at most [`MAX_MARKER_NAME`] characters.
    pub name: String,
    /// Optional colour.
    pub color: Option<[u8; 3]>,
}

/// Shortest track height, in pixels.
pub const MIN_TRACK_HEIGHT: u16 = 24;
/// Tallest track height, in pixels.
pub const MAX_TRACK_HEIGHT: u16 = 400;
/// Height of a track without an entry in [`Song::track_heights`].
pub const DEFAULT_TRACK_HEIGHT: u16 = 60;

/// Longest marker or range name, in characters.
pub const MAX_MARKER_NAME: usize = 64;

/// Song edits (wrapped in `Command::Song`). Every command is undoable.
#[derive(Debug, Clone, PartialEq)]
pub enum SongCommand {
    /// Create the track for a device (error if it exists, or if the device has no Notes input
    /// and is not an `atomik.audio-track`). An audio-track device gets an audio lane at index 0
    /// (no cables are made; see [`SongCommand::AddAudioTrack`]).
    AddTrack {
        /// Device.
        device: DeviceKey,
    },
    /// Remove a device's track (its clips go to undo history).
    RemoveTrack {
        /// Device.
        device: DeviceKey,
    },
    /// Set mute/solo/arm.
    SetTrackFlags {
        /// Device.
        device: DeviceKey,
        /// Mute.
        muted: bool,
        /// Solo.
        solo: bool,
        /// Armed.
        armed: bool,
    },
    /// Set whether a track chases notes (see [`Track::chase`]).
    SetTrackChase {
        /// Device.
        device: DeviceKey,
        /// Chase notes that span the play position.
        chase: bool,
    },
    /// Switch Direct Record of a track on or off (see [`Track::direct_record`]); a note track with
    /// a player stack only.
    SetDirectRecord {
        /// Device (track).
        device: DeviceKey,
        /// Record the generated notes.
        on: bool,
    },
    /// Set or clear the live groove of a track (see [`Track::groove`]); a note track only, and the
    /// groove must exist. One undo step; reports [`crate::SyncOp::SongChanged`].
    SetTrackGroove {
        /// Device (track).
        device: DeviceKey,
        /// The groove, or `None` to play the notes as they are.
        groove: Option<TrackGroove>,
    },
    /// Set or clear the live groove of note clips (see [`Clip::groove`]): the clips play moved and
    /// accented by the groove instead of the track's. The groove must exist; every clip must be a
    /// note clip that is not compiled from takes. One undo step; reports
    /// [`crate::SyncOp::SongChanged`].
    SetClipGroove {
        /// The clips.
        clips: Vec<ClipId>,
        /// The groove, or `None` to hand the clips back to the track's groove.
        groove: Option<TrackGroove>,
    },
    /// Add a note lane after the track's last note lane (before its automation lanes), with a
    /// name (trimmed; blank or `None` leaves it unnamed). One undo step. The track must exist,
    /// not be frozen, and has at most [`MAX_NOTE_LANES`] note lanes. On an audio track it adds an
    /// audio lane after the last one instead (project format 51: the lanes of an audio track
    /// play together, see [`Track::played_stack_lanes`]).
    AddNoteLane {
        /// Device (track).
        device: DeviceKey,
        /// The name, at most [`MAX_LANE_NAME_CHARS`] characters without control characters.
        name: Option<String>,
    },
    /// Remove a note lane (or an audio lane of an audio track) with its clips and takes (one undo
    /// step). The track keeps at least one such lane.
    RemoveNoteLane {
        /// Device (track).
        device: DeviceKey,
        /// Index of the note lane.
        lane: usize,
    },
    /// Rename a note or audio lane (see [`Lane::name`]); blank or `None` resets it to the
    /// default. One undo step.
    RenameLane {
        /// Device (track).
        device: DeviceKey,
        /// Index of the note lane.
        lane: usize,
        /// The name, trimmed, at most [`MAX_LANE_NAME_CHARS`] characters without control
        /// characters.
        name: Option<String>,
    },
    /// Move a note lane, with its clips and take groups, to place `to_index` among the note
    /// lanes of `to_device`'s track (counting the lanes without the moved one), which may be its
    /// own track (a reorder) or another note track. With `copy` the lane stays and the target
    /// gets a copy whose clips take new ids (its take groups stay behind); `to_index` then counts
    /// the target's lanes as they are. One undo step. Rejected: audio and automation tracks, a
    /// frozen track on either side, a move that leaves a track without a note lane, a target past
    /// [`MAX_NOTE_LANES`] lanes, a place the lane already has. A move does not change what the
    /// tracks play, except that the order of a track's lanes decides ties (see
    /// [`crate::song::flatten_notes`]).
    MoveNoteLane {
        /// The track the lane is on.
        device: DeviceKey,
        /// Index of the note lane.
        lane: usize,
        /// The track it goes to.
        to_device: DeviceKey,
        /// Its place among the target's note lanes.
        to_index: usize,
        /// Copy the lane instead of moving it.
        copy: bool,
    },
    /// Merge the note lanes of each listed track onto its top lane, in one undo step: what the
    /// track plays (its unmuted lanes' audible notes and controller points) becomes one clip per
    /// connected stretch of sound on lane 0 and the other lanes go, with their clips, takes and
    /// muted content. A track with one note lane is left alone; the command is rejected when no
    /// listed track has more. Two notes of one pitch on one tick become one (the later lane's).
    /// What the tracks play is unchanged. The new clips take ids from the song's next free id.
    MergeNoteLanes {
        /// The tracks.
        devices: Vec<DeviceKey>,
    },
    /// Mute or unmute a note or automation lane (see [`Lane::muted`]); setting the value it has
    /// is an error. One undo step. Muting an automation lane stops it driving its param, which
    /// keeps the value it has in the document: the app sends a `SetParam` with the value the lane
    /// gave at that moment in the same [`crate::Command::Batch`].
    SetLaneMuted {
        /// Device (track).
        device: DeviceKey,
        /// Index of the lane.
        lane: usize,
        /// The new state.
        muted: bool,
    },
    /// Solo or unsolo a note lane (see [`Lane::solo`]); setting the value it has is an error.
    /// One undo step.
    SetLaneSolo {
        /// Device (track).
        device: DeviceKey,
        /// Index of the note lane.
        lane: usize,
        /// The new state.
        solo: bool,
    },
    /// Set or clear (`None`) the colour of a note lane (see [`Lane::color`]); setting what the
    /// lane has is an error. One undo step.
    SetLaneColor {
        /// Device (track).
        device: DeviceKey,
        /// Index of the note lane.
        lane: usize,
        /// The colour, or `None` for the track's.
        color: Option<[u8; 3]>,
    },
    /// Set or clear (`None`) the split rule of a note track (see [`Track::lane_split`]); setting
    /// what the track has is an error. One undo step; reports [`crate::SyncOp::SongChanged`].
    /// The track must play notes (not an audio or automation track).
    SetLaneSplit {
        /// Device (track).
        device: DeviceKey,
        /// The rule, or `None` to write the whole take to every armed lane.
        split: Option<LaneSplit>,
    },
    /// Set or clear (`None`) the live groove of a note lane (see [`Lane::groove`]); the groove
    /// must exist, and setting what the lane has is an error. One undo step; reports
    /// [`crate::SyncOp::SongChanged`]. Every note clip of the lane plays it (a clip's own groove
    /// still wins), the clips added later too.
    SetLaneGroove {
        /// Device (track).
        device: DeviceKey,
        /// Index of the note lane.
        lane: usize,
        /// The groove, or `None` to hand the lane back to the track's groove.
        groove: Option<TrackGroove>,
    },
    /// Remove an automation lane with its clips (one undo step; its write mode and fold go with
    /// it). A track that holds automation lanes alone goes with its last lane. The lane must
    /// exist.
    RemoveAutomationLane {
        /// Device (track).
        device: DeviceKey,
        /// Param key of the lane.
        param: String,
    },
    /// Set or clear (`None`) the static value of an automation lane (see
    /// [`Lane::static_value`]); the value is clamped to the param's range, and setting what the
    /// lane has is an error. One undo step.
    SetLaneStatic {
        /// Device (track).
        device: DeviceKey,
        /// Param key of the lane.
        param: String,
        /// The value, or `None` for no static value.
        value: Option<f32>,
        /// Commands of one gesture (a drag of the handle) with the same id on the same lane
        /// are one undo step.
        merge: Option<u64>,
    },
    /// Set the write mode of an automation lane (see [`Song::lane_write`]); the lane must
    /// exist. One undo step. Reports [`crate::SyncOp::ViewChanged`] only: the engine never sees
    /// it.
    SetLaneWriteMode {
        /// Device.
        device: DeviceKey,
        /// Param key of the lane.
        param: String,
        /// The mode.
        mode: WriteMode,
    },
    /// Put tracks in a new folder (see [`crate::organise`]). The tracks must exist, be listed
    /// once each and share their innermost folder (or have none); the new folder goes inside
    /// that one. They are moved next to each other at the place of the first of them (in track
    /// order). The new folder's id is the highest one afterwards ([`Song::org`]). One undo
    /// step. Reports [`crate::SyncOp::SongChanged`] when tracks move, else
    /// [`crate::SyncOp::ViewChanged`].
    GroupTracks {
        /// The tracks.
        devices: Vec<DeviceKey>,
        /// The folder's name: trimmed, non-empty, at most [`crate::organise::MAX_GROUP_NAME`]
        /// characters.
        name: String,
    },
    /// Dissolve a folder: its tracks and sub-folders go into its parent (or the top level),
    /// where they stand. No track is deleted. One undo step.
    Ungroup {
        /// Folder id.
        group: u32,
    },
    /// Rename a folder (the name rules of [`SongCommand::GroupTracks`]).
    RenameGroup {
        /// Folder id.
        group: u32,
        /// New name.
        name: String,
    },
    /// Collapse or expand a folder in the arrangement.
    SetGroupCollapsed {
        /// Folder id.
        group: u32,
        /// Hide the folder's tracks.
        collapsed: bool,
    },
    /// Set or clear a folder's colour.
    SetGroupColor {
        /// Folder id.
        group: u32,
        /// The colour.
        color: Option<[u8; 3]>,
    },
    /// Move a track one place up or down the track list. A track passes its neighbour; at the
    /// edge of a folder it leaves the folder, and above or below a folder it enters it (as the
    /// last or first track), so two keys reach every position. An error at the first and last
    /// place of the top level. One undo step.
    MoveTrack {
        /// Device.
        device: DeviceKey,
        /// Down (later in the list) instead of up.
        down: bool,
    },
    /// Move several tracks to one place of the track list, in one undo step. The tracks keep
    /// their order among themselves and end up side by side: `to_index` counts the places of the
    /// list without them (0 puts them first, the number of the other tracks last), `into` is the
    /// folder they join (`None` for the top level). The place must lie where the folder can hold
    /// them (inside its block of tracks, or at either end of it) or, for the top level, outside
    /// every folder; a place in the middle of another folder is an error, so is a move that
    /// changes nothing. Frozen tracks are refused. See [`Song::moves_tracks`].
    MoveTracks {
        /// The tracks' devices.
        devices: Vec<DeviceKey>,
        /// Where they go.
        place: crate::TrackPlace,
    },
    /// Move a folder, with everything in it, one place up or down among its neighbours (a
    /// track, or a whole folder). A folder at the edge of its parent leaves it. An error at the
    /// first and last place of the top level. One undo step.
    MoveGroup {
        /// Folder id.
        group: u32,
        /// Down instead of up.
        down: bool,
    },
    /// Set the mute and solo of a folder (see [`crate::TrackGroup::muted`]): the flags of its
    /// tracks stay as they are. Setting the values it has is an error. One undo step; reports
    /// [`crate::SyncOp::SongChanged`].
    SetGroupFlags {
        /// Folder id.
        group: u32,
        /// Mute.
        muted: bool,
        /// Solo.
        solo: bool,
    },
    /// Move a folder, with its tracks and sub-folders, to a place of the track list: `to_index`
    /// counts the tracks that stay (those outside the folder) and `into` is the folder it joins
    /// (`None` for the top level). The folder cannot go into itself or one of its sub-folders,
    /// nor past the folder depth limit, and a place in the middle of another folder is refused.
    /// One undo step.
    MoveGroupTo {
        /// Folder id.
        group: u32,
        /// The place.
        place: crate::TrackPlace,
    },
    /// Set or clear a track's colour (its clips are drawn in it).
    SetTrackColor {
        /// Device.
        device: DeviceKey,
        /// The colour, `None` for the device's own.
        color: Option<[u8; 3]>,
    },
    /// Set a track's comment (blank clears it; otherwise at most
    /// [`crate::organise::MAX_TRACK_COMMENT`] characters, newlines allowed).
    SetTrackComment {
        /// Device.
        device: DeviceKey,
        /// The text.
        comment: String,
    },
    /// Fold or unfold an automation lane in the arrangement (the lane must exist).
    SetLaneFolded {
        /// Device.
        device: DeviceKey,
        /// Param key of the lane.
        param: String,
        /// Fold it to a thin strip.
        folded: bool,
    },
    /// Show or hide the take rows of a take group (the group must exist).
    SetTakesOpen {
        /// Take group id.
        take_group: u32,
        /// Show the rows.
        open: bool,
    },
    /// Add an automation lane for a parameter (creates the track if needed: a note track for a
    /// device with a Notes input, an automation track for any other device, a channel strip or an
    /// effect; an audio track takes none). Internal params are refused. A param a macro drives may have a
    /// lane: it sets the base and the macro adds its range (see `crate::macro_lane`).
    AddAutomationLane {
        /// Device.
        device: DeviceKey,
        /// Param key.
        param: String,
    },
    /// Insert a clip on a lane. `clip.id` is ignored and allocated; the command result reports
    /// the allocated id via `SyncOp::SongChanged`'s companion `Document::last_clip_id()`.
    AddClip {
        /// Device (track).
        device: DeviceKey,
        /// Lane index.
        lane: usize,
        /// Clip (id ignored).
        clip: Clip,
    },
    /// Remove a clip.
    RemoveClip {
        /// Clip id.
        id: ClipId,
    },
    /// Move/resize a clip (start, length, offset, loop length, mute) keeping its content.
    /// `merge` groups drags into one undo step.
    SetClipGeometry {
        /// Clip id.
        id: ClipId,
        /// New start.
        start: i64,
        /// New length.
        length: i64,
        /// New content offset.
        offset: i64,
        /// New loop length.
        loop_length: Option<i64>,
        /// New mute state.
        muted: bool,
        /// Drag-merge group.
        merge: Option<u64>,
    },
    /// Replace a clip's content (notes or automation points) — used by the piano roll and
    /// automation editors and by recording. `merge` groups drags into one undo step.
    SetClipContent {
        /// Clip id.
        id: ClipId,
        /// New content (must match the lane kind).
        content: ClipContent,
        /// Drag-merge group.
        merge: Option<u64>,
    },
    /// Split a clip at a song tick (both halves keep content alignment).
    SplitClip {
        /// Clip id.
        id: ClipId,
        /// Song tick strictly inside the clip.
        at: i64,
    },
    /// Duplicate a clip to a new start on the same lane.
    DuplicateClip {
        /// Clip id.
        id: ClipId,
        /// Start of the copy.
        start: i64,
    },
    /// Replace the tempo map (first event must be at tick 0).
    SetTempoMap(Vec<TempoEvent>),
    /// [`SongCommand::SetTempoMap`] for a drag: commands with the same `merge` id are one undo
    /// step.
    DragTempoMap {
        /// New map.
        map: Vec<TempoEvent>,
        /// Drag-merge group.
        merge: u64,
    },
    /// Set the time signature at bar 1; later meter changes stay at their bars.
    SetMeter {
        /// Beats per bar (1..=32).
        beats_per_bar: u8,
        /// Beat unit (2, 4, 8 or 16).
        beat_unit: u8,
    },
    /// Replace the meter map (first event must be at bar 1, bars strictly increasing).
    SetMeterMap(Vec<MeterEvent>),
    /// [`SongCommand::SetMeterMap`] for a drag: commands with the same `merge` id are one undo
    /// step.
    DragMeterMap {
        /// New map.
        map: Vec<MeterEvent>,
        /// Drag-merge group.
        merge: u64,
    },
    /// Replace the song's harmony: the song key, the key changes and the chord lane (see
    /// [`crate::harmony`]; [`Harmony::check`](crate::harmony::Harmony::check) must pass). One undo
    /// step. Reports [`crate::SyncOp::ViewChanged`] and [`crate::SyncOp::SongChanged`]: note devices
    /// may follow the harmony, so the engine gets the new song.
    SetHarmony(crate::harmony::Harmony),
    /// [`SongCommand::SetHarmony`] for a drag: commands with the same `merge` id are one undo step.
    DragHarmony {
        /// The new harmony.
        harmony: crate::harmony::Harmony,
        /// Drag-merge group.
        merge: u64,
    },
    /// Replace the song's chord sheets (see [`crate::chord_sheets`]; the list must pass
    /// [`crate::chord_sheets::check_sheets`]). One undo step. Reports [`crate::SyncOp::ViewChanged`]
    /// only: sheets never reach the engine.
    SetSheets(Vec<atomik_tab::sheet::ChordSheet>),
    /// Replace the marker list (ids unique, names valid; the model sorts it by `(tick, id)`).
    /// Reports [`crate::SyncOp::ViewChanged`] only: markers never reach the engine.
    SetMarkers(Vec<Marker>),
    /// [`SongCommand::SetMarkers`] for a drag: commands with the same `merge` id are one undo
    /// step.
    DragMarkers {
        /// New list.
        markers: Vec<Marker>,
        /// Drag-merge group.
        merge: u64,
    },
    /// Replace the range list (ids unique, `start < end`; sorted by `(start, id)`). Reports
    /// [`crate::SyncOp::ViewChanged`] only.
    SetRanges(Vec<RangeMarker>),
    /// [`SongCommand::SetRanges`] for a drag: commands with the same `merge` id are one undo
    /// step.
    DragRanges {
        /// New list.
        ranges: Vec<RangeMarker>,
        /// Drag-merge group.
        merge: u64,
    },
    /// Replace the track heights (see [`Song::track_heights`]): every height within
    /// `MIN_TRACK_HEIGHT..=MAX_TRACK_HEIGHT`; entries of devices without a track are dropped.
    /// Reports [`crate::SyncOp::ViewChanged`] only.
    SetTrackHeights(BTreeMap<DeviceKey, u16>),
    /// [`SongCommand::SetTrackHeights`] for a drag: commands with the same `merge` id are one
    /// undo step.
    DragTrackHeights {
        /// New heights.
        heights: BTreeMap<DeviceKey, u16>,
        /// Drag-merge group.
        merge: u64,
    },
    /// Set the loop range and enable flag.
    SetLoop {
        /// Range `[start, end)`, start < end.
        range: (i64, i64),
        /// Enabled.
        enabled: bool,
    },
    /// Set the song end.
    SetSongEnd(i64),
    /// A launcher edit (see [`crate::launcher`]): slots, scenes and the launch quantize. One undo
    /// step; reports [`crate::SyncOp::SongChanged`].
    Launcher(crate::launcher::LauncherCommand),
    /// Set or clear a note clip's step grid. The clip must be a note
    /// clip (audio and automation clips take no grid) and the grid must satisfy
    /// [`StepGrid::validate`]. The clip's length and notes do not change. `merge` groups drags
    /// (swing) into one undo step, in the same group as the other clip edits of that clip.
    /// Reports [`crate::SyncOp::SongChanged`].
    SetClipGrid {
        /// Clip id.
        clip: ClipId,
        /// New grid, or `None` to clear it.
        grid: Option<StepGrid>,
        /// Drag-merge group.
        merge: Option<u64>,
    },
    /// Replace a note clip's controller lanes (pitch bend, aftertouch, CC; see
    /// [`crate::controller`]). The clip must be a note clip (an empty list is allowed on any
    /// clip and a no-op there); the lanes are validated: sorted by kind, unique, points sorted by
    /// tick in `0..=MAX_TICK`, values in the kind's range. Lanes without points are dropped.
    /// `merge` groups drags into one undo step, in the same group as the other clip edits.
    /// Reports [`crate::SyncOp::SongChanged`].
    SetClipControllers {
        /// Clip id.
        clip: ClipId,
        /// The clip's whole controller data after the edit.
        lanes: Vec<ControllerLane>,
        /// Drag-merge group.
        merge: Option<u64>,
    },
    /// Replace the controller lanes a note track holds outside its clips (see
    /// [`Track::controllers`]; the lanes are in song ticks). The track must play notes (an empty
    /// list is allowed on any track and a no-op there); the lanes are validated like a clip's:
    /// sorted by kind, unique, points sorted by tick in `0..=MAX_TICK`, values in the kind's
    /// range, and lanes without points are dropped. A point past the song end moves the end out
    /// to it. `merge` groups drags into one undo step. Refused on a frozen track. Reports
    /// [`crate::SyncOp::SongChanged`].
    SetTrackControllers {
        /// The track's device.
        device: DeviceKey,
        /// The track's whole own controller data after the edit.
        lanes: Vec<ControllerLane>,
        /// Drag-merge group.
        merge: Option<u64>,
    },
    /// Replace a note clip's program changes and SysEx messages (see [`crate::midi_data`]). The
    /// clip must be a note clip (empty data is allowed on any clip and a no-op there); the data
    /// is put in canonical form (sorted, the last program change of a tick wins, empty SysEx
    /// messages dropped) and checked against the limits. `merge` groups drags into one undo
    /// step, in the same group as the other clip edits. Reports [`crate::SyncOp::SongChanged`].
    SetClipMidi {
        /// Clip id.
        clip: ClipId,
        /// The clip's whole program change and SysEx data after the edit.
        midi: MidiData,
        /// Drag-merge group.
        merge: Option<u64>,
    },
    /// Replace a note clip's device-parameter lanes (see [`crate::param_lane`]). The clip must be
    /// a note clip (an empty list is allowed on any clip and a no-op there); every lane must name
    /// a device in the rack and one of its params, points are sorted by tick in `0..=MAX_TICK`
    /// with values clamped into the param's range, and lanes without points are dropped. `merge`
    /// groups drags into one undo step, in the same group as the other clip edits. Reports
    /// [`crate::SyncOp::SongChanged`].
    SetClipParamLanes {
        /// Clip id.
        clip: ClipId,
        /// The clip's whole parameter-lane data after the edit.
        lanes: Vec<ParamLane>,
        /// Drag-merge group.
        merge: Option<u64>,
    },
    /// Set or clear a note clip's scale (what the piano roll highlights and snaps to). The clip
    /// must be a note clip. `None` and a chromatic scale both clear it (a chromatic scale is
    /// stored as no scale). The notes and the engine's view of the clip do not change. One undo
    /// step. Reports [`crate::SyncOp::SongChanged`].
    SetClipScale {
        /// Clip id.
        clip: ClipId,
        /// New scale, or `None` to clear it.
        scale: Option<Scale>,
    },
    /// Sets whether a note clip without a scale of its own follows the song key in the note
    /// editors (the default) or opts out of it. The clip must be a note clip. The notes and the
    /// engine's view of the clip do not change. One undo step. Reports
    /// [`crate::SyncOp::SongChanged`].
    SetClipFollowKey {
        /// Clip id.
        clip: ClipId,
        /// Whether the clip follows the song key.
        follow: bool,
    },
    /// Sets the pattern offset of pattern clips (see [`Clip::pattern_offset`]): every listed clip
    /// must be a clip of a `pattern` lane and `offset` is at most [`PATTERN_OFFSET_MAX`]. A clip
    /// that already has the offset is left alone; a command that changes no clip is rejected, like
    /// an unknown clip or an empty list. One undo step with one clip edit per clip that changes.
    /// The engine's view of the song changes (the device starts its pattern at another step).
    /// Reports [`crate::SyncOp::SongChanged`].
    SetClipPatternOffset {
        /// The clips.
        ids: Vec<ClipId>,
        /// The new offset in steps.
        offset: u8,
    },
    /// Names and colours clips: each listed clip gets the new name and colour (a field left at
    /// [`MetaChange::Keep`] stays as it is). A name is trimmed and a blank one clears it; it has
    /// at most [`MAX_CLIP_NAME_CHARS`] characters without control characters. One undo step
    /// with one clip edit per clip that changes. An unknown clip rejects the command, and so
    /// does an empty list or a change that would alter no clip. Cosmetic: the engine's view of
    /// the song does not change. Reports [`crate::SyncOp::SongChanged`].
    SetClipMeta {
        /// The clips.
        ids: Vec<ClipId>,
        /// The new name.
        name: MetaChange<String>,
        /// The new colour.
        color: MetaChange<[u8; 3]>,
    },
    /// One undo step that adds an `atomik.audio-track` device (appended to the rack,
    /// key `audio-track`, `audio-track-2`, ...; named `name`, or the descriptor name made
    /// unique), its console channel and master as `AddDevice` does, its track with a single
    /// audio lane, and the cables `interface:in_1/in_2` to `in_l`/`in_r` (a lone `in_1` feeds
    /// both when the document has one input; none without inputs).
    AddAudioTrack {
        /// Device name; blank names are rejected.
        name: Option<String>,
    },
    /// Add an audio clip to the device's audio lane. The asset must be in the pool
    /// (`Command::RegisterAsset`). The new id is reported by `Document::last_clip_id()`. A
    /// recorded take is just this command (later clips win).
    AddAudioClip {
        /// Device (an audio track).
        device: DeviceKey,
        /// Start tick.
        start: i64,
        /// Length in ticks (> 0).
        length: i64,
        /// Asset id.
        asset: String,
        /// First asset frame played.
        source_offset: u64,
        /// Gain in dB.
        gain_db: f32,
        /// Fade-in frames.
        fade_in: u64,
        /// Fade-out frames.
        fade_out: u64,
        /// Fade shape.
        fade_curve: FadeCurve,
    },
    /// Make a take group on a notes or audio lane from stacked takes (a loop recording's laps):
    /// every clip is validated like `AddClip` (ids ignored and allocated), none goes on the lane,
    /// and the group's comp is the takes layered in order (a later take hides an earlier one
    /// where both have content, as stacked clips play), compiled to plain lane clips in the same
    /// undo step. See [`crate::takes`]. Reports [`crate::SyncOp::SongChanged`]; the new group is
    /// the last one with the highest id ([`Song::take_group`]).
    NewTakeGroup {
        /// Device (track).
        device: DeviceKey,
        /// Lane index (a notes or audio lane).
        lane: usize,
        /// The takes, bottom to top (at least one).
        takes: Vec<Clip>,
    },
    /// Make a take group on a notes or audio lane from clips that are already on it plus new
    /// clips (a recording over existing clips): the `clips` leave the lane and become the first
    /// takes (ordered by start, then id, which is the order they were layered in), the `extra`
    /// clips (validated like `AddClip`, ids ignored and allocated) become the takes above
    /// them, and the group's comp is the takes layered in order, compiled to plain lane clips
    /// in the same undo step, so a later take plays over its extent and an earlier one plays
    /// where nothing later covers it. A clip that is already a compiled clip of a take group, or
    /// is not on the lane, is rejected; at least one take in all. Reports
    /// [`crate::SyncOp::SongChanged`]; the new group is the last one with the highest id.
    GroupAsTakes {
        /// Device (track).
        device: DeviceKey,
        /// Lane index (a notes or audio lane).
        lane: usize,
        /// Existing plain clips of the lane that become takes.
        clips: Vec<ClipId>,
        /// New clips that become the top takes, bottom to top.
        extra: Vec<Clip>,
    },
    /// Put a new clip on top of an existing take group as its newest take, playing over the
    /// clip's extent (the comp is cut like `SetCompSegment` does it) and compiled in the same
    /// undo step. The clip is validated like `AddClip` (id ignored and allocated) against the
    /// group's lane; a group holds at most 256 takes. Reports [`crate::SyncOp::SongChanged`].
    AddTake {
        /// Group id.
        group: u32,
        /// The new take.
        clip: Clip,
    },
    /// Make one take play the whole range of its group (the others stay, silent). One undo step.
    PickTake {
        /// Group id.
        group: u32,
        /// Take index.
        take: usize,
    },
    /// Make `[start, end)` play from a take (a comp edit: the range is cut out of whatever played
    /// there, neighbours of the same take join). `start < end` within the group's range. One undo
    /// step.
    SetCompSegment {
        /// Group id.
        group: u32,
        /// Take index.
        take: usize,
        /// First tick.
        start: i64,
        /// End tick (exclusive).
        end: i64,
    },
    /// Comp several take groups at once (the groups of linked tracks): in each group `[start,
    /// end)`, cut back to the group's own range, plays from take number `take`, like
    /// `SetCompSegment`. A group with no such take, or whose range does not meet `[start, end)`,
    /// or whose comp would not change, is left alone; it is an error when no group changes or a
    /// group id is unknown or listed twice. One undo step for all the groups.
    SetLinkedComp {
        /// Group ids (at most 64).
        groups: Vec<u32>,
        /// Take index in every group.
        take: usize,
        /// First tick.
        start: i64,
        /// End tick (exclusive).
        end: i64,
    },
    /// Link take groups of several tracks: a comp gesture in one of them then applies to all of
    /// them (as `SetLinkedComp` does), and the link is saved with the project. Two to 64
    /// groups, each listed once; the groups share a new tag, so a group that was linked to
    /// others before leaves them. An error when the groups are all linked to each other
    /// already. One undo step.
    LinkTakeGroups {
        /// Group ids.
        groups: Vec<u32>,
    },
    /// Take a group out of its link (the rest stay linked). An error when it is not linked. One
    /// undo step.
    UnlinkTakeGroup {
        /// Group id.
        group: u32,
    },
    /// Delete a take: the ranges it played go to the take below it (above it for the bottom
    /// take). Deleting the last take removes the group and its clips. One undo step.
    DeleteTake {
        /// Group id.
        group: u32,
        /// Take index.
        take: usize,
    },
    /// Put a copy of a take just above it as a new take (a new clip id; the comp is unchanged,
    /// so nothing sounds different until the copy is edited or picked). A group holds at most
    /// 256 takes. One undo step.
    DuplicateTake {
        /// Group id.
        group: u32,
        /// Take index.
        take: usize,
    },
    /// Move a take to another place in the stack: `to` is its index in the reordered list. The
    /// comp follows the takes, so what plays does not change. One undo step.
    MoveTake {
        /// Group id.
        group: u32,
        /// Take index.
        take: usize,
        /// New index (`to != take`, below the take count).
        to: usize,
    },
    /// Delete the takes the comp does not use. An error when every take is used, or when none is
    /// (an all-silent comp keeps its takes). One undo step.
    DeleteUnusedTakes {
        /// Group id.
        group: u32,
    },
    /// Set the crossfade at a cut: the segment of the comp that starts at tick `at` crossfades
    /// in over `xfade` ticks (0 is the short dip). An error when no segment starts at `at` or
    /// the group's takes are not audio. One undo step.
    SetCompXfade {
        /// Group id.
        group: u32,
        /// Start tick of the segment that crossfades in.
        at: i64,
        /// Length in ticks (at most the largest tick; clamped when the comp compiles).
        xfade: u64,
    },
    /// Make `[start, end)` of the comp silent (a gap): the range is cut out of whatever played
    /// there. `start < end` within the group's range. One undo step.
    SetCompSilence {
        /// Group id.
        group: u32,
        /// First tick.
        start: i64,
        /// End tick (exclusive).
        end: i64,
    },
    /// Set the level of an audio take and move its audio in time: `gain_db` is the take clip's
    /// gain (within the clip gain range) and `source_offset_delta` frames are added to its
    /// source offset (positive plays later audio at the same song position; the take keeps its
    /// start). The result must stay inside the asset. An error for a notes take or when nothing
    /// changes. One undo step.
    SetTake {
        /// Group id.
        group: u32,
        /// Take index.
        take: usize,
        /// Gain in dB.
        gain_db: f32,
        /// Frames added to the source offset (negative moves it back).
        source_offset_delta: i64,
    },
    /// Repeat a take: its current extent becomes the loop (a take that already loops keeps its
    /// loop length) and the take runs `repeats` repetitions of it, so the take is
    /// `loop * repeats` ticks long; the comp segments that ended at the old end of the take run
    /// on to the new one. With `repeats` 1 a looping take stops looping and is one loop long
    /// again. An audio take loops like an audio clip (each repetition plays its source again,
    /// see [`flatten_audio`]) and the comp compiles to one clip per repetition. One undo step.
    /// An error when nothing changes, for a reversed audio take, and when the take would hold
    /// more than [`MAX_LOOP_REPEATS`] repetitions or run past the last tick.
    SetTakeLoop {
        /// Group id.
        group: u32,
        /// Take index.
        take: usize,
        /// How many times the loop plays (1 or more).
        repeats: u32,
    },
    /// Dissolve a group: its comp clips stay on the lane as plain clips, the takes are dropped.
    /// One undo step.
    FlattenTakes {
        /// Group id.
        group: u32,
    },
    /// Make `[start, end)` play from a take like `SetCompSegment`, and give the cuts at `start`
    /// and `end` (where another take plays) a crossfade of `xfade` ticks, in one undo step. The
    /// crossfade is ignored where no other take meets the range and in a group whose takes are
    /// not audio. This is what the audio clip editor's Comp mode does for a drag on a take.
    SetCompRange {
        /// Group id.
        group: u32,
        /// Take index.
        take: usize,
        /// First tick.
        start: i64,
        /// End tick (exclusive).
        end: i64,
        /// Crossfade length in ticks at the two cuts (0 for the short dip of a plain cut).
        xfade: u64,
    },
    /// Flatten Comp: the audio of the group's comp, rendered to one file by the app, replaces the
    /// group. The group and its compiled clips go and one plain audio clip of `audio` takes their
    /// place, from the first tick the comp plays to the last. `audio` is a plain clip of the
    /// registered render (no warp, no reverse). One undo step. An error for a group whose takes
    /// are not audio, whose comp is empty, or when the render is not registered.
    FlattenComp {
        /// Group id.
        group: u32,
        /// The clip's audio: the render from its first frame.
        audio: AudioClipContent,
    },
    /// Quantize the notes of these clips (swing, groove and humanize as well) in one undo step:
    /// see [`crate::groove`]. Clips that are not plain note clips (audio, automation, the takes
    /// of a take group) are skipped; an error when no note changes. Reports
    /// [`crate::SyncOp::SongChanged`].
    ApplyQuantize {
        /// The clips, in any order.
        clips: Vec<ClipId>,
        /// What to do.
        quantize: QuantizeParams,
    },
    /// Quantize some notes of one clip (by index in its sorted note list), as `ApplyQuantize`
    /// does; one undo step. Notes out of range are an error.
    QuantizeNotes {
        /// The clip.
        clip: ClipId,
        /// Indices into the clip's notes.
        notes: Vec<usize>,
        /// What to do.
        quantize: QuantizeParams,
    },
    /// Apply a note tool (velocity set, scale, ramp or randomize, alter, random or absolute
    /// pitch: see [`crate::note_tools`]) to the notes of these clips, or to the notes of
    /// `selection` (indices into the one clip's sorted note list). One undo step; audio and
    /// automation clips are skipped, and it is an error when no note changes. The random tools
    /// take a seed, so the same command gives the same notes. Reports
    /// [`crate::SyncOp::SongChanged`].
    ApplyNoteTool {
        /// The clips, in any order.
        clips: Vec<ClipId>,
        /// Only these notes (needs exactly one clip); `None` is every note.
        selection: Option<Vec<usize>>,
        /// What to do.
        tool: crate::NoteTool,
    },
    /// Add a groove to the song's library, or replace the one with the same name. One undo step;
    /// reports [`crate::SyncOp::ViewChanged`], and [`crate::SyncOp::SongChanged`] too when a track
    /// uses a groove (it plays the new template at once).
    SetGroove(Groove),
    /// Rename a groove of the song's library; the tracks that use it follow. One undo step.
    RenameGroove {
        /// The groove's name now.
        from: String,
        /// Its new name (a valid, unused one that is not a built-in name).
        to: String,
    },
    /// Remove a groove from the song's library by name (not a built-in one); the tracks that
    /// use it play their notes as they are. One undo step.
    DeleteGroove {
        /// The groove's name.
        name: String,
    },
    /// Measure the groove of a note clip against the grid of `resolution` and store it in the
    /// library under `name` (replacing a groove of that name): see [`crate::groove::extract_groove`].
    /// One undo step.
    ExtractGroove {
        /// The clip to measure.
        clip: ClipId,
        /// The new groove's name.
        name: String,
        /// The step the slots are measured against.
        resolution: StepResolution,
        /// Slots, `1..=`[`crate::groove::MAX_GROOVE_SLOTS`].
        slots: usize,
    },
    /// Change an audio clip's start, length, mute and content in one undo step (a
    /// trim moves the start and the source offset together). `merge` groups drags, as
    /// `SetClipGeometry` does.
    SetAudioClip {
        /// Clip id.
        id: ClipId,
        /// New start tick.
        start: i64,
        /// New length in ticks.
        length: i64,
        /// New mute state.
        muted: bool,
        /// New content.
        content: AudioClipContent,
        /// Drag-merge group.
        merge: Option<u64>,
    },
    /// Replaces the warp markers of an audio clip (one undo step; `merge` groups the commands of a
    /// drag). The markers are checked as in [`crate::WarpSettings::validate`] and must not lie
    /// past the clip's end; the rest of the content (warp on or off, mode, tempo) is kept, so a
    /// clip with warp off keeps its markers for later. A list equal to the current one is
    /// rejected.
    SetWarpMarkers {
        /// Clip id.
        id: ClipId,
        /// The new markers: ticks from the clip start, source frames from its source offset.
        markers: Vec<crate::WarpMarker>,
        /// Drag-merge group.
        merge: Option<u64>,
    },
    /// Replaces the pitch edits of an audio clip (the Vocal mode of the audio clip editor; one undo
    /// step, `merge` groups the commands of a drag). The list is checked as in
    /// [`crate::validate_pitch_edits`] against the clip's asset; the rest of the content is
    /// kept. A list equal to the current one is rejected.
    SetPitchEdits {
        /// Clip id.
        id: ClipId,
        /// The new edits, sorted and disjoint, in asset frames.
        edits: Vec<crate::PitchEdit>,
        /// Drag-merge group.
        merge: Option<u64>,
    },
    /// Strip silence from an audio clip in one undo step: the clip becomes the given pieces
    /// of itself, each a separate clip, and the parts between them are gone. `pieces` are
    /// frame ranges `[start, end)` from the clip start (see [`crate::strip_silence`] for the
    /// detector), non-empty, ascending, disjoint and inside the clip. The first piece keeps the
    /// clip's id; the others get the next ids (the last is reported by
    /// `Document::last_clip_id()`). Every piece keeps the clip's gain, curve, reverse and
    /// crossfade, takes its slice of the envelope and gets `fade` frames of fade at each cut
    /// edge (a piece that begins or ends where the clip does keeps the clip's own fade there).
    /// Piece edges land on ticks; a piece's source offset follows the tick, so the sound stays
    /// where it was to the frame. Positions in a tempo-ramped song round to a tick.
    StripSilence {
        /// Clip id.
        id: ClipId,
        /// Frame ranges to keep.
        pieces: Vec<(u64, u64)>,
        /// Fade frames at the cut edges.
        fade: u64,
    },
    /// Freezes the track of `device` (one undo step): the instrument and the effects named in
    /// `frozen` are replaced, as far as the engine goes, by the audio in `frozen` (see
    /// [`crate::freeze`]). The track must not be frozen, `device` needs a console channel it is
    /// cabled to, `frozen.effects` must be the first effects of that channel's insert chain, and
    /// the audio must be in the pool and plain (no reverse, no warp). Reports
    /// [`crate::SyncOp::SongChanged`] and [`crate::SyncOp::FrozenChanged`].
    FreezeTrack {
        /// The frozen track's device.
        device: DeviceKey,
        /// The render and what it includes.
        frozen: Frozen,
    },
    /// Replaces the render of the frozen track of `device` by `frozen` (one undo step; the track
    /// stays frozen and the original is never restored on the way). The same rules as [`SongCommand::FreezeTrack`] apply to `frozen`, but the track
    /// must be frozen already. The old render stays in the pool while undo can bring it back.
    /// Reports [`crate::SyncOp::SongChanged`] and [`crate::SyncOp::FrozenChanged`].
    RefreezeTrack {
        /// The frozen track's device.
        device: DeviceKey,
        /// The new render and what it includes.
        frozen: Frozen,
    },
    /// Unfreezes the track of `device` (one undo step): the track, its clips, its instrument and
    /// its effects are exactly as they were before the freeze. With `keep_audio` the render also
    /// becomes the clip of a new audio track (in the same step) that sits right after the unfrozen
    /// one. The render's asset stays in the
    /// pool while undo can bring it back, and goes at the next save otherwise.
    UnfreezeTrack {
        /// The track's device.
        device: DeviceKey,
        /// Keep the render as a clip on a new audio track.
        keep_audio: bool,
    },
    /// Adds a new audio track with one clip of rendered audio (bounce in place), and mutes the
    /// clips listed in `mute` (one undo step, new track first). The track is wired like
    /// [`SongCommand::AddAudioTrack`]'s.
    AddRenderedTrack {
        /// The name of the new track, or `None` for the default.
        name: Option<String>,
        /// The track the render comes from: the new track goes right after it, in its folder,
        /// with its colour. `None` puts the track at the end of the list.
        after: Option<DeviceKey>,
        /// Song tick where the clip starts.
        start: i64,
        /// Clip length in ticks.
        length: i64,
        /// The rendered audio (a plain clip: no reverse, no warp).
        audio: AudioClipContent,
        /// Clips to mute (the originals), by id.
        mute: Vec<ClipId>,
    },
    /// Separates an audio clip into stems (one undo step): for each stem a new audio track, in
    /// order right after the clip's own track (in its folder, with its colour), holding a copy of
    /// the clip that plays the stem's file instead: the same place, length, source offset, gain,
    /// fades, envelope and warp. With `mute_original` the clip is muted in the same step. The
    /// stem files must be registered ([`crate::Command::RegisterAsset`]) and have as many frames
    /// as the clip's own file.
    AddStemTracks {
        /// The clip that was separated.
        clip: ClipId,
        /// The stems, in track order.
        stems: Vec<StemTrack>,
        /// Mute the original clip.
        mute_original: bool,
    },
}

/// One stem of [`SongCommand::AddStemTracks`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StemTrack {
    /// The name of the new track.
    pub name: String,
    /// The stem's file, an asset id in [`crate::RackDoc::assets`].
    pub asset: String,
}

/// An empty song at the given tempo, 4/4, loop bars 1–5 disabled, end at bar 17.
pub fn empty_song(bpm: f64) -> Song {
    let bar = atomik_core::PPQ * 4;
    Song {
        tracks: Vec::new(),
        tempo: vec![TempoEvent::step(0, bpm)],
        meter: vec![MeterEvent {
            bar: 1,
            num: 4,
            den: 4,
        }],
        loop_range: (0, 4 * bar),
        loop_enabled: false,
        end: 16 * bar,
        next_clip_id: 1,
        markers: Vec::new(),
        ranges: Vec::new(),
        track_heights: BTreeMap::new(),
        lane_write: BTreeMap::new(),
        grooves: Vec::new(),
        org: Organisation::default(),
        tails: false,
        launcher: crate::launcher::Launcher::default(),
        harmony: crate::harmony::Harmony::default(),
        sheets: Vec::new(),
    }
}

mod flatten;

pub use crate::automation_view::automation_value_at;
pub use flatten::{
    AudioRegion, Crossfade, FlatExpression, FlatMidiData, FlatParam, audible_pieces, audible_spans,
    crossfades, effective_tracks, flatten_audio, flatten_audio_lane, flatten_automation,
    flatten_clip_controllers, flatten_controllers, flatten_expression, flatten_midi_data,
    flatten_notes, flatten_notes_with, flatten_param_lanes, flatten_pattern_offsets,
    flatten_track_notes,
};
pub(crate) use flatten::{automation_piece, controller_piece};

/// Lowest accepted audio clip gain in dB.
pub const AUDIO_GAIN_DB_MIN: f32 = -120.0;
/// Highest accepted audio clip gain in dB.
pub const AUDIO_GAIN_DB_MAX: f32 = 24.0;
/// Largest asset frame count, source offset or fade length the model accepts (2^40 frames,
/// about 250 days at 48 kHz).
pub const MAX_AUDIO_FRAMES: u64 = 1 << 40;
/// The device type of an audio track (built by the engine).
pub const AUDIO_TRACK_TYPE: &str = "atomik.audio-track";

/// Largest tick, clip length, offset or note length the song accepts: 2^40 ticks (about 9 days
/// at 120 BPM). Keeps every sum of two tick values far from `i64` overflow.
pub const MAX_TICK: i64 = 1 << 40;

/// Most repetitions a looped clip may hold (`length <= loop_length * MAX_LOOP_REPEATS`), so
/// flattening stays bounded.
pub const MAX_LOOP_REPEATS: i64 = 4096;

impl Song {
    /// Whether any track, note lane or note clip names a live groove.
    pub fn uses_live_groove(&self) -> bool {
        self.tracks.iter().any(|t| {
            t.groove.is_some()
                || t.lanes
                    .iter()
                    .any(|l| l.groove.is_some() || l.clips.iter().any(|c| c.groove.is_some()))
        })
    }

    /// The groove called `name`: one of the song's, else a built-in one.
    pub fn groove(&self, name: &str) -> Option<Groove> {
        self.grooves
            .iter()
            .find(|g| g.name == name)
            .cloned()
            .or_else(|| builtin_groove(name))
    }

    /// The track of `device`, if any.
    pub fn track(&self, device: &DeviceKey) -> Option<&Track> {
        self.tracks.iter().find(|t| &t.device == device)
    }

    /// The write mode of the automation lane of `param` on `device`'s track.
    pub fn write_mode(&self, device: &DeviceKey, param: &str) -> WriteMode {
        self.lane_write
            .get(&(device.clone(), param.to_owned()))
            .copied()
            .unwrap_or_default()
    }

    /// A clip by id, with its track and lane index.
    pub fn clip(&self, id: ClipId) -> Option<(&Track, usize, &Clip)> {
        self.tracks.iter().find_map(|t| {
            t.lanes
                .iter()
                .enumerate()
                .find_map(|(lane, l)| l.clips.iter().find(|c| c.id == id).map(|c| (t, lane, c)))
        })
    }

    /// A take (a clip kept inside a take group, outside the lane's clip list) by its clip id:
    /// its track, lane index, group and index in the group.
    pub fn take_clip(&self, id: ClipId) -> Option<(&Track, usize, &TakeGroup, usize)> {
        self.tracks.iter().find_map(|t| {
            t.lanes.iter().enumerate().find_map(|(lane, l)| {
                l.take_groups.iter().find_map(|g| {
                    g.takes
                        .iter()
                        .position(|c| c.id == id)
                        .map(|i| (t, lane, g, i))
                })
            })
        })
    }

    /// A clip of a lane or a take by id, with its track: what the clip editors open.
    pub fn clip_or_take(&self, id: ClipId) -> Option<(&Track, &Clip)> {
        match self.clip(id) {
            Some((t, _, c)) => Some((t, c)),
            None => match self.take_clip(id) {
                Some((t, _, g, i)) => Some((t, &g.takes[i])),
                // A launcher slot clip: the clip editors open it like a lane clip.
                None => {
                    let (device, _, slot) = self.launcher.find(id)?;
                    Some((self.track(device)?, &slot.clip))
                }
            },
        }
    }

    /// A take group by id, with its track and lane index.
    pub fn take_group(&self, id: u32) -> Option<(&Track, usize, &TakeGroup)> {
        self.tracks.iter().find_map(|t| {
            t.lanes.iter().enumerate().find_map(|(lane, l)| {
                l.take_groups
                    .iter()
                    .find(|g| g.id == id)
                    .map(|g| (t, lane, g))
            })
        })
    }

    /// Every take group in track, lane and list order, with its device and lane index.
    pub fn take_groups(&self) -> impl Iterator<Item = (&DeviceKey, usize, &TakeGroup)> {
        self.tracks.iter().flat_map(|t| {
            t.lanes
                .iter()
                .enumerate()
                .flat_map(move |(i, l)| l.take_groups.iter().map(move |g| (&t.device, i, g)))
        })
    }

    /// The first free take group id (above every id in use).
    pub fn next_take_group_id(&self) -> u32 {
        self.take_groups()
            .map(|(_, _, g)| g.id)
            .max()
            .map_or(1, |m| m + 1)
    }

    /// The song End in ticks: where the song stops for a render and for the arrangement's
    /// extent. Playback does not stop there. At least 1 (see [`SongCommand::SetSongEnd`]).
    pub fn end_tick(&self) -> i64 {
        self.end
    }

    /// The tick where the last clip of a note or audio lane ends, or `None` when no such lane has
    /// a clip. Automation lanes do not count: they often run to the song End.
    pub fn content_end_tick(&self) -> Option<i64> {
        self.tracks
            .iter()
            .flat_map(|t| &t.lanes)
            .filter(|l| !matches!(l.kind, LaneKind::Automation(_)))
            .flat_map(|l| &l.clips)
            .map(Clip::end)
            .max()
    }

    /// Where an export of the whole song stops: the song End, or the end of the last clip when
    /// that comes first, so a song of four bars does not export sixteen. At least 1.
    pub fn export_end_tick(&self) -> i64 {
        match self.content_end_tick() {
            Some(content) => self.end.min(content).max(1),
            None => self.end,
        }
    }

    /// The first free marker id (above every id in use).
    pub fn next_marker_id(&self) -> u32 {
        self.markers.iter().map(|m| m.id).max().map_or(1, |m| m + 1)
    }

    /// The first free range id (above every id in use).
    pub fn next_range_id(&self) -> u32 {
        self.ranges.iter().map(|r| r.id).max().map_or(1, |r| r + 1)
    }

    /// The tick of the nearest marker strictly before `tick`.
    pub fn prev_marker_tick(&self, tick: i64) -> Option<i64> {
        self.markers
            .iter()
            .rev()
            .map(|m| m.tick)
            .find(|&t| t < tick)
    }

    /// The tick of the nearest marker strictly after `tick`.
    pub fn next_marker_tick(&self, tick: i64) -> Option<i64> {
        self.markers.iter().map(|m| m.tick).find(|&t| t > tick)
    }

    /// The tempo map compiled for tick <-> time maths (see [`atomik_core::TempoMap`]). A map
    /// that fails to compile (a document the model never produces) reads as constant at its
    /// first event's tempo, or at 120 BPM.
    pub fn tempo_table(&self) -> TempoTable {
        let points: Vec<TempoPoint> = self
            .tempo
            .iter()
            .map(|e| TempoPoint {
                tick: e.tick,
                bpm: e.bpm,
                ramp: e.ramp,
            })
            .collect();
        TempoTable::new(&points).unwrap_or_else(|_| {
            let bpm = self.tempo.first().map_or(120.0, |e| e.bpm);
            let tempo = Tempo::new(bpm)
                .or_else(|_| Tempo::new(120.0))
                .unwrap_or_else(|_| unreachable!("120 BPM is a valid tempo"));
            TempoTable::constant(tempo)
        })
    }

    /// The meter map compiled for bar <-> tick maths (see [`atomik_core::MeterMap`]); an
    /// invalid map reads as 4/4.
    pub fn meter_table(&self) -> MeterTable {
        MeterTable::new(&self.meter).unwrap_or_else(|_| MeterTable::constant(4, 4))
    }

    /// The song's tick-to-frame conversion at `sample_rate`, with the tempo map compiled once:
    /// [`Self::frame_at`] compiles the map on every call, so a planner that converts many ticks
    /// takes one of these instead.
    pub fn frame_clock(&self, sample_rate: u32) -> FrameClock {
        FrameClock {
            table: self.tempo_table(),
            sample_rate: f64::from(sample_rate),
        }
    }

    /// The song frame of a tick: `round(seconds(tick) * sample_rate)` with the tempo map
    /// (ties up, 0 for negative ticks), from [`atomik_core::TempoMap`] exactly as the engine's
    /// `song_frame` computes it, so the model and the engine agree on every frame position.
    pub fn frame_at(&self, tick: i64, sample_rate: u32) -> u64 {
        self.tempo_table()
            .map()
            .song_frame(tick, f64::from(sample_rate))
    }

    /// The time signature at bar 1 as `(beats_per_bar, beat_unit)`.
    pub fn meter(&self) -> (u8, u8) {
        self.meter.first().map_or((4, 4), |e| (e.num, e.den))
    }

    /// Ticks per bar under the meter at bar 1.
    pub fn bar_ticks(&self) -> i64 {
        bar_ticks(self.meter())
    }

    /// The bar line nearest to `tick` (halves round up; 0 for a negative tick).
    pub fn nearest_bar_line(&self, tick: i64) -> i64 {
        let table = self.meter_table();
        let meter = table.map();
        let start = meter.bar_start(meter.bar_at(tick));
        let next = meter.next_bar_line(tick);
        if tick - start < next - tick {
            start
        } else {
            next
        }
    }

    /// Ticks per bar of the bar that holds `tick`.
    pub fn bar_ticks_at(&self, tick: i64) -> i64 {
        self.meter_table().map().bar_ticks_at(tick)
    }
}

impl Lane {
    /// An empty lane of `kind`.
    pub fn new(kind: LaneKind) -> Self {
        Lane {
            kind,
            name: None,
            muted: false,
            solo: false,
            color: None,
            groove: None,
            static_value: None,
            clips: Vec::new(),
            take_groups: Vec::new(),
        }
    }

    /// An empty note lane.
    pub fn notes() -> Self {
        Self::new(LaneKind::Notes)
    }

    /// An empty audio lane.
    pub fn audio() -> Self {
        Self::new(LaneKind::Audio)
    }

    /// An empty automation lane of the parameter with key `param`.
    pub fn automation(param: impl Into<String>) -> Self {
        Self::new(LaneKind::Automation(param.into()))
    }

    /// This lane holding `clips`.
    #[must_use]
    pub fn with_clips(mut self, clips: Vec<Clip>) -> Self {
        self.clips = clips;
        self
    }

    /// This lane holding `take_groups`.
    #[must_use]
    pub fn with_take_groups(mut self, take_groups: Vec<TakeGroup>) -> Self {
        self.take_groups = take_groups;
        self
    }
}

impl Track {
    /// True for an audio track: its first lane is the audio lane. (A track only knows its
    /// device key; [`crate::RackDoc::is_audio_track`] checks the device type too.)
    pub fn is_audio(&self) -> bool {
        self.lanes.first().is_some_and(|l| l.kind.is_audio())
    }

    /// True for an automation track: it holds automation lanes alone (no note lane, no audio
    /// lane). It is the track of a device without a Notes input, a console channel or an
    /// effect, made by [`SongCommand::AddAutomationLane`]; it can be muted (its automation
    /// stops), never soloed, armed or frozen, and no solo elsewhere silences it.
    pub fn is_automation_only(&self) -> bool {
        !self.lanes.is_empty()
            && self
                .lanes
                .iter()
                .all(|l| matches!(l.kind, LaneKind::Automation(_)))
    }

    /// The leading block of lanes that hold clips played together: a note track's note lanes
    /// and every lane of an audio track (lane `i` of the iterator is `lanes[i]`). Empty on an
    /// automation track.
    pub fn stack_lanes(&self) -> impl Iterator<Item = &Lane> {
        self.lanes
            .iter()
            .take_while(|l| l.kind.is_notes() || l.kind.is_audio())
    }

    /// How many lanes [`Self::stack_lanes`] holds.
    pub fn stack_lane_count(&self) -> usize {
        self.stack_lanes().count()
    }

    /// True if lane `i` is a note lane, or a lane of an audio track.
    pub fn is_stack_lane(&self, i: usize) -> bool {
        i < self.stack_lane_count()
    }

    /// The stack lanes that play, in order: the unmuted ones, and when any is soloed only the
    /// soloed ones (see [`Lane::solo`]). Track mute and solo are not applied here.
    pub fn played_stack_lanes(&self) -> impl Iterator<Item = &Lane> {
        let any_solo = self.stack_lanes().any(|l| l.solo);
        self.stack_lanes()
            .filter(move |l| !l.muted && (!any_solo || l.solo))
    }

    /// Whether lane `i` is an audio lane that plays (see [`Self::played_stack_lanes`]).
    pub fn plays_audio_lane(&self, i: usize) -> bool {
        self.lanes.get(i).is_some_and(|l| {
            l.kind.is_audio() && !l.muted && (l.solo || !self.stack_lanes().any(|o| o.solo))
        })
    }

    /// The lanes of an audio track that play (see [`Self::played_stack_lanes`]); empty on any
    /// other track.
    pub fn played_audio_lanes(&self) -> impl Iterator<Item = &Lane> {
        self.played_stack_lanes().filter(|l| l.kind.is_audio())
    }

    /// The track's note lanes in order (lane `i` of the iterator is `lanes[i]`).
    pub fn note_lanes(&self) -> impl Iterator<Item = &Lane> {
        self.lanes.iter().take_while(|l| l.kind.is_notes())
    }

    /// The note lanes that play, in order: the unmuted ones, and when any lane is soloed only the
    /// soloed ones (see [`Lane::solo`]). Track mute and solo are not applied here.
    pub fn played_note_lanes(&self) -> impl Iterator<Item = &Lane> {
        let any_solo = self.note_lanes().any(|l| l.solo);
        self.note_lanes()
            .filter(move |l| !l.muted && (!any_solo || l.solo))
    }

    /// True when note lane `lane` plays nothing only because another note lane is soloed (a
    /// muted lane is not counted: it is silent by itself).
    pub fn silenced_by_lane_solo(&self, lane: usize) -> bool {
        self.is_stack_lane(lane) && !self.lanes[lane].solo && self.stack_lanes().any(|l| l.solo)
    }

    /// How many note lanes the track has (0 for an audio track).
    pub fn note_lane_count(&self) -> usize {
        self.note_lanes().count()
    }

    /// True if lane `i` is a note lane.
    pub fn is_note_lane(&self, i: usize) -> bool {
        i < self.note_lane_count()
    }

    /// The text to show for lane `i`: a note lane's name, else "Notes" (lane 0) or "Notes N"
    /// (the lane with index `N - 1`); an automation lane's param key; "Audio". Empty for a lane
    /// that does not exist.
    pub fn lane_label(&self, i: usize) -> String {
        match self.lanes.get(i) {
            None => String::new(),
            Some(l) => match (&l.kind, &l.name) {
                (_, Some(name)) => name.clone(),
                (LaneKind::Notes, None) if i == 0 => "Notes".into(),
                (LaneKind::Notes, None) => format!("Notes {}", i + 1),
                (LaneKind::Automation(p), None) if p == crate::steps::PATTERN_PARAM => {
                    "Pattern".into()
                }
                (LaneKind::Automation(p), None) if p == crate::SNAPSHOT_LANE_KEY => {
                    "Snapshots".into()
                }
                (LaneKind::Automation(p), None) => match crate::console_vca::vca_lane_parts(p) {
                    Some((id, kind)) => format!("Group {id} {}", kind.word()),
                    None => p.clone(),
                },
                (LaneKind::Audio, None) if i == 0 => "Audio".into(),
                (LaneKind::Audio, None) => format!("Audio {}", i + 1),
            },
        }
    }

    /// Index of the pattern lane (the automation lane of the `pattern` param), if any.
    pub fn pattern_lane(&self) -> Option<usize> {
        self.automation_lane(crate::steps::PATTERN_PARAM)
    }

    /// Index of the audio lane, if any.
    pub fn audio_lane(&self) -> Option<usize> {
        self.lanes.iter().position(|l| l.kind.is_audio())
    }

    /// Index of the automation lane of `param`, if any.
    pub fn automation_lane(&self, param: &str) -> Option<usize> {
        self.lanes
            .iter()
            .position(|l| matches!(&l.kind, LaneKind::Automation(p) if p == param))
    }
}

impl Clip {
    /// Song tick where the clip ends (exclusive).
    pub fn end(&self) -> i64 {
        self.start + self.length
    }
}

impl ClipContent {
    /// True for note content.
    pub fn is_notes(&self) -> bool {
        matches!(self, ClipContent::Notes(_))
    }

    /// True for audio content.
    pub fn is_audio(&self) -> bool {
        matches!(self, ClipContent::Audio(_))
    }
}

impl LaneKind {
    /// True for the note lane.
    pub fn is_notes(&self) -> bool {
        matches!(self, LaneKind::Notes)
    }

    /// True for the audio lane.
    pub fn is_audio(&self) -> bool {
        matches!(self, LaneKind::Audio)
    }
}

/// Ticks per beat for a meter (`PPQ * 4 / beat_unit`; at least 1).
pub fn beat_ticks(meter: (u8, u8)) -> i64 {
    (atomik_core::PPQ * 4 / i64::from(meter.1.max(1))).max(1)
}

/// Ticks per bar for a meter (at least 1).
pub fn bar_ticks(meter: (u8, u8)) -> i64 {
    beat_ticks(meter) * i64::from(meter.0.max(1))
}

/// A song tick as a 1-based bar, a 1-based beat and the ticks into that beat, under
/// `meter = (beats_per_bar, beat_unit)`. Negative ticks read as 0; the bar saturates at
/// `u32::MAX`.
pub fn bars_beats_ticks(tick: i64, meter: (u8, u8)) -> (u32, u32, u32) {
    let tick = tick.max(0);
    let (bar, beat) = (bar_ticks(meter), beat_ticks(meter));
    let in_bar = tick % bar;
    let sat = |x: i64| u32::try_from(x).unwrap_or(u32::MAX);
    (
        sat(tick / bar).saturating_add(1),
        sat(in_bar / beat + 1),
        sat(in_bar % beat),
    )
}

/// The inverse of [`bars_beats_ticks`]: `(bar, beat, ticks)` (bar and beat 1-based; 0 reads
/// as 1) to a song tick.
pub fn ticks_from_bars_beats_ticks(bbt: (u32, u32, u32), meter: (u8, u8)) -> i64 {
    let (bar, beat, tick) = bbt;
    i64::from(bar.saturating_sub(1)) * bar_ticks(meter)
        + i64::from(beat.saturating_sub(1)) * beat_ticks(meter)
        + i64::from(tick)
}

/// A song tick as `"bar.beat.tick"` (e.g. `"2.2.5"`), for position readouts.
pub fn format_bbt(tick: i64, meter: (u8, u8)) -> String {
    let (bar, beat, t) = bars_beats_ticks(tick, meter);
    format!("{bar}.{beat}.{t}")
}
