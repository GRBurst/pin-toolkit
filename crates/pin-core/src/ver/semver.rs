//! Helm versions and version ranges: Masterminds semver v3.4.0 (M8b, D724).

use std::cmp::Ordering;
use std::sync::LazyLock;

use regex::Regex;

use crate::oci::chart::is_helm_exact;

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

#[cfg(test)]
mod tests {
    use std::cmp::Ordering;

    use super::*;
    use crate::oci::chart::is_helm_exact;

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
}
