//! The marks of a clip in the header: the CALC chip, and for an audio clip that an ARA plugin
//! edits, the ARA marker and the chip of the plugin's state.
//!
//! The app feeds the view the state of each ARA clip ([`ArrangementView::set_ara_clips`]); the
//! view only draws it. The chips sit at the right end of the header, from the right: the CALC
//! chip while a render runs, the state chip (OUT OF DATE, MISSING, FAILED, CRASHED, NOT
//! RESPONDING) when something is wrong, then the small ARA marker; a chip is left out when the
//! clip is too narrow for it, and the name goes before them. Each chip says what it means in a
//! tooltip, with the plugin's name and the reason it gave.

use super::{ArrangementView, ClipPart, Hit, clip_header, mute_button_rect};
use crate::canvas::{Align, Canvas, CanvasExt};
use crate::i18n;
use crate::seq_paint as sp;
use crate::tooltip::Help;
use atomik_model::{Clip, ClipContent, ClipId};
use std::collections::BTreeMap;
use vello::kurbo::{Point, Rect, RoundedRect};

/// Width of the CALC chip in a clip header.
const CALC_CHIP_WIDTH: f64 = 26.0;
/// Width of the ARA marker.
const MARKER_WIDTH: f64 = 22.0;
/// Width of a letter of a chip, as the chip is sized for.
const LETTER: f64 = 4.4;

/// Where the plugin of an ARA clip is, as the clip shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AraClipState {
    /// The plugin follows the song and the clip's render is current.
    Ready,
    /// The plugin changed the sound and the clip plays an earlier render.
    OutOfDate,
    /// The plugin is not installed or is turned off: the clip plays its saved render.
    Missing,
    /// The plugin could not start, restore or follow the song; the plugin's words.
    Failed(String),
    /// The plugin's process ended; the reason.
    Crashed(String),
    /// The plugin is alive and did not answer a call; the reason.
    NotResponding(String),
}

/// What an ARA clip shows: the plugin's name and where it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AraMark {
    /// The plugin's name.
    pub plugin: String,
    /// Where it is.
    pub state: AraClipState,
}

impl AraClipState {
    /// The word of the chip; `None` for a plugin that is fine.
    fn word(&self) -> Option<&'static str> {
        match self {
            AraClipState::Ready => None,
            AraClipState::OutOfDate => Some("OUT OF DATE"),
            AraClipState::Missing => Some("MISSING"),
            AraClipState::Failed(_) => Some("FAILED"),
            AraClipState::Crashed(_) => Some("CRASHED"),
            AraClipState::NotResponding(_) => Some("NOT RESPONDING"),
        }
    }

    /// Whether the chip is drawn as a fault rather than a plain note.
    fn is_fault(&self) -> bool {
        !matches!(self, AraClipState::Ready | AraClipState::OutOfDate)
    }
}

/// A chip of a clip header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum HeaderChip {
    /// The render is being calculated.
    Calc,
    /// The state of the plugin.
    State,
    /// The clip is edited by an ARA plugin.
    Marker,
}

/// Where the name of a clip header goes and where its chips may: `(visible part, left edge of
/// the name, right edge of the room for chips)`.
pub(super) struct HeaderRoom {
    pub(super) vis: Rect,
    pub(super) x: f64,
    pub(super) right: f64,
}

impl ArrangementView {
    /// Sets what the ARA clips show (the app owns the state).
    pub fn set_ara_clips(&mut self, marks: BTreeMap<ClipId, AraMark>) {
        if self.ara_marks != marks {
            self.ara_marks = marks;
            self.repaint = true;
        }
    }

    /// The room a clip header gives its name and chips, for the clip drawn in `r`.
    pub(super) fn header_room(&self, clip: &Clip, r: Rect, tl: Rect) -> HeaderRoom {
        let vis = Rect::new(r.x0.max(tl.x0 - 4.0), r.y0, r.x1.min(tl.x1 + 4.0), r.y1);
        let frozen = clip.id == super::FROZEN_CLIP;
        let audio = matches!(clip.content, ClipContent::Audio(_));
        let button = if frozen {
            None
        } else {
            mute_button_rect(r, tl, audio)
        };
        let x = vis.x0.max(tl.x0)
            + if frozen {
                17.0
            } else if audio {
                14.0
            } else {
                4.0
            };
        HeaderRoom {
            vis,
            x,
            right: button.map_or(vis.x1, |b| b.x0),
        }
    }

