//! The routing ops of the assistant's compiler: `connect`, `disconnect`, `create_bus`,
//! `route_to_bus`, `add_return`, `sidechain` and the `to` of a `set_mix` send.
//!
//! Every op compiles to the commands a user's own patching and mixing make (`Connect`,
//! `Disconnect`, the console's bus and output commands, `CreateEffect` on the master), so the
//! checks are the app's own: the socket kinds must match, an input takes one cable, a loop is
//! refused. A refusal is rewritten into a sentence that names things by alias or `$ref`, never by
//! device key.
//!
//! **Destructive.** A `disconnect` is destructive when it removes a cable the song had before the
//! proposal; a cable an earlier `connect` or `sidechain` of the same compile made is the
//! proposal's own and taking it out is not.

use super::{Cx, R, RefTarget, clean_name};
use crate::assist_ops::{PortRef, SendSpec};
use crate::console::{FX_SLOTS, MAX_BUS_NAME_CHARS, OutputDest, new_bus_key, output_dest};
use crate::{
    Cable, Command, ConsoleCommand, CreateOptions, CreateSource, CreateTarget, DeviceKey,
    INTERFACE_KEY, ModelError, SocketRef, WorkflowCommand, rules,
};
use atomik_device_sdk::DeviceKind;

impl Cx<'_, '_> {
    /// How a device is named in a message: its alias, the `$ref` that made it, or `interface`.
    fn named(&self, key: &DeviceKey) -> String {
        if key.0 == INTERFACE_KEY {
            return INTERFACE_KEY.to_owned();
        }
        if let Some(t) = self.env.aliases.track_alias(key) {
            return t;
        }
        if let Some(d) = self.env.aliases.device_alias(key) {
            return d;
        }
        self.refs
            .iter()
            .find(|(_, t)| matches!(t, RefTarget::Device(k) if k == key))
            .map_or_else(
                || "a device made by this proposal".to_owned(),
                |(n, _)| n.clone(),
            )
    }

    /// A socket as `d12.out_l`.
    fn port_text(&self, at: &SocketRef) -> String {
        format!("{}.{}", self.named(&at.device), at.socket)
    }

    /// A model error as a sentence that names the sockets of `ends` by alias.
    fn say(&self, e: ModelError, ends: &[&SocketRef]) -> String {
        let mut text = e.to_string();
        for at in ends {
            text = text.replace(&at.to_string(), &format!("`{}`", self.port_text(at)));
        }
        text
    }

    /// A socket of a device by the op's words; it must exist.
    fn socket_ref(&self, p: &PortRef) -> R<SocketRef> {
        let device = if p.device.trim() == INTERFACE_KEY {
            DeviceKey(INTERFACE_KEY.to_owned())
        } else {
            self.device(&p.device)?
        };
        let at = SocketRef {
            device: device.clone(),
            socket: p.port.trim().to_owned(),
        };
        if rules::socket(self.rack(), self.registry(), &at).is_ok() {
            return Ok(at);
        }
        if device.0 == INTERFACE_KEY {
            let rack = self.rack();
            return Err(format!(
                "the interface has no socket `{}`: its sources are in_1..in_{} and its outputs out_1..out_{}",
                at.socket, rack.input_channels, rack.output_channels
            ));
        }
        let keys: Vec<&str> = self
            .rack()
            .device(&device)
            .and_then(|d| self.registry().descriptor(&d.type_id))
            .map(|d| d.sockets.iter().map(|s| s.key).collect())
            .unwrap_or_default();
        let more = if keys.len() > 16 { ", ..." } else { "" };
        Err(format!(
            "`{}` has no socket `{}` (it has {}{more}; `get_device` lists them)",
            p.device,
            at.socket,
            keys.iter().take(16).copied().collect::<Vec<_>>().join(", ")
        ))
    }

    fn touch_ends(&mut self, ends: &[&SocketRef]) {
        for at in ends {
            if at.device.0 != INTERFACE_KEY {
                self.out.touches.devices.insert(at.device.clone());
            }
        }
    }

    pub(super) fn connect(&mut self, from: &PortRef, to: &PortRef) -> R<()> {
        let (from, to) = (self.socket_ref(from)?, self.socket_ref(to)?);
        let cable = Cable {
            from: from.clone(),
            to: to.clone(),
        };
        let ends = [&from, &to];
        self.doc
            .apply(Command::Connect(cable.clone()), self.env.registry)
            .map_err(|e| self.say(e, &ends))?;
        self.out.commands.push(Command::Connect(cable.clone()));
        self.made.insert(cable);
        self.touch_ends(&ends);
        Ok(())
    }

