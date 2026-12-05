//! Help > Assistant Send Log: every request the assistant made, as a table.
//!
//! One row per request, newest first: when (UTC), who got it, the model, what it carried, how
//! much went up and came down, the tokens and the cost. Selecting a row shows the request as it
//! was sent, with the key already hidden by the transport. **Export...** writes the records to a
//! file, **Clear** empties the log, **Close** (or Esc) leaves. The view reads the records once
//! when it opens and again after a Clear; it never writes anything itself.

use atomik_ai::SendLogRecord;
use atomik_ui::kurbo::{Point, Rect, RoundedRect, Size};
use atomik_ui::peniko::Color;
use atomik_ui::{Align, Canvas, CanvasExt, Help, Key, PointerButton, TextRun, Theme, UiEvent};

const PAD: f64 = 20.0;
const HEAD_H: f64 = 24.0;
const ROW_H: f64 = 22.0;
const LIST_ROWS: usize = 9;
const BUTTON: (f64, f64) = (110.0, 28.0);
const BODY_LINE: f64 = 14.0;
/// The most characters of a request shown (a request can be megabytes).
const BODY_CHARS: usize = 24_000;
/// The characters of a body line.
const BODY_WRAP: usize = 118;

/// What the view asks of the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendLogOutcome {
    /// Stays open.
    Open,
    /// Closed.
    Close,
    /// Empty the log.
    Clear,
    /// Ask for a file to write the records to.
    Export,
}

/// The send log view.
#[derive(Debug, Clone)]
pub struct SendLogView {
    rows: Vec<SendLogRecord>,
    sel: Option<usize>,
    scroll: usize,
    body_scroll: usize,
    hover: Option<Point>,
    message: Option<String>,
}

/// `YYYY-MM-DD HH:MM` (UTC) of a time in seconds since the Unix epoch.
pub fn format_time(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rest = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}",
        rest / 3600,
        rest % 3600 / 60
    )
}

/// A size in bytes as `812 B`, `3.4 KB`, `1.2 MB`.
pub fn format_bytes(n: u64) -> String {
    if n < 1000 {
        format!("{n} B")
    } else if n < 1_000_000 {
        format!("{:.1} KB", n as f64 / 1000.0)
    } else {
        format!("{:.1} MB", n as f64 / 1_000_000.0)
    }
}

fn cost_text(r: &SendLogRecord) -> String {
    match r.cost_usd {
        Some(c) if c >= 0.01 => format!("${c:.2}"),
        Some(c) if c > 0.0 => format!("${c:.4}"),
        Some(_) => "$0.00".to_owned(),
        None => "-".to_owned(),
    }
}

fn tokens_text(r: &SendLogRecord) -> String {
    r.usage.map_or_else(
        || "-".to_owned(),
        |u| {
            (u.input_tokens + u.cache_read_tokens + u.cache_write_tokens + u.output_tokens)
                .to_string()
        },
    )
}

fn clip(text: &str, chars: usize) -> String {
    if text.chars().count() <= chars {
        text.to_owned()
    } else {
        let head: String = text.chars().take(chars.saturating_sub(1)).collect();
        format!("{head}\u{2026}")
    }
}

impl SendLogView {
    /// A view of `records` (oldest first, as the file keeps them); it shows the newest first.
    pub fn new(mut records: Vec<SendLogRecord>) -> Self {
        records.reverse();
        Self {
            rows: records,
            sel: None,
            scroll: 0,
            body_scroll: 0,
            hover: None,
            message: None,
        }
    }

    /// Replaces the records (after a Clear).
    pub fn set_records(&mut self, mut records: Vec<SendLogRecord>) {
        records.reverse();
        self.rows = records;
        self.sel = None;
        self.scroll = 0;
        self.body_scroll = 0;
    }

    /// A line shown under the table ("12 records written").
    pub fn set_message(&mut self, message: String) {
        self.message = Some(message);
    }

    /// The rows, newest first.
    pub fn rows(&self) -> &[SendLogRecord] {
        &self.rows
    }

