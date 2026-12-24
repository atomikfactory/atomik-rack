//! `.atomik` project files: one JSON document holding the rack (the
//! patch v2 rack fields) and the song.
//!
//! ```text
//! { "format": "atomik-project", "version": 41,
//!   "sample_rate", "tempo_bpm", "seed", "output_channels", "devices", "cables"  (as patch v2;
//!       a device may also have "zones", v4, written only when non-empty, "steps", v7,
//!       written only when present, "inner", v8, a container's inside, see below, and
//!       "plugin", v9, a plugin device's document, see below, and "patch", v36, the name of
//!       the patch the device took its sound from, written only when non-empty, and
//!       "midi_out", v37, a MIDI Out device's port: { "port": string }, written only when set, and
//!       "mods", v41, the modulation slots in use: [{ "slot", "source", "target", "via"? }…])
//!   "input_channels": 0..=64,                                   (v3; optional, default 0)
//!   "console": { "channels": [{ "channel": key, "source": key | null }…],
//!                "buses"?: [{ "bus": key, "name": string }…]     (v12; written only when non-empty),
//!                "vcas"?: [{ "id", "name", "color"? ("#rrggbb"), "level_db"?, "mute"?, "solo"?,
//!                            "members": [key…], "follows"? (v43), "bus"?: key, "routed"?: [key…]
//!                            (v44, ignorable), "parent"?: id (v52, the group it is inside) }…]             (v26; written only when non-empty),
//!                "snapshots"?: [{ "id", "name", "devices": {"<key>": {"<param>": value…}…},
//!                                 "vcas"?: [{ "id", "name", "level_db"?, "mute"?, "solo"?,
//!                                            "members": [key…] }…] }…]
//!                                                              (v27; written only when non-empty),
//!                "master": key | null, "returns": [key | null × 8], "compensation": bool,
//!                "folder_routes"?: [{ "folder", "bus": key, "members": [key…] }…]
//!                                       (v44, ignorable; written only when non-empty),
//!                "locked"?: [key…]   (v46, ignorable; the locked strips, sorted; written only when non-empty) },
//!   "midi_maps"?: [{ "id", "source", "target", options… }…]       (v28; written only when non-empty),
//!   "macros"?: { "assigns"?: [{ "id", "bank", "macro", "device", "param", "min", "max", "invert"?, "curve"?, "smooth_ms"? }…],
//!                "names"?: [{ "bank", "macro", "name" }…] }
//!                                                               (v29; written only when non-empty),
//!   "info"?: { "title"?, "author"?, "email"?, "url"?, "notes"? }  (v38; written only when set),
//!   "tune_cents"?: number                  (v40, -100..=100 around A = 440 Hz; written only when not 0),
//!   "inserts_folded"?: ["channel", ...]  (v45, ignorable; the strips whose insert area is folded),
//!   "spectrum_curves"?: [{ "device", "from": "reference" | "strip", "strip"? }, ...]  (v45, ignorable),
//!   "headphone"?: { path key: { "name", "response" | "filters" }, ... }  (v45, ignorable; the data
//!       imported into Headphone Correction devices, see `headphone.rs`),
//!   "rack_sort"?: "per_track" | "auto_group"  (v42, ignorable; written only when not free),
//!   "references"?: [{ "path", "cue_ms"?, "trim_db"? }…]  (v44, ignorable; written only when non-empty),
//!   "delivery"?: { "name", "lufs", "ceiling" }  (v44, ignorable; written only when set),
//!   "video"?: { "path", "start_us", "in_us", "out_us", "duration_us", "fps_num", "fps_den",
//!               "width", "height", "timecode"?, "audio"?,
//!               "audio_link"?: { "clip", "lead_us", "keep" } }  (v44, ignorable; written only when set),
//!   "camera"?: { "mode", "gestures": [{ "gesture", "hand", "command" }, ...] }
//!                                                               (v45, ignorable; written only when set),
//!   "assets": { "<64 hex digits>": { "channels", "sample_rate", "frames", "name" }… },
//!                                                               (v3; optional, default {})
//!   "ara"?: { "next_edit", "sessions": [{ "plugin": { "format", "id" }, "name", "vendor", "version", "url",
//!                                        "archive_id", "archive"?: { "hash", "bytes" }, "view_state"? }…],
//!             "edits": [{ "id", "plugin", "asset", "source", "name"?, "gen", "render"? }…] }
//!                                       (v47, see [`crate::ara`]; written only when the project has ARA data),
//!   "song": { "tempo": [{"tick", "bpm", "ramp"? (v13; written only when true)}…],
//!             "meter": [{"bar", "num", "den"}…] (v13; before it one [beats_per_bar, beat_unit]),
//!             "loop": {"start", "end", "enabled"}, "end", "next_clip_id",
//!             "markers"?: [{"tick", "name", "color"? ("#rrggbb")}…]   (v14; written only when non-empty),
//!             "ranges"?: [{"start", "end", "name", "color"?}…]        (v14; written only when non-empty),
//!             "track_heights"?: {"<device key>": 24..=400, …}         (v15; written only when non-empty),
//!             "grooves"?: [{"name", "step", "slots": [[offset, velocity]…]}…]
//!                                                                     (v21; written only when non-empty),
//!             "groups"?: [{"id", "name", "parent"?, "collapsed"?, "color"?, "muted"? (v43), "solo"? (v43)}…]
//!                                                                     (v22; written only when non-empty),
//!             "key"?: {"root": 0..=11, "scale": a scale id but "chromatic"}, "key_changes"?: [{"tick", "root",
//!                           "scale"}…], "chords"?: [{"tick", "length", "root", "quality": a chord id, "bass"?: 0..=11}…],
//!                           "scales"?: [{"id": 1..=255, "name", "mask": 1..=4095 (bit pc = pitch class)}…]
//!                                                  (v45, ignorable; each written only when set),
//!             "launcher"?: {"quantize"? ("none", "1/16", "1/8", "1/4", "1/2", "1 bar", "2 bars", "4 bars"; omitted for
//!                           "1 bar"), "stop_empty"? (`false` only), "scenes"?: [{"name"?, "color"?, "tempo"?}…],
//!                           "slots"?: [{"track", "row", "quantize"?, "clip": a note clip with "start" 0 and
//!                           "length" the loop length}…]}   (v45, ignorable; written only when it holds something),
//!             "tracks": [{ "device", "muted", "solo", "armed", "no_chase"? (v17),
//!                          "notes_to"? (v31, a device key: where the track's notes enter),
//!                          "direct_record"? (v39, `true`: record the notes the players generate),
//!                          "lane_split"? (v51, `{"by": "key" | "velocity", "point": 1..=127}`: note tracks only),
//!                          "controllers"? (v44, as a note clip's, in song ticks; note tracks only),
//!                          "groove"? (v43, the name of a groove of the song or a built-in one: the
//!                          track's live groove), "groove_strength"? (v43, percent `0..=99`, 100 when omitted),
//!                          "group"?, "color"?, "comment"? (v22), "frozen"? (v25),
//!                          "lanes": [{ "kind": "notes" | "automation" | "audio",
//!                                      "name"?, "muted"? (v30, notes lanes, after "kind"),
//!                                      "solo"? and "color"? (v43, notes lanes, after "muted"; v51 on audio lanes
//!                                      too, as are "name" and "muted"),
//!                                      "groove"? and "groove_strength"? (v51, notes lanes: as a track's),
//!                                      "param"?,
//!                                      "write"? (v18, automation lanes: "overwrite" | "latch"),
//!                                      "take_groups"? (v20, notes and audio lanes, automation
//!                                                      lanes too from v44; after "clips"),
//!                                      "clips": [{ "id", "start", "length", "offset",
//!                                                  "loop_length" (int or null), "muted",
//!                                                  "name"? (v37, a trimmed text of 1 to 64
//!                                                      characters), "color"? (v37, "#rrggbb"),
//!                                                  "grid"? (v5, note clips only, see below),
//!                                                  "controllers"? (v19, note clips only, see below),
//!                                                  "notes": [[tick, length, key, velocity]…]
//!                                                      (v10: a muted note has a fifth element,
//!                                                      `true`, see below)
//!                                                  | "points": [[tick, value, "linear"|"step"]…]
//!                                                  | "audio": { "asset", "offset" (frames),
//!                                                      "gain_db", "fade_in", "fade_out" (frames),
//!                                                      "fade_curve": "linear"|"equal_power"|…,
//!                                                      "fade_out_curve"? (v43),
//!                                                      "reverse"?, "envelope"?, "xfade"? (v23),
//!                                                      "warp"? (v24) }
//!                                               }…] }…] }…] } }
//! ```
//!
//! An audio track (a track on an `atomik.audio-track` device, v3 only) has exactly one lane,
//! `"audio"`, whose clips carry `"audio"` content, with `offset` 0; every
//! `"audio"."asset"` must be a key of `"assets"`, and its `offset` at most that asset's
//! `frames`. In `"audio"` only `asset` and `offset` are required (`gain_db` 0, fades 0 and
//! `"linear"` otherwise); saving writes all of them. An audio clip may loop (`loop_length` an
//! int, a file of version 37 or later; an older reader refuses it) unless it is `"reverse"`d or
//! a take: each repetition plays the asset from `offset` again with its own fades and envelope
//! (see `flatten_audio`).
//!
//! A clip's `"name"` and `"color"` (v37) are the clip's own label and colour, written only when
//! set, right after `"muted"`. Both are cosmetic, so a reader older than 37 that is told it may
//! (see `schema`) drops them.
//!
//! A sampler's `"zones"` (v4) is an array, in list order, of
//! `{ "asset", "key_lo", "key_hi", "vel_lo", "vel_hi", "root_key", "transpose", "tune_cents",
//! "gain_db", "pan", "start", "end", "loop_mode": "off"|"forward"|"ping_pong", "loop_start",
//! "loop_end", "crossfade", "trigger": "gate"|"one_shot", "reverse": bool (v6) }`, every field
//! required. Files before version 6 have no `"reverse"` (unknown field; the zone plays forward).
//! A zone of version 39 or later may add, each written only when it is not its default, `"group"`,
//! `"vel_xfade"`, `"rr_len"`, `"rr_pos"` (integers, 0), the four `"env_attack"`, `"env_decay"`,
//! `"env_sustain"`, `"env_release"` of an own amplitude envelope (all or none) and the five
//! `"flt_mode"`, `"flt_cutoff"`, `"flt_resonance"`, `"flt_key_track"`, `"flt_env_amount"` of an
//! own filter (`"flt_cutoff"` starts the set; `"flt_mode"` defaults to 0). An older file has none
//! and reads exactly as before. Only a
//! device whose type takes samples may have zones; each `"asset"` must be a key of `"assets"`
//! (as for audio clips) and the zone must satisfy the SDK `Zone` rules against that asset's
//! `frames`. A zone's asset *file* missing from the bundle is not a load error (the app plays
//! silence).
//!
//! A step sequencer's `"steps"` (v7) is `{"patterns": [...]}` with 1 to 8 patterns, each
//! `{"name" (at most 64 characters), "length": 1..=64, "resolution": "quarter" | "eighth" |
//! "eighth_triplet" | "sixteenth" | "sixteenth_triplet" | "thirty_second" |
//! "thirty_second_triplet", "swing": 0..=75, "steps": [...]}` where `"steps"` holds exactly 64
//! entries `{"on", "key": 0..=127, "velocity": 1..=127, "gate": 1..=100, "prob": 0..=100,
//! "tie"}` (every field required; entries beyond `length` are kept). Every step is written in
//! full. Only a device whose type takes pattern data may have `"steps"` (a sequencer without it
//! plays one empty pattern); files before version 7 take none (unknown field).
//!
//! A CV sequencer's `"curves"` (v32) is `{"patterns": [...]}` with 1 to 32 patterns, each
//! `{"a": [...], "b": [...]}` of exactly 64 steps `{"value": -100..=100, "slide"}` (every field
//! required). Only a device whose type takes curves may have `"curves"`; one without it has flat
//! curves. Files before version 32 take none (unknown field).
//!
//! A drum generator's `"drums"` (v33) is `{"patterns": [...]}` with 1 to 32 patterns, each
//! `{"name", "length", "resolution", "swing", "lanes": [...]}` with exactly 16 lanes
//! `{"key", "role", "mute", "velocity": [64 numbers], "prob": [64 numbers]}` (every field
//! required; a lane of version 39 or later may add `"flam"` (0..=50) and `"ratchet"` (0..=8), each
//! 64 numbers, written only when a step of the lane uses it). Only a device whose type takes
//! drum data may have `"drums"`, and it has no
//! `"steps"`. Files before version 33 take none (unknown field).
//!
//! A container's `"inner"` (v8, only on devices whose type is a container, always written
//! for them) is `{"devices": [...], "cables": [...], "macros": [...], "splits": [...]}`: inner
//! devices and cables in the same form as at the top level with **local** keys (the container's
//! inside edge is the reserved key `boundary`), exactly 8 macros `{"name" (at most 24
//! characters), "targets": [{"device" (a path relative to the container), "param", "min", "max"}]}`
//! and up to 8 note splits `{"target", "key_lo", "key_hi", "vel_lo", "vel_hi", "transpose"}`.
//! An optional `"open": true` (written last, only when set) marks a container unfolded in the
//! rack view.
//! See [`crate::container_io`] and [`crate::RackDoc::check_containers`] for the rules (depth 3, 32
//! devices per container, 256 inner devices per project, no console devices, audio tracks or
//! interface inside, no loop in the expanded graph). A project file before version 8 has no
//! `"inner"` (unknown field); a device keyed `boundary` in such a file is renamed on load.
//!
//! A plugin device's `"plugin"` (v9, only on devices whose type id is `clap.<id>` or
//! `vst3.<hex>`, always written for them, after `"inner"`) is `{"format": "clap" | "vst3", "id",
//! "name", "vendor", "version", "path_hint"?, "layout": {"main_in", "main_out", "sidechain",
//! "notes_in", "notes_out", "aux_out"? (v42, extra stereo output pairs, written when not 0), "kind",
//! "params": [rows]}, "state"?: base64, "pinned", "run_on_audio_thread",
//! "powered"}`; see [`crate::plugin_io`]. Its params are in the device's `"params"` under the keys
//! `p<plugin param id>`, `bypass` and the CV programmer's `cv.dest_<k>` and `cv.amount_<k>`, stored
//! sparsely; the layout rows written are those the project uses. A plugin the registry does not know loads as a **stand-in** built from the saved layout; a
//! `p<id>` key the descriptor lacks is kept as a dead key (never a load error). A project file
//! before version 9 has no `"plugin"` (unknown field).
//!
//! A muted note (v10) is written `[tick, length, key, velocity, true]`; an unmuted one stays a
//! 4-tuple, so a file without muted notes differs from version 9 only in its version. A version 10
//! reader also accepts an explicit `false` as the fifth element, which must be a boolean; files
//! before version 10 take 4-tuples only (a fifth element is an error naming the version).
//!
//! A note clip's `"grid"` (v5) is written only when the clip has one, after `"notes"`:
//! `{"resolution": "eighth" | "sixteenth" | "thirty_second", "steps": 16..=64, "swing": 0..=75}`,
//! every field required. Audio and automation clips, and files before version 5, take no
//! `"grid"` (unknown field).
//!
//! Ticks are JSON integers (exact). Floats are written as their shortest round-trip text and
//! read with `float_roundtrip`, so save → load is bit-exact, and saving is canonical (save →
//! load → save gives the same text). `song.tempo[0].bpm` must equal `tempo_bpm`. Patch v1/v2
//! files load as projects with an empty song and an empty console. Every error names its
//! JSON path.
//!
//! **Version 1** files (no `"console"`) are migrated on load: with the console devices in the
//! registry, every instrument gets a channel in rack order, wired as `AddChannel` does;
//! otherwise the console stays empty. **Version 2** files (no inputs, no pool, no audio
//! lanes) load with `input_channels` 0 and an empty pool. **Version 3** files have no zones.
//! **Version 4** files have no grids. **Version 5** zones have no `"reverse"`. **Version 6**
//! files have no steps. **Version 7** files have no containers. **Version 8** files have no
//! plugin devices. **Version 9** notes have no mute flag. **Version 11** files have no output
//! buses (`"console"."buses"` is an unknown field there): a bus is an `atomik.bus` device listed
//! in `"buses"` (console order) with a unique, trimmed, non-empty name of at most 32 characters;
//! buses need a master; their routing is ordinary cables. **Version 12** files have a single
//! meter and no tempo ramps: `"meter"` is `[beats_per_bar, beat_unit]` (it loads as one event at
//! bar 1; the reader takes that shape in any version) and a tempo event has no `"ramp"` (unknown
//! field there). From version 13 `"meter"` is written as a list of `{"bar", "num", "den"}`
//! changes, first at bar 1, bars strictly increasing, each starting on a bar line; a tempo event
//! with `"ramp": true` moves linearly (in BPM, over ticks) to the next event's BPM, and the last
//! event cannot ramp. **Version 13** files have no song markers: from version 14 a song may carry
//! `"markers"` (named points) and `"ranges"` (named sections, `start < end`, which may overlap),
//! each sorted by tick, with a trimmed non-empty name of at most 64 characters and an optional
//! `"#rrggbb"` colour; both are omitted when empty, and a file that lists them out of order loads
//! sorted (ids are not stored; a loaded song numbers them from 1). **Version 14** files have no
//! track heights: from version 15 a song may carry `"track_heights"`, an object from device key
//! to the height in pixels (at vertical zoom 1) of that track's first lane in the arrangement,
//! `24..=400`; it is omitted when empty, keys of devices without a track in the file are ignored,
//! and a track without an entry has the default height of 60. **Version 15** files have no clip
//! scales: from version 16 a note clip may carry `"scale": {"root": 0..=11, "kind": "major" |
//! "natural_minor" | "harmonic_minor" | "melodic_minor" | "dorian" | "phrygian" | "lydian" |
//! "mixolydian" | "locrian" | "major_pentatonic" | "minor_pentatonic" | "blues" | "whole_tone" |
//! "phrygian_dominant" | "hungarian_minor"}` after its `"grid"`; it is omitted when there is none
//! (a chromatic scale is not stored and is refused on load), and only note clips take it.
//! **Version 16** files have no chase flag: from version 17 a track may carry `"no_chase": true`
//! after its `"armed"` (a track that does not start the notes that span the play position on
//! play, locate and loop wrap); it is omitted when the track chases, so a file without it chases.
//! **Version 17** files have no lane write modes: from version 18 an automation lane may carry
//! `"write": "overwrite" | "latch"` after its `"param"` (how automation recording writes into it;
//! `"touch"`, the default, is not stored and is refused on load, and only automation lanes take
//! it). **Version 18** files have no controller lanes: from version 19 a note clip may carry
//! `"controllers": [{"kind": "pitch_bend" | "pressure" | "cc" | "poly_pressure", "number"?:
//! 0..=127 (the controller of a "cc" lane, the key of a "poly_pressure" lane; required there,
//! refused on the others), "points": [[tick, value, "linear"|"step"]…]}…]` after its
//! `"scale"` (pitch bend and aftertouch, content ticks like the notes): the lanes are sorted by
//! kind (pitch bend, pressure, cc by number, poly_pressure by key) without duplicates, each has
//! at least one point, the points are sorted by tick without duplicates, and a value lies in
//! `-1..=1` for pitch bend and `0..=1` for the others; the field is omitted when the clip has no
//! lanes, and only note clips take it. **Version 19** files have no take groups: from version 20
//! a notes or audio lane may carry `"take_groups": [{"takes": [<clip>…], "comp": [[take, start,
//! end[, crossfade]]…], "clips": [id…]}…]` after its `"clips"` (see [`crate::takes`]): `"takes"` are
//! whole clips of the lane's kind (one to 256, same fields as the lane's clips, ids unique among
//! all clips of the song and below `next_clip_id`, none of them in the lane's `"clips"`);
//! `"comp"` lists segments of take indices over the group's range (the earliest take start to the
//! latest take end), sorted, disjoint and non-empty, a fourth element being the crossfade in ticks
//! at the segment's start (written only when above 0; audio takes, added under version 39);
//! `"clips"` names the lane clips compiled from
//! the comp (an id that is not on the lane, a comp clip removed or moved since, is dropped on
//! load and not written). The field is omitted when the lane has no groups; a loaded song numbers
//! its groups from 1 in file order (ids are not stored). A group may carry `"link": tag` (an
//! integer from 1, written only when set, added under version 44): the groups that share a tag
//! are linked, so a comp gesture in one applies to all. **Version 20** files have no groove
//! library: from version 21 a song may carry `"grooves": [{"name", "step": "eighth" | "sixteenth"
//! | "thirty_second", "slots": [[offset, velocity]…]}…]` after its `"track_heights"` (see
//! [`crate::groove`]): a name is trimmed, non-empty, at most 32 characters, unique and not the
//! name of a built-in groove; a groove has 1 to 32 slots, each an `offset` in steps
//! (`-0.5..=0.5`) and a velocity scale (`0..=2`); at most 64 grooves; the field is omitted when
//! the song has none. **Version 21** files have no track organisation: from version 22 a song may
//! carry `"groups"` (folders: `"id"` from 1, unique; a trimmed `"name"` of 1 to 64 characters; an
//! optional `"parent"` folder, at most 8 levels deep and no loops; `"collapsed": true`; an
//! optional `"#rrggbb"` `"color"`; at most 256, written sorted by id) after its `"grooves"`, and
//! a folder may carry `"muted": true` and `"solo": true` (version 43: the folder mutes or solos
//! every track in it, each written only when set) after its colour, and
//! a track may carry `"group"` (its innermost folder), `"color"` and `"comment"` (trimmed, 1 to
//! 1000 characters, newlines allowed) after its `"no_chase"`, an automation lane `"folded": true`
//! after its `"write"`, and a take group `"open": true` after its `"clips"` (its take rows are
//! shown). Every folder has at least one track, and the tracks of a folder, with those of its
//! sub-folders, follow each other (see [`crate::organise`]); a file that breaks either is
//! refused. All of it is omitted when there is none. **Version 22** files have no audio editing:
//! from version 23 the `"audio"` object of an audio clip may carry `"reverse": true` (it plays
//! its span of the asset backwards), `"envelope": [[frame, gain_db]…]` (gain breakpoints in
//! frames from the clip start, strictly increasing, at most 512, each `gain_db` in `-120..=24`)
//! and `"xfade": "off" | "linear" | "equal_power" | "exponential" | "s_curve"` (the crossfade
//! with the clip it overlaps at its start); `"fade_curve"` also takes `"exponential"` and
//! `"s_curve"`; a clip written at version 43 or later may carry `"fade_out_curve"` (the same
//! names, written only when the fade-out is shaped differently from `"fade_curve"`, which then
//! shapes the fade-in alone). `reverse` and `envelope` are omitted when unused; a file of version 23 or later
//! without `"xfade"` crossfades with `"equal_power"` (the default of a new clip), while an older
//! file loads with every clip at `"off"`, so a project written before crossfades keeps its hard
//! cuts and its bounce. **Version 23** files have no warp: from version 24 the `"audio"` object
//! of an audio clip may carry `"warp": {"mode": "beats" | "tonal" | "repitch", "bpm": 20..=999,
//! "enabled"?: true, "transpose"?: cents, "markers"?: [[tick, source_frame]…]}` (see
//! [`crate::warp`]): `"enabled"` follows the song tempo (the clip plays its asset through a time
//! map in beats at `"bpm"`, the tempo it was recorded at), `"transpose"` is in cents within
//! ±2400 and changes pitch without changing length (Beats and Tonal), and `"markers"` pin a
//! source frame (from the clip's `"offset"`) to a tick from the clip start, at most 512, strictly
//! increasing in both. The object is omitted for the default (not enabled, `"beats"`, 120 BPM, no
//! transpose, no markers), a reversed clip may be warped and transposed (the stretched span plays
//! backwards; a project saved that way does not load in a version that refuses the combination),
//! and a file written before version 24 plays every clip in real time as it did. **Version 24** files have no frozen
//! tracks: from version 25 a track may carry `"frozen": {"start": tick, "length": ticks,
//! "effects"?: [device key…], "audio": {…}}` after its `"comment"` (see [`crate::freeze`]):
//! its instrument and the listed effects, which must be the first effects of the insert chain of
//! the console channel the track plays through (in chain order, none of them a container), are
//! replaced by `"audio"`, a plain audio clip object (an asset of the pool, no reverse, no warp)
//! that plays from `"start"` for `"length"` ticks. The track's clips, instrument and effects are
//! stored as they were. The field is omitted for a track that is not frozen, so a project without
//! one differs from its version 24 file in the version line alone. **Version 25** files have no
//! VCA groups: from version 26 the console may carry `"vcas"` after its `"buses"` (see
//! [`crate::console_vca`]): `[{"id", "name", "color"?, "level_db"?, "mute"?, "solo"?,
//! "members"}…]`, at most 64 groups; `"id"` counts from 1 and is unique, `"name"` is trimmed,
//! non-empty, at most 32 characters and unique ignoring case, `"color"` is `"#rrggbb"`,
//! `"level_db"` (the offset added to the members' faders) lies in `-60..=12` and is omitted at 0,
//! `"mute"` and `"solo"` are omitted when false, and `"members"` lists console channels or buses
//! (any order, loaded in console order), none of them in two groups. The field is omitted when
//! there are no groups, so a project without one differs from its version 25 file in the version
//! line alone, and plays and bounces bit for bit as it did. **Version 26** files have no mixer
//! snapshots: from version 27 the console may carry `"snapshots"` after its `"vcas"` (see
//! [`crate::console_snapshot`]): `[{"id", "name", "devices", "vcas"?}…]`, at most 64; `"id"`
//! counts from 1 and is unique, `"name"` is trimmed, non-empty, at most 32 characters and unique
//! ignoring case, `"devices"` maps a device key to the params of that device that are not at
//! their default (a strip's params, or the `"bypass"` of an insert or return effect; every
//! captured device is listed, with `{}` when all its params are at the default), and `"vcas"`
//! lists the groups as `{"id", "name", "level_db"?, "mute"?, "solo"?, "members"}`. A snapshot may
//! also carry `"effects": true` (the effect devices then list all their params, not only the
//! `"bypass"`), a `"note"` of at most 200 characters, a `"color"` (`"#rrggbb"`) and a `"marker"` (the name of
//! a marker that recalls it during playback); all four are written only when set and are
//! ignorable. A snapshot may
//! name devices, params and groups that do not exist (they were deleted after it was taken;
//! recall skips them), so the loader checks the shape and the numbers, not the references. The
//! compare slot is not saved. The field is omitted when there are no snapshots, so a project
//! without one differs from its version 26 file in the version line alone, and plays and bounces
//! bit for bit as it did. **Version 27** files have no MIDI mappings: from version 28 the root
//! may carry `"midi_maps"` after `"console"` (see [`crate::midi_map`] and `midi_map_io.rs`):
//! `[{"id", "source", "target", "min"?, "max"?, "invert"?, "mode"?, "step"?, "pickup"?,
//! "consume"?}…]`, at most 512, ids from 1 and unique, listed in id order; a source is a
//! `"cc"`, `"cc14"`, `"pitch_bend"` or `"note"` with its `"number"`, an optional `"channel"` and
//! an optional `"port"`; a target is a `"param"` (device key and param key), a `"vca"` group id,
//! `"tempo"`, a `"transport"` action or the `"selected"` strip's param. The loader checks the
//! shape and the numbers, not the references (a mapping may name a device that was deleted; it
//! does nothing). The field is omitted when there are no mappings, so a project without one
//! differs from its version 27 file in the version line alone, and plays and bounces bit for bit
//! as it did. **Version 28** files have no macros: from version 29 the root may carry `"macros"`
//! after `"midi_maps"` (see [`crate::macros`] and `macros_io.rs`): `{"assigns"?: [{"id", "bank",
//! "macro", "device", "param", "min", "max", "invert"?, "curve"?, "smooth_ms"?}…], "names"?:
//! [{"bank", "macro", "name"}…]}`; an assignment binds macro `"macro"` (1 to 8) of the
//! `atomik.macro-bank` device `"bank"` to a param of a top-level device with the plain values at
//! macro 0 and macro 1 (`"curve"` `"exp"` or `"log"` bends the travel, `"smooth_ms"` is a live glide
//! time up to 5000 ms; both are written only when set and an older reader may ignore them); ids
//! count from 1 and are unique, at most 512, a param is assigned at most once, and the loader
//! checks the shape and the numbers, not the references (an assignment may name a device that was
//! deleted; it does nothing). A name is trimmed, 1 to 24 characters, one per bank and macro. The
//! field is omitted when there is nothing, so a project without macros differs from its version
//! 28 file in the version line alone, and plays and bounces bit for bit as it did. **Version 29**
//! files have one note lane per track: from version 30 a track may have several note lanes, a
//! leading block of `"notes"` lanes (one to 64, all feeding the track's device) before its
//! automation lanes, and a notes lane may carry `"name"` (trimmed, 1 to 32 characters, without
//! control characters) and `"muted": true` (a muted lane plays nothing; `false` is the default
//! and is refused) after its `"kind"`. A notes lane after an automation lane is refused, and
//! `"name"` and `"muted"` are unknown fields on automation and audio lanes. Both fields are
//! omitted when unset, so a project whose tracks each have one unnamed note lane differs from its
//! version 29 file in the version line alone, and plays and bounces bit for bit as it did.
//! **Version 30** files have no player stacks: from version 31 a track may carry `"notes_to"`
//! after its `"no_chase"` (the key of the device its notes enter, the top of a stack of note
//! players above its instrument; see [`crate::WorkflowCommand::CreatePlayer`]), omitted when the
//! notes enter the track's own device (naming that device is refused). The loader checks the
//! shape, not the reference: a `"notes_to"` that names a device that is not in the file is kept
//! and plays the track's own device ([`crate::RackDoc::notes_entry`]). The field is omitted when
//! unset, so a project without stacks differs from its version 30 file in the version line alone,
//! and plays and bounces bit for bit as it did. **Version 31** files have no CV sequencer curves:
//! from version 32 a device whose type takes curves (the CV sequencer) may carry `"curves"` after
//! its `"steps"`: `{"patterns": [{"a": [...], "b": [...]}…]}` with one to eight patterns
//! (pattern `i` goes with pattern `i` of `"steps"`; a pattern the file holds none for plays flat
//! zeros), each row `"a"` and `"b"` holding exactly 64 steps `{"value": -100..=100, "slide"}`
//! (every field required; steps beyond the pattern length are kept). The field is omitted when
//! the device has none (flat), so a project without curves differs from its version 31 file in
//! the version line alone, and plays and bounces bit for bit as it did. **Version 32** files have
//! no drum generator patterns: from version 33 a device whose type takes drum data (the drum
//! generator) may carry `"drums"` after its `"curves"` (such a device has no `"steps"`, and no
//! other type has `"drums"`): `{"patterns": [{"name", "length": 1..=64, "resolution", "swing":
//! 0..=75, "lanes": [...]}…]}` with one to eight patterns, each holding exactly 16 lanes
//! `{"key": 0..=127, "role": "kick" | "snare" | "clap" | "closed_hat" | "open_hat" | "tom_low" |
//! "tom_mid" | "tom_high" | "cymbal" | "percussion", "mute", "velocity": [...], "prob": [...]}`
//! where `"velocity"` (0 = no hit, up to 127) and `"prob"` (0..=100) hold exactly 64 steps each
//! (every field required; steps beyond the pattern length are kept). The field is omitted when
//! the device has none, so a project without a drum generator differs from its version 32 file in
//! the version line alone, and plays and bounces bit for bit as it did. **Version 33** files have
//! tracks only on devices with a Notes input (and audio-track devices): from version 34 a device
//! without one (a console channel or bus, an effect) may have a track that holds automation lanes
//! alone: every lane of it is an `"automation"` lane (at least one; its params are the device's,
//! never an `internal.` one), it takes no `"solo"`, `"armed"`, `"no_chase"`, `"notes_to"` or
//! `"frozen"` (they are refused; `"muted"` stops its automation), and a track on a device with a
//! Notes input still starts with its notes lane. The shape of a track and of its lanes is
//! otherwise unchanged, so a project without such a track differs from its version 33 file in the
//! version line alone, and plays and bounces bit for bit as it did. **Version 34** files have no
//! note tails: from version 35 a song may carry `"tails": true` after its `"next_clip_id"` (a
//! note plays to its own end even where its clip ends, its loop repeats or a later clip takes
//! over; only the note start is held to the audible span, see
//! [`crate::song::flatten_notes_with`]). It is omitted when off (`false` is refused), and a file
//! without it cuts every note at the end of its clip, loop pass or covering clip as before, so a
//! project written before version 35 plays and bounces bit for bit as it did. A new project has
//! it on. **Version 35** files have no held or static automation lanes: from version 36 an
//! automation lane may carry `"muted": true` (the lane drives nothing and its param keeps the
//! value it has; `false` is the default and is refused) and `"static": value` (the value of the
//! param's range the lane gives wherever no clip is audible: before the first clip, between clips
//! and after the last one, and for the whole song when it has no clip; see
//! [`crate::song::flatten_automation`]) after its `"folded"`; the value is clamped into the
//! param's range on load. Both are omitted when unset, and `"muted"` stays an unknown field on
//! audio lanes (notes lanes take it from version 30), so a project without them differs from its
//! version 35 file in the version line alone, and plays and bounces bit for bit as it did. From
//! version 36 a device may carry `"patch"` after its `"name"` (the name of the patch it last took
//! its sound from, trimmed, 1 to 64 characters, without control characters; display only),
//! omitted when empty (`""` is refused), so a project whose devices have none differs from its
//! version 35 file in the version line alone, and plays and bounces bit for bit as it did.
//! From version 37 a MIDI Out device (`atomik.midi-out`) may carry
//! `"midi_out": { "port": name }` after its `"plugin"` position (the output port it sends to:
//! trimmed, 1 to 128 characters, without control characters), omitted while the device uses the
//! fallback port of the app settings; the field is refused on any other device type and in a
//! version 36 file, so a project without a MIDI Out device differs from its version 36 file in the
//! version line alone, and plays and bounces bit for bit as it did.
//! From version 38 the root may carry `"info"` after `"macros"` (see [`crate::SongInfo`]):
//! `{"title"?, "author"?, "email"?, "url"?, "notes"?}`, each a string within its limit (120, 120,
//! 254, 500 and 10 000 characters) without control characters (the notes may have new lines and
//! tabs), stored as typed and written only when not empty, the whole object only when something is
//! set. A project without information differs from its version 37 file in the version line
//! alone, and plays and bounces bit for bit as it did.
//! Version 40 adds the root `"tune_cents"` after `"info"` (see [`crate::master_tune`]): the master
//! tune, a number of cents within -100..=100 (a value outside is refused), written only when it is
//! not 0, so a project at 0 differs from the same file without the field in nothing, and plays and
//! bounces bit for bit as it did.
//! Version 41 adds the device field `"mods"` after `"midi_out"` (see [`crate::ModSlot`]): the
//! modulation slots of a device whose type has a matrix, one `{ "slot", "source", "target", "via"? }`
//! object per used slot in ascending slot order (ids are indices into the device's source and
//! target tables), written only when a slot is in use. The amount of a slot is the ordinary param
//! `mod<n>_amount`. A project without slots differs from its version 40 file in the version line
//! alone and plays and bounces bit for bit as it did.
//! Version 41 also adds, under the same version, a note clip's `"param_lanes"` (see
//! [`crate::param_lane`]), a list of `{ "device", "param", "points" }` written after the clip's notes
//! only when the clip has lanes, and the bent automation point `[tick, value, "bend", amount]` with
//! a whole `amount` in `-64..=64` (refused in a controller lane). A file with neither differs from its
//! version 40 file in the version line alone.
//! Version 42 adds, to a container's `"inner"` object, a macro's `"kind": "switch"`, the last eight of
//! sixteen `"macros"` (the list has 8 entries unless one of them is used) and a split's
//! `"pass_bend"`, `"pass_cc"` and `"pass_pressure"` set to `false`; each is written only when set (see
//! [`crate::container_io`]), so a project that uses none of them differs from its version 41 file in
//! the version line alone. A reader of 41 cannot skip them (`BREAKING_VERSIONS`).
//! Version 43 adds a track's live groove (see [`crate::groove`]): `"groove"` names a groove of the song
//! or a built-in one (the file must hold it) and `"groove_strength"` is the percent of it applied
//! (`0..=99`; 100, the usual value, is not written). Both are written only when the track has a groove,
//! so a project without one differs from its version 42 file in the version line alone. A reader of 42
//! would play the track's notes ungrooved, so the fields are not ignorable. Version 43 also adds, under
//! the same version, a note clip's `"programs"` (`[tick, program]`, or `[tick, program, bank MSB, bank LSB]` with `null` for a missing byte) and `"sysex"` (`[tick, "7E 7F 09 01"]`,
//! the hex bytes between `F0` and `F7`), written after the parameter lanes only when the clip has any (see
//! [`crate::midi_data`]); they are ignorable, since nothing plays them. A note clip may also carry its
//! own live groove, `"groove"` (a groove of the song or a built-in one; a clip that names a groove the
//! song lacks loads without one) and `"groove_strength"` (`0..=99`, omitted at 100), written after the
//! clip's `"sysex"` only while set and ignorable (a reader that drops them plays the track's groove). A notes lane may also carry
//! `"solo": true` and `"color": "#rrggbb"` after its `"muted"` (only while set; both ignorable: a reader
//! that drops them plays every lane in the track's colour).
//! Version 44 adds a note track's own controller lanes, `"controllers"` (the same list as a note clip's, in
//! song ticks; see [`crate::controller`]), written before the track's `"lanes"` only when the track has
//! any. They play with the controllers of the clips, so a reader of 43 would play the track without them:
//! the field is not ignorable. Only a note track takes it. A console may also carry `"folder_routes"`
//! (see [`crate::console_folder`]): `[{"folder", "bus", "members"}…]`, at most 64, one per track folder,
//! written only when a folder plays into a bus; `"bus"` is a console bus and `"members"` lists the
//! console channels the route put there. The cables carry the routing, so a reader that drops the field
//! plays the same mix and only forgets which folder feeds the bus: it is ignorable. A route whose folder
//! the song lacks is dropped on load. A VCA group may carry `"bus"` and `"routed"` the same way (see
//! [`crate::console_group_bus`]): the console bus its members play into and the members the route put
//! there; the cables carry the routing, so both are ignorable, and `"routed"` needs a `"bus"` and lists
//! members only. A note clip may also carry `"expression"` after its `"sysex"` (see
//! [`crate::note_expression`]): one `[tick, key, pitch, pressure, timbre]` per note that has per-note
//! expression, `tick` and `key` naming the note, each curve a list of `[ticks after the note start, value]`
//! (pitch in semitones, pressure and timbre `0..=1`). It is written only while the clip has some, for notes
//! the clip still has, and it is ignorable: a reader that drops it plays the notes without the expression.
//! A note clip may also carry `"tab"` after its `"expression"` (see [`crate::tab_data`]): the instrument, its
//! tuning and capo, one entry per note that has a position or techniques, chord diagrams and lyrics. It is
//! written only while the clip has tab data, entries of notes the clip no longer has are left out, and it is
//! ignorable: a reader that drops it plays the notes (the techniques are already rendered into the notes and
//! their expression). A song may carry `"sheets"` (see [`crate::chord_sheets`]), its chord sheets, written
//! only when it has some and ignorable too; both are in `tab_json.rs` and are rows of format 45, not a bump.
//! A song may also carry the clip launcher, `"launcher"` (see [`crate::launcher`]), after its `"groups"`:
//! scenes, slots and the launch quantize, written only when it holds something and ignorable (a reader
//! that drops it opens the song with its arrangement and no launcher). A slot is a note clip of a note
//! track; its `"row"` is a scene index, and a slot of a device without a track is not written.
//! The song may also carry its harmony (see [`crate::harmony`]) in four optional fields, `"key"`,
//! `"key_changes"`, `"chords"` and `"scales"` (named scales for the CV Quantizers, see
//! [`crate::harmony::SongScale`]), written only when set and ignorable (a reader that drops them opens the
//! song without a key or a chord lane). Chords are sorted by tick and never overlap.
//! An audio clip may also carry `"pitch_edits"` after its `"warp"` (see [`crate::pitch_edit`]): one
//! `[src_start, src_end, cents, drift, vibrato_keep]` per edited note, in asset frames, sorted and
//! disjoint. It is written only while the clip has some and it is ignorable: a reader that drops it
//! plays the clip as it was recorded.
//! Version 46 adds the console field `"locked"` (see [`crate::console_lock`]): the keys of the locked channels,
//! buses and master, sorted, written only when a strip is locked and ignorable (a reader that drops it opens the
//! mix unlocked, which plays and bounces the same). A project without a lock differs from its version 45 file in
//! the version line and the `"ignorable"` list alone.
//! Version 47 adds the root `"ara"` object and an audio clip's `"ara"` (see [`crate::ara`] and the module `ara_io`): the plugin
//! sessions and the ARA edits clips point at, with the saved render of each edit. Neither is ignorable (a reader that
//! dropped them would play the clips without their edits and save the project without them): a project that uses them
//! is written without `"compat"`, so an older version refuses it, and a project that does not differs from its
//! version 46 file in the version line alone.
//! Version 48 adds the plugin object's `"state_file"` (see [`crate::plugin_state_file`]): a plugin state above 1 MiB is a
//! file of the bundle's `PluginState/` folder named by its SHA-256, and the object holds `{"hash", "bytes"}` in place of
//! `"state"` (a state up to 1 MiB stays inline). A state may be as large as 2 GiB. The field is not ignorable (a reader
//! that dropped it would load the plugin without its state and save the project that way): a project that uses it is
//! written with `"compat"` 48, so an older version refuses it, and a project that does not differs from its version 47
//! file in the version line alone.
//! Version 49 adds the automation clip field `"pattern_offset"` (see [`crate::song::Clip::pattern_offset`]): the steps a clip of a
//! `pattern` lane (a step sequencer's, a CV sequencer's or a drum generator's) rotates the pattern by, `1..=63`, written only while
//! it is not zero. The field is not ignorable (a reader that dropped it would play the patterns from their first step):
//! a project that uses it is written with `"compat": 49`, so an older version refuses it (it needs a reader of
//! version 49 or later), and a project that does not differs from its version 48 file in the version line alone.
//! Version 49 also covers the audio interface's channel count: `"input_channels"` and `"output_channels"` may go up to 64 (32 before),
//! and a project with more than 32 channels in either direction is written with `"compat": 49` too, so an older version refuses it
//! (it needs a reader of version 49 or later) instead of failing on a channel index; a project with 32 or fewer keeps the compat
//! it has without it.
//! Version 50 adds the project rates 88200 and 192000 Hz (`"sample_rate"` was 44100, 48000 or 96000) and the root fields
//! `"disabled_inputs"` and `"disabled_outputs"`: the audio interface channels that are switched off, each a list of channel
//! numbers (`1..=64`, ascending, each once) written only while it is not empty. Neither is ignorable (a reader that dropped
//! them would play the channels the project switched off, or refuse the rate): a project at one of the new rates or with a
//! channel off is written with `"compat": 50`, so an older version refuses it (it needs a reader of version 50 or later),
//! and any other project differs from its version 49 file in the version line alone (a project that uses a pattern offset
//! or more than 32 channels says `"compat": 49`, so a version 49 opens it).
//! Version 51 adds three things to the song, none of them ignorable (a reader that dropped them would play the lanes
//! without them and save the project that way): a track's `"lane_split"` (`{"by": "key" | "velocity", "point": 1..=127}`,
//! the rule that shares a take between two armed note lanes, see [`crate::lane_split`]; note tracks only), a note lane's
//! `"groove"` and `"groove_strength"` (read as a track's: the live groove every clip of the lane plays unless the clip
//! names one of its own, see [`crate::song::Lane::groove`]), and stacked audio lanes: an audio track may have one to 64
//! `"audio"` lanes that play together (a single lane before), and an audio lane may carry `"name"`, `"muted"`, `"solo"` and
//! `"color"` as a notes lane does. A project that uses any of them is written with `"compat": 51`, so an older version
//! refuses it (it needs a reader of version 51 or later), and any other project differs from its version 50 file in the
//! version line alone (a project at 88.2 or 192 kHz or with a channel off says `"compat": 50`, as before).
//! Version 52 adds two things, neither ignorable: a mixer group inside another group (a VCA group's `"parent"`, the id of
//! the group above it, at most 8 levels and no loop, see [`crate::console_vca`]; the levels, mutes and solos of the
//! groups above count for the members) and more than 64 mixer snapshots (up to 256; the ids already went to 9999). A
//! project that uses either is written with `"compat": 52`, so an older version refuses it (it needs a reader of version
//! 52 or later) instead of playing the groups flat or failing on the snapshot count, and any other project differs from
//! its version 51 file in the version line alone (a project that uses a feature of version 51 says `"compat": 51`).
//! Version 53 adds the device field `"skin"` after `"color"` (see [`crate::RackDevice::skin`]): the id of the skin the
//! device's front panel is drawn with, 1 to 32 characters, written only when the device has one; an id this version does
//! not know is kept. It plays nothing, but it cannot be listed as ignorable (a device may sit inside a container), so a
//! project with a skin is written with `"compat": 53` and any other project differs from its version 52 file in the
//! version line alone (a project that uses a feature of version 52 says `"compat": 52`).
//! Saving always writes version 53, with `"compat": 44` and the `"ignorable"` list (see [`schema`]) when the project has no ARA data, no state file, no pattern offset, no more than 32 interface channels, no 88.2 or 192 kHz rate, no channel switched off, none of the lane features of version 51, none of the features of version 52 and no skin: a reader of 44 opens the file and drops the launcher, the per-note expression, the tab data, the sheets, the song harmony and the pitch edits, one warning each.

