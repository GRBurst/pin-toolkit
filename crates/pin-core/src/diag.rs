//! Diagnostics: the severity, class and level of a stderr line, and the
//! run's one collector (P §10.3, D216). Pure values: pin-core never prints;
//! the toolkit owns the collector and writes stderr.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, PoisonError};

use serde::Serialize;

use crate::report::{ReasonClass, Row, Status};
use crate::term::escape;

/// Severity of a diagnostic (P §10.2): a warning shows at default, a note
/// at verbose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    Warning,
    Note,
}

/// Class of a warning (P §10.2). Serialises lowercase; declaration order is
/// the `settle` tie-break order (D239).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum WarnClass {
    Follow,
    Trust,
    Config,
    Moved,
    Other,
}

impl WarnClass {
    pub const ALL: [WarnClass; 5] = [
        WarnClass::Follow,
        WarnClass::Trust,
        WarnClass::Config,
        WarnClass::Moved,
        WarnClass::Other,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            WarnClass::Follow => "follow",
            WarnClass::Trust => "trust",
            WarnClass::Config => "config",
            WarnClass::Moved => "moved",
            WarnClass::Other => "other",
        }
    }
}

/// Output level (P §10.1, PD26): `debug` overrides the three settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    Quiet,
    Default,
    Verbose,
    Debug,
}

impl Level {
    /// Whether a line of `severity` is printed at this level.
    pub fn shows(self, severity: Severity) -> bool {
        match severity {
            Severity::Warning => self >= Level::Default,
            Severity::Note => self >= Level::Verbose,
        }
    }

    /// Whether every summary site is listed (P §10.6: verbose and debug).
    pub fn all_sites(self) -> bool {
        self >= Level::Verbose
    }
}

/// One diagnostic. `severity` is not serialised; `file`/`line` are omitted
/// when absent. Field order is the JSON key order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Diagnostic {
    #[serde(skip)]
    pub severity: Severity,
    pub class: WarnClass,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
    pub message: String,
}

/// Sorts `v` canonically and drops repeats (P §10.3, D221, D239): order by
/// `(file, line, message, severity, class)`, `None` first, numeric lines;
/// then one entry per `(severity, file, line, message)`, the first in that
/// order (the smallest class) kept.
pub fn settle(mut v: Vec<Diagnostic>) -> Vec<Diagnostic> {
    v.sort_by(|a, b| {
        (&a.file, a.line, &a.message, a.severity, a.class)
            .cmp(&(&b.file, b.line, &b.message, b.severity, b.class))
    });
    v.dedup_by(|a, b| key(a) == key(b));
    v
}

fn key(d: &Diagnostic) -> (Severity, &Option<String>, Option<usize>, &String) {
    (d.severity, &d.file, d.line, &d.message)
}

/// One stderr line for `d` (P §10.2): `pin-toolkit: {warning|note}: ` then
/// `{file}:{line}: ` / `{file}: ` when present, then the message. The file
/// and the message go through [`crate::term::escape`] (D221).
pub fn line(d: &Diagnostic) -> String {
    let sev = match d.severity {
        Severity::Warning => "warning",
        Severity::Note => "note",
    };
    let loc = match (&d.file, d.line) {
        (Some(f), Some(l)) => format!("{}:{l}: ", escape(f)),
        (Some(f), None) => format!("{}: ", escape(f)),
        (None, _) => String::new(),
    };
    format!("pin-toolkit: {sev}: {loc}{}\n", escape(&d.message))
}

