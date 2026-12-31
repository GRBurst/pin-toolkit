//! Helm versions and version ranges: Masterminds semver v3.4.0 (M8b, D724).

// The constraint grammar and checks, the version order and the upstream test
// tables are ported from https://github.com/Masterminds/semver v3.4.0:
//
// Copyright (C) 2014-2019, Matt Butcher and Matt Farina
//
// Permission is hereby granted, free of charge, to any person obtaining a copy
// of this software and associated documentation files (the "Software"), to deal
// in the Software without restriction, including without limitation the rights
// to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
// copies of the Software, and to permit persons to whom the Software is
// furnished to do so, subject to the following conditions:
//
// The above copyright notice and this permission notice shall be included in
// all copies or substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
// IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
// FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
// AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
// LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
// OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
// THE SOFTWARE.

use std::cmp::Ordering;
use std::sync::LazyLock;

use regex::Regex;

use crate::oci::chart::is_helm_exact;
use crate::run::{AgePolicy, UpdatePolicy};
use crate::ver::age::{blocked_reason, is_old_enough};

/// The longest text read as a version or a constraint.
const MAX_LEN: usize = 256;

/// A lenient Masterminds v3.4.0 version; equality is textual, order is
/// [`Version::precedence`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    major: u64,
    minor: u64,
    patch: u64,
    pre: String,
    /// The numbers written (1 to 3).
    parts: u8,
    text: String,
}

impl Version {
    /// What [`is_helm_exact`] accepts, up to 256 bytes.
    pub fn parse(s: &str) -> Option<Version> {
        if s.len() > MAX_LEN || !is_helm_exact(s) {
            return None;
        }
        let t = s.strip_prefix('v').unwrap_or(s);
        let t = t.split_once('+').map_or(t, |(v, _)| v);
        let (core, pre) = t.split_once('-').unwrap_or((t, ""));
        let mut nums = [0; 3];
        let mut parts = 0;
        for (slot, n) in nums.iter_mut().zip(core.split('.')) {
            *slot = n.parse().ok()?;
            parts += 1;
        }
        let [major, minor, patch] = nums;
        Some(Version {
            major,
            minor,
            patch,
            pre: pre.to_string(),
            parts,
            text: s.to_string(),
        })
    }

    /// As written.
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// Three numbers are written.
    pub fn is_full(&self) -> bool {
        self.parts == 3
    }

    /// No prerelease.
    pub fn is_stable(&self) -> bool {
        self.pre.is_empty()
    }

    /// Semver precedence; build metadata is ignored.
    pub fn precedence(&self, o: &Version) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(o.major, o.minor, o.patch))
            .then_with(|| match (self.pre.as_str(), o.pre.as_str()) {
                ("", "") => Ordering::Equal,
                ("", _) => Ordering::Greater,
                (_, "") => Ordering::Less,
                (a, b) => compare_prerelease(a, b),
            })
    }
}

/// Upstream `comparePrerelease`: identifier by identifier, a missing one is
/// the empty string.
fn compare_prerelease(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.split('.'), b.split('.'));
    loop {
        let (x, y) = (a.next(), b.next());
        if x.is_none() && y.is_none() {
            return Ordering::Equal;
        }
        let d = compare_part(x.unwrap_or(""), y.unwrap_or(""));
        if d != Ordering::Equal {
            return d;
        }
    }
}

/// Upstream `comparePrePart`: numbers before words; a number beyond `u64`
/// counts as a word.
fn compare_part(s: &str, o: &str) -> Ordering {
    match (s, o) {
        _ if s == o => Ordering::Equal,
        ("", _) => Ordering::Less,
        (_, "") => Ordering::Greater,
        _ => match (s.parse::<u64>(), o.parse::<u64>()) {
            (Ok(a), Ok(b)) => a.cmp(&b),
            (Ok(_), Err(_)) => Ordering::Less,
            (Err(_), Ok(_)) => Ordering::Greater,
            (Err(_), Err(_)) => s.cmp(o),
        },
    }
}