use crate::console::{
    BUS_TYPE, CHANNEL_TYPE, Console, ConsoleBus, ConsoleChannel, FX_SLOTS, MASTER_TYPE,
    MAX_BUS_NAME_CHARS, is_console_type,
};
use crate::console::{
    MAX_SNAPSHOT_NAME_CHARS, MAX_SNAPSHOT_NOTE_CHARS, MAX_SNAPSHOTS, MAX_VCA_NAME_CHARS, MAX_VCAS,
    MixerSnapshot, MixerState, SnapshotVca, VcaGroup,
};
use crate::console_folder::{FolderRoute, MAX_FOLDER_ROUTES};
use crate::controller::{ControllerKind, ControllerLane, check_lanes};
use crate::curves::{CURVE_VALUE_MAX, CurveDoc, CurvePatternDoc, CurveStepDoc};
use crate::drums::{DrumDoc, DrumLaneDoc, DrumPatternDoc, DrumStepDoc};
use crate::freeze::Frozen;
use crate::groove::{GROOVE_STRENGTH_MAX, Groove, GrooveSlot, MAX_GROOVES, builtin_groove};
use crate::lane_split::{LaneSplit, SplitBy};
use crate::organise::{
    MAX_GROUP_DEPTH, MAX_GROUPS, MAX_TRACK_COMMENT, Organisation, TrackGroup, comment_ok,
    group_name_ok,
};
use crate::param_lane::{ParamLane, check_param_shape};
use crate::patch::{
    DeviceFormat, JsonPath, array, describe, f32_text, f64_text, json_str, load_rack, number,
    parse_color, string, uint, write_devices_and_cables,
};
use crate::song::{
    AUDIO_GAIN_DB_MAX, AUDIO_GAIN_DB_MIN, AudioClipContent, AutomationPoint, Clip, ClipContent,
    ClipId, Curve, FadeCurve, GainPoint, Lane, LaneKind, MAX_AUDIO_FRAMES, MAX_GAIN_POINTS,
    MAX_LOOP_REPEATS, MAX_MARKER_NAME, MAX_TRACK_HEIGHT, MIN_TRACK_HEIGHT, Marker, MeterEvent,
    Note, RangeMarker, Song, StepGrid, StepResolution, TempoEvent, Track, TrackGroove,
};
use crate::song::{MAX_LANE_NAME_CHARS, MAX_NOTE_LANES, MAX_TICK};
use crate::song_cmd::{
    check_end, check_loop, check_meter, check_meter_map, check_note, has_notes_input,
    is_audio_track_type, length_ok, name_ok, tick_ok,
};
use crate::steps::{
    MAX_CV_PATTERNS, MAX_DRUM_PATTERNS, MAX_NAME_CHARS, MAX_STEPS, PatternDoc, SeqResolution,
    StepDoc, StepSeqDoc,
};
use crate::takes::{CompSegment, TakeGroup, check_comp};
use crate::takes_cmd::MAX_TAKES;
use crate::theory::{Scale, ScaleKind};
use crate::warp::{
    MAX_WARP_MARKERS, WARP_FORMANT_MAX_CENTS, WARP_TRANSPOSE_MAX_CENTS, WarpMarker, WarpMode,
    WarpSettings,
};
use crate::{AssetMeta, ZoneDoc, is_valid_asset_hash};
use crate::{DeviceKey, ModelError, PATCH_FORMAT, RackDoc, TEMPO_MAX, TEMPO_MIN, WriteMode, rules};
use atomik_core::{VCA_MAX_DB, VCA_MIN_DB};
use atomik_device_sdk::{DRUM_LANES, DrumRole, MAX_FLAM, MAX_RATCHET, Registry};
use atomik_device_sdk::{LoopMode, TriggerMode};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::sync::Arc;

