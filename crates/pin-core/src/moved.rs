//! Moved references (M4b-3, spec §6.10, D79–D81): a pinned reference whose
//! version now resolves to another id. Pure: no I/O.

/// What a run does with a moved reference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveAction {
    Block,
    Warn,
    Quiet,
}

impl MoveAction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Block => "block",
            Self::Warn => "warn",
            Self::Quiet => "quiet",
        }
    }
}

/// Where the reference's id comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveFamily {
    Git,
    Image,
}

/// `Exact` = a full version (≥ 3 numeric release parts after an optional
/// `v`, any prerelease/suffix); `Floating` = everything else.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveClass {
    Exact,
    Floating,
}

impl MoveClass {
    /// `None` = no tag (an image without one): floating.
    pub fn of(version: Option<&str>) -> Self {
        match version.and_then(crate::ver::docker::parse) {
            Some(v) if v.release.len() >= 3 => Self::Exact,
            _ => Self::Floating,
        }
    }
}

/// Owner round 3 (D79). One constant per default; the toolkit fold,
/// `config show` and the README take them from here.
pub const DEFAULT_GIT_EXACT: MoveAction = MoveAction::Block;
pub const DEFAULT_IMAGE_EXACT: MoveAction = MoveAction::Warn;
pub const DEFAULT_FLOATING: MoveAction = MoveAction::Quiet;

/// One `[moved_tags] rules` entry as configured.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleSpec {
    pub pattern: String,
    pub action: MoveAction,
}

/// The settings as configured (pure data: `Effective`, `config show`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MovedSpec {
    pub git_exact: MoveAction,
    pub image_exact: MoveAction,
    pub floating: MoveAction,
    pub rules: Vec<RuleSpec>,
    /// `--accept-moved`: `Block` → `Warn` for this run.
    pub accept: bool,
}

impl Default for MovedSpec {
    fn default() -> Self {
        Self {
            git_exact: DEFAULT_GIT_EXACT,
            image_exact: DEFAULT_IMAGE_EXACT,
            floating: DEFAULT_FLOATING,
            rules: Vec::new(),
            accept: false,
        }
    }
}

/// [`MovedSpec`] with its rules compiled.
#[derive(Debug, Clone, Default)]
pub struct MovedPolicy {
    spec: MovedSpec,
    rules: Vec<regex::Regex>,
}

