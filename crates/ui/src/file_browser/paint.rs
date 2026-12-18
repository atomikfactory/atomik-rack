//! Painting of the file browser: everything is O(visible rows).

use super::field::TextField;
use super::layout::{self as lay, Layout};
use super::menu::{self, Menu};
use super::{FileBrowserView, Gesture, Hover, Pane, tree};
use crate::action::Place;
use crate::canvas::{Align, Canvas, CanvasExt, TextRun, pt};
use crate::paint::{fit_label_in_raw, fit_label_weight_raw, measure};
use crate::text_field::FieldColors;
use atomik_library::{FileKind, FileRow, LibrarySection, SortKey};
use vello::kurbo::{Affine, BezPath, Rect, RoundedRect, Stroke};
use vello::peniko::Color;

const ROW_FONT: f32 = 11.0;
const TREE_FONT: f32 = 10.0;
const SMALL_FONT: f32 = 9.0;
/// Width of the waveform thumbnail at the end of an audio row's name column.
const THUMB_W: f64 = 64.0;

/// What an empty All Locations list says.
const EMPTY_ALL_LOCATIONS_HINT: &str =
    "Nothing indexed yet: bookmark a folder and it is indexed in the background";

/// What an empty library section says.
const EMPTY_SECTION_HINT: &str =
    "Nothing saved yet: right-click a device or clip and choose Save to Library";

fn baseline(r: Rect, size: f32) -> f64 {
    r.center().y + f64::from(size) * 0.35
}

fn polygon(points: &[(f64, f64)]) -> BezPath {
    let mut p = BezPath::new();
    for (i, &(x, y)) in points.iter().enumerate() {
        if i == 0 {
            p.move_to(pt(x, y));
        } else {
            p.line_to(pt(x, y));
        }
    }
    p.close_path();
    p
}

/// A five-pointed star centred at `(cx, cy)` with outer radius `r`.
fn star(cx: f64, cy: f64, r: f64) -> BezPath {
    let pts: Vec<(f64, f64)> = (0..10)
        .map(|i| {
            let a = -std::f64::consts::FRAC_PI_2 + f64::from(i) * std::f64::consts::PI / 5.0;
            let rad = if i % 2 == 0 { r } else { r * 0.45 };
            (cx + rad * a.cos(), cy + rad * a.sin())
        })
        .collect();
    polygon(&pts)
}

/// A disclosure arrow: pointing right, or down when `open`.
fn arrow(cx: f64, cy: f64, open: bool) -> BezPath {
    if open {
        polygon(&[(cx - 3.5, cy - 2.0), (cx + 3.5, cy - 2.0), (cx, cy + 3.0)])
    } else {
        polygon(&[(cx - 2.0, cy - 3.5), (cx - 2.0, cy + 3.5), (cx + 3.0, cy)])
    }
}

fn folder_glyph(c: &mut dyn Canvas, cx: f64, cy: f64, color: Color) {
    c.fill_with(Rect::new(cx - 6.0, cy - 4.5, cx - 1.0, cy - 2.0), color);
    c.fill_with(
        RoundedRect::from_rect(Rect::new(cx - 6.0, cy - 3.0, cx + 6.0, cy + 4.5), 1.5),
        color,
    );
}

impl FileBrowserView {
    pub(super) fn paint_panel(&self, c: &mut dyn Canvas) {
        let lay = self.lay();
        c.push_transform(Affine::scale(self.scale));
        c.push_clip(&self.bounds.into());
        c.fill_with(self.bounds, self.theme.browser_bg);
        self.paint_banner(c, &lay);
        self.paint_header(c, &lay);
        self.paint_tree(c, &lay);
        self.paint_splitter(c, &lay);
        self.paint_path_bar(c, &lay);
        self.paint_column_header(c, &lay);
        self.paint_list(c, &lay);
        self.paint_info(c, &lay);
        let hot = self.gesture == Gesture::Resize;
        c.fill_with(
            Rect::new(
                lay.handle.x1 - if hot { 3.0 } else { 1.0 },
                lay.handle.y0,
                lay.handle.x1,
                lay.handle.y1,
            ),
            if hot {
                self.theme.focus
            } else {
                self.theme.bevel_dark
            },
        );
        if let Some(m) = &self.menu {
            self.paint_menu(c, m);
        }
        c.pop_clip();
        c.pop_transform();
    }