mod ara_io;
mod read_clip;
mod read_console;
mod read_devices;
mod read_harmony;
mod read_launcher;
mod read_legacy;
mod read_song;
mod read_track;
pub(crate) mod schema;
mod snippet;
mod tab_json;
mod write;
mod write_clip;
mod write_console;
mod write_devices;
mod write_harmony;
mod write_launcher;

use read_clip::*;
use read_console::*;
use read_devices::*;
use read_legacy::*;
use read_song::*;
use read_track::*;
use schema::Obj;
use write_clip::*;
use write_console::*;

pub(crate) use read_clip::{
    clip_span, load_clip_meta, load_controllers, load_grid, load_notes, load_scale,
};
pub(crate) use read_devices::{load_curves, load_drums, load_steps, load_zones};
pub use snippet::{
    clips_from_text, clips_to_text, devices_from_text, devices_to_text, notes_from_text,
    notes_to_text, points_from_text, points_to_text,
};
pub(crate) use write::save;
pub(crate) use write_clip::{clip_meta_text, write_note_clip_tail};
pub(crate) use write_devices::{write_curves, write_drums, write_steps, write_zones};

/// The `format` tag of a project file.
pub const PROJECT_FORMAT: &str = "atomik-project";
/// The project format version [`crate::save_project`] writes. [`crate::load_project`] reads
/// it and versions 1 (no console section; migrated on load), 2 (no inputs, pool or audio) and
/// 3 (no zones), 4 (no grids), 5 (no zone reverse), 6 (no steps), 7 (no containers) and 8 (no
/// plugin devices) and 9 (no note mute) and 10 (no rack columns: one column on load) and 11
/// (no output buses) and 12 (no tempo ramps or meter changes) and 13 (no markers) and 14 (no
/// track heights) and 15 (no clip scales) and 21 (no track organisation) and 22 (no audio
/// editing) and 23 (no warp) and 24 (no frozen tracks) and 25 (no VCA groups) and 26 (no mixer
/// snapshots) and 27 (no MIDI mappings) and 28 (no macros) and 29 (one note lane per track) and
/// 30 (no player stacks) and 31 (no CV sequencer curves) and 32 (no drum generator patterns) and
/// 34 (no note tails) and 35 (no lane holds) and 36 (no MIDI Out port) and 37 (no song
/// information) and 39 (no send follow, no parallel channels) and 40 (no master tune) and 41 (no
/// modulation slots) and 42 (no CV inputs, macro kinds or split pass flags on containers) and 43
/// (no live track grooves) and 44 (no controller lanes outside note clips) and 46 (no ARA edits) and
/// 47 (no plugin state files) and 48 (no pattern offsets) and 52 (no device skins).
pub const PROJECT_VERSION: u32 = 53;

