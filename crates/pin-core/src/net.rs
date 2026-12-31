//! Network policy shared by the registry and GitLab clients: the retry
//! policy for 429/503 (D64, design §3), the origin-keeping HTTP client
//! builder (`http`, D71, design §3a) and the TLS trust (`tls`, F3, D74).
//! This file is always compiled and holds no reqwest types.

use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use crate::keys;

#[cfg(any(feature = "oci", feature = "gitlab"))]
pub(crate) mod http;
pub mod tls;

/// Retry knobs for 429/503 responses (D64).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RetryPolicy {
    /// Attempts per request, the first included.
    pub max_attempts: u32,
    /// A longer `Retry-After` gives up at once.
    pub max_retry_after: Duration,
    /// Total wait per request: retry waits and cooldown waits.
    pub budget: Duration,
    /// Backoff of the first retry before jitter (`b_1`).
    pub base: Duration,
    /// Backoff cap (`b_n` never exceeds it).
    pub cap: Duration,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_attempts: keys::DEFAULT_RETRY_ATTEMPTS,
            max_retry_after: Duration::from_secs(keys::DEFAULT_RETRY_AFTER_MAX_SECS),
            budget: Duration::from_secs(keys::DEFAULT_RETRY_BUDGET_SECS),
            base: Duration::from_millis(keys::DEFAULT_RETRY_BASE_MS),
            cap: Duration::from_millis(keys::DEFAULT_RETRY_CAP_MS),
        }
    }
}

/// A `Retry-After` value: delta-seconds or an IMF-fixdate
/// (`Sun, 06 Nov 1994 08:49:37 GMT`). A past date is 0; a delta-seconds
/// value that overflows `u64` is `Duration::MAX` (over any cap); anything
/// else is `None` (as if absent).
pub fn retry_after(value: &str, now: SystemTime) -> Option<Duration> {
    let value = value.trim();
    if !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()) {
        return Some(
            value
                .parse::<u64>()
                .map_or(Duration::MAX, Duration::from_secs),
        );
    }
    let at = SystemTime::UNIX_EPOCH + Duration::from_secs(u64::try_from(imf_fixdate(value)?).ok()?);
    Some(at.duration_since(now).unwrap_or(Duration::ZERO))
}

/// IMF-fixdate (RFC 9110 §5.6.7) -> unix seconds, by hand: the date and
/// time are rewritten as RFC 3339 and validated by the release-age parser.
fn imf_fixdate(value: &str) -> Option<i64> {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let parts: Vec<&str> = value.split(' ').collect();
    let [wday, day, month, year, time, "GMT"] = parts[..] else {
        return None;
    };
    let digits = |s: &str, n: usize| s.len() == n && s.bytes().all(|b| b.is_ascii_digit());
    let wday_ok = wday.len() == 4 && wday.ends_with(',');
    let month = MONTHS.iter().position(|m| *m == month)? + 1;
    if !(wday_ok && digits(day, 2) && digits(year, 4) && time.len() == 8) {
        return None;
    }
    crate::ver::age::parse_rfc3339_unix(&format!("{year}-{month:02}-{day}T{time}Z"))
}

/// The wait before retry `retry_no` (1-based) without `Retry-After`:
/// `b_n = min(cap, base·2^(n−1))`, wait = `b_n/2 + jitter·b_n/2`, with
/// `jitter` in [0, 1).
pub fn backoff(policy: &RetryPolicy, retry_no: u32, jitter: f64) -> Duration {
    let doubling = 1u32 << retry_no.saturating_sub(1).min(31);
    let b = policy.base.saturating_mul(doubling).min(policy.cap);
    b / 2 + b.mul_f64(jitter.clamp(0.0, 1.0)) / 2
}

/// Shows the time since its start, on any thread.
pub type Stopwatch = Box<dyn Fn() -> Duration + Send>;

/// Time source for the retry policy and the budget of a parse; tests inject
/// `FakeClock`.
pub trait Clock: Send + Sync {
    /// The current wall-clock time.
    fn now(&self) -> SystemTime;
    /// Wait for `d`.
    fn sleep(&self, d: Duration) -> Pin<Box<dyn Future<Output = ()> + Send + 'static>>;
    /// A uniform draw in [0, 1) for the backoff jitter.
    fn jitter(&self) -> f64;
    /// A stopwatch started now, which no change of the wall clock moves.
    fn stopwatch(&self) -> Stopwatch {
        let start = Instant::now();
        Box::new(move || start.elapsed())
    }
}

