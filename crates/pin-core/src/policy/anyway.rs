//! `[pin.resolve-anyway]` (V §5.9): which resolve-anyway cases may pin a
//! variable's uses at their use sites, per case for every name (`<key>`) or
//! for the names an anchored regex matches (`<key>-match`). Pure data.

use crate::moved::regex_reason;

/// The resolve-anyway cases (V §5.9), in the table's order A–E.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AnywayCase {
    DifferentArtifacts,
    OtherReaders,
    OutsideRun,
    FollowedDefinition,
    UnseenInclude,
}

impl AnywayCase {
    pub const ALL: [AnywayCase; 5] = [
        Self::DifferentArtifacts,
        Self::OtherReaders,
        Self::OutsideRun,
        Self::FollowedDefinition,
        Self::UnseenInclude,
    ];

    /// The JSON value and the key stem (`different-artifacts`, …).
    pub fn key(self) -> &'static str {
        match self {
            Self::DifferentArtifacts => "different-artifacts",
            Self::OtherReaders => "other-readers",
            Self::OutsideRun => "outside-run",
            Self::FollowedDefinition => "followed-definition",
            Self::UnseenInclude => "unseen-include",
        }
    }
}

/// One case's setting: every name (`all`) or the names `matching` matches.
#[derive(Clone, Debug, Default)]
struct Anyway {
    all: bool,
    /// The `-match` text as written (`""` = none).
    source: String,
    /// `^(?:<re>)$`: the whole name, case-sensitive.
    matching: Option<regex::Regex>,
}

impl PartialEq for Anyway {
    fn eq(&self, o: &Self) -> bool {
        self.all == o.all && self.source == o.source
    }
}

/// The settings of every case, indexed by `AnywayCase as usize`; the
/// default enables nothing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AnywaySettings {
    cases: [Anyway; 5],
}

impl AnywaySettings {
    /// `spec[i]` = `(<key>, <key>-match)` of `AnywayCase::ALL[i]`; `""` = no
    /// regex. `Err` names the case whose regex does not compile (never the
    /// pattern), alone or anchored: D435 (security review 3 N1), so
    /// `X)|(.*` cannot break out of `^(?:…)$` and match every name.
    pub fn new(spec: [(bool, &str); 5]) -> Result<Self, (AnywayCase, String)> {
        let mut cases: [Anyway; 5] = Default::default();
        for (i, (all, re)) in spec.into_iter().enumerate() {
            let matching = match re {
                "" => None,
                re => Some(
                    (regex::Regex::new(re))
                        .and_then(|_| regex::Regex::new(&format!("^(?:{re})$")))
                        .map_err(|e| (AnywayCase::ALL[i], regex_reason(&e)))?,
                ),
            };
            cases[i] = Anyway {
                all,
                source: re.to_string(),
                matching,
            };
        }
        Ok(Self { cases })
    }

    /// `case`'s `(<key>, <key>-match)` as written: the bool and the regex
    /// text (`""` = none).
    pub fn setting(&self, case: AnywayCase) -> (bool, &str) {
        let a = &self.cases[case as usize];
        (a.all, &a.source)
    }

    /// `case` may pin the uses of variable `name` at their use sites.
    pub fn enabled(&self, case: AnywayCase, name: &str) -> bool {
        let a = &self.cases[case as usize];
        a.all || a.matching.as_ref().is_some_and(|re| re.is_match(name))
    }

    /// Some case can enable some name (step 4a is skipped otherwise).
    pub fn any(&self) -> bool {
        self.cases.iter().any(|a| a.all || a.matching.is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn only(case: AnywayCase, all: bool, re: &str) -> AnywaySettings {
        let mut spec = [(false, ""); 5];
        spec[case as usize] = (all, re);
        AnywaySettings::new(spec).unwrap()
    }

    #[test]
    fn anyway_case_keys_in_table_order() {
        assert_eq!(
            AnywayCase::ALL.map(AnywayCase::key),
            [
                "different-artifacts",
                "other-readers",
                "outside-run",
                "followed-definition",
                "unseen-include",
            ]
        );
    }

    #[test]
    fn anyway_match_is_anchored() {
        let s = only(AnywayCase::OtherReaders, false, "APP_VERSION");
        assert!(s.enabled(AnywayCase::OtherReaders, "APP_VERSION"));
        assert!(!s.enabled(AnywayCase::OtherReaders, "APP_VERSION_X"));
        assert!(!s.enabled(AnywayCase::OtherReaders, "MY_APP_VERSION"));
        assert!(!s.enabled(AnywayCase::DifferentArtifacts, "APP_VERSION"));
    }

    #[test]
    fn anyway_true_enables_every_name() {
        let s = only(AnywayCase::OutsideRun, true, "");
        for name in ["A", "APP_VERSION", "x_1"] {
            assert!(s.enabled(AnywayCase::OutsideRun, name));
            assert!(!s.enabled(AnywayCase::OtherReaders, name));
        }
    }

    #[test]
    fn anyway_any_iff_some_key() {
        assert!(!AnywaySettings::default().any());
        assert!(only(AnywayCase::UnseenInclude, true, "").any());
        assert!(only(AnywayCase::DifferentArtifacts, false, "TAG").any());
        assert!(!AnywaySettings::new([(false, ""); 5]).unwrap().any());
    }

    #[test]
    fn anyway_invalid_regex_names_its_case() {
        let mut spec = [(false, ""); 5];
        spec[AnywayCase::FollowedDefinition as usize] = (false, "(");
        let e = AnywaySettings::new(spec).unwrap_err();
        assert_eq!(e.0, AnywayCase::FollowedDefinition);
    }

    /// T41e (security review 3 N1, D435): a pattern that compiles only
    /// inside the anchor (`X)|(.*` → `^(?:X)|(.*)$`, every name) is
    /// refused, naming its case and not the pattern.
    #[test]
    fn anyway_match_compiled_alone_first() {
        let mut spec = [(false, ""); 5];
        spec[AnywayCase::DifferentArtifacts as usize] = (false, "X)|(.*");
        let e = AnywaySettings::new(spec).unwrap_err();
        assert_eq!(e.0, AnywayCase::DifferentArtifacts);
        assert!(!e.1.contains("X)|(.*"), "{e:?}");
    }

    #[test]
    fn anyway_invalid_regex_names_case() {
        let mut spec = [(false, ""); 5];
        spec[AnywayCase::OtherReaders as usize] = (false, "((");
        let e = AnywaySettings::new(spec).unwrap_err();
        assert_eq!(e, (AnywayCase::OtherReaders, "unclosed group".into()));
        assert!(!e.1.contains("(("), "{e:?}");
    }
}