fn int(v: &Value, path: &JsonPath) -> Result<i64, ModelError> {
    v.as_i64()
        .ok_or_else(|| path.error(format!("expected an integer, found {v}")))
}

fn boolean(v: &Value, path: &JsonPath) -> Result<bool, ModelError> {
    v.as_bool()
        .ok_or_else(|| path.error(format!("expected a boolean, found {}", describe(v))))
}

/// An optional boolean field (default `false`).
pub(crate) fn flag(
    obj: &serde_json::Map<String, Value>,
    path: &JsonPath,
    name: &str,
) -> Result<bool, ModelError> {
    obj.get(name)
        .map_or(Ok(false), |v| boolean(v, &path.field(name)))
}

/// A tick in `0..=MAX_TICK`.
fn tick(v: &Value, path: &JsonPath) -> Result<i64, ModelError> {
    let t = int(v, path)?;
    if !tick_ok(t) {
        return Err(path.error(format!("{t} is outside 0..={}", crate::song::MAX_TICK)));
    }
    Ok(t)
}

/// A length in `1..=MAX_TICK`.
fn length(v: &Value, path: &JsonPath) -> Result<i64, ModelError> {
    let t = int(v, path)?;
    if !length_ok(t) {
        return Err(path.error(format!(
            "{t} must be greater than 0 and at most {}",
            crate::song::MAX_TICK
        )));
    }
    Ok(t)
}