/// The real clock: `tokio::time::sleep` and a hashed-counter jitter.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> SystemTime {
        SystemTime::now()
    }

    fn sleep(&self, d: Duration) -> Pin<Box<dyn Future<Output = ()> + Send + 'static>> {
        Box::pin(tokio::time::sleep(d))
    }

    fn jitter(&self) -> f64 {
        use std::hash::{BuildHasher, Hasher};
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u64(COUNTER.fetch_add(1, Ordering::Relaxed));
        // The top 53 bits: exactly representable, so never 1.0.
        (h.finish() >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Test clock: `sleep` records the duration, advances `now` and returns at
/// once; `jitter` is 0.
#[cfg(any(test, feature = "test-support"))]
#[derive(Debug)]
pub struct FakeClock {
    now: std::sync::Mutex<SystemTime>,
    slept: std::sync::Mutex<Vec<Duration>>,
}

#[cfg(any(test, feature = "test-support"))]
impl FakeClock {
    /// A fake clock standing at `now`.
    pub fn new(now: SystemTime) -> Arc<Self> {
        Arc::new(Self {
            now: std::sync::Mutex::new(now),
            slept: std::sync::Mutex::new(Vec::new()),
        })
    }

    /// Set the current time.
    pub fn set_now(&self, t: SystemTime) {
        *self.now.lock().unwrap() = t;
    }

    /// Every recorded sleep, in order.
    pub fn slept(&self) -> Vec<Duration> {
        self.slept.lock().unwrap().clone()
    }
}

#[cfg(any(test, feature = "test-support"))]
impl Clock for FakeClock {
    fn now(&self) -> SystemTime {
        *self.now.lock().unwrap()
    }

    fn sleep(&self, d: Duration) -> Pin<Box<dyn Future<Output = ()> + Send + 'static>> {
        self.slept.lock().unwrap().push(d);
        let mut now = self.now.lock().unwrap();
        *now += d;
        Box::pin(std::future::ready(()))
    }

    fn jitter(&self) -> f64 {
        0.0
    }
}

/// Debug-line sink (design §5). Off by default; [`Trace::emit`] never
/// builds the line when off.
#[derive(Clone, Default)]
pub struct Trace(Option<Arc<TraceSink>>);

/// The function a [`Trace`] hands each line to.
type TraceSink = dyn Fn(&str) + Send + Sync;

impl Trace {
    /// A trace that hands every line to `f`.
    pub fn to(f: impl Fn(&str) + Send + Sync + 'static) -> Self {
        Self(Some(Arc::new(f)))
    }

    /// Whether lines are wanted.
    pub fn is_on(&self) -> bool {
        self.0.is_some()
    }

    /// Emit the line built by `line`; `line` runs only when the trace is on.
    /// The sink gets it [`crate::term::neutralise`]d: one line, no control
    /// or bidi character (review M5 L1).
    pub fn emit(&self, line: impl FnOnce() -> String) {
        if let Some(f) = &self.0 {
            f(&crate::term::neutralise(&line()));
        }
    }
}

impl fmt::Debug for Trace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(if self.is_on() {
            "Trace(on)"
        } else {
            "Trace(off)"
        })
    }
}

/// Network configuration of one run: debug lines, retry policy, clock,
/// the per-request HTTP timeout and the credential-helper timeout (O5).
#[derive(Clone)]
pub struct NetConfig {
    pub trace: Trace,
    pub retry: RetryPolicy,
    pub clock: Arc<dyn Clock>,
    /// Total time of one HTTP request (`limits.http-timeout-secs`).
    pub timeout: Duration,
    /// One credential-helper run (`limits.helper-timeout-secs`).
    pub helper_timeout: Duration,
}

impl Default for NetConfig {
    fn default() -> Self {
        Self {
            trace: Trace::default(),
            retry: RetryPolicy::default(),
            clock: Arc::new(SystemClock),
            timeout: Duration::from_secs(keys::DEFAULT_HTTP_TIMEOUT_SECS),
            helper_timeout: Duration::from_secs(keys::DEFAULT_HELPER_TIMEOUT_SECS),
        }
    }
}

