//! Reading what a VST3 plugin is: its factory classes, its buses (and negotiating the
//! arrangements the host drives), its parameters and units, its MIDI mapping and note
//! expressions, and turning that into the format-neutral [`PluginLayout`].
//!
//! The decisions are pure functions ([`unit_path`], [`kind_of`], [`roles`]) tested without a
//! plugin; the COM reading around them is exercised by the backend tests against the in-repo
//! VST3 test plugins.

use crate::util::{c_array_text, utf16_text};
use crate::values::Steps;
use atomik_device_sdk::{
    Channels, MAX_AUX_OUTPUTS, MAX_PLUGIN_PARAMS, PluginKindHint, PluginLayout, PluginParamInfo,
};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::c_void;
use std::time::{Duration, Instant};
use vst3::ComPtr;
use vst3::Steinberg::Vst::*;
use vst3::Steinberg::*;

/// One audio effect class of a factory (a component class a host may create).
#[derive(Debug, Clone)]
pub(crate) struct ClassInfo {
    pub cid: TUID,
    pub name: String,
    pub vendor: String,
    pub version: String,
    pub sub_categories: String,
}

/// The category of the classes a host instantiates (`kVstAudioEffectClass`).
const AUDIO_CLASS: &str = "Audio Module Class";

/// The audio module classes of a factory, with vendor and version from `IPluginFactory2` when
/// the factory has it (otherwise the factory's own vendor).
pub(crate) fn audio_classes(factory: &ComPtr<IPluginFactory>) -> Vec<ClassInfo> {
    let mut factory_vendor = String::new();
    // SAFETY: a zeroed PFactoryInfo is valid; the call fills it.
    let mut finfo: PFactoryInfo = unsafe { std::mem::zeroed() };
    // SAFETY: a live factory and a valid out pointer.
    if unsafe { factory.getFactoryInfo(&mut finfo) } == kResultOk {
        factory_vendor = c_array_text(&finfo.vendor);
    }
    let f2 = factory.cast::<IPluginFactory2>();
    // SAFETY: a live factory.
    let count = unsafe { factory.countClasses() };
    let mut out = Vec::new();
    for i in 0..count {
        if let Some(f2) = &f2 {
            // SAFETY: a zeroed PClassInfo2 is valid; the call fills it.
            let mut info: PClassInfo2 = unsafe { std::mem::zeroed() };
            // SAFETY: a live factory and a valid out pointer.
            if unsafe { f2.getClassInfo2(i, &mut info) } != kResultOk {
                continue;
            }
            if c_array_text(&info.category) != AUDIO_CLASS {
                continue;
            }
            out.push(ClassInfo {
                cid: info.cid,
                name: c_array_text(&info.name),
                vendor: c_array_text(&info.vendor),
                version: c_array_text(&info.version),
                sub_categories: c_array_text(&info.subCategories),
            });
        } else {
            // SAFETY: a zeroed PClassInfo is valid; the call fills it.
            let mut info: PClassInfo = unsafe { std::mem::zeroed() };
            // SAFETY: a live factory and a valid out pointer.
            if unsafe { factory.getClassInfo(i, &mut info) } != kResultOk {
                continue;
            }
            if c_array_text(&info.category) != AUDIO_CLASS {
                continue;
            }
            out.push(ClassInfo {
                cid: info.cid,
                name: c_array_text(&info.name),
                vendor: factory_vendor.clone(),
                version: String::new(),
                sub_categories: String::new(),
            });
        }
    }
    for c in &mut out {
        if c.vendor.is_empty() {
            c.vendor = factory_vendor.clone();
        }
    }
    out
}

// ----- buses ---------------------------------------------------------------------------------

/// What a bus is used for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Role {
    /// The main bus.
    Main,
    /// The sidechain: the first aux input bus.
    Sidechain,
    /// Any other bus: deactivated (a second aux input, a surround or surplus aux output).
    Unused,
    /// An aux output bus (mono or stereo, at most [`MAX_AUX_OUTPUTS`]): the host collects it into
    /// the device's `out_aux_<k>` sockets, in bus order. Outputs only.
    Aux,
}

/// One bus as the host drives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BusPlan {
    pub channels: u32,
    pub role: Role,
}

impl BusPlan {
    /// Whether the host activates this bus.
    pub(crate) fn active(&self) -> bool {
        self.role != Role::Unused
    }
}

/// The audio and event buses of a plugin and how the host drives them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct AudioPlan {
    pub inputs: Vec<BusPlan>,
    pub outputs: Vec<BusPlan>,
    pub event_in: bool,
    pub event_out: bool,
}

impl AudioPlan {
    fn find(buses: &[BusPlan], role: Role) -> Option<(usize, BusPlan)> {
        buses
            .iter()
            .copied()
            .enumerate()
            .find(|(_, b)| b.role == role)
    }