    /// The selected row.
    pub fn selected(&self) -> Option<&SendLogRecord> {
        self.sel.and_then(|i| self.rows.get(i))
    }

    /// The text of one cell of the table: columns are time, provider, model, kinds, size, tokens
    /// and cost.
    pub fn cells(record: &SendLogRecord) -> [String; 7] {
        let who = if record.local {
            atomik_ui::i18n::tr(&format!("{} (this computer)", record.provider)).into_owned()
        } else {
            record.host.clone()
        };
        let kinds = match &record.error {
            Some(e) if record.status.is_none_or(|s| !(200..300).contains(&s)) => {
                atomik_ui::i18n::tr(&format!("failed: {e}")).into_owned()
            }
            _ => record.kinds.join("; "),
        };
        [
            format_time(record.time_secs),
            who,
            if record.model.is_empty() {
                "-".to_owned()
            } else {
                record.model.clone()
            },
            kinds,
            atomik_ui::i18n::tr(&format!(
                "{} up, {} down",
                format_bytes(record.bytes_up),
                format_bytes(record.bytes_down)
            ))
            .into_owned(),
            tokens_text(record),
            cost_text(record),
        ]
    }

    /// The lines of the selected request, wrapped.
    pub fn body_lines(&self) -> Vec<String> {
        let Some(r) = self.selected() else {
            return Vec::new();
        };
        let mut head = format!(
            "status {}",
            r.status
                .map_or_else(|| "none".to_owned(), |s| s.to_string())
        );
        if let Some(id) = &r.request_id {
            head.push_str(&format!(" - request id {id}"));
        }
        if let Some(e) = &r.error {
            head.push_str(&format!(" - {e}"));
        }
        let mut lines = vec![head];
        let text: String = r.request_text.chars().take(BODY_CHARS).collect();
        for raw in text.lines() {
            if raw.is_empty() {
                lines.push(String::new());
                continue;
            }
            let chars: Vec<char> = raw.chars().collect();
            for piece in chars.chunks(BODY_WRAP) {
                lines.push(piece.iter().collect());
            }
        }
        if r.request_text.chars().count() > BODY_CHARS {
            lines.push("... (cut: the whole request is in the exported file)".to_owned());
        }
        lines
    }

    /// The card in a window of `view`.
    pub fn rect(&self, view: Size) -> Rect {
        let w = (view.width - 32.0).clamp(320.0, 980.0);
        let h = (view.height - 32.0).clamp(300.0, 640.0);
        let x0 = ((view.width - w) / 2.0).max(0.0);
        let y0 = ((view.height - h) / 2.0).max(0.0);
        Rect::new(x0, y0, x0 + w, y0 + h)
    }

    fn table(&self, view: Size) -> Rect {
        let r = self.rect(view);
        Rect::new(
            r.x0 + PAD,
            r.y0 + 52.0,
            r.x1 - PAD,
            r.y0 + 52.0 + HEAD_H + ROW_H * LIST_ROWS as f64,
        )
    }

    fn body(&self, view: Size) -> Rect {
        let r = self.rect(view);
        let t = self.table(view);
        Rect::new(t.x0, t.y1 + 28.0, t.x1, r.y1 - PAD - BUTTON.1 - 12.0)
    }

    /// The Close button.
    pub fn close_button(&self, view: Size) -> Rect {
        let r = self.rect(view);
        Rect::new(
            r.x1 - PAD - BUTTON.0,
            r.y1 - PAD - BUTTON.1 + 6.0,
            r.x1 - PAD,
            r.y1 - PAD + 6.0,
        )
    }

    /// The Clear button.
    pub fn clear_button(&self, view: Size) -> Rect {
        let c = self.close_button(view);
        Rect::new(c.x0 - 10.0 - BUTTON.0, c.y0, c.x0 - 10.0, c.y1)
    }

    /// The Export button.
    pub fn export_button(&self, view: Size) -> Rect {
        let c = self.clear_button(view);
        Rect::new(c.x0 - 10.0 - BUTTON.0, c.y0, c.x0 - 10.0, c.y1)
    }

