//! Pointer handling of the Graintable panel (the maths is in [`crate::graintable_panel`]).
//!
//! The envelope displays: a drag of a breakpoint sets its params (the attack and the release a
//! time, the decay a time and the sustain level). The drag always sends the same params as one
//! batch under one merge id, which is what lets the model fold the batches into one undo step,
//! and the release closes it. Escape puts the values of the press back. A double click on a
//! breakpoint puts its params back to their defaults, one undo step.
//!
//! The position views: a press sets the slot's position to the place under the pointer and a drag
//! moves it, as one undo step (every change shares a merge id and the release closes it).
//! Escape puts the value the press found back. A slot that is off takes no press.

use super::{Drag, RackView, UiAction, param_cmd};
use crate::event::PointerButton;
use crate::graintable_panel::{
    ENVELOPES, EnvPoint, ViewKind, env_descriptors, env_inner, env_key, env_points, env_values,
    moved, pick_point, point_defaults, slot_view, view_position_at,
};
use atomik_model::{Command, DeviceKey};
use vello::kurbo::{Point, Rect, Vec2};

/// The first `Hit::Graintable` number of the position views: slot A is this, slot B the next.
pub(super) const VIEW_HIT: u8 = ENVELOPES.len() as u8;

/// State of a drag on a position view.
#[derive(Debug, Clone)]
pub(super) struct ViewDrag {
    dev: usize,
    slot: usize,
    kind: ViewKind,
    merge: u64,
    /// The position the press found.
    start: f32,
    /// The last position sent.
    value: f32,
}

/// The param a position view sets.
fn position_key(slot: usize) -> &'static str {
    if slot == 0 {
        "slot_a.position"
    } else {
        "slot_b.position"
    }
}

