//! Pointer handling of the Six-Op FM panel (the maths is in [`crate::fm6_panel`]).
//!
//! * The algorithm diagram: a click on an operator box switches that operator on or off, a click
//!   on its arrows or elsewhere on it steps to the next routing (right click: the previous one),
//!   the wheel steps too. Each is one undo step.
//! * The envelope displays: a drag of a breakpoint moves its level and its time together. The
//!   drag always sends the same two params as one batch under one merge id, which is what lets
//!   the model fold the batches into one undo step, and the release closes it. Escape puts the
//!   values of the press back. A double click on a breakpoint puts its level and time back to
//!   their defaults, one undo step.

use super::{Drag, RackView, UiAction};
use crate::event::PointerButton;
use crate::fm6_panel::{
    Fm6Panel, POINTS, box_at, env_inner, env_points, env_values, moved, op_key, pick_point,
};
use atomik_devices::fm6_synth::{ALGORITHM_COUNT, OPERATORS, algorithm};
use atomik_model::{Command, DeviceKey};
use vello::kurbo::{Point, Vec2};

/// The part of an Six-Op FM panel a hit stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fm6Part {
    /// The algorithm diagram (its boxes, arrows and the space between them).
    Diagram,
    /// The envelope display of operator `n` (0-based).
    Envelope(u8),
}

/// State of a breakpoint drag.
#[derive(Debug, Clone)]
pub(super) struct Fm6Drag {
    dev: usize,
    op: usize,
    point: usize,
    merge: u64,
    /// Breakpoint position minus pointer position at the press, rack coordinates.
    grab: Vec2,
    /// Level and time at the press.
    start: (f32, f32),
    /// Level and time as last sent.
    last: (f32, f32),
}

fn set(key: &DeviceKey, param: &str, value: f32, merge: Option<u64>) -> Command {
    Command::SetParam {
        key: key.clone(),
        param: param.to_owned(),
        value,
        merge,
    }
}

/// The two commands that set breakpoint `k` of operator `op`.
fn point_commands(
    key: &DeviceKey,
    op: usize,
    k: usize,
    value: (f32, f32),
    merge: Option<u64>,
) -> UiAction {
    UiAction::Command(Command::Batch(vec![
        set(key, &op_key(op, &format!("l{}", k + 1)), value.0, merge),
        set(key, &op_key(op, &format!("t{}", k + 1)), value.1, merge),
    ]))
}

impl RackView {
    fn fm6_panel(&self, i: usize) -> Option<Fm6Panel> {
        self.devices.get(i)?.spec.fm6
    }

    /// The envelope drawing area of operator `op` of device `i`, rack coordinates.
    fn fm6_env_area(&self, i: usize, op: usize) -> Option<vello::kurbo::Rect> {
        let d = self.devices.get(i)?;
        let panel = d.spec.fm6?;
        Some(env_inner(*panel.envelopes.get(op)?) + d.offset())
    }

    /// The current algorithm of device `i`.
    fn fm6_algorithm(&self, i: usize) -> Option<usize> {
        let d = self.devices.get(i)?;
        let desc = d.desc?;
        let p = desc.param_by_key("algorithm")?;
        Some(
            crate::widget::current_value(d.device.as_ref()?, p)
                .round()
                .max(0.0) as usize,
        )
    }

    /// Steps device `i` to the next (`+1`) or previous routing, wrapping at the ends.
    pub(super) fn fm6_step_algorithm(&mut self, i: usize, dir: i32, out: &mut Vec<UiAction>) {
        let Some(now) = self.fm6_algorithm(i) else {
            return;
        };
        let n = ALGORITHM_COUNT as i32;
        let next = (now as i32 + dir.signum()).rem_euclid(n);
        out.push(UiAction::Command(set(
            &self.devices[i].key,
            "algorithm",
            next as f32,
            None,
        )));
        self.repaint = true;
    }

    /// A press on the Six-Op FM panel of device `i`.
    pub(super) fn fm6_down(
        &mut self,
        i: usize,
        part: Fm6Part,
        rp: Point,
        button: PointerButton,
        clicks: u8,
        out: &mut Vec<UiAction>,
    ) {
        self.select(i, out);
        let Some(panel) = self.fm6_panel(i) else {
            return;
        };
        match part {
            Fm6Part::Diagram => {
                let off = self.devices[i].offset();
                let local = rp - off;
                if button == PointerButton::Secondary || panel.prev().contains(local) {
                    self.fm6_step_algorithm(i, -1, out);
                } else if panel.next().contains(local) {
                    self.fm6_step_algorithm(i, 1, out);
                } else if let Some(op) = self
                    .fm6_algorithm(i)
                    .and_then(|a| box_at(algorithm(a), panel.diagram_area(), local))
                {
                    self.fm6_toggle(i, op, out);
                } else {
                    self.fm6_step_algorithm(i, 1, out);
                }
            }
            Fm6Part::Envelope(op) => {
                if button == PointerButton::Primary {
                    self.fm6_env_down(i, usize::from(op), rp, clicks, out);
                }
            }
        }
    }

    /// Switches operator `op` of device `i` on or off.
    fn fm6_toggle(&mut self, i: usize, op: usize, out: &mut Vec<UiAction>) {
        let d = &self.devices[i];
        let (Some(desc), Some(device)) = (d.desc, d.device.as_ref()) else {
            return;
        };
        let key = op_key(op, "on");
        let Some(p) = desc.param_by_key(&key) else {
            return;
        };
        let on = crate::widget::current_value(device, p) >= 0.5;
        out.push(UiAction::Command(set(
            &d.key,
            &key,
            if on { 0.0 } else { 1.0 },
            None,
        )));
        self.repaint = true;
    }