    /// The main input bus (index, plan).
    pub(crate) fn main_in(&self) -> Option<(usize, BusPlan)> {
        Self::find(&self.inputs, Role::Main)
    }

    /// The sidechain bus.
    pub(crate) fn sidechain(&self) -> Option<(usize, BusPlan)> {
        Self::find(&self.inputs, Role::Sidechain)
    }

    /// The main output bus.
    pub(crate) fn main_out(&self) -> Option<(usize, BusPlan)> {
        Self::find(&self.outputs, Role::Main)
    }

    /// How many aux output pairs the host collects.
    pub(crate) fn aux_out(&self) -> u8 {
        self.outputs.iter().filter(|b| b.role == Role::Aux).count() as u8
    }
}

/// Which input bus is the main one (the first flagged main, else the first), which is the
/// sidechain (the first other one) and the rest unused.
pub(crate) fn roles(is_main: &[bool]) -> Vec<Role> {
    let main = is_main
        .iter()
        .position(|&m| m)
        .or(if is_main.is_empty() { None } else { Some(0) });
    let mut side_taken = false;
    is_main
        .iter()
        .enumerate()
        .map(|(i, _)| {
            if Some(i) == main {
                Role::Main
            } else if !side_taken {
                side_taken = true;
                Role::Sidechain
            } else {
                Role::Unused
            }
        })
        .collect()
}

/// The channels of a speaker arrangement (one per speaker bit).
pub(crate) fn speaker_channels(arrangement: u64) -> u32 {
    arrangement.count_ones()
}

fn channels_of(n: u32, what: &str) -> Result<Channels, String> {
    match n {
        1 => Ok(Channels::Mono),
        2 => Ok(Channels::Stereo),
        _ => Err(format!(
            "unsupported {what} of {n} channels (mono or stereo only)"
        )),
    }
}

/// The SDK channel type of a plan's main bus.
pub(crate) fn main_channels(
    bus: Option<(usize, BusPlan)>,
    what: &str,
) -> Result<Option<Channels>, String> {
    bus.map(|(_, b)| channels_of(b.channels, what)).transpose()
}

const K_AUDIO: MediaType = MediaTypes_::kAudio as MediaType;
const K_EVENT: MediaType = MediaTypes_::kEvent as MediaType;
const K_INPUT: BusDirection = BusDirections_::kInput as BusDirection;
const K_OUTPUT: BusDirection = BusDirections_::kOutput as BusDirection;

fn bus_info(
    component: &ComPtr<IComponent>,
    media: MediaType,
    dir: BusDirection,
    i: i32,
) -> Option<BusInfo> {
    // SAFETY: a zeroed BusInfo is valid; the call fills it.
    let mut info: BusInfo = unsafe { std::mem::zeroed() };
    // SAFETY: a live component and a valid out pointer.
    (unsafe { component.getBusInfo(media, dir, i, &mut info) } == kResultOk).then_some(info)
}

/// Keeps the first [`MAX_AUX_OUTPUTS`] mono or stereo aux output buses as `Aux` and turns every
/// other one into `Unused` (deactivated): surround and surplus aux outputs are not collected.
pub(crate) fn limit_aux_outputs(outputs: &mut [BusPlan]) {
    let mut aux = 0usize;
    for b in outputs {
        if b.role == Role::Aux {
            if matches!(b.channels, 1 | 2) && aux < MAX_AUX_OUTPUTS {
                aux += 1;
            } else {
                b.role = Role::Unused;
            }
        }
    }
}

