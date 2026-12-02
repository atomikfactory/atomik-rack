//! The pattern offset box of the arrangement inspector: for the selected clips of a pattern lane
//! (the `pattern` lane of a step sequencer, a CV sequencer or a drum generator) a **PATTERN
//! OFFSET** field in steps after the Match button. While such a clip plays, its device starts the
//! pattern that many steps in (see `atomik_model::Clip::pattern_offset`).
//!
//! * The box only appears while a clip of a pattern lane is selected and the strip shows clips.
//! * An edit sets the value on every selected pattern clip (clips of other lanes are left alone),
//!   from 0 to [`PATTERN_OFFSET_MAX`]. With several clips that differ the box shows a dash.
//! * Press and drag vertically (Shift: slower), scroll, or double-click and type; one typed
//!   value, wheel notch or whole drag is one undo step (a drag sends its command on release).

use super::inspector::{FIELD_H, FIELDS, GAP, INSPECTOR_HEIGHT, MATCH_W};
use super::{ArrangementView, Drag};
use crate::action::UiAction;
use crate::canvas::Canvas;
use crate::event::{Key, Modifiers, PointerButton, UiEvent};
use crate::segment_field::{self as seg, FIELD_WIDTH};
use crate::step_drag::{PX_PER_STEP, StepDrag, wheel_steps};
use crate::text_field::TextField;
use atomik_model::song::PATTERN_OFFSET_MAX;
use atomik_model::{Clip, ClipId, Command, LaneKind, PATTERN_PARAM, SongCommand};
use vello::kurbo::{Point, Rect};

/// Width of the box.
const BOX_W: f64 = 96.0;
/// Characters of a typed offset.
const TEXT_MAX: usize = 2;
/// Pointer travel of a step of a drag held with Shift.
const FINE_PX: f64 = PX_PER_STEP * 3.0;

/// A drag on the box: the value is kept here until the release sends it.
#[derive(Debug, Clone)]
struct PatDrag {
    steps: StepDrag,
    value: i64,
    from: i64,
    ids: Vec<ClipId>,
}

/// The box's view state.
#[derive(Debug, Default)]
pub(super) struct PatternUi {
    drag: Option<PatDrag>,
    edit: Option<TextField>,
}

impl PatternUi {
    /// A value is being typed.
    pub(super) fn editing(&self) -> bool {
        self.edit.is_some()
    }
}

/// What the box shows over the selected pattern clips.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatternOffsetShown {
    /// No pattern clip is selected.
    Empty,
    /// The clips differ.
    Mixed,
    /// The same offset on every clip.
    Value(u8),
}

impl ArrangementView {
    /// The selected clips that sit on a pattern lane.
    fn pattern_clips(&self) -> Vec<&Clip> {
        self.selected_in_order()
            .into_iter()
            .filter(|c| {
                self.find_clip(c.id).is_some_and(|(t, l, _)| {
                    self.song
                        .tracks
                        .get(t)
                        .and_then(|t| t.lanes.get(l))
                        .is_some_and(
                            |l| matches!(&l.kind, LaneKind::Automation(p) if p == PATTERN_PARAM),
                        )
                })
            })
            .collect()
    }

    /// The rectangle of the pattern offset box: `None` while the strip is hidden, shows points,
    /// has no pattern clip selected or is too narrow for it.
    pub fn inspector_pattern_rect(&self) -> Option<Rect> {
        if !self.inspector_visible()
            || self.inspector_shows_points()
            || self.pattern_clips().is_empty()
        {
            return None;
        }
        let strip = self.inspector_rect();
        let x0 = self.axis.x0 + GAP + FIELDS.len() as f64 * (FIELD_WIDTH + GAP) + MATCH_W + GAP;
        let y0 = strip.y0 + (INSPECTOR_HEIGHT - FIELD_H) / 2.0;
        let r = Rect::new(x0, y0, x0 + BOX_W, y0 + FIELD_H);
        (r.x1 <= strip.x1).then_some(r)
    }

    /// What the box shows: the offset of the selected pattern clips (the one being dragged while
    /// a drag is on).
    pub fn inspector_pattern_offset(&self) -> PatternOffsetShown {
        if let Some(d) = &self.insp.pat.drag {
            return PatternOffsetShown::Value(d.value as u8);
        }
        let mut offsets = self.pattern_clips().into_iter().map(|c| c.pattern_offset);
        let Some(first) = offsets.next() else {
            return PatternOffsetShown::Empty;
        };
        if offsets.all(|o| o == first) {
            PatternOffsetShown::Value(first)
        } else {
            PatternOffsetShown::Mixed
        }
    }

    /// The text being typed into the box, if any.
    pub fn inspector_pattern_text(&self) -> Option<&str> {
        self.insp.pat.edit.as_ref().map(TextField::text)
    }

    /// The value a step starts from: the shown one, 0 where the clips differ.
    fn pat_base(&self) -> i64 {
        match self.inspector_pattern_offset() {
            PatternOffsetShown::Value(v) => i64::from(v),
            _ => 0,
        }
    }

    /// The command that gives every selected pattern clip `value`, or `None` when none changes.
    fn pat_set(&self, value: i64) -> Option<UiAction> {
        let offset = value.clamp(0, i64::from(PATTERN_OFFSET_MAX)) as u8;
        let ids: Vec<ClipId> = self
            .pattern_clips()
            .into_iter()
            .filter(|c| c.pattern_offset != offset)
            .map(|c| c.id)
            .collect();
        (!ids.is_empty()).then_some(UiAction::Command(Command::Song(
            SongCommand::SetClipPatternOffset { ids, offset },
        )))
    }

