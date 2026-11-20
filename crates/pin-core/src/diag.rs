//! Diagnostics: the severity, class and level of a stderr line, and the
//! run's one collector (P §10.3, D216). Pure values: pin-core never prints;
//! the toolkit owns the collector and writes stderr.

use std::sync::{Mutex, PoisonError};

use serde::Serialize;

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