    /// The band of the patch target: orange, naming the device the panel applies patches to.
    fn paint_banner(&self, c: &mut dyn Canvas, lay: &Layout) {
        let Some(target) = &self.target else {
            return;
        };
        c.fill_with(lay.banner, crate::theme::PATCH_TARGET);
        c.push_clip(&lay.banner.into());
        let title = fit_label_in_raw(
            c,
            &format!("PATCHES FOR {}", target.label.to_uppercase()),
            lay.banner.width() - 2.0 * lay::PAD,
            SMALL_FONT,
        );
        c.text(&TextRun::new(
            title,
            pt(lay.banner.x0 + lay::PAD, baseline(lay.banner, SMALL_FONT)),
            SMALL_FONT,
            Color::from_rgba8(0x20, 0x12, 0x04, 255),
        ));
        c.pop_clip();
    }

    fn paint_field(
        &self,
        c: &mut dyn Canvas,
        rect: Rect,
        field: &TextField,
        placeholder: &str,
        focused: bool,
    ) {
        let t = &self.theme;
        let shape = RoundedRect::from_rect(rect, 5.0);
        c.fill_with(shape, t.lcd);
        c.stroke_with(shape, 1.0, if focused { t.focus } else { t.section_line });
        if field.text().is_empty() && !focused && !field.composing() {
            c.push_clip(&rect.into());
            c.text(&TextRun::new(
                placeholder,
                pt(rect.x0 + 9.0, baseline(rect, ROW_FONT)),
                ROW_FONT,
                t.text_muted,
            ));
            c.pop_clip();
        } else {
            let colors = FieldColors {
                text: t.text,
                caret: t.text,
                selection: t.focus.with_alpha(0.35),
            };
            field.paint(c, rect, ROW_FONT, colors, focused);
        }
    }

    fn paint_toggle(&self, c: &mut dyn Canvas, rect: Rect, on: bool, label: Option<&str>) {
        let t = &self.theme;
        let shape = RoundedRect::from_rect(rect, 5.0);
        c.fill_with(
            shape,
            if on {
                t.focus.with_alpha(0.35)
            } else {
                t.button
            },
        );
        c.stroke_with(shape, 1.0, if on { t.focus } else { t.section_line });
        let ink = if on { t.text } else { t.text_muted };
        match label {
            Some(l) => c.text(
                &TextRun::new(
                    l,
                    pt(rect.center().x, baseline(rect, SMALL_FONT)),
                    SMALL_FONT,
                    ink,
                )
                .align(Align::Center)
                .weight(600),
            ),
            None => {
                let (cx, cy) = (rect.center().x, rect.center().y);
                c.fill_with(
                    polygon(&[(cx - 3.0, cy - 4.5), (cx - 3.0, cy + 4.5), (cx + 4.5, cy)]),
                    ink,
                );
            }
        }
    }

    fn paint_header(&self, c: &mut dyn Canvas, lay: &Layout) {
        let t = &self.theme;
        c.fill_with(
            Rect::new(
                lay.header.x0,
                lay.header.y1 - 1.0,
                lay.header.x1,
                lay.header.y1,
            ),
            t.section_line,
        );
        self.paint_field(
            c,
            lay.search,
            &self.search,
            "Search  (#tag, fav)",
            self.search_focused && self.focused,
        );
        if lay.level.width() > 0.0 {
            self.paint_level(c, lay.level);
        }
        self.paint_toggle(c, lay.recursive_btn, self.recursive, Some("Sub"));
        self.paint_toggle(c, lay.preview_btn, self.auto_preview, None);
    }

    /// The preview level control: a bar filled up to the level, its value written on it.
    fn paint_level(&self, c: &mut dyn Canvas, rect: Rect) {
        let t = &self.theme;
        let shape = RoundedRect::from_rect(rect, 5.0);
        c.fill_with(shape, t.lcd);
        let fill = Rect::new(
            rect.x0,
            rect.y0,
            rect.x0 + rect.width() * lay::level_fraction(self.preview_db),
            rect.y1,
        );
        c.push_clip(&shape.into());
        c.fill_with(fill, t.focus.with_alpha(0.35));
        // A tick at 0 dB, where a double-click returns to.
        let zero = rect.x0 + rect.width() * lay::level_fraction(0.0);
        c.fill_with(
            Rect::new(zero - 0.5, rect.y0 + 4.0, zero + 0.5, rect.y1 - 4.0),
            t.text_muted.with_alpha(0.5),
        );
        c.pop_clip();
        let hot = self.gesture == Gesture::Level;
        c.stroke_with(shape, 1.0, if hot { t.focus } else { t.section_line });
        c.text(
            &TextRun::new(
                lay::level_text(self.preview_db),
                pt(rect.center().x, baseline(rect, SMALL_FONT)),
                SMALL_FONT,
                t.text,
            )
            .align(Align::Center)
            .weight(600),
        );
    }

