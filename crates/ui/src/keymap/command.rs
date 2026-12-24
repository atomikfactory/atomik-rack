//! The command registry: every action reachable by a key or a menu.

use super::context::Context;

/// The group a command is listed under (the areas).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Group {
    /// File, settings and other app-wide commands.
    Global,
    /// Playback, recording, locators, tempo.
    Transport,
    /// Panes, zoom, cables.
    View,
    /// Clipboard, selection, undo.
    Edit,
    /// Rack devices.
    Rack,
    /// Arrangement.
    Sequencer,
    /// Clip, note and pattern editors.
    Editor,
    /// Console.
    Mixer,
    /// Device browser.
    Browser,
    /// The file browser panel.
    Files,
    /// The Piano Keys strip.
    Keys,
    /// Creating devices, tracks and channels.
    Create,
    /// The tool palette.
    Tools,
}

impl Group {
    /// Every group, in listing order.
    pub const ALL: [Group; 13] = [
        Group::Global,
        Group::Transport,
        Group::View,
        Group::Edit,
        Group::Rack,
        Group::Sequencer,
        Group::Editor,
        Group::Mixer,
        Group::Browser,
        Group::Files,
        Group::Keys,
        Group::Create,
        Group::Tools,
    ];

    /// The group title.
    pub fn title(self) -> &'static str {
        match self {
            Group::Global => "Global",
            Group::Transport => "Transport",
            Group::View => "View",
            Group::Edit => "Edit",
            Group::Rack => "Rack",
            Group::Sequencer => "Sequencer",
            Group::Editor => "Editor",
            Group::Mixer => "Mixer",
            Group::Browser => "Browser",
            Group::Files => "Files",
            Group::Keys => "Piano Keys",
            Group::Create => "Create",
            Group::Tools => "Tools",
        }
    }
}

/// The argument a command can be bound with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArgKind {
    /// One of a fixed list of names.
    Choice(&'static [&'static str]),
}

impl ArgKind {
    /// Whether `value` is a valid argument.
    pub fn accepts(&self, value: &str) -> bool {
        match self {
            ArgKind::Choice(choices) => choices.contains(&value),
        }
    }
}

/// One command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandDef {
    /// Stable dotted id (`edit.duplicate`).
    pub id: &'static str,
    /// Menu text (Atomik's own words); a trailing `\u{2026}` marks a command that opens a dialog.
    pub label: &'static str,
    /// A shorter text for the menu bar when the command sits inside a submenu that already names
    /// what it is about (`Slower` in a Speed submenu). The palette and the keymap keep `label`.
    pub menu_label: Option<&'static str>,
    /// The menu text of each argument choice that appears in a menu, as `(choice, text)`: a
    /// choice with no entry is shown with the label of the command.
    pub choice_labels: &'static [(&'static str, &'static str)],
    /// The group it is listed under.
    pub group: Group,
    /// The context it is bound in by default.
    pub context: Context,
    /// The argument it can be bound with.
    pub args: Option<ArgKind>,
    /// Whether holding the key repeats it.
    pub repeatable: bool,
    /// Whether it has a menu item.
    pub menu: bool,
    /// Whether it may decline, so the next binding (lower context, then Global) runs.
    pub can_decline: bool,
}

const fn cmd(id: &'static str, label: &'static str, group: Group, context: Context) -> CommandDef {
    CommandDef {
        id,
        label,
        menu_label: None,
        choice_labels: &[],
        group,
        context,
        args: None,
        repeatable: false,
        menu: false,
        can_decline: false,
    }
}

impl CommandDef {
    /// The text of the menu bar item for this command with `arg`: the label of the choice, else
    /// the menu label, else the label.
    pub fn menu_text(&self, arg: Option<&str>) -> &'static str {
        arg.and_then(|a| self.choice_label(a))
            .or(self.menu_label)
            .unwrap_or(self.label)
    }

    /// The menu text of the choice `arg`, if it has one.
    pub fn choice_label(&self, arg: &str) -> Option<&'static str> {
        self.choice_labels
            .iter()
            .find_map(|(a, l)| (*a == arg).then_some(*l))
    }

    const fn menu_label(mut self, label: &'static str) -> Self {
        self.menu_label = Some(label);
        self
    }
    const fn choice_labels(mut self, labels: &'static [(&'static str, &'static str)]) -> Self {
        self.choice_labels = labels;
        self
    }
    const fn arg(mut self, choices: &'static [&'static str]) -> Self {
        self.args = Some(ArgKind::Choice(choices));
        self
    }
    const fn rep(mut self) -> Self {
        self.repeatable = true;
        self
    }
    const fn menu(mut self) -> Self {
        self.menu = true;
        self
    }
    const fn decline(mut self) -> Self {
        self.can_decline = true;
        self
    }
}

/// The values of `keys.note`: the key of the Piano Keys strip a computer key plays, from the
/// strip's lowest C (`c`) up to the F above the next C (`f_up`).
pub const KEYS_NOTE_ARGS: &[&str] = &[
    "c",
    "c_sharp",
    "d",
    "d_sharp",
    "e",
    "f",
    "f_sharp",
    "g",
    "g_sharp",
    "a",
    "a_sharp",
    "b",
    "c_up",
    "c_sharp_up",
    "d_up",
    "d_sharp_up",
    "e_up",
    "f_up",
];
/// The values of `keys.velocity`: the number keys `1` to `0` (10 is the `0` key).
pub const KEYS_VELOCITY_ARGS: &[&str] = &["1", "2", "3", "4", "5", "6", "7", "8", "9", "10"];
/// The values of `view.cables`.
pub const CABLE_ARGS: &[&str] = &["show", "hover", "selected", "auto", "hide"];
/// The values of `view.rack_sort`.
pub const RACK_SORT_ARGS: &[&str] = &["free", "per_track", "auto_group"];
/// The values of `launcher.quantize`: how long a launch waits.
pub const LAUNCH_QUANTIZE_ARGS: &[&str] = &[
    "none",
    "sixteenth",
    "eighth",
    "quarter",
    "half",
    "bar",
    "two_bars",
    "four_bars",
];
/// The values of `assist.ask`: a preset of the inline menu (see `InlinePreset::id`), `custom` for
/// the prompt box, `setup` for the entry that opens the assistant's settings.
pub const ASK_ARGS: &[&str] = &[
    "make_variation",
    "fill_gap",
    "tighten",
    "darker",
    "brighter",
    "explain_this",
    "custom",
    "setup",
];
/// The values of `view.theme`.
pub const THEME_ARGS: &[&str] = &["dark", "light", "system"];
/// The values of `view.app_zoom`: the zoom of every window in percent, or a step.
pub const APP_ZOOM_ARGS: &[&str] = &[
    "75", "100", "125", "150", "175", "200", "in", "out", "reset",
];
/// The values of `view.focus_window`: the window to bring forward.
pub const WINDOW_ARGS: &[&str] = &["main", "rack", "mixer"];
/// The values of `window.song`: the place in the list of open songs, 0 the first.
pub const SONG_ARGS: &[&str] = &["0", "1", "2", "3", "4", "5", "6", "7", "8"];
/// The values of `transport.input_quantize`.
pub const QUANTIZE_ARGS: &[&str] = &["off", "eighth", "sixteenth"];
/// The values of `sync.clock_lock`: how tightly the song is held to a followed MIDI clock.
pub const CLOCK_LOCK_ARGS: &[&str] = &["tight", "normal", "loose"];
/// The values of `transport.loop_move`: the loop moves by bars or its length changes by bars.
pub const LOOP_MOVE_ARGS: &[&str] = &["bar:-1", "bar:+1", "length:-1", "length:+1"];
/// The values of `transport.go_locator`.
pub const LOCATOR_ARGS: &[&str] = &["left", "right"];
/// The values of `file.open_recent`: the place in the recent list, 0 the newest song.
pub const RECENT_ARGS: &[&str] = &["0", "1", "2", "3", "4", "5", "6", "7"];
/// The values of `sequencer.ara_edit`: the place of the plugin in the list the Edit with ARA
/// Plugin menu shows (the installed ARA plugins sorted by name), 0 the first.
pub const ARA_EDIT_ARGS: &[&str] = &[
    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16",
    "17", "18", "19", "20", "21", "22", "23", "24", "25", "26", "27", "28", "29", "30", "31",
];
/// The values of `file.new_template`: the place in the list of the template folder, 0 the first.
pub const TEMPLATE_ARGS: &[&str] = &[
    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15",
];
/// The values of `file.export_for`: the place in the list of export presets, 0 the first (the
/// built-in presets come first, then the user's).
pub const EXPORT_FOR_ARGS: &[&str] = &[
    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16",
    "17", "18", "19", "20",
];
/// The values of `file.new_rate` and `file.convert_rate`: the project sample rate in Hz.
pub const RATE_ARGS: &[&str] = &["44100", "48000", "88200", "96000", "192000"];
/// The values of `file.midi_resolution`: the ticks per quarter note of an exported MIDI file
/// (`native` is the model's own 15 360).
pub const MIDI_RESOLUTION_ARGS: &[&str] = &["native", "960", "480"];
/// The values of `mixer.meter_mode`: the ballistics of the console strip meters.
pub const METER_MODE_ARGS: &[&str] = &["peak", "ppm", "vu"];
/// The values of `mixer.morph_time`: how long a morph between two snapshots takes, in seconds.
pub const MORPH_TIME_ARGS: &[&str] = &["1", "2", "4", "8"];
/// The values of `mixer.reference_band`: the band the mix and the reference are limited to.
pub const REFERENCE_BAND_ARGS: &[&str] = &["full", "sub", "low", "mid", "high"];
/// The values of `mixer.reference_solo`: the stereo part the mix and the reference are limited to.
pub const REFERENCE_SOLO_ARGS: &[&str] = &["off", "mid", "side"];
/// The values of `mixer.reference_cue`: where the selected reference starts from.
pub const REFERENCE_CUE_ARGS: &[&str] = &["playhead", "follow"];
/// The values of `mixer.select_reference`: the reference track, counted from 1.
pub const REFERENCE_SELECT_ARGS: &[&str] = &[
    "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16",
];
/// The values of `audio.input_channels`: the host inputs the project asks for.
pub const INPUT_CHANNEL_ARGS: &[&str] = &["0", "1", "2", "4", "8", "16", "32", "64"];
/// The values of `audio.output_channels`: the host outputs the project asks for.
pub const OUTPUT_CHANNEL_ARGS: &[&str] = &["1", "2", "4", "8", "16", "32", "64"];
/// The values of `midi.map_command`: the commands a control can be mapped to.
pub const MAP_COMMAND_ARGS: &[&str] = &[
    "undo",
    "redo",
    "track_prev",
    "track_next",
    "preset_prev",
    "preset_next",
];
/// The values of `sequencer.set_snap_mode`.
pub const SNAP_MODE_ARGS: &[&str] = &["absolute", "relative"];
/// The values of `sequencer.set_snap`.
pub const SNAP_ARGS: &[&str] = &[
    "off",
    "bar",
    "half",
    "beat",
    "eighth",
    "sixteenth",
    "thirtysecond",
    "sixtyfourth",
    "onetwentyeighth",
    "half_triplet",
    "quarter_triplet",
    "eighth_triplet",
    "sixteenth_triplet",
    "thirtysecond_triplet",
    "grid",
];
/// The values of `editor.set_scale_root`: the twelve pitch classes, C first.
pub const ROOT_ARGS: &[&str] = &[
    "c", "c_sharp", "d", "d_sharp", "e", "f", "f_sharp", "g", "g_sharp", "a", "a_sharp", "b",
];
/// The values of `editor.set_scale`: the scale kinds (`chromatic` clears the scale).
pub const SCALE_ARGS: &[&str] = &[
    "chromatic",
    "major",
    "natural_minor",
    "harmonic_minor",
    "melodic_minor",
    "dorian",
    "phrygian",
    "lydian",
    "mixolydian",
    "locrian",
    "major_pentatonic",
    "minor_pentatonic",
    "blues",
    "whole_tone",
    "phrygian_dominant",
    "hungarian_minor",
];
/// The values of `editor.set_chord`: no chord, the chords, the song chord and the diatonic chords.
pub const CHORD_ARGS: &[&str] = &[
    "none",
    "major",
    "minor",
    "dim",
    "aug",
    "sus2",
    "sus4",
    "6",
    "m6",
    "7",
    "maj7",
    "m7",
    "m7b5",
    "dim7",
    "9",
    "maj9",
    "m9",
    "add9",
    "11",
    "13",
    "power",
    "octave",
    "lane",
    "diatonic_triad",
    "diatonic_seventh",
    "diatonic_ninth",
];
/// The values of `editor.set_chord_inversion`.
pub const INVERSION_ARGS: &[&str] = &["0", "1", "2", "3"];
/// The values of `editor.fold_set`.
pub const FOLD_ARGS: &[&str] = &["off", "scale", "used"];
/// The values of `editor.set_arp_pattern`.
pub const ARP_PATTERN_ARGS: &[&str] = &["up", "down", "up_down", "down_up", "random", "as_played"];
/// The values of `editor.set_arp_gate`: the gate in percent.
pub const ARP_GATE_ARGS: &[&str] = &["25", "50", "75", "100"];
/// The values of `editor.set_arp_octaves`.
pub const ARP_OCTAVE_ARGS: &[&str] = &["1", "2", "3"];
/// The values of `editor.set_strum_amount`: the note value of the delay per note (`64` is 1/64).
pub const STRUM_AMOUNT_ARGS: &[&str] = &["128", "64", "32", "16"];
/// The values of `editor.set_strum_direction`.
pub const STRUM_DIRECTION_ARGS: &[&str] = &["up", "down"];
/// The values of `editor.step_shift`: which way the hits of the step editor's grid move.
pub const STEP_SHIFT_ARGS: &[&str] = &["right", "left"];
/// The values of the `editor.trainer_*` commands that step a number: up or down.
pub const TRAINER_UP_DOWN_ARGS: &[&str] = &["up", "down"];
/// The values of `editor.trainer_key`: the tonic a semitone either way, or the mode.
pub const TRAINER_KEY_ARGS: &[&str] = &["up", "down", "major", "minor"];
/// The values of `editor.trainer_mode`: timed, timed and verified by the input, or listen.
pub const TRAINER_MODE_ARGS: &[&str] = &["timed", "verified", "listen"];
/// The values of `editor.trainer_order`: how the chords follow one another.
pub const TRAINER_ORDER_ARGS: &[&str] = &["sequential", "random", "pair"];
/// The values of `editor.trainer_pair`: which chord of the pair moves on.
pub const TRAINER_PAIR_ARGS: &[&str] = &["a", "b"];
/// The values of `editor.trainer_source`: where the chords of the drill come from.
pub const TRAINER_SOURCE_ARGS: &[&str] = &["key", "list", "song"];
/// The values of `editor.trainer_voicing`: the next or previous fingering of the selected chord.
pub const TRAINER_VOICING_ARGS: &[&str] = &["next", "prev"];
/// The values of `editor.sheet_select`: the neighbour sheet.
pub const SHEET_SELECT_ARGS: &[&str] = &["next", "previous"];
/// The values of `editor.sheet_transpose`: a semitone either way, or back to the written key.
pub const SHEET_TRANSPOSE_ARGS: &[&str] = &["up", "down", "reset"];
/// The values of `editor.sheet_capo`: a fret either way, or no capo.
pub const SHEET_CAPO_ARGS: &[&str] = &["up", "down", "off"];
/// The values of `editor.sheet_spelling`: `next` cycles automatic, sharps and flats.
pub const SHEET_SPELLING_ARGS: &[&str] = &["next", "auto", "sharps", "flats"];
/// The values of `editor.sheet_font`: the text size of the chord sheet.
pub const SHEET_FONT_ARGS: &[&str] = &["larger", "smaller"];
/// The values of `practice.speed`: the practice speed in percent, every five from 25 to 150.
pub const PRACTICE_SPEED_ARGS: &[&str] = &[
    "25", "30", "35", "40", "45", "50", "55", "60", "65", "70", "75", "80", "85", "90", "95",
    "100", "105", "110", "115", "120", "125", "130", "135", "140", "145", "150",
];
/// The values of `practice.count_in`: bars of count-in before a plain playback.
pub const PRACTICE_COUNT_IN_ARGS: &[&str] = &["off", "1", "2"];
/// The values of `transport.clip_param_mode`: how parameter moves are written into the clips.
pub const CLIP_PARAM_MODE_ARGS: &[&str] = &["overwrite", "touch", "latch"];
/// The values of `view.fretboard_labels`: what the dots of the fretboard say.
pub const FRETBOARD_LABELS_ARGS: &[&str] = &["notes", "frets", "intervals"];
/// The values of the `practice.trainer_*` commands: a value of the speed trainer up or down.
pub const PRACTICE_TRAINER_ARGS: &[&str] = &["up", "down"];
/// The values of `editor.sheet_autoscroll`: start or stop, the speed, or follow the transport.
pub const SHEET_AUTOSCROLL_ARGS: &[&str] = &["toggle", "faster", "slower", "sync"];
/// The values of `editor.tab_duration`: the note values of the tab editor, longest first.
pub const TAB_DURATION_ARGS: &[&str] = &[
    "whole",
    "half",
    "quarter",
    "eighth",
    "sixteenth",
    "thirty_second",
    "sixty_fourth",
];
/// The values of `editor.tab_technique`: the techniques the tab editor toggles on the note under
/// the cursor or the selection. `bend`, `bend_release`, `pre_bend` and `pre_bend_release` use
/// the bend amount (`editor.tab_bend_amount`); `clear` removes every technique.
pub const TAB_TECHNIQUE_ARGS: &[&str] = &[
    "hammer_on",
    "pull_off",
    "slide_legato",
    "slide_shift",
    "slide_in_below",
    "slide_in_above",
    "slide_out_down",
    "slide_out_up",
    "bend",
    "bend_quarter",
    "bend_half",
    "bend_full",
    "bend_one_half",
    "bend_two",
    "bend_release",
    "pre_bend",
    "pre_bend_release",
    "vibrato",
    "vibrato_wide",
    "harmonic",
    "harmonic_artificial",
    "palm_mute",
    "let_ring",
    "dead",
    "ghost",
    "accent",
    "tap",
    "clear",
];
/// The values of `editor.tab_bend_amount`: the bend in tones.
pub const TAB_BEND_ARGS: &[&str] = &[
    "quarter_tone",
    "half_tone",
    "one_tone",
    "tone_and_half",
    "two_tones",
];
/// The values of `editor.tab_extend`: which way the selection grows.
pub const TAB_EXTEND_ARGS: &[&str] = &["left", "right", "up", "down"];
/// The values of `editor.tab_refret`: `choose` opens the list of positions.
pub const TAB_REFRET_ARGS: &[&str] = &["choose", "automatic", "lowest"];
/// The values of `editor.tab_transpose`: a semitone or an octave.
pub const TAB_TRANSPOSE_ARGS: &[&str] = &["up", "down", "octave_up", "octave_down"];
/// The values of `rack.set_skin`: the standard panel and the ids of the skins
/// ([`crate::skin::SkinId`]).
pub const SKIN_ARGS: &[&str] = &["standard", "hardware", "synthwave"];
/// The values of `sequencer.marker_color`: the palette names and `none`.
pub const MARKER_COLOR_ARGS: &[&str] =
    &["none", "red", "orange", "yellow", "green", "blue", "purple"];
