//! The parameter lanes of the open note clip in the piano roll's lower area.
//!
//! The PARAM chip of the controller area switches it to the clip's device-parameter lanes (a
//! cutoff sweep, a send level; see `atomik_model::param_lane`), drawn on the roll's own time axis
//! and edited with the gestures of the controller lanes: a press on empty space adds a point and
//! the drag draws freehand (one point per grid step the pointer crosses), a press on a point
//! drags it, the eraser or the secondary button deletes it, Ctrl or Cmd toggles its curve (ramp
//! or step) and the THIN chip simplifies the lane (the cleanup of the automation lanes). A
//! straight line is two ramp points. The values are plain, in the range of the parameter and
//! mapped by its taper (a log parameter draws on a log scale). The "< LANE >" chip steps through
//! the clip's lanes, "+ LANE" adds a lane for the control touched last.
//!
//! Every edit is one `SongCommand::SetClipParamLanes` with the whole, canonical lane list (a drag
//! reuses one merge id, so it is one undo step).

use super::{DRAG_THRESHOLD, Drag, PianoRollView};
use crate::action::UiAction;
use crate::canvas::{Align, Canvas, TextRun, pt};
use crate::controller_lane::{self as cl, Chip, Part};
use crate::event::{Modifiers, PointerButton};
use crate::seq_paint as sp;
use crate::viewport::Tool;
use atomik_core::ParamDescriptor;
use atomik_device_sdk::Registry;
use atomik_model::automation_rec::thin_points;
use atomik_model::param_lane::canonical_params;
use atomik_model::{AutomationPoint, Command, Curve, ParamLane, RackDoc, SongCommand};
use vello::kurbo::{BezPath, Point, Rect, Stroke};

/// What the roll knows of one parameter lane of the open clip: the parameter's range and taper,
/// and the text of the lane chip.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct ParamInfo {
    /// The parameter, `None` when the device or the parameter is gone (the lane plays nothing).
    pub desc: Option<ParamDescriptor>,
    /// "Device - Parameter".
    pub label: String,
}

/// A point drag or a freehand draw in a parameter lane.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct ParamDrag {
    /// The clip's lanes at the press (a point drag derives every step from them).
    pub original: Vec<ParamLane>,
    /// The lanes as last sent.
    pub current: Vec<ParamLane>,
    /// The lane being edited.
    pub lane: usize,
    /// The point dragged, `None` when drawing.
    pub grabbed: Option<usize>,
    pub start: Point,
    pub merge: u64,
    pub moved: bool,
}

/// The labels and descriptors of the lanes of a clip, read from the rack.
pub(super) fn infos(lanes: &[ParamLane], doc: &RackDoc, registry: &Registry) -> Vec<ParamInfo> {
    lanes
        .iter()
        .map(|l| {
            let found = doc
                .resolve(&l.device)
                .and_then(|d| registry.get(&d.type_id))
                .map(|f| f.descriptor);
            let desc = found.and_then(|d| atomik_model::lane_param(d, &l.param).copied());
            let label = match (found, &desc) {
                (Some(d), Some(p)) => format!("{} - {}", d.name, p.name),
                _ => format!("{} - {} (missing)", l.device, l.param),
            };
            ParamInfo { desc, label }
        })
        .collect()
}

/// `points` with a point at `tick` set to `value` and `curve` (one already there is replaced);
/// the index of the point.
pub(super) fn set_point(
    points: &[AutomationPoint],
    tick: i64,
    value: f32,
    curve: Curve,
) -> (Vec<AutomationPoint>, usize) {
    let mut out = points.to_vec();
    let p = AutomationPoint { tick, value, curve };
    let i = out.partition_point(|q| q.tick < tick);
    if out.get(i).is_some_and(|q| q.tick == tick) {
        out[i] = p;
    } else {
        out.insert(i, p);
    }
    (out, i)
}

/// `points` with point `index` moved to `tick` and `value`, keeping its curve.
pub(super) fn move_point(
    points: &[AutomationPoint],
    index: usize,
    tick: i64,
    value: f32,
) -> (Vec<AutomationPoint>, usize) {
    let curve = points.get(index).map_or(Curve::Linear, |p| p.curve);
    let mut without = points.to_vec();
    if index < without.len() {
        without.remove(index);
    }
    set_point(&without, tick, value, curve)
}

/// `lanes` with lane `lane` carrying `points` (the lane goes when they are empty).
pub(super) fn with_points(
    lanes: &[ParamLane],
    lane: usize,
    points: Vec<AutomationPoint>,
) -> Vec<ParamLane> {
    let mut out = lanes.to_vec();
    if let Some(l) = out.get_mut(lane) {
        l.points = points;
    }
    canonical_params(out)
}