/// The end-of-run summary (P §10.6, D222, D223): header, one line per
/// reason class in summary order, the warnings, then the orphan note. Empty
/// when no row is skipped or unresolved, no warning and no orphan. Sites are
/// `file:line` by (file, line), at most three unless `all_sites`.
pub fn summary_block(
    rows: &[Row],
    warnings: &[&Diagnostic],
    all_sites: bool,
    orphans: &[(String, usize)],
) -> String {
    type Class = (usize, usize, BTreeSet<(String, usize)>);
    let mut by: BTreeMap<ReasonClass, Class> = BTreeMap::new();
    let (mut skipped, mut unresolved) = (0, 0);
    for r in rows {
        // The header counts the status; a class line needs a class too
        // (mid review L2).
        let (k, m) = match r.status {
            Status::Skipped => (1, 0),
            Status::Unresolved => (0, 1),
            _ => continue,
        };
        (skipped, unresolved) = (skipped + k, unresolved + m);
        let Some(class) = r.reason_class else {
            continue;
        };
        let entry = by.entry(class).or_default();
        (entry.0, entry.1) = (entry.0 + k, entry.1 + m);
        entry.2.insert((r.file.clone(), r.line));
    }
    if skipped + unresolved == 0 && warnings.is_empty() && orphans.is_empty() {
        return String::new();
    }
    let noun = if warnings.len() == 1 {
        "warning"
    } else {
        "warnings"
    };
    let mut out = format!(
        "pin-toolkit: summary: {skipped} skipped, {unresolved} unresolved, {} {noun}\n",
        warnings.len()
    );
    for (class, (k, m, sites)) in &by {
        let mut parts = Vec::new();
        if *k > 0 {
            parts.push(format!("{k} skipped"));
        }
        if *m > 0 {
            parts.push(format!("{m} unresolved"));
        }
        out += &format!(
            "pin-toolkit: summary: {}: {} ({})",
            class.as_str(),
            parts.join(", "),
            class.explanation()
        );
        if *class != ReasonClass::Off && !sites.is_empty() {
            out += &format!(": {}", sites_of(sites, all_sites));
        }
        out.push('\n');
    }
    for w in warnings {
        out += &line(w);
    }
    if !orphans.is_empty() {
        let n = orphans.len();
        let noun = if n == 1 { "variable" } else { "variables" };
        let set: BTreeSet<(String, usize)> = orphans.iter().cloned().collect();
        out += &format!(
            "pin-toolkit: summary: note: {n} {noun} pinned in files no pipeline here includes; other projects that include them are not checked: {}\n",
            sites_of(&set, all_sites)
        );
    }
    out
}

/// `file:line` sites in order, three at default (`… +n more` after them).
fn sites_of(set: &BTreeSet<(String, usize)>, all: bool) -> String {
    let shown = if all { set.len() } else { set.len().min(3) };
    let mut parts: Vec<String> = set
        .iter()
        .take(shown)
        .map(|(f, l)| format!("{}:{l}", escape(f)))
        .collect();
    let rest = set.len() - shown;
    if rest > 0 {
        parts.push(format!("… +{rest} more"));
    }
    parts.join(", ")
}

/// The run's one collector. Shared by reference; `take` drains it.
#[derive(Debug, Default)]
pub struct Diagnostics(Mutex<Vec<Diagnostic>>);

impl Diagnostics {
    /// Records a warning of `class` at `file`/`line` (both optional).
    pub fn warn(
        &self,
        class: WarnClass,
        file: Option<String>,
        line: Option<usize>,
        message: impl Into<String>,
    ) {
        self.push(Diagnostic {
            severity: Severity::Warning,
            class,
            file,
            line,
            message: message.into(),
        });
    }

    /// Records a note (class `other`).
    pub fn note(&self, file: Option<String>, line: Option<usize>, message: impl Into<String>) {
        self.push(Diagnostic {
            severity: Severity::Note,
            class: WarnClass::Other,
            file,
            line,
            message: message.into(),
        });
    }