    pub(super) fn disconnect(&mut self, to: &PortRef, from: Option<&PortRef>) -> R<()> {
        let to = self.socket_ref(to)?;
        let (_, direction) =
            rules::socket(self.rack(), self.registry(), &to).map_err(|e| e.to_string())?;
        if !direction.is_input() {
            return Err(format!(
                "`{}` is an output: name the input end of the cable (the socket that is fed)",
                self.port_text(&to)
            ));
        }
        let cables: Vec<Cable> = self
            .rack()
            .cables
            .iter()
            .filter(|c| c.to == to)
            .cloned()
            .collect();
        let cable = match cables.as_slice() {
            [] => {
                return Err(format!(
                    "`{}` is not connected: there is nothing to disconnect",
                    self.port_text(&to)
                ));
            }
            [one] => one.clone(),
            several => {
                return Err(format!(
                    "`{}` is fed by {} cables (a summing input): route the strips with route_to_bus instead of cutting it",
                    self.port_text(&to),
                    several.len()
                ));
            }
        };
        if let Some(expected) = from {
            let expected = self.socket_ref(expected)?;
            if cable.from != expected {
                return Err(format!(
                    "`{}` is fed from `{}`, not from `{}`",
                    self.port_text(&to),
                    self.port_text(&cable.from),
                    self.port_text(&expected)
                ));
            }
        }
        // The user's cable, unless an earlier op of this compile made it.
        let users = !self.made.remove(&cable);
        self.doc
            .apply(Command::Disconnect { to: to.clone() }, self.env.registry)
            .map_err(|e| self.say(e, &[&to]))?;
        self.out
            .commands
            .push(Command::Disconnect { to: to.clone() });
        if users {
            self.out.destructive = true;
        }
        self.touch_ends(&[&cable.from, &to]);
        Ok(())
    }

    /// A mixer strip by the op's words: a track (its channel), or a channel or a bus.
    fn strip(&self, text: &str) -> R<DeviceKey> {
        let key = self.device(text)?;
        let console = &self.rack().console;
        if self.rack().song.track(&key).is_some() {
            return console
                .channel_of(&key)
                .map(|c| c.channel.clone())
                .ok_or_else(|| format!("`{text}` has no mixer channel"));
        }
        if console.channel_index(&key).is_some() || console.bus_index(&key).is_some() {
            return Ok(key);
        }
        Err(format!(
            "`{text}` is not a track, a mixer channel or a bus (the summary's MIXER and BUSES lines list them)"
        ))
    }

    /// Where a bus (`master`, a bus alias or a `$ref`) is.
    fn bus_dest(&self, text: &str) -> R<OutputDest> {
        if text.trim().eq_ignore_ascii_case("master") {
            return Ok(OutputDest::Master);
        }
        let key = self.device(text)?;
        if self.rack().console.bus_index(&key).is_none() {
            return Err(format!(
                "`{text}` is not a bus (use a bus from the BUSES line, a $ref of create_bus, or `master`)"
            ));
        }
        Ok(OutputDest::Bus(key))
    }

    fn touch_strip(&mut self, strip: &DeviceKey) {
        self.out.touches.devices.insert(strip.clone());
        let source = self
            .rack()
            .console
            .channel_index(strip)
            .and_then(|i| self.rack().console.channels[i].source.clone());
        if let Some(track) = source.filter(|s| self.rack().song.track(s).is_some()) {
            self.touch_track(&track);
        }
    }

    pub(super) fn create_bus(
        &mut self,
        name: &str,
        tracks: &[String],
        reference: Option<&str>,
    ) -> R<()> {
        let name = clean_name("bus", name, MAX_BUS_NAME_CHARS)?;
        self.check_ref(reference)?;
        let mut strips: Vec<DeviceKey> = Vec::new();
        for t in tracks {
            let strip = self.strip(t)?;
            if strips.contains(&strip) {
                return Err(format!("`{t}` is listed twice"));
            }
            strips.push(strip);
        }
        let key = new_bus_key(self.rack());
        let command = if strips.is_empty() {
            Command::Console(ConsoleCommand::CreateBus {
                name,
                dest: OutputDest::Master,
            })
        } else {
            Command::Console(ConsoleCommand::RouteToNewBus {
                strips: strips.clone(),
                name,
            })
        };
        self.apply(command)?;
        if self.rack().console.bus_index(&key).is_none() {
            return Err("the bus was not made".to_owned());
        }
        self.define(reference, RefTarget::Device(key.clone()))?;
        self.out.touches.devices.insert(key);
        for s in &strips {
            self.touch_strip(s);
        }
        Ok(())
    }

    pub(super) fn route_to_bus(&mut self, strip: &str, bus: &str) -> R<()> {
        let key = self.strip(strip)?;
        let dest = self.bus_dest(bus)?;
        if output_dest(self.rack(), &key) == dest {
            return Err(format!(
                "`{strip}` already plays into `{bus}`: nothing to change"
            ));
        }
        self.apply(Command::Console(ConsoleCommand::SetOutput {
            strip: key.clone(),
            dest: dest.clone(),
        }))?;
        self.touch_strip(&key);
        if let OutputDest::Bus(b) = dest {
            self.out.touches.devices.insert(b);
        }
        Ok(())
    }