impl PianoRollView {
    /// Whether the lower area shows the clip's parameter lanes.
    pub fn params_open(&self) -> bool {
        self.ctl_shown() && self.ctl.params
    }

    /// Shows the clip's parameter lanes in the lower area (opening it), or goes back to the
    /// controller lanes.
    pub fn set_params_open(&mut self, on: bool) {
        // The lanes belong to clips: the track mode has none.
        if on && self.track.is_some() {
            return;
        }
        if on {
            self.set_controllers_open(true);
            self.set_controllers_folded(false);
        }
        self.ctl.params = on;
        if on {
            self.ctl.messages = false;
        }
        self.ctl_sel.clear();
        self.repaint = true;
    }

    /// The point of the parameter area at content `tick` and plain `value` of lane `lane` (tests
    /// press and drag there); `None` when the lane or its parameter is not known.
    pub fn param_point(&self, lane: usize, tick: i64, value: f32) -> Option<Point> {
        let desc = self.param_desc(lane)?;
        Some(Point::new(
            self.axis.tick_to_x(tick),
            self.param_y(&desc, value),
        ))
    }

    /// The parameter lane shown: the index among the clip's lanes, kept inside them.
    pub fn param_lane_shown(&self) -> Option<usize> {
        let n = self.clip.as_ref().map_or(0, |c| c.param_lanes.len());
        (n > 0).then(|| self.ctl.param.min(n - 1))
    }

    /// The text of the "< LANE >" chip: the lane shown, or a hint when the clip has none.
    pub(super) fn param_chip_text(&self) -> String {
        match self.param_lane_shown().and_then(|i| self.param_info.get(i)) {
            Some(info) => format!("< {} >", info.label),
            None => "no parameter lane".to_owned(),
        }
    }

    /// The descriptor of the lane shown, when its device and parameter are in the rack.
    fn param_desc(&self, lane: usize) -> Option<ParamDescriptor> {
        self.param_info.get(lane).and_then(|i| i.desc)
    }

    /// The points of the lane shown.
    pub(super) fn param_points(&self) -> &[AutomationPoint] {
        self.param_lane_shown()
            .and_then(|i| self.clip.as_ref().map(|c| &c.param_lanes[i]))
            .map_or(&[], |l| l.points.as_slice())
    }

    /// Steps the lane shown with the arrows of the lane chip.
    pub(super) fn param_step(&mut self, part: Part) {
        let n = self.clip.as_ref().map_or(0, |c| c.param_lanes.len());
        if n == 0 {
            return;
        }
        let at = self.param_lane_shown().unwrap_or(0);
        self.ctl.param = match part {
            Part::Down => (at + n - 1) % n,
            Part::Body => at,
            Part::Up => (at + 1) % n,
        };
        self.ctl_sel.clear();
        self.repaint = true;
    }

    /// One `SetClipParamLanes` for the open clip.
    fn param_command(&self, lanes: Vec<ParamLane>, merge: Option<u64>) -> Option<UiAction> {
        Some(UiAction::Command(Command::Song(
            SongCommand::SetClipParamLanes {
                clip: self.clip_id?,
                lanes,
                merge,
            },
        )))
    }

    /// The content tick a point lands on (see `ctl_tick`).
    fn param_tick(&self, x: f64, modifiers: Modifiers) -> i64 {
        self.ctl_tick(x, modifiers)
    }

    /// The y of a plain value in the body.
    fn param_y(&self, desc: &ParamDescriptor, value: f32) -> f64 {
        let (top, h) = self.ctl_range();
        top + (1.0 - f64::from(desc.to_normalized(value)).clamp(0.0, 1.0)) * h
    }

    /// The plain value at `y`, on the parameter's taper and step.
    fn param_value_at(&self, desc: &ParamDescriptor, y: f64) -> f32 {
        let (top, h) = self.ctl_range();
        let n = (1.0 - (y - top) / h.max(1.0)).clamp(0.0, 1.0) as f32;
        desc.from_normalized(n)
    }