    /// Drains the collector, in push order.
    pub fn take(&self) -> Vec<Diagnostic> {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn push(&self, d: Diagnostic) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(d);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn diag(severity: Severity, message: &str) -> Diagnostic {
        Diagnostic {
            severity,
            class: WarnClass::Config,
            file: None,
            line: None,
            message: message.into(),
        }
    }

    fn row(status: Status, class: Option<ReasonClass>, file: &str, line: usize) -> Row {
        Row {
            plugin: "gitlab-ci",
            kind: "image",
            file: file.into(),
            line,
            reference: "r".into(),
            old: "o".into(),
            new: None,
            status,
            reason: class.map(|c| c.as_str().to_string()),
            reason_class: class,
            var: None,
            follow_up: None,
            notice: crate::report::Notice::Plain,
        }
    }

    /// Mid review L2 (D222): the header counts the rows' status, and only a
    /// skipped or unresolved row makes a class line. A classed ok/pinned row
    /// is not a skip; a classless skipped row still counts in the header.
    #[test]
    fn summary_counts_come_from_the_status() {
        use ReasonClass::{Moved, Policy};
        let rows = vec![
            row(Status::Pinned, Some(Moved), "a.yml", 1),
            row(Status::Ok, Some(Policy), "a.yml", 2),
        ];
        assert_eq!(summary_block(&rows, &[], false, &[]), "");
        let mut classless = rows.clone();
        classless.push(row(Status::Skipped, None, "b.yml", 3));
        let want = "pin-toolkit: summary: 1 skipped, 0 unresolved, 0 warnings\n";
        assert_eq!(summary_block(&classless, &[], false, &[]), want);
        let mut skipped = rows;
        skipped.push(row(Status::Skipped, Some(Policy), "b.yml", 3));
        let block = summary_block(&skipped, &[], false, &[]);
        assert_eq!(block.lines().count(), 2, "no `moved:` line: {block}");
        assert!(block.starts_with(want), "{block}");
        assert!(block.contains("summary: policy: 1 skipped ("), "{block}");
    }

    /// The §G.2 data: 9 skipped, 2 unresolved, 2 warnings.
    fn g2() -> (Vec<Row>, Vec<Diagnostic>) {
        use ReasonClass::*;
        use Status::{Pinned, Skipped, Unresolved};
        let rows = vec![
            row(Skipped, Some(Trust), "a.yml", 1),
            row(Skipped, Some(Trust), "a.yml", 2),
            row(Skipped, Some(Trust), "b.yml", 9),
            row(Skipped, Some(Trust), "b.yml", 10),
            row(Skipped, Some(Follow), "c.yml", 3),
            row(Unresolved, Some(Shared), "d.yml", 4),
            row(Skipped, Some(Off), "e.yml", 5),
            row(Skipped, Some(Off), "e.yml", 6),
            row(Unresolved, Some(Error), "f.yml", 1),
            row(Skipped, Some(Policy), "g.yml", 2),
            row(Skipped, Some(Policy), "h.yml", 3),
            row(Pinned, None, "i.yml", 1),
        ];
        let warnings = vec![
            Diagnostic {
                severity: Severity::Warning,
                class: WarnClass::Config,
                file: None,
                line: None,
                message: "w1".into(),
            },
            Diagnostic {
                severity: Severity::Warning,
                class: WarnClass::Moved,
                file: Some("a.yml".into()),
                line: Some(7),
                message: "tag moved: x".into(),
            },
        ];
        (rows, warnings)
    }

    /// PT-V9 (D222): lines in summary order, sites by (file, line), three
    /// sites and `… +n more` at default, warnings last.
    #[test]
    fn summary_groups_by_class() {
        let (rows, warnings) = g2();
        let w: Vec<&Diagnostic> = warnings.iter().collect();
        let got = summary_block(&rows, &w, false, &[]);
        let want = "\
pin-toolkit: summary: 9 skipped, 2 unresolved, 2 warnings
pin-toolkit: summary: trust: 4 skipped (a trust guard blocked it: untrusted host or registry): a.yml:1, a.yml:2, b.yml:9, … +1 more
pin-toolkit: summary: follow: 1 skipped (an include could not be read, is not followed, or needs a remote read that is off): c.yml:3
pin-toolkit: summary: error: 1 unresolved (a lookup or internal step failed): f.yml:1
pin-toolkit: summary: shared: 1 unresolved (a variable is also read elsewhere): d.yml:4
pin-toolkit: summary: policy: 2 skipped (the tool's rules leave this reference alone): g.yml:2, h.yml:3
pin-toolkit: summary: off: 2 skipped (pinning off by configuration)
pin-toolkit: warning: w1
pin-toolkit: warning: a.yml:7: tag moved: x
";
        assert_eq!(got, want);
    }

    /// `all_sites` (verbose, debug): every site, no `more`.
    #[test]
    fn summary_all_sites() {
        let (rows, warnings) = g2();
        let w: Vec<&Diagnostic> = warnings.iter().collect();
        let got = summary_block(&rows, &w, true, &[]);
        let trust = got.lines().find(|l| l.contains(": trust:")).unwrap();
        assert_eq!(
            trust,
            "pin-toolkit: summary: trust: 4 skipped (a trust guard blocked it: untrusted host or registry): a.yml:1, a.yml:2, b.yml:9, b.yml:10"
        );
        assert!(!got.contains("more"), "{got}");
    }

    /// Only ok and pinned rows, no warning, no orphan: nothing.
    #[test]
    fn summary_empty() {
        let rows = vec![
            row(Status::Ok, None, "a.yml", 1),
            row(Status::Pinned, None, "a.yml", 2),
        ];
        assert_eq!(summary_block(&rows, &[], true, &[]), "");
    }

    /// VD61 hook: an orphan alone is content; the note is the last line.
    #[test]
    fn summary_orphan_note() {
        let one = summary_block(&[], &[], false, &[("templates/go.yml".into(), 2)]);
        assert_eq!(
            one,
            "pin-toolkit: summary: 0 skipped, 0 unresolved, 0 warnings\n\
pin-toolkit: summary: note: 1 variable pinned in files no pipeline here includes; other projects that include them are not checked: templates/go.yml:2\n"
        );
        let two = summary_block(&[], &[], false, &[("a.yml".into(), 1), ("b.yml".into(), 2)]);
        assert!(
            two.ends_with(
                "note: 2 variables pinned in files no pipeline here includes; other projects that include them are not checked: a.yml:1, b.yml:2\n"
            ),
            "{two}"
        );
    }

    /// Partition (§E): the class lines' counts add up to the skipped and
    /// unresolved rows, and every listed site is a row of its class.
    #[test]
    fn summary_counts_partition() {
        let classes = ReasonClass::ORDER;
        let mut seed: u64 = 7;
        let mut next = move |n: u64| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) % n
        };
        for _ in 0..20 {
            let rows: Vec<Row> = (0..40)
                .map(|i| {
                    let status =
                        [Status::Ok, Status::Skipped, Status::Unresolved][next(3) as usize];
                    let class = (status != Status::Ok).then(|| classes[next(10) as usize]);
                    row(status, class, &format!("f{}.yml", next(4)), i as usize + 1)
                })
                .collect();
            let got = summary_block(&rows, &[], true, &[]);
            let skipped = rows.iter().filter(|r| r.status == Status::Skipped).count();
            let unresolved = rows
                .iter()
                .filter(|r| r.status == Status::Unresolved)
                .count();
            let mut sum = 0;
            for line in got.lines().skip(1) {
                let Some(rest) = line.strip_prefix("pin-toolkit: summary: ") else {
                    continue;
                };
                let (name, body) = rest.split_once(": ").unwrap();
                let class = classes.iter().find(|c| c.as_str() == name).unwrap();
                let head = body.split_once(" (").map_or(body, |x| x.0);
                let count = |word: &str| -> usize {
                    head.split(", ")
                        .find(|p| p.ends_with(word))
                        .and_then(|p| p.split(' ').next())
                        .and_then(|n| n.parse().ok())
                        .unwrap_or(0)
                };
                let (k, m) = (count("skipped"), count("unresolved"));
                let of_class = |s: Status| {
                    rows.iter()
                        .filter(|r| r.status == s && r.reason_class == Some(*class))
                        .count()
                };
                assert_eq!(
                    (k, m),
                    (of_class(Status::Skipped), of_class(Status::Unresolved)),
                    "{line}"
                );
                sum += k + m;
                let sites = body.split_once("): ").map(|x| x.1).unwrap_or("");
                for site in sites.split(", ").filter(|s| !s.is_empty()) {
                    let (f, l) = site.rsplit_once(':').unwrap();
                    assert!(
                        rows.iter().any(|r| r.file == f
                            && r.line.to_string() == l
                            && r.reason_class == Some(*class)),
                        "{site} in {line}"
                    );
                }
            }
            assert_eq!(sum, skipped + unresolved, "{got}");
        }
    }

