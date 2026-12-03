//! Writing the console.

use super::*;
use crate::console::OutputDest;

pub(super) fn key_or_null(k: Option<&DeviceKey>) -> String {
    k.map_or_else(|| "null".to_owned(), |k| json_str(&k.0))
}

pub(super) fn write_console(w: &mut String, console: &Console) {
    let _ = writeln!(w, "  \"console\": {{");
    let _ = write!(w, "    \"channels\": ");
    list(
        w,
        "    ",
        console.channels.iter().map(|c| {
            format!(
                "{{\"channel\": {}, \"source\": {}}}",
                json_str(&c.channel.0),
                key_or_null(c.source.as_ref())
            )
        }),
    );
    let _ = writeln!(w, ",");
    if !console.buses.is_empty() {
        let _ = write!(w, "    \"buses\": ");
        list(
            w,
            "    ",
            console.buses.iter().map(|b| {
                format!(
                    "{{\"bus\": {}, \"name\": {}}}",
                    json_str(&b.bus.0),
                    json_str(&b.name)
                )
            }),
        );
        let _ = writeln!(w, ",");
    }
    if !console.vcas.is_empty() {
        let _ = write!(w, "    \"vcas\": ");
        list(
            w,
            "    ",
            console.vcas.iter().map(|v| {
                let mut out = format!("{{\"id\": {}, \"name\": {}", v.id, json_str(&v.name));
                if let Some([r, g, b]) = v.color {
                    let _ = write!(out, ", \"color\": \"#{r:02x}{g:02x}{b:02x}\"");
                }
                if v.level_db != 0.0 {
                    let _ = write!(out, ", \"level_db\": {}", f32_text(v.level_db));
                }
                if v.mute {
                    out.push_str(", \"mute\": true");
                }
                if v.solo {
                    out.push_str(", \"solo\": true");
                }
                let members: Vec<String> = v.members.iter().map(|m| json_str(&m.0)).collect();
                let _ = write!(out, ", \"members\": [{}]", members.join(", "));
                if let Some(folder) = v.follows {
                    let _ = write!(out, ", \"follows\": {folder}");
                }
                if let Some(bus) = &v.bus {
                    let _ = write!(out, ", \"bus\": {}", json_str(&bus.0));
                    if !v.routed.is_empty() {
                        let routed: Vec<String> = v.routed.iter().map(|m| json_str(&m.0)).collect();
                        let _ = write!(out, ", \"routed\": [{}]", routed.join(", "));
                    }
                }
                if let Some(parent) = v.parent {
                    let _ = write!(out, ", \"parent\": {parent}");
                }
                out.push('}');
                out
            }),
        );
        let _ = writeln!(w, ",");
    }
    if !console.snapshots.is_empty() {
        let _ = write!(w, "    \"snapshots\": ");
        list(w, "    ", console.snapshots.iter().map(snapshot_json));
        let _ = writeln!(w, ",");
    }
    let _ = writeln!(
        w,
        "    \"master\": {},",
        key_or_null(console.master.as_ref())
    );
    let returns: Vec<String> = console
        .returns
        .iter()
        .map(|r| key_or_null(r.as_ref()))
        .collect();
    let _ = writeln!(w, "    \"returns\": [{}],", returns.join(", "));
    let mut tail: Vec<String> = Vec::new();
    if console.align_returns {
        tail.push("\"align_returns\": true".to_owned());
    }
    if console.send_follow {
        tail.push("\"send_follow\": true".to_owned());
    }
    if !console.parallels.is_empty() {
        let pairs: Vec<String> = console
            .parallels
            .iter()
            .map(|(p, c)| format!("[{}, {}]", json_str(&p.0), json_str(&c.0)))
            .collect();
        tail.push(format!("\"parallels\": [{}]", pairs.join(", ")));
    }
    if !console.folder_routes.is_empty() {
        let routes: Vec<String> = console
            .folder_routes
            .iter()
            .map(|r| {
                let members: Vec<String> = r.members.iter().map(|m| json_str(&m.0)).collect();
                format!(
                    "{{\"folder\": {}, \"bus\": {}, \"members\": [{}]}}",
                    r.folder,
                    json_str(&r.bus.0),
                    members.join(", ")
                )
            })
            .collect();
        tail.push(format!("\"folder_routes\": [{}]", routes.join(", ")));
    }
    if !console.locked.is_empty() {
        let keys: Vec<String> = console.locked.iter().map(|k| json_str(&k.0)).collect();
        tail.push(format!("\"locked\": [{}]", keys.join(", ")));
    }
    if tail.is_empty() {
        let _ = writeln!(w, "    \"compensation\": {}", console.compensation);
    } else {
        let _ = writeln!(w, "    \"compensation\": {},", console.compensation);
        for (i, field) in tail.iter().enumerate() {
            let comma = if i + 1 < tail.len() { "," } else { "" };
            let _ = writeln!(w, "    {field}{comma}");
        }
    }
    let _ = writeln!(w, "  }},");
}