/// A version range as Helm reads it (`NewConstraint`): OR groups of AND
/// comparisons.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Constraint {
    any: Vec<Group>,
    text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Group {
    all: Vec<Cmp>,
    /// Some comparison names a prerelease, so the group admits them.
    pre: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Cmp {
    op: Op,
    con: Version,
    /// A part is missing or a wildcard.
    dirty: bool,
    minor_dirty: bool,
    patch_dirty: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op {
    TildeOrEqual,
    Not,
    Gt,
    Lt,
    Ge,
    Le,
    Tilde,
    Caret,
}

// The regex parts of upstream's `constraints.go`, verbatim except that Go's
// `\s` (ASCII only) is written as its class.
const OPS: &str = r"=||!=|>|<|>=|=>|<=|=<|~|~>|\^";
const CV: &str = r"v?([0-9|xX*]+)(\.[0-9|xX*]+)?(\.[0-9|xX*]+)?(-([0-9A-Za-z\-]+(\.[0-9A-Za-z\-]+)*))?(\+([0-9A-Za-z\-]+(\.[0-9A-Za-z\-]+)*))?";
const S: &str = r"[\t\n\f\r ]";

fn regex(pattern: String) -> Regex {
    Regex::new(&pattern).expect("a constant pattern")
}

/// `constraintRegex`: one comparison.
static ONE: LazyLock<Regex> = LazyLock::new(|| regex(format!("^{S}*({OPS}){S}*({CV}){S}*$")));
/// `constraintRangeRegex`: a hyphen range.
static RANGE: LazyLock<Regex> = LazyLock::new(|| regex(format!("{S}*({CV}){S}+-{S}+({CV}){S}*")));
/// `findConstraintRegex`: the comparisons of a segment.
static FIND: LazyLock<Regex> = LazyLock::new(|| regex(format!("({OPS}){S}*({CV})")));
/// `validConstraintRegex`: a whole AND segment.
static VALID: LazyLock<Regex> = LazyLock::new(|| {
    regex(format!(
        "^({S}*({OPS}){S}*({CV}){S}*)((?:{S}+|,{S}*)({OPS}){S}*({CV}){S}*)*$"
    ))
});

/// Upstream `rewriteRange`: `a - b` becomes `>= a, <= b `.
fn rewrite_range(s: &str) -> String {
    let mut out = s.to_string();
    for m in RANGE.captures_iter(s) {
        let new = format!(">= {}, <= {} ", &m[1], &m[11]);
        out = out.replacen(&m[0], &new, 1);
    }
    out
}

/// Upstream `parseConstraint`.
fn comparison(s: &str) -> Option<Cmp> {
    let m = ONE.captures(s)?;
    let group = |i| m.get(i).map_or("", |g| g.as_str());
    let (major, minor, patch, pre) = (group(3), group(4), group(5), group(6));
    let op = match group(1) {
        "" | "=" => Op::TildeOrEqual,
        "!=" => Op::Not,
        ">" => Op::Gt,
        "<" => Op::Lt,
        ">=" | "=>" => Op::Ge,
        "<=" | "=<" => Op::Le,
        "~" | "~>" => Op::Tilde,
        "^" => Op::Caret,
        _ => return None,
    };
    // A part that is missing or a wildcard becomes 0.
    let open = |part: &str| {
        let part = part.strip_prefix('.').unwrap_or(part);
        matches!(part, "" | "x" | "X" | "*")
    };
    let (con, dirty, minor_dirty, patch_dirty) = if open(major) {
        (format!("0.0.0{pre}"), true, false, false)
    } else if open(minor) {
        (format!("{major}.0.0{pre}"), true, true, false)
    } else if open(patch) {
        (format!("{major}{minor}.0{pre}"), true, false, true)
    } else {
        (group(2).to_string(), false, false, false)
    };
    Some(Cmp {
        op,
        con: Version::parse(&con)?,
        dirty,
        minor_dirty,
        patch_dirty,
    })
}

/// Upstream's eight check functions.
impl Cmp {
    fn check(&self, v: &Version, pre: bool) -> bool {
        if !v.is_stable() && !pre {
            return false;
        }
        let order = v.precedence(&self.con);
        match self.op {
            Op::TildeOrEqual if self.dirty => self.tilde(v),
            Op::TildeOrEqual => order.is_eq(),
            Op::Not => self.not_equal(v),
            Op::Gt => self.greater(v),
            Op::Lt => order.is_lt(),
            Op::Ge => order.is_ge(),
            Op::Le => self.less_or_equal(v),
            Op::Tilde => self.tilde(v),
            Op::Caret => self.caret(v),
        }
    }

    fn not_equal(&self, v: &Version) -> bool {
        let con = &self.con;
        if self.dirty {
            if con.major != v.major {
                return true;
            }
            if con.minor != v.minor && !self.minor_dirty {
                return true;
            } else if self.minor_dirty {
                return false;
            } else if con.patch != v.patch && !self.patch_dirty {
                return true;
            } else if self.patch_dirty {
                return (!v.pre.is_empty() || !con.pre.is_empty())
                    && compare_prerelease(&v.pre, &con.pre).is_ne();
            }
        }
        v.precedence(con).is_ne()
    }

    fn greater(&self, v: &Version) -> bool {
        let con = &self.con;
        if !self.dirty {
            return v.precedence(con).is_gt();
        }
        if v.major != con.major {
            v.major > con.major
        } else if self.minor_dirty {
            // `>11` is not satisfied by 11.1.0
            false
        } else if self.patch_dirty {
            v.minor > con.minor
        } else {
            v.precedence(con).is_gt()
        }
    }

    fn less_or_equal(&self, v: &Version) -> bool {
        let con = &self.con;
        if !self.dirty {
            return v.precedence(con).is_le();
        }
        v.major < con.major || (v.major == con.major && (v.minor <= con.minor || self.minor_dirty))
    }

    fn tilde(&self, v: &Version) -> bool {
        let con = &self.con;
        if v.precedence(con).is_lt() {
            return false;
        }
        // `~0.0.0` is satisfied by every version
        if (con.major, con.minor, con.patch) == (0, 0, 0) && !self.minor_dirty && !self.patch_dirty
        {
            return true;
        }
        v.major == con.major && (v.minor == con.minor || self.minor_dirty)
    }

    fn caret(&self, v: &Version) -> bool {
        let con = &self.con;
        if v.precedence(con).is_lt() {
            false
        } else if con.major > 0 || self.minor_dirty {
            v.major == con.major
        } else if v.major > 0 {
            false
        } else if con.minor > 0 || self.patch_dirty {
            v.minor == con.minor
        } else {
            v.minor == 0 && con.patch == v.patch
        }
    }
}

impl Constraint {
    /// Upstream `NewConstraint`, for texts up to 256 bytes.
    pub fn parse(s: &str) -> Option<Constraint> {
        if s.len() > MAX_LEN {
            return None;
        }
        let any = rewrite_range(s)
            .split("||")
            .map(|segment| {
                if !VALID.is_match(segment) {
                    return None;
                }
                let all: Vec<Cmp> = FIND
                    .find_iter(segment)
                    .map(|m| comparison(m.as_str()))
                    .collect::<Option<_>>()?;
                let pre = all.iter().any(|c| !c.con.is_stable());
                // An empty group would match every version.
                (!all.is_empty()).then_some(Group { all, pre })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Constraint {
            any,
            text: s.to_string(),
        })
    }

    /// Upstream `Check` (v3.4.0): one OR group is satisfied as a whole; it
    /// admits prereleases iff one of its comparisons names one (D725).
    pub fn matches(&self, v: &Version) -> bool {
        self.any
            .iter()
            .any(|g| g.all.iter().all(|c| c.check(v, g.pre)))
    }

    /// It names one version: a single bare or `=` comparison of a full one.
    pub fn is_exact(&self) -> bool {
        matches!(
            self.any.as_slice(),
            [g] if matches!(g.all.as_slice(), [c] if c.op == Op::TildeOrEqual && !c.dirty)
        )
    }

    /// As written.
    pub fn as_str(&self) -> &str {
        &self.text
    }
}

/// A published version and its creation time (unix seconds; `None`: unknown).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dated {
    pub version: Version,
    pub created: Option<i64>,
}

impl Dated {
    /// The entries of `vs` that are versions, in list order.
    pub fn list(vs: &[(String, Option<i64>)]) -> Vec<Dated> {
        vs.iter()
            .filter_map(|(v, created)| {
                Some(Dated {
                    version: Version::parse(v)?,
                    created: *created,
                })
            })
            .collect()
    }
}

/// The highest of `vs` by precedence; of equal ones the first (D726).
fn highest<'a>(vs: impl Iterator<Item = &'a Dated>) -> Option<&'a Dated> {
    vs.reduce(|best, d| {
        if d.version.precedence(&best.version).is_gt() {
            d
        } else {
            best
        }
    })
}