    fn paint_scroll_thumb(&self, c: &mut dyn Canvas, track: Rect, content: f64, scroll: f64) {
        if let Some(th) = lay::scroll_thumb(track, content, scroll) {
            c.fill_with(
                RoundedRect::from_rect(th, 3.0),
                self.theme.text_muted.with_alpha(0.4),
            );
        }
    }

    fn paint_tree(&self, c: &mut dyn Canvas, lay: &Layout) {
        c.push_clip(&lay.tree.into());
        let range = lay::visible_range(
            self.tree_scroll,
            lay.tree.height(),
            lay::TREE_ROW_H,
            self.tree_items.len(),
        );
        for i in range {
            let item = &self.tree_items[i];
            let y = lay.tree.y0 + i as f64 * lay::TREE_ROW_H - self.tree_scroll;
            let row = Rect::new(lay.tree.x0, y, lay.tree.x1, y + lay::TREE_ROW_H);
            self.paint_tree_row(c, row, i, item);
        }
        c.pop_clip();
        self.paint_scroll_thumb(
            c,
            Rect::new(
                lay.tree.x1 - lay::SB_W,
                lay.tree.y0,
                lay.tree.x1,
                lay.tree.y1,
            ),
            self.tree_items.len() as f64 * lay::TREE_ROW_H,
            self.tree_scroll,
        );
    }

    fn paint_tree_row(&self, c: &mut dyn Canvas, row: Rect, i: usize, item: &tree::Item) {
        let t = &self.theme;
        let cy = row.center().y;
        if let tree::Key::Heading(_) = item.key {
            c.text(
                &TextRun::new(
                    item.label.to_uppercase(),
                    pt(row.x0 + lay::PAD, baseline(row, 8.0) + 2.0),
                    8.0,
                    t.text_muted,
                )
                .weight(700)
                .spacing(1.2),
            );
            return;
        }
        let here = item.key.place();
        if here.is_some() && here.as_ref() == self.location.as_ref() {
            c.fill_with(row, t.browser_row);
        } else if self.hover == Hover::Tree(i) {
            c.fill_with(row, t.browser_row.with_alpha(0.5));
        }
        if self.pane == Pane::Tree && self.focused && self.tree_cursor.as_ref() == Some(&item.key) {
            c.stroke_with(row.inset(-0.5), 1.0, t.focus);
        }
        let ax = row.x0 + lay::PAD + f64::from(item.depth) * lay::INDENT;
        if item.expandable {
            let col = if item.loading { t.text_muted } else { t.text };
            c.fill_with(arrow(ax + lay::ARROW_W / 2.0, cy, item.expanded), col);
        }
        let ix = ax + lay::ARROW_W + 6.0;
        match &item.key {
            tree::Key::Favorites => c.fill_with(star(ix, cy, 5.0), t.warning),
            tree::Key::List(_) => c.fill_with(star(ix, cy, 4.0), t.warning.with_alpha(0.6)),
            tree::Key::TagsHeader | tree::Key::Tag(_) => {
                let accent = match &item.key {
                    tree::Key::Tag(name) => t.accent_for_type(name),
                    _ => t.text_muted,
                };
                c.fill_with(
                    RoundedRect::from_rect(Rect::new(ix - 4.5, cy - 3.0, ix + 4.5, cy + 3.0), 2.0),
                    accent,
                );
            }
            tree::Key::Folder { .. } => folder_glyph(c, ix, cy, t.text_muted),
            tree::Key::Heading(_)
            | tree::Key::AllLocations
            | tree::Key::Library(_)
            | tree::Key::Factory(_) => {}
        }
        let lx = ix + 11.0;
        let count = item.count.map(|n| n.to_string());
        let reserve = count
            .as_ref()
            .map_or(0.0, |s| measure(c, s, SMALL_FONT, 400) + 10.0);
        let mut label =
            fit_label_in_raw(c, &item.label, row.x1 - lx - reserve - lay::SB_W, TREE_FONT);
        if item.loading {
            label.push_str(" ...");
        }
        c.text(&TextRun::new(
            label,
            pt(lx, baseline(row, TREE_FONT)),
            TREE_FONT,
            t.text,
        ));
        if let Some(n) = count {
            c.text(
                &TextRun::new(
                    n,
                    pt(row.x1 - lay::SB_W - 6.0, baseline(row, SMALL_FONT)),
                    SMALL_FONT,
                    t.text_muted,
                )
                .align(Align::End),
            );
        }
    }