    /// The chips of the header of `clip`, drawn in `r`, with where each sits, and the right edge
    /// the name has left. A chip that does not fit with room for the name is left out.
    pub(super) fn header_chips(
        &self,
        clip: &Clip,
        room: &HeaderRoom,
    ) -> (Vec<(Rect, HeaderChip)>, f64) {
        let mut chips = Vec::new();
        let mut right = room.right;
        // A chip is drawn only when the name keeps some room: the CALC chip leaves two and a half
        // times its width, the others the width of about five letters.
        let mut place = |width: f64, which: HeaderChip, right: &mut f64| {
            let keep = if which == HeaderChip::Calc {
                width * 1.5
            } else {
                5.0 * LETTER + 8.0
            };
            if *right - room.x > width + keep {
                let chip = Rect::new(
                    *right - 3.0 - width,
                    room.vis.y0 + 2.0,
                    *right - 3.0,
                    room.vis.y0 + super::CLIP_HEADER - 2.0,
                );
                chips.push((chip, which));
                *right = chip.x0;
            }
        };
        if self.calculating.contains(&clip.id) {
            place(CALC_CHIP_WIDTH, HeaderChip::Calc, &mut right);
        }
        if let Some(mark) = self.ara_marks.get(&clip.id) {
            if let Some(word) = mark.state.word() {
                let width = i18n::t(word).chars().count() as f64 * LETTER + 8.0;
                place(width, HeaderChip::State, &mut right);
            }
            place(MARKER_WIDTH, HeaderChip::Marker, &mut right);
        }
        (chips, right)
    }

    /// Draws `chips` of `clip`.
    pub(super) fn paint_header_chips(
        &self,
        c: &mut dyn Canvas,
        clip: &Clip,
        chips: &[(Rect, HeaderChip)],
    ) {
        let st = &self.st;
        for (rect, which) in chips {
            let mark = self.ara_marks.get(&clip.id);
            let (word, fill) = match which {
                HeaderChip::Calc => ("CALC", st.base.plate),
                HeaderChip::Marker => ("ARA", st.base.plate),
                HeaderChip::State => {
                    let Some(m) = mark else { continue };
                    let fill = if m.state.is_fault() {
                        st.base.warning
                    } else {
                        st.base.plate
                    };
                    (m.state.word().unwrap_or(""), fill)
                }
            };
            c.fill_with(RoundedRect::from_rect(*rect, 2.0), fill);
            sp::label(
                c,
                i18n::t(word),
                rect.center().x,
                rect.y1 - 1.5,
                6.5,
                st.base.on_accent,
                Align::Center,
            );
        }
    }

    /// The tooltip of the chip under `pos`, when the pointer rests on one of a clip's chips.
    pub(super) fn chip_help(&self, hit: &Hit, pos: Point) -> Option<Help> {
        let Hit::Clip { id, part, .. } = hit else {
            return None;
        };
        if matches!(part, ClipPart::Mute) {
            return None;
        }
        let (_, _, clip) = self.find_clip(*id)?;
        let r = self.clip_rect(*id)?;
        if clip_header(clip, r) == 0.0 || r.width() <= 34.0 {
            return None;
        }
        let room = self.header_room(clip, r, self.timeline_rect());
        let (chips, _) = self.header_chips(clip, &room);
        let (rect, which) = chips.into_iter().find(|(rect, _)| rect.contains(pos))?;
        let plugin = self
            .ara_marks
            .get(id)
            .map_or(String::new(), |m| m.plugin.clone());
        let state = self.ara_marks.get(id).map(|m| &m.state);
        let (text, help_id) = match which {
            HeaderChip::Calc => (
                i18n::t("Calculating: the clip plays an interim sound until it is done").to_owned(),
                "arrangement.chip_calc",
            ),
            HeaderChip::Marker => (
                i18n::tf(
                    "Edited with the ARA plugin {name}",
                    &[("name", plugin.as_str())],
                ),
                "arrangement.chip_ara",
            ),
            HeaderChip::State => (state_text(state?, &plugin), "arrangement.chip_ara_state"),
        };
        Some(Help::new(rect, text).id(help_id))
    }

    /// The chips of a clip header and where each sits (tests).
    #[cfg(test)]
    pub(super) fn chips_of(&self, id: ClipId) -> Vec<(Rect, HeaderChip)> {
        let Some((_, _, clip)) = self.find_clip(id) else {
            return Vec::new();
        };
        let Some(r) = self.clip_rect(id) else {
            return Vec::new();
        };
        let room = self.header_room(clip, r, self.timeline_rect());
        self.header_chips(clip, &room).0
    }
}

/// What the chip of `state` says in its tooltip.
fn state_text(state: &AraClipState, plugin: &str) -> String {
    let name = ("name", plugin);
    match state {
        AraClipState::Ready => String::new(),
        AraClipState::OutOfDate => i18n::tf(
            "{name} changed the sound: the clip plays an earlier render until the new one is ready",
            &[name],
        ),
        AraClipState::Missing => i18n::tf(
            "{name} is not installed or is turned off: the clip plays its saved render",
            &[name],
        ),
        AraClipState::Failed(reason) => i18n::tf(
            "{name} could not follow the song: {reason}. Reload ARA Plugin tries again",
            &[name, ("reason", reason.as_str())],
        ),
        AraClipState::Crashed(reason) => i18n::tf(
            "{name} ended: {reason}. The clip plays its last render; Reload ARA Plugin starts it again",
            &[name, ("reason", reason.as_str())],
        ),
        AraClipState::NotResponding(reason) => i18n::tf(
            "{name} is not answering: {reason}. The clip keeps playing its last render",
            &[name, ("reason", reason.as_str())],
        ),
    }
}