impl MovedPolicy {
    /// `Err` names the first bad rule (0-based):
    /// ``rules[{i}].match: invalid regex `{p}` ``.
    pub fn compile(spec: MovedSpec) -> Result<Self, String> {
        let rules = spec
            .rules
            .iter()
            .enumerate()
            .map(|(i, r)| {
                regex::Regex::new(&r.pattern)
                    .map_err(|_| format!("rules[{i}].match: invalid regex `{}`", r.pattern))
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self { spec, rules })
    }

    pub fn spec(&self) -> &MovedSpec {
        &self.spec
    }

    /// The action and its source: the first rule whose regex matches
    /// `full_ref` (unanchored search), else the (family, class) setting;
    /// then `accept` turns `Block` into `Warn`.
    pub fn action(
        &self,
        family: MoveFamily,
        class: MoveClass,
        full_ref: &str,
    ) -> (MoveAction, String) {
        let (a, src) = match self.rules.iter().position(|re| re.is_match(full_ref)) {
            Some(i) => (self.spec.rules[i].action, format!("moved_tags.rules[{i}]")),
            None => {
                let (key, a) = match (class, family) {
                    (MoveClass::Floating, _) => ("floating", self.spec.floating),
                    (MoveClass::Exact, MoveFamily::Git) => ("git_exact", self.spec.git_exact),
                    (MoveClass::Exact, MoveFamily::Image) => ("image_exact", self.spec.image_exact),
                };
                (a, format!("moved_tags.{key} = {}", a.as_str()))
            }
        };
        if self.spec.accept && a == MoveAction::Block {
            (MoveAction::Warn, "--accept-moved".to_string())
        } else {
            (a, src)
        }
    }
}

/// `sha256:` + 12 hex of a digest, 12 chars of a commit SHA; shorter ids whole.
pub fn short_id(id: &str) -> &str {
    let keep = if id.starts_with("sha256:") {
        7 + 12
    } else {
        12
    };
    id.get(..keep).unwrap_or(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn class_of_table() {
        let exact = [
            "1.2.3",
            "v1.2.3",
            "1.2.3-alpine",
            "1.2.3rc1",
            "1.2.3.4",
            "v10.0.0-x",
            "20.04.1",
        ];
        for v in exact {
            assert_eq!(MoveClass::of(Some(v)), MoveClass::Exact, "{v:?}");
        }
        let floating = [
            "1",
            "1.2",
            "3.20",
            "v1",
            "24.04",
            "latest",
            "stable",
            "main",
            "feature/x",
            "",
            "abc1234",
            "20240101",
        ];
        for v in floating {
            assert_eq!(MoveClass::of(Some(v)), MoveClass::Floating, "{v:?}");
        }
        assert_eq!(MoveClass::of(None), MoveClass::Floating, "None");
    }

    #[test]
    fn short_id_table() {
        let z = format!("sha256:{}", "0".repeat(64));
        let rows = [
            (z.as_str(), "sha256:000000000000"),
            ("e3262fdd0914fa823210cdb79a8c421e2cef79d8", "e3262fdd0914"),
            ("abc", "abc"),
            ("sha256:ab", "sha256:ab"),
        ];
        for (id, want) in rows {
            assert_eq!(short_id(id), want, "{id:?}");
        }
    }

    fn spec(rules: &[(&str, MoveAction)]) -> MovedSpec {
        MovedSpec {
            rules: rules
                .iter()
                .map(|(p, a)| RuleSpec {
                    pattern: p.to_string(),
                    action: *a,
                })
                .collect(),
            ..MovedSpec::default()
        }
    }

    fn policy(s: MovedSpec) -> MovedPolicy {
        MovedPolicy::compile(s).expect("valid rules")
    }

    const ACTIONS: [MoveAction; 3] = [MoveAction::Block, MoveAction::Warn, MoveAction::Quiet];
    const FAMILIES: [MoveFamily; 2] = [MoveFamily::Git, MoveFamily::Image];
    const CLASSES: [MoveClass; 2] = [MoveClass::Exact, MoveClass::Floating];

    #[test]
    fn compile_rejects_bad_regex() {
        let s = spec(&[
            ("^ok$", MoveAction::Warn),
            ("(", MoveAction::Quiet),
            ("[", MoveAction::Quiet),
        ]);
        assert_eq!(
            MovedPolicy::compile(s).err().as_deref(),
            Some("rules[1].match: invalid regex `(`")
        );
        assert!(MovedPolicy::compile(spec(&[("^a", MoveAction::Warn)])).is_ok());
    }

    #[test]
    fn rule_beats_class_default() {
        let p = policy(spec(&[("^gitlab\\.com/g/p@", MoveAction::Quiet)]));
        assert_eq!(
            p.action(MoveFamily::Git, MoveClass::Exact, "gitlab.com/g/p@1.2.3"),
            (MoveAction::Quiet, "moved_tags.rules[0]".to_string())
        );
        assert_eq!(
            p.action(MoveFamily::Git, MoveClass::Exact, "gitlab.com/g/q@1.2.3"),
            (
                MoveAction::Block,
                "moved_tags.git_exact = block".to_string()
            )
        );
    }

    #[test]
    fn rules_first_match_wins() {
        let p = policy(spec(&[
            ("^docker\\.io/library/alpine:", MoveAction::Quiet),
            ("^docker\\.io/", MoveAction::Block),
        ]));
        assert_eq!(
            p.action(
                MoveFamily::Image,
                MoveClass::Exact,
                "docker.io/library/alpine:3.20.1"
            ),
            (MoveAction::Quiet, "moved_tags.rules[0]".to_string())
        );
        assert_eq!(
            p.action(
                MoveFamily::Image,
                MoveClass::Exact,
                "docker.io/library/debian:12.1.0"
            ),
            (MoveAction::Block, "moved_tags.rules[1]".to_string())
        );
    }

    #[test]
    fn rule_match_is_unanchored_search() {
        let p = policy(spec(&[("library/", MoveAction::Quiet)]));
        assert_eq!(
            p.action(
                MoveFamily::Image,
                MoveClass::Exact,
                "docker.io/library/alpine:3.20"
            ),
            (MoveAction::Quiet, "moved_tags.rules[0]".to_string())
        );
    }

    #[test]
    fn accept_turns_block_into_warn_only() {
        for a in ACTIONS {
            let s = MovedSpec {
                git_exact: a,
                accept: true,
                ..MovedSpec::default()
            };
            let got = policy(s).action(MoveFamily::Git, MoveClass::Exact, "x");
            let want = match a {
                MoveAction::Block => (MoveAction::Warn, "--accept-moved".to_string()),
                _ => (a, format!("moved_tags.git_exact = {}", a.as_str())),
            };
            assert_eq!(got, want, "{a:?}");
        }
    }

    /// The §F.1 oracle, written out over the whole tuple.
    #[allow(clippy::too_many_arguments)]
    fn oracle(
        family: MoveFamily,
        class: MoveClass,
        git_exact: MoveAction,
        image_exact: MoveAction,
        floating: MoveAction,
        accept: bool,
        rule: Option<MoveAction>,
    ) -> (MoveAction, String) {
        let (a, src) = match (rule, class, family) {
            (Some(r), _, _) => (r, "moved_tags.rules[0]".to_string()),
            (None, MoveClass::Floating, _) => (
                floating,
                format!("moved_tags.floating = {}", floating.as_str()),
            ),
            (None, MoveClass::Exact, MoveFamily::Git) => (
                git_exact,
                format!("moved_tags.git_exact = {}", git_exact.as_str()),
            ),
            (None, MoveClass::Exact, MoveFamily::Image) => (
                image_exact,
                format!("moved_tags.image_exact = {}", image_exact.as_str()),
            ),
        };
        match (accept, a) {
            (true, MoveAction::Block) => (MoveAction::Warn, "--accept-moved".to_string()),
            _ => (a, src),
        }
    }

    #[test]
    fn action_matches_oracle() {
        let full = "reg.example/team/app:1.2.3";
        let rules: [Option<MoveAction>; 4] = [
            None,
            Some(MoveAction::Block),
            Some(MoveAction::Warn),
            Some(MoveAction::Quiet),
        ];
        let mut n = 0;
        for family in FAMILIES {
            for class in CLASSES {
                for git_exact in ACTIONS {
                    for image_exact in ACTIONS {
                        for floating in ACTIONS {
                            for accept in [false, true] {
                                for rule in rules {
                                    let mut rs: Vec<(&str, MoveAction)> = Vec::new();
                                    if let Some(a) = rule {
                                        rs.push(("team/app:", a));
                                    }
                                    // a rule that never matches, after it
                                    rs.push(("^never$", MoveAction::Block));
                                    let s = MovedSpec {
                                        git_exact,
                                        image_exact,
                                        floating,
                                        accept,
                                        ..spec(&rs)
                                    };
                                    let got = policy(s).action(family, class, full);
                                    let want = oracle(
                                        family,
                                        class,
                                        git_exact,
                                        image_exact,
                                        floating,
                                        accept,
                                        rule,
                                    );
                                    assert_eq!(
                                        got, want,
                                        "{family:?} {class:?} git={git_exact:?} image={image_exact:?} floating={floating:?} accept={accept} rule={rule:?}"
                                    );
                                    n += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
        assert_eq!(n, 2 * 2 * 27 * 2 * 4);
    }

    #[test]
    fn defaults_are_owner_round_3() {
        assert_eq!(DEFAULT_GIT_EXACT, MoveAction::Block);
        assert_eq!(DEFAULT_IMAGE_EXACT, MoveAction::Warn);
        assert_eq!(DEFAULT_FLOATING, MoveAction::Quiet);
    }
}
