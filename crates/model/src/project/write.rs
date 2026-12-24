//! Writing a project: the root, the asset pool and the song.

use super::*;

/// Writes a project. Field, device, track, lane and clip order are fixed, so the output is
/// deterministic and canonical.
pub(crate) fn save(doc: &RackDoc) -> String {
    let mut out = String::new();
    let w = &mut out;
    // Writing to a String cannot fail.
    let _ = writeln!(w, "{{");
    let _ = writeln!(w, "  \"format\": {},", json_str(PROJECT_FORMAT));
    let _ = writeln!(w, "  \"version\": {PROJECT_VERSION},");
    // A format whose newest change an older reader can skip says so (see `schema`); today none
    // is, so no file carries these.
    // A project that uses ARA edits (format 47) or a plugin state stored as a file (format 48)
    // can be read by this version only. One that uses a pattern offset or more than 32 interface
    // channels (format 49) needs a reader of 49, and one at 88.2 or 192 kHz or with an interface
    // channel switched off (format 50) a reader of 50: an older reader would drop them, play
    // them wrongly or fail on a channel index. One that uses a saved lane split, a lane groove
    // or stacked audio lanes (format 51) needs a reader of 51, and one with a group inside a
    // group or more than 64 mixer snapshots (format 52) a reader of 52, and one with a device
    // skin (format 53) a reader of 53: an older reader would lose it on the next save.
    let needs_53 = uses_skin(doc);
    let needs_52 = uses_format_52(doc);
    let needs_51 = uses_format_51(doc);
    let needs_50 = uses_high_rate(doc) || !doc.channels_off.is_none();
    let needs_49 = uses_pattern_offset(doc) || uses_wide_interface(doc);
    let compat = if needs_53 || doc.ara.has_data() || doc.uses_state_files() {
        PROJECT_VERSION
    } else if needs_52 {
        52
    } else if needs_51 {
        51
    } else if needs_50 {
        50
    } else if needs_49 {
        49
    } else {
        schema::compat_version(schema::SPECS, PROJECT_VERSION)
    };
    if compat < PROJECT_VERSION {
        let _ = writeln!(w, "  \"compat\": {compat},");
        let ignorable = schema::ignorable_paths(schema::SPECS, compat, PROJECT_VERSION);
        if !ignorable.is_empty() {
            let rows: Vec<String> = ignorable
                .iter()
                .map(|(name, since)| format!("    {}: {since}", json_str(name)))
                .collect();
            let _ = writeln!(w, "  \"ignorable\": {{\n{}\n  }},", rows.join(",\n"));
        }
    } else if needs_53 {
        // Said outright, so a reader before 53 answers "needs a reader of version 53 or later".
        let _ = writeln!(w, "  \"compat\": {PROJECT_VERSION},");
    }
    let _ = writeln!(w, "  \"sample_rate\": {},", doc.sample_rate);
    let _ = writeln!(w, "  \"tempo_bpm\": {},", f64_text(doc.tempo_bpm));
    let _ = writeln!(w, "  \"seed\": {},", doc.seed);
    let _ = writeln!(w, "  \"output_channels\": {},", doc.output_channels);
    let _ = writeln!(w, "  \"input_channels\": {},", doc.input_channels);
    // Optional (format 50): written only while a channel is off.
    for (name, mask) in [
        ("disabled_inputs", doc.channels_off.inputs),
        ("disabled_outputs", doc.channels_off.outputs),
    ] {
        if mask != 0 {
            let list: Vec<String> = atomik_core::ChannelsOff::list(mask)
                .iter()
                .map(u16::to_string)
                .collect();
            let _ = writeln!(w, "  \"{name}\": [{}],", list.join(", "));
        }
    }
    // Optional, like the device `column`: a single-column rack (the default) writes neither.
    if doc.columns != 1 {
        let _ = writeln!(w, "  \"rack_columns\": {},", doc.columns);
    }
    write_devices_and_cables(w, doc, true);
    let _ = writeln!(w, ",");
    write_console(w, &doc.console);
    crate::midi_map_io::write_midi_maps(w, &doc.midi_maps);
    crate::macros_io::write_macros(w, &doc.macros);
    crate::song_info::write_info(w, &doc.info);
    crate::master_tune::write_tune(w, doc.tune_cents);
    crate::rack_groups::write_sort(w, doc.sort_mode);
    crate::references::write_references(w, &doc.references);
    crate::delivery::write_delivery(w, &doc.delivery);
    crate::video::write_video(w, &doc.video);
    crate::camera_override::write_camera(w, &doc.camera);
    crate::meter_view::write_folds(w, doc);
    crate::meter_view::write_curves(w, doc);
    crate::headphone::write_all(w, doc);
    write_assets(w, &doc.assets);
    super::ara_io::write_ara(w, &doc.ara);
    write_song(w, &doc.song);
    let _ = writeln!(w, "}}");
    out
}

