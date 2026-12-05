//! The send log on disk: one JSON line per request, in the application's data folder.
//!
//! [`FileSendLog`] is the [`SendLogSink`] of the program. It appends the record of every request
//! to `assistant-send-log.jsonl`, and keeps the file inside its retention: records older than a
//! number of days go, and then the oldest records go until the file fits its size. The records
//! carry the request with the key already redacted by the transport; nothing here adds anything
//! else. Reading, clearing and exporting are what the Help > Assistant Send Log view uses.

use crate::sendlog::{SendLogRecord, SendLogSink, unix_seconds};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The file name in the application's data folder.
pub const SEND_LOG_FILE: &str = "assistant-send-log.jsonl";

/// How long and how much the log keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Retention {
    /// Records older than this many days are dropped.
    pub days: u32,
    /// The file is kept under this many bytes.
    pub max_bytes: u64,
}

/// The default: 30 days, 50 MB.
pub const DEFAULT_RETENTION: Retention = Retention {
    days: 30,
    max_bytes: 50 * 1_000_000,
};

const DAY_SECS: u64 = 86_400;
/// How many appends pass between two checks of the retention (a check reads the whole file).
const CHECK_EVERY: u32 = 20;

struct State {
    retention: Retention,
    appended: u32,
}

/// The send log file.
pub struct FileSendLog {
    path: PathBuf,
    state: Mutex<State>,
    clock: fn() -> u64,
}

impl std::fmt::Debug for FileSendLog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FileSendLog")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

impl FileSendLog {
    /// The log at `path`, kept inside `retention`. The retention is applied now, so a log that
    /// grew while the program was closed is trimmed at start.
    pub fn open(path: PathBuf, retention: Retention) -> Self {
        let log = Self {
            path,
            state: Mutex::new(State {
                retention,
                appended: 0,
            }),
            clock: unix_seconds,
        };
        log.prune();
        log
    }

    /// The same log with another clock (tests).
    #[must_use]
    pub fn with_clock(mut self, clock: fn() -> u64) -> Self {
        self.clock = clock;
        self
    }

    /// Where the file is.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Changes the retention and applies it now.
    pub fn set_retention(&self, retention: Retention) {
        if let Ok(mut s) = self.state.lock() {
            s.retention = retention;
        }
        self.prune();
    }

    /// The retention in force.
    pub fn retention(&self) -> Retention {
        self.state.lock().map_or(DEFAULT_RETENTION, |s| s.retention)
    }

    /// Every record in the file, oldest first. A line that cannot be read is skipped.
    pub fn read_all(&self) -> Vec<SendLogRecord> {
        read_records(&self.path)
    }

    /// Empties the log.
    pub fn clear(&self) -> Result<(), String> {
        let _guard = self.state.lock();
        match fs::remove_file(&self.path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }

    /// Writes the log to `dest` as a JSON list of records (the same redacted records the view
    /// shows).
    pub fn export(&self, dest: &Path) -> Result<usize, String> {
        let records = self.read_all();
        let text = serde_json::to_string_pretty(&records).map_err(|e| e.to_string())?;
        write_atomic(dest, text.as_bytes())?;
        Ok(records.len())
    }

    /// Drops what is older than the retention, then the oldest records until the file fits.
    pub fn prune(&self) {
        let Ok(state) = self.state.lock() else {
            return;
        };
        let retention = state.retention;
        let now = (self.clock)();
        let Ok(text) = fs::read_to_string(&self.path) else {
            return;
        };
        let oldest_kept = now.saturating_sub(u64::from(retention.days) * DAY_SECS);
        let mut lines: Vec<(u64, &str)> = text
            .lines()
            .filter(|l| !l.trim().is_empty())
            .filter_map(|l| {
                let record: SendLogRecord = serde_json::from_str(l).ok()?;
                (record.time_secs >= oldest_kept).then_some((record.time_secs, l))
            })
            .collect();
        let mut total: u64 = lines.iter().map(|(_, l)| l.len() as u64 + 1).sum();
        let mut first = 0;
        while total > retention.max_bytes && first < lines.len() {
            total -= lines[first].1.len() as u64 + 1;
            first += 1;
        }
        lines.drain(..first);
        let kept: String = lines.iter().map(|(_, l)| format!("{l}\n")).collect();
        if kept.len() != text.len() {
            if kept.is_empty() {
                let _ = fs::remove_file(&self.path);
            } else if let Err(e) = write_atomic(&self.path, kept.as_bytes()) {
                log::warn!("the assistant send log could not be trimmed: {e}");
            }
        }
    }
}

impl SendLogSink for FileSendLog {
    fn record(&self, record: SendLogRecord) {
        let Ok(line) = serde_json::to_string(&record) else {
            return;
        };
        let due = {
            let Ok(mut state) = self.state.lock() else {
                return;
            };
            if let Some(dir) = self.path.parent() {
                let _ = fs::create_dir_all(dir);
            }
            let written = OpenOptions::new()
                .create(true)
                .append(true)
                .open(&self.path)
                .and_then(|mut f| f.write_all(format!("{line}\n").as_bytes()));
            if let Err(e) = written {
                log::warn!("the assistant send log could not be written: {e}");
                return;
            }
            state.appended += 1;
            // A single record can be large (a request body): check the size at once then.
            let big = line.len() as u64 > state.retention.max_bytes / 10;
            if state.appended >= CHECK_EVERY || big {
                state.appended = 0;
                true
            } else {
                false
            }
        };
        if due {
            self.prune();
        }
    }
}

/// The records of a log file, oldest first.
pub fn read_records(path: &Path) -> Vec<SendLogRecord> {
    fs::read_to_string(path)
        .map(|text| {
            text.lines()
                .filter_map(|l| serde_json::from_str(l).ok())
                .collect()
        })
        .unwrap_or_default()
}

/// Writes `bytes` to `path` through a temporary file next to it.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        e.to_string()
    })
}