/// Negotiates the bus arrangements: proposes stereo for the main buses and the
/// sidechain, accepts what the plugin answers when it is mono or stereo, activates the buses the
/// host drives and deactivates the others.
///
/// # Errors
/// The reason the plugin cannot be hosted.
pub(crate) fn negotiate(
    component: &ComPtr<IComponent>,
    processor: &ComPtr<IAudioProcessor>,
) -> Result<AudioPlan, String> {
    // SAFETY: a live component.
    let (n_in, n_out) = unsafe {
        (
            component.getBusCount(K_AUDIO, K_INPUT).max(0),
            component.getBusCount(K_AUDIO, K_OUTPUT).max(0),
        )
    };
    let infos = |dir: BusDirection, n: i32| -> Vec<Option<BusInfo>> {
        (0..n)
            .map(|i| bus_info(component, K_AUDIO, dir, i))
            .collect()
    };
    let in_infos = infos(K_INPUT, n_in);
    let out_infos = infos(K_OUTPUT, n_out);
    let main_flag = |i: &Option<BusInfo>| {
        i.as_ref()
            .is_some_and(|b| b.busType == BusTypes_::kMain as BusType)
    };
    let in_roles = roles(&in_infos.iter().map(main_flag).collect::<Vec<_>>());
    let out_roles: Vec<Role> = roles(&out_infos.iter().map(main_flag).collect::<Vec<_>>())
        .into_iter()
        .map(|r| if r == Role::Main { r } else { Role::Aux })
        .collect();

    // What the plugin currently has, as the proposal's base for the buses we do not care about.
    let current = |dir: BusDirection, i: i32, fallback: u64| -> u64 {
        let mut a: SpeakerArrangement = 0;
        // SAFETY: a live processor and a valid out pointer.
        if unsafe { processor.getBusArrangement(dir, i, &mut a) } == kResultOk {
            a
        } else {
            fallback
        }
    };
    let mut ins: Vec<SpeakerArrangement> = (0..n_in)
        .map(|i| match in_roles[i as usize] {
            Role::Main | Role::Sidechain => SpeakerArr::kStereo,
            Role::Unused | Role::Aux => current(K_INPUT, i, SpeakerArr::kStereo),
        })
        .collect();
    let mut outs: Vec<SpeakerArrangement> = (0..n_out)
        .map(|i| match out_roles[i as usize] {
            Role::Main => SpeakerArr::kStereo,
            _ => current(K_OUTPUT, i, SpeakerArr::kStereo),
        })
        .collect();
    let set = |ins: &mut [SpeakerArrangement], outs: &mut [SpeakerArrangement]| -> bool {
        // SAFETY: the pointers address `ins` and `outs`, which outlive the call.
        unsafe {
            processor.setBusArrangements(
                ins.as_mut_ptr(),
                ins.len() as i32,
                outs.as_mut_ptr(),
                outs.len() as i32,
            ) == kResultTrue
        }
    };
    if !set(&mut ins, &mut outs) {
        // The plugin keeps its own arrangement: read it back and accept it when it is usable.
        for i in 0..n_in {
            ins[i as usize] = current(K_INPUT, i, ins[i as usize]);
        }
        for i in 0..n_out {
            outs[i as usize] = current(K_OUTPUT, i, outs[i as usize]);
        }
        let usable = |roles: &[Role], arr: &[u64]| {
            roles
                .iter()
                .zip(arr)
                .filter(|(r, _)| **r == Role::Main)
                .all(|(_, a)| matches!(speaker_channels(*a), 1 | 2))
        };
        if usable(&in_roles, &ins) && usable(&out_roles, &outs) {
            let _ = set(&mut ins, &mut outs);
        }
    }

    let plan_of = |roles: &[Role], arr: &[u64]| -> Vec<BusPlan> {
        roles
            .iter()
            .zip(arr)
            .map(|(r, a)| {
                let channels = speaker_channels(*a);
                // A sidechain that is not mono or stereo cannot be fed.
                let role = if *r == Role::Sidechain && !matches!(channels, 1 | 2) {
                    Role::Unused
                } else {
                    *r
                };
                BusPlan { channels, role }
            })
            .collect()
    };
    let mut outputs = plan_of(&out_roles, &outs);
    limit_aux_outputs(&mut outputs);
    let plan = AudioPlan {
        inputs: plan_of(&in_roles, &ins),
        outputs,
        // SAFETY: a live component.
        event_in: unsafe { component.getBusCount(K_EVENT, K_INPUT) } > 0,
        // SAFETY: a live component.
        event_out: unsafe { component.getBusCount(K_EVENT, K_OUTPUT) } > 0,
    };
    // The main buses must be mono or stereo.
    main_channels(plan.main_in(), "main input")?;
    main_channels(plan.main_out(), "main output")?;
    // 32-bit float is required (a 64-bit-only plugin cannot be hosted).
    // SAFETY: a live processor.
    if unsafe { processor.canProcessSampleSize(SymbolicSampleSizes_::kSample32 as i32) }
        != kResultOk
    {
        return Err("the plugin cannot process 32-bit float audio".to_string());
    }
    // Activate what the host drives, deactivate the rest.
    for (i, b) in plan.inputs.iter().enumerate() {
        // SAFETY: a live component and a valid bus index.
        unsafe { component.activateBus(K_AUDIO, K_INPUT, i as i32, u8::from(b.active())) };
    }
    for (i, b) in plan.outputs.iter().enumerate() {
        // SAFETY: as above.
        unsafe { component.activateBus(K_AUDIO, K_OUTPUT, i as i32, u8::from(b.active())) };
    }
    // Event buses: the first of each direction is driven, any further one is deactivated.
    for dir in [K_INPUT, K_OUTPUT] {
        // SAFETY: a live component.
        let count = unsafe { component.getBusCount(K_EVENT, dir) }.max(0);
        for i in 0..count {
            // SAFETY: a live component and a valid bus index.
            unsafe { component.activateBus(K_EVENT, dir, i, u8::from(i == 0)) };
        }
    }
    Ok(plan)
}