    fn paint_splitter(&self, c: &mut dyn Canvas, lay: &Layout) {
        let t = &self.theme;
        let r = lay.splitter;
        c.fill_with(r, t.panel_bottom);
        let hot = self.gesture == Gesture::Splitter;
        let (cx, cy) = (r.center().x, r.center().y);
        c.fill_with(
            RoundedRect::from_rect(Rect::new(cx - 14.0, cy - 1.0, cx + 14.0, cy + 1.0), 1.0),
            if hot {
                t.focus
            } else {
                t.text_muted.with_alpha(0.45)
            },
        );
    }

    fn paint_path_bar(&self, c: &mut dyn Canvas, lay: &Layout) {
        let t = &self.theme;
        let bar = lay.path;
        c.fill_with(bar, t.lcd);
        c.push_clip(&bar.into());
        if self.entry.is_none() && self.confirm.is_none() {
            self.paint_nav_buttons(c, lay);
        }
        if let Some(path) = &self.confirm {
            let name = path
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            // A long name gives way so that the keys always show.
            let fixed = measure(c, "Delete ''? Enter deletes, Esc cancels", SMALL_FONT, 400);
            let room = (bar.width() - 2.0 * lay::PAD - fixed).max(24.0);
            let name = fit_label_in_raw(c, &name, room, SMALL_FONT);
            let shown = format!("Delete '{name}'? Enter deletes, Esc cancels");
            c.text(&TextRun::new(
                shown,
                pt(bar.x0 + lay::PAD, baseline(bar, SMALL_FONT)),
                SMALL_FONT,
                t.warning,
            ));
        } else if let Some(e) = &self.entry {
            let label = match e.kind {
                super::EntryKind::NewTag => "New tag",
                super::EntryKind::RenameTag(_)
                | super::EntryKind::RenameItem
                | super::EntryKind::RenameList(_) => "Rename",
                super::EntryKind::Author => "Author",
                super::EntryKind::Categories => "Categories",
                super::EntryKind::NewList => "New list",
            };
            // The field starts after the label; long labels push it right.
            let label_w = (label.chars().count() as f64 * f64::from(SMALL_FONT) * lay::CHAR_EM
                + 8.0)
                .max(52.0);
            c.text(&TextRun::new(
                label,
                pt(bar.x0 + lay::PAD, baseline(bar, SMALL_FONT)),
                SMALL_FONT,
                t.text_muted,
            ));
            let field = Rect::new(
                bar.x0 + lay::PAD + label_w,
                bar.y0 + 2.0,
                bar.x1 - lay::PAD,
                bar.y1 - 2.0,
            );
            self.paint_field(c, field, &e.field, "", true);
        } else {
            match &self.location {
                Some(Place::Folder(p)) => {
                    let bar = lay.path_text;
                    let pb = lay::path_segments(p, bar);
                    let base = baseline(bar, lay::PATH_FONT as f32);
                    if pb.ellipsis {
                        c.text(&TextRun::new(
                            "\u{2026}",
                            pt(bar.x0 + lay::PAD, base),
                            lay::PATH_FONT as f32,
                            t.text_muted,
                        ));
                    }
                    for (k, s) in pb.segments.iter().enumerate() {
                        if k > 0 {
                            c.text(
                                &TextRun::new(
                                    ">",
                                    pt(s.rect.x0 - lay::SEP_W / 2.0, base),
                                    lay::PATH_FONT as f32,
                                    t.text_muted,
                                )
                                .align(Align::Center),
                            );
                        }
                        c.text(&TextRun::new(
                            s.label.clone(),
                            pt(s.rect.x0 + 4.0, base),
                            lay::PATH_FONT as f32,
                            t.text,
                        ));
                    }
                }
                Some(Place::AllLocations) => {
                    self.paint_place_title(c, lay.path_text, "All Locations")
                }
                Some(Place::Favorites) => self.paint_place_title(c, lay.path_text, "Favourites"),
                Some(Place::Tag(tag)) => {
                    self.paint_place_title(c, lay.path_text, &format!("#{tag}"))
                }
                Some(Place::List(list)) => self.paint_place_title(c, lay.path_text, list),
                Some(Place::Library(section)) => {
                    self.paint_place_title(c, lay.path_text, section.title())
                }
                Some(Place::Factory(section)) => self.paint_place_title(
                    c,
                    lay.path_text,
                    &format!("Factory {}", section.title()),
                ),
                None => self.paint_place_title(c, lay.path_text, "No folder"),
            }
        }
        c.pop_clip();
    }