/// A fixed-size JSON array (a note or point tuple).
fn tuple<'v>(
    v: &'v Value,
    path: &JsonPath,
    n: usize,
    shape: &str,
) -> Result<&'v [Value], ModelError> {
    match v.as_array() {
        Some(a) if a.len() == n => Ok(a),
        _ => Err(path.error(format!("expected {shape}, found {v}"))),
    }
}

/// A note's elements: `[tick, length, key, velocity]`, plus the mute flag from version 10 on.
fn note_tuple<'v>(v: &'v Value, path: &JsonPath, version: u64) -> Result<&'v [Value], ModelError> {
    let note_mute = version >= 10;
    match v.as_array() {
        Some(a) if a.len() == 4 || (note_mute && a.len() == 5) => Ok(a),
        Some(a) if a.len() == 5 => Err(path.error(format!(
            "a note with a mute flag needs project version 10 or later, but this file is version {version}"
        ))),
        _ if note_mute => Err(path.error(format!(
            "expected a note [tick, length, key, velocity] or [tick, length, key, velocity, muted], found {v}"
        ))),
        _ => Err(path.error(format!(
            "expected a note [tick, length, key, velocity], found {v}"
        ))),
    }
}

/// Loads a project, or a patch v1/v2 as a song-less project.
pub(crate) fn load(json: &str, registry: &Registry) -> Result<RackDoc, ModelError> {
    load_with_warnings(json, registry).map(|(doc, _)| doc)
}