/// Whether the plugin still has the buses `plan` was made for: the same number of audio buses
/// and event buses, and the same channel count on every audio bus. A plugin that changes its
/// buses without a restart request (or whose request was lost) fails this; handing it a plan
/// with another `numInputs`/`numOutputs` is what makes `process` answer a result other than OK.
pub(crate) fn plan_is_current(
    component: &ComPtr<IComponent>,
    processor: &ComPtr<IAudioProcessor>,
    plan: &AudioPlan,
) -> bool {
    // SAFETY: a live component.
    let counts = unsafe {
        (
            component.getBusCount(K_AUDIO, K_INPUT),
            component.getBusCount(K_AUDIO, K_OUTPUT),
            component.getBusCount(K_EVENT, K_INPUT) > 0,
            component.getBusCount(K_EVENT, K_OUTPUT) > 0,
        )
    };
    if counts
        != (
            plan.inputs.len() as i32,
            plan.outputs.len() as i32,
            plan.event_in,
            plan.event_out,
        )
    {
        return false;
    }
    let same = |dir: BusDirection, buses: &[BusPlan]| {
        buses.iter().enumerate().all(|(i, b)| {
            let mut a: SpeakerArrangement = 0;
            // SAFETY: a live processor and a valid out pointer.
            let known = unsafe { processor.getBusArrangement(dir, i as i32, &mut a) } == kResultOk;
            !known || speaker_channels(a) == b.channels
        })
    };
    same(K_INPUT, &plan.inputs) && same(K_OUTPUT, &plan.outputs)
}

// ----- parameters and units ---------------------------------------------------------------------

/// The `/`-joined names of the unit chain of `id` below the root (`""` for the root or an
/// unknown unit). `units` holds `(id, parent id, name)`.
pub(crate) fn unit_path(units: &[(i32, i32, String)], id: i32) -> String {
    let mut parts: Vec<&str> = Vec::new();
    let mut at = id;
    // A cycle guard: unit trees are shallow.
    for _ in 0..32 {
        if at == kRootUnitId || at == kNoParentUnitId {
            break;
        }
        let Some((_, parent, name)) = units.iter().find(|(u, _, _)| *u == at) else {
            break;
        };
        parts.push(name);
        at = *parent;
    }
    parts.reverse();
    parts.join("/")
}

/// The units a plugin declares: `(id, parent, name)`.
fn read_units(unit_info: Option<&ComPtr<IUnitInfo>>) -> Vec<(i32, i32, String)> {
    let Some(u) = unit_info else {
        return Vec::new();
    };
    // SAFETY: a live unit info.
    let count = unsafe { u.getUnitCount() }.max(0);
    let mut out = Vec::new();
    for i in 0..count {
        // SAFETY: a zeroed UnitInfo is valid; the call fills it.
        let mut info: UnitInfo = unsafe { std::mem::zeroed() };
        // SAFETY: a live unit info and a valid out pointer.
        if unsafe { u.getUnitInfo(i, &mut info) } == kResultOk {
            out.push((info.id, info.parentUnitId, utf16_text(&info.name)));
        }
    }
    out
}

/// One program list of a unit, with the parameter that changes its program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProgramList {
    /// The program-change parameter of the unit.
    pub param: u32,
    /// The name of the list (the unit's name when the list has none).
    pub name: String,
    /// The step count of the parameter (programs - 1).
    pub steps: i32,
    /// The program names, in the list's order.
    pub programs: Vec<String>,
}

/// Most program lists offered (a plugin with more is cut).
const MAX_PROGRAM_LISTS: usize = 64;