    /// Takes the events the box owns. True when the event is consumed.
    pub(super) fn pat_event(&mut self, event: &UiEvent, out: &mut Vec<UiAction>) -> bool {
        match event {
            UiEvent::PointerDown {
                pos,
                button: PointerButton::Primary,
                clicks,
                ..
            } if self.pat_contains(*pos) && matches!(self.drag, Drag::None) => {
                self.pat_commit(out);
                self.repaint = true;
                if *clicks >= 2 {
                    let text = match self.inspector_pattern_offset() {
                        PatternOffsetShown::Value(v) => v.to_string(),
                        _ => String::new(),
                    };
                    self.insp.pat.drag = None;
                    self.insp.pat.edit =
                        Some(TextField::entry(&text, TEXT_MAX, |c| c.is_ascii_digit()));
                } else {
                    let from = self.pat_base();
                    self.insp.pat.drag = Some(PatDrag {
                        steps: StepDrag::new(pos.y),
                        value: from,
                        from,
                        ids: self.pattern_clips().iter().map(|c| c.id).collect(),
                    });
                }
                true
            }
            UiEvent::PointerDown { pos, .. } if self.insp.pat.editing() => {
                // A press elsewhere ends typing and goes on to its own target.
                self.pat_commit(out);
                self.pat_contains(*pos)
            }
            UiEvent::PointerMove { pos, modifiers } if self.insp.pat.drag.is_some() => {
                self.pat_drag_to(pos.y, *modifiers);
                true
            }
            UiEvent::PointerUp { .. } if self.insp.pat.drag.is_some() => {
                self.pat_release(out);
                true
            }
            UiEvent::Wheel {
                delta,
                pos,
                modifiers: _,
            } if self.pat_contains(*pos) => {
                let n = wheel_steps(delta.y);
                if n != 0 {
                    out.extend(self.pat_set(self.pat_base() + i64::from(n)));
                }
                true
            }
            UiEvent::Key {
                key,
                modifiers,
                pressed: true,
            } if self.insp.pat.editing() => {
                self.pat_key(key, *modifiers, out);
                true
            }
            _ => false,
        }
    }

    fn pat_contains(&self, pos: Point) -> bool {
        self.inspector_pattern_rect()
            .is_some_and(|r| r.contains(pos))
    }

    fn pat_drag_to(&mut self, y: f64, modifiers: Modifiers) {
        let Some(mut d) = self.insp.pat.drag.take() else {
            return;
        };
        let px = if modifiers.shift {
            FINE_PX
        } else {
            PX_PER_STEP
        };
        let n = d.steps.update(y, px);
        if n != 0 {
            d.value = (d.value + i64::from(n)).clamp(0, i64::from(PATTERN_OFFSET_MAX));
            self.repaint = true;
        }
        self.insp.pat.drag = Some(d);
    }

    fn pat_release(&mut self, out: &mut Vec<UiAction>) {
        if let Some(d) = self.insp.pat.drag.take() {
            self.repaint = true;
            if d.value != d.from {
                let offset = d.value as u8;
                let ids: Vec<ClipId> = d
                    .ids
                    .into_iter()
                    .filter(|id| {
                        self.find_clip(*id)
                            .is_some_and(|(_, _, c)| c.pattern_offset != offset)
                    })
                    .collect();
                if !ids.is_empty() {
                    out.push(UiAction::Command(Command::Song(
                        SongCommand::SetClipPatternOffset { ids, offset },
                    )));
                }
            }
        }
    }

    /// Commits the text being typed.
    fn pat_commit(&mut self, out: &mut Vec<UiAction>) {
        let Some(field) = self.insp.pat.edit.take() else {
            return;
        };
        self.repaint = true;
        if let Ok(v) = field.text().parse::<i64>() {
            out.extend(self.pat_set(v));
        }
    }

    fn pat_key(&mut self, key: &Key, modifiers: Modifiers, out: &mut Vec<UiAction>) {
        self.repaint = true;
        match key {
            Key::Enter => self.pat_commit(out),
            Key::Escape => self.insp.pat.edit = None,
            Key::Up | Key::Down => {
                let n = if *key == Key::Up { 1 } else { -1 };
                let value = self.pat_base() + n;
                out.extend(self.pat_set(value));
                let shown = value.clamp(0, i64::from(PATTERN_OFFSET_MAX)).to_string();
                self.insp.pat.edit =
                    Some(TextField::entry(&shown, TEXT_MAX, |c| c.is_ascii_digit()));
            }
            _ => {
                if let Some(field) = &mut self.insp.pat.edit {
                    field.handle_key(key, modifiers);
                }
            }
        }
    }

    /// Paints the box.
    pub(super) fn paint_pattern_offset(&self, c: &mut dyn Canvas) {
        let Some(r) = self.inspector_pattern_rect() else {
            return;
        };
        let text = match self.inspector_pattern_offset() {
            PatternOffsetShown::Value(v) => v.to_string(),
            PatternOffsetShown::Mixed => "\u{2014}".to_owned(),
            PatternOffsetShown::Empty => String::new(),
        };
        seg::paint_scalar(
            c,
            &self.st,
            r,
            "PATTERN OFFSET",
            &text,
            self.insp.pat.edit.as_ref(),
            true,
        );
    }

    /// The tooltip of the box.
    pub(super) fn pat_help(&self, pos: Point) -> Option<crate::tooltip::Help> {
        let r = self.inspector_pattern_rect().filter(|r| r.contains(pos))?;
        Some(
            crate::tooltip::Help::new(
                r,
                "Pattern offset: the steps the pattern starts in while this clip plays (0 to 63). Drag or scroll, double-click to type",
            )
            .id("arrangement.pattern_offset"),
        )
    }
}
