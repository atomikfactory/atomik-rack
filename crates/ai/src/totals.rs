//! What the assistant has cost: this run's total and this month's.
//!
//! Every request adds its tokens and its cost ([`CostTotals::add`], or as a [`SendLogSink`]: the
//! transport's record of a request carries both). The month's total is kept in a small file in the
//! application's data folder and starts again when the month changes. There is no cap: the totals
//! are shown, never used to stop a request. A request whose model has no price adds its tokens and
//! counts as unpriced, so the dollar total is never a guess.

use crate::message::Usage;
use crate::sendlog::{SendLogRecord, SendLogSink, unix_seconds};
use crate::sendlog_file::write_atomic;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Mutex;

/// The file name in the application's data folder.
pub const TOTALS_FILE: &str = "assistant-cost.json";

/// A sum of requests.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Totals {
    /// Requests counted.
    pub requests: u64,
    /// Input tokens (cached ones included).
    pub input_tokens: u64,
    /// Output tokens.
    pub output_tokens: u64,
    /// The cost in dollars of the requests that had a price.
    pub cost_usd: f64,
    /// Requests whose model has no price (their tokens are counted, their cost is not).
    pub unpriced: u64,
}

impl Totals {
    fn add(&mut self, cost: Option<f64>, usage: Option<&Usage>) {
        self.requests += 1;
        if let Some(u) = usage {
            self.input_tokens += u.input_tokens + u.cache_read_tokens + u.cache_write_tokens;
            self.output_tokens += u.output_tokens;
        }
        match cost {
            Some(c) if c.is_finite() && c >= 0.0 => self.cost_usd += c,
            _ => self.unpriced += 1,
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Saved {
    /// `YYYY-MM`, UTC.
    month: String,
    #[serde(flatten)]
    totals: Totals,
}

struct Inner {
    session: Totals,
    month: String,
    month_totals: Totals,
}

/// The totals of the session and of the month.
pub struct CostTotals {
    path: Option<PathBuf>,
    inner: Mutex<Inner>,
    clock: fn() -> u64,
}

impl std::fmt::Debug for CostTotals {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CostTotals").finish_non_exhaustive()
    }
}

/// `YYYY-MM` (UTC) of a time in seconds since the Unix epoch.
pub fn month_of(secs: u64) -> String {
    // Days since 1970-01-01 to a civil date (Howard Hinnant's algorithm).
    let z = (secs / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}")
}

impl CostTotals {
    /// Totals kept in `path` (`None`: in memory only). The month's total is read from the file
    /// when the file is of this month.
    pub fn open(path: Option<PathBuf>) -> Self {
        Self::open_with_clock(path, unix_seconds)
    }

    /// [`Self::open`] with another clock (tests).
    pub fn open_with_clock(path: Option<PathBuf>, clock: fn() -> u64) -> Self {
        let month = month_of(clock());
        let saved: Saved = path
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        let month_totals = if saved.month == month {
            saved.totals
        } else {
            Totals::default()
        };
        Self {
            path,
            inner: Mutex::new(Inner {
                session: Totals::default(),
                month,
                month_totals,
            }),
            clock,
        }
    }

    /// Adds one request.
    pub fn add(&self, cost: Option<f64>, usage: Option<&Usage>) {
        let Ok(mut inner) = self.inner.lock() else {
            return;
        };
        Self::roll(&mut inner, (self.clock)());
        inner.session.add(cost, usage);
        inner.month_totals.add(cost, usage);
        if let Some(path) = &self.path {
            let saved = Saved {
                month: inner.month.clone(),
                totals: inner.month_totals,
            };
            if let Ok(text) = serde_json::to_string_pretty(&saved)
                && let Err(e) = write_atomic(path, text.as_bytes())
            {
                log::warn!("the assistant cost totals could not be saved: {e}");
            }
        }
    }

    fn roll(inner: &mut Inner, now: u64) {
        let month = month_of(now);
        if month != inner.month {
            inner.month = month;
            inner.month_totals = Totals::default();
        }
    }

    /// This run's total.
    pub fn session(&self) -> Totals {
        self.inner.lock().map(|i| i.session).unwrap_or_default()
    }

    /// This month's total (zero when the month has changed since the last request).
    pub fn month(&self) -> Totals {
        let Ok(mut inner) = self.inner.lock() else {
            return Totals::default();
        };
        Self::roll(&mut inner, (self.clock)());
        inner.month_totals
    }

    /// Forgets the month's total and this run's (the file too).
    pub fn reset(&self) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.session = Totals::default();
            inner.month_totals = Totals::default();
        }
        if let Some(path) = &self.path {
            let _ = std::fs::remove_file(path);
        }
    }
}

impl SendLogSink for CostTotals {
    fn record(&self, record: SendLogRecord) {
        if record.usage.is_some() || record.cost_usd.is_some() {
            self.add(record.cost_usd, record.usage.as_ref());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 2026-12-04T00:00:00Z
    fn december() -> u64 {
        1_796_342_400
    }

    // 2027-01-02T00:00:00Z
    fn january() -> u64 {
        1_798_848_000
    }

    #[test]
    fn the_month_is_read_from_the_clock() {
        assert_eq!(month_of(0), "1970-01");
        assert_eq!(month_of(951_782_400), "2000-02");
        assert_eq!(month_of(december()), "2026-12");
        assert_eq!(month_of(january()), "2027-01");
    }

    fn usage(i: u64, o: u64) -> Usage {
        Usage {
            input_tokens: i,
            output_tokens: o,
            ..Usage::default()
        }
    }

    #[test]
    fn requests_add_up_and_an_unpriced_one_adds_tokens_only() {
        let t = CostTotals::open_with_clock(None, december);
        t.add(Some(0.25), Some(&usage(1000, 200)));
        t.add(None, Some(&usage(500, 100)));
        t.add(Some(0.0), None);
        let s = t.session();
        assert_eq!(s.requests, 3);
        assert_eq!(s.input_tokens, 1500);
        assert_eq!(s.output_tokens, 300);
        assert!((s.cost_usd - 0.25).abs() < 1e-12);
        assert_eq!(s.unpriced, 1);
        assert_eq!(t.month(), s);
    }

    #[test]
    fn the_month_persists_and_the_session_does_not() {
        let dir = std::env::temp_dir().join(format!("atomik-ai-totals-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join(TOTALS_FILE);
        {
            let t = CostTotals::open_with_clock(Some(path.clone()), december);
            t.add(Some(1.5), Some(&usage(10, 10)));
        }
        let t = CostTotals::open_with_clock(Some(path.clone()), december);
        assert_eq!(t.session().requests, 0);
        assert!((t.month().cost_usd - 1.5).abs() < 1e-12);
        // A new month starts again.
        let t = CostTotals::open_with_clock(Some(path), january);
        assert_eq!(t.month().requests, 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_record_adds_itself() {
        let t = CostTotals::open_with_clock(None, december);
        let record = SendLogRecord {
            time_secs: december(),
            provider: "ollama".into(),
            host: "localhost".into(),
            local: true,
            model: "m".into(),
            request_id: None,
            status: Some(200),
            error: None,
            bytes_up: 1,
            bytes_down: 1,
            usage: Some(usage(7, 3)),
            cost_usd: Some(0.0),
            kinds: Vec::new(),
            request_text: String::new(),
        };
        t.record(record.clone());
        let mut failed = record;
        failed.usage = None;
        failed.cost_usd = None;
        t.record(failed);
        assert_eq!(t.session().requests, 1);
        assert_eq!(t.session().input_tokens, 7);
    }
}
