//! A library device or patch, or a row of the device browser, dropped on the track list.
//!
//! On the middle of a track header it replaces the track's device in place (the same
//! replacement the rack's device panels take), keeping the track, its clips, its console channel
//! and the cables that still fit: the header is outlined while a fitting item hovers over it.
//!
//! At the edge between two track headers (the top or bottom few pixels of a track's rows, the
//! line between a folder and a track, or the empty space below the last track) an instrument
//! gets a new track there instead: the insertion line of a track move shows where. Only an
//! instrument that would have a song track (a Notes input) is offered the edge; anything else
//! there falls back to the replacement of the header under it.
//!
//! An item the model would refuse shows nothing and is not taken.

use super::{ArrangementView, TrackDrop};
use crate::canvas::{Canvas, CanvasExt};
use crate::library_drop;
use atomik_device_sdk::Registry;
use atomik_model::{CreateSource, DeviceKey, RackDoc, TrackPlace};
use std::path::PathBuf;
use vello::kurbo::{Circle, Line, Point, Rect, RoundedRect, Stroke};

/// How close to the line between two tracks a drop inserts a new track instead of replacing.
const INSERT_EDGE: f64 = 7.0;

/// What a device dropped on the track list does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HeaderDrop {
    /// Replaces the device of the track under the pointer.
    Replace(DeviceKey),
    /// Creates the instrument with a new track at this place of the track list.
    Insert(TrackPlace),
}

/// A header drop with the insertion line it shows (for [`HeaderDrop::Insert`]).
type Found = (HeaderDrop, Option<TrackDrop>);

impl ArrangementView {
    /// The track whose header (the track list, any of its lane rows) is under `pos`.
    fn header_track_at(&self, pos: Point) -> Option<usize> {
        if !self.in_header_column(pos) {
            return None;
        }
        match self.row_at(pos.y).map(|r| &r.kind) {
            Some(super::RowKind::Lane { track, .. }) => Some(*track),
            _ => None,
        }
    }

    /// Whether `pos` is in the column of the track headers, below the ruler.
    fn in_header_column(&self, pos: Point) -> bool {
        self.bounds.contains(pos) && pos.y >= self.lanes_top() && pos.x < self.axis.x0
    }

    /// The place between two tracks a new track dropped at `pos` takes: `pos` is in the header
    /// column, within [`INSERT_EDGE`] of the line between two rows of the list, or below the
    /// last track. `None` elsewhere, or where the song takes no track.
    fn header_insert_at(&self, pos: Point) -> Option<TrackDrop> {
        if !self.in_header_column(pos) {
            return None;
        }
        let (at, into, line) = self.insertion_at(pos.y)?;
        let below_list = at == self.song.tracks.len() && into.is_none() && pos.y >= line;
        if !below_list && (pos.y - line).abs() > INSERT_EDGE {
            return None;
        }
        let place = TrackPlace { to_index: at, into };
        self.song.accepts_copies_at(place).then(|| TrackDrop {
            place,
            y: line,
            depth: into.map_or(0, |g| self.og.folder_depth.get(&g).map_or(0, |d| d + 1)),
        })
    }

    /// What `source` dropped at `pos` does: a new track at the edge between two tracks when it
    /// is an instrument with a track, else the replacement of the header's device when the
    /// model accepts it.
    fn header_drop_at(
        &self,
        pos: Point,
        source: &CreateSource,
        doc: &RackDoc,
        registry: &Registry,
    ) -> Option<Found> {
        if let Some(insert) = self.header_insert_at(pos)
            && atomik_model::creates_track(doc, registry, source)
        {
            return Some((HeaderDrop::Insert(insert.place), Some(insert)));
        }
        let device = self.song.tracks[self.header_track_at(pos)?].device.clone();
        atomik_model::replace_reason(doc, registry, &device, source)
            .is_none()
            .then_some((HeaderDrop::Replace(device), None))
    }