/// The version Helm takes for `c`: the highest match, whatever the order of
/// the list.
pub fn highest_match<'a>(c: &Constraint, vs: &'a [Dated]) -> Option<&'a Version> {
    highest(vs.iter().filter(|d| c.matches(&d.version))).map(|d| &d.version)
}

/// What `--update` does with one version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Bump {
    Keep,
    To(Version),
    /// A newer version exists but the release-age guard blocks it (reason).
    Blocked(String),
}

/// The `--update` pick from `cur`, never a downgrade: inside the `recorded`
/// range when `cur` satisfies it (D733), else a stable version of the same
/// major, or of any with `allow_major` (D734). The age guard and its texts are
/// those of `age::pick_dated`; `host` names the reason.
pub fn pick_update(
    cur: &Version,
    recorded: Option<&Constraint>,
    vs: &[Dated],
    u: &UpdatePolicy,
    now_unix: i64,
    host: &str,
) -> Bump {
    let recorded = recorded.filter(|c| c.matches(cur));
    let candidate = |d: &&Dated| {
        let v = &d.version;
        v.precedence(cur).is_gt()
            && match recorded {
                Some(c) => c.matches(v),
                None => v.is_stable() && (u.allow_major || v.major == cur.major),
            }
    };
    let Some(newest) = highest(vs.iter().filter(candidate)) else {
        return Bump::Keep;
    };
    if u.min_age_days == 0 {
        return Bump::To(newest.version.clone());
    }
    let days = u64::from(u.min_age_days);
    let old = |d: &&Dated| {
        d.created.map_or(u.unknown_age == AgePolicy::Allow, |t| {
            is_old_enough(t, now_unix, days)
        })
    };
    match highest(vs.iter().filter(candidate).filter(old)) {
        Some(d) => Bump::To(d.version.clone()),
        None => Bump::Blocked(blocked_reason(newest.created.is_none(), days, host)),
    }
}

#[cfg(test)]
mod tests {
    use std::cmp::Ordering;
    use std::collections::BTreeSet;

    use super::*;
    use crate::oci::chart::is_helm_exact;
    use crate::run::{AgePolicy, UpdatePolicy};
    use crate::ver::age::{Pick, pick_dated};

    fn v(s: &str) -> Version {
        Version::parse(s).unwrap_or_else(|| panic!("version {s:?}"))
    }

    #[test]
    fn version_parse_table() {
        // (text, three numbers written, stable)
        let accepted = [
            ("1", false, true),
            ("1.2", false, true),
            ("v1.2.3", true, true),
            ("01.2.3", true, true),
            ("1.2.3-rc.1+b.5", true, false),
            ("1.2.3+b.5", true, true),
            ("0.0.0", true, true),
            ("1.2-alpha-1", false, false),
        ];
        for (s, full, stable) in accepted {
            let got = v(s);
            assert_eq!(got.as_str(), s);
            assert_eq!(got.is_full(), full, "{s}");
            assert_eq!(got.is_stable(), stable, "{s}");
        }
        let long = format!("1.2.3+{}", "a".repeat(251));
        assert_eq!(long.len(), 257);
        let rejected = [
            "",
            "1.2.3.4",
            "1.2.3-01",
            "x",
            "V1.2.3",
            "1.2.3-",
            "1.2.3 ",
            "99999999999999999999.0.0",
            &long,
        ];
        for s in rejected {
            assert_eq!(Version::parse(s), None, "{s:?}");
        }
        assert!(Version::parse(&long[..256]).is_some());
    }

    #[test]
    fn version_order() {
        // strictly ascending
        let chain = [
            "0.9.9",
            "1.0.0-1",
            "1.0.0-5",
            "1.0.0-99999999999999999999",
            "1.0.0-alpha",
            "1.0.0-alpha.1",
            "1.0.0-beta.2",
            "1.0.0-beta.11",
            "1.0.0-rc.1",
            "1.0.0",
            "1.2.0",
            "1.10.0",
            "2",
        ];
        for (i, a) in chain.iter().enumerate() {
            for (j, b) in chain.iter().enumerate() {
                assert_eq!(v(a).precedence(&v(b)), i.cmp(&j), "{a} vs {b}");
            }
        }
        // the same precedence, though not the same text
        for (a, b) in [
            ("1.0.0+a", "1.0.0+b"),
            ("1.0.0", "1.0.0+b"),
            ("1", "v1.0.0"),
            ("1.0.0-rc.1+a", "1.0.0-rc.1"),
        ] {
            assert_eq!(v(a).precedence(&v(b)), Ordering::Equal, "{a} vs {b}");
            assert_ne!(v(a), v(b), "{a} vs {b}");
        }
    }