/// The program lists the plugin's units offer, each with the program-change parameter that
/// selects one of its programs (`kIsProgramChange` on a parameter of a unit that names a
/// program list). Empty for a plugin without `IUnitInfo`, without lists, or whose lists have no
/// such parameter (a host cannot select a program then).
pub(crate) fn read_programs(controller: Option<&ComPtr<IEditController>>) -> Vec<ProgramList> {
    let Some(c) = controller else {
        return Vec::new();
    };
    let Some(u) = c.cast::<IUnitInfo>() else {
        return Vec::new();
    };
    // SAFETY: a live unit info.
    let list_count = unsafe { u.getProgramListCount() }.max(0);
    if list_count == 0 {
        return Vec::new();
    }
    // The units: id, the program list each one uses and its name.
    // SAFETY: a live unit info.
    let unit_count = unsafe { u.getUnitCount() }.max(0);
    let mut units: Vec<(i32, i32, String)> = Vec::new();
    for i in 0..unit_count {
        // SAFETY: a zeroed UnitInfo is valid; the call fills it.
        let mut info: UnitInfo = unsafe { std::mem::zeroed() };
        // SAFETY: a live unit info and a valid out pointer.
        if unsafe { u.getUnitInfo(i, &mut info) } == kResultOk {
            units.push((info.id, info.programListId, utf16_text(&info.name)));
        }
    }
    // SAFETY: a live controller.
    let count = unsafe { c.getParameterCount() }.max(0);
    let mut out: Vec<ProgramList> = Vec::new();
    for i in 0..count {
        if out.len() >= MAX_PROGRAM_LISTS {
            break;
        }
        // SAFETY: a zeroed ParameterInfo is valid; the call fills it.
        let mut info: ParameterInfo = unsafe { std::mem::zeroed() };
        // SAFETY: a live controller and a valid out pointer.
        if unsafe { c.getParameterInfo(i, &mut info) } != kResultOk
            || info.flags & ParameterInfo_::ParameterFlags_::kIsProgramChange == 0
        {
            continue;
        }
        let Some((_, list_id, unit_name)) = units.iter().find(|(id, _, _)| *id == info.unitId)
        else {
            continue;
        };
        if *list_id == kNoProgramListId {
            continue;
        }
        let mut found = None;
        for l in 0..list_count {
            // SAFETY: a zeroed ProgramListInfo is valid; the call fills it.
            let mut list: ProgramListInfo = unsafe { std::mem::zeroed() };
            // SAFETY: a live unit info and a valid out pointer.
            if unsafe { u.getProgramListInfo(l, &mut list) } == kResultOk && list.id == *list_id {
                found = Some(list);
                break;
            }
        }
        let Some(list) = found else {
            continue;
        };
        let mut programs = Vec::new();
        for p in 0..list.programCount.max(0) {
            let mut name: String128 = [0; 128];
            // SAFETY: a live unit info and a valid String128.
            let ok = unsafe { u.getProgramName(list.id, p, &mut name) } == kResultOk;
            programs.push(if ok {
                utf16_text(&name)
            } else {
                format!("Program {}", p + 1)
            });
        }
        if programs.is_empty() {
            continue;
        }
        let name = utf16_text(&list.name);
        out.push(ProgramList {
            param: info.id,
            name: if name.is_empty() {
                unit_name.clone()
            } else {
                name
            },
            steps: info.stepCount,
            programs,
        });
    }
    out
}

/// The parameters the host lists: not hidden, not read-only, not a program change, not a MIDI
/// controller proxy (`proxies`, see [`read_midi_proxies`]), in the plugin's own order, capped at
/// [`MAX_PLUGIN_PARAMS`]. Also the step counts of the stepped ones (sorted by id; a proxy that
/// is left out keeps its own, so a value for it still converts) and whether the table was cut.
pub(crate) fn read_params(
    controller: Option<&ComPtr<IEditController>>,
    proxies: &BTreeSet<u32>,
) -> (Vec<PluginParamInfo>, Steps, bool) {
    let Some(c) = controller else {
        return (Vec::new(), Vec::new(), false);
    };
    let unit_info = c.cast::<IUnitInfo>();
    let units = read_units(unit_info.as_ref());
    // SAFETY: a live controller.
    let count = unsafe { c.getParameterCount() }.max(0);
    let mut out: Vec<PluginParamInfo> = Vec::new();
    let mut seen: BTreeSet<u32> = BTreeSet::new();
    let mut steps: Steps = Vec::new();
    let mut truncated = false;
    let skip = ParameterInfo_::ParameterFlags_::kIsHidden
        | ParameterInfo_::ParameterFlags_::kIsReadOnly
        | ParameterInfo_::ParameterFlags_::kIsProgramChange;
    for i in 0..count {
        // SAFETY: a zeroed ParameterInfo is valid; the call fills it.
        let mut info: ParameterInfo = unsafe { std::mem::zeroed() };
        // SAFETY: a live controller and a valid out pointer.
        if unsafe { c.getParameterInfo(i, &mut info) } != kResultOk {
            continue;
        }
        if info.flags & skip != 0 || !seen.insert(info.id) {
            continue;
        }
        let stepped = info.stepCount > 0;
        if stepped {
            steps.push((info.id, info.stepCount as u32));
        }
        if proxies.contains(&info.id) {
            continue;
        }
        if out.len() >= MAX_PLUGIN_PARAMS {
            // The rest is not listed; the loop goes on only to collect the steps.
            truncated = true;
            continue;
        }
        out.push(PluginParamInfo {
            id: info.id,
            name: utf16_text(&info.title),
            module: unit_path(&units, info.unitId),
            min: 0.0,
            max: 1.0,
            default: info.defaultNormalizedValue,
            stepped,
            steps: info.stepCount.max(0) as u32,
        });
    }
    steps.sort_unstable();
    (out, steps, truncated)
}

/// How many controller numbers `IMidiMapping` is asked about: 0 to 127, aftertouch (128) and
/// pitch bend (129).
pub(crate) const MIDI_CONTROLLERS: usize = 130;

/// How many MIDI channels the proxy sweep asks about.
const MIDI_CHANNELS: i16 = 16;