    /// The back and forward buttons: dim when there is nowhere to go.
    fn paint_nav_buttons(&self, c: &mut dyn Canvas, lay: &Layout) {
        let t = &self.theme;
        for (rect, glyph, enabled) in [
            (lay.back_btn, "<", self.back_place().is_some()),
            (lay.fwd_btn, ">", self.forward_place().is_some()),
        ] {
            c.text(
                &TextRun::new(
                    glyph,
                    pt(rect.center().x, baseline(rect, lay::PATH_FONT as f32)),
                    lay::PATH_FONT as f32,
                    if enabled {
                        t.text
                    } else {
                        t.text_muted.with_alpha(0.4)
                    },
                )
                .weight(700)
                .align(Align::Center),
            );
        }
    }

    fn paint_place_title(&self, c: &mut dyn Canvas, bar: Rect, text: &str) {
        c.text(&TextRun::new(
            text,
            pt(bar.x0 + lay::PAD, baseline(bar, lay::PATH_FONT as f32)),
            lay::PATH_FONT as f32,
            self.theme.text,
        ));
    }

    fn paint_column_header(&self, c: &mut dyn Canvas, lay: &Layout) {
        let t = &self.theme;
        let r = lay.colhdr;
        c.fill_with(r, t.browser_row.with_alpha(0.6));
        c.fill_with(Rect::new(r.x0, r.y1 - 1.0, r.x1, r.y1), t.section_line);
        let cols = lay::columns(r.x0, r.x1, self.bounds.width());
        let base = baseline(r, SMALL_FONT);
        let mut label = |text: &str, key: Option<SortKey>, x: f64, align: Align| {
            let active = key == Some(self.sort_key);
            let color = if active { t.text } else { t.text_muted };
            c.text(
                &TextRun::new(text, pt(x, base), SMALL_FONT, color)
                    .align(align)
                    .weight(600),
            );
            if active {
                let w = measure(c, text, SMALL_FONT, 600);
                let ax = match align {
                    Align::End => x - w - 10.0,
                    _ => x + w + 10.0,
                };
                let cy = r.center().y;
                let tri = if self.descending {
                    polygon(&[(ax - 3.0, cy - 2.0), (ax + 3.0, cy - 2.0), (ax, cy + 2.5)])
                } else {
                    polygon(&[(ax - 3.0, cy + 2.0), (ax + 3.0, cy + 2.0), (ax, cy - 2.5)])
                };
                c.fill_with(tri, t.text);
            }
        };
        label("Name", Some(SortKey::Name), cols.name.0 + 4.0, Align::Start);
        label(
            "Duration",
            Some(SortKey::Duration),
            cols.duration.1,
            Align::End,
        );
        if let Some(rate) = cols.rate {
            label("Rate", None, rate.1, Align::End);
        }
        if let Some(size) = cols.size {
            label("Size", Some(SortKey::Size), size.1, Align::End);
        }
    }