    /// What a library item dropped at `pos` does, with the item and its insertion line: the
    /// device row or the one-device patch of `paths` over a track header whose device the model
    /// accepts to replace by it, or at the edge between two tracks when it is an instrument
    /// with a track.
    pub(super) fn header_library_drop(
        &mut self,
        paths: &[PathBuf],
        pos: Point,
        doc: &RackDoc,
        registry: &Registry,
    ) -> Option<(PathBuf, Found)> {
        let path = library_drop::replacement_item(paths)?;
        if !self.in_header_column(pos) {
            return None;
        }
        let type_id = match atomik_library::device_type_of(path) {
            Some(t) => t.to_string(),
            None => {
                if self.lib_peek.as_ref().is_none_or(|(p, _)| p != path) {
                    self.lib_peek = Some((path.clone(), library_drop::patch_device_type(path)));
                }
                self.lib_peek.as_ref()?.1.clone()?
            }
        };
        let found = self.header_drop_at(pos, &CreateSource::Type(type_id), doc, registry)?;
        Some((path.clone(), found))
    }

    /// A row of the device browser dragged over the arrangement: what `source` (what the row
    /// creates) does when dropped at `pos` (see [`HeaderDrop`]), shown as an outlined header or
    /// an insertion line. `None` for `pos` or `source` (the row is elsewhere, or is nothing
    /// that replaces) clears the indicator.
    pub fn replace_hover(
        &mut self,
        pos: Option<Point>,
        source: Option<&CreateSource>,
        doc: &RackDoc,
        registry: &Registry,
    ) -> Option<HeaderDrop> {
        let found = pos
            .zip(source)
            .and_then(|(pos, source)| self.header_drop_at(pos, source, doc, registry));
        self.show_header_drop(found.clone());
        found.map(|(drop, _)| drop)
    }

    /// Shows the indicator of a header drop (or clears it).
    pub(super) fn show_header_drop(&mut self, found: Option<Found>) {
        match found {
            Some((HeaderDrop::Replace(device), _)) => self.set_header_hover(Some(device)),
            Some((HeaderDrop::Insert(_), line)) => self.set_header_insert(line),
            None => self.set_header_hover(None),
        }
    }

    /// The device of the track whose header is outlined as a drop target, if any.
    pub fn header_drop_target(&self) -> Option<&DeviceKey> {
        self.header_hover.as_ref()
    }

    /// The place between two tracks where a hovering instrument would get a new track, if any.
    pub fn header_insert(&self) -> Option<TrackDrop> {
        self.header_insert
    }

    /// Sets the track whose header is outlined as a drop target (and clears the insertion line).
    pub(super) fn set_header_hover(&mut self, device: Option<DeviceKey>) {
        if self.header_hover != device || self.header_insert.is_some() {
            self.header_hover = device;
            self.header_insert = None;
            self.repaint = true;
        }
    }

    /// Sets the insertion line of a new track (and clears the outlined header).
    fn set_header_insert(&mut self, line: Option<TrackDrop>) {
        if self.header_insert != line || self.header_hover.is_some() {
            self.header_insert = line;
            self.header_hover = None;
            self.repaint = true;
        }
    }

    /// The outline of the header a fitting item hovers over, or the line where a new track
    /// would go.
    pub(super) fn paint_header_drop(&self, c: &mut dyn Canvas) {
        if let Some(drop) = self.header_insert {
            let color = self.st.selection;
            let x0 = self.bounds.x0 + drop.depth.min(3) as f64 * super::TRACK_INDENT;
            let y = drop.y.round();
            c.stroke_with(Line::new((x0, y), (self.bounds.x1, y)), 2.0, color);
            c.fill_with(Circle::new((x0 + 3.0, y), 3.0), color);
            return;
        }
        let Some(device) = &self.header_hover else {
            return;
        };
        let Some(track) = self.song.tracks.iter().position(|t| &t.device == device) else {
            return;
        };
        let Some(row) = self.row_of(track, 0) else {
            return;
        };
        let rr = self.row_rect(row);
        let r = Rect::new(rr.x0 + 1.0, rr.y0 + 1.0, self.axis.x0 - 1.0, rr.y1 - 1.0);
        let shape = RoundedRect::from_rect(r, 3.0);
        c.fill_with(shape, self.st.selection.with_alpha(0.14));
        c.stroke(&shape.into(), &Stroke::new(2.0), &self.st.selection.into());
    }
}