/// The values of `sequencer.track_color`: the palette names, `none`, and `custom`, which opens
/// the colour picker.
pub const TRACK_COLOR_ARGS: &[&str] = &[
    "none", "red", "orange", "yellow", "green", "blue", "purple", "custom",
];
/// The values of `sequencer.clip_color` and `sequencer.lane_color`: the palette names, and
/// `track` for the colour of the clip's (or the lane's) track.
pub const CLIP_COLOR_ARGS: &[&str] = &[
    "track", "red", "orange", "yellow", "green", "blue", "purple",
];
/// The values of `sequencer.lane_split`: the rule that splits a take between two armed lanes, and
/// the two steps of its point.
pub const LANE_SPLIT_ARGS: &[&str] = &["off", "by_key", "by_velocity", "lower", "raise"];
/// The values of `sequencer.convert_loop`: one clip, or one clip per repetition.
pub const CONVERT_LOOP_ARGS: &[&str] = &["single", "separate"];
/// The values of `sequencer.track_height`: the height presets.
pub const TRACK_HEIGHT_ARGS: &[&str] = &["small", "medium", "large", "fit", "minimise"];
/// The values of `sequencer.record_stretch`: the stretch type new recordings on the selected audio
/// tracks get (the choices of the track's `rec_stretch` param).
pub const REC_STRETCH_ARGS: &[&str] = atomik_core::REC_STRETCH_MODES;
/// The values of `sequencer.fold_lanes`.
pub const LANE_FOLD_ARGS: &[&str] = &["fold", "unfold"];
/// The values of `sequencer.audio_fade_shape`.
pub const FADE_SHAPE_ARGS: &[&str] = &["linear", "equal_power", "exponential", "s_curve"];
/// The values of `sequencer.audio_crossfade`: `toggle` turns the crossfade on (equal power) or off.
pub const CROSSFADE_ARGS: &[&str] = &[
    "toggle",
    "off",
    "linear",
    "equal_power",
    "exponential",
    "s_curve",
];
/// The values of `sequencer.chop_clips`: the length of the pieces.
pub const CHOP_ARGS: &[&str] = &["bar", "half_bar", "beat", "eighth", "sixteenth"];
/// The values of `sequencer.cleanup_automation` and `editor.thin_controllers`: how hard the
/// points are thinned.
pub const CLEANUP_ARGS: &[&str] = &["normal", "heavy", "maximum"];
/// The values of `sequencer.reverse_clips`: notes mirror as bars or by their starts; `default`
/// (also no value) does what the Workflow preference says.
pub const REVERSE_ARGS: &[&str] = &["default", "bars", "starts"];
/// The values of `sequencer.scale_tempo`: `double` and `halve` change the tempo of the selection
/// by 200 % and 50 %; a number is the new tempo in percent of the old one; `dialog` opens the
/// panel where any percentage is typed.
pub const SCALE_TEMPO_ARGS: &[&str] = &["double", "halve", "150", "125", "75", "dialog"];
/// The values of `sequencer.audio_normalise_to`: peak -1 dBFS, RMS -18 dBFS, integrated loudness
/// -23 or -14 LUFS.
pub const AUDIO_NORMALISE_ARGS: &[&str] = &["peak-1", "rms-18", "lufs-23", "lufs-14"];
/// The values of `sequencer.rumble_maker`: how the tail of the rumble is made, by repeating a
/// trimmed chunk of the kick's tail or through a long reverb low-passed to the sub band.
pub const RUMBLE_MAKER_ARGS: &[&str] = &["tail", "reverb"];
/// The values of `sequencer.add_transition`: a riser or a filter down of 1, 2 or 4 bars (the
/// filter on the master, or `group` on the group bus of the selected track), an impact, a silence
/// on beat one and a fill.
pub const ADD_TRANSITION_ARGS: &[&str] = &[
    "riser-1", "riser-2", "riser-4", "impact", "filter-1", "filter-2", "filter-4", "group-1",
    "group-2", "group-4", "silence", "fill",
];
/// The values of `sequencer.reverse_reverb_print`: the length of the swell in seconds.
pub const REVERSE_REVERB_ARGS: &[&str] = &["0.5", "1", "2", "4", "8"];
/// The values of `sequencer.audio_gain`.
pub const AUDIO_GAIN_ARGS: &[&str] = &["up", "down", "reset"];
/// The values of `sequencer.audio_transpose`.
pub const AUDIO_TRANSPOSE_ARGS: &[&str] = &["up", "down", "octave_up", "octave_down", "reset"];
/// The values of `sequencer.audio_warp_mode`.
pub const AUDIO_WARP_MODE_ARGS: &[&str] = &["beats", "tonal", "repitch"];
/// The values of `sequencer.audio_warp_bars`: the bars the selected loop lasts.
pub const AUDIO_WARP_BARS_ARGS: &[&str] = &["1", "2", "4", "8", "16"];
/// The values of `sequencer.audio_fades`.
pub const AUDIO_FADES_ARGS: &[&str] = &["declick", "clear"];
/// The values of `sequencer.meter_insert` and `sequencer.meter_set`.
pub const METER_ARGS: &[&str] = &["2/4", "3/4", "4/4", "5/4", "6/8", "7/8", "12/8"];

use crate::note_tool_args::{CHOP_NOTE_ARGS, LEGATO_ARGS, NOTE_TOOL_ARGS, TRACK_TOOL_ARGS};
use Context as C;
use Group as G;