    /// The info pane under the list: what the selected file is (name, facts, tags) and, for
    /// audio, its loudness picture.
    fn paint_info(&self, c: &mut dyn Canvas, lay: &Layout) {
        let pane = lay.info;
        let Some(row) = self.pane_row().filter(|_| pane.height() > 0.0) else {
            return;
        };
        let t = &self.theme;
        c.fill_with(pane, t.lcd);
        c.fill_with(
            Rect::new(pane.x0, pane.y0, pane.x1, pane.y0 + 1.0),
            t.bevel_dark,
        );
        c.push_clip(&pane.into());
        let width = pane.width() - 2.0 * lay::PAD;
        let tempo = self
            .detail
            .as_ref()
            .filter(|(p, _)| *p == row.path)
            .and_then(|(_, d)| d.tempo);
        let line = |y: f64| Rect::new(pane.x0 + lay::PAD, y, pane.x1 - lay::PAD, y + 14.0);
        let mut y = pane.y0 + 4.0;
        for (text, size, color) in [
            (row.name.clone(), ROW_FONT, t.text),
            (lay::pane_facts(row, tempo), SMALL_FONT, t.text_muted),
            (lay::pane_marks(row), SMALL_FONT, t.text_muted),
        ] {
            if !text.is_empty() {
                let at = line(y);
                let shown = fit_label_in_raw(c, &text, width, size);
                c.text(&TextRun::new(
                    shown,
                    pt(at.x0, baseline(at, size)),
                    size,
                    color,
                ));
                y += 13.0;
            }
        }
        // The loudness picture fills the rest of the pane: one bar per column, mirrored round
        // the middle.
        let wave = Rect::new(
            pane.x0 + lay::PAD,
            y + 3.0,
            pane.x1 - lay::PAD,
            pane.y1 - 4.0,
        );
        let detail = self
            .detail
            .as_ref()
            .filter(|(p, _)| *p == row.path)
            .map(|(_, d)| d);
        let drawable = detail.is_some_and(|d| !d.peaks.is_empty() || !d.levels.is_empty());
        if let Some(d) = detail
            && drawable
            && wave.height() >= 4.0
            && wave.width() >= 4.0
        {
            let mid = wave.center().y;
            let half = wave.height() / 2.0;
            if d.peaks.is_empty() {
                let columns = wave.width() as usize;
                for x in 0..columns {
                    let h = (f64::from(lay::level_at(&d.levels, x, columns)) * half).max(0.5);
                    let x0 = wave.x0 + x as f64;
                    c.fill_with(Rect::new(x0, mid - h, x0 + 1.0, mid + h), t.cable_audio);
                }
            } else {
                // Two columns per logical pixel (a sharp picture on a 2x display): each one
                // spans the lowest to the highest sample of its share of the file.
                let columns = (wave.width() * 2.0) as usize;
                let step = wave.width() / columns as f64;
                for x in 0..columns {
                    let [lo, hi] = lay::peak_at(&d.peaks, x, columns);
                    let top = (mid - f64::from(hi) * half).min(mid - 0.25);
                    let bottom = (mid - f64::from(lo) * half).max(mid + 0.25);
                    let x0 = wave.x0 + x as f64 * step;
                    // A hair of overlap so neighbouring columns leave no gap.
                    c.fill_with(Rect::new(x0, top, x0 + step + 0.05, bottom), t.cable_audio);
                }
            }
            // The preview position runs over the picture while the file plays.
            if let Some(progress) = self
                .preview
                .as_ref()
                .filter(|(p, _)| *p == row.path)
                .map(|(_, p)| f64::from(*p))
            {
                let x = wave.x0 + wave.width() * progress.clamp(0.0, 1.0);
                c.fill_with(Rect::new(x, wave.y0, x + 1.0, wave.y1), t.text);
            }
        }
        c.pop_clip();
    }