/// The longest the whole proxy sweep may take: a plugin that is slower to answer keeps its full
/// table (see [`read_midi_proxies`]).
pub(crate) const MIDI_PROXY_BUDGET: Duration = Duration::from_millis(500);

/// The current time, for the budget of the proxy sweep only: it decides how long the host keeps
/// asking, never what the audio does.
// Justification: wall-clock time is the point of a time budget; main thread only (HI-2).
#[allow(clippy::disallowed_methods)]
fn clock() -> Instant {
    Instant::now()
}

/// The parameter ids that only stand for a MIDI controller on one channel, from `IMidiMapping`
/// asked for all 16 channels and all [`MIDI_CONTROLLERS`] numbers of the first event bus.
///
/// A plugin that emulates controllers publishes one parameter for every channel and controller
/// pair (hundreds of entries, none of them a control a person automates). Such a parameter is
/// assigned to exactly one pair, and its controller number is assigned to a different parameter
/// on at least one other channel. A parameter that every channel (or only one) reaches through
/// the same controller is a real control (a mod wheel, a volume) and is not a proxy. The mapping
/// itself is not touched: [`read_midi_map`] still tells the processor where controllers go.
///
/// `None` when the plugin has no `IMidiMapping`, or took longer than `budget` to answer (the
/// host stops asking and keeps the full table).
pub(crate) fn read_midi_proxies(
    controller: Option<&ComPtr<IEditController>>,
    budget: Duration,
) -> Option<BTreeSet<u32>> {
    let map = controller.and_then(|c| c.cast::<IMidiMapping>())?;
    let began = clock();
    // The parameter each channel gives a controller number (`None`: no assignment).
    let mut by_controller: Vec<Vec<Option<u32>>> = Vec::with_capacity(MIDI_CONTROLLERS);
    for n in 0..MIDI_CONTROLLERS {
        let mut row = Vec::with_capacity(MIDI_CHANNELS as usize);
        for channel in 0..MIDI_CHANNELS {
            if clock().saturating_duration_since(began) > budget {
                return None;
            }
            let mut id: ParamID = 0;
            // SAFETY: a live mapping and a valid out pointer.
            let assigned =
                unsafe { map.getMidiControllerAssignment(0, channel, n as i16, &mut id) }
                    == kResultTrue;
            row.push(assigned.then_some(id));
        }
        by_controller.push(row);
    }
    Some(proxy_ids(&by_controller))
}

/// The proxies among `by_controller` (one row per controller number, one slot per channel; see
/// [`read_midi_proxies`]): the ids assigned once, on a controller number whose channels do not
/// all reach the same parameter.
pub(crate) fn proxy_ids(by_controller: &[Vec<Option<u32>>]) -> BTreeSet<u32> {
    let mut uses: BTreeMap<u32, u32> = BTreeMap::new();
    for id in by_controller.iter().flatten().flatten() {
        *uses.entry(*id).or_insert(0) += 1;
    }
    let mut out = BTreeSet::new();
    for row in by_controller {
        let distinct: BTreeSet<u32> = row.iter().flatten().copied().collect();
        if distinct.len() < 2 {
            continue;
        }
        out.extend(distinct.into_iter().filter(|id| uses[id] == 1));
    }
    out
}

/// The params the plugin maps MIDI controllers to, for the first event bus and channel 0
/// (`None` where a controller has no assignment).
pub(crate) fn read_midi_map(controller: Option<&ComPtr<IEditController>>) -> Vec<Option<u32>> {
    let mut table = vec![None; MIDI_CONTROLLERS];
    let Some(map) = controller.and_then(|c| c.cast::<IMidiMapping>()) else {
        return table;
    };
    for (n, slot) in table.iter_mut().enumerate() {
        let mut id: ParamID = 0;
        // SAFETY: a live mapping and a valid out pointer.
        if unsafe { map.getMidiControllerAssignment(0, 0, n as i16, &mut id) } == kResultTrue {
            *slot = Some(id);
        }
    }
    table
}

/// The note expression types the plugin supports on the first event bus, as a bit per type id
/// (type ids above 31 are not tracked).
pub(crate) fn read_expressions(controller: Option<&ComPtr<IEditController>>) -> u32 {
    let Some(ex) = controller.and_then(|c| c.cast::<INoteExpressionController>()) else {
        return 0;
    };
    // SAFETY: a live controller.
    let count = unsafe { ex.getNoteExpressionCount(0, 0) }.max(0);
    let mut mask = 0u32;
    for i in 0..count {
        // SAFETY: a zeroed info is valid; the call fills it.
        let mut info: NoteExpressionTypeInfo = unsafe { std::mem::zeroed() };
        // SAFETY: a live controller and a valid out pointer.
        if unsafe { ex.getNoteExpressionInfo(0, 0, i, &mut info) } == kResultOk && info.typeId < 32
        {
            mask |= 1 << info.typeId;
        }
    }
    mask
}