/// [`load`] and the load warnings (see [`crate::load_project_with_warnings`]).
pub(crate) fn load_with_warnings(
    json: &str,
    registry: &Registry,
) -> Result<(RackDoc, Vec<String>), ModelError> {
    let root = JsonPath::default();
    let mut value: Value =
        serde_json::from_str(json).map_err(|e| root.error(format!("invalid JSON: {e}")))?;
    let mut warnings = Vec::new();
    // A file from a newer build that says an older reader may skip its additions.
    if schema::admit_newer(&mut value, &mut warnings)? {
        let doc = load_value(&value, registry, &mut warnings)?;
        return Ok((doc, warnings));
    }
    // A file older than version 8 may use `boundary` as a device key; it is reserved now.
    let old = value
        .get("version")
        .and_then(Value::as_u64)
        .is_some_and(|v| v < 8);
    if old && rename_boundary(&mut value, &mut warnings) {
        let doc = if value.get("format").and_then(Value::as_str) == Some(PATCH_FORMAT) {
            crate::patch::load_value(&value, registry)?
        } else {
            load_value(&value, registry, &mut warnings)?
        };
        return Ok((doc, warnings));
    }
    let doc = load_value(&value, registry, &mut warnings)?;
    Ok((doc, warnings))
}

fn load_value(
    value: &Value,
    registry: &Registry,
    warnings: &mut Vec<String>,
) -> Result<RackDoc, ModelError> {
    let root = JsonPath::default();
    let obj = value
        .as_object()
        .ok_or_else(|| root.error(format!("expected an object, found {}", describe(value))))?;
    let null = Value::Null;
    let format_path = root.field("format");
    let format = string(obj.get("format").unwrap_or(&null), &format_path)?;
    if format == PATCH_FORMAT {
        return crate::patch::load_value(value, registry);
    }
    if format != PROJECT_FORMAT {
        return Err(format_path.error(format!(
            "expected \"{PROJECT_FORMAT}\" (or a patch, \"{PATCH_FORMAT}\"), found {format:?}"
        )));
    }
    let version_path = root.field("version");
    let version = uint(obj.get("version").unwrap_or(&null), &version_path, u64::MAX)?;
    if !(1..=u64::from(PROJECT_VERSION)).contains(&version) {
        return Err(version_path.error(format!(
            "unsupported version {version}; this reader reads versions 1 to {PROJECT_VERSION}"
        )));
    }
    schema::object(value, &root, Obj::Root, version)?;
    let fmt = DeviceFormat {
        fields: schema::fields(Obj::Device, version),
        zone_version: version,
    };
    // A plugin the registry does not know is built from its saved layout; the loader
    // reads with a copy of the registry that has these stand-in types.
    let stand_ins = if version >= 9 {
        crate::plugin_io::stand_in_registry(
            obj.get("devices").unwrap_or(&null),
            &root.field("devices"),
            registry,
        )?
    } else {
        None
    };
    // The plugins of the effects a snapshot kept get their stand-ins too (the project keeps what it
    // cannot play), best effort: a layout that cannot be read only drops that snapshot's states.
    let kept = read_console::kept_plugin_stubs(obj.get("console"));
    let more = if kept.is_empty() {
        None
    } else {
        let base = stand_ins.as_ref().unwrap_or(registry);
        crate::plugin_io::stand_in_registry(&Value::Array(kept), &root.field("console"), base)
            .ok()
            .flatten()
    };
    let stand_ins = more.or(stand_ins);
    let registry = stand_ins.as_ref().unwrap_or(registry);
    let mut doc = load_rack(obj, &root, fmt, registry)?;
    if let Some(v) = obj.get("rack_columns") {
        let p = root.field("rack_columns");
        let n = uint(v, &p, u64::from(crate::MAX_RACK_COLUMNS))? as u16;
        if n == 0 {
            return Err(p.error(format!("0 is outside 1..={}", crate::MAX_RACK_COLUMNS)));
        }
        doc.columns = n;
    }
    doc.channels_off = atomik_core::ChannelsOff {
        inputs: read_channel_list(obj, &root, "disabled_inputs")?,
        outputs: read_channel_list(obj, &root, "disabled_outputs")?,
    };
    check_device_columns(&doc, &root.field("devices"))?;
    if let Some(assets) = obj.get("assets") {
        doc.assets = load_assets(assets, &root.field("assets"))?;
    }
    if let Some(ara) = obj.get("ara") {
        doc.ara = ara_io::load_ara(ara, &root.field("ara"), &doc)?;
    }
    check_device_zones(&doc, &root.field("devices"), registry)?;
    doc.song = Arc::new(load_song(
        &obj["song"],
        &root.field("song"),
        (&doc, registry),
        version,
        warnings,
    )?);
    if version == 1 {
        return Ok(migrate_v1(doc, registry, warnings));
    }
    doc.console = load_console(
        &obj["console"],
        &root.field("console"),
        &doc,
        version,
        registry,
    )?;
    // A loop cabled by hand through the master's send and return counts as that return.
    for (slot, effect) in crate::console_loop::inferred_returns(&doc) {
        doc.console.returns[slot] = Some(effect);
    }
    drop_stale_follows(&mut doc);
    check_vca_lanes(&doc, &root.field("song").field("tracks"))?;
    if let Some(maps) = obj.get("midi_maps") {
        doc.midi_maps = crate::midi_map_io::load_midi_maps(maps, &root.field("midi_maps"))?;
    }
    if let Some(macros) = obj.get("macros") {
        doc.macros = crate::macros_io::load_macros(macros, &root.field("macros"))?;
    }
    if let Some(info) = obj.get("info") {
        doc.info = crate::song_info::load_info(info, &root.field("info"))?;
    }
    if let Some(tune) = obj.get("tune_cents") {
        doc.tune_cents = crate::master_tune::load_tune(tune, &root.field("tune_cents"))?;
    }
    if let Some(sort) = obj.get("rack_sort") {
        doc.sort_mode = crate::rack_groups::load_sort(sort, &root.field("rack_sort"))?;
    }
    if let Some(refs) = obj.get("references") {
        doc.references = crate::references::load_references(refs, &root.field("references"))?;
    }
    if let Some(target) = obj.get("delivery") {
        doc.delivery = Some(crate::delivery::load_delivery(
            target,
            &root.field("delivery"),
        )?);
    }
    if let Some(film) = obj.get("video") {
        doc.video = Some(crate::video::load_video(film, &root.field("video"))?);
    }
    if let Some(camera) = obj.get("camera") {
        doc.camera = Some(crate::camera_override::load_camera(
            camera,
            &root.field("camera"),
        )?);
    }
    if let Some(keys) = obj.get("inserts_folded") {
        doc.folded_inserts = crate::meter_view::load_folds(keys, &root.field("inserts_folded"))?;
    }
    if let Some(rows) = obj.get("spectrum_curves") {
        doc.spectrum_curves = crate::meter_view::load_curves(rows, &root.field("spectrum_curves"))?;
    }
    if let Some(map) = obj.get("headphone") {
        crate::headphone::load_all(map, &root.field("headphone"), &mut doc, registry)?;
    }
    check_frozen_tracks(&doc, registry, &root.field("song").field("tracks"))?;
    Ok(doc)
}

