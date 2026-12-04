//! An incremental parser for server-sent events.
//!
//! Chunks of the answer arrive cut anywhere: in the middle of a line, of a multi-byte character,
//! between the `\r` and the `\n` of a line end. [`SseParser::feed`] keeps what is unfinished and
//! returns the events that are complete. Comment lines (`: ping`) are dropped.

/// One event: its name (`event:` line) and its data (the `data:` lines joined by newlines).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SseEvent {
    /// The event name, if the server gave one.
    pub event: Option<String>,
    /// The data.
    pub data: String,
}

/// The parser state between two chunks.
#[derive(Debug, Default)]
pub struct SseParser {
    line: Vec<u8>,
    skip_lf: bool,
    event: Option<String>,
    data: String,
    has_data: bool,
    started: bool,
}

impl SseParser {
    /// A parser at the start of a stream.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `bytes` and returns the events completed by them.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<SseEvent> {
        let mut out = Vec::new();
        for &b in bytes {
            if self.skip_lf {
                self.skip_lf = false;
                if b == b'\n' {
                    continue;
                }
            }
            match b {
                b'\r' => {
                    self.skip_lf = true;
                    self.end_line(&mut out);
                }
                b'\n' => self.end_line(&mut out),
                _ => self.line.push(b),
            }
        }
        out
    }

    /// The stream ended: the event in progress, if it has data (a server that closes without a
    /// last blank line).
    pub fn finish(&mut self) -> Option<SseEvent> {
        if !self.line.is_empty() {
            let mut out = Vec::new();
            self.end_line(&mut out);
            if let Some(e) = out.pop() {
                return Some(e);
            }
        }
        self.dispatch()
    }

    fn end_line(&mut self, out: &mut Vec<SseEvent>) {
        let raw = std::mem::take(&mut self.line);
        if raw.is_empty() {
            out.extend(self.dispatch());
            return;
        }
        let mut text = String::from_utf8_lossy(&raw).into_owned();
        if !self.started {
            self.started = true;
            if let Some(rest) = text.strip_prefix('\u{feff}') {
                text = rest.to_owned();
            }
        }
        if text.starts_with(':') {
            return;
        }
        let (field, value) = match text.split_once(':') {
            Some((f, v)) => (f, v.strip_prefix(' ').unwrap_or(v)),
            None => (text.as_str(), ""),
        };
        match field {
            "event" => self.event = Some(value.to_owned()),
            "data" => {
                if self.has_data {
                    self.data.push('\n');
                }
                self.data.push_str(value);
                self.has_data = true;
            }
            _ => {}
        }
    }

    fn dispatch(&mut self) -> Option<SseEvent> {
        let event = self.event.take();
        let had = std::mem::take(&mut self.has_data);
        let data = std::mem::take(&mut self.data);
        had.then_some(SseEvent { event, data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(chunks: &[&[u8]]) -> Vec<SseEvent> {
        let mut p = SseParser::new();
        let mut out = Vec::new();
        for c in chunks {
            out.extend(p.feed(c));
        }
        out.extend(p.finish());
        out
    }

    #[test]
    fn one_event_with_a_name() {
        let e = all(&[b"event: ping\ndata: {\"type\": \"ping\"}\n\n"]);
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].event.as_deref(), Some("ping"));
        assert_eq!(e[0].data, "{\"type\": \"ping\"}");
    }

    #[test]
    fn chunks_cut_anywhere_give_the_same_events() {
        let whole =
            "event: a\ndata: 1\n\n: comment\n\ndata: 2\ndata: 3\n\nevent: b\r\ndata: é\r\n\r\n";
        let expect = all(&[whole.as_bytes()]);
        assert_eq!(expect.len(), 3);
        for cut in 1..whole.len() {
            let (a, b) = whole.as_bytes().split_at(cut);
            assert_eq!(all(&[a, b]), expect, "cut at {cut}");
        }
        let singles: Vec<&[u8]> = whole.as_bytes().chunks(1).collect();
        assert_eq!(all(&singles), expect);
    }

    #[test]
    fn multi_line_data_is_joined_and_comments_are_dropped() {
        let e = all(&[b": hi\ndata: a\ndata: b\n\n"]);
        assert_eq!(
            e,
            vec![SseEvent {
                event: None,
                data: "a\nb".into()
            }]
        );
    }

    #[test]
    fn crlf_and_cr_line_ends() {
        let e = all(&[b"data: x\r\n\r\ndata: y\r\rdata: z\n\n"]);
        let d: Vec<_> = e.iter().map(|e| e.data.as_str()).collect();
        assert_eq!(d, ["x", "y", "z"]);
    }

    #[test]
    fn an_event_without_data_is_not_dispatched() {
        assert!(all(&[b"event: ping\n\n"]).is_empty());
    }

    #[test]
    fn a_last_event_without_a_blank_line_is_flushed_at_the_end() {
        let e = all(&[b"data: tail"]);
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].data, "tail");
    }

    #[test]
    fn a_data_line_without_space_and_an_empty_value() {
        let e = all(&[b"data:x\n\ndata\n\n"]);
        assert_eq!(e[0].data, "x");
        assert_eq!(e[1].data, "");
    }
}