/// The plugin's kind: an instrument has note input, audio output and the `Instrument`
/// sub category; a plugin with note output and no audio output is a note effect; the rest are
/// effects.
pub(crate) fn kind_of(
    sub_categories: &str,
    notes_in: bool,
    notes_out: bool,
    has_audio_out: bool,
) -> PluginKindHint {
    let instrument = sub_categories.split('|').any(|c| c.trim() == "Instrument");
    if !has_audio_out && notes_out {
        PluginKindHint::NoteEffect
    } else if instrument && notes_in && has_audio_out {
        PluginKindHint::Instrument
    } else {
        PluginKindHint::Effect
    }
}

/// Everything read from a created plugin.
#[derive(Debug, Clone)]
pub(crate) struct Read {
    pub layout: PluginLayout,
    pub plan: AudioPlan,
    pub steps: Steps,
    pub midi: Vec<Option<u32>>,
    pub expressions: u32,
    pub params_truncated: bool,
}

/// What an instance holds before its buses and params are read.
pub(crate) fn empty_read(class: &ClassInfo) -> Read {
    Read {
        layout: PluginLayout {
            name: class.name.clone(),
            vendor: class.vendor.clone(),
            version: class.version.clone(),
            kind_hint: PluginKindHint::Effect,
            main_in: None,
            main_out: None,
            sidechain: false,
            notes_in: false,
            notes_out: false,
            aux_out: 0,
            params: Vec::new(),
        },
        plan: AudioPlan::default(),
        steps: Vec::new(),
        midi: vec![None; MIDI_CONTROLLERS],
        expressions: 0,
        params_truncated: false,
    }
}

/// Reads the layout of a plugin whose buses are negotiated.
///
/// # Errors
/// The reason the plugin cannot be hosted.
pub(crate) fn read(
    class: &ClassInfo,
    plan: AudioPlan,
    controller: Option<&ComPtr<IEditController>>,
) -> Result<Read, String> {
    let main_in = main_channels(plan.main_in(), "main input")?;
    let main_out = main_channels(plan.main_out(), "main output")?;
    let proxies = read_midi_proxies(controller, MIDI_PROXY_BUDGET).unwrap_or_default();
    let (params, steps, params_truncated) = read_params(controller, &proxies);
    let layout = PluginLayout {
        name: class.name.clone(),
        vendor: class.vendor.clone(),
        version: class.version.clone(),
        kind_hint: kind_of(
            &class.sub_categories,
            plan.event_in,
            plan.event_out,
            main_out.is_some(),
        ),
        main_in,
        main_out,
        sidechain: plan.sidechain().is_some(),
        notes_in: plan.event_in,
        notes_out: plan.event_out,
        aux_out: plan.aux_out(),
        params,
    };
    Ok(Read {
        layout,
        plan,
        steps,
        midi: read_midi_map(controller),
        expressions: read_expressions(controller),
        params_truncated,
    })
}

