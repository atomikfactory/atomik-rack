//! Reading the console: channels, buses, VCA groups and mixer snapshots.

use super::*;
use crate::RackDevice;
use crate::console::{INSERT_SLOTS, OutputDest};
use crate::console_snapshot_wiring::SnapshotWiring;

/// Reads the console's VCA groups (version 26): ids from 1 and unique, a trimmed name of at
/// most 32 characters unique ignoring case, an optional colour, a `level_db` within the VCA
/// range (default 0), optional mute and solo flags, members that are console channels or buses,
/// none in two groups (listed in any order, kept in console order). At most 64 groups. A
/// `follows` (version 43) is the id of a track folder; one that no folder has is dropped when the
/// song is known (the group keeps its members), see `drop_stale_follows`.
pub(super) fn load_vcas(
    v: &Value,
    path: &JsonPath,
    console: &mut Console,
) -> Result<(), ModelError> {
    let items = array(v, path)?;
    if items.len() > MAX_VCAS {
        return Err(path.error(format!(
            "at most {MAX_VCAS} VCA groups, found {}",
            items.len()
        )));
    }
    let mut taken: BTreeSet<DeviceKey> = BTreeSet::new();
    for (i, item) in items.iter().enumerate() {
        let p = path.index(i);
        let g = schema::current(item, &p, Obj::Vca)?;
        let id_path = p.field("id");
        let id = uint(&g["id"], &id_path, u64::from(u32::MAX))? as u32;
        if id == 0 {
            return Err(id_path.error("VCA ids count from 1"));
        }
        if console.vca(id).is_some() {
            return Err(id_path.error(format!("the VCA id {id} is used twice")));
        }
        let name_path = p.field("name");
        let name = string(&g["name"], &name_path)?;
        if name.trim() != name || name.is_empty() {
            return Err(name_path.error(format!(
                "{name:?} is not a valid VCA name: it must be non-empty with no space at either end"
            )));
        }
        if name.chars().count() > MAX_VCA_NAME_CHARS {
            return Err(name_path.error(format!(
                "a VCA name has at most {MAX_VCA_NAME_CHARS} characters"
            )));
        }
        if console.vca_by_name(name).is_some() {
            return Err(name_path.error(format!("the VCA name {name:?} is used twice")));
        }
        let color = match g.get("color") {
            Some(c) => parse_color(c, &p.field("color"))?,
            None => None,
        };
        let level_db = match g.get("level_db") {
            Some(l) => {
                let lp = p.field("level_db");
                let x = number(l, &lp)? as f32;
                if !(VCA_MIN_DB..=VCA_MAX_DB).contains(&x) {
                    return Err(lp.error(format!("{x} is outside {VCA_MIN_DB}..={VCA_MAX_DB}")));
                }
                x
            }
            None => 0.0,
        };
        let follows = match g.get("follows") {
            Some(f) => {
                let fp = p.field("follows");
                let id = uint(f, &fp, u64::from(u32::MAX))? as u32;
                if id == 0 {
                    return Err(fp.error("track folder ids count from 1"));
                }
                Some(id)
            }
            None => None,
        };
        let members_path = p.field("members");
        let mut members = Vec::new();
        for (j, m) in array(&g["members"], &members_path)?.iter().enumerate() {
            let mp = members_path.index(j);
            let key = DeviceKey(string(m, &mp)?.to_owned());
            if console.channel_index(&key).is_none() && console.bus_index(&key).is_none() {
                return Err(mp.error(format!("{:?} is not a console channel or bus", key.0)));
            }
            if !taken.insert(key.clone()) {
                return Err(mp.error(format!("{:?} is in more than one VCA group", key.0)));
            }
            members.push(key);
        }
        let order: Vec<&DeviceKey> = console.strip_keys().collect();
        members.sort_by_key(|m| order.iter().position(|k| *k == m).unwrap_or(usize::MAX));
        // The bus and the strips the route put there (version 44): the bus is a console bus, the
        // strips are members, and there is no list without a bus.
        let bus = match g.get("bus") {
            Some(b) => {
                let bp = p.field("bus");
                let key = DeviceKey(string(b, &bp)?.to_owned());
                if console.bus_index(&key).is_none() {
                    return Err(bp.error(format!("{:?} is not a console bus", key.0)));
                }
                Some(key)
            }
            None => None,
        };
        let mut routed = Vec::new();
        if let Some(r) = g.get("routed") {
            let rp = p.field("routed");
            if bus.is_none() {
                return Err(rp.error("a group without a bus has no routed strips"));
            }
            for (j, m) in array(r, &rp)?.iter().enumerate() {
                let mp = rp.index(j);
                let key = DeviceKey(string(m, &mp)?.to_owned());
                if routed.contains(&key) {
                    return Err(mp.error(format!("{:?} is listed twice", key.0)));
                }
                routed.push(key);
            }
            routed.sort_by_key(|m| order.iter().position(|k| *k == m).unwrap_or(usize::MAX));
        }
        // The group this one is inside (version 52); checked once every group is read.
        let parent = match g.get("parent") {
            Some(v) => {
                let pp = p.field("parent");
                let id = uint(v, &pp, u64::from(u32::MAX))? as u32;
                if id == 0 {
                    return Err(pp.error("VCA ids count from 1"));
                }
                Some(id)
            }
            None => None,
        };
        console.vcas.push(VcaGroup {
            id,
            name: name.to_owned(),
            color,
            level_db,
            mute: flag(g, &p, "mute")?,
            solo: flag(g, &p, "solo")?,
            members,
            follows,
            bus,
            routed,
            parent,
        });
    }
    check_nesting(console, path)
}