    /// The column edges of the table, as fractions of its width.
    fn columns(table: Rect) -> [f64; 8] {
        let w = table.width();
        let f = [0.0, 0.14, 0.29, 0.42, 0.62, 0.80, 0.90, 1.0];
        let mut out = [0.0; 8];
        for (o, f) in out.iter_mut().zip(f) {
            *o = table.x0 + w * f;
        }
        out
    }

    fn row_rect(&self, view: Size, visible: usize) -> Rect {
        let t = self.table(view);
        let y = t.y0 + HEAD_H + visible as f64 * ROW_H;
        Rect::new(t.x0, y, t.x1, y + ROW_H)
    }

    fn max_scroll(&self) -> usize {
        self.rows.len().saturating_sub(LIST_ROWS)
    }

    /// Handles an event of the window of size `view`. The view is modal.
    pub fn handle(&mut self, event: &UiEvent, view: Size) -> SendLogOutcome {
        match event {
            UiEvent::Key {
                key: Key::Escape,
                pressed: true,
                ..
            } => return SendLogOutcome::Close,
            UiEvent::Key {
                key: Key::Down,
                pressed: true,
                ..
            } => self.step(1),
            UiEvent::Key {
                key: Key::Up,
                pressed: true,
                ..
            } => self.step(-1),
            UiEvent::PointerMove { pos, .. } => self.hover = Some(*pos),
            UiEvent::PointerLeave => self.hover = None,
            UiEvent::Wheel { delta, pos, .. } => {
                let steps = (-delta.y * 3.0).round() as i64;
                if self.body(view).contains(*pos) {
                    let max = self.body_lines().len().saturating_sub(self.body_rows(view));
                    self.body_scroll =
                        (self.body_scroll as i64 + steps).clamp(0, max as i64) as usize;
                } else {
                    self.scroll =
                        (self.scroll as i64 + steps).clamp(0, self.max_scroll() as i64) as usize;
                }
            }
            UiEvent::PointerDown {
                pos,
                button: PointerButton::Primary,
                ..
            } => {
                if self.close_button(view).contains(*pos) || !self.rect(view).contains(*pos) {
                    return SendLogOutcome::Close;
                }
                if self.clear_button(view).contains(*pos) {
                    return SendLogOutcome::Clear;
                }
                if self.export_button(view).contains(*pos) {
                    return SendLogOutcome::Export;
                }
                for v in 0..LIST_ROWS {
                    let i = self.scroll + v;
                    if i < self.rows.len() && self.row_rect(view, v).contains(*pos) {
                        self.sel = Some(i);
                        self.body_scroll = 0;
                    }
                }
            }
            _ => {}
        }
        SendLogOutcome::Open
    }

    fn step(&mut self, delta: i64) {
        if self.rows.is_empty() {
            return;
        }
        let next = match self.sel {
            None => 0,
            Some(i) => (i as i64 + delta).clamp(0, self.rows.len() as i64 - 1) as usize,
        };
        self.sel = Some(next);
        self.body_scroll = 0;
        if next < self.scroll {
            self.scroll = next;
        } else if next >= self.scroll + LIST_ROWS {
            self.scroll = next + 1 - LIST_ROWS;
        }
    }

    fn body_rows(&self, view: Size) -> usize {
        ((self.body(view).height() / BODY_LINE).floor() as usize).max(1)
    }

    /// What the button under `pos` does.
    pub fn help_at(&self, view: Size, pos: Point) -> Option<Help> {
        [
            (
                self.export_button(view),
                "Write the records to a file you choose",
            ),
            (
                self.clear_button(view),
                "Delete every record of the send log",
            ),
            (self.close_button(view), "Close the send log"),
        ]
        .into_iter()
        .find(|(r, _)| r.contains(pos))
        .map(|(r, text)| Help::new(r, text))
    }

