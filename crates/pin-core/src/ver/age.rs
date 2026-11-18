//! Release-age math: RFC 3339 → unix seconds and the `min-age` cutoff.

/// Days in month `m` (1-12) for year `y` (leap-year aware); 0 if invalid.
fn days_in_month(y: i64, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// Days from 1970-01-01 to the civil date (y, m, d) — Hinnant's
/// `civil_days_since_epoch`. Valid inputs only (callers pre-validate).
fn civil_to_days(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400; // [0, 399]
    let mp = if m > 2 { m - 3 } else { m + 9 }; // March-based [0, 11]
    let doy = (153 * mp as i64 + 2) / 5 + d as i64 - 1; // [0, 365]
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy; // [0, 146096]
    era * 146097 + doe - 719468
}

/// Parse an RFC 3339 timestamp (`YYYY-MM-DDTHH:MM:SS[.frac][Z|±HH:MM]`)
/// to unix seconds. Fractional seconds are dropped; `None` when the
/// string is not a valid, in-range timestamp.
pub fn parse_rfc3339_unix(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    // Digits only: `str::parse` would also take a sign (T13 review N2).
    let digit = |r: std::ops::Range<usize>| -> Option<i64> {
        let f = b.get(r)?;
        f.iter().all(u8::is_ascii_digit).then_some(())?;
        std::str::from_utf8(f).ok()?.parse().ok()
    };
    if b.len() < 20 {
        return None;
    }
    let y = digit(0..4)?;
    if b[4] != b'-' || b[7] != b'-' || b[10] != b'T' {
        return None;
    }
    let m = digit(5..7)?;
    let d = digit(8..10)?;
    if !(1..=12).contains(&m) || !(1..=days_in_month(y, m as u32) as i64).contains(&d) {
        return None;
    }
    if b[13] != b':' || b[16] != b':' {
        return None;
    }
    let hh = digit(11..13)?;
    let mm = digit(14..16)?;
    let ss = digit(17..19)?;
    if !(0..=23).contains(&hh) || !(0..=59).contains(&mm) || !(0..=60).contains(&ss) {
        return None;
    }
    let mut i = 19usize;
    if b.get(i) == Some(&b'.') {
        i += 1;
        let start = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == start {
            return None; // "…T12:00:00." with no fraction digits
        }
    }
    let offset_secs: i64 = if b.get(i) == Some(&b'Z') {
        if i + 1 != b.len() {
            return None;
        }
        0
    } else {
        let sign = match b.get(i) {
            Some(b'+') => 1,
            Some(b'-') => -1,
            _ => return None,
        };
        if i + 6 > b.len() || b[i + 3] != b':' {
            return None;
        }
        let oh = digit(i + 1..i + 3)?;
        let om = digit(i + 4..i + 6)?;
        if !(0..=23).contains(&oh) || !(0..=59).contains(&om) || i + 6 != b.len() {
            return None;
        }
        sign * (oh * 3600 + om * 60)
    };
    Some(civil_to_days(y, m as u32, d as u32) * 86_400 + hh * 3600 + mm * 60 + ss - offset_secs)
}

/// True when `ts_unix` is at least `min_days` days before `now_unix`
/// (boundary-inclusive: age exactly N days is old enough).
/// Consumed by the `--min-age-days` guard in the update path (M4b-1 T2).
pub fn is_old_enough(ts_unix: i64, now_unix: i64, min_days: u64) -> bool {
    ts_unix <= now_unix - min_days as i64 * 86_400
}

/// The `--update` outcome over a dated tag list (M4b-2): the double-pick of
/// `decide_image` (M4b-1) for resolvers whose list carries dates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pick {
    /// No newer compatible version: keep the current one.
    Keep,
    /// Update to this tag.
    To(String),
    /// A newer version exists but the release-age guard blocks it (reason).
    Blocked(String),
}