/// Checks the groups inside groups once all are read: the group above exists, the groups nest
/// at most `MAX_VCA_DEPTH` levels with no loop, and a route owns only strips it can (its members,
/// those of the groups inside it, or their buses).
fn check_nesting(console: &Console, path: &JsonPath) -> Result<(), ModelError> {
    for (i, g) in console.vcas.iter().enumerate() {
        let p = path.index(i);
        if let Some(parent) = g.parent {
            let pp = p.field("parent");
            if console.vca(parent).is_none() {
                return Err(pp.error(format!("there is no VCA group {parent}")));
            }
            let chain = console.vca_chain(g.id);
            if chain.len() >= crate::console::MAX_VCA_DEPTH
                && chain.last().is_some_and(|a| a.parent.is_some())
            {
                return Err(pp.error(format!(
                    "groups nest at most {} levels and never in a loop",
                    crate::console::MAX_VCA_DEPTH
                )));
            }
        }
        let pool = crate::console_group_bus::route_pool(console, g);
        for (j, key) in g.routed.iter().enumerate() {
            if !pool.contains(key) {
                return Err(p
                    .field("routed")
                    .index(j)
                    .error(format!("{:?} is not a member of the group", key.0)));
            }
        }
    }
    Ok(())
}

/// Reads the console's mixer snapshots (version 27): ids from 1 and unique, a trimmed name of at
/// most 32 characters unique ignoring case, the params of each captured device (finite numbers)
/// and the groups as they were. The keys are not checked against the rack: a snapshot may name
/// what was deleted since. At most 256 snapshots (project format 52; 64 before). A snapshot may hold the params of the effect
/// devices (`"effects"`), a note (at most 200 characters), a colour and a marker name.
pub(super) fn load_snapshots(
    v: &Value,
    path: &JsonPath,
    console: &mut Console,
    registry: &Registry,
) -> Result<(), ModelError> {
    let items = array(v, path)?;
    if items.len() > MAX_SNAPSHOTS {
        return Err(path.error(format!(
            "at most {MAX_SNAPSHOTS} snapshots, found {}",
            items.len()
        )));
    }
    for (i, item) in items.iter().enumerate() {
        let p = path.index(i);
        let s = schema::current(item, &p, Obj::Snapshot)?;
        let id_path = p.field("id");
        let id = uint(&s["id"], &id_path, u64::from(u32::MAX))? as u32;
        if id == 0 {
            return Err(id_path.error("snapshot ids count from 1"));
        }
        if console.snapshot(id).is_some() {
            return Err(id_path.error(format!("the snapshot id {id} is used twice")));
        }
        let name_path = p.field("name");
        let name = string(&s["name"], &name_path)?;
        if name.trim() != name || name.is_empty() {
            return Err(name_path.error(format!(
                "{name:?} is not a valid snapshot name: it must be non-empty with no space at either end"
            )));
        }
        if name.chars().count() > MAX_SNAPSHOT_NAME_CHARS {
            return Err(name_path.error(format!(
                "a snapshot name has at most {MAX_SNAPSHOT_NAME_CHARS} characters"
            )));
        }
        if console.snapshot_by_name(name).is_some() {
            return Err(name_path.error(format!("the snapshot name {name:?} is used twice")));
        }
        let mut state = MixerState::default();
        let devices_path = p.field("devices");
        let devices = s["devices"]
            .as_object()
            .ok_or_else(|| devices_path.error("expected an object from device key to params"))?;
        for (key, params) in devices {
            let dp = devices_path.field(key);
            let params = params
                .as_object()
                .ok_or_else(|| dp.error("expected an object from param key to value"))?;
            let mut stored = BTreeMap::new();
            for (param, value) in params {
                let vp = dp.field(param);
                let x = number(value, &vp)? as f32;
                if !x.is_finite() {
                    return Err(vp.error("expected a finite number"));
                }
                stored.insert(param.clone(), x);
            }
            state.devices.insert(DeviceKey(key.clone()), stored);
        }
        if let Some(vcas) = s.get("vcas") {
            let vcas_path = p.field("vcas");
            let mut seen = BTreeSet::new();
            for (j, item) in array(vcas, &vcas_path)?.iter().enumerate() {
                let gp = vcas_path.index(j);
                let g = schema::current(item, &gp, Obj::SnapshotVca)?;
                let gid_path = gp.field("id");
                let gid = uint(&g["id"], &gid_path, u64::from(u32::MAX))? as u32;
                if gid == 0 || !seen.insert(gid) {
                    return Err(gid_path.error(format!("the VCA id {gid} is 0 or used twice")));
                }
                let level_db = match g.get("level_db") {
                    Some(l) => {
                        let lp = gp.field("level_db");
                        let x = number(l, &lp)? as f32;
                        if !(VCA_MIN_DB..=VCA_MAX_DB).contains(&x) {
                            return Err(
                                lp.error(format!("{x} is outside {VCA_MIN_DB}..={VCA_MAX_DB}"))
                            );
                        }
                        x
                    }
                    None => 0.0,
                };
                let members_path = gp.field("members");
                let mut members = Vec::new();
                for (k, m) in array(&g["members"], &members_path)?.iter().enumerate() {
                    members.push(DeviceKey(string(m, &members_path.index(k))?.to_owned()));
                }
                state.vcas.push(SnapshotVca {
                    id: gid,
                    name: string(&g["name"], &gp.field("name"))?.to_owned(),
                    level_db,
                    mute: flag(g, &gp, "mute")?,
                    solo: flag(g, &gp, "solo")?,
                    members,
                });
            }
        }
        state.effects = flag(s, &p, "effects")?;
        if let Some(w) = s.get("wiring") {
            state.wiring = Some(read_wiring(w, &p.field("wiring"), registry)?);
        }
        let note = match s.get("note") {
            Some(n) => {
                let np = p.field("note");
                let n = string(n, &np)?;
                if n.chars().count() > MAX_SNAPSHOT_NOTE_CHARS {
                    return Err(np.error(format!(
                        "a snapshot note has at most {MAX_SNAPSHOT_NOTE_CHARS} characters"
                    )));
                }
                n.to_owned()
            }
            None => String::new(),
        };
        let color = match s.get("color") {
            Some(c) => parse_color(c, &p.field("color"))?,
            None => None,
        };
        let marker = match s.get("marker") {
            Some(m) => {
                let mp = p.field("marker");
                let m = string(m, &mp)?;
                if m.trim().is_empty() || m.chars().count() > crate::MAX_MARKER_NAME {
                    return Err(mp.error("a marker name is not empty and at most 64 characters"));
                }
                Some(m.trim().to_owned())
            }
            None => None,
        };
        console.snapshots.push(MixerSnapshot {
            id,
            name: name.to_owned(),
            state,
            note,
            color,
            marker,
        });
    }
    Ok(())
}

