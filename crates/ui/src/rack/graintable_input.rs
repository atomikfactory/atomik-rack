//! Pointer handling of the Graintable panel (the maths is in [`crate::graintable_panel`]).
//!
//! The envelope displays: a drag of a breakpoint sets its params (the attack and the release a
//! time, the decay a time and the sustain level). The drag always sends the same params as one
//! batch under one merge id, which is what lets the model fold the batches into one undo step,
//! and the release closes it. Escape puts the values of the press back. A double click on a
//! breakpoint puts its params back to their defaults, one undo step.

use super::{Drag, RackView, UiAction};
use crate::event::PointerButton;
use crate::graintable_panel::{
    ENVELOPES, EnvPoint, env_descriptors, env_inner, env_key, env_points, env_values, moved,
    pick_point, point_defaults,
};
use atomik_model::{Command, DeviceKey};
use vello::kurbo::{Point, Rect, Vec2};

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
        if button != PointerButton::Primary || env >= ENVELOPES.len() {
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

    // ------------------------------------------------------------------ geometry for hosts and tests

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