    /// Paints the dimmed backdrop and the card (logical units).
    pub fn paint(&self, canvas: &mut dyn Canvas, theme: &Theme, view: Size) {
        canvas.fill_with(
            Rect::from_origin_size(Point::ZERO, view),
            Color::from_rgba8(0, 0, 0, 140),
        );
        let r = self.rect(view);
        let card = RoundedRect::from_rect(r, 10.0);
        canvas.fill_with(card, theme.browser_bg);
        canvas.stroke_with(card, 1.0, theme.section_line);
        canvas.text(
            &TextRun::new(
                "Assistant Send Log",
                Point::new(r.x0 + PAD, r.y0 + 30.0),
                16.0,
                theme.text,
            )
            .weight(600),
        );
        let t = self.table(view);
        let cols = Self::columns(t);
        for (i, head) in [
            "Time (UTC)",
            "To",
            "Model",
            "Carried",
            "Size",
            "Tokens",
            "Cost",
        ]
        .into_iter()
        .enumerate()
        {
            canvas.text(
                &TextRun::new(
                    head,
                    Point::new(cols[i] + 6.0, t.y0 + 16.0),
                    11.5,
                    theme.text_muted,
                )
                .weight(600),
            );
        }
        canvas.stroke_with(
            atomik_ui::kurbo::Line::new(
                Point::new(t.x0, t.y0 + HEAD_H),
                Point::new(t.x1, t.y0 + HEAD_H),
            ),
            1.0,
            theme.section_line,
        );
        if self.rows.is_empty() {
            canvas.text(&TextRun::new(
                "Nothing has been sent yet.",
                Point::new(t.x0 + 6.0, t.y0 + HEAD_H + 20.0),
                12.5,
                theme.text_muted,
            ));
        }
        for v in 0..LIST_ROWS {
            let i = self.scroll + v;
            let Some(rec) = self.rows.get(i) else { break };
            let rr = self.row_rect(view, v);
            let shape = RoundedRect::from_rect(rr, 4.0);
            if self.sel == Some(i) {
                canvas.fill_with(shape, theme.selection);
            } else if self.hover.is_some_and(|p| rr.contains(p)) {
                canvas.fill_with(shape, theme.browser_row);
            }
            let failed = rec.error.is_some() && rec.status.is_none_or(|s| !(200..300).contains(&s));
            for (c, cell) in Self::cells(rec).iter().enumerate() {
                let w = cols[c + 1] - cols[c];
                canvas.text(&TextRun::verbatim(
                    clip(cell, ((w - 8.0) / 6.4) as usize),
                    Point::new(cols[c] + 6.0, rr.y0 + 15.5),
                    11.5,
                    if failed && c == 3 {
                        theme.warning
                    } else {
                        theme.text
                    },
                ));
            }
        }
        // The request.
        let b = self.body(view);
        canvas.text(
            &TextRun::new(
                "The request as it was sent (the key is hidden)",
                Point::new(b.x0, b.y0 - 8.0),
                11.5,
                theme.text_muted,
            )
            .weight(600),
        );
        canvas.fill_with(RoundedRect::from_rect(b, 6.0), theme.browser_row);
        canvas.push_clip(&b.into());
        let lines = self.body_lines();
        if lines.is_empty() {
            canvas.text(&TextRun::new(
                "Select a row to read the request.",
                Point::new(b.x0 + 8.0, b.y0 + 18.0),
                12.0,
                theme.text_muted,
            ));
        }
        for (n, line) in lines
            .iter()
            .skip(self.body_scroll)
            .take(self.body_rows(view))
            .enumerate()
        {
            canvas.text(&TextRun::verbatim(
                line.clone(),
                Point::new(b.x0 + 8.0, b.y0 + 12.0 + n as f64 * BODY_LINE),
                11.0,
                theme.text,
            ));
        }
        canvas.pop_clip();
        if let Some(m) = &self.message {
            canvas.text(&TextRun::new(
                m.clone(),
                Point::new(r.x0 + PAD, r.y1 - PAD - 6.0),
                11.5,
                theme.text_muted,
            ));
        }
        for (rect, label) in [
            (self.export_button(view), "Export..."),
            (self.clear_button(view), "Clear"),
            (self.close_button(view), "Close"),
        ] {
            let lit = self.hover.is_some_and(|p| rect.contains(p));
            canvas.fill_with(
                RoundedRect::from_rect(rect, 6.0),
                if lit {
                    theme.selection
                } else {
                    theme.browser_row
                },
            );
            canvas.text(
                &TextRun::new(
                    label,
                    Point::new(rect.center().x, rect.y0 + 18.5),
                    12.5,
                    theme.text,
                )
                .align(Align::Center),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atomik_ai::Usage;
    use atomik_ui::Modifiers;

    fn rec(t: u64, host: &str, error: Option<&str>) -> SendLogRecord {
        SendLogRecord {
            time_secs: t,
            provider: "anthropic".into(),
            host: host.into(),
            local: false,
            model: "claude-opus-5-5".into(),
            request_id: Some("req_1".into()),
            status: error.is_none().then_some(200),
            error: error.map(str::to_owned),
            bytes_up: 1234,
            bytes_down: 56_789,
            usage: Some(Usage {
                input_tokens: 100,
                output_tokens: 20,
                ..Usage::default()
            }),
            cost_usd: Some(0.0123),
            kinds: vec!["summary rev 7".into(), "notes of c21".into()],
            request_text: "POST https://api.anthropic.com/v1/messages\nx-api-key: \u{2022}\u{2022}\u{2022}\u{2022}\n\n{\"a\":1}".into(),
        }
    }

    fn view() -> Size {
        Size::new(1200.0, 800.0)
    }

    fn down(at: Point) -> UiEvent {
        UiEvent::PointerDown {
            pos: at,
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
            clicks: 1,
        }
    }

    #[test]
    fn the_time_is_a_utc_date() {
        assert_eq!(format_time(1_796_342_400), "2026-12-04 00:00");
        assert_eq!(
            format_time(1_796_342_400 + 3600 * 13 + 60 * 7),
            "2026-12-04 13:07"
        );
        assert_eq!(format_time(0), "1970-01-01 00:00");
    }

    #[test]
    fn the_cells_are_time_provider_model_kinds_size_tokens_and_cost() {
        let c = SendLogView::cells(&rec(1_796_342_400, "api.anthropic.com", None));
        assert_eq!(c[0], "2026-12-04 00:00");
        assert_eq!(c[1], "api.anthropic.com");
        assert_eq!(c[2], "claude-opus-5-5");
        assert_eq!(c[3], "summary rev 7; notes of c21");
        assert_eq!(c[4], "1.2 KB up, 56.8 KB down");
        assert_eq!(c[5], "120");
        assert_eq!(c[6], "$0.01");
        let mut local = rec(0, "localhost", None);
        local.local = true;
        local.model.clear();
        local.usage = None;
        local.cost_usd = None;
        let c = SendLogView::cells(&local);
        assert_eq!(c[1], "anthropic (this computer)");
        assert_eq!(
            (c[2].as_str(), c[5].as_str(), c[6].as_str()),
            ("-", "-", "-")
        );
        let failed = SendLogView::cells(&rec(0, "x", Some("request failed: no network")));
        assert_eq!(failed[3], "failed: request failed: no network");
    }

    #[test]
    fn rows_are_newest_first_and_a_click_shows_the_request() {
        let mut v = SendLogView::new(vec![
            rec(100, "a.example.com", None),
            rec(200, "b.example.com", None),
        ]);
        assert_eq!(v.rows()[0].time_secs, 200);
        assert!(v.body_lines().is_empty());
        let at = v.row_rect(view(), 1).center();
        assert_eq!(v.handle(&down(at), view()), SendLogOutcome::Open);
        assert_eq!(v.selected().unwrap().host, "a.example.com");
        let lines = v.body_lines();
        assert!(lines[0].starts_with("status 200 - request id req_1"));
        assert!(lines.iter().any(|l| l.starts_with("POST https://")));
        let text = lines.join("\n");
        assert!(text.contains("x-api-key: \u{2022}\u{2022}\u{2022}\u{2022}"));
    }

    #[test]
    fn the_arrows_walk_the_list_and_scroll_it() {
        let rows: Vec<_> = (0..30).map(|i| rec(i, "h.example.com", None)).collect();
        let mut v = SendLogView::new(rows);
        let key = |k| UiEvent::Key {
            key: k,
            modifiers: Modifiers::NONE,
            pressed: true,
        };
        for _ in 0..12 {
            v.handle(&key(Key::Down), view());
        }
        assert_eq!(v.sel, Some(11));
        assert!(v.scroll > 0 && v.sel.unwrap() < v.scroll + LIST_ROWS);
        for _ in 0..40 {
            v.handle(&key(Key::Up), view());
        }
        assert_eq!((v.sel, v.scroll), (Some(0), 0));
    }

    #[test]
    fn the_buttons_ask_the_shell_and_escape_closes() {
        let mut v = SendLogView::new(vec![rec(1, "h", None)]);
        let (e, c, x) = (
            v.export_button(view()).center(),
            v.clear_button(view()).center(),
            v.close_button(view()).center(),
        );
        assert_eq!(v.handle(&down(e), view()), SendLogOutcome::Export);
        assert_eq!(v.handle(&down(c), view()), SendLogOutcome::Clear);
        assert_eq!(v.handle(&down(x), view()), SendLogOutcome::Close);
        let esc = UiEvent::Key {
            key: Key::Escape,
            modifiers: Modifiers::NONE,
            pressed: true,
        };
        assert_eq!(v.handle(&esc, view()), SendLogOutcome::Close);
        v.set_records(Vec::new());
        assert!(v.rows().is_empty() && v.selected().is_none());
    }

    #[test]
    fn a_huge_request_is_cut_for_the_screen() {
        let mut r = rec(1, "h", None);
        r.request_text = "x".repeat(1_000_000);
        let mut v = SendLogView::new(vec![r]);
        let at = v.row_rect(view(), 0).center();
        v.handle(&down(at), view());
        let lines = v.body_lines();
        assert!(lines.len() < 400, "{}", lines.len());
        assert!(lines.last().unwrap().starts_with("... (cut"));
    }

    #[test]
    fn the_view_in_french_has_every_text() {
        let mut v = SendLogView::new(vec![
            rec(1_796_342_400, "api.anthropic.com", None),
            rec(5, "x.example.com", Some("request failed: no network")),
        ]);
        let at = v.row_rect(view(), 0).center();
        v.handle(&down(at), view());
        let (_, misses) = atomik_ui::i18n::with_misses(|| {
            atomik_ui::i18n::with_language(atomik_ui::Lang::French, || {
                let mut list = atomik_ui::DisplayList::new();
                v.paint(&mut list, &atomik_ui::Theme::dark(), view());
            })
        });
        let missing: Vec<_> = misses
            .iter()
            .filter(|m| !atomik_ui::i18n::is_part_of_an_entry(atomik_ui::Lang::French, m))
            .filter(|m| {
                m.chars().any(|c| c.is_alphabetic())
                    && !m.chars().any(|c| c.is_ascii_digit())
                    && !m.contains("example")
                    && !m.contains("anthropic")
                    && !m.contains("claude")
                    && !m.contains("POST")
                    && !m.contains("failed:")
                    && !m.contains("x-api-key")
                    && !m.contains("content")
                    && !m.contains("status")
            })
            .collect();
        assert!(missing.is_empty(), "no French entry: {missing:#?}");
    }

    #[test]
    fn the_buttons_have_tooltips() {
        let v = SendLogView::new(Vec::new());
        let e = v.help_at(view(), v.export_button(view()).center()).unwrap();
        assert!(e.text.contains("file"));
        assert!(v.help_at(view(), v.clear_button(view()).center()).is_some());
        assert!(v.help_at(view(), v.close_button(view()).center()).is_some());
        assert!(v.help_at(view(), Point::new(1.0, 1.0)).is_none());
    }

    #[test]
    fn the_parts_fit_in_the_card() {
        let v = SendLogView::new(Vec::new());
        let r = v.rect(view());
        let t = v.table(view());
        let b = v.body(view());
        assert!(t.y1 < b.y0 && b.y1 < v.close_button(view()).y0);
        assert!(t.x0 >= r.x0 && t.x1 <= r.x1);
        assert!(v.export_button(view()).x0 > t.x0);
    }
}