    /// The file goes through `escape` (D221).
    #[test]
    fn summary_escapes() {
        let rows = vec![row(
            Status::Skipped,
            Some(ReasonClass::Trust),
            "a\u{202e}.yml",
            1,
        )];
        let got = summary_block(&rows, &[], false, &[]);
        assert!(!got.contains('\u{202e}'), "{got}");
        assert!(
            got.contains(&format!("{}:1", escape("a\u{202e}.yml"))),
            "{got}"
        );
    }

    #[test]
    fn warn_class_names() {
        let names: Vec<&str> = WarnClass::ALL.iter().map(|c| c.as_str()).collect();
        assert_eq!(names, ["follow", "trust", "config", "moved", "other"]);
        for c in WarnClass::ALL {
            assert_eq!(
                serde_json::to_string(&c).unwrap(),
                format!("\"{}\"", c.as_str())
            );
        }
    }

    #[test]
    fn level_shows() {
        use Level::*;
        use Severity::*;
        let table = [
            (Quiet, Warning, false, false),
            (Quiet, Note, false, false),
            (Default, Warning, true, false),
            (Default, Note, false, false),
            (Verbose, Warning, true, true),
            (Verbose, Note, true, true),
            (Debug, Warning, true, true),
            (Debug, Note, true, true),
        ];
        for (level, sev, shown, _) in table {
            assert_eq!(level.shows(sev), shown, "{level:?} {sev:?}");
        }
        assert!(!Quiet.all_sites() && !Default.all_sites());
        assert!(Verbose.all_sites() && Debug.all_sites());
    }