/// Reads the wiring of a snapshot (version 44): an object from strip key to `{"output",
/// "inserts"}` where the output is `master`, `bus:<key>` or `io:<pair>` and the inserts are at
/// most [`INSERT_SLOTS`] device keys. The keys are not checked against the rack (see
/// [`load_snapshots`]). An entry may also hold `"effects"`, the inserts as project devices (a
/// reader that does not know the field skips it, as it skips any key of this object).
fn read_wiring(
    v: &Value,
    path: &JsonPath,
    registry: &Registry,
) -> Result<BTreeMap<DeviceKey, SnapshotWiring>, ModelError> {
    let map = v
        .as_object()
        .ok_or_else(|| path.error("expected an object from strip key to its wiring"))?;
    let mut out = BTreeMap::new();
    for (key, entry) in map {
        let ep = path.field(key);
        let entry = entry
            .as_object()
            .ok_or_else(|| ep.error("expected an object with an output and inserts"))?;
        let output = match entry.get("output") {
            None => None,
            Some(o) => {
                let op = ep.field("output");
                let text = string(o, &op)?;
                Some(if text == "master" {
                    OutputDest::Master
                } else if let Some(bus) = text.strip_prefix("bus:") {
                    OutputDest::Bus(DeviceKey(bus.to_owned()))
                } else if let Some(pair) = text.strip_prefix("io:") {
                    match pair.parse::<u16>() {
                        Ok(n) if n > 0 => OutputDest::AudioIo(n),
                        _ => return Err(op.error(format!("{text:?} is not an Audio I/O pair"))),
                    }
                } else {
                    return Err(op.error(format!("{text:?} is not master, bus:<key> or io:<pair>")));
                })
            }
        };
        let ip = ep.field("inserts");
        let items = array(
            entry
                .get("inserts")
                .ok_or_else(|| ep.error("missing \"inserts\""))?,
            &ip,
        )?;
        if items.len() > INSERT_SLOTS {
            return Err(ip.error(format!("at most {INSERT_SLOTS} inserts")));
        }
        let mut inserts = Vec::new();
        for (i, item) in items.iter().enumerate() {
            inserts.push(DeviceKey(string(item, &ip.index(i))?.to_owned()));
        }
        // The states of the effects (an older build wrote none) are a bonus: a list that cannot be
        // read, or that does not match the keys, leaves the chain as its keys only.
        let effects = entry.get("effects").and_then(|list| {
            read_chain_effects(list, &ep.field("effects"), &inserts, registry).ok()
        });
        out.insert(
            DeviceKey(key.clone()),
            SnapshotWiring {
                output,
                inserts,
                effects,
            },
        );
    }
    Ok(out)
}