    fn paint_list(&self, c: &mut dyn Canvas, lay: &Layout) {
        let t = &self.theme;
        c.push_clip(&lay.list.into());
        let range = lay::visible_range(
            self.list_scroll,
            lay.list.height(),
            lay::ROW_H,
            self.view.len(),
        );
        let cols = lay::columns(lay.list.x0, lay.list.x1, self.bounds.width());
        for pos in range {
            let row_idx = self.view[pos];
            let r = &self.rows[row_idx as usize];
            let y = lay.list.y0 + pos as f64 * lay::ROW_H - self.list_scroll;
            let rect = Rect::new(lay.list.x0, y, lay.list.x1 - lay::SB_W, y + lay::ROW_H);
            let selected = self.selection.contains(&r.path);
            let cursor = self.cursor == Some(row_idx);
            self.paint_row(
                c,
                rect,
                &cols,
                r,
                selected,
                cursor,
                self.hover == Hover::Row(pos),
            );
        }
        c.pop_clip();
        self.paint_scroll_thumb(
            c,
            Rect::new(
                lay.list.x1 - lay::SB_W,
                lay.list.y0,
                lay.list.x1,
                lay.list.y1,
            ),
            self.content_h(),
            self.list_scroll,
        );
        if self.view.is_empty() {
            let msg = if self.target.is_some() && self.query_empty {
                "No patches for this device here"
            } else if !self.rows.is_empty() {
                "No match"
            } else if matches!(
                self.location,
                Some(Place::Library(s)) if s != LibrarySection::Devices
            ) {
                EMPTY_SECTION_HINT
            } else if self.location == Some(Place::AllLocations) {
                EMPTY_ALL_LOCATIONS_HINT
            } else {
                "Nothing here"
            };
            c.text(
                &TextRun::new(
                    msg,
                    pt(lay.list.center().x, lay.list.y0 + 28.0),
                    ROW_FONT,
                    t.text_muted,
                )
                .align(Align::Center),
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_row(
        &self,
        c: &mut dyn Canvas,
        rect: Rect,
        cols: &lay::Columns,
        r: &FileRow,
        selected: bool,
        cursor: bool,
        hover: bool,
    ) {
        let t = &self.theme;
        let playing = self
            .preview
            .as_ref()
            .filter(|(p, _)| *p == r.path)
            .map(|(_, progress)| *progress);
        if selected {
            let tint = if self.focused { t.focus } else { t.text_muted };
            c.fill_with(rect, tint.with_alpha(0.25));
        } else if hover {
            c.fill_with(rect, t.browser_row.with_alpha(0.6));
        }
        if let Some(progress) = playing {
            c.fill_with(rect, t.cable_audio.with_alpha(0.12));
            c.fill_with(
                Rect::new(
                    rect.x0,
                    rect.y1 - 2.5,
                    rect.x0 + rect.width() * f64::from(progress),
                    rect.y1,
                ),
                t.cable_audio,
            );
        }
        if cursor && self.focused && self.pane == Pane::List {
            c.stroke_with(rect.inset(-0.5), 1.0, t.focus);
        }
        let cy = rect.center().y;
        let star_cx = (cols.star.0 + cols.star.1) / 2.0;
        let is_folder = r.kind == FileKind::Folder;
        if is_folder {
            folder_glyph(c, star_cx, cy, t.text_muted);
        } else if r.favorite {
            c.fill_with(star(star_cx, cy, 5.5), t.warning);
        } else {
            c.stroke(
                &star(star_cx, cy, 5.0).into(),
                &Stroke::new(1.0),
                &t.text_muted.with_alpha(0.45).into(),
            );
        }
        let name_x = cols.name.0 + 4.0;
        // An item shares the width of the name, duration, rate and size columns with its detail.
        let item = r.kind.is_item();
        let right = if item {
            cols.size.or(cols.rate).map_or(cols.duration.1, |c| c.1)
        } else {
            cols.name.1
        };
        let thumb = self
            .thumb_of(r)
            .filter(|_| cols.name.1 - name_x > THUMB_W + 140.0);
        let name_w = if item {
            // Browsing patches for a device: the name matters more than the detail.
            (right - name_x - 8.0) * if self.target.is_some() { 0.7 } else { 0.5 }
        } else if thumb.is_some() {
            cols.name.1 - name_x - 4.0 - THUMB_W - 6.0
        } else {
            cols.name.1 - name_x - 4.0
        };
        let weight = if is_folder { 600 } else { 400 };
        // Browsing patches for a device lists patches only: the extension says nothing there.
        let label = if self.target.is_some() && r.kind == FileKind::Patch {
            r.name
                .rsplit_once('.')
                .map_or(r.name.as_str(), |(stem, _)| stem)
        } else {
            r.name.as_str()
        };
        let name = fit_label_weight_raw(c, label, name_w, ROW_FONT, weight);
        let text_w = measure(c, &name, ROW_FONT, weight);
        let mut run = TextRun::new(name, pt(name_x, baseline(rect, ROW_FONT)), ROW_FONT, t.text);
        if is_folder {
            run = run.weight(600);
        }
        c.text(&run);
        let mut cx = name_x + text_w + 8.0;
        for tag in &r.tags {
            let w = measure(c, tag, 8.0, 400) + 8.0;
            if cx + w > name_x + name_w {
                break;
            }
            let accent = t.accent_for_type(tag);
            let chip = Rect::new(cx, cy - 6.5, cx + w, cy + 6.5);
            c.fill_with(RoundedRect::from_rect(chip, 6.0), accent.with_alpha(0.28));
            c.text(&TextRun::new(
                tag.clone(),
                pt(cx + 4.0, baseline(chip, 8.0)),
                8.0,
                t.text,
            ));
            cx += w + 4.0;
        }
        if is_folder {
            return;
        }
        if let Some(levels) = thumb {
            let x1 = cols.name.1 - 6.0;
            self.paint_thumb(
                c,
                Rect::new(x1 - THUMB_W, rect.y0 + 4.0, x1, rect.y1 - 4.0),
                levels,
            );
        }
        if item {
            let detail = r.item.as_ref().map_or("", |i| i.detail.as_str());
            let w = right - name_x - name_w - 12.0;
            let shown = fit_label_in_raw(c, detail, w, SMALL_FONT);
            c.text(
                &TextRun::new(
                    shown,
                    pt(right, baseline(rect, SMALL_FONT)),
                    SMALL_FONT,
                    t.text_muted,
                )
                .align(Align::End),
            );
            return;
        }
        let midi = matches!(r.kind, FileKind::Midi | FileKind::Tab);
        let secs = r.info.as_ref().and_then(|i| i.duration_secs());
        let known = secs.is_some();
        c.text(
            &TextRun::new(
                // A MIDI file has no audio header: its own label stands where the length is.
                if midi {
                    (if r.kind == FileKind::Tab {
                        "TAB"
                    } else {
                        "MIDI"
                    })
                    .to_string()
                } else {
                    lay::format_duration(secs)
                },
                pt(cols.duration.1, baseline(rect, SMALL_FONT)),
                SMALL_FONT,
                if known { t.text } else { t.text_muted },
            )
            .align(Align::End),
        );
        if let Some(rate) = cols.rate.filter(|_| !midi) {
            let text = r.info.as_ref().map_or_else(
                || "\u{2014}".to_string(),
                |i| lay::format_rate(i.sample_rate),
            );
            c.text(
                &TextRun::new(
                    text,
                    pt(rate.1, baseline(rect, SMALL_FONT)),
                    SMALL_FONT,
                    t.text_muted,
                )
                .align(Align::End),
            );
        }
        if let Some(size) = cols.size {
            c.text(
                &TextRun::new(
                    lay::format_size(r.size),
                    pt(size.1, baseline(rect, SMALL_FONT)),
                    SMALL_FONT,
                    t.text_muted,
                )
                .align(Align::End),
            );
        }
    }

    /// The thumbnail levels of an audio row, when it has a readable one of its current size.
    fn thumb_of(&self, r: &FileRow) -> Option<&[u8]> {
        if !matches!(r.kind, FileKind::Audio(_)) {
            return None;
        }
        self.thumbs
            .get(&r.path)
            .filter(|(size, levels)| *size == r.size && !levels.is_empty())
            .map(|(_, levels)| levels.as_slice())
    }

    /// A small waveform: one bar per level, centred in `area`.
    fn paint_thumb(&self, c: &mut dyn Canvas, area: Rect, levels: &[u8]) {
        let color = self.theme.cable_audio.with_alpha(0.75);
        let mid = area.center().y;
        let half = area.height() / 2.0;
        let n = levels.len() as f64;
        let step = area.width() / n;
        for (i, &level) in levels.iter().enumerate() {
            let h = (f64::from(level) / 255.0 * half).max(0.5);
            let x = area.x0 + i as f64 * step;
            c.fill_with(
                Rect::new(x, mid - h, x + (step - 0.5).max(0.5), mid + h),
                color,
            );
        }
    }

    fn paint_menu(&self, c: &mut dyn Canvas, m: &Menu) {
        let t = &self.theme;
        c.fill_with(
            RoundedRect::from_rect(m.rect + vello::kurbo::Vec2::new(2.0, 3.0), 6.0),
            Color::from_rgba8(0, 0, 0, 90),
        );
        c.fill_with(RoundedRect::from_rect(m.rect, 6.0), t.browser_bg);
        c.stroke_with(RoundedRect::from_rect(m.rect, 6.0), 1.0, t.section_line);
        for (i, item) in m.items.iter().enumerate() {
            let r = m.item_rect(i);
            if item.act.is_none() {
                c.fill_with(
                    Rect::new(
                        r.x0 + 6.0,
                        r.center().y - 0.5,
                        r.x1 - 6.0,
                        r.center().y + 0.5,
                    ),
                    t.section_line,
                );
                continue;
            }
            if m.hover == Some(i) && item.enabled {
                c.fill_with(RoundedRect::from_rect(r, 4.0), t.selection);
            }
            let color = if item.enabled { t.text } else { t.text_muted };
            let base = baseline(r, menu::FONT);
            if item.checked == Some(true) {
                c.text(&TextRun::new(
                    "\u{2713}",
                    pt(r.x0 + 7.0, base),
                    menu::FONT,
                    color,
                ));
            }
            c.text(&TextRun::new(
                item.label.clone(),
                pt(r.x0 + 24.0, base),
                menu::FONT,
                color,
            ));
        }
    }
}