    #[test]
    fn take_drains() {
        let d = Diagnostics::default();
        d.warn(WarnClass::Config, None, None, "first");
        d.note(Some("a.yml".into()), Some(2), "second");
        let all = d.take();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].message, "first");
        assert_eq!(all[0].severity, Severity::Warning);
        assert_eq!(all[1].message, "second");
        assert_eq!(all[1].class, WarnClass::Other);
        assert_eq!(all[1].severity, Severity::Note);
        assert!(d.take().is_empty());
    }

    #[test]
    fn diagnostic_json() {
        let d = Diagnostic {
            severity: Severity::Warning,
            class: WarnClass::Moved,
            file: Some("a.yml".into()),
            line: Some(3),
            message: "m".into(),
        };
        assert_eq!(
            serde_json::to_string(&d).unwrap(),
            r#"{"class":"moved","file":"a.yml","line":3,"message":"m"}"#
        );
        assert_eq!(
            serde_json::to_string(&diag(Severity::Note, "m")).unwrap(),
            r#"{"class":"config","message":"m"}"#
        );
    }

    #[test]
    fn diagnostics_is_sync() {
        fn assert_sync<T: Send + Sync>() {}
        assert_sync::<Diagnostics>();
    }

    fn at(
        file: Option<&str>,
        line: Option<usize>,
        message: &str,
        severity: Severity,
        class: WarnClass,
    ) -> Diagnostic {
        Diagnostic {
            severity,
            class,
            file: file.map(String::from),
            line,
            message: message.into(),
        }
    }

    /// Small deterministic generator (no dependency): vectors over the
    /// alphabet of the plan's property (files × lines × messages × severity × classes).
    fn alphabet() -> Vec<Diagnostic> {
        let mut out = Vec::new();
        for file in [None, Some("a.yml"), Some("b.yml")] {
            for line in [None, Some(1), Some(10), Some(2)] {
                for message in ["m", "n"] {
                    for severity in [Severity::Warning, Severity::Note] {
                        for class in [WarnClass::Config, WarnClass::Moved] {
                            out.push(at(file, line, message, severity, class));
                        }
                    }
                }
            }
        }
        out
    }

    fn key(d: &Diagnostic) -> (Severity, Option<String>, Option<usize>, String) {
        (d.severity, d.file.clone(), d.line, d.message.clone())
    }

    #[test]
    fn settle_is_canonical() {
        let alpha = alphabet();
        let mut seed: u64 = 0x9e37_79b9_7f4a_7c15;
        let mut next = move |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n as u64) as usize
        };
        for _ in 0..400 {
            let len = next(12);
            let v: Vec<Diagnostic> = (0..len).map(|_| alpha[next(alpha.len())].clone()).collect();
            let s = settle(v.clone());
            assert_eq!(settle(s.clone()), s, "idempotent: {v:?}");
            let mut rev = v.clone();
            rev.reverse();
            assert_eq!(settle(rev), s, "order-free (reversed): {v:?}");
            if !v.is_empty() {
                let mut rot = v.clone();
                rot.rotate_left(1 + len / 2);
                assert_eq!(settle(rot), s, "order-free (rotated): {v:?}");
            }
            for pair in s.windows(2) {
                assert_ne!(key(&pair[0]), key(&pair[1]), "no adjacent equal keys");
            }
            let first_with_file = s.iter().position(|d| d.file.is_some());
            if let Some(i) = first_with_file {
                assert!(
                    s[i..].iter().all(|d| d.file.is_some()),
                    "file-less first: {s:?}"
                );
            }
        }
        let lines = settle(vec![
            at(
                Some("a.yml"),
                Some(10),
                "m",
                Severity::Warning,
                WarnClass::Config,
            ),
            at(
                Some("a.yml"),
                Some(2),
                "m",
                Severity::Warning,
                WarnClass::Config,
            ),
        ]);
        assert_eq!(lines[0].line, Some(2), "numeric line order");
    }

    #[test]
    fn settle_dedups_one_text_under_two_classes() {
        let s = settle(vec![
            at(
                Some("a.yml"),
                Some(1),
                "m",
                Severity::Warning,
                WarnClass::Moved,
            ),
            at(
                Some("a.yml"),
                Some(1),
                "m",
                Severity::Warning,
                WarnClass::Config,
            ),
        ]);
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].class, WarnClass::Config, "the smallest class survives");
    }

    #[test]
    fn line_forms() {
        let w = at(None, None, "m", Severity::Warning, WarnClass::Config);
        assert_eq!(line(&w), "pin-toolkit: warning: m\n");
        let n = at(Some("a.yml"), None, "m", Severity::Note, WarnClass::Other);
        assert_eq!(line(&n), "pin-toolkit: note: a.yml: m\n");
        let m = at(
            Some("a.yml"),
            Some(7),
            "tag moved: x",
            Severity::Warning,
            WarnClass::Moved,
        );
        assert_eq!(line(&m), "pin-toolkit: warning: a.yml:7: tag moved: x\n");
    }

    #[test]
    fn line_escapes() {
        let d = at(
            Some("a\u{202e}.yml"),
            Some(1),
            "x\u{1b}y",
            Severity::Warning,
            WarnClass::Config,
        );
        let out = line(&d);
        assert!(
            !out.contains('\u{202e}') && !out.contains('\u{1b}'),
            "{out:?}"
        );
        assert!(out.contains("a\\u{202e}.yml"), "{out:?}");
    }

    #[test]
    fn escape_is_idempotent() {
        for s in [
            "plain",
            "a\u{1b}b",
            "\u{202e}x",
            "x\\y",
            "\\u{1b}",
            "\n\t",
            "é",
        ] {
            let once = crate::term::escape(s).into_owned();
            assert_eq!(crate::term::escape(&once), once.as_str(), "{s:?}");
        }
    }
}