    /// A press in the parameter lane's body.
    pub(super) fn param_down(
        &mut self,
        pos: Point,
        button: PointerButton,
        modifiers: Modifiers,
        tool: Tool,
        out: &mut Vec<UiAction>,
    ) {
        let primary = button == PointerButton::Primary;
        let (Some(lane), Some(clip)) = (self.param_lane_shown(), self.clip.as_ref()) else {
            return;
        };
        let Some(desc) = self.param_desc(lane) else {
            return;
        };
        let lanes = clip.param_lanes.clone();
        self.ctl_focus = true;
        let axis = self.axis;
        let hit = cl::nearest_point(
            &lanes[lane].points,
            |p| (axis.tick_to_x(p.tick), self.param_y(&desc, p.value)),
            pos.x,
            pos.y,
        );
        match hit {
            Some(i) if !primary || tool == Tool::Eraser => {
                self.ctl_sel.clear();
                let mut pts = lanes[lane].points.clone();
                pts.remove(i);
                out.extend(self.param_command(with_points(&lanes, lane, pts), None));
            }
            Some(i) if modifiers.command() => {
                self.ctl_sel = [i].into_iter().collect();
                let mut pts = lanes[lane].points.clone();
                pts[i].curve = match pts[i].curve {
                    Curve::Linear | Curve::Bend(_) => Curve::Step,
                    Curve::Step => Curve::Linear,
                };
                out.extend(self.param_command(with_points(&lanes, lane, pts), None));
            }
            Some(i) => {
                self.ctl_sel = [i].into_iter().collect();
                let merge = self.merge_id();
                self.drag = Drag::Param(Box::new(ParamDrag {
                    current: lanes.clone(),
                    original: lanes,
                    lane,
                    grabbed: Some(i),
                    start: pos,
                    merge,
                    moved: false,
                }));
            }
            None if primary && matches!(tool, Tool::Select | Tool::Pencil) => {
                let tick = self.param_tick(pos.x, modifiers);
                let value = self.param_value_at(&desc, pos.y);
                let (pts, idx) = set_point(&lanes[lane].points, tick, value, self.ctl.new_curve());
                let next = with_points(&lanes, lane, pts);
                let merge = self.merge_id();
                out.extend(self.param_command(next.clone(), Some(merge)));
                self.ctl_sel = [idx].into_iter().collect();
                self.drag = Drag::Param(Box::new(ParamDrag {
                    original: lanes,
                    current: next,
                    lane,
                    grabbed: None,
                    start: pos,
                    merge,
                    moved: true,
                }));
            }
            None => {}
        }
    }

    /// A pointer move during a parameter drag: the grabbed point follows, or the stroke adds a
    /// point per grid step.
    pub(super) fn param_move(&mut self, pos: Point, modifiers: Modifiers, out: &mut Vec<UiAction>) {
        let tick = self.param_tick(pos.x, modifiers);
        let curve = self.ctl.new_curve();
        let id = self.clip_id;
        let Some(lane) = (match &self.drag {
            Drag::Param(d) => Some(d.lane),
            _ => None,
        }) else {
            return;
        };
        let Some(desc) = self.param_desc(lane) else {
            return;
        };
        let value = self.param_value_at(&desc, pos.y);
        let Drag::Param(d) = &mut self.drag else {
            return;
        };
        let (points, picked) = match d.grabbed {
            Some(g) => {
                d.moved |= pos.distance(d.start) > DRAG_THRESHOLD;
                if !d.moved {
                    return;
                }
                let base = d
                    .original
                    .get(lane)
                    .map_or(&[][..], |l| l.points.as_slice());
                move_point(base, g, tick, value)
            }
            None => {
                let base = d.current.get(lane).map_or(&[][..], |l| l.points.as_slice());
                set_point(base, tick, value, curve)
            }
        };
        // A drag derives from the lanes at the press; a drawn stroke adds to the last ones.
        let base = if d.grabbed.is_some() {
            &d.original
        } else {
            &d.current
        };
        let next = with_points(base, lane, points);
        if next != d.current {
            if let Some(clip) = id {
                out.push(UiAction::Command(Command::Song(
                    SongCommand::SetClipParamLanes {
                        clip,
                        lanes: next.clone(),
                        merge: Some(d.merge),
                    },
                )));
            }
            d.current = next;
            self.ctl_sel = [picked].into_iter().collect();
        }
        self.repaint = true;
    }

    /// Takes a drag back to what the lanes were at the press (a cancelled gesture).
    pub(super) fn param_cancel(&self, d: ParamDrag, out: &mut Vec<UiAction>) {
        if d.moved {
            out.extend(self.param_command(d.original, Some(d.merge)));
            out.push(UiAction::EndMerge);
        }
    }

    /// Deletes the selected points of the lane shown (Delete).
    pub(super) fn param_delete(&mut self) -> Vec<UiAction> {
        let Some(lane) = self.param_lane_shown() else {
            return Vec::new();
        };
        let Some(clip) = self.clip.as_ref() else {
            return Vec::new();
        };
        let lanes = clip.param_lanes.clone();
        let points: Vec<AutomationPoint> = lanes[lane]
            .points
            .iter()
            .enumerate()
            .filter(|(i, _)| !self.ctl_sel.contains(i))
            .map(|(_, p)| *p)
            .collect();
        self.ctl_sel.clear();
        self.ctl_focus = false;
        self.param_command(with_points(&lanes, lane, points), None)
            .into_iter()
            .collect()
    }