/// Reads the `"effects"` of one strip of a snapshot's wiring: the devices of its insert chain as
/// project devices, one for each of `inserts` and in the same order.
fn read_chain_effects(
    v: &Value,
    path: &JsonPath,
    inserts: &[DeviceKey],
    registry: &Registry,
) -> Result<Vec<RackDevice>, ModelError> {
    let items = array(v, path)?;
    if items.len() != inserts.len() {
        return Err(path.error("one device for each insert"));
    }
    let fmt = DeviceFormat {
        fields: schema::fields(Obj::Device, u64::from(PROJECT_VERSION)),
        zone_version: u64::from(PROJECT_VERSION),
    };
    let first_use = BTreeMap::new();
    let mut out: Vec<RackDevice> = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let device =
            crate::patch::load_device(item, &path.index(i), fmt, 0, &out, registry, &first_use)?;
        if device.key != inserts[i] {
            return Err(path
                .index(i)
                .error("the device is not the insert at its place"));
        }
        out.push(device);
    }
    Ok(out)
}

/// Reads and validates the console section against the loaded rack (the invariants
/// are listed in [`crate::console`]).
pub(super) fn load_console(
    v: &Value,
    path: &JsonPath,
    doc: &RackDoc,
    version: u64,
    registry: &Registry,
) -> Result<Console, ModelError> {
    let obj = schema::object(v, path, Obj::Console, version)?;
    // `null`, or the key of an existing device.
    let device_ref = |v: &Value, p: &JsonPath| -> Result<Option<DeviceKey>, ModelError> {
        if v.is_null() {
            return Ok(None);
        }
        let key = DeviceKey(string(v, p)?.to_owned());
        if doc.device(&key).is_none() {
            return Err(p.error(format!("no device has id {:?}", key.0)));
        }
        Ok(Some(key))
    };
    let type_of = |k: &DeviceKey| doc.device(k).map_or("", |d| d.type_id.as_str());
    let mut console = Console::default();

    let channels_path = path.field("channels");
    for (i, item) in array(&obj["channels"], &channels_path)?.iter().enumerate() {
        let p = channels_path.index(i);
        let ch = schema::current(item, &p, Obj::Channel)?;
        let ch_path = p.field("channel");
        let channel = device_ref(&ch["channel"], &ch_path)?
            .ok_or_else(|| ch_path.error("expected a device id, found null"))?;
        if type_of(&channel) != CHANNEL_TYPE {
            return Err(ch_path.error(format!(
                "{:?} is a {}, not an {CHANNEL_TYPE}",
                channel.0,
                type_of(&channel)
            )));
        }
        if console.channel_index(&channel).is_some() {
            return Err(ch_path.error(format!("{:?} is listed twice", channel.0)));
        }
        let src_path = p.field("source");
        let source = device_ref(&ch["source"], &src_path)?;
        if let Some(s) = &source
            && is_console_type(type_of(s))
        {
            return Err(src_path.error(format!(
                "{:?} is a console device; it cannot feed a channel",
                s.0
            )));
        }
        console.channels.push(ConsoleChannel { channel, source });
    }

    let master_path = path.field("master");
    console.master = device_ref(&obj["master"], &master_path)?;
    if let Some(m) = &console.master
        && type_of(m) != MASTER_TYPE
    {
        return Err(master_path.error(format!(
            "{:?} is a {}, not an {MASTER_TYPE}",
            m.0,
            type_of(m)
        )));
    }

    if let Some(buses) = obj.get("buses") {
        let buses_path = path.field("buses");
        for (i, item) in array(buses, &buses_path)?.iter().enumerate() {
            let p = buses_path.index(i);
            let b = schema::current(item, &p, Obj::Bus)?;
            let bus_path = p.field("bus");
            let bus = device_ref(&b["bus"], &bus_path)?
                .ok_or_else(|| bus_path.error("expected a device id, found null"))?;
            if type_of(&bus) != BUS_TYPE {
                return Err(bus_path.error(format!(
                    "{:?} is a {}, not an {BUS_TYPE}",
                    bus.0,
                    type_of(&bus)
                )));
            }
            if console.bus_index(&bus).is_some() {
                return Err(bus_path.error(format!("{:?} is listed twice", bus.0)));
            }
            if console.master.is_none() {
                return Err(bus_path.error("the console has no master, so it has no buses"));
            }
            let name_path = p.field("name");
            let name = string(&b["name"], &name_path)?;
            if name.trim() != name || name.is_empty() {
                return Err(name_path.error(format!(
                    "{name:?} is not a valid bus name: it must be non-empty with no space at either end"
                )));
            }
            if name.chars().count() > MAX_BUS_NAME_CHARS {
                return Err(name_path.error(format!(
                    "a bus name has at most {MAX_BUS_NAME_CHARS} characters"
                )));
            }
            if console.bus_by_name(name).is_some() {
                return Err(name_path.error(format!("the bus name {name:?} is used twice")));
            }
            console.buses.push(ConsoleBus {
                bus,
                name: name.to_owned(),
            });
        }
    }

    if let Some(vcas) = obj.get("vcas") {
        load_vcas(vcas, &path.field("vcas"), &mut console)?;
    }
    if let Some(snapshots) = obj.get("snapshots") {
        load_snapshots(snapshots, &path.field("snapshots"), &mut console, registry)?;
    }

    let returns_path = path.field("returns");
    let returns = array(&obj["returns"], &returns_path)?;
    if returns.len() != FX_SLOTS {
        return Err(returns_path.error(format!(
            "expected {FX_SLOTS} return slots, found {}",
            returns.len()
        )));
    }
    for (slot, item) in returns.iter().enumerate() {
        let p = returns_path.index(slot);
        let Some(effect) = device_ref(item, &p)? else {
            continue;
        };
        if console.master.is_none() {
            return Err(p.error("the console has no master, so it has no returns"));
        }
        if is_console_type(type_of(&effect)) {
            return Err(p.error(format!(
                "{:?} is a console device, not a return effect",
                effect.0
            )));
        }
        if let Some(first) = console.return_slot(&effect) {
            return Err(p.error(format!("{:?} is already on return {}", effect.0, first + 1)));
        }
        if let Some(c) = console.channel_of(&effect) {
            return Err(p.error(format!(
                "{:?} feeds channel {:?}; it cannot also be a return effect",
                effect.0, c.channel.0
            )));
        }
        console.returns[slot] = Some(effect);
    }
    console.compensation = boolean(&obj["compensation"], &path.field("compensation"))?;
    if let Some(v) = obj.get("align_returns") {
        console.align_returns = boolean(v, &path.field("align_returns"))?;
    }
    if let Some(v) = obj.get("send_follow") {
        console.send_follow = boolean(v, &path.field("send_follow"))?;
    }
    if let Some(v) = obj.get("parallels") {
        let pairs_path = path.field("parallels");
        for (i, item) in array(v, &pairs_path)?.iter().enumerate() {
            let p = pairs_path.index(i);
            let pair = array(item, &p)?;
            if pair.len() != 2 {
                return Err(p.error("expected [parent, child]"));
            }
            let parent_path = p.index(0);
            let child_path = p.index(1);
            let parent = device_ref(&pair[0], &parent_path)?
                .ok_or_else(|| parent_path.error("expected a device id, found null"))?;
            let child = device_ref(&pair[1], &child_path)?
                .ok_or_else(|| child_path.error("expected a device id, found null"))?;
            if console.channel_index(&child).is_none() {
                return Err(child_path.error(format!("{:?} is not a console channel", child.0)));
            }
            if console.channel_index(&parent).is_none() && console.bus_index(&parent).is_none() {
                return Err(
                    parent_path.error(format!("{:?} is not a console channel or bus", parent.0))
                );
            }
            if parent == child || console.parallel_parent(&child).is_some() {
                return Err(child_path.error(format!(
                    "{:?} cannot be a parallel channel of {:?}",
                    child.0, parent.0
                )));
            }
            console.parallels.push((parent, child));
        }
    }
    if let Some(v) = obj.get("folder_routes") {
        load_folder_routes(v, &path.field("folder_routes"), &mut console)?;
    }
    if let Some(v) = obj.get("locked") {
        let list_path = path.field("locked");
        for (i, item) in array(v, &list_path)?.iter().enumerate() {
            let p = list_path.index(i);
            let key =
                device_ref(item, &p)?.ok_or_else(|| p.error("expected a device id, found null"))?;
            let is_strip = console.channel_index(&key).is_some()
                || console.bus_index(&key).is_some()
                || console.master.as_ref() == Some(&key);
            if !is_strip {
                return Err(p.error(format!("{:?} is not a console strip", key.0)));
            }
            if let Err(at) = console.locked.binary_search(&key) {
                console.locked.insert(at, key);
            }
        }
    }
    Ok(console)
}

