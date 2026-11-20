//! Diagnostics: the severity, class and level of a stderr line, and the
//! run's one collector (P §10.3, D216). Pure values: pin-core never prints;
//! the toolkit owns the collector and writes stderr.

use std::sync::{Mutex, PoisonError};

use serde::Serialize;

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
        self.0.lock().unwrap_or_else(PoisonError::into_inner).push(d);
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
}