/// One snapshot as a single JSON line.
pub(super) fn snapshot_json(s: &MixerSnapshot) -> String {
    let devices: Vec<String> = s
        .state
        .devices
        .iter()
        .map(|(key, params)| {
            let params: Vec<String> = params
                .iter()
                .map(|(p, v)| format!("{}: {}", json_str(p), f32_text(*v)))
                .collect();
            format!("{}: {{{}}}", json_str(&key.0), params.join(", "))
        })
        .collect();
    let mut out = format!(
        "{{\"id\": {}, \"name\": {}, \"devices\": {{{}}}",
        s.id,
        json_str(&s.name),
        devices.join(", ")
    );
    if s.state.effects {
        out.push_str(", \"effects\": true");
    }
    if !s.note.is_empty() {
        let _ = write!(out, ", \"note\": {}", json_str(&s.note));
    }
    if let Some([r, g, b]) = s.color {
        let _ = write!(out, ", \"color\": \"#{r:02x}{g:02x}{b:02x}\"");
    }
    if let Some(marker) = &s.marker {
        let _ = write!(out, ", \"marker\": {}", json_str(marker));
    }
    if let Some(wiring) = &s.state.wiring {
        let strips: Vec<String> = wiring
            .iter()
            .map(|(key, w)| {
                let mut entry = String::from("{");
                if let Some(dest) = &w.output {
                    let text = match dest {
                        OutputDest::Master => Some("master".to_owned()),
                        OutputDest::Bus(b) => Some(format!("bus:{}", b.0)),
                        OutputDest::AudioIo(n) => Some(format!("io:{n}")),
                        _ => None,
                    };
                    if let Some(text) = text {
                        let _ = write!(entry, "\"output\": {}, ", json_str(&text));
                    }
                }
                let inserts: Vec<String> = w.inserts.iter().map(|k| json_str(&k.0)).collect();
                let _ = write!(entry, "\"inserts\": [{}]", inserts.join(", "));
                if let Some(effects) = &w.effects {
                    let devices: Vec<String> = effects.iter().map(effect_json).collect();
                    let _ = write!(entry, ", \"effects\": [{}]", devices.join(", "));
                }
                entry.push('}');
                format!("{}: {entry}", json_str(&key.0))
            })
            .collect();
        let _ = write!(out, ", \"wiring\": {{{}}}", strips.join(", "));
    }
    if !s.state.vcas.is_empty() {
        let vcas: Vec<String> = s
            .state
            .vcas
            .iter()
            .map(|v| {
                let mut g = format!("{{\"id\": {}, \"name\": {}", v.id, json_str(&v.name));
                if v.level_db != 0.0 {
                    let _ = write!(g, ", \"level_db\": {}", f32_text(v.level_db));
                }
                if v.mute {
                    g.push_str(", \"mute\": true");
                }
                if v.solo {
                    g.push_str(", \"solo\": true");
                }
                let members: Vec<String> = v.members.iter().map(|m| json_str(&m.0)).collect();
                let _ = write!(g, ", \"members\": [{}]}}", members.join(", "));
                g
            })
            .collect();
        let _ = write!(out, ", \"vcas\": [{}]", vcas.join(", "));
    }
    out.push('}');
    out
}

/// One effect a snapshot kept, as a project device on a single line (a newline outside a string
/// is only layout).
fn effect_json(device: &crate::RackDevice) -> String {
    let mut text = String::new();
    // Every layout row of a plugin is kept: the effect may have to be built again from it.
    let rows = device
        .plugin
        .iter()
        .flat_map(|p| p.layout.params.iter().map(|r| r.id));
    let used = crate::patch::PluginUse(BTreeMap::from([(device.key.0.clone(), rows.collect())]));
    crate::patch::write_device(&mut text, device, "", true, &device.key.0, &used);
    text.lines()
        .map(str::trim_start)
        .collect::<Vec<_>>()
        .join(" ")
}