/// A sink that hands every record to several sinks, in order.
#[derive(Default)]
pub struct FanOutSink {
    sinks: Vec<std::sync::Arc<dyn SendLogSink>>,
}

impl FanOutSink {
    /// A sink over `sinks`.
    pub fn new(sinks: Vec<std::sync::Arc<dyn SendLogSink>>) -> Self {
        Self { sinks }
    }
}

impl SendLogSink for FanOutSink {
    fn record(&self, record: SendLogRecord) {
        for sink in &self.sinks {
            sink.record(record.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> u64 {
        10_000_000
    }

    fn record(time: u64, body: &str) -> SendLogRecord {
        SendLogRecord {
            time_secs: time,
            provider: "anthropic".into(),
            host: "api.anthropic.com".into(),
            local: false,
            model: "claude-opus-5-5".into(),
            request_id: None,
            status: Some(200),
            error: None,
            bytes_up: body.len() as u64,
            bytes_down: 10,
            usage: None,
            cost_usd: Some(0.01),
            kinds: vec!["messages: 1".into()],
            request_text: body.into(),
        }
    }

    fn dir(name: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("atomik-ai-sendlog-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn records_are_appended_and_read_back() {
        let d = dir("append");
        let log = FileSendLog::open(d.join(SEND_LOG_FILE), DEFAULT_RETENTION).with_clock(now);
        log.record(record(now() - 10, "one"));
        log.record(record(now() - 5, "two"));
        let all = log.read_all();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].request_text, "one");
        assert_eq!(all[1].request_text, "two");
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn records_older_than_the_days_are_dropped() {
        let d = dir("days");
        let log = FileSendLog::open(
            d.join(SEND_LOG_FILE),
            Retention {
                days: 30,
                max_bytes: 1_000_000,
            },
        )
        .with_clock(now);
        log.record(record(now() - 31 * DAY_SECS, "old"));
        log.record(record(now() - 29 * DAY_SECS, "recent"));
        log.prune();
        let all = log.read_all();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].request_text, "recent");
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn the_oldest_go_first_when_the_file_is_too_big() {
        let d = dir("size");
        let log = FileSendLog::open(
            d.join(SEND_LOG_FILE),
            Retention {
                days: 30,
                max_bytes: 3_000,
            },
        )
        .with_clock(now);
        let body = "x".repeat(900);
        for i in 0..6 {
            log.record(record(now() - 100 + i, &format!("{i}{body}")));
        }
        log.prune();
        let all = log.read_all();
        let size = fs::metadata(log.path()).unwrap().len();
        assert!(size <= 3_000, "{size}");
        assert!(!all.is_empty() && all.len() < 6, "{}", all.len());
        // What stays is the newest.
        assert!(all.last().unwrap().request_text.starts_with('5'));
        assert!(
            all.first()
                .unwrap()
                .request_text
                .starts_with(char::is_numeric)
        );
        assert!(all[0].time_secs < all[all.len() - 1].time_secs);
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn a_tighter_retention_applies_at_once() {
        let d = dir("tighter");
        let log = FileSendLog::open(d.join(SEND_LOG_FILE), DEFAULT_RETENTION).with_clock(now);
        log.record(record(now() - 20 * DAY_SECS, "twenty days"));
        log.record(record(now() - DAY_SECS, "one day"));
        log.set_retention(Retention {
            days: 7,
            max_bytes: 1_000_000,
        });
        assert_eq!(log.read_all().len(), 1);
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn clear_and_export() {
        let d = dir("clear");
        let log = FileSendLog::open(d.join(SEND_LOG_FILE), DEFAULT_RETENTION).with_clock(now);
        log.record(record(now() - 1, "a"));
        log.record(record(now() - 1, "b"));
        let out = d.join("export.json");
        assert_eq!(log.export(&out).unwrap(), 2);
        let back: Vec<SendLogRecord> =
            serde_json::from_str(&fs::read_to_string(&out).unwrap()).unwrap();
        assert_eq!(back.len(), 2);
        log.clear().unwrap();
        assert!(log.read_all().is_empty());
        log.clear().unwrap();
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn a_damaged_line_is_skipped() {
        let d = dir("damaged");
        let path = d.join(SEND_LOG_FILE);
        let good = serde_json::to_string(&record(now(), "ok")).unwrap();
        fs::write(&path, format!("not json\n{good}\n{{\"half\":\n")).unwrap();
        assert_eq!(read_records(&path).len(), 1);
        let _ = fs::remove_dir_all(d);
    }
}