/// A COM pointer from a raw out pointer the plugin filled (owned, or `None` for null).
///
/// # Safety
/// `obj` must be null or one owned reference to an interface of type `I`.
pub(crate) unsafe fn owned<I: vst3::Interface>(obj: *mut c_void) -> Option<ComPtr<I>> {
    // SAFETY: the caller guarantees ownership and the interface type.
    unsafe { ComPtr::from_raw(obj.cast::<I>()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roles_pick_the_flagged_main_then_the_first_other_as_sidechain() {
        assert_eq!(roles(&[]), []);
        assert_eq!(roles(&[true]), [Role::Main]);
        assert_eq!(roles(&[true, false]), [Role::Main, Role::Sidechain]);
        assert_eq!(roles(&[false, true]), [Role::Sidechain, Role::Main]);
        assert_eq!(
            roles(&[true, false, false, false]),
            [Role::Main, Role::Sidechain, Role::Unused, Role::Unused]
        );
        // No flag: the first bus is the main one.
        assert_eq!(roles(&[false, false]), [Role::Main, Role::Sidechain]);
    }

    #[test]
    fn aux_outputs_are_the_mono_and_stereo_buses_up_to_the_cap() {
        let bus = |channels, role| BusPlan { channels, role };
        let mut outs = vec![
            bus(2, Role::Main),
            bus(1, Role::Aux),
            bus(6, Role::Aux),
            bus(2, Role::Aux),
        ];
        outs.extend((0..6).map(|_| bus(2, Role::Aux)));
        limit_aux_outputs(&mut outs);
        let roles: Vec<Role> = outs.iter().map(|b| b.role).collect();
        assert_eq!(roles[0], Role::Main);
        assert_eq!(roles[1], Role::Aux, "mono counts");
        assert_eq!(roles[2], Role::Unused, "surround is deactivated");
        let plan = AudioPlan {
            outputs: outs,
            ..AudioPlan::default()
        };
        assert_eq!(plan.aux_out() as usize, MAX_AUX_OUTPUTS);
        assert!(plan.outputs[1].active() && !plan.outputs[2].active());
        assert_eq!(
            plan.outputs
                .iter()
                .filter(|b| b.role == Role::Unused)
                .count(),
            2,
            "the surround bus and the one past the cap"
        );
    }

    #[test]
    fn speaker_arrangements_count_their_speakers() {
        assert_eq!(speaker_channels(SpeakerArr::kMono), 1);
        assert_eq!(speaker_channels(SpeakerArr::kStereo), 2);
        assert_eq!(speaker_channels(SpeakerArr::k51), 6);
        assert_eq!(speaker_channels(0), 0);
    }

    #[test]
    fn only_mono_and_stereo_main_buses_are_usable() {
        let b = |channels| {
            Some((
                0,
                BusPlan {
                    channels,
                    role: Role::Main,
                },
            ))
        };
        assert_eq!(main_channels(b(1), "x"), Ok(Some(Channels::Mono)));
        assert_eq!(main_channels(b(2), "x"), Ok(Some(Channels::Stereo)));
        assert_eq!(main_channels(None, "x"), Ok(None));
        let e = main_channels(b(6), "main input").unwrap_err();
        assert!(
            e.contains("6 channels") && e.contains("mono or stereo"),
            "{e}"
        );
    }

    #[test]
    fn unit_paths_join_the_chain_below_the_root() {
        let units = vec![
            (0, -1, "Root".to_string()),
            (1, 0, "Bank".to_string()),
            (2, 1, "Group 3".to_string()),
            (3, 0, "Main".to_string()),
        ];
        assert_eq!(unit_path(&units, 0), "");
        assert_eq!(unit_path(&units, 3), "Main");
        assert_eq!(unit_path(&units, 2), "Bank/Group 3");
        assert_eq!(unit_path(&units, 99), "", "an unknown unit has no path");
        let cyclic = vec![(1, 2, "A".to_string()), (2, 1, "B".to_string())];
        assert!(unit_path(&cyclic, 1).len() < 200, "a cycle ends");
    }

    #[test]
    fn the_kind_follows_buses_and_sub_categories() {
        assert_eq!(kind_of("Fx", false, false, true), PluginKindHint::Effect);
        assert_eq!(
            kind_of("Instrument|Synth", true, false, true),
            PluginKindHint::Instrument
        );
        assert_eq!(
            kind_of("Instrument", true, true, false),
            PluginKindHint::NoteEffect
        );
        // An `Instrument` that takes no notes is an effect, an `Fx` with notes in is one too.
        assert_eq!(
            kind_of("Instrument", false, false, true),
            PluginKindHint::Effect
        );
        assert_eq!(kind_of("Fx", true, false, true), PluginKindHint::Effect);
        assert_eq!(
            kind_of("Fx|Instrument|Reverb", true, false, true),
            PluginKindHint::Instrument
        );
        assert_eq!(
            kind_of("Instrumental", true, false, true),
            PluginKindHint::Effect
        );
    }

    /// One row per controller number, one slot per channel.
    fn rows(f: impl Fn(usize, usize) -> Option<u32>) -> Vec<Vec<Option<u32>>> {
        (0..MIDI_CONTROLLERS)
            .map(|n| (0..16).map(|c| f(n, c)).collect())
            .collect()
    }

    #[test]
    fn a_parameter_per_channel_and_controller_is_a_proxy() {
        let map = rows(|n, c| (n < 128).then(|| 1_000 + (c * 128 + n) as u32));
        let proxies = proxy_ids(&map);
        assert_eq!(proxies.len(), 16 * 128);
        assert!(proxies.contains(&1_000) && proxies.contains(&(1_000 + 16 * 128 - 1)));
    }

    #[test]
    fn a_parameter_every_channel_reaches_through_one_controller_is_a_real_control() {
        // The mod wheel goes to param 7 on every channel; CC 74 has a stand-in per channel.
        let map = rows(|n, c| match n {
            1 => Some(7),
            74 => Some(500 + c as u32),
            _ => None,
        });
        let proxies = proxy_ids(&map);
        assert!(!proxies.contains(&7));
        assert_eq!(proxies.len(), 16);
    }

    #[test]
    fn a_mapping_on_one_channel_only_or_none_at_all_lists_everything() {
        let one_channel = rows(|n, c| (c == 0 && n < 4).then_some(n as u32));
        assert!(proxy_ids(&one_channel).is_empty());
        assert!(proxy_ids(&rows(|_, _| None)).is_empty());
        // The same parameter assigned twice (two controllers share it) is not a stand-in.
        let shared = rows(|n, c| (n < 2).then(|| 100 + c as u32));
        assert!(proxy_ids(&shared).is_empty(), "each id is assigned twice");
    }
}