impl fmt::Debug for NetConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NetConfig")
            .field("trace", &self.trace)
            .field("retry", &self.retry)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: fn(u64) -> Duration = Duration::from_secs;

    #[test]
    fn retry_after_parses() {
        // 1994-11-06T08:49:37Z
        let t = SystemTime::UNIX_EPOCH + S(784_111_777);
        assert_eq!(retry_after("2", t), Some(S(2)));
        assert_eq!(retry_after("0", t), Some(S(0)));
        assert_eq!(
            retry_after("Sun, 06 Nov 1994 08:49:40 GMT", t),
            Some(S(3)),
            "T+3 s"
        );
        assert_eq!(retry_after("Sun, 06 Nov 1994 08:49:37 GMT", t), Some(S(0)));
        assert_eq!(
            retry_after("Sat, 05 Nov 1994 08:49:37 GMT", t),
            Some(S(0)),
            "a past date"
        );
        for bad in [
            "soon",
            "-1",
            "",
            "1.5",
            "Sun, 06 Nov 1994 08:49:40 UTC",
            "Sun, 31 Feb 1994 08:49:40 GMT",
            "Sun, 06 Nov 1994 25:49:40 GMT",
        ] {
            assert_eq!(retry_after(bad, t), None, "{bad:?}");
        }
        assert_eq!(
            retry_after("99999999999999999999", t),
            Some(Duration::MAX),
            "overflows u64"
        );
    }

    #[test]
    fn backoff_is_bounded() {
        let p = RetryPolicy::default();
        let ms = Duration::from_millis;
        assert_eq!(backoff(&p, 1, 0.0), ms(500));
        assert_eq!(backoff(&p, 2, 0.0), S(1));
        assert_eq!(backoff(&p, 3, 0.0), S(2));
        let j = 0.999_999;
        for (n, upper) in [(1, S(1)), (2, S(2)), (3, S(4)), (4, S(8))] {
            let w = backoff(&p, n, j);
            assert!(w >= backoff(&p, n, 0.0) && w < upper, "retry {n}: {w:?}");
        }
        // The 8 s cap from retry 4 on: b_5 would be 16 s.
        assert_eq!(backoff(&p, 5, 0.0), S(4));
        assert!(backoff(&p, 5, j) < S(8));
        assert_eq!(backoff(&p, 200, 0.0), S(4), "no overflow");
    }

    #[test]
    fn fake_clock_records_and_advances() {
        let t = SystemTime::UNIX_EPOCH + S(1_000);
        let c = FakeClock::new(t);
        futures_ready(c.sleep(S(2)));
        assert_eq!(c.slept(), vec![S(2)]);
        assert_eq!(c.now(), t + S(2));
        c.set_now(t);
        assert_eq!(c.now(), t);
        assert_eq!(c.jitter(), 0.0);
    }

    /// Poll a future that must be ready at once (FakeClock::sleep).
    fn futures_ready(mut f: Pin<Box<dyn Future<Output = ()> + Send>>) {
        let waker = std::task::Waker::noop();
        let mut cx = std::task::Context::from_waker(waker);
        assert!(f.as_mut().poll(&mut cx).is_ready());
    }

    #[test]
    fn system_jitter_in_unit_interval() {
        let c = SystemClock;
        for _ in 0..10_000 {
            let j = c.jitter();
            assert!((0.0..1.0).contains(&j), "{j}");
        }
    }

    #[test]
    fn trace_collects_in_order() {
        let lines = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let sink = Arc::clone(&lines);
        let t = Trace::to(move |l| sink.lock().unwrap().push(l.to_string()));
        assert!(t.is_on());
        t.emit(|| "one".to_string());
        t.clone().emit(|| "two".to_string());
        assert_eq!(*lines.lock().unwrap(), ["one", "two"]);

        let off = Trace::default();
        assert!(!off.is_on());
        let calls = std::sync::atomic::AtomicUsize::new(0);
        off.emit(|| {
            calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            "never".to_string()
        });
        assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), 0);
        assert_eq!(format!("{off:?}"), "Trace(off)");
        assert_eq!(format!("{t:?}"), "Trace(on)");
    }

    /// Review M5 L1: every sink gets one line with no control, newline or
    /// bidi character, whatever a line kind interpolates.
    #[test]
    fn trace_neutralises_controls() {
        let lines = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let sink = Arc::clone(&lines);
        let t = Trace::to(move |l| sink.lock().unwrap().push(l.to_string()));
        t.emit(|| "a\nb\x1b]0;x\x07".to_string());
        t.emit(|| "c\r\u{202e}d".to_string());
        assert_eq!(*lines.lock().unwrap(), ["a?b?]0;x?", "c??d"]);
    }

    #[test]
    fn net_config_default_and_debug() {
        let c = NetConfig::default();
        assert!(!c.trace.is_on());
        assert_eq!(c.retry, RetryPolicy::default());
        let d = format!("{c:?}");
        assert!(d.contains("Trace(off)"), "{d}");
        assert!(d.contains("max_attempts: 4"), "{d}");
    }
}