    fn fm6_env_down(
        &mut self,
        i: usize,
        op: usize,
        rp: Point,
        clicks: u8,
        out: &mut Vec<UiAction>,
    ) {
        let (Some(inner), Some((l, t))) = (self.fm6_env_area(i, op), self.fm6_env(i, op)) else {
            return;
        };
        let Some(k) = pick_point(l, t, inner, rp) else {
            return;
        };
        let key = self.devices[i].key.clone();
        if clicks >= 2 {
            // Both params of the breakpoint back to their defaults.
            let defaults = self.devices[i].desc.and_then(|d| {
                let l = d.param_by_key(&op_key(op, &format!("l{}", k + 1)))?.default;
                let t = d.param_by_key(&op_key(op, &format!("t{}", k + 1)))?.default;
                Some((l, t))
            });
            if let Some(v) = defaults {
                out.push(point_commands(&key, op, k, v, None));
                self.repaint = true;
            }
            return;
        }
        let p = env_points(l, t, inner).stage[k];
        let merge = self.next_merge;
        self.next_merge += 1;
        self.drag = Drag::Fm6(Fm6Drag {
            dev: i,
            op,
            point: k,
            merge,
            grab: p - rp,
            start: (l[k], t[k]),
            last: (l[k], t[k]),
        });
        self.repaint = true;
    }

    /// The levels and times of operator `op` of device `i`.
    fn fm6_env(&self, i: usize, op: usize) -> Option<([f32; POINTS], [f32; POINTS])> {
        let d = self.devices.get(i)?;
        Some(env_values(d.device.as_ref()?, &d.desc?, op))
    }

    /// The pointer moves during a breakpoint drag.
    pub(super) fn fm6_move(&mut self, mut d: Fm6Drag, rp: Point, out: &mut Vec<UiAction>) {
        let (Some(inner), Some((l, t))) =
            (self.fm6_env_area(d.dev, d.op), self.fm6_env(d.dev, d.op))
        else {
            self.drag = Drag::Fm6(d);
            return;
        };
        let new = moved(l, t, inner, d.point, rp + d.grab);
        if new.0.to_bits() != d.last.0.to_bits() || new.1.to_bits() != d.last.1.to_bits() {
            // Always the same two params, so the model folds the batches into one step.
            let key = self.devices[d.dev].key.clone();
            out.push(point_commands(&key, d.op, d.point, new, Some(d.merge)));
            d.last = new;
            self.repaint = true;
        }
        self.drag = Drag::Fm6(d);
    }

    /// Escape during a breakpoint drag: puts the values of the press back.
    pub(super) fn fm6_cancel(&mut self, d: &Fm6Drag, out: &mut Vec<UiAction>) {
        if d.last != d.start {
            let key = self.devices[d.dev].key.clone();
            out.push(point_commands(&key, d.op, d.point, d.start, Some(d.merge)));
        }
        out.push(UiAction::EndMerge);
    }

    /// The wheel over the diagram steps the routing.
    pub(super) fn fm6_wheel(&mut self, i: usize, dir: f64, out: &mut Vec<UiAction>) {
        if dir != 0.0 {
            self.select(i, out);
            self.fm6_step_algorithm(i, if dir > 0.0 { -1 } else { 1 }, out);
        }
    }

    // ------------------------------------------------------------------ geometry for hosts and tests

    /// Centre of breakpoint `point` (0-based) of operator `op`'s envelope (logical view
    /// coordinates), front side only.
    pub fn fm6_point_center(&self, key: &DeviceKey, op: usize, point: usize) -> Option<Point> {
        if self.flip != super::Flip::Front || op >= OPERATORS || point >= POINTS {
            return None;
        }
        let i = self.device_index(key)?;
        let inner = self.fm6_env_area(i, op)?;
        let (l, t) = self.fm6_env(i, op)?;
        Some(self.rack_to_view(env_points(l, t, inner).stage[point]))
    }

    /// Centre of the box of operator `op` in the algorithm diagram (logical view coordinates),
    /// front side only.
    pub fn fm6_box_center(&self, key: &DeviceKey, op: usize) -> Option<Point> {
        if self.flip != super::Flip::Front {
            return None;
        }
        let i = self.device_index(key)?;
        let d = &self.devices[i];
        let panel = d.spec.fm6?;
        let alg = algorithm(self.fm6_algorithm(i)?);
        let b = crate::fm6_panel::diagram_boxes(alg, panel.diagram_area())
            .get(op)
            .copied()?;
        Some(self.rack_to_view(b.center() + d.offset()))
    }

    /// A point of the algorithm diagram that is no operator box nor an arrow (logical view
    /// coordinates): a click there steps to the next routing.
    pub fn fm6_diagram_free_point(&self, key: &DeviceKey) -> Option<Point> {
        if self.flip != super::Flip::Front {
            return None;
        }
        let i = self.device_index(key)?;
        let d = &self.devices[i];
        let panel = d.spec.fm6?;
        let area = panel.diagram_area();
        Some(self.rack_to_view(Point::new(area.x0 + 5.0, area.y1 - 4.0) + d.offset()))
    }

    /// Centre of an arrow of the algorithm diagram, `next` or previous (logical view
    /// coordinates), front side only.
    pub fn fm6_arrow_center(&self, key: &DeviceKey, next: bool) -> Option<Point> {
        if self.flip != super::Flip::Front {
            return None;
        }
        let i = self.device_index(key)?;
        let d = &self.devices[i];
        let panel = d.spec.fm6?;
        let r = if next { panel.next() } else { panel.prev() };
        Some(self.rack_to_view(r.center() + d.offset()))
    }
}