/// `tags` = (name, creation unix time; `None` = unknown). Guard iff
/// `u.min_age_days > 0`; an unknown date is old enough iff
/// `u.unknown_age == AgePolicy::Allow`. `host` names the reason.
pub fn pick_dated(
    cur: &str,
    tags: &[(String, Option<i64>)],
    u: &crate::run::UpdatePolicy,
    now_unix: i64,
    host: &str,
) -> Pick {
    use crate::ver::docker::pick_latest_stable;
    let names: Vec<String> = tags.iter().map(|t| t.0.clone()).collect();
    let Some(c) = pick_latest_stable(cur, &names, u.allow_major).filter(|c| c != cur) else {
        return Pick::Keep;
    };
    if u.min_age_days == 0 {
        return Pick::To(c);
    }
    let days = u64::from(u.min_age_days);
    let old = |ts: Option<i64>| {
        ts.map_or(u.unknown_age == crate::run::AgePolicy::Allow, |t| {
            is_old_enough(t, now_unix, days)
        })
    };
    let aged: Vec<String> = tags
        .iter()
        .filter(|t| old(t.1))
        .map(|t| t.0.clone())
        .collect();
    match pick_latest_stable(cur, &aged, u.allow_major) {
        Some(a) if a != cur => Pick::To(a),
        _ if tags.iter().any(|t| t.0 == c && t.1.is_none()) => Pick::Blocked(format!(
            "release age unknown ({host}; release_age.unknown = block)"
        )),
        _ => Pick::Blocked(format!("release age: no candidate ≥ {days}d")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::run::{AgePolicy, UpdatePolicy};
    use crate::ver::docker;

    const NOW: i64 = 1_800_000_000;
    const DAY: i64 = 86_400;

    /// G.2's dated tag set T: old = NOW − 400 d, young = NOW − 3 d.
    fn dated_set() -> Vec<(String, Option<i64>)> {
        let (old, young) = (Some(NOW - 400 * DAY), Some(NOW - 3 * DAY));
        [
            ("1.0.0", old),
            ("1.1.0", old),
            ("1.2.0", None),
            ("1.2.1", young),
            ("2.0.0", old),
            ("2.1.0", None),
            ("1.3.0rc1", old),
            ("1.2.0-alpine", old),
        ]
        .into_iter()
        .map(|(n, t)| (n.to_string(), t))
        .collect()
    }

    fn policy(min_age_days: u32, unknown_age: AgePolicy, allow_major: bool) -> UpdatePolicy {
        UpdatePolicy {
            enabled: true,
            allow_major,
            min_age_days,
            unknown_age,
        }
    }

    #[test]
    fn pick_dated_table() {
        use AgePolicy::{Allow, Block};
        let to = |v: &str| Pick::To(v.to_string());
        let no_cand = Pick::Blocked("release age: no candidate ≥ 14d".into());
        let unknown =
            Pick::Blocked("release age unknown (gitlab.com; release_age.unknown = block)".into());
        let rows: Vec<(&str, u32, AgePolicy, bool, Pick)> = vec![
            ("1.0.0", 0, Allow, false, to("1.2.1")),
            ("1.0.0", 14, Allow, false, to("1.2.0")),
            ("1.0.0", 14, Block, false, to("1.1.0")),
            ("1.1.0", 14, Block, false, no_cand),
            ("2.0.0", 14, Block, false, unknown),
            ("2.0.0", 14, Allow, false, to("2.1.0")),
            ("1.0.0", 0, Allow, true, to("2.1.0")),
            ("1.0.0", 14, Block, true, to("2.0.0")),
            ("1.2.1", 0, Allow, false, Pick::Keep),
            ("main", 0, Allow, false, Pick::Keep),
            ("9.9.9", 0, Allow, true, Pick::Keep),
        ];
        let tags = dated_set();
        for (cur, d, a, m, want) in rows {
            assert_eq!(
                pick_dated(cur, &tags, &policy(d, a, m), NOW, "gitlab.com"),
                want,
                "cur {cur}, d {d}, {a:?}, allow_major {m}"
            );
        }
    }

    /// The brute-force oracle of G.2: only `docker::{parse, compare}` and
    /// `is_old_enough`, no `pick_latest_stable`.
    fn oracle(cur: &str, tags: &[(String, Option<i64>)], u: &UpdatePolicy) -> Pick {
        use std::cmp::Ordering;
        let Some(c) = docker::parse(cur) else {
            return Pick::Keep;
        };
        let eligible = |n: &str| {
            docker::parse(n).is_some_and(|v| {
                v.prerelease.is_empty()
                    && v.suffix == c.suffix
                    && v.release.len() == c.release.len()
                    && (u.allow_major || v.release.first() == c.release.first())
                    && docker::compare(n, cur) == Some(Ordering::Greater)
            })
        };
        let max = |it: Vec<&(String, Option<i64>)>| {
            it.into_iter()
                .max_by(|a, b| docker::compare(&a.0, &b.0).unwrap())
                .cloned()
        };
        let all: Vec<_> = tags.iter().filter(|t| eligible(&t.0)).collect();
        let Some(cand) = max(all.clone()) else {
            return Pick::Keep;
        };
        if u.min_age_days == 0 {
            return Pick::To(cand.0);
        }
        let days = u64::from(u.min_age_days);
        let aged: Vec<_> = all
            .into_iter()
            .filter(|t| match t.1 {
                Some(ts) => is_old_enough(ts, NOW, days),
                None => u.unknown_age == AgePolicy::Allow,
            })
            .collect();
        match (max(aged), cand.1) {
            (Some(a), _) => Pick::To(a.0),
            (None, None) => Pick::Blocked(
                "release age unknown (gitlab.com; release_age.unknown = block)".into(),
            ),
            (None, Some(_)) => Pick::Blocked(format!("release age: no candidate ≥ {days}d")),
        }
    }

    #[test]
    fn pick_dated_matches_brute_force() {
        let tags = dated_set();
        for cur in ["1.0.0", "1.1.0", "1.2.1", "2.0.0", "main", "9.9.9"] {
            for d in [0, 7, 14, 400] {
                for a in [AgePolicy::Allow, AgePolicy::Block] {
                    for m in [false, true] {
                        let u = policy(d, a, m);
                        assert_eq!(
                            pick_dated(cur, &tags, &u, NOW, "gitlab.com"),
                            oracle(cur, &tags, &u),
                            "cur {cur}, d {d}, {a:?}, allow_major {m}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn rfc3339_parse_table() {
        // Vectors verified with `date -ud` 2026-11-09 (controller).
        assert_eq!(parse_rfc3339_unix("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(
            parse_rfc3339_unix("2026-11-08T14:24:40.263592Z"),
            Some(1794147880)
        );
        assert_eq!(
            parse_rfc3339_unix("2024-02-29T23:59:59+02:00"),
            Some(1709243999)
        );
        assert_eq!(
            parse_rfc3339_unix("2999-01-01T00:00:00Z"),
            Some(32472144000)
        );
        assert_eq!(
            parse_rfc3339_unix("2020-01-01T00:00:00+00:00"),
            parse_rfc3339_unix("2020-01-01T00:00:00Z")
        );
        assert_eq!(parse_rfc3339_unix("2020-01-01T00:00:00Z"), Some(1577836800));
        // Invalid.
        assert_eq!(parse_rfc3339_unix("2026-13-01T00:00:00Z"), None);
        assert_eq!(parse_rfc3339_unix("2026-02-30T00:00:00Z"), None);
        assert_eq!(parse_rfc3339_unix("not-a-date"), None);
        assert_eq!(parse_rfc3339_unix("2026-11-08 14:24:40Z"), None);
        assert_eq!(parse_rfc3339_unix("2026-11-08T14:24:40"), None);
        assert_eq!(parse_rfc3339_unix(""), None);
    }

    /// T13 review N2: every numeric field is digits only (no `+`/`-` sign).
    #[test]
    fn rfc3339_rejects_signed_fields() {
        for s in [
            "+999-01-01T00:00:00Z",
            "-999-01-01T00:00:00Z",
            "2020-+1-01T00:00:00Z",
            "2020-01-+1T00:00:00Z",
            "2020-01-01T+1:00:00Z",
            "2020-01-01T00:-1:00Z",
            "2020-01-01T00:00:+1Z",
            "2020-01-01T00:00:00+-1:00",
            "2020-01-01T00:00:00+01:+1",
        ] {
            assert_eq!(parse_rfc3339_unix(s), None, "{s}");
        }
    }

    #[test]
    fn is_old_enough_table() {
        let now = 1_700_000_000i64;
        let day = 86_400i64;
        // Boundary: ts == now - N*86400 → old enough (age >= N days).
        assert!(is_old_enough(now - 14 * day, now, 14));
        // 1s newer than the cutoff → not old enough.
        assert!(!is_old_enough(now - 14 * day + 1, now, 14));
        // N = 0 → any ts <= now is old enough.
        assert!(is_old_enough(now, now, 0));
        assert!(is_old_enough(now - 1, now, 0));
        assert!(!is_old_enough(now + 1, now, 0));
        // Far older.
        assert!(is_old_enough(0, now, 14));
    }
}