/// Reads the console's folder routes (version 44): a track folder id, a bus and the channels the
/// route put there (console channels, none listed twice for one route). At most 64, one per
/// folder. A folder the song does not have is dropped once the song is known (see
/// `drop_stale_follows`).
fn load_folder_routes(v: &Value, path: &JsonPath, console: &mut Console) -> Result<(), ModelError> {
    let items = array(v, path)?;
    if items.len() > MAX_FOLDER_ROUTES {
        return Err(path.error(format!(
            "at most {MAX_FOLDER_ROUTES} folder routes, found {}",
            items.len()
        )));
    }
    for (i, item) in items.iter().enumerate() {
        let p = path.index(i);
        let r = schema::current(item, &p, Obj::FolderRoute)?;
        let fp = p.field("folder");
        let folder = uint(&r["folder"], &fp, u64::from(u32::MAX))? as u32;
        if folder == 0 {
            return Err(fp.error("track folder ids count from 1"));
        }
        if console.folder_route(folder).is_some() {
            return Err(fp.error(format!("folder {folder} is routed twice")));
        }
        let bp = p.field("bus");
        let bus = DeviceKey(string(&r["bus"], &bp)?.to_owned());
        if console.bus_index(&bus).is_none() {
            return Err(bp.error(format!("{:?} is not a console bus", bus.0)));
        }
        let members_path = p.field("members");
        let mut members: Vec<DeviceKey> = Vec::new();
        for (j, m) in array(&r["members"], &members_path)?.iter().enumerate() {
            let mp = members_path.index(j);
            let key = DeviceKey(string(m, &mp)?.to_owned());
            if console.channel_index(&key).is_none() {
                return Err(mp.error(format!("{:?} is not a console channel", key.0)));
            }
            if members.contains(&key) {
                return Err(mp.error(format!("{:?} is listed twice", key.0)));
            }
            members.push(key);
        }
        let order: Vec<&DeviceKey> = console.strip_keys().collect();
        members.sort_by_key(|m| order.iter().position(|k| *k == m).unwrap_or(usize::MAX));
        console.folder_routes.push(FolderRoute {
            folder,
            bus,
            members,
        });
    }
    Ok(())
}

/// The plugin devices among the effects the snapshots of `console` kept, as stubs for the
/// stand-in registry: the device's `type` and its `plugin` object without the saved state (which
/// can be large and says nothing about the type).
pub(super) fn kept_plugin_stubs(console: Option<&Value>) -> Vec<Value> {
    let snapshots = console
        .and_then(|c| c.get("snapshots"))
        .and_then(Value::as_array);
    let mut out = Vec::new();
    for entry in snapshots
        .into_iter()
        .flatten()
        .filter_map(|s| s.get("wiring")?.as_object())
        .flat_map(|w| w.values())
    {
        for device in entry
            .get("effects")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let (Some(kind), Some(plugin)) = (
                device.get("type").and_then(Value::as_str),
                device.get("plugin").and_then(Value::as_object),
            ) else {
                continue;
            };
            let stub: serde_json::Map<String, Value> = plugin
                .iter()
                .filter(|(k, _)| k.as_str() != "state")
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            let mut o = serde_json::Map::new();
            o.insert("type".into(), Value::String(kind.to_owned()));
            o.insert("plugin".into(), Value::Object(stub));
            out.push(Value::Object(o));
        }
    }
    out
}