/// A VCA group that follows a track folder the song does not have stops following and keeps its
/// members (a hand-edited file; the model never writes one).
fn drop_stale_follows(doc: &mut RackDoc) {
    let gone: Vec<usize> = doc
        .console
        .vcas
        .iter()
        .enumerate()
        .filter(|(_, g)| {
            g.follows
                .is_some_and(|f| doc.song.group_tracks(f).is_empty())
        })
        .map(|(i, _)| i)
        .collect();
    for i in gone {
        doc.console.vcas[i].follows = None;
    }
    // A folder route whose folder is gone is forgotten; the routing cables stay.
    let song = doc.song.clone();
    doc.console
        .folder_routes
        .retain(|r| !song.group_tracks(r.folder).is_empty());
}

/// A lane of a VCA group (`vca.<id>`, `.mute`, `.solo`) needs the group and the master's track.
fn check_vca_lanes(doc: &RackDoc, path: &JsonPath) -> Result<(), ModelError> {
    for (t, track) in doc.song.tracks.iter().enumerate() {
        for lane in &track.lanes {
            let LaneKind::Automation(key) = &lane.kind else {
                continue;
            };
            let Some((id, _)) = crate::console_vca::vca_lane_parts(key) else {
                continue;
            };
            if doc.console.vca(id).is_none() || doc.console.master.as_ref() != Some(&track.device) {
                return Err(path.index(t).error(format!(
                    "the group lane {key:?} needs VCA group {id} and the master"
                )));
            }
        }
    }
    Ok(())
}

