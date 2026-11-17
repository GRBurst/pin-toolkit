//! Network policy shared by the registry and GitLab clients: the retry
//! policy for 429/503 (D64, design §3) and the origin-keeping HTTP client
//! builder (`http`, D71, design §3a). This file is always compiled and
//! holds no reqwest types.

use std::time::{Duration, SystemTime};

#[cfg(any(feature = "oci", feature = "gitlab"))]
pub(crate) mod http;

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
            max_attempts: 4,
            max_retry_after: Duration::from_secs(30),
            budget: Duration::from_secs(60),
            base: Duration::from_secs(1),
            cap: Duration::from_secs(8),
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
}