/// State of a breakpoint drag.
#[derive(Debug, Clone)]
pub(super) struct GraintableDrag {
    dev: usize,
    env: usize,
    point: EnvPoint,
    merge: u64,
    /// Breakpoint position minus pointer position at the press, rack coordinates.
    grab: Vec2,
    /// The params the drag sets, with their values at the press.
    start: Vec<(&'static str, f32)>,
    /// The values as last sent.
    last: Vec<(&'static str, f32)>,
}

/// The batch that sets `values` of envelope `env`.
fn commands(
    key: &DeviceKey,
    env: usize,
    values: &[(&'static str, f32)],
    merge: Option<u64>,
) -> UiAction {
    UiAction::Command(Command::Batch(
        values
            .iter()
            .map(|(field, value)| Command::SetParam {
                key: key.clone(),
                param: env_key(env, field),
                value: *value,
                merge,
            })
            .collect(),
    ))
}

impl RackView {
    /// The envelope drawing area of envelope `env` of device `i`, rack coordinates.
    fn graintable_env_area(&self, i: usize, env: usize) -> Option<Rect> {
        let d = self.devices.get(i)?;
        let panel = d.spec.graintable?;
        Some(env_inner(*panel.envelopes.get(env)?) + d.offset())
    }

    /// The values of envelope `env` of device `i`.
    fn graintable_env(&self, i: usize, env: usize) -> Option<[f32; 4]> {
        let d = self.devices.get(i)?;
        Some(env_values(d.device.as_ref()?, &d.desc?, env))
    }

    /// A press on an envelope display of the Graintable panel of device `i`.
    pub(super) fn graintable_down(
        &mut self,
        i: usize,
        env: usize,
        rp: Point,
        button: PointerButton,
        clicks: u8,
        out: &mut Vec<UiAction>,
    ) {
        self.select(i, out);
        if button != PointerButton::Primary {
            return;
        }
        if env >= usize::from(VIEW_HIT) {
            self.graintable_view_down(i, env - usize::from(VIEW_HIT), rp, out);
            return;
        }
        if env >= ENVELOPES.len() {
            return;
        }
        let (Some(inner), Some(v), Some(desc)) = (
            self.graintable_env_area(i, env),
            self.graintable_env(i, env),
            self.devices.get(i).and_then(|d| d.desc),
        ) else {
            return;
        };
        let Some(params) = env_descriptors(&desc, env) else {
            return;
        };
        let pts = env_points(&params, v, inner);
        let Some(point) = pick_point(&pts, rp) else {
            return;
        };
        let key = self.devices[i].key.clone();
        if clicks >= 2 {
            out.push(commands(&key, env, &point_defaults(&params, point), None));
            self.repaint = true;
            return;
        }
        let at = match point {
            EnvPoint::Attack => pts.attack,
            EnvPoint::Decay => pts.decay,
            EnvPoint::Release => pts.release,
        };
        let start: Vec<(&'static str, f32)> = point_defaults(&params, point)
            .into_iter()
            .map(|(field, _)| {
                let k = match field {
                    "attack" => 0,
                    "decay" => 1,
                    "sustain" => 2,
                    _ => 3,
                };
                (field, v[k])
            })
            .collect();
        let merge = self.next_merge;
        self.next_merge += 1;
        self.drag = Drag::Graintable(GraintableDrag {
            dev: i,
            env,
            point,
            merge,
            grab: at - rp,
            last: start.clone(),
            start,
        });
        self.repaint = true;
    }

    /// The pointer moves during a breakpoint drag.
    pub(super) fn graintable_move(
        &mut self,
        mut d: GraintableDrag,
        rp: Point,
        out: &mut Vec<UiAction>,
    ) {
        let (Some(inner), Some(v), Some(desc)) = (
            self.graintable_env_area(d.dev, d.env),
            self.graintable_env(d.dev, d.env),
            self.devices.get(d.dev).and_then(|x| x.desc),
        ) else {
            self.drag = Drag::Graintable(d);
            return;
        };
        if let Some(params) = env_descriptors(&desc, d.env) {
            let new = moved(&params, v, inner, d.point, rp + d.grab);
            let same = new.len() == d.last.len()
                && new
                    .iter()
                    .zip(&d.last)
                    .all(|(a, b)| a.1.to_bits() == b.1.to_bits());
            if !same {
                // Always the same params, so the model folds the batches into one step.
                let key = self.devices[d.dev].key.clone();
                out.push(commands(&key, d.env, &new, Some(d.merge)));
                d.last = new;
                self.repaint = true;
            }
        }
        self.drag = Drag::Graintable(d);
    }

    /// Escape during a breakpoint drag: puts the values of the press back.
    pub(super) fn graintable_cancel(&mut self, d: &GraintableDrag, out: &mut Vec<UiAction>) {
        if d.last != d.start {
            let key = self.devices[d.dev].key.clone();
            out.push(commands(&key, d.env, &d.start, Some(d.merge)));
        }
        out.push(UiAction::EndMerge);
    }

    /// The frame of the position view of slot `slot` of device `i` (rack coordinates) and what
    /// it shows now.
    fn graintable_view_area(&self, i: usize, slot: usize) -> Option<(Rect, ViewKind)> {
        let d = self.devices.get(i)?;
        let panel = d.spec.graintable?;
        let kind = slot_view(d.device.as_ref()?, &d.desc?, slot).kind;
        Some((*panel.views.get(slot)? + d.offset(), kind))
    }

    /// A press on the position view of slot `slot` of device `i`: sets the position under the
    /// pointer.
    fn graintable_view_down(&mut self, i: usize, slot: usize, rp: Point, out: &mut Vec<UiAction>) {
        let Some((area, kind)) = self.graintable_view_area(i, slot) else {
            return;
        };
        let key = position_key(slot);
        let Some(p) = self.param_of_key(i, key) else {
            return;
        };
        if kind == ViewKind::Off {
            return;
        }
        let start = self.devices[i]
            .device
            .as_ref()
            .map_or(p.default, |dev| crate::widget::current_value(dev, p));
        let merge = self.next_merge;
        self.next_merge += 1;
        let value = p.clamp(view_position_at(area, kind, rp.x));
        out.push(param_cmd(&self.devices[i].key, key, value, Some(merge)));
        self.drag = Drag::GraintableView(ViewDrag {
            dev: i,
            slot,
            kind,
            merge,
            start,
            value,
        });
        self.repaint = true;
    }

    /// The pointer moves during a position view drag.
    pub(super) fn graintable_view_move(
        &mut self,
        mut v: ViewDrag,
        rp: Point,
        out: &mut Vec<UiAction>,
    ) {
        let key = position_key(v.slot);
        if let (Some((area, _)), Some(p)) = (
            self.graintable_view_area(v.dev, v.slot),
            self.param_of_key(v.dev, key),
        ) {
            let value = p.clamp(view_position_at(area, v.kind, rp.x));
            if value.to_bits() != v.value.to_bits() {
                out.push(param_cmd(
                    &self.devices[v.dev].key,
                    key,
                    value,
                    Some(v.merge),
                ));
                v.value = value;
                self.repaint = true;
            }
        }
        self.drag = Drag::GraintableView(v);
    }

    /// Escape during a position view drag: puts the position of the press back.
    pub(super) fn graintable_view_cancel(&mut self, v: &ViewDrag, out: &mut Vec<UiAction>) {
        if v.value.to_bits() != v.start.to_bits() {
            out.push(param_cmd(
                &self.devices[v.dev].key,
                position_key(v.slot),
                v.start,
                Some(v.merge),
            ));
        }
        out.push(UiAction::EndMerge);
    }

    // ------------------------------------------------------------------ geometry for hosts and tests

    /// The frame of the position view of slot `slot` (0 or 1) of the device at `key`
    /// (logical view coordinates), front side only.
    pub fn graintable_view_rect(&self, key: &DeviceKey, slot: usize) -> Option<Rect> {
        if self.flip != super::Flip::Front || slot > 1 {
            return None;
        }
        let i = self.device_index(key)?;
        let (area, _) = self.graintable_view_area(i, slot)?;
        let (a, b) = (
            self.rack_to_view(Point::new(area.x0, area.y0)),
            self.rack_to_view(Point::new(area.x1, area.y1)),
        );
        Some(Rect::new(a.x, a.y, b.x, b.y))
    }

    /// Centre of breakpoint `point` of envelope `env` (logical view coordinates), front side
    /// only.
    pub fn graintable_point_center(
        &self,
        key: &DeviceKey,
        env: usize,
        point: EnvPoint,
    ) -> Option<Point> {
        if self.flip != super::Flip::Front || env >= ENVELOPES.len() {
            return None;
        }
        let i = self.device_index(key)?;
        let inner = self.graintable_env_area(i, env)?;
        let v = self.graintable_env(i, env)?;
        let desc = self.devices[i].desc?;
        let params = env_descriptors(&desc, env)?;
        let p = env_points(&params, v, inner);
        let at = match point {
            EnvPoint::Attack => p.attack,
            EnvPoint::Decay => p.decay,
            EnvPoint::Release => p.release,
        };
        Some(self.rack_to_view(at))
    }
}