/// Every command, sorted by id.
const COMMANDS: &[CommandDef] = &[
    cmd("assist.ask", "Ask Assistant", G::Edit, C::Global).arg(ASK_ARGS),
    cmd(
        "assist.ask_selection",
        "Ask Assistant about the Selection",
        G::Edit,
        C::Global,
    )
    .menu(),
    cmd(
        "audio.input_channels",
        "Input Channels",
        G::Global,
        C::Global,
    )
    .choice_labels(&[
        ("0", "0 (off)"),
        ("1", "1"),
        ("16", "16"),
        ("2", "2"),
        ("32", "32"),
        ("4", "4"),
        ("64", "64"),
        ("8", "8"),
    ])
    .arg(INPUT_CHANNEL_ARGS)
    .menu(),
    cmd(
        "audio.output_channels",
        "Output Channels",
        G::Global,
        C::Global,
    )
    .choice_labels(&[
        ("1", "1"),
        ("16", "16"),
        ("2", "2"),
        ("32", "32"),
        ("4", "4"),
        ("64", "64"),
        ("8", "8"),
    ])
    .arg(OUTPUT_CHANNEL_ARGS)
    .menu(),
    cmd("audio.plugins", "Plugins\u{2026}", G::Global, C::Global).menu(),
    cmd(
        "audio.rescan_midi",
        "Rescan MIDI Ports",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd("audio.restart", "Restart Audio", G::Global, C::Global).menu(),
    cmd(
        "audio.separate_stems",
        "Separate Stems\u{2026}",
        G::Global,
        C::Global,
    )
    .menu()
    .decline(),
    cmd("audio.settings", "Settings\u{2026}", G::Global, C::Global).menu(),
    cmd(
        "automation.clear_control",
        "Clear Automation",
        G::Mixer,
        C::Global,
    ),
    cmd(
        "automation.edit_control",
        "Edit Automation",
        G::Mixer,
        C::Global,
    ),
    cmd(
        "automation.static_control",
        "Set Static Automation Value",
        G::Mixer,
        C::Global,
    ),
    cmd(
        "browser.cancel",
        "Cancel Browser Search",
        G::Browser,
        C::Browser,
    )
    .decline(),
    cmd(
        "browser.create",
        "Create Selected Device",
        G::Browser,
        C::Browser,
    )
    .decline(),
    cmd("browser.move_down", "Browser Down", G::Browser, C::Browser)
        .rep()
        .decline(),
    cmd("browser.move_up", "Browser Up", G::Browser, C::Browser)
        .rep()
        .decline(),
    cmd(
        "camera.calibrate",
        "Calibrate Camera Twist",
        G::View,
        C::Global,
    )
    .menu(),
    cmd("camera.preview", "Camera Preview", G::View, C::Global).menu(),
    cmd("camera.toggle", "Camera", G::View, C::Global).menu(),
    cmd(
        "controller.knob_page_next",
        "Controller Knobs: Next Page",
        G::Mixer,
        C::Global,
    ),
    cmd(
        "controller.knob_page_prev",
        "Controller Knobs: Previous Page",
        G::Mixer,
        C::Global,
    ),
    cmd(
        "create.audio_track",
        "Create Audio Track",
        G::Create,
        C::Global,
    )
    .menu(),
    cmd("create.device", "Create Device", G::Create, C::Global),
    cmd(
        "create.effect",
        "Create Effect\u{2026}",
        G::Create,
        C::Global,
    )
    .menu(),
    cmd(
        "create.instrument",
        "Create Instrument\u{2026}",
        G::Create,
        C::Global,
    )
    .menu(),
    cmd(
        "create.mixer_channel",
        "Create Mixer Channel\u{2026}",
        G::Create,
        C::Global,
    )
    .menu(),
    cmd(
        "create.player",
        "Create Player\u{2026}",
        G::Create,
        C::Global,
    )
    .menu(),
    cmd(
        "device.ab_copy",
        "Copy Device A/B Settings",
        G::Rack,
        C::Rack,
    ),
    cmd("device.ab_toggle", "Compare Device A/B", G::Rack, C::Rack),
    cmd("edit.copy", "Copy", G::Edit, C::Global)
        .decline()
        .menu(),
    cmd("edit.copy_settings", "Copy Settings", G::Edit, C::Rack),
    cmd("edit.cut", "Cut", G::Edit, C::Global).decline().menu(),
    cmd("edit.delete", "Delete", G::Edit, C::Global)
        .decline()
        .menu(),
    cmd("edit.duplicate", "Duplicate", G::Edit, C::Global)
        .decline()
        .menu(),
    cmd("edit.history", "Undo History", G::Edit, C::Global).menu(),
    cmd("edit.paste", "Paste", G::Edit, C::Global)
        .decline()
        .menu(),
    cmd("edit.paste_chord", "Paste Chord", G::Edit, C::Sequencer),
    cmd("edit.paste_settings", "Paste Settings", G::Edit, C::Rack),
    cmd(
        "edit.quantize_options",
        "Quantize Options\u{2026}",
        G::Edit,
        C::Global,
    )
    .menu(),
    cmd("edit.redo", "Redo", G::Edit, C::Global).rep().menu(),
    cmd("edit.select_all", "Select All", G::Edit, C::Global)
        .decline()
        .menu(),
    cmd(
        "edit.toggle_tab_or_piano_roll",
        "Switch Piano Roll and Tab",
        G::Edit,
        C::Global,
    )
    .menu(),
    cmd("edit.undo", "Undo", G::Edit, C::Global).rep().menu(),
    cmd(
        "editor.apply_expression_curve",
        "Apply Curve to Selected Notes",
        G::Editor,
        C::Editor,
    )
    .decline(),
    cmd(
        "editor.arpeggiate",
        "Arpeggiate Selection",
        G::Editor,
        C::Editor,
    ),
    cmd(
        "editor.audio_add_marker",
        "Add Marker at Pointer",
        G::Editor,
        C::Editor,
    )
    .decline(),
    cmd(
        "editor.audio_add_transients",
        "Add Markers at Transients",
        G::Editor,
        C::Editor,
    )
    .decline(),
    cmd(
        "editor.audio_mode_overview",
        "Audio Editor: Overview",
        G::Editor,
        C::Editor,
    )
    .decline(),
    cmd(
        "editor.audio_mode_slice",
        "Audio Editor: Slice",
        G::Editor,
        C::Editor,
    )
    .decline(),
    cmd(
        "editor.audio_mode_vocal",
        "Audio Editor: Vocal",
        G::Editor,
        C::Editor,
    )
    .decline(),
    cmd(
        "editor.audio_revert",
        "Revert Markers",
        G::Editor,
        C::Editor,
    )
    .decline(),
    cmd(
        "editor.audio_split_markers",
        "Split Clip at Markers",
        G::Editor,
        C::Editor,
    )
    .decline(),
    cmd(
        "editor.audio_to_slicer",
        "Clip to Loop Slicer",
        G::Editor,
        C::Editor,
    )
    .decline(),
    cmd(
        "editor.audition_toggle",
        "Audition Notes",
        G::Editor,
        C::Editor,
    ),
    cmd("editor.chop", "Chop Notes", G::Editor, C::Editor)
        .arg(CHOP_NOTE_ARGS)
        .decline(),
    cmd(
        "editor.chordify",
        "Chordify Selection",
        G::Editor,
        C::Editor,
    ),
    cmd(
        "editor.conform_to_scale",
        "Conform Selection to Scale",
        G::Editor,
        C::Editor,
    ),
    cmd(
        "editor.detect_scale",
        "Detect Scale from Notes",
        G::Editor,
        C::Editor,
    ),
    cmd(
        "editor.edit_expression",
        "Edit Note Expression",
        G::Editor,
        C::Editor,
    )
    .decline(),
    cmd(
        "editor.extend_next_note",
        "Extend Selection to Next Note",
        G::Editor,
        C::Editor,
    )
    .rep(),
    cmd(
        "editor.extend_prev_note",
        "Extend Selection to Previous Note",
        G::Editor,
        C::Editor,
    )
    .rep(),
    cmd(
        "editor.extract_notes",
        "Extract Notes to a New Lane",
        G::Editor,
        C::Editor,
    )
    .decline(),
    cmd(
        "editor.fit_to_chords",
        "Fit Notes to Chords",
        G::Editor,
        C::Editor,
    ),
    cmd("editor.fold_set", "Set Fold", G::Editor, C::Editor).arg(FOLD_ARGS),
    cmd("editor.fold_toggle", "Fold", G::Editor, C::Editor),
    cmd(
        "editor.follow_song_key",
        "Follow Song Key",
        G::Editor,
        C::Editor,
    ),
    cmd("editor.join_notes", "Join Notes", G::Editor, C::Editor).decline(),
    cmd("editor.legato", "Make Legato", G::Editor, C::Editor)
        .arg(LEGATO_ARGS)
        .decline(),
    cmd("editor.next_clip", "Next Clip", G::Editor, C::Editor).decline(),
    cmd("editor.note_tool", "Note Tool", G::Editor, C::Editor)
        .arg(NOTE_TOOL_ARGS)
        .decline(),
    cmd("editor.nudge_left", "Nudge Left", G::Editor, C::Editor).rep(),
    cmd(
        "editor.nudge_left_beat",
        "Nudge Left by Beat",
        G::Editor,
        C::Editor,
    )
    .rep(),
    cmd(
        "editor.nudge_left_tick",
        "Nudge Left by Tick",
        G::Editor,
        C::Editor,
    )
    .rep(),
    cmd("editor.nudge_right", "Nudge Right", G::Editor, C::Editor).rep(),
    cmd(
        "editor.nudge_right_beat",
        "Nudge Right by Beat",
        G::Editor,
        C::Editor,
    )
    .rep(),
    cmd(
        "editor.nudge_right_tick",
        "Nudge Right by Tick",
        G::Editor,
        C::Editor,
    )
    .rep(),
    cmd(
        "editor.octave_down",
        "Transpose Octave Down",
        G::Editor,
        C::Editor,
    )
    .rep(),
    cmd(
        "editor.octave_up",
        "Transpose Octave Up",
        G::Editor,
        C::Editor,
    )
    .rep(),
    cmd(
        "editor.previous_clip",
        "Previous Clip",
        G::Editor,
        C::Editor,
    )
    .decline(),
    cmd("editor.quantize", "Quantize", G::Editor, C::Editor).menu(),
    cmd(
        "editor.scale_snap_toggle",
        "Snap to Scale",
        G::Editor,
        C::Editor,
    ),
    cmd(
        "editor.select_next_note",
        "Select Next Note",
        G::Editor,
        C::Editor,
    )
    .rep(),
    cmd(
        "editor.select_prev_note",
        "Select Previous Note",
        G::Editor,
        C::Editor,
    )
    .rep(),
    cmd(
        "editor.select_same_pitch",
        "Select Notes of the Same Pitch",
        G::Editor,
        C::Editor,
    )
    .decline(),
    cmd(
        "editor.set_arp_gate",
        "Set Arpeggio Gate",
        G::Editor,
        C::Editor,
    )
    .arg(ARP_GATE_ARGS),
    cmd(
        "editor.set_arp_octaves",
        "Set Arpeggio Octaves",
        G::Editor,
        C::Editor,
    )
    .arg(ARP_OCTAVE_ARGS),
    cmd(
        "editor.set_arp_pattern",
        "Set Arpeggio Pattern",
        G::Editor,
        C::Editor,
    )
    .arg(ARP_PATTERN_ARGS),
    cmd("editor.set_chord", "Set Chord", G::Editor, C::Editor).arg(CHORD_ARGS),
    cmd(
        "editor.set_chord_inversion",
        "Set Chord Inversion",
        G::Editor,
        C::Editor,
    )
    .arg(INVERSION_ARGS),
    cmd("editor.set_scale", "Set Scale", G::Editor, C::Editor).arg(SCALE_ARGS),
    cmd(
        "editor.set_scale_root",
        "Set Scale Root",
        G::Editor,
        C::Editor,
    )
    .arg(ROOT_ARGS),
    cmd(
        "editor.set_strum_amount",
        "Set Strum Amount",
        G::Editor,
        C::Editor,
    )
    .arg(STRUM_AMOUNT_ARGS),
    cmd(
        "editor.set_strum_direction",
        "Set Strum Direction",
        G::Editor,
        C::Editor,
    )
    .arg(STRUM_DIRECTION_ARGS),
    cmd(
        "editor.sheet_apply_transpose",
        "Apply Transpose to Sheet",
        G::Editor,
        C::Global,
    ),
    cmd(
        "editor.sheet_autoscroll",
        "Sheet: Autoscroll",
        G::Editor,
        C::Global,
    )
    .arg(SHEET_AUTOSCROLL_ARGS),
    cmd("editor.sheet_capo", "Sheet: Capo", G::Editor, C::Global).arg(SHEET_CAPO_ARGS),
    cmd(
        "editor.sheet_delete",
        "Delete Chord Sheet",
        G::Editor,
        C::Global,
    ),
    cmd(
        "editor.sheet_edit_text",
        "Edit Chord Sheet as Text",
        G::Editor,
        C::Global,
    ),
    cmd(
        "editor.sheet_font",
        "Sheet: Text Size",
        G::Editor,
        C::Global,
    )
    .arg(SHEET_FONT_ARGS),
    cmd("editor.sheet_new", "New Chord Sheet", G::Editor, C::Global),
    cmd(
        "editor.sheet_rename",
        "Rename Chord Sheet",
        G::Editor,
        C::Global,
    ),
    cmd(
        "editor.sheet_select",
        "Select Chord Sheet",
        G::Editor,
        C::Global,
    )
    .arg(SHEET_SELECT_ARGS),
    cmd(
        "editor.sheet_spelling",
        "Sheet: Sharps or Flats",
        G::Editor,
        C::Global,
    )
    .arg(SHEET_SPELLING_ARGS),
    cmd(
        "editor.sheet_transpose",
        "Sheet: Transpose View",
        G::Editor,
        C::Global,
    )
    .arg(SHEET_TRANSPOSE_ARGS),
    cmd("editor.step_alter", "Alter Steps", G::Editor, C::Editor).decline(),
    cmd("editor.step_invert", "Invert Steps", G::Editor, C::Editor).decline(),
    cmd(
        "editor.step_randomise",
        "Randomise Steps",
        G::Editor,
        C::Editor,
    )
    .decline(),
    cmd("editor.step_shift", "Shift Steps", G::Editor, C::Editor)
        .arg(STEP_SHIFT_ARGS)
        .decline(),
    cmd("editor.strum", "Strum Selection", G::Editor, C::Editor),
    cmd("editor.tab_bar_next", "Tab: Next Bar", G::Editor, C::Tab).rep(),
    cmd(
        "editor.tab_bar_prev",
        "Tab: Previous Bar",
        G::Editor,
        C::Tab,
    )
    .rep(),
    cmd(
        "editor.tab_bend_amount",
        "Tab: Bend Amount",
        G::Editor,
        C::Tab,
    )
    .arg(TAB_BEND_ARGS),
    cmd(
        "editor.tab_cursor_down",
        "Tab: Cursor Down",
        G::Editor,
        C::Tab,
    )
    .rep(),
    cmd(
        "editor.tab_cursor_left",
        "Tab: Cursor Left",
        G::Editor,
        C::Tab,
    )
    .rep(),
    cmd(
        "editor.tab_cursor_right",
        "Tab: Cursor Right",
        G::Editor,
        C::Tab,
    )
    .rep(),
    cmd("editor.tab_cursor_up", "Tab: Cursor Up", G::Editor, C::Tab).rep(),
    cmd("editor.tab_dotted", "Tab: Dotted Note", G::Editor, C::Tab),
    cmd("editor.tab_duration", "Tab: Note Value", G::Editor, C::Tab).arg(TAB_DURATION_ARGS),
    cmd(
        "editor.tab_extend",
        "Tab: Extend Selection",
        G::Editor,
        C::Tab,
    )
    .arg(TAB_EXTEND_ARGS)
    .rep(),
    cmd(
        "editor.tab_refret",
        "Tab: Re-fret Selection",
        G::Editor,
        C::Tab,
    )
    .arg(TAB_REFRET_ARGS),
    cmd(
        "editor.tab_string_down",
        "Tab: Move to Lower String",
        G::Editor,
        C::Tab,
    )
    .rep(),
    cmd(
        "editor.tab_string_up",
        "Tab: Move to Higher String",
        G::Editor,
        C::Tab,
    )
    .rep(),
    cmd("editor.tab_technique", "Tab: Technique", G::Editor, C::Tab).arg(TAB_TECHNIQUE_ARGS),
    cmd("editor.tab_transpose", "Tab: Transpose", G::Editor, C::Tab)
        .arg(TAB_TRANSPOSE_ARGS)
        .rep(),
    cmd("editor.tab_triplet", "Tab: Triplet Note", G::Editor, C::Tab),
    cmd(
        "editor.tab_tuning",
        "Tab: Instrument, Tuning and Capo",
        G::Editor,
        C::Tab,
    ),
    cmd("editor.tab_zoom_in", "Tab: Zoom In", G::Editor, C::Tab).rep(),
    cmd("editor.tab_zoom_out", "Tab: Zoom Out", G::Editor, C::Tab).rep(),
    cmd(
        "editor.thin_controllers",
        "Thin Controller Points",
        G::Editor,
        C::Editor,
    )
    .arg(CLEANUP_ARGS)
    .decline(),
    cmd(
        "editor.toggle_controllers",
        "Show Controller Lanes",
        G::Editor,
        C::Editor,
    ),
    cmd(
        "editor.toggle_neighbour_clips",
        "Neighbouring Clips",
        G::Editor,
        C::Editor,
    ),
    cmd(
        "editor.toggle_note_mute",
        "Mute Notes",
        G::Editor,
        C::Editor,
    ),
    cmd(
        "editor.trainer_beats",
        "Chord Trainer: Beats per Chord",
        G::Editor,
        C::Global,
    )
    .arg(TRAINER_UP_DOWN_ARGS),
    cmd(
        "editor.trainer_bpm",
        "Chord Trainer: Tempo",
        G::Editor,
        C::Global,
    )
    .arg(TRAINER_UP_DOWN_ARGS),
    cmd(
        "editor.trainer_capo",
        "Chord Trainer: Capo",
        G::Editor,
        C::Global,
    )
    .arg(TRAINER_UP_DOWN_ARGS),
    cmd(
        "editor.trainer_edit_list",
        "Chord Trainer: Type a List of Chords",
        G::Editor,
        C::Global,
    ),
    cmd(
        "editor.trainer_instrument",
        "Chord Trainer: Instrument",
        G::Editor,
        C::Global,
    ),
    cmd(
        "editor.trainer_key",
        "Chord Trainer: Key",
        G::Editor,
        C::Global,
    )
    .arg(TRAINER_KEY_ARGS),
    cmd(
        "editor.trainer_mode",
        "Chord Trainer: Drill Mode",
        G::Editor,
        C::Global,
    )
    .arg(TRAINER_MODE_ARGS),
    cmd(
        "editor.trainer_order",
        "Chord Trainer: Chord Order",
        G::Editor,
        C::Global,
    )
    .arg(TRAINER_ORDER_ARGS),
    cmd(
        "editor.trainer_pair",
        "Chord Trainer: Pair Chord",
        G::Editor,
        C::Global,
    )
    .arg(TRAINER_PAIR_ARGS),
    cmd(
        "editor.trainer_reset_scores",
        "Chord Trainer: Reset Best Scores",
        G::Editor,
        C::Global,
    ),
    cmd(
        "editor.trainer_sevenths",
        "Chord Trainer: Sevenths",
        G::Editor,
        C::Global,
    ),
    cmd(
        "editor.trainer_skip",
        "Chord Trainer: Skip Chord",
        G::Editor,
        C::Global,
    ),
    cmd(
        "editor.trainer_source",
        "Chord Trainer: Chord Source",
        G::Editor,
        C::Global,
    )
    .arg(TRAINER_SOURCE_ARGS),
    cmd(
        "editor.trainer_start",
        "Chord Trainer: Start or Stop",
        G::Editor,
        C::Global,
    ),
    cmd(
        "editor.trainer_tuning",
        "Chord Trainer: Next Tuning",
        G::Editor,
        C::Global,
    ),
    cmd(
        "editor.trainer_voicing",
        "Chord Trainer: Fingering",
        G::Editor,
        C::Global,
    )
    .arg(TRAINER_VOICING_ARGS),
    cmd(
        "editor.transpose_down",
        "Transpose Down",
        G::Editor,
        C::Editor,
    )
    .rep(),
    cmd("editor.transpose_up", "Transpose Up", G::Editor, C::Editor).rep(),
    cmd(
        "editor.vocal_correct",
        "Correct Note Pitch",
        G::Editor,
        C::Editor,
    )
    .decline(),
    cmd(
        "editor.vocal_flatten",
        "Flatten Note Drift",
        G::Editor,
        C::Editor,
    )
    .decline(),
    cmd(
        "editor.vocal_reset",
        "Reset Pitch Edits",
        G::Editor,
        C::Editor,
    )
    .decline(),
    cmd(
        "editor.vocal_scale",
        "Correct to the Song Key",
        G::Editor,
        C::Editor,
    )
    .decline(),
    cmd("editor.zoom_keys_in", "Taller Keys", G::Editor, C::Editor).rep(),
    cmd("editor.zoom_keys_out", "Shorter Keys", G::Editor, C::Editor).rep(),
    cmd(
        "editor.zoom_keys_reset",
        "Reset Key Height",
        G::Editor,
        C::Editor,
    ),
    cmd(
        "file.cancel_archive",
        "Cancel Project Archive",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "file.cancel_collect",
        "Cancel Collect or Move",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "file.clear_recent",
        "Clear Recent Songs",
        G::Global,
        C::Global,
    )
    .menu_label("Clear Menu")
    .menu(),
    cmd("file.close", "Close", G::Global, C::Global).menu(),
    cmd(
        "file.collect_files",
        "Collect Files\u{2026}",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "file.collect_preview",
        "Preview Collect Files",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "file.convert_rate",
        "Convert Sample Rate",
        G::Global,
        C::Global,
    )
    .choice_labels(&[
        ("192000", "192 kHz"),
        ("44100", "44.1 kHz"),
        ("48000", "48 kHz"),
        ("88200", "88.2 kHz"),
        ("96000", "96 kHz"),
    ])
    .arg(RATE_ARGS)
    .menu(),
    cmd(
        "file.default_song_reset",
        "Reset Default Song",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "file.default_song_set",
        "Use Song as Default Song",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "file.delivery_targets",
        "Delivery Targets\u{2026}",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "file.export_archive",
        "Export Project Archive\u{2026}",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "file.export_device_info",
        "Export Device Parameter List\u{2026}",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "file.export_film",
        "Export Film with Mix",
        G::Global,
        C::Global,
    )
    .menu_label("Film with Mix\u{2026}")
    .menu(),
    cmd(
        "file.export_for",
        "Export for a Purpose",
        G::Global,
        C::Global,
    )
    .arg(EXPORT_FOR_ARGS)
    .menu(),
    cmd(
        "file.export_loop_audio",
        "Export Loop as Audio File\u{2026}",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "file.export_midi_clip",
        "Export MIDI Clip\u{2026}",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "file.export_midi_song",
        "Export MIDI Song\u{2026}",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "file.export_midi_track",
        "Export MIDI Track\u{2026}",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "file.export_patch",
        "Export Patch\u{2026}",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "file.export_selection_audio",
        "Export Selection as Audio File\u{2026}",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "file.export_sheet_pdf",
        "Export Chord Sheet as PDF\u{2026}",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "file.export_sheet_text",
        "Export Chord Sheet as Text\u{2026}",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "file.export_song_audio",
        "Export Song as Audio File\u{2026}",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "file.export_stems",
        "Export Stems as Audio Files\u{2026}",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "file.export_tab_musicxml",
        "Export Tab as MusicXML\u{2026}",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "file.export_tab_pdf",
        "Export Tab as PDF\u{2026}",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "file.export_tab_text",
        "Export Tab as Text\u{2026}",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "file.import_archive",
        "Import Project Archive\u{2026}",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "file.import_audio",
        "Import Audio\u{2026}",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "file.import_daw_song",
        "Import Song from Another DAW\u{2026}",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "file.import_midi",
        "Import MIDI\u{2026}",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "file.import_midi_song",
        "Import MIDI as Song\u{2026}",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "file.import_sheet",
        "Import Chord Sheet\u{2026}",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "file.import_tab",
        "Import Tab or Score File\u{2026}",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "file.import_tab_song",
        "Import Tab or Score as Song\u{2026}",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "file.midi_import_chords",
        "Detect Chords on MIDI Import",
        G::Global,
        C::Global,
    )
    .menu_label("Detect Chords from Notes")
    .menu(),
    cmd(
        "file.midi_resolution",
        "MIDI Export Resolution",
        G::Global,
        C::Global,
    )
    .choice_labels(&[
        ("480", "480 per quarter"),
        ("960", "960 per quarter"),
        ("native", "15360 per quarter (native)"),
    ])
    .arg(MIDI_RESOLUTION_ARGS)
    .menu(),
    cmd(
        "file.move_project",
        "Move Project\u{2026}",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd("file.new", "New", G::Global, C::Global).menu(),
    cmd("file.new_rate", "New at Sample Rate", G::Global, C::Global)
        .choice_labels(&[
            ("192000", "192 kHz"),
            ("44100", "44.1 kHz"),
            ("48000", "48 kHz"),
            ("88200", "88.2 kHz"),
            ("96000", "96 kHz"),
        ])
        .arg(RATE_ARGS)
        .menu(),
    cmd(
        "file.new_template",
        "New from Template",
        G::Global,
        C::Global,
    )
    .arg(TEMPLATE_ARGS)
    .menu(),
    cmd("file.open", "Open\u{2026}", G::Global, C::Global).menu(),
    cmd("file.open_recent", "Open Recent", G::Global, C::Global)
        .arg(RECENT_ARGS)
        .menu(),
    cmd("file.quit", "Quit", G::Global, C::Global).menu(),
    cmd(
        "file.relink_audio",
        "Relink Missing Audio\u{2026}",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "file.restore_backup",
        "Restore from Backup\u{2026}",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd("file.save", "Save", G::Global, C::Global).menu(),
    cmd("file.save_as", "Save As\u{2026}", G::Global, C::Global).menu(),
    cmd(
        "file.save_template",
        "Save as Template",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "file.save_version",
        "Save Version\u{2026}",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "file.share_project",
        "Share Project\u{2026}",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "file.show_templates",
        "Show Template Folder",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "file.song_info",
        "Song Information\u{2026}",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "file.sound_analyst",
        "Sound Analyst\u{2026}",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "file.start_screen",
        "Start Screen\u{2026}",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd("file.stress_rack", "Stress Rack", G::Global, C::Global).menu(),
    cmd("file.stress_song", "Stress Song", G::Global, C::Global).menu(),
    cmd("file.versions", "Versions\u{2026}", G::Global, C::Global).menu(),
    cmd("files.delete", "Delete Library Item", G::Files, C::Files),
    cmd("files.down", "Next Item", G::Files, C::Files).rep(),
    cmd("files.end", "Last Item", G::Files, C::Files),
    cmd("files.favorite", "Toggle Favourite", G::Files, C::Files),
    cmd("files.home", "First Item", G::Files, C::Files),
    cmd("files.left", "Collapse", G::Files, C::Files).rep(),
    cmd("files.open", "Open", G::Files, C::Files),
    cmd("files.page_down", "Next Page", G::Files, C::Files).rep(),
    cmd("files.page_up", "Previous Page", G::Files, C::Files).rep(),
    cmd("files.parent", "Parent Folder", G::Files, C::Files),
    cmd("files.rename", "Rename Library Item", G::Files, C::Files),
    cmd("files.right", "Expand", G::Files, C::Files).rep(),
    cmd("files.search", "Search Files", G::Files, C::Files),
    cmd("files.select_all", "Select All Files", G::Files, C::Files),
    cmd("files.stop", "Stop Preview", G::Files, C::Files),
    cmd(
        "files.toggle_preview",
        "Play / Stop Preview",
        G::Files,
        C::Files,
    ),
    cmd("files.up", "Previous Item", G::Files, C::Files).rep(),
    cmd("help.about", "About Atomik Rack", G::Global, C::Global).menu(),
    cmd(
        "help.assistant_send_log",
        "Assistant Send Log",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "help.check_for_updates",
        "Check for Updates",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd("help.documentation", "Documentation", G::Global, C::Global).menu(),
    cmd(
        "help.export_diagnostics",
        "Export Diagnostics\u{2026}",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "help.first_beat_tour",
        "First Beat Tour",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd("help.guided_tour", "First Song Tour", G::Global, C::Global).menu(),
    cmd("help.hover_help", "Help Mode", G::Global, C::Global).menu(),
    cmd(
        "help.keyboard_shortcuts",
        "Keyboard Shortcuts",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd("help.manual", "Manual", G::Global, C::Global).menu(),
    cmd(
        "help.report_problem",
        "Report a Problem\u{2026}",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "help.send_feedback",
        "Send Feedback\u{2026}",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd("keys.note", "Play Note", G::Keys, C::Keys).arg(KEYS_NOTE_ARGS),
    cmd("keys.octave_down", "Octave Down", G::Keys, C::Keys).rep(),
    cmd("keys.octave_up", "Octave Up", G::Keys, C::Keys).rep(),
    cmd("keys.velocity", "Set Velocity", G::Keys, C::Keys).arg(KEYS_VELOCITY_ARGS),
    cmd(
        "launcher.back_to_arrangement",
        "Back to Arrangement",
        G::Transport,
        C::Global,
    )
    .menu(),
    cmd(
        "launcher.from_arrangement",
        "Clip to Launcher",
        G::Transport,
        C::Global,
    )
    .menu(),
    cmd("launcher.launch", "Launch Clip", G::Transport, C::Launcher),
    cmd(
        "launcher.launch_scene",
        "Launch Scene",
        G::Transport,
        C::Launcher,
    ),
    cmd("launcher.new_scene", "New Scene", G::Transport, C::Global).menu(),
    cmd(
        "launcher.quantize",
        "Launch Quantize",
        G::Transport,
        C::Global,
    )
    .choice_labels(&[
        ("bar", "1 bar"),
        ("eighth", "1/8"),
        ("four_bars", "4 bars"),
        ("half", "1/2"),
        ("none", "None"),
        ("quarter", "1/4"),
        ("sixteenth", "1/16"),
        ("two_bars", "2 bars"),
    ])
    .arg(LAUNCH_QUANTIZE_ARGS)
    .menu(),
    cmd(
        "launcher.record",
        "Record Launches",
        G::Transport,
        C::Global,
    )
    .menu(),
    cmd(
        "launcher.stop_all",
        "Stop All Clips",
        G::Transport,
        C::Global,
    )
    .menu(),
    cmd(
        "launcher.stop_empty",
        "Scene Stops Empty Tracks",
        G::Transport,
        C::Global,
    )
    .menu(),
    cmd(
        "launcher.to_arrangement",
        "Launcher Clip to Arrangement",
        G::Transport,
        C::Global,
    )
    .menu(),
    cmd(
        "macro.assign_control",
        "Assign to Macro",
        G::Mixer,
        C::Global,
    ),
    cmd(
        "macro.assign_control_new",
        "Assign to New Macro Bank",
        G::Mixer,
        C::Global,
    ),
    cmd("macro.new_bank", "New Macro Bank", G::Mixer, C::Global).menu(),
    cmd("macro.panel", "Macros\u{2026}", G::Mixer, C::Global).menu(),
    cmd(
        "macro.remove_control",
        "Remove from Macro",
        G::Mixer,
        C::Global,
    ),
    cmd(
        "midi.clear_maps",
        "Clear MIDI Mappings",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd(
        "midi.export_preset",
        "Export MIDI Mapping Preset\u{2026}",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd("midi.forget_control", "Forget MIDI", G::Mixer, C::Global),
    cmd(
        "midi.import_preset",
        "Import MIDI Mapping Preset\u{2026}",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd("midi.learn", "MIDI Learn", G::Mixer, C::Global).menu(),
    cmd("midi.learn_control", "Learn MIDI", G::Mixer, C::Global),
    cmd(
        "midi.lock_surfaces",
        "Lock Surfaces to Selection",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd("midi.map_command", "Map Command", G::Mixer, C::Global)
        .arg(MAP_COMMAND_ARGS)
        .menu(),
    cmd(
        "midi.mappings",
        "MIDI Mappings\u{2026}",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd(
        "mixer.add_channel",
        "Add Channel\u{2026}",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd(
        "mixer.add_reference",
        "Add Reference Track\u{2026}",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd("mixer.add_to_vca", "Add to VCA", G::Mixer, C::Global).menu(),
    cmd(
        "mixer.bass_read",
        "Will the Bass Read?\u{2026}",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd(
        "mixer.bounce_channels",
        "Bounce Channels to Tracks",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd(
        "mixer.bounce_channels_dry",
        "Bounce Channels to Tracks (Dry)",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd(
        "mixer.bounce_channels_mute",
        "Mute Originals",
        G::Mixer,
        C::Global,
    )
    .menu()
    .decline(),
    cmd(
        "mixer.bounce_channels_pre_fader",
        "Bounce Channels to Tracks (Before Fader)",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd(
        "mixer.bypass_all_inserts",
        "Bypass All Inserts",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd("mixer.check_mix", "Check Mix\u{2026}", G::Mixer, C::Global).menu(),
    cmd("mixer.clear_inserts", "Clear Inserts", G::Mixer, C::Global).menu(),
    cmd("mixer.compare_snapshot", "Compare A/B", G::Mixer, C::Global).menu(),
    cmd(
        "mixer.copy_settings",
        "Copy Channel Settings",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd(
        "mixer.copy_settings_inserts",
        "Copy Channel Inserts",
        G::Mixer,
        C::Global,
    ),
    cmd(
        "mixer.copy_settings_levels",
        "Copy Channel Levels",
        G::Mixer,
        C::Global,
    ),
    cmd(
        "mixer.copy_settings_mutes",
        "Copy Channel Mute and Solo",
        G::Mixer,
        C::Global,
    ),
    cmd(
        "mixer.copy_settings_sends",
        "Copy Channel Sends",
        G::Mixer,
        C::Global,
    ),
    cmd(
        "mixer.create_parallel",
        "Create Parallel Channel",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd(
        "mixer.create_vca",
        "Create VCA from Selection",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd(
        "mixer.create_vca_for_folder",
        "Create VCA from Folder",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd(
        "mixer.delete_snapshot",
        "Delete Snapshot",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd("mixer.delete_vca", "Delete VCA", G::Mixer, C::Global).menu(),
    cmd("mixer.end_compare", "End Compare", G::Mixer, C::Global).menu(),
    cmd(
        "mixer.extend_left",
        "Extend Selection Left",
        G::Mixer,
        C::Mixer,
    ),
    cmd(
        "mixer.extend_right",
        "Extend Selection Right",
        G::Mixer,
        C::Mixer,
    ),
    cmd(
        "mixer.kick_bass_check",
        "Kick and Bass Check\u{2026}",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd("mixer.lens_club_sub", "Club Sub", G::Mixer, C::Global).menu(),
    cmd("mixer.lens_headphones", "Headphones", G::Mixer, C::Global).menu(),
    cmd("mixer.lens_mono", "Mono", G::Mixer, C::Global).menu(),
    cmd(
        "mixer.lens_small_speaker",
        "Small Speaker",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd("mixer.link_faders", "Link Faders", G::Mixer, C::Global).menu(),
    cmd(
        "mixer.lock_channel",
        "Lock / Unlock Channel",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd(
        "mixer.masking_map",
        "Masking Map\u{2026}",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd("mixer.meter_mode", "Meter Mode", G::Mixer, C::Global)
        .choice_labels(&[
            ("peak", "Peak Meters"),
            ("ppm", "PPM Meters"),
            ("vu", "VU Meters"),
        ])
        .arg(METER_MODE_ARGS)
        .menu(),
    cmd(
        "mixer.morph_previous_snapshot",
        "Morph to Previous Snapshot",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd(
        "mixer.morph_snapshot",
        "Morph to Next Snapshot",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd("mixer.morph_time", "Morph Time", G::Mixer, C::Global)
        .choice_labels(&[
            ("1", "1 Second"),
            ("2", "2 Seconds"),
            ("4", "4 Seconds"),
            ("8", "8 Seconds"),
        ])
        .arg(MORPH_TIME_ARGS)
        .menu(),
    cmd("mixer.nest_vca", "Nest Group in Group", G::Mixer, C::Global).menu(),
    cmd(
        "mixer.next_reference",
        "Next Reference Track",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd(
        "mixer.paste_settings",
        "Paste Channel Settings",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd(
        "mixer.recall_next_snapshot",
        "Recall Next Snapshot",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd(
        "mixer.recall_previous_snapshot",
        "Recall Previous Snapshot",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd(
        "mixer.recall_snapshot",
        "Recall Snapshot",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd(
        "mixer.reference_band",
        "Reference Band",
        G::Mixer,
        C::Global,
    )
    .choice_labels(&[
        ("full", "Full Range"),
        ("high", "High"),
        ("low", "Low"),
        ("mid", "Mid"),
        ("sub", "Sub"),
    ])
    .arg(REFERENCE_BAND_ARGS)
    .menu(),
    cmd(
        "mixer.reference_cue",
        "Reference Start",
        G::Mixer,
        C::Global,
    )
    .choice_labels(&[
        ("follow", "Follow Playhead"),
        ("playhead", "Start at Playhead Position"),
    ])
    .arg(REFERENCE_CUE_ARGS)
    .menu(),
    cmd(
        "mixer.reference_match",
        "Match Reference Level",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd(
        "mixer.reference_panel",
        "Reference Panel\u{2026}",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd(
        "mixer.reference_solo",
        "Reference Stereo Solo",
        G::Mixer,
        C::Global,
    )
    .choice_labels(&[("mid", "Mid"), ("off", "Left and Right"), ("side", "Side")])
    .arg(REFERENCE_SOLO_ARGS)
    .menu(),
    cmd(
        "mixer.remove_channel",
        "Delete Channel",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd(
        "mixer.remove_from_vca",
        "Remove from VCA",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd(
        "mixer.remove_reference",
        "Remove Reference Track",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd("mixer.reset_strip", "Reset Channel", G::Mixer, C::Global).menu(),
    cmd(
        "mixer.route_folder",
        "Route Folder to New Bus",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd(
        "mixer.route_to_new_bus",
        "Route to New Output Bus",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd(
        "mixer.route_vca",
        "Route Group to New Bus",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd(
        "mixer.scroll_end",
        "Scroll to Last Channel",
        G::Mixer,
        C::Mixer,
    ),
    cmd(
        "mixer.scroll_home",
        "Scroll to First Channel",
        G::Mixer,
        C::Mixer,
    ),
    cmd(
        "mixer.scroll_left",
        "Scroll Channels Left",
        G::Mixer,
        C::Mixer,
    )
    .rep(),
    cmd(
        "mixer.scroll_right",
        "Scroll Channels Right",
        G::Mixer,
        C::Mixer,
    )
    .rep(),
    cmd(
        "mixer.select_left",
        "Select Previous Channel",
        G::Mixer,
        C::Mixer,
    )
    .rep(),
    cmd(
        "mixer.select_reference",
        "Select Reference Track",
        G::Mixer,
        C::Global,
    )
    .choice_labels(&[
        ("1", "Reference 1"),
        ("2", "Reference 2"),
        ("3", "Reference 3"),
        ("4", "Reference 4"),
        ("5", "Reference 5"),
        ("6", "Reference 6"),
        ("7", "Reference 7"),
        ("8", "Reference 8"),
        ("9", "Reference 9"),
        ("10", "Reference 10"),
        ("11", "Reference 11"),
        ("12", "Reference 12"),
        ("13", "Reference 13"),
        ("14", "Reference 14"),
        ("15", "Reference 15"),
        ("16", "Reference 16"),
    ])
    .arg(REFERENCE_SELECT_ARGS)
    .menu(),
    cmd(
        "mixer.select_right",
        "Select Next Channel",
        G::Mixer,
        C::Mixer,
    )
    .rep(),
    cmd(
        "mixer.show_phase_meter",
        "Show Phase Meter",
        G::Mixer,
        C::Global,
    ),
    cmd("mixer.show_spectrum", "Show Spectrum", G::Mixer, C::Global),
    cmd(
        "mixer.snapshot_effects",
        "Snapshot Includes Effects",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd(
        "mixer.sort_by_name",
        "Sort Selected Channels by Name",
        G::Mixer,
        C::Global,
    )
    .menu_label("By Name")
    .menu(),
    cmd(
        "mixer.sort_by_track_order",
        "Sort Selected Channels by Track Order",
        G::Mixer,
        C::Global,
    )
    .menu_label("By Track Order")
    .menu(),
    cmd(
        "mixer.sort_by_type",
        "Sort Selected Channels by Type",
        G::Mixer,
        C::Global,
    )
    .menu_label("By Type")
    .menu(),
    cmd(
        "mixer.store_snapshot",
        "Store Snapshot",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd(
        "mixer.toggle_compensation",
        "Delay Compensation",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd(
        "mixer.toggle_polarity",
        "Toggle Polarity",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd(
        "mixer.toggle_reference",
        "Listen to Reference",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd(
        "mixer.toggle_return_alignment",
        "Align Returns",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd(
        "mixer.toggle_send_follow",
        "Sends Follow Bus",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd(
        "mixer.unnest_vca",
        "Take Group Out of Group",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd(
        "mixer.unroute_folder",
        "Stop Routing Folder",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd(
        "mixer.unroute_vca",
        "Stop Routing Group",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd(
        "mixer.update_snapshot",
        "Update Snapshot",
        G::Mixer,
        C::Global,
    )
    .menu(),
    cmd(
        "mixer.value_down",
        "Lower Focused Control",
        G::Mixer,
        C::Mixer,
    )
    .rep(),
    cmd(
        "mixer.value_down_fine",
        "Lower Focused Control (Fine)",
        G::Mixer,
        C::Mixer,
    )
    .rep(),
    cmd(
        "mixer.value_page_down",
        "Lower Focused Control by Ten",
        G::Mixer,
        C::Mixer,
    )
    .rep(),
    cmd(
        "mixer.value_page_down_fine",
        "Lower Focused Control by Ten (Fine)",
        G::Mixer,
        C::Mixer,
    )
    .rep(),
    cmd(
        "mixer.value_page_up",
        "Raise Focused Control by Ten",
        G::Mixer,
        C::Mixer,
    )
    .rep(),
    cmd(
        "mixer.value_page_up_fine",
        "Raise Focused Control by Ten (Fine)",
        G::Mixer,
        C::Mixer,
    )
    .rep(),
    cmd(
        "mixer.value_up",
        "Raise Focused Control",
        G::Mixer,
        C::Mixer,
    )
    .rep(),
    cmd(
        "mixer.value_up_fine",
        "Raise Focused Control (Fine)",
        G::Mixer,
        C::Mixer,
    )
    .rep(),
    cmd(
        "options.audio_setup",
        "Audio and MIDI Setup\u{2026}",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "options.plugin_manager",
        "Plugin Manager\u{2026}",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "plugin.learn_automation",
        "Learn Automation from Plugin Window",
        G::Rack,
        C::Global,
    ),
    cmd(
        "plugin.learn_midi",
        "Learn MIDI from Plugin Window",
        G::Rack,
        C::Global,
    ),
    cmd(
        "plugin.skip_loading",
        "Skip Loading Plugin",
        G::Rack,
        C::Global,
    ),
    cmd(
        "practice.count_in",
        "Practice: Count-in",
        G::Transport,
        C::Global,
    )
    .choice_labels(&[
        ("1", "Count-in: 1 Bar"),
        ("2", "Count-in: 2 Bars"),
        ("off", "Count-in: Off"),
    ])
    .arg(PRACTICE_COUNT_IN_ARGS)
    .menu(),
    cmd(
        "practice.listen",
        "Practice: Listen and Grade",
        G::Transport,
        C::Global,
    )
    .menu_label("Listen and Grade")
    .menu(),
    cmd(
        "practice.listen_calibrate",
        "Practice: Calibrate Listening Latency",
        G::Transport,
        C::Global,
    )
    .menu_label("Calibrate Listening Latency")
    .menu(),
    cmd(
        "practice.listen_clear",
        "Practice: Clear Results",
        G::Transport,
        C::Global,
    )
    .menu_label("Clear Results")
    .menu(),
    cmd(
        "practice.listen_input",
        "Practice: Next Listening Input",
        G::Transport,
        C::Global,
    )
    .menu_label("Next Listening Input")
    .menu(),
    cmd(
        "practice.listen_offset",
        "Practice: Listening Offset",
        G::Transport,
        C::Global,
    )
    .arg(PRACTICE_TRAINER_ARGS),
    cmd(
        "practice.listen_threshold",
        "Practice: Clean Pass Accuracy",
        G::Transport,
        C::Global,
    )
    .arg(PRACTICE_TRAINER_ARGS),
    cmd(
        "practice.loop_selection",
        "Practice: Loop Selection",
        G::Transport,
        C::Global,
    )
    .menu_label("Loop Selection")
    .menu(),
    cmd("practice.speed", "Practice: Speed", G::Transport, C::Global)
        .choice_labels(&[
            ("100", "Full Speed (100%)"),
            ("50", "Speed 50%"),
            ("75", "Speed 75%"),
        ])
        .arg(PRACTICE_SPEED_ARGS)
        .menu(),
    cmd(
        "practice.speed_down",
        "Practice: Slower",
        G::Transport,
        C::Global,
    )
    .menu_label("Slower")
    .rep()
    .menu(),
    cmd(
        "practice.speed_up",
        "Practice: Faster",
        G::Transport,
        C::Global,
    )
    .menu_label("Faster")
    .rep()
    .menu(),
    cmd(
        "practice.trainer",
        "Practice: Speed Trainer",
        G::Transport,
        C::Global,
    )
    .menu_label("Speed Trainer")
    .menu(),
    cmd(
        "practice.trainer_after",
        "Practice: Trainer Passes per Step",
        G::Transport,
        C::Global,
    )
    .arg(PRACTICE_TRAINER_ARGS),
    cmd(
        "practice.trainer_start",
        "Practice: Trainer Start Speed",
        G::Transport,
        C::Global,
    )
    .arg(PRACTICE_TRAINER_ARGS),
    cmd(
        "practice.trainer_step",
        "Practice: Trainer Step",
        G::Transport,
        C::Global,
    )
    .arg(PRACTICE_TRAINER_ARGS),
    cmd(
        "practice.trainer_target",
        "Practice: Trainer Target Speed",
        G::Transport,
        C::Global,
    )
    .arg(PRACTICE_TRAINER_ARGS),
    cmd("rack.add_column", "Add Column", G::Rack, C::Rack),
    cmd(
        "rack.add_insert_effect",
        "Add Insert Effect...",
        G::Rack,
        C::Rack,
    ),
    cmd(
        "rack.add_send_effect",
        "Add Send Effect...",
        G::Rack,
        C::Rack,
    ),
    cmd("rack.assign_send", "Use as Send Effect", G::Rack, C::Rack),
    cmd("rack.auto_route", "Auto-route", G::Rack, C::Rack),
    cmd("rack.blind_ab", "Blind A/B Test...", G::Rack, C::Rack),
    cmd("rack.browse_patch", "Browse Patches", G::Rack, C::Rack),
    cmd("rack.clean_up_bass", "Clean Up Bass", G::Rack, C::Rack),
    cmd("rack.combine", "Combine", G::Rack, C::Rack).menu(),
    cmd("rack.disconnect", "Disconnect", G::Rack, C::Rack),
    cmd(
        "rack.extend_next",
        "Extend Selection Down",
        G::Rack,
        C::Rack,
    )
    .rep(),
    cmd("rack.extend_prev", "Extend Selection Up", G::Rack, C::Rack).rep(),
    cmd("rack.go_to_track", "Go to Track", G::Rack, C::Rack),
    cmd(
        "rack.headphone_import",
        "Import Headphone Data",
        G::Rack,
        C::Rack,
    ),
    cmd(
        "rack.headphone_import_pick",
        "Pick Headphone Data File",
        G::Rack,
        C::Rack,
    ),
    cmd(
        "rack.headphone_remove",
        "Remove Headphone Data",
        G::Rack,
        C::Rack,
    ),
    cmd("rack.jack", "Patch Jack", G::Rack, C::Rack),
    cmd(
        "rack.load_master_chain",
        "Load Master Chain Patch...",
        G::Rack,
        C::Rack,
    ),
    cmd("rack.midi_out_pick", "Pick MIDI Out Port", G::Rack, C::Rack),
    cmd(
        "rack.midi_out_port",
        "Choose MIDI Out Port",
        G::Rack,
        C::Rack,
    ),
    cmd("rack.mod_matrix", "Modulation Matrix", G::Rack, C::Rack),
    cmd("rack.move_out", "Move Out of Container", G::Rack, C::Rack),
    cmd("rack.patch_next", "Next Patch", G::Rack, C::Rack).rep(),
    cmd("rack.patch_pick", "Pick Patch", G::Rack, C::Rack),
    cmd("rack.patch_prev", "Previous Patch", G::Rack, C::Rack).rep(),
    cmd("rack.preview_player", "Preview Player", G::Rack, C::Rack),
    cmd("rack.remove_column", "Remove Column", G::Rack, C::Rack),
    cmd("rack.replace_device", "Replace Device", G::Rack, C::Rack),
    cmd("rack.reset_device", "Reset Device", G::Rack, C::Rack),
    cmd(
        "rack.save_master_chain",
        "Save Master Chain as Patch...",
        G::Rack,
        C::Rack,
    ),
    cmd("rack.save_patch", "Save Patch", G::Rack, C::Rack),
    cmd("rack.save_to_library", "Save to Library", G::Rack, C::Rack),
    cmd(
        "rack.select_group",
        "Select All in Device Group",
        G::Rack,
        C::Rack,
    ),
    cmd("rack.select_next", "Select Next Device", G::Rack, C::Rack).rep(),
    cmd(
        "rack.select_prev",
        "Select Previous Device",
        G::Rack,
        C::Rack,
    )
    .rep(),
    cmd("rack.set_skin", "Set Skin", G::Rack, C::Rack)
        .choice_labels(&[
            ("standard", "Skin: Standard"),
            ("hardware", "Skin: Hardware"),
            ("synthwave", "Skin: Synthwave"),
        ])
        .arg(SKIN_ARGS),
    cmd("rack.split_sub", "Split Sub", G::Rack, C::Rack).menu(),
    cmd("rack.toggle_match", "Match Loudness", G::Rack, C::Rack),
    cmd("rack.uncombine", "Uncombine", G::Rack, C::Rack).menu(),
    cmd(
        "rack.wheel_generate",
        "Generate Progression",
        G::Rack,
        C::Rack,
    )
    .menu()
    .decline(),
    cmd("rack.wheel_pick", "Pick Wheel Chord", G::Rack, C::Rack),
    cmd(
        "rack.wheel_to_chord_lane",
        "Send Progression to Chord Lane",
        G::Rack,
        C::Rack,
    )
    .menu()
    .decline(),
    cmd(
        "rack.wheel_to_clip",
        "Send Progression to Clip",
        G::Rack,
        C::Rack,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.add_note_lane",
        "Add Note Lane",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.add_pattern_lane",
        "Add Pattern Lane",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.add_reverb_send",
        "Add Reverb Send\u{2026}",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.add_transition",
        "Add Transition",
        G::Sequencer,
        C::Sequencer,
    )
    .choice_labels(&[
        ("fill", "Fill"),
        ("filter-1", "Filter Down, 1 Bar"),
        ("filter-2", "Filter Down, 2 Bars"),
        ("filter-4", "Filter Down, 4 Bars"),
        ("group-1", "Group Filter Down, 1 Bar"),
        ("group-2", "Group Filter Down, 2 Bars"),
        ("group-4", "Group Filter Down, 4 Bars"),
        ("impact", "Impact"),
        ("riser-1", "Riser, 1 Bar"),
        ("riser-2", "Riser, 2 Bars"),
        ("riser-4", "Riser, 4 Bars"),
        ("silence", "Silence on Beat One"),
    ])
    .arg(ADD_TRANSITION_ARGS)
    .menu()
    .decline(),
    cmd(
        "sequencer.ara_edit",
        "Edit with ARA Plugin",
        G::Sequencer,
        C::Sequencer,
    )
    .arg(ARA_EDIT_ARGS)
    .menu()
    .decline(),
    cmd(
        "sequencer.ara_make_unique",
        "Make ARA Edit Unique",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.ara_open",
        "Open ARA Editor",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.ara_reload",
        "Reload ARA Plugin",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.ara_remove",
        "Detach ARA Edit (Restore the Original)",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.ara_remove_keep",
        "Detach ARA Edit (Keep the Sound)",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.audio_crossfade",
        "Audio Crossfade",
        G::Sequencer,
        C::Sequencer,
    )
    .choice_labels(&[
        ("equal_power", "Crossfade: Equal Power"),
        ("exponential", "Crossfade: Exponential"),
        ("linear", "Crossfade: Linear"),
        ("off", "Crossfade: Off"),
        ("s_curve", "Crossfade: S-curve"),
    ])
    .arg(CROSSFADE_ARGS)
    .menu()
    .decline(),
    cmd(
        "sequencer.audio_envelope_clear",
        "Clear Gain Envelope",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.audio_fade_shape",
        "Audio Fade Shape",
        G::Sequencer,
        C::Sequencer,
    )
    .choice_labels(&[
        ("equal_power", "Fade Shape: Equal Power"),
        ("exponential", "Fade Shape: Exponential"),
        ("linear", "Fade Shape: Linear"),
        ("s_curve", "Fade Shape: S-curve"),
    ])
    .arg(FADE_SHAPE_ARGS)
    .menu()
    .decline(),
    cmd(
        "sequencer.audio_fades",
        "Audio Fades",
        G::Sequencer,
        C::Sequencer,
    )
    .choice_labels(&[("clear", "Fades: None"), ("declick", "Fades: 5 ms Declick")])
    .arg(AUDIO_FADES_ARGS)
    .menu()
    .decline(),
    cmd(
        "sequencer.audio_gain",
        "Audio Clip Gain",
        G::Sequencer,
        C::Sequencer,
    )
    .choice_labels(&[
        ("down", "Clip Gain: Down 1 dB"),
        ("reset", "Clip Gain: Reset"),
        ("up", "Clip Gain: Up 1 dB"),
    ])
    .arg(AUDIO_GAIN_ARGS)
    .menu()
    .decline(),
    cmd(
        "sequencer.audio_normalise",
        "Normalise Audio",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.audio_normalise_to",
        "Normalise Audio To",
        G::Sequencer,
        C::Sequencer,
    )
    .choice_labels(&[
        ("lufs-14", "Loudness -14 LUFS"),
        ("lufs-23", "Loudness -23 LUFS"),
        ("peak-1", "Peak -1 dBFS"),
        ("rms-18", "RMS -18 dBFS"),
    ])
    .arg(AUDIO_NORMALISE_ARGS)
    .menu()
    .decline(),
    cmd(
        "sequencer.audio_quantize",
        "Quantize Audio",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.audio_reverse",
        "Reverse Audio",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.audio_strip_silence",
        "Strip Silence\u{2026}",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.audio_to_notes",
        "Audio to Notes\u{2026}",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.audio_transpose",
        "Transpose Audio",
        G::Sequencer,
        C::Sequencer,
    )
    .choice_labels(&[
        ("down", "Transpose: Down a Semitone"),
        ("octave_down", "Transpose: Down an Octave"),
        ("octave_up", "Transpose: Up an Octave"),
        ("reset", "Transpose: Reset"),
        ("up", "Transpose: Up a Semitone"),
    ])
    .arg(AUDIO_TRANSPOSE_ARGS)
    .menu()
    .decline()
    .rep(),
    cmd(
        "sequencer.audio_warp",
        "Warp Audio",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.audio_warp_bars",
        "Warp Loop as Bars",
        G::Sequencer,
        C::Sequencer,
    )
    .choice_labels(&[
        ("1", "Warp Loop as 1 Bar"),
        ("2", "Warp Loop as 2 Bars"),
        ("4", "Warp Loop as 4 Bars"),
        ("8", "Warp Loop as 8 Bars"),
    ])
    .arg(AUDIO_WARP_BARS_ARGS)
    .menu()
    .decline(),
    cmd(
        "sequencer.audio_warp_mode",
        "Warp Mode",
        G::Sequencer,
        C::Sequencer,
    )
    .choice_labels(&[
        ("beats", "Warp Mode: Beats"),
        ("repitch", "Warp Mode: Repitch"),
        ("tonal", "Warp Mode: Tonal"),
    ])
    .arg(AUDIO_WARP_MODE_ARGS)
    .menu()
    .decline(),
    cmd(
        "sequencer.audio_warp_panel",
        "Warp Settings\u{2026}",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.audio_warp_tempo",
        "Warp to Song Tempo",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.automation_into_clip",
        "Move Automation into Note Clip",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.bounce_clip_dry",
        "Bounce Clips to New Track (Dry)",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.bounce_clip_to_file",
        "Bounce Clip to WAV File\u{2026}",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.bounce_clip_to_sampler",
        "Bounce Clip to Sampler",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.bounce_in_place",
        "Bounce in Place",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.bounce_in_place_mute",
        "Bounce in Place and Mute Originals",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.bounce_range",
        "Bounce Range in Place",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.bypass_players",
        "Bypass All Players",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.chop_clips",
        "Chop Clips To",
        G::Sequencer,
        C::Sequencer,
    )
    .choice_labels(&[
        ("bar", "Bar"),
        ("beat", "Beat"),
        ("eighth", "1/8 Note"),
        ("half_bar", "Half Bar"),
        ("sixteenth", "1/16 Note"),
    ])
    .arg(CHOP_ARGS)
    .menu()
    .decline(),
    cmd(
        "sequencer.cleanup_automation",
        "Cleanup Automation",
        G::Sequencer,
        C::Sequencer,
    )
    .choice_labels(&[
        ("heavy", "Heavy"),
        ("maximum", "Maximum"),
        ("normal", "Normal"),
    ])
    .arg(CLEANUP_ARGS)
    .menu()
    .decline(),
    cmd(
        "sequencer.clear_lane_groove",
        "Clear Lane Groove",
        G::Sequencer,
        C::Sequencer,
    )
    .decline(),
    cmd(
        "sequencer.clear_lane_static",
        "Clear Static Value",
        G::Sequencer,
        C::Sequencer,
    ),
    cmd(
        "sequencer.clear_mutes",
        "Clear All Mutes",
        G::Sequencer,
        C::Sequencer,
    )
    .decline(),
    cmd(
        "sequencer.clear_param_lanes",
        "Clear Clip Parameter Lanes",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.clear_solos",
        "Clear All Solos",
        G::Sequencer,
        C::Sequencer,
    )
    .decline(),
    cmd(
        "sequencer.clip_color",
        "Clip Colour",
        G::Sequencer,
        C::Sequencer,
    )
    .arg(CLIP_COLOR_ARGS)
    .decline(),
    cmd(
        "sequencer.close_clip",
        "Close Clip",
        G::Sequencer,
        C::Sequencer,
    )
    .decline(),
    cmd(
        "sequencer.convert_loop",
        "Convert Loop",
        G::Sequencer,
        C::Sequencer,
    )
    .arg(CONVERT_LOOP_ARGS)
    .decline(),
    cmd(
        "sequencer.delete_automation_lane",
        "Delete Automation Lane",
        G::Sequencer,
        C::Sequencer,
    ),
    cmd(
        "sequencer.delete_note_lane",
        "Delete Note Lane",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.delete_outside_events",
        "Delete Events Outside Clips",
        G::Sequencer,
        C::Sequencer,
    )
    .decline(),
    cmd(
        "sequencer.delete_track_and_device",
        "Delete Track and Device",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.detect_chords_from_audio",
        "Detect Chords from Audio\u{2026}",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.detect_key_from_audio",
        "Detect Key from Audio",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.direct_record",
        "Direct Record",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.duck_from",
        "Duck from\u{2026}",
        G::Sequencer,
        C::Sequencer,
    )
    .menu(),
    cmd(
        "sequencer.duck_from_pick",
        "Pick Duck Source",
        G::Sequencer,
        C::Sequencer,
    ),
    cmd(
        "sequencer.duck_from_pre",
        "Duck from (Pre-Fader)\u{2026}",
        G::Sequencer,
        C::Sequencer,
    )
    .menu(),
    cmd(
        "sequencer.explode_notes",
        "Explode Notes to Lanes",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.extend_to_next_clip",
        "Extend to Next Clip",
        G::Sequencer,
        C::Sequencer,
    )
    .decline(),
    cmd(
        "sequencer.extend_to_previous_clip",
        "Extend to Previous Clip",
        G::Sequencer,
        C::Sequencer,
    )
    .decline(),
    cmd(
        "sequencer.extend_track_selection_down",
        "Extend Track Selection Down",
        G::Sequencer,
        C::Sequencer,
    )
    .rep(),
    cmd(
        "sequencer.extend_track_selection_up",
        "Extend Track Selection Up",
        G::Sequencer,
        C::Sequencer,
    )
    .rep(),
    cmd(
        "sequencer.find_repetition",
        "Find Repetition\u{2026}",
        G::Sequencer,
        C::Global,
    )
    .menu(),
    cmd(
        "sequencer.fold_lanes",
        "Fold Automation Lanes",
        G::Sequencer,
        C::Sequencer,
    )
    .choice_labels(&[
        ("fold", "Fold Automation Lanes"),
        ("unfold", "Unfold Automation Lanes"),
    ])
    .arg(LANE_FOLD_ARGS)
    .menu()
    .decline(),
    cmd(
        "sequencer.fold_players",
        "Fold All Players",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.follow",
        "Follow Playhead",
        G::Sequencer,
        C::Sequencer,
    ),
    cmd(
        "sequencer.freeze_cancel",
        "Cancel Freeze",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.freeze_strip",
        "Freeze with Strip",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.freeze_tail",
        "Freeze with Tail",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.freeze_track",
        "Freeze Track",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.freeze_track_to_device",
        "Freeze Track up to Selected Device",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.gentle_pump",
        "Gentle Pump",
        G::Sequencer,
        C::Sequencer,
    )
    .menu(),
    cmd(
        "sequencer.group_tracks",
        "Group Tracks",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.insert_bars",
        "Insert Bars at Locators",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd("sequencer.join", "Join", G::Sequencer, C::Sequencer),
    cmd(
        "sequencer.lane_color",
        "Lane Colour",
        G::Sequencer,
        C::Sequencer,
    )
    .arg(CLIP_COLOR_ARGS)
    .decline(),
    cmd(
        "sequencer.lane_groove",
        "Groove Lane",
        G::Sequencer,
        C::Sequencer,
    )
    .decline(),
    cmd(
        "sequencer.lane_split",
        "Split Armed Lanes",
        G::Sequencer,
        C::Sequencer,
    )
    .arg(LANE_SPLIT_ARGS)
    .decline(),
    cmd(
        "sequencer.locator_left_here",
        "Set Left Locator Here",
        G::Sequencer,
        C::Sequencer,
    )
    .decline(),
    cmd(
        "sequencer.locator_right_here",
        "Set Right Locator Here",
        G::Sequencer,
        C::Sequencer,
    )
    .decline(),
    cmd(
        "sequencer.loop_instance",
        "Make Loop Instance Independent",
        G::Sequencer,
        C::Sequencer,
    )
    .decline(),
    cmd(
        "sequencer.manual_rec",
        "Manual Record Arming",
        G::Sequencer,
        C::Sequencer,
    ),
    cmd(
        "sequencer.marker_add_here",
        "Add Marker Here",
        G::Sequencer,
        C::Sequencer,
    )
    .decline(),
    cmd(
        "sequencer.marker_color",
        "Marker Colour",
        G::Sequencer,
        C::Sequencer,
    )
    .arg(MARKER_COLOR_ARGS)
    .decline(),
    cmd(
        "sequencer.marker_delete",
        "Delete Marker",
        G::Sequencer,
        C::Sequencer,
    )
    .decline(),
    cmd(
        "sequencer.marker_end_here",
        "Set End Marker Here",
        G::Sequencer,
        C::Sequencer,
    )
    .decline(),
    cmd(
        "sequencer.marker_loop_range",
        "Loop This Range",
        G::Sequencer,
        C::Sequencer,
    )
    .decline(),
    cmd(
        "sequencer.marker_range_from_selection",
        "Add Range Marker from Selection",
        G::Sequencer,
        C::Sequencer,
    )
    .decline(),
    cmd(
        "sequencer.marker_rename",
        "Rename Marker...",
        G::Sequencer,
        C::Sequencer,
    )
    .decline(),
    cmd(
        "sequencer.marker_select_clips",
        "Select Clips in Range",
        G::Sequencer,
        C::Sequencer,
    )
    .decline(),
    cmd(
        "sequencer.merge_note_lanes",
        "Merge Note Lanes",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.meter_delete",
        "Delete Meter Change",
        G::Sequencer,
        C::Sequencer,
    )
    .decline(),
    cmd(
        "sequencer.meter_insert",
        "Insert Meter Change",
        G::Sequencer,
        C::Sequencer,
    )
    .arg(METER_ARGS)
    .decline(),
    cmd(
        "sequencer.meter_set",
        "Set Meter",
        G::Sequencer,
        C::Sequencer,
    )
    .arg(METER_ARGS)
    .decline(),
    cmd(
        "sequencer.move_track_down",
        "Move Track Down",
        G::Sequencer,
        C::Sequencer,
    )
    .rep()
    .menu()
    .decline(),
    cmd(
        "sequencer.move_track_up",
        "Move Track Up",
        G::Sequencer,
        C::Sequencer,
    )
    .rep()
    .menu()
    .decline(),
    cmd(
        "sequencer.mute_automation_lane",
        "Mute Automation Lane",
        G::Sequencer,
        C::Sequencer,
    ),
    cmd(
        "sequencer.note_tool",
        "Note Tool on Clips",
        G::Sequencer,
        C::Sequencer,
    )
    .arg(NOTE_TOOL_ARGS)
    .decline(),
    cmd(
        "sequencer.nudge_left",
        "Nudge Clips Left",
        G::Sequencer,
        C::Sequencer,
    )
    .rep()
    .decline(),
    cmd(
        "sequencer.nudge_left_beat",
        "Nudge Clips Left by Beat",
        G::Sequencer,
        C::Sequencer,
    )
    .rep()
    .decline(),
    cmd(
        "sequencer.nudge_left_tick",
        "Nudge Clips Left by Tick",
        G::Sequencer,
        C::Sequencer,
    )
    .rep()
    .decline(),
    cmd(
        "sequencer.nudge_right",
        "Nudge Clips Right",
        G::Sequencer,
        C::Sequencer,
    )
    .rep()
    .decline(),
    cmd(
        "sequencer.nudge_right_beat",
        "Nudge Clips Right by Beat",
        G::Sequencer,
        C::Sequencer,
    )
    .rep()
    .decline(),
    cmd(
        "sequencer.nudge_right_tick",
        "Nudge Clips Right by Tick",
        G::Sequencer,
        C::Sequencer,
    )
    .rep()
    .decline(),
    cmd(
        "sequencer.open_clip",
        "Open Clip",
        G::Sequencer,
        C::Sequencer,
    )
    .decline(),
    cmd(
        "sequencer.pattern_lane_to_notes",
        "Pattern Lane to Notes",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.peak_surgeon",
        "Peak Surgeon\u{2026}",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.record_stretch",
        "Record Stretch",
        G::Sequencer,
        C::Sequencer,
    )
    .arg(REC_STRETCH_ARGS)
    .decline(),
    cmd(
        "sequencer.refreeze_track",
        "Re-render Frozen Track",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.remove_bars",
        "Remove Bars at Locators",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.remove_ducking",
        "Remove Ducking",
        G::Sequencer,
        C::Sequencer,
    )
    .menu(),
    cmd(
        "sequencer.rename_clip",
        "Rename Clip...",
        G::Sequencer,
        C::Sequencer,
    )
    .decline(),
    cmd(
        "sequencer.rename_folder",
        "Rename Folder\u{2026}",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.rename_note_lane",
        "Rename Note Lane\u{2026}",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.rename_track",
        "Rename Track\u{2026}",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.reverse_clips",
        "Reverse Clips",
        G::Sequencer,
        C::Sequencer,
    )
    .choice_labels(&[
        ("default", "Reverse Clips"),
        ("starts", "Reverse Note Starts"),
    ])
    .arg(REVERSE_ARGS)
    .menu()
    .decline(),
    cmd(
        "sequencer.reverse_reverb_print",
        "Reverse Reverb Print",
        G::Sequencer,
        C::Sequencer,
    )
    .choice_labels(&[
        ("0.5", "0.5 s"),
        ("1", "1 s"),
        ("2", "2 s"),
        ("4", "4 s"),
        ("8", "8 s"),
    ])
    .arg(REVERSE_REVERB_ARGS)
    .menu()
    .decline(),
    cmd(
        "sequencer.rumble_maker",
        "Rumble Maker",
        G::Sequencer,
        C::Sequencer,
    )
    .choice_labels(&[("reverb", "Reverb Tail"), ("tail", "Tail Repeat")])
    .arg(RUMBLE_MAKER_ARGS)
    .menu()
    .decline(),
    cmd(
        "sequencer.save_clip_to_library",
        "Save Clip to Library",
        G::Sequencer,
        C::Sequencer,
    ),
    cmd(
        "sequencer.scale_tempo",
        "Scale Tempo",
        G::Sequencer,
        C::Sequencer,
    )
    .choice_labels(&[
        ("125", "125 %"),
        ("150", "150 %"),
        ("75", "75 %"),
        ("dialog", "Other\u{2026}"),
        ("double", "Double (200 %)"),
        ("halve", "Halve (50 %)"),
    ])
    .arg(SCALE_TEMPO_ARGS)
    .menu()
    .decline(),
    cmd(
        "sequencer.select_next_clip",
        "Select Next Clip",
        G::Sequencer,
        C::Sequencer,
    )
    .rep(),
    cmd(
        "sequencer.select_next_track",
        "Select Next Track",
        G::Sequencer,
        C::Sequencer,
    )
    .rep(),
    cmd(
        "sequencer.select_prev_clip",
        "Select Previous Clip",
        G::Sequencer,
        C::Sequencer,
    )
    .rep(),
    cmd(
        "sequencer.select_prev_track",
        "Select Previous Track",
        G::Sequencer,
        C::Sequencer,
    )
    .rep(),
    cmd(
        "sequencer.send_players_to_track",
        "Send Players to Track",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.set_lane_static",
        "Set Static Value",
        G::Sequencer,
        C::Sequencer,
    ),
    cmd("sequencer.set_snap", "Set Snap", G::Sequencer, C::Sequencer).arg(SNAP_ARGS),
    cmd(
        "sequencer.set_snap_mode",
        "Set Snap Mode",
        G::Sequencer,
        C::Sequencer,
    )
    .arg(SNAP_MODE_ARGS),
    cmd(
        "sequencer.snap_toggle",
        "Snap On/Off",
        G::Sequencer,
        C::Sequencer,
    ),
    cmd(
        "sequencer.split_at_playhead",
        "Split at Playhead",
        G::Sequencer,
        C::Sequencer,
    ),
    cmd(
        "sequencer.take_next",
        "Next Take Row",
        G::Sequencer,
        C::Sequencer,
    )
    .rep(),
    cmd(
        "sequencer.take_pick",
        "Play Take Row Alone",
        G::Sequencer,
        C::Sequencer,
    )
    .decline(),
    cmd(
        "sequencer.take_prev",
        "Previous Take Row",
        G::Sequencer,
        C::Sequencer,
    )
    .rep(),
    cmd(
        "sequencer.tempo_add_point",
        "Add Tempo Point",
        G::Sequencer,
        C::Sequencer,
    )
    .decline(),
    cmd(
        "sequencer.tempo_delete_point",
        "Delete Tempo Point",
        G::Sequencer,
        C::Sequencer,
    )
    .decline(),
    cmd(
        "sequencer.tempo_set_value",
        "Set Tempo...",
        G::Sequencer,
        C::Sequencer,
    )
    .decline(),
    cmd(
        "sequencer.tempo_toggle_ramp",
        "Ramp to Next",
        G::Sequencer,
        C::Sequencer,
    )
    .decline(),
    cmd(
        "sequencer.toggle_chase",
        "Chase Notes",
        G::Sequencer,
        C::Sequencer,
    )
    .decline()
    .menu(),
    cmd(
        "sequencer.toggle_folder",
        "Collapse or Expand Folder",
        G::Sequencer,
        C::Sequencer,
    )
    .menu_label("Collapse Folder")
    .menu()
    .decline(),
    cmd(
        "sequencer.toggle_lane_mute",
        "Mute Lane",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.toggle_lane_record",
        "Record to Lane",
        G::Sequencer,
        C::Sequencer,
    )
    .decline(),
    cmd(
        "sequencer.toggle_lane_solo",
        "Solo Lane",
        G::Sequencer,
        C::Sequencer,
    )
    .decline(),
    cmd(
        "sequencer.toggle_mute",
        "Mute Clips",
        G::Sequencer,
        C::Sequencer,
    ),
    cmd(
        "sequencer.track_color",
        "Track Colour",
        G::Sequencer,
        C::Sequencer,
    )
    .arg(TRACK_COLOR_ARGS)
    .decline(),
    cmd(
        "sequencer.track_comment",
        "Track Comment\u{2026}",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.track_controllers",
        "Edit Track Controllers",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.track_height",
        "Track Height",
        G::Sequencer,
        C::Sequencer,
    )
    .choice_labels(&[
        ("fit", "Track Height: Fit"),
        ("large", "Track Height: Large"),
        ("medium", "Track Height: Medium"),
        ("minimise", "Track Height: Minimise / Restore"),
        ("small", "Track Height: Small"),
    ])
    .arg(TRACK_HEIGHT_ARGS)
    .menu(),
    cmd(
        "sequencer.track_tool",
        "Note Tool on Tracks",
        G::Sequencer,
        C::Sequencer,
    )
    .arg(TRACK_TOOL_ARGS)
    .decline(),
    cmd(
        "sequencer.unfreeze_track",
        "Unfreeze Track",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.unfreeze_track_keep",
        "Unfreeze Track and Keep Audio",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.ungroup_tracks",
        "Ungroup",
        G::Sequencer,
        C::Sequencer,
    )
    .menu()
    .decline(),
    cmd(
        "sequencer.zoom_selection",
        "Zoom to Selection",
        G::Sequencer,
        C::Sequencer,
    ),
    cmd(
        "sequencer.zoom_tracks_in",
        "Taller Tracks",
        G::Sequencer,
        C::Sequencer,
    )
    .rep(),
    cmd(
        "sequencer.zoom_tracks_out",
        "Shorter Tracks",
        G::Sequencer,
        C::Sequencer,
    )
    .rep(),
    cmd(
        "sequencer.zoom_tracks_reset",
        "Reset Track Heights",
        G::Sequencer,
        C::Sequencer,
    ),
    cmd("sync.clock_lock", "Clock Lock", G::Transport, C::Global)
        .choice_labels(&[
            ("loose", "Clock Lock: Loose"),
            ("normal", "Clock Lock: Normal"),
            ("tight", "Clock Lock: Tight"),
        ])
        .arg(CLOCK_LOCK_ARGS)
        .menu(),
    cmd("sync.clock_out", "MIDI Clock Out", G::Transport, C::Global).menu(),
    cmd(
        "sync.clock_while_stopped",
        "Send Clock While Stopped",
        G::Transport,
        C::Global,
    )
    .menu(),
    cmd(
        "sync.follow_clock",
        "Follow MIDI Clock",
        G::Transport,
        C::Global,
    )
    .menu(),
    cmd(
        "sync.follow_tempo_only",
        "Follow Tempo Only",
        G::Transport,
        C::Global,
    )
    .menu(),
    cmd("tool.eraser", "Eraser Tool", G::Tools, C::Sequencer),
    cmd("tool.hand", "Hand Tool", G::Tools, C::Sequencer),
    cmd("tool.magnifier", "Magnifier Tool", G::Tools, C::Sequencer),
    cmd("tool.mute", "Mute Tool", G::Tools, C::Sequencer),
    cmd("tool.pencil", "Pencil Tool", G::Tools, C::Sequencer),
    cmd("tool.razor", "Razor Tool", G::Tools, C::Sequencer),
    cmd("tool.select", "Select Tool", G::Tools, C::Sequencer),
    cmd("tool.speaker", "Speaker Tool", G::Tools, C::Sequencer),
    cmd(
        "transport.add_marker",
        "Add Marker",
        G::Transport,
        C::Global,
    )
    .menu(),
    cmd(
        "transport.add_range_from_loop",
        "Add Range Marker from Loop",
        G::Transport,
        C::Global,
    )
    .menu(),
    cmd(
        "transport.all_notes_off",
        "All Notes Off",
        G::Transport,
        C::Global,
    ),
    cmd(
        "transport.alt",
        "Alt: New Layer, Mute the Last",
        G::Transport,
        C::Global,
    ),
    cmd(
        "transport.auto_create_lanes",
        "Auto-create Lanes",
        G::Transport,
        C::Global,
    )
    .menu(),
    cmd(
        "transport.bar_back",
        "Back One Bar",
        G::Transport,
        C::Global,
    )
    .rep(),
    cmd(
        "transport.bar_forward",
        "Forward One Bar",
        G::Transport,
        C::Global,
    )
    .rep(),
    cmd(
        "transport.clear_override",
        "Clear Override",
        G::Transport,
        C::Global,
    ),
    cmd(
        "transport.clip_param_mode",
        "Clip Parameter Recording Mode",
        G::Transport,
        C::Global,
    )
    .choice_labels(&[
        ("latch", "Latch"),
        ("overwrite", "Overwrite"),
        ("touch", "Touch"),
    ])
    .arg(CLIP_PARAM_MODE_ARGS)
    .menu(),
    cmd(
        "transport.clip_param_recording",
        "Record Parameters into Clips",
        G::Transport,
        C::Global,
    )
    .menu(),
    cmd(
        "transport.detect_key",
        "Detect Song Key",
        G::Transport,
        C::Global,
    )
    .menu(),
    cmd("transport.dub", "Dub: New Layer", G::Transport, C::Global),
    cmd(
        "transport.forward_bar",
        "Fast Forward One Bar",
        G::Transport,
        C::Global,
    )
    .rep(),
    cmd(
        "transport.go_locator",
        "Go to Locator",
        G::Transport,
        C::Global,
    )
    .arg(LOCATOR_ARGS),
    cmd(
        "transport.go_start",
        "Return to Zero",
        G::Transport,
        C::Global,
    )
    .menu(),
    cmd(
        "transport.input_quantize",
        "Input Quantize",
        G::Transport,
        C::Global,
    )
    .choice_labels(&[
        ("eighth", "Input Quantize: 1/8"),
        ("off", "Input Quantize: Off"),
        ("sixteenth", "Input Quantize: 1/16"),
    ])
    .arg(QUANTIZE_ARGS)
    .menu(),
    cmd("transport.loop", "Loop", G::Transport, C::Global).menu(),
    cmd(
        "transport.loop_and_play",
        "Loop Selection and Play",
        G::Transport,
        C::Sequencer,
    ),
    cmd("transport.loop_move", "Move Loop", G::Transport, C::Global)
        .arg(LOOP_MOVE_ARGS)
        .rep(),
    cmd(
        "transport.loop_to_selection",
        "Loop to Selection",
        G::Transport,
        C::Sequencer,
    ),
    cmd("transport.metronome", "Metronome", G::Transport, C::Global).menu(),
    cmd(
        "transport.next_marker",
        "Next Marker",
        G::Transport,
        C::Global,
    )
    .rep()
    .menu(),
    cmd("transport.play", "Play", G::Transport, C::Global),
    cmd(
        "transport.play_stop",
        "Play / Stop",
        G::Transport,
        C::Global,
    )
    .menu(),
    cmd("transport.pre_count", "Pre-count", G::Transport, C::Global).menu(),
    cmd(
        "transport.prev_marker",
        "Previous Marker",
        G::Transport,
        C::Global,
    )
    .rep()
    .menu(),
    cmd("transport.record", "Record", G::Transport, C::Global).menu(),
    cmd(
        "transport.rewind_bar",
        "Rewind One Bar",
        G::Transport,
        C::Global,
    )
    .rep(),
    cmd(
        "transport.set_end_marker",
        "Set End Marker at Playhead",
        G::Transport,
        C::Global,
    )
    .menu(),
    cmd(
        "transport.set_left_locator",
        "Set Left Locator at Playhead",
        G::Transport,
        C::Global,
    )
    .menu(),
    cmd(
        "transport.set_right_locator",
        "Set Right Locator at Playhead",
        G::Transport,
        C::Global,
    )
    .menu(),
    cmd(
        "transport.set_song_key",
        "Song Key\u{2026}",
        G::Transport,
        C::Global,
    )
    .menu(),
    cmd("transport.stop", "Stop", G::Transport, C::Global),
    cmd("transport.tap_tempo", "Tap Tempo", G::Transport, C::Global),
    cmd(
        "transport.tempo_down",
        "Tempo Down",
        G::Transport,
        C::Global,
    )
    .rep(),
    cmd("transport.tempo_up", "Tempo Up", G::Transport, C::Global).rep(),
    cmd("video.cancel", "Cancel Video Job", G::Global, C::Global).menu(),
    cmd("video.check_ffmpeg", "Check FFmpeg", G::Global, C::Global).menu(),
    cmd("video.import", "Import Video\u{2026}", G::Global, C::Global).menu(),
    cmd(
        "video.import_audio",
        "Import Video Audio",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "video.import_audio_pick",
        "Pick Video Audio Track",
        G::Global,
        C::Global,
    ),
    cmd(
        "video.import_with_audio",
        "Import Audio with Video",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "video.keep_audio",
        "Keep Audio with Video",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "video.move_to_playhead",
        "Move Video to Playhead",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "video.prepare",
        "Prepare Video\u{2026}",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd("video.relink", "Relink Video\u{2026}", G::Global, C::Global).menu(),
    cmd("video.remove", "Remove Video", G::Global, C::Global).menu(),
    cmd(
        "video.toggle_overlay",
        "Video Overlay",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "video.trim_end",
        "Trim Video End to Playhead",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd(
        "video.trim_start",
        "Trim Video Start to Playhead",
        G::Global,
        C::Global,
    )
    .menu(),
    cmd("view.app_zoom", "Application Zoom", G::View, C::Global)
        .choice_labels(&[
            ("100", "100 %"),
            ("125", "125 %"),
            ("150", "150 %"),
            ("175", "175 %"),
            ("200", "200 %"),
            ("75", "75 %"),
        ])
        .arg(APP_ZOOM_ARGS)
        .menu(),
    cmd("view.cables", "Cables", G::View, C::Global)
        .choice_labels(&[
            ("auto", "Cables: Hide Auto-routed"),
            ("hide", "Cables: Hide"),
            ("hover", "Cables: Hover"),
            ("selected", "Cables: Selected"),
            ("show", "Cables: Show"),
        ])
        .arg(CABLE_ARGS)
        .menu(),
    cmd(
        "view.cables_cycle",
        "Cycle Cable Display",
        G::View,
        C::Global,
    ),
    cmd(
        "view.command_palette",
        "Command Palette\u{2026}",
        G::View,
        C::Global,
    )
    .menu(),
    cmd(
        "view.detach_assistant",
        "Detach Assistant",
        G::View,
        C::Global,
    )
    .menu(),
    cmd(
        "view.detach_big_meter",
        "Detach Big Meter",
        G::View,
        C::Global,
    )
    .menu(),
    cmd("view.detach_browser", "Detach Browser", G::View, C::Global).menu(),
    cmd("view.detach_console", "Detach Mixer", G::View, C::Global).menu(),
    cmd(
        "view.detach_fretboard",
        "Detach Fretboard",
        G::View,
        C::Global,
    )
    .menu(),
    cmd("view.detach_rack", "Detach Rack", G::View, C::Global).menu(),
    cmd(
        "view.find_parameter",
        "Find Parameter\u{2026}",
        G::View,
        C::Global,
    )
    .menu(),
    cmd(
        "view.focus_browser_search",
        "Focus Browser Search",
        G::View,
        C::Global,
    ),
    cmd("view.focus_window", "Show Window", G::View, C::Global)
        .choice_labels(&[
            ("main", "Main Window"),
            ("mixer", "Mixer Window"),
            ("rack", "Rack Window"),
        ])
        .arg(WINDOW_ARGS)
        .menu(),
    cmd(
        "view.follow_selection",
        "Automation Follows Selection",
        G::View,
        C::Global,
    )
    .menu(),
    cmd(
        "view.fretboard_labels",
        "Fretboard: Labels",
        G::View,
        C::Global,
    )
    .choice_labels(&[
        ("frets", "Fret Numbers"),
        ("intervals", "Intervals"),
        ("notes", "Note Names"),
    ])
    .arg(FRETBOARD_LABELS_ARGS)
    .menu(),
    cmd(
        "view.fretboard_left_handed",
        "Fretboard: Left-handed",
        G::View,
        C::Global,
    )
    .menu_label("Left-handed")
    .menu(),
    cmd(
        "view.fretboard_voicing",
        "Fretboard: Chord Voicing",
        G::View,
        C::Global,
    )
    .menu_label("Chord Voicing")
    .menu(),
    cmd(
        "view.maximise_console",
        "Maximise Mixer",
        G::View,
        C::Global,
    )
    .menu(),
    cmd("view.next_editor", "Next Editor", G::View, C::Global).menu(),
    cmd("view.next_theme", "Next Theme", G::View, C::Global).menu(),
    cmd("view.piano_roll", "Back to Piano Roll", G::View, C::Global).menu(),
    cmd(
        "view.previous_editor",
        "Previous Editor",
        G::View,
        C::Global,
    )
    .menu(),
    cmd("view.rack_sort", "Rack Sorting", G::View, C::Global)
        .choice_labels(&[
            ("auto_group", "Auto-Group"),
            ("free", "No Grouping"),
            ("per_track", "Rack per Track"),
        ])
        .arg(RACK_SORT_ARGS)
        .menu(),
    cmd(
        "view.refresh_energy_lane",
        "Refresh Energy Lane",
        G::View,
        C::Global,
    )
    .menu(),
    cmd("view.sequencer_only", "Sequencer Only", G::View, C::Global).menu(),
    cmd(
        "view.show_param_lane",
        "Show Automation Lane",
        G::View,
        C::Global,
    )
    .menu(),
    cmd("view.theme", "Theme", G::View, C::Global)
        .choice_labels(&[
            ("dark", "Dark"),
            ("light", "Light"),
            ("system", "Same as System"),
        ])
        .arg(THEME_ARGS)
        .menu(),
    cmd(
        "view.theme_manager",
        "Theme Manager\u{2026}",
        G::View,
        C::Global,
    )
    .menu(),
    cmd("view.toggle_assistant", "Assistant", G::View, C::Global).menu(),
    cmd("view.toggle_big_meter", "Big Meter", G::View, C::Global).menu(),
    cmd("view.toggle_browser", "Device Browser", G::View, C::Global).menu(),
    cmd("view.toggle_chord_lane", "Chord Lane", G::View, C::Global).menu(),
    cmd("view.toggle_chord_sheet", "Chord Sheet", G::View, C::Global).menu(),
    cmd(
        "view.toggle_chord_trainer",
        "Chord Trainer",
        G::View,
        C::Global,
    )
    .menu(),
    cmd("view.toggle_console", "Mixer", G::View, C::Global).menu(),
    cmd(
        "view.toggle_console_links",
        "Show Mixer Links",
        G::View,
        C::Global,
    )
    .menu(),
    cmd(
        "view.toggle_cpu_meters",
        "Show Device CPU",
        G::View,
        C::Global,
    )
    .menu(),
    cmd("view.toggle_editor", "Clip Editor", G::View, C::Global).menu(),
    cmd("view.toggle_energy_lane", "Energy Lane", G::View, C::Global).menu(),
    cmd(
        "view.toggle_file_browser",
        "File Browser",
        G::View,
        C::Global,
    )
    .menu(),
    cmd("view.toggle_flip", "Back of Rack", G::View, C::Global).menu(),
    cmd("view.toggle_fretboard", "Fretboard", G::View, C::Global).menu(),
    cmd("view.toggle_inspector", "Inspector", G::View, C::Global).menu(),
    cmd("view.toggle_key_lane", "Key Lane", G::View, C::Global).menu(),
    cmd("view.toggle_launcher", "Launcher", G::View, C::Global).menu(),
    cmd("view.toggle_marker_list", "Marker List", G::View, C::Global).menu(),
    cmd(
        "view.toggle_marker_strip",
        "Marker Strip",
        G::View,
        C::Global,
    )
    .menu(),
    cmd("view.toggle_piano_keys", "Piano Keys", G::View, C::Global).menu(),
    cmd("view.toggle_piano_roll", "Piano Roll", G::View, C::Global).menu(),
    cmd("view.toggle_rack", "Rack", G::View, C::Global).menu(),
    cmd(
        "view.toggle_rack_navigator",
        "Rack Navigator",
        G::View,
        C::Global,
    )
    .menu(),
    cmd(
        "view.toggle_recording_meter",
        "Recording Meter",
        G::View,
        C::Global,
    )
    .menu(),
    cmd(
        "view.toggle_sample_editor",
        "Sample Editor",
        G::View,
        C::Global,
    )
    .menu(),
    cmd(
        "view.toggle_single_column",
        "Single Column",
        G::View,
        C::Global,
    )
    .menu(),
    cmd(
        "view.toggle_slice_editor",
        "Slice Editor",
        G::View,
        C::Global,
    )
    .menu(),
    cmd("view.toggle_song", "Arrangement", G::View, C::Global).menu(),
    cmd(
        "view.toggle_song_overview",
        "Song Overview",
        G::View,
        C::Global,
    )
    .menu(),
    cmd("view.toggle_spectrum_eq", "Spectrum EQ", G::View, C::Global).menu(),
    cmd(
        "view.toggle_split_arrangement",
        "Split Arrangement",
        G::View,
        C::Global,
    )
    .menu(),
    cmd("view.toggle_step_editor", "Step Editor", G::View, C::Global).menu(),
    cmd("view.toggle_tab_editor", "Tab Editor", G::View, C::Global).menu(),
    cmd("view.toggle_tempo_lane", "Tempo Lane", G::View, C::Global).menu(),
    cmd("view.toggle_track_panel", "Track Panel", G::View, C::Global).menu(),
    cmd("view.toggle_video", "Video", G::View, C::Global).menu(),
    cmd("view.toggle_video_row", "Video Row", G::View, C::Global).menu(),
    cmd("view.zoom_in", "Zoom In", G::View, C::Global)
        .rep()
        .menu(),
    cmd("view.zoom_out", "Zoom Out", G::View, C::Global)
        .rep()
        .menu(),
    cmd("view.zoom_reset", "Actual Size", G::View, C::Global).menu(),
    cmd("window.close_song", "Close Song Window", G::View, C::Global).menu(),
    cmd("window.new_song", "New Song Window", G::View, C::Global).menu(),
    cmd("window.next_song", "Next Song", G::View, C::Global).menu(),
    cmd(
        "window.open_song",
        "Open Song in New Window\u{2026}",
        G::View,
        C::Global,
    )
    .menu(),
    cmd("window.previous_song", "Previous Song", G::View, C::Global).menu(),
    cmd("window.song", "Show Song", G::View, C::Global)
        .arg(SONG_ARGS)
        .menu(),
];

/// The command registry.
#[derive(Debug, Clone, Copy)]
pub struct Registry {
    defs: &'static [CommandDef],
}

impl Registry {
    /// Every command of the application.
    pub fn bundled() -> Registry {
        Registry { defs: COMMANDS }
    }

    /// All commands, sorted by id.
    pub fn commands(&self) -> &'static [CommandDef] {
        self.defs
    }

    /// The command with this id.
    pub fn get(&self, id: &str) -> Option<&'static CommandDef> {
        self.defs
            .binary_search_by(|d| d.id.cmp(id))
            .ok()
            .map(|i| &self.defs[i])
    }

    /// Whether `arg` is valid for command `id`: no argument for a command without args, one
    /// of the choices for a command with. Unknown ids are not valid.
    pub fn validate(&self, id: &str, arg: Option<&str>) -> bool {
        match (self.get(id), arg) {
            (Some(d), None) => d.args.is_none(),
            (Some(d), Some(a)) => d.args.is_some_and(|k| k.accepts(a)),
            (None, _) => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_sorted_and_dotted() {
        let defs = Registry::bundled().commands();
        assert!(defs.len() > 80);
        for w in defs.windows(2) {
            assert!(w[0].id < w[1].id, "{} before {}", w[0].id, w[1].id);
        }
        for d in defs {
            let (group, name) = d.id.split_once('.').unwrap();
            assert!(
                !group.is_empty()
                    && !name.is_empty()
                    && d.id
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c == '.' || c == '_'),
                "{}",
                d.id
            );
        }
    }

    #[test]
    fn every_command_has_a_label_and_a_group_prefix_that_matches() {
        for d in Registry::bundled().commands() {
            assert!(!d.label.trim().is_empty(), "{}", d.id);
            let prefix = d.id.split('.').next().unwrap();
            let expected: &[&str] = match d.group {
                Group::Global => &["file", "audio", "help", "options", "video"],
                Group::Transport => &["transport", "sync", "launcher", "practice"],
                Group::View => &["view", "window", "camera"],
                Group::Edit => &["edit", "assist"],
                Group::Rack => &["rack", "plugin", "device"],
                Group::Sequencer => &["sequencer"],
                Group::Editor => &["editor"],
                Group::Mixer => &["mixer", "midi", "macro", "automation", "controller"],
                Group::Browser => &["browser"],
                Group::Files => &["files"],
                Group::Keys => &["keys"],
                Group::Create => &["create"],
                Group::Tools => &["tool"],
            };
            assert!(expected.contains(&prefix), "{} in {:?}", d.id, d.group);
        }
    }

    #[test]
    fn lookup_and_argument_validation() {
        let r = Registry::bundled();
        assert_eq!(r.get("edit.duplicate").unwrap().label, "Duplicate");
        assert!(r.get("edit.nope").is_none());
        assert!(r.validate("edit.undo", None));
        assert!(!r.validate("edit.undo", Some("x")));
        assert!(r.validate("view.cables", Some("hover")));
        assert!(!r.validate("view.cables", Some("sideways")));
        assert!(
            !r.validate("view.cables", None),
            "a command with args needs one"
        );
        assert!(r.validate("transport.go_locator", Some("left")));
        assert!(!r.validate("no.such", None));
    }

    #[test]
    fn the_save_to_library_commands_are_registered_in_their_views() {
        let r = Registry::bundled();
        let rack = r.get("rack.save_to_library").unwrap();
        assert_eq!(rack.label, "Save to Library");
        assert_eq!((rack.group, rack.context), (Group::Rack, Context::Rack));
        let clip = r.get("sequencer.save_clip_to_library").unwrap();
        assert_eq!(clip.label, "Save Clip to Library");
        assert_eq!(
            (clip.group, clip.context),
            (Group::Sequencer, Context::Sequencer)
        );
        assert!(!rack.menu && !clip.menu, "context menu items only");
    }

    #[test]
    fn decline_and_repeat_flags_follow_the_plan() {
        let r = Registry::bundled();
        assert!(r.get("sequencer.open_clip").unwrap().can_decline);
        assert!(!r.get("transport.play_stop").unwrap().repeatable);
        assert!(r.get("edit.undo").unwrap().repeatable);
        assert!(r.get("view.zoom_in").unwrap().repeatable);
        assert!(!r.get("file.save").unwrap().repeatable);
    }

    #[test]
    fn group_titles_cover_every_group() {
        assert_eq!(Group::ALL.len(), 13);
        for g in Group::ALL {
            assert!(!g.title().is_empty());
        }
    }
}