    /// Structured and random candidate texts, all shorter than the cap.
    fn corpus() -> Vec<String> {
        let nums = [
            "0",
            "1",
            "01",
            "18446744073709551615",
            "18446744073709551616",
            "x",
            "",
        ];
        let mut cores: Vec<String> = vec!["1.2.3.4".into(), "0.0.0.0".into()];
        let mut last: Vec<String> = vec![String::new()];
        for _ in 0..3 {
            last = last
                .iter()
                .flat_map(|c| {
                    nums.map(|n| {
                        if c.is_empty() {
                            n.into()
                        } else {
                            format!("{c}.{n}")
                        }
                    })
                })
                .collect();
            cores.extend(last.iter().cloned());
        }
        let pres = [
            "", "-", "-a", "-rc.1", "-01", "-0", "-01a", "-a..b", "-a-b", "-é",
        ];
        let builds = ["", "+", "+b.5", "+01", "+a+b", "+a..b", "+_", "+a-b"];
        let mut out = Vec::new();
        for prefix in ["", "v", "vv", " "] {
            for c in &cores {
                for p in pres {
                    for b in builds {
                        out.push(format!("{prefix}{c}{p}{b}"));
                    }
                }
            }
        }
        // xorshift: a fixed, reproducible stream
        let alphabet: Vec<char> = "v019.-+axX*_ \n".chars().collect();
        let mut state = 0x2545_f491_4f6c_dd1d_u64;
        let mut next = move |n: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % n as u64) as usize
        };
        for _ in 0..200_000 {
            let len = next(12);
            out.push((0..len).map(|_| alphabet[next(alphabet.len())]).collect());
        }
        out
    }

    #[test]
    fn version_parse_is_helm_exact() {
        let mut exact = 0;
        for s in corpus() {
            let want = is_helm_exact(&s);
            assert_eq!(Version::parse(&s).is_some(), want, "{s:?}");
            exact += usize::from(want);
        }
        assert!(exact > 1000, "non-vacuous: {exact}");
    }

    fn c(s: &str) -> Constraint {
        Constraint::parse(s).unwrap_or_else(|| panic!("constraint {s:?}"))
    }

    /// Upstream `TestNewConstraint` (text, OR groups, comparisons of the
    /// first one; `0, 0` = refused), then rows of our own.
    #[test]
    fn constraint_parse_table() {
        let long = format!("{}1.2.3", " ".repeat(252));
        let rows: &[(&str, usize, usize)] = &[
            (">= 1.1", 1, 1),
            (">40.50.60, < 50.70", 1, 2),
            ("2.0", 1, 1),
            ("v2.3.5-20161202202307-sha.e8fc5e5", 1, 1),
            (">= bar", 0, 0),
            ("BAR >= 1.2.3", 0, 0),
            (">= 1.2.3 < 2.0", 1, 2),
            (">= 1.2.3 < 2.0 || => 3.0 < 4", 2, 2),
            (">= 1.2.3, < 2.0", 1, 2),
            (">= 1.2.3, < 2.0 || => 3.0, < 4", 2, 2),
            ("3 - 4 || => 3.0, < 4", 2, 2),
            ("12.3.4.1234", 0, 0),
            ("12.23.4.1234", 0, 0),
            ("12.3.34.1234", 0, 0),
            ("12.3.34 ~1.2.3", 1, 2),
            ("12.3.34~ 1.2.3", 0, 0),
            ("1.0.0 - 2.0.0, <=2.0.0", 1, 3),
            // ours
            (">=1.0<2.0", 0, 0),
            ("foo", 0, 0),
            ("1|2", 0, 0),
            ("~1.2 # x", 0, 0),
            ("", 0, 0),
            ("1.2 ||", 0, 0),
            // Go's `\s` is ASCII: no-break space separates nothing
            (">=1.0\u{a0}<2.0", 0, 0),
            ("~\u{a0}1.2", 0, 0),
            ("99999999999999999999", 0, 0),
            (&long, 0, 0),
            (&long[1..], 1, 1),
        ];
        for (s, ors, first) in rows {
            match Constraint::parse(s) {
                None => assert_eq!(*ors, 0, "{s:?} is refused"),
                Some(c) => {
                    assert_eq!((c.any.len(), c.any[0].all.len()), (*ors, *first), "{s:?}");
                    assert_eq!(c.as_str(), *s);
                }
            }
        }
    }

    /// Upstream `TestParseConstraint`: the operator and the version of one
    /// comparison.
    #[test]
    fn constraint_operator_table() {
        let rows = [
            (">= 1.2", Op::Ge, "1.2.0"),
            ("1.0", Op::TildeOrEqual, "1.0.0"),
            ("<= 1.2", Op::Le, "1.2.0"),
            ("=< 1.2", Op::Le, "1.2.0"),
            ("=> 1.2", Op::Ge, "1.2.0"),
            ("v1.2", Op::TildeOrEqual, "1.2.0"),
            ("=1.5", Op::TildeOrEqual, "1.5.0"),
            ("> 1.3", Op::Gt, "1.3.0"),
            ("< 1.4.1", Op::Lt, "1.4.1"),
            ("< 40.50.10", Op::Lt, "40.50.10"),
            ("!=1.x", Op::Not, "1.0.0"),
            ("~1.2", Op::Tilde, "1.2.0"),
            ("~>1.2", Op::Tilde, "1.2.0"),
            ("^1", Op::Caret, "1.0.0"),
        ];
        for (s, op, want) in rows {
            let got = c(s);
            let cmp = &got.any[0].all[0];
            assert_eq!(cmp.op, op, "{s}");
            assert_eq!(cmp.con.precedence(&v(want)), Ordering::Equal, "{s}");
        }
    }

    /// Upstream `TestRewriteRange`.
    #[test]
    fn rewrite_range_table() {
        let rows = [
            ("2 - 3", ">= 2, <= 3 "),
            ("2 - 3, 2 - 3", ">= 2, <= 3 ,>= 2, <= 3 "),
            ("2 - 3, 4.0.0 - 5.1", ">= 2, <= 3 ,>= 4.0.0, <= 5.1 "),
            ("2 - 3 4.0.0 - 5.1", ">= 2, <= 3 >= 4.0.0, <= 5.1 "),
            ("1.0.0 - 2.0.0 <=2.0.0", ">= 1.0.0, <= 2.0.0 <=2.0.0"),
        ];
        for (s, want) in rows {
            assert_eq!(rewrite_range(s), want, "{s}");
        }
    }

    #[test]
    fn is_exact_table() {
        for s in ["1.2.3", "v1.2.3", "=1.2.3", "= v1.2.3", "1.2.3-rc.1"] {
            assert!(c(s).is_exact(), "{s}");
        }
        for s in [
            "1.2",
            "1",
            "~1.2.3",
            "^1.2.3",
            ">=1.2.3",
            "!=1.2.3",
            "1.x",
            "1.2.x",
            "*",
            "1.2.3 || 1.2.4",
            "1.2.3 1.2.3",
            "1.2.3 - 1.2.3",
        ] {
            assert!(!c(s).is_exact(), "{s}");
        }
    }

    /// Upstream `TestConstraintsCheck`: range, version, satisfied.
    const GROUP_CHECK: [(&str, &str, bool); 126] = [
        ("*", "1.2.3", true),
        ("~0.0.0", "1.2.3", true),
        ("0.x.x", "1.2.3", false),
        ("0.0.x", "1.2.3", false),
        ("0.0.0", "1.2.3", false),
        ("*", "1.2.3", true),
        ("^0.0.0", "1.2.3", false),
        ("= 2.0", "1.2.3", false),
        ("= 2.0", "2.0.0", true),
        ("4.1", "4.1.0", true),
        ("4.1.x", "4.1.3", true),
        ("1.x", "1.4", true),
        ("!=4.1", "4.1.0", false),
        ("!=4.1-alpha", "4.1.0-alpha", false),
        ("!=4.1-alpha", "4.1.1-alpha", false),
        ("!=4.1-alpha", "4.1.0", true),
        ("!=4.1", "5.1.0", true),
        ("!=4.x", "5.1.0", true),
        ("!=4.x", "4.1.0", false),
        ("!=4.1.x", "4.2.0", true),
        ("!=4.2.x", "4.2.3", false),
        (">1.1", "4.1.0", true),
        (">1.1", "1.1.0", false),
        ("<1.1", "0.1.0", true),
        ("<1.1", "1.1.0", false),
        ("<1.1", "1.1.1", false),
        ("<1.x", "1.1.1", false),
        ("<1.x", "0.1.1", true),
        ("<1.x", "2.0.0", false),
        ("<1.1.x", "1.2.1", false),
        ("<1.1.x", "1.1.500", false),
        ("<1.1.x", "1.0.500", true),
        ("<1.2.x", "1.1.1", true),
        (">=1.1", "4.1.0", true),
        (">=1.1", "4.1.0-beta", false),
        (">=1.1", "1.1.0", true),
        (">=1.1", "0.0.9", false),
        ("<=1.1", "0.1.0", true),
        ("<=1.1", "0.1.0-alpha", false),
        ("<=1.1-a", "0.1.0-alpha", true),
        ("<=1.1", "1.1.0", true),
        ("<=1.x", "1.1.0", true),
        ("<=2.x", "3.0.0", false),
        ("<=1.1", "1.1.1", true),
        ("<=1.1.x", "1.2.500", false),
        ("<=4.5", "3.4.0", true),
        ("<=4.5", "3.7.0", true),
        ("<=4.5", "4.6.3", false),
        (">1.1, <2", "1.1.1", false),
        (">1.1, <2", "1.2.1", true),
        (">1.1, <3", "4.3.2", false),
        (">=1.1, <2, !=1.2.3", "1.2.3", false),
        (">1.1 <2", "1.1.1", false),
        (">1.1 <2", "1.2.1", true),
        (">1.1    <3", "4.3.2", false),
        (">=1.1    <2    !=1.2.3", "1.2.3", false),
        (">=1.1, <2, !=1.2.3 || > 3", "4.1.2", true),
        (">=1.1, <2, !=1.2.3 || > 3", "3.1.2", false),
        (">=1.1, <2, !=1.2.3 || >= 3", "3.0.0", true),
        (">=1.1, <2, !=1.2.3 || > 3", "3.0.0", false),
        (">=1.1, <2, !=1.2.3 || > 3", "1.2.3", false),
        (">=1.1 <2 !=1.2.3", "1.2.3", false),
        (">=1.1 <2 !=1.2.3 || > 3", "4.1.2", true),
        (">=1.1 <2 !=1.2.3 || > 3", "3.1.2", false),
        (">=1.1 <2 !=1.2.3 || >= 3", "3.0.0", true),
        (">=1.1 <2 !=1.2.3 || > 3", "3.0.0", false),
        (">=1.1 <2 !=1.2.3 || > 3", "1.2.3", false),
        ("> 1.1, <     2", "1.1.1", false),
        (">   1.1, <2", "1.2.1", true),
        (">1.1, <  3", "4.3.2", false),
        (">= 1.1, <     2, !=1.2.3", "1.2.3", false),
        ("> 1.1 < 2", "1.1.1", false),
        (">1.1 < 2", "1.2.1", true),
        ("> 1.1    <3", "4.3.2", false),
        (">=1.1    < 2    != 1.2.3", "1.2.3", false),
        (">= 1.1, <2, !=1.2.3 || > 3", "4.1.2", true),
        (">= 1.1, <2, != 1.2.3 || > 3", "3.1.2", false),
        (">= 1.1, <2, != 1.2.3 || >= 3", "3.0.0", true),
        (">= 1.1, <2, !=1.2.3 || > 3", "3.0.0", false),
        (">= 1.1, <2, !=1.2.3 || > 3", "1.2.3", false),
        (">= 1.1 <2 != 1.2.3", "1.2.3", false),
        (">= 1.1 <2 != 1.2.3 || > 3", "4.1.2", true),
        (">= 1.1 <2 != 1.2.3 || > 3", "3.1.2", false),
        (">= 1.1 <2 != 1.2.3 || >= 3", "3.0.0", true),
        (">= 1.1 < 2 !=1.2.3 || > 3", "3.0.0", false),
        (">=1.1 < 2 !=1.2.3 || > 3", "1.2.3", false),
        (">= 1.0.0  <= 2.0.0-beta", "1.0.1-beta", true),
        (">= 1.0.0  <= 2.0.0-beta", "1.0.1", true),
        (">= 1.0.0  <= 2.0.0-beta", "3.0.0", false),
        (">= 1.0.0  <= 2.0.0-beta || > 3", "1.0.1-beta", true),
        (">= 1.0.0  <= 2.0.0-beta || > 3", "3.0.1-beta", false),
        (
            ">= 1.0.0  <= 2.0.0-beta != 1.0.1 || > 3",
            "1.0.1-beta",
            true,
        ),
        (
            ">= 1.0.0  <= 2.0.0-beta != 1.0.1-beta || > 3",
            "1.0.1-beta",
            false,
        ),
        (">= 1.0.0-0  <= 2.0.0", "1.0.1-beta", true),
        ("1.1 - 2", "1.1.1", true),
        ("1.5.0 - 4.5", "3.7.0", true),
        ("1.1-3", "4.3.2", false),
        ("^1.1", "1.1.1", true),
        ("^1.1", "4.3.2", false),
        ("^1.x", "1.1.1", true),
        ("^2.x", "1.1.1", false),
        ("^1.x", "2.1.1", false),
        ("^1.x", "1.1.1-beta1", false),
        ("^1.1.2-alpha", "1.2.1-beta1", true),
        ("^1.2.x-alpha", "1.1.1-beta1", false),
        ("^0.0.1", "0.0.1", true),
        ("^0.0.1", "0.3.1", false),
        ("~*", "2.1.1", true),
        ("~1", "2.1.1", false),
        ("~1", "1.3.5", true),
        ("~1", "1.4", true),
        ("~1.x", "2.1.1", false),
        ("~1.x", "1.3.5", true),
        ("~1.x", "1.4", true),
        ("~1.1", "1.1.1", true),
        ("~1.1", "1.1.1-alpha", false),
        ("~1.1-alpha", "1.1.1-beta", true),
        ("~1.1.1-beta", "1.1.1-alpha", false),
        ("~1.1.1-beta", "1.1.1", true),
        ("~1.2.3", "1.2.5", true),
        ("~1.2.3", "1.2.2", false),
        ("~1.2.3", "1.3.2", false),
        ("~1.1", "1.2.3", false),
        ("~1.3", "2.4.5", false),
        ("1.0.0 - 2.0.0 <=2.0.0", "1.5.0", true),
        ("1.0.0 - 2.0.0, <=2.0.0", "1.5.0", true),
    ];

    /// Upstream `TestConstraintCheck` (one comparison), without its rows for
    /// the empty range, which `NewConstraint` refuses.
    const ONE_CHECK: [(&str, &str, bool); 115] = [
        ("=2.0.0", "1.2.3", false),
        ("=2.0.0", "2.0.0", true),
        ("=2.0", "1.2.3", false),
        ("=2.0", "2.0.0", true),
        ("=2.0", "2.0.1", true),
        ("4.1", "4.1.0", true),
        ("!=4.1.0", "4.1.0", false),
        ("!=4.1.0", "4.1.1", true),
        ("!=4.1", "4.1.0", false),
        ("!=4.1", "4.1.1", false),
        ("!=4.1", "5.1.0-alpha.1", false),
        ("!=4.1.0", "5.1.0-alpha.1", false),
        ("!=4.1-alpha", "4.1.0", true),
        ("!=4.1", "5.1.0", true),
        ("<11", "0.1.0", true),
        ("<11", "11.1.0", false),
        ("<1.1", "0.1.0", true),
        ("<1.1", "1.1.0", false),
        ("<1.1", "1.1.1", false),
        ("<=11", "1.2.3", true),
        ("<=11", "12.2.3", false),
        ("<=11", "11.2.3", true),
        ("<=1.1", "1.2.3", false),
        ("<=1.1", "0.1.0", true),
        ("<=1.1", "1.1.0", true),
        ("<=1.1", "1.1.1", true),
        (">1.1", "4.1.0", true),
        (">1.1", "1.1.0", false),
        (">0", "0", false),
        (">0", "1", true),
        (">0", "0.0.1-alpha", false),
        (">0.0", "0.0.1-alpha", false),
        (">0-0", "0.0.1-alpha", false),
        (">0.0-0", "0.0.1-alpha", false),
        (">0", "0.0.0-alpha", false),
        (">0-0", "0.0.0-alpha", false),
        (">0.0.0-0", "0.0.0-alpha", true),
        (">1.2.3-alpha.1", "1.2.3-alpha.2", true),
        (">1.2.3-alpha.1", "1.3.3-alpha.2", true),
        (">11", "11.1.0", false),
        (">11.1", "11.1.0", false),
        (">11.1", "11.1.1", false),
        (">11.1", "11.2.1", true),
        (">=11", "11.1.2", true),
        (">=11.1", "11.1.2", true),
        (">=11.1", "11.0.2", false),
        (">=1.1", "4.1.0", true),
        (">=1.1", "1.1.0", true),
        (">=1.1", "0.0.9", false),
        (">=0", "0.0.1-alpha", false),
        (">=0.0", "0.0.1-alpha", false),
        (">=0-0", "0.0.1-alpha", true),
        (">=0.0-0", "0.0.1-alpha", true),
        (">=0", "0.0.0-alpha", false),
        (">=0-0", "0.0.0-alpha", true),
        (">=0.0.0-0", "0.0.0-alpha", true),
        (">=0.0.0-0", "1.2.3", true),
        (">=0.0.0-0", "3.4.5-beta.1", true),
        ("<0", "0.0.0-alpha", false),
        ("<0-z", "0.0.0-alpha", true),
        (">=0", "0", true),
        ("=0", "1", false),
        ("*", "1", true),
        ("*", "4.5.6", true),
        ("*", "1.2.3-alpha.1", false),
        ("*-0", "1.2.3-alpha.1", true),
        ("2.*", "1", false),
        ("2.*", "3.4.5", false),
        ("2.*", "2.1.1", true),
        ("2.1.*", "2.1.1", true),
        ("2.1.*", "2.2.1", false),
        ("2", "1", false),
        ("2", "3.4.5", false),
        ("2", "2.1.1", true),
        ("2.1", "2.1.1", true),
        ("2.1", "2.2.1", false),
        ("~1.2.3", "1.2.4", true),
        ("~1.2.3", "1.3.4", false),
        ("~1.2", "1.2.4", true),
        ("~1.2", "1.3.4", false),
        ("~1", "1.2.4", true),
        ("~1", "2.3.4", false),
        ("~0.2.3", "0.2.5", true),
        ("~0.2.3", "0.3.5", false),
        ("~1.2.3-beta.2", "1.2.3-beta.4", true),
        ("~1.2.3-beta.2", "1.2.4-beta.2", true),
        ("~1.2.3-beta.2", "1.3.4-beta.2", false),
        ("^1.2.3", "1.8.9", true),
        ("^1.2.3", "2.8.9", false),
        ("^1.2.3", "1.2.1", false),
        ("^1.1.0", "2.1.0", false),
        ("^1.2.0", "2.2.1", false),
        ("^1.2.0", "1.2.1-alpha.1", false),
        ("^1.2.0-alpha.0", "1.2.1-alpha.1", true),
        ("^1.2.0-alpha.0", "1.2.1-alpha.0", true),
        ("^1.2.0-alpha.2", "1.2.0-alpha.1", false),
        ("^1.2", "1.8.9", true),
        ("^1.2", "2.8.9", false),
        ("^1", "1.8.9", true),
        ("^1", "2.8.9", false),
        ("^0.2.3", "0.2.5", true),
        ("^0.2.3", "0.5.6", false),
        ("^0.2", "0.2.5", true),
        ("^0.2", "0.5.6", false),
        ("^0.0.3", "0.0.3", true),
        ("^0.0.3", "0.0.4", false),
        ("^0.0", "0.0.3", true),
        ("^0.0", "0.1.4", false),
        ("^0.0", "1.0.4", false),
        ("^0", "0.2.3", true),
        ("^0", "1.1.4", false),
        ("^0.2.3-beta.2", "0.2.3-beta.4", true),
        ("^0.2.3-beta.2", "0.2.4-beta.2", true),
        ("^0.2.3-beta.2", "0.3.4-beta.2", false),
        ("^0.2.3-beta.2", "0.2.3-beta.2", true),
    ];

    #[test]
    fn upstream_check_table() {
        // where Helm's answer is not the obvious one
        let traps = [
            ("^*", "0.0.0", true),
            ("^*", "0.0.1", false),
            ("^*", "1.0.0", false),
            ("~0.0.0", "99.1.2", true),
            (">11", "11.1.0", false),
            (">11", "12.0.0", true),
            // one comparison naming a prerelease admits them for its group only
            (">=1.0.0-0 <2.0.0", "1.5.0-rc.1", true),
            (">=1.0.0 <2.0.0", "1.5.0-rc.1", false),
            (">=1.0.0-0 <2.0.0 || >=3.0.0", "3.5.0-rc.1", false),
            ("^1.2", "1.2.0+build", true),
        ];
        for (range, version, want) in GROUP_CHECK.iter().chain(&ONE_CHECK).chain(&traps) {
            assert_eq!(c(range).matches(&v(version)), *want, "{range:?} {version}");
        }
    }

    fn undated(vs: &[&str]) -> Vec<Dated> {
        let list: Vec<_> = vs.iter().map(|v| (v.to_string(), None)).collect();
        Dated::list(&list)
    }

    fn permutations(items: &[&'static str]) -> Vec<Vec<&'static str>> {
        if items.len() < 2 {
            return vec![items.to_vec()];
        }
        let mut out = Vec::new();
        for (i, first) in items.iter().enumerate() {
            let mut rest = items.to_vec();
            rest.remove(i);
            for mut tail in permutations(&rest) {
                tail.insert(0, first);
                out.push(tail);
            }
        }
        out
    }

    #[test]
    fn dated_list_keeps_versions_in_order() {
        let got = undated(&["2.0.0", "latest", "", "1.2", "1.0.0.0", "1.0.0"]);
        let texts: Vec<&str> = got.iter().map(|d| d.version.as_str()).collect();
        assert_eq!(texts, ["2.0.0", "1.2", "1.0.0"]);
    }

    #[test]
    fn highest_match_ignores_list_order() {
        let list = ["1.2.0", "1.10.0", "1.9.0", "2.0.0-rc.1", "0.9.0", "2.0.0"];
        let rows = [
            ("^1", Some("1.10.0")),
            ("*", Some("2.0.0")),
            ("~1.9", Some("1.9.0")),
            (">=2.0.0-0 <2.0.0", Some("2.0.0-rc.1")),
            ("^3", None),
        ];
        let orders = permutations(&list);
        assert_eq!(orders.len(), 720);
        for (range, want) in rows {
            for order in &orders {
                let vs = undated(order);
                let got = highest_match(&c(range), &vs).map(Version::as_str);
                assert_eq!(got, want, "{range} {order:?}");
            }
        }
    }

    #[test]
    fn highest_match_tie_takes_first_listed() {
        let rows = [
            (["1.2.0+a", "1.2.0+b", "1.1.0"], "1.2.0+a"),
            (["1.1.0", "1.2.0+b", "1.2.0+a"], "1.2.0+b"),
            (["1.2", "1.2.0", "1.0.0"], "1.2"),
        ];
        for (list, want) in rows {
            let vs = undated(&list);
            let got = highest_match(&c("^1"), &vs).map(Version::as_str);
            assert_eq!(got, Some(want), "{list:?}");
        }
    }

    const NOW: i64 = 1_800_000_000;
    const DAY: i64 = 86_400;

    fn update(min_age_days: u32, unknown_age: AgePolicy, allow_major: bool) -> UpdatePolicy {
        UpdatePolicy {
            enabled: true,
            allow_major,
            min_age_days,
            unknown_age,
            ..UpdatePolicy::for_tests()
        }
    }

    #[test]
    fn pick_update_table() {
        let vs = undated(&["2.0.0", "1.2.7", "1.0.0", "1.9.0", "1.2.5", "1.3.0-rc.1"]);
        // (current, recorded range, --update-major, the pick)
        let rows = [
            ("1.2.5", Some("~1.2"), false, Some("1.2.7")),
            ("1.2.7", Some("~1.2"), false, None),
            ("1.2.5", None, false, Some("1.9.0")),
            ("1.2.5", None, true, Some("2.0.0")),
            // never a downgrade, never the same precedence
            ("2.0.0", None, true, None),
            ("3.0.0", None, true, None),
            ("1.9.0", None, false, None),
            ("1.9.0+b", None, false, None),
            // a recorded range the current version is outside of is ignored
            ("1.9.0", Some("~1.2"), false, None),
            ("1.3.0", Some("~1.2"), false, Some("1.9.0")),
            // the recorded range decides about majors and prereleases
            ("1.2.5", Some("^1.2 || ^2"), false, Some("2.0.0")),
            (
                "1.2.5",
                Some(">=1.0.0-0 <1.4.0-0"),
                false,
                Some("1.3.0-rc.1"),
            ),
            // from a prerelease to a stable one
            ("1.3.0-rc.1", None, false, Some("1.9.0")),
        ];
        for (cur, recorded, major, want) in rows {
            let recorded = recorded.map(c);
            let u = update(0, AgePolicy::Allow, major);
            let got = pick_update(&v(cur), recorded.as_ref(), &vs, &u, NOW, "h.example");
            let want = want.map_or(Bump::Keep, |w| Bump::To(v(w)));
            assert_eq!(got, want, "{cur} {recorded:?} {major}");
        }
    }

    /// The guard and its texts are those of `age::pick_dated`.
    #[test]
    fn pick_update_age() {
        let (old, young) = (Some(NOW - 400 * DAY), Some(NOW - 3 * DAY));
        let tags: Vec<(String, Option<i64>)> = [
            ("1.0.0", old),
            ("1.1.0", old),
            ("1.2.0", None),
            ("1.2.1", young),
            ("2.0.0", old),
            ("2.1.0", None),
        ]
        .into_iter()
        .map(|(n, t)| (n.to_string(), t))
        .collect();
        let vs = Dated::list(&tags);
        let mut blocked = BTreeSet::new();
        for cur in ["1.0.0", "1.1.0", "1.2.1", "2.0.0", "9.9.9"] {
            for days in [0, 14, 500] {
                for age in [AgePolicy::Allow, AgePolicy::Block] {
                    for major in [false, true] {
                        let u = update(days, age, major);
                        let want = match pick_dated(cur, &tags, &u, NOW, "h.example") {
                            Pick::Keep => Bump::Keep,
                            Pick::To(t) => Bump::To(v(&t)),
                            Pick::Blocked(why) => {
                                blocked.insert(why.clone());
                                Bump::Blocked(why)
                            }
                        };
                        let got = pick_update(&v(cur), None, &vs, &u, NOW, "h.example");
                        assert_eq!(got, want, "{cur} {days} {age:?} {major}");
                    }
                }
            }
        }
        for why in [
            "release age: no candidate ≥ 14d",
            "release age unknown (h.example; pin.release-age-unknown = block)",
        ] {
            assert!(blocked.contains(why), "{why}: {blocked:?}");
        }
        // the guard also covers a recorded range
        let u = update(14, AgePolicy::Block, false);
        let got = pick_update(&v("1.2.0"), Some(&c("~1.2")), &vs, &u, NOW, "h.example");
        assert_eq!(got, Bump::Blocked("release age: no candidate ≥ 14d".into()));
    }
}