pub(super) fn write_assets(w: &mut String, assets: &BTreeMap<String, AssetMeta>) {
    let _ = write!(w, "  \"assets\": {{");
    for (i, (hash, m)) in assets.iter().enumerate() {
        let sep = if i == 0 { "" } else { "," };
        let _ = write!(
            w,
            "{sep}\n    {}: {{\"channels\": {}, \"sample_rate\": {}, \"frames\": {}, \"name\": {}}}",
            json_str(hash),
            m.channels,
            m.sample_rate,
            m.frames,
            json_str(&m.original_name)
        );
    }
    let _ = writeln!(w, "{}}},", if assets.is_empty() { "" } else { "\n  " });
}

pub(super) fn write_song(w: &mut String, song: &Song) {
    let org = song.normalised_org();
    let _ = writeln!(w, "  \"song\": {{");
    let _ = write!(w, "    \"tempo\": ");
    list(
        w,
        "    ",
        song.tempo.iter().map(|e| {
            let ramp = if e.ramp { ", \"ramp\": true" } else { "" };
            format!(
                "{{\"tick\": {}, \"bpm\": {}{ramp}}}",
                e.tick,
                f64_text(e.bpm)
            )
        }),
    );
    let _ = writeln!(w, ",");
    let _ = write!(w, "    \"meter\": ");
    list(
        w,
        "    ",
        song.meter.iter().map(|e| {
            format!(
                "{{\"bar\": {}, \"num\": {}, \"den\": {}}}",
                e.bar, e.num, e.den
            )
        }),
    );
    let _ = writeln!(w, ",");
    let _ = writeln!(
        w,
        "    \"loop\": {{\"start\": {}, \"end\": {}, \"enabled\": {}}},",
        song.loop_range.0, song.loop_range.1, song.loop_enabled
    );
    let _ = writeln!(w, "    \"end\": {},", song.end);
    let _ = writeln!(w, "    \"next_clip_id\": {},", song.next_clip_id);
    if song.tails {
        let _ = writeln!(w, "    \"tails\": true,");
    }
    let color = |c: Option<[u8; 3]>| {
        c.map_or(String::new(), |[r, g, b]| {
            format!(", \"color\": \"#{r:02x}{g:02x}{b:02x}\"")
        })
    };
    if !song.markers.is_empty() {
        let _ = write!(w, "    \"markers\": ");
        list(
            w,
            "    ",
            song.markers.iter().map(|m| {
                format!(
                    "{{\"tick\": {}, \"name\": {}{}}}",
                    m.tick,
                    json_str(&m.name),
                    color(m.color)
                )
            }),
        );
        let _ = writeln!(w, ",");
    }
    if !song.ranges.is_empty() {
        let _ = write!(w, "    \"ranges\": ");
        list(
            w,
            "    ",
            song.ranges.iter().map(|r| {
                format!(
                    "{{\"start\": {}, \"end\": {}, \"name\": {}{}}}",
                    r.start,
                    r.end,
                    json_str(&r.name),
                    color(r.color)
                )
            }),
        );
        let _ = writeln!(w, ",");
    }
    let heights: Vec<String> = song
        .track_heights
        .iter()
        .filter(|(key, _)| song.tracks.iter().any(|t| &t.device == *key))
        .map(|(key, h)| format!("{}: {h}", json_str(&key.0)))
        .collect();
    if !heights.is_empty() {
        let _ = writeln!(w, "    \"track_heights\": {{{}}},", heights.join(", "));
    }
    if !song.grooves.is_empty() {
        let _ = write!(w, "    \"grooves\": ");
        list(
            w,
            "    ",
            song.grooves.iter().map(|g| {
                let step = match g.step {
                    StepResolution::Eighth => "eighth",
                    StepResolution::Sixteenth => "sixteenth",
                    StepResolution::ThirtySecond => "thirty_second",
                };
                let slots: Vec<String> = g
                    .slots
                    .iter()
                    .map(|s| format!("[{}, {}]", f32_text(s.offset), f32_text(s.velocity)))
                    .collect();
                format!(
                    "{{\"name\": {}, \"step\": \"{step}\", \"slots\": [{}]}}",
                    json_str(&g.name),
                    slots.join(", ")
                )
            }),
        );
        let _ = writeln!(w, ",");
    }
    if !org.groups.is_empty() {
        let _ = write!(w, "    \"groups\": ");
        list(
            w,
            "    ",
            org.groups.iter().map(|g| {
                let parent = g
                    .parent
                    .map_or(String::new(), |p| format!(", \"parent\": {p}"));
                let collapsed = if g.collapsed {
                    ", \"collapsed\": true"
                } else {
                    ""
                };
                let flags = format!(
                    "{}{}",
                    if g.muted { ", \"muted\": true" } else { "" },
                    if g.solo { ", \"solo\": true" } else { "" }
                );
                format!(
                    "{{\"id\": {}, \"name\": {}{parent}{collapsed}{}{flags}}}",
                    g.id,
                    json_str(&g.name),
                    color(g.color)
                )
            }),
        );
        let _ = writeln!(w, ",");
    }
    write_harmony::write_harmony(w, song);
    write_launcher::write_launcher(w, song);
    tab_json::write_sheets(w, song);
    let _ = write!(w, "    \"tracks\": [");
    for (i, t) in song.tracks.iter().enumerate() {
        let sep = if i == 0 { "" } else { "," };
        let _ = write!(
            w,
            "{sep}\n      {{\n        \"device\": {}, \"muted\": {}, \"solo\": {}, \"armed\": {},{}{}{}{}{}{}{}{}{}{}\n        \"lanes\": [",
            json_str(&t.device.0),
            t.muted,
            t.solo,
            t.armed,
            if t.chase { "" } else { " \"no_chase\": true," },
            if t.direct_record {
                " \"direct_record\": true,"
            } else {
                ""
            },
            t.groove.as_ref().map_or(String::new(), |g| {
                let strength = if g.strength == GROOVE_STRENGTH_MAX {
                    String::new()
                } else {
                    format!(" \"groove_strength\": {},", g.strength)
                };
                format!(" \"groove\": {},{strength}", json_str(&g.name))
            }),
            t.lane_split.map_or(String::new(), |s| format!(
                " \"lane_split\": {{\"by\": \"{}\", \"point\": {}}},",
                match s.by {
                    crate::SplitBy::Key => "key",
                    crate::SplitBy::Velocity => "velocity",
                },
                s.point
            )),
            t.notes_to
                .as_ref()
                .filter(|k| **k != t.device)
                .map_or(String::new(), |k| format!(
                    " \"notes_to\": {},",
                    json_str(&k.0)
                )),
            org.members
                .get(&t.device)
                .map_or(String::new(), |g| format!(" \"group\": {g},")),
            org.colors
                .get(&t.device)
                .map_or(String::new(), |[r, g, b]| {
                    format!(" \"color\": \"#{r:02x}{g:02x}{b:02x}\",")
                }),
            org.comments
                .get(&t.device)
                .map_or(String::new(), |c| format!(" \"comment\": {},", json_str(c))),
            t.frozen.as_ref().map_or(String::new(), |f| {
                let effects = if f.effects.is_empty() {
                    String::new()
                } else {
                    let keys: Vec<String> = f.effects.iter().map(|k| json_str(&k.0)).collect();
                    format!(" \"effects\": [{}],", keys.join(", "))
                };
                let strip = if f.strip { " \"strip\": true," } else { "" };
                format!(
                    " \"frozen\": {{\"start\": {}, \"length\": {},{effects}{strip} \"audio\": {}}},",
                    f.start,
                    f.length,
                    audio_json(&f.audio)
                )
            }),
            if t.controllers.is_empty() {
                String::new()
            } else {
                let mut text = String::from(
                    "
        \"controllers\": ",
                );
                write_controller_lanes(&mut text, &t.controllers, "        ");
                text.push(',');
                text
            }
        );
        for (j, lane) in t.lanes.iter().enumerate() {
            let sep = if j == 0 { "" } else { "," };
            // The optional fields of a note or audio lane (an audio lane's are format 51).
            let stack_fields = || {
                let name = lane
                    .name
                    .as_ref()
                    .map_or(String::new(), |n| format!(", \"name\": {}", json_str(n)));
                let muted = if lane.muted { ", \"muted\": true" } else { "" };
                let solo = if lane.solo { ", \"solo\": true" } else { "" };
                let color = lane.color.map_or(String::new(), |[r, g, b]| {
                    format!(", \"color\": \"#{r:02x}{g:02x}{b:02x}\"")
                });
                format!("{name}{muted}{solo}{color}")
            };
            let kind = match &lane.kind {
                LaneKind::Notes => {
                    let groove = lane.groove.as_ref().map_or(String::new(), |g| {
                        let strength = if g.strength == GROOVE_STRENGTH_MAX {
                            String::new()
                        } else {
                            format!(", \"groove_strength\": {}", g.strength)
                        };
                        format!(", \"groove\": {}{strength}", json_str(&g.name))
                    });
                    format!("\"kind\": \"notes\"{}{groove}", stack_fields())
                }
                LaneKind::Audio => format!("\"kind\": \"audio\"{}", stack_fields()),
                LaneKind::Automation(p) => {
                    let write = match song.write_mode(&t.device, p) {
                        WriteMode::Touch => String::new(),
                        mode => format!(", \"write\": \"{}\"", mode.name()),
                    };
                    let write = if org.folded_lanes.contains(&(t.device.clone(), p.clone())) {
                        format!("{write}, \"folded\": true")
                    } else {
                        write
                    };
                    let write = if lane.muted {
                        format!("{write}, \"muted\": true")
                    } else {
                        write
                    };
                    let write = match lane.static_value {
                        Some(v) => format!("{write}, \"static\": {}", f32_text(v)),
                        None => write,
                    };
                    format!(
                        "\"kind\": \"automation\", \"param\": {}{write}",
                        json_str(p)
                    )
                }
            };
            let _ = write!(
                w,
                "{sep}\n          {{\n            {kind},\n            \"clips\": ["
            );
            for (k, c) in lane.clips.iter().enumerate() {
                write_clip(w, c, if k == 0 { "" } else { "," });
            }
            let _ = write!(
                w,
                "{}]",
                if lane.clips.is_empty() {
                    ""
                } else {
                    "\n            "
                }
            );
            if !lane.take_groups.is_empty() {
                write_take_groups(w, lane, &org.open_takes);
            }
            let _ = write!(w, "\n          }}");
        }
        let _ = write!(
            w,
            "{}]\n      }}",
            if t.lanes.is_empty() { "" } else { "\n        " }
        );
    }
    let _ = writeln!(w, "{}]", if song.tracks.is_empty() { "" } else { "\n    " });
    let _ = writeln!(w, "  }}");
}