    /// Thins the lane shown with `fraction` of the parameter's range: the cleanup of the
    /// automation lanes, one undo step. Nothing when there is nothing to drop.
    pub(super) fn param_thin(&mut self, fraction: f32) -> Option<Vec<UiAction>> {
        let lane = self.param_lane_shown()?;
        let desc = self.param_desc(lane)?;
        let lanes = self.clip.as_ref()?.param_lanes.clone();
        let tolerance = fraction * (desc.max - desc.min).abs();
        let points = thin_points(&lanes[lane].points, tolerance);
        if points == lanes[lane].points {
            return None;
        }
        self.ctl_sel.clear();
        let next = with_points(&lanes, lane, points);
        Some(self.param_command(next, None).into_iter().collect())
    }

    /// The `+ LANE` chip: the app adds a lane for the control touched last.
    pub(super) fn param_add(&self, out: &mut Vec<UiAction>) {
        if let Some(clip) = self.clip_id {
            out.push(UiAction::AddClipParamLane { clip });
        }
    }

    /// What a press on a chip of the parameter mode does besides the editor's own state.
    pub(super) fn param_chip(&mut self, chip: Chip, part: Part, out: &mut Vec<UiAction>) -> bool {
        match chip {
            Chip::Lane => self.param_step(part),
            Chip::AddLane => self.param_add(out),
            Chip::Thin => {
                if let Some(a) = self.param_thin(self.ctl_thinning) {
                    out.extend(a);
                }
            }
            _ => return false,
        }
        true
    }

    /// Reads the lanes' parameters from the rack (when the open clip changed).
    pub(super) fn refresh_param_info(&mut self, doc: &RackDoc, registry: &Registry) {
        let info = self
            .clip
            .as_ref()
            .map(|c| infos(&c.param_lanes, doc, registry))
            .unwrap_or_default();
        if info != self.param_info {
            self.param_info = info;
            self.repaint = true;
        }
    }

    /// The lane body of the parameter mode: the side panel with the parameter's range and the
    /// points of the lane shown, joined by ramps and steps.
    pub(super) fn paint_params(&self, c: &mut dyn Canvas, body: Rect) {
        let st = &self.st;
        let t = &st.base;
        let (top, h) = self.ctl_range();
        let side = Rect::new(self.bounds.x0, body.y0, body.x0, body.y1);
        sp::rect(c, side, st.header);
        let Some(lane) = self.param_lane_shown() else {
            sp::label(
                c,
                "Touch a control, then + LANE",
                body.center().x,
                body.center().y + 3.0,
                9.0,
                t.text_muted,
                Align::Center,
            );
            return;
        };
        let desc = self.param_desc(lane);
        if let Some(d) = &desc {
            for (value, y) in [(d.max, top + 7.0), (d.min, top + h)] {
                sp::label(
                    c,
                    &format!("{value:.2}"),
                    side.x1 - 5.0,
                    y,
                    8.0,
                    t.text_muted,
                    Align::End,
                );
            }
        }
        let points = self.param_points();
        let axis = self.axis;
        let Some(d) = desc else {
            sp::label(
                c,
                "The device or the parameter is gone: this lane plays nothing",
                body.center().x,
                body.center().y + 3.0,
                9.0,
                t.text_muted,
                Align::Center,
            );
            return;
        };
        let xy = |p: &AutomationPoint| pt(axis.tick_to_x(p.tick), self.param_y(&d, p.value));
        let mut path = BezPath::new();
        for (i, p) in points.iter().enumerate() {
            let q = xy(p);
            if i == 0 {
                path.move_to(pt(body.x0, q.y));
                path.line_to(q);
            } else {
                let prev = xy(&points[i - 1]);
                match points[i - 1].curve {
                    Curve::Step => {
                        path.line_to(pt(q.x, prev.y));
                        path.line_to(q);
                    }
                    _ => path.line_to(q),
                }
            }
        }
        if let Some(last) = points.last() {
            path.line_to(pt(body.x1, xy(last).y));
        }
        c.stroke(&path.into(), &Stroke::new(1.5), &self.accent.into());
        for (i, p) in points.iter().enumerate() {
            let q = xy(p);
            let sel = self.ctl_sel.contains(&i);
            let r = if sel { 3.5 } else { 2.5 };
            sp::rect(
                c,
                Rect::new(q.x - r, q.y - r, q.x + r, q.y + r),
                if sel { t.highlight } else { self.accent },
            );
        }
        c.text(&TextRun::new(
            &self
                .param_info
                .get(lane)
                .map_or_else(String::new, |i| i.label.clone()),
            pt(side.x0 + 8.0, side.center().y + 3.0),
            8.0,
            t.text,
        ));
    }
}