    pub(super) fn add_return(
        &mut self,
        type_id: &str,
        name: Option<&str>,
        reference: Option<&str>,
    ) -> R<()> {
        self.built_in(
            type_id,
            &[DeviceKind::Effect, DeviceKind::Utility],
            "a built-in effect",
        )?;
        let name = name
            .map(|n| clean_name("device", n, super::MAX_DEVICE_NAME))
            .transpose()?;
        self.check_ref(reference)?;
        if self.rack().console.master.is_none() {
            return Err("the song has no master section yet: add a track first".to_owned());
        }
        if self.rack().console.returns.iter().all(Option::is_some) {
            return Err(format!(
                "all {FX_SLOTS} send returns are in use: reuse one of the RETURNS, or remove one"
            ));
        }
        let key = rules::generate_key(self.rack(), type_id);
        let create = Command::Workflow(WorkflowCommand::CreateEffect {
            source: CreateSource::Type(type_id.to_owned()),
            target: CreateTarget::Master,
            key: Some(key.clone()),
            options: CreateOptions {
                route: true,
                skip_track: true,
                disarm: Vec::new(),
            },
        });
        self.scratch(&create)?;
        if !self
            .rack()
            .console
            .returns
            .iter()
            .any(|r| r.as_ref() == Some(&key))
        {
            return Err(format!(
                "`{type_id}` cannot go on a send return (a return effect needs stereo audio in and out)"
            ));
        }
        let mut commands = vec![create];
        if let Some(n) = name {
            let rename = Command::Rename {
                key: key.clone(),
                name: n,
            };
            self.scratch(&rename)?;
            commands.push(rename);
        }
        self.out.commands.extend(commands);
        self.define(reference, RefTarget::Device(key.clone()))?;
        self.out.touches.devices.insert(key);
        Ok(())
    }

    /// The send slot (`1..=8`) a `set_mix` send names, by `slot` or by the effect on the return.
    pub(super) fn send_slot(&self, s: &SendSpec) -> R<u8> {
        match (s.slot, s.to.as_deref()) {
            (Some(n), None) if (1..=FX_SLOTS).contains(&usize::from(n)) => Ok(n),
            (Some(_), None) => Err(format!("a send slot is 1..={FX_SLOTS}")),
            (None, Some(to)) => {
                let key = self.device(to)?;
                let at = self
                    .rack()
                    .console
                    .returns
                    .iter()
                    .position(|r| r.as_ref() == Some(&key))
                    .ok_or_else(|| {
                        format!(
                            "`{to}` is not on a send return (the RETURNS line lists them; add_return puts an effect on one)"
                        )
                    })?;
                Ok(u8::try_from(at + 1).unwrap_or(1))
            }
            _ => Err("a send names its return with exactly one of `slot` or `to`".to_owned()),
        }
    }

    pub(super) fn sidechain(&mut self, effect: &str, source: &str, pre_fader: bool) -> R<()> {
        let target = self.device(effect)?;
        let desc = self
            .rack()
            .device(&target)
            .and_then(|d| self.registry().descriptor(&d.type_id))
            .ok_or_else(|| format!("`{effect}` has no ports the app knows"))?;
        if desc.socket_by_key("sc_in_l").is_none() || desc.socket_by_key("sc_in_r").is_none() {
            return Err(format!(
                "`{effect}` has no sidechain input (compressors, gates, duckers and some reverbs have one; `get_device` lists the ports)"
            ));
        }
        let has_switch = desc.param_by_key("sc_enable").is_some();
        let strip = self.strip(source)?;
        let tap = if pre_fader { "parallel_out" } else { "out" };
        let strip_desc = self
            .rack()
            .device(&strip)
            .and_then(|d| self.registry().descriptor(&d.type_id))
            .ok_or_else(|| format!("`{source}` has no ports the app knows"))?;
        if strip_desc.socket_by_key(&format!("{tap}_l")).is_none() {
            return Err(format!("`{source}` has no pre-fader tap to key from"));
        }
        if let Some(c) = self
            .rack()
            .cables
            .iter()
            .find(|c| c.to.device == target && c.to.socket.starts_with("sc_in_"))
        {
            return Err(format!(
                "`{effect}` already has a sidechain source (`{}`): disconnect its sc_in_l and sc_in_r first (that removes a cable the song had)",
                self.port_text(&c.from)
            ));
        }
        for side in ["l", "r"] {
            let from = SocketRef {
                device: strip.clone(),
                socket: format!("{tap}_{side}"),
            };
            let to = SocketRef {
                device: target.clone(),
                socket: format!("sc_in_{side}"),
            };
            let cable = Cable {
                from: from.clone(),
                to: to.clone(),
            };
            self.doc
                .apply(Command::Connect(cable.clone()), self.env.registry)
                .map_err(|e| match e {
                    ModelError::BadCable(_) => format!(
                        "`{effect}` cannot be keyed from `{source}`: `{source}` plays through `{effect}`, so the key would loop back into it"
                    ),
                    other => self.say(other, &[&from, &to]),
                })?;
            self.out.commands.push(Command::Connect(cable.clone()));
            self.made.insert(cable);
        }
        if has_switch {
            let on = Command::SetParam {
                key: target.clone(),
                param: "sc_enable".to_owned(),
                value: 1.0,
                merge: None,
            };
            self.apply(on)?;
        }
        self.out.touches.devices.insert(target);
        self.touch_strip(&strip);
        Ok(())
    }
}
