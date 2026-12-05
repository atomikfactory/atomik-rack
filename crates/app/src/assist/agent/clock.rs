//! The clock of the assistant: milliseconds on a monotonic origin, for the limits of a request.
//!
//! Only the limits (wall time of a request, requests a minute) read it; nothing audible or saved
//! depends on it. A test fixes it ([`AssistClock::fixed`]) so the limits can be checked without
//! waiting.

use std::time::Instant;

/// Milliseconds since the clock was made, or a fixed value in a test.
#[derive(Debug, Clone, Copy)]
pub struct AssistClock {
    started: Instant,
    fixed: Option<u64>,
}

impl AssistClock {
    /// The real clock.
    // Justification: the time only decides the wall-time limit of a request and the requests a
    // minute; no audio, saved state or render depends on it.
    #[allow(clippy::disallowed_methods)]
    pub fn start() -> Self {
        Self {
            started: Instant::now(),
            fixed: None,
        }
    }

    /// A clock that always says `ms` (tests).
    pub fn fixed(ms: u64) -> Self {
        let mut c = Self::start();
        c.fixed = Some(ms);
        c
    }

    /// Microseconds now.
    pub fn now_us(&self) -> u64 {
        self.fixed.map_or_else(
            || u64::try_from(self.started.elapsed().as_micros()).unwrap_or(u64::MAX),
            |ms| ms.saturating_mul(1_000),
        )
    }

    /// Milliseconds now.
    pub fn now_ms(&self) -> u64 {
        self.fixed.unwrap_or_else(|| {
            u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX)
        })
    }
}