/// Reads a root list of switched-off interface channels (`"disabled_inputs"` or
/// `"disabled_outputs"`, version 50): channel numbers from 1 to 64, each once, in ascending
/// order. A missing field switches nothing off.
fn read_channel_list(
    obj: &serde_json::Map<String, Value>,
    root: &JsonPath,
    name: &str,
) -> Result<u64, ModelError> {
    let Some(v) = obj.get(name) else {
        return Ok(0);
    };
    let p = root.field(name);
    let mut mask = 0u64;
    let mut last = 0u64;
    for (i, item) in array(v, &p)?.iter().enumerate() {
        let ip = p.index(i);
        let n = uint(item, &ip, u64::from(atomik_core::MAX_INTERFACE_CHANNELS))?;
        if n == 0 {
            return Err(ip.error(format!(
                "channel 0 does not exist; channels count from 1 to {}",
                atomik_core::MAX_INTERFACE_CHANNELS
            )));
        }
        if n <= last {
            return Err(ip.error(format!(
                "channel {n} is out of order or listed twice; list the channels in ascending order"
            )));
        }
        last = n;
        mask = atomik_core::ChannelsOff::with(mask, n as u16, true);
    }
    Ok(mask)
}

/// A device's column must exist and the list must be sorted by column.
fn check_device_columns(doc: &RackDoc, path: &JsonPath) -> Result<(), ModelError> {
    let mut last = 0;
    for (i, d) in doc.devices.iter().enumerate() {
        let p = path.index(i).field("column");
        if d.column >= doc.columns {
            return Err(p.error(format!(
                "column {} does not exist (rack_columns is {})",
                d.column, doc.columns
            )));
        }
        if d.column < last {
            return Err(p.error(format!(
                "devices must be sorted by column; column {} follows column {last}",
                d.column
            )));
        }
        last = d.column;
    }
    Ok(())
}