/// Whether any device, inside containers and snapshot effects too, has a skin (format 53): the file is then written
/// with `"compat": 53`, so a reader before 53 refuses it instead of dropping the skins.
fn uses_skin(doc: &RackDoc) -> bool {
    fn any(devices: &[crate::RackDevice]) -> bool {
        devices
            .iter()
            .any(|d| !d.skin.is_empty() || d.inner.as_deref().is_some_and(|i| any(&i.devices)))
    }
    any(&doc.devices)
        || doc.console.snapshots.iter().any(|s| {
            s.state
                .wiring
                .iter()
                .flat_map(|w| w.values())
                .any(|w| w.effects.as_deref().is_some_and(any))
        })
}

/// Whether the project uses something of format 52: a mixer group inside another group, or more
/// than 64 mixer snapshots. The file is then written with `"compat": 52`, so a reader before 52
/// refuses it instead of flattening the groups or failing on the snapshot count.
fn uses_format_52(doc: &RackDoc) -> bool {
    doc.console.vcas.iter().any(|g| g.parent.is_some()) || doc.console.snapshots.len() > 64
}

/// Whether the project uses something of format 51: a note track's saved split rule, a note
/// lane's groove, an audio track with more than one lane, or a name, mute, solo or colour on an
/// audio lane. The file is then written with `"compat": 51`, so a reader before 51 refuses it
/// instead of playing the lanes without them.
fn uses_format_51(doc: &RackDoc) -> bool {
    doc.song.tracks.iter().any(|t| {
        t.lane_split.is_some()
            || (t.is_audio() && t.lanes.len() > 1)
            || t.lanes.iter().any(|l| {
                l.groove.is_some()
                    || (l.kind.is_audio()
                        && (l.name.is_some() || l.muted || l.solo || l.color.is_some()))
            })
    })
}

/// Whether the project runs at 88.2 or 192 kHz (format 50): the file is written with
/// `"compat": 50`, so a reader before 50 answers that it needs a newer reader instead of
/// refusing the rate.
fn uses_high_rate(doc: &RackDoc) -> bool {
    matches!(doc.sample_rate, 88_200 | 192_000)
}

/// Whether the audio interface has more than 32 channels in either direction (format 49; the
/// cap was 32 before): the file is written with `"compat": 49`, so a reader before 49 refuses it
/// instead of failing on a channel index.
fn uses_wide_interface(doc: &RackDoc) -> bool {
    doc.input_channels > 32 || doc.output_channels > 32
}

/// Whether any clip of the song has a pattern offset (format 49): the file is then written
/// without `"compat"`, so a reader before 49 refuses it instead of playing the patterns unshifted.
fn uses_pattern_offset(doc: &RackDoc) -> bool {
    doc.song
        .tracks
        .iter()
        .flat_map(|t| &t.lanes)
        .flat_map(|l| &l.clips)
        .any(|c| c.pattern_offset != 0)
}
