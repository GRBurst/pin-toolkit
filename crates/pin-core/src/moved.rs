//! Moved references (M4b-3, spec §6.10, D80–D82): a pinned reference whose
//! version now resolves to another id. Pure: no I/O.

use crate::keys::name;
use crate::report::Notice;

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

    /// `block` > `warn` > `quiet` (final review L1: which settings lower
    /// the guard).
    pub fn weaker_than(self, other: Self) -> bool {
        let rank = |a: Self| match a {
            Self::Quiet => 0,
            Self::Warn => 1,
            Self::Block => 2,
        };
        rank(self) < rank(other)
    }
}

/// Where the reference's id comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveFamily {
    Git,
    Image,
}

/// `Exact` = a full version (≥ 3 numeric release parts after an optional
/// `v`/`V` or an alphabetic prefix ending in `-`/`_`, any prerelease/suffix:
/// `1.2.3`, `V1.2.3`, `release-1.2.3`); `Floating` = everything else.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveClass {
    Exact,
    Floating,
}

impl MoveClass {
    /// `None` = no tag (an image without one): floating.
    pub fn of(version: Option<&str>) -> Self {
        let full = |s: &str| crate::ver::docker::parse(s).is_some_and(|v| v.release.len() >= 3);
        let Some(v) = version else {
            return Self::Floating;
        };
        // T13 review L3: `V1.2.3` and `release-1.2.3`/`release_1.2.3` name
        // one version too; reading them as floating would re-pin quietly.
        let lower_v = v.strip_prefix('V').map(|rest| format!("v{rest}"));
        let v = lower_v.as_deref().unwrap_or(v);
        let prefixed = v
            .split_once(['-', '_'])
            .filter(|(p, _)| !p.is_empty() && p.bytes().all(|b| b.is_ascii_alphabetic()));
        if full(v) || prefixed.is_some_and(|(_, rest)| full(rest)) {
            Self::Exact
        } else {
            Self::Floating
        }
    }
}

/// Owner round 3 (D80). One constant per default; the toolkit fold,
/// `config show` and the README take them from here.
pub const DEFAULT_GIT_EXACT: MoveAction = MoveAction::Block;
pub const DEFAULT_IMAGE_EXACT: MoveAction = MoveAction::Warn;
pub const DEFAULT_FLOATING: MoveAction = MoveAction::Quiet;

/// The machine-readable start of every moved reason (D80).
pub const MOVED_PREFIX: &str = "tag moved: ";

/// One `moved-tags.rules` entry as configured.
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

impl MovedSpec {
    /// The built-in classes, no rules (production reads its defaults from
    /// the toolkit, PD16).
    #[cfg(any(test, feature = "test-support"))]
    #[doc(hidden)]
    pub fn for_tests() -> Self {
        Self {
            git_exact: DEFAULT_GIT_EXACT,
            image_exact: DEFAULT_IMAGE_EXACT,
            floating: DEFAULT_FLOATING,
            rules: Vec::new(),
            accept: false,
        }
    }
}

/// One moved reference.
pub struct Move<'a> {
    pub family: MoveFamily,
    pub class: MoveClass,
    /// What rules match (§C.7).
    pub full_ref: &'a str,
    /// Shown: the tag/version (`latest` for an untagged image).
    pub version: &'a str,
    pub old: &'a str,
    pub new: &'a str,
}

/// What a moved reference becomes: unresolved (`Block`) or re-pinned with
/// a reason and how it reaches a human.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Block(String),
    Repin { reason: String, notice: Notice },
}

/// The reason of a `regex::Error` on one line (final review N3): its last
/// non-empty line without `error: ` — a syntax error ends in
/// `error: unclosed group` below the pattern and a caret; the size limit is
/// one line.
pub(crate) fn regex_reason(e: &regex::Error) -> String {
    let text = e.to_string();
    let last = text
        .lines()
        .map(str::trim)
        .rev()
        .find(|l| !l.is_empty())
        .unwrap_or("");
    last.strip_prefix("error: ").unwrap_or(last).to_string()
}

/// [`MovedSpec`] with its rules compiled.
#[derive(Debug, Clone)]
pub struct MovedPolicy {
    spec: MovedSpec,
    rules: Vec<regex::Regex>,
}

impl MovedPolicy {
    /// `Err` names the first bad rule (0-based) and the reason:
    /// `rules[{i}].match: invalid regex: {reason}` (the last line of the
    /// regex error, without `error: `; never the pattern, K decision 17).
    pub fn compile(spec: MovedSpec) -> Result<Self, String> {
        let rules = spec
            .rules
            .iter()
            .enumerate()
            .map(|(i, r)| {
                regex::Regex::new(&r.pattern).map_err(|e| {
                    let reason = regex_reason(&e);
                    format!("rules[{i}].match: invalid regex: {reason}")
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self { spec, rules })
    }

    pub fn spec(&self) -> &MovedSpec {
        &self.spec
    }

    /// The action and its source: the first rule whose regex matches
    /// `full_ref` (unanchored search) with its host lowercased
    /// (`rule_subject`, D99), else the (family, class) setting; then
    /// `accept` turns `Block` into `Warn`.
    pub fn action(
        &self,
        family: MoveFamily,
        class: MoveClass,
        full_ref: &str,
    ) -> (MoveAction, String) {
        let subject = rule_subject(full_ref);
        let (a, src) = match self.rules.iter().position(|re| re.is_match(&subject)) {
            Some(i) => (
                self.spec.rules[i].action,
                format!("{}[{i}]", name::MOVED_TAGS_RULES),
            ),
            None => {
                let (key, a) = match (class, family) {
                    (MoveClass::Floating, _) => (name::MOVED_TAGS_FLOATING, self.spec.floating),
                    (MoveClass::Exact, MoveFamily::Git) => {
                        (name::MOVED_TAGS_GIT_EXACT, self.spec.git_exact)
                    }
                    (MoveClass::Exact, MoveFamily::Image) => {
                        (name::MOVED_TAGS_IMAGE_EXACT, self.spec.image_exact)
                    }
                };
                (a, format!("{key} = {}", a.as_str()))
            }
        };
        if self.spec.accept && a == MoveAction::Block {
            (MoveAction::Warn, "--accept-moved".to_string())
        } else {
            (a, src)
        }
    }

    /// `Block` → the unresolved reason; `Warn`/`Quiet` → re-pin with
    /// `; re-pinned ({source})` and the matching notice.
    pub fn verdict(&self, m: &Move<'_>) -> Verdict {
        match self.action(m.family, m.class, m.full_ref) {
            (MoveAction::Block, _) => Verdict::Block(blocked(m)),
            (a, src) => Verdict::Repin {
                reason: format!("{}; re-pinned ({src})", head(m)),
                notice: notice_of(a),
            },
        }
    }

    /// `--update` leaves the moved `m` for tag `to` (D82, final review M1):
    /// a `Block` action blocks the bump too, `Err` with the
    /// [`Verdict::Block`] text (the candidate may be the attacker's as
    /// well: re-pointed, or new with a forged tagger date), so only
    /// `--accept-moved` (block → warn) lets it through; otherwise
    /// `{head}; updated to {to}` and the action's notice.
    pub fn bumped(&self, m: &Move<'_>, to: &str) -> Result<(String, Notice), String> {
        match self.action(m.family, m.class, m.full_ref) {
            (MoveAction::Block, _) => Err(blocked(m)),
            (a, _) => Ok((format!("{}; updated to {to}", head(m)), notice_of(a))),
        }
    }
}

/// The unresolved reason of a blocked move.
/// What rules match (D99): `full_ref` with the host segment (before the
/// first `/`) ASCII-lowercased via [`crate::run::normalise_host`], path and
/// tag as written; without a `/` nothing is a host and nothing changes.
/// So a file's host spelling (`GitLab.com/…`) cannot bypass a rule.
fn rule_subject(full_ref: &str) -> String {
    // N2: a chart's canonical ref starts `oci://`, so its "host" here is
    // `oci:` and the lowercasing is a no-op. That is safe only because
    // `ChartRef::parse` accepts lowercase hosts alone; keep it so.
    match full_ref.split_once('/') {
        Some((host, rest)) => format!("{}/{rest}", crate::run::normalise_host(host)),
        None => full_ref.to_string(),
    }
}

fn blocked(m: &Move<'_>) -> String {
    format!(
        "{} — possible supply-chain attack; verify it, then re-run with --accept-moved",
        head(m)
    )
}

/// `Quiet` stays quiet; everything else is a warning.
fn notice_of(a: MoveAction) -> Notice {
    if a == MoveAction::Quiet {
        Notice::Quiet
    } else {
        Notice::Warn
    }
}

/// `tag moved: {version} was {old}, now {new}` (short ids).
fn head(m: &Move<'_>) -> String {
    format!(
        "{MOVED_PREFIX}{} was {}, now {}",
        m.version,
        short_id(m.old),
        short_id(m.new)
    )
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

    /// T13 review L3: an upper-case `V` and an alphabetic prefix ending in
    /// `-`/`_` before a full version are exact too; short and named tags
    /// stay floating.
    #[test]
    fn class_of_prefixed_versions() {
        let exact = [
            "V1.2.3",
            "V10.0.0-x",
            "release-1.2.3",
            "release_1.2.3",
            "Release-1.2.3",
            "rel-v1.2.3",
            "stable_20.04.1",
        ];
        for v in exact {
            assert_eq!(MoveClass::of(Some(v)), MoveClass::Exact, "{v:?}");
        }
        let floating = [
            "latest",
            "3.20",
            "v1",
            "V1",
            "V1.2",
            "release-1.2",
            "release_v1",
            "release-",
            "-1.2.3",
            "rc1-1.2",
            "feature/1.2.3",
            "release.1.2.3",
        ];
        for v in floating {
            assert_eq!(MoveClass::of(Some(v)), MoveClass::Floating, "{v:?}");
        }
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
            ..MovedSpec::for_tests()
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
            Some("rules[1].match: invalid regex: unclosed group")
        );
        assert!(MovedPolicy::compile(spec(&[("^a", MoveAction::Warn)])).is_ok());
    }

    /// The reason of a `regex::Error` is kept on one line (final review N3):
    /// a pattern over the size limit says so.
    #[test]
    fn compile_names_the_regex_reason() {
        let big = r"\w{1000}{1000}";
        let got = MovedPolicy::compile(spec(&[(big, MoveAction::Warn)])).unwrap_err();
        let want = "rules[0].match: invalid regex: Compiled regex exceeds size limit of ";
        assert!(got.starts_with(want), "{got}");
        assert!(!got.contains('\n'), "{got}");
        let got = MovedPolicy::compile(spec(&[("a\nb[", MoveAction::Warn)])).unwrap_err();
        assert_eq!(
            got,
            "rules[0].match: invalid regex: unclosed character class"
        );
    }

    /// Review H3: every reason names a registry key (`keys::get`), for each
    /// (class, family) default and for a rule hit.
    #[test]
    fn reasons_name_registry_keys() {
        let key_part = |src: &str| -> String {
            let k = src.split(" = ").next().unwrap_or(src);
            k.split('[').next().unwrap_or(k).to_string()
        };
        let mut seen = 0;
        for class in CLASSES {
            for family in FAMILIES {
                let (_, src) =
                    policy(MovedSpec::for_tests()).action(family, class, "h.example/i:1");
                assert!(crate::keys::get(&key_part(&src)).is_some(), "{src}");
                seen += 1;
            }
        }
        let (_, src) = policy(spec(&[("^h", MoveAction::Warn)])).action(
            MoveFamily::Git,
            MoveClass::Exact,
            "h.example/g/p@1",
        );
        assert!(crate::keys::get(&key_part(&src)).is_some(), "{src}");
        assert_eq!(seen, 4);
    }

    #[test]
    fn rule_beats_class_default() {
        let p = policy(spec(&[("^gitlab\\.com/g/p@", MoveAction::Quiet)]));
        assert_eq!(
            p.action(MoveFamily::Git, MoveClass::Exact, "gitlab.com/g/p@1.2.3"),
            (MoveAction::Quiet, "moved-tags.rules[0]".to_string())
        );
        assert_eq!(
            p.action(MoveFamily::Git, MoveClass::Exact, "gitlab.com/g/q@1.2.3"),
            (
                MoveAction::Block,
                "moved-tags.git-exact = block".to_string()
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
            (MoveAction::Quiet, "moved-tags.rules[0]".to_string())
        );
        assert_eq!(
            p.action(
                MoveFamily::Image,
                MoveClass::Exact,
                "docker.io/library/debian:12.1.0"
            ),
            (MoveAction::Block, "moved-tags.rules[1]".to_string())
        );
    }

    /// D99: rules see the host segment ASCII-lowercased (path and tag as
    /// written), so a host's spelling cannot bypass a stricter rule.
    #[test]
    fn rule_matches_the_host_lowercased_only() {
        let p = policy(spec(&[("^gitlab\\.example\\.com/G/p@", MoveAction::Block)]));
        assert_eq!(
            p.action(
                MoveFamily::Git,
                MoveClass::Floating,
                "GitLab.Example.com/G/p@main"
            ),
            (MoveAction::Block, "moved-tags.rules[0]".to_string())
        );
        // the path keeps its case: `g/p` is not `G/p`
        assert_eq!(
            p.action(
                MoveFamily::Git,
                MoveClass::Floating,
                "GitLab.Example.com/g/p@main"
            ),
            (MoveAction::Quiet, "moved-tags.floating = quiet".to_string())
        );
        // no `/`: nothing is a host, nothing is folded
        let p = policy(spec(&[("^alpine:v1$", MoveAction::Block)]));
        assert_eq!(
            p.action(MoveFamily::Image, MoveClass::Floating, "alpine:V1")
                .0,
            MoveAction::Quiet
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
            (MoveAction::Quiet, "moved-tags.rules[0]".to_string())
        );
    }

    #[test]
    fn accept_turns_block_into_warn_only() {
        for a in ACTIONS {
            let s = MovedSpec {
                git_exact: a,
                accept: true,
                ..MovedSpec::for_tests()
            };
            let got = policy(s).action(MoveFamily::Git, MoveClass::Exact, "x");
            let want = match a {
                MoveAction::Block => (MoveAction::Warn, "--accept-moved".to_string()),
                _ => (a, format!("moved-tags.git-exact = {}", a.as_str())),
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
            (Some(r), _, _) => (r, "moved-tags.rules[0]".to_string()),
            (None, MoveClass::Floating, _) => (
                floating,
                format!("moved-tags.floating = {}", floating.as_str()),
            ),
            (None, MoveClass::Exact, MoveFamily::Git) => (
                git_exact,
                format!("moved-tags.git-exact = {}", git_exact.as_str()),
            ),
            (None, MoveClass::Exact, MoveFamily::Image) => (
                image_exact,
                format!("moved-tags.image-exact = {}", image_exact.as_str()),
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

    const SHA0: &str = "e3262fdd0914fa823210cdb79a8c421e2cef79d8";
    const SHA1: &str = "a49a65de7a437b6bf1207149647dde9db03b9fb9";
    const D1: &str = "sha256:988c95f2377935efcf4f4e2a8b2a5ed2ae7c40dcbc0a2b1ea0f3dbe76d1c8e1e";

    fn git(class: MoveClass, full_ref: &str) -> Move<'_> {
        Move {
            family: MoveFamily::Git,
            class,
            full_ref,
            version: "1.1.0",
            old: SHA0,
            new: SHA1,
        }
    }

    #[test]
    fn verdict_texts() {
        let z = format!("sha256:{}", "0".repeat(64));
        let head = "tag moved: 1.1.0 was e3262fdd0914, now a49a65de7a43";
        let m = git(MoveClass::Exact, "gitlab.com/g/p/c@1.1.0");
        let def = MovedPolicy::compile(MovedSpec::for_tests()).unwrap();
        assert_eq!(
            def.verdict(&m),
            Verdict::Block(format!(
                "{head} — possible supply-chain attack; verify it, then re-run with --accept-moved"
            ))
        );
        let warn = policy(MovedSpec {
            git_exact: MoveAction::Warn,
            ..MovedSpec::for_tests()
        });
        assert_eq!(
            warn.verdict(&m),
            Verdict::Repin {
                reason: format!("{head}; re-pinned (moved-tags.git-exact = warn)"),
                notice: Notice::Warn
            }
        );
        let accept = policy(MovedSpec {
            accept: true,
            ..MovedSpec::for_tests()
        });
        assert_eq!(
            accept.verdict(&m),
            Verdict::Repin {
                reason: format!("{head}; re-pinned (--accept-moved)"),
                notice: Notice::Warn
            }
        );
        let rule = policy(spec(&[("^gitlab\\.com/g/p/", MoveAction::Quiet)]));
        assert_eq!(
            rule.verdict(&m),
            Verdict::Repin {
                reason: format!("{head}; re-pinned (moved-tags.rules[0])"),
                notice: Notice::Quiet
            }
        );
        let image = |class, version| Move {
            family: MoveFamily::Image,
            class,
            full_ref: "docker.io/library/alpine:x",
            version,
            old: &z,
            new: D1,
        };
        assert_eq!(
            def.verdict(&image(MoveClass::Exact, "3.20.1")),
            Verdict::Repin {
                reason: "tag moved: 3.20.1 was sha256:000000000000, now sha256:988c95f23779; re-pinned (moved-tags.image-exact = warn)".into(),
                notice: Notice::Warn
            }
        );
        assert_eq!(
            def.verdict(&image(MoveClass::Floating, "3.20")),
            Verdict::Repin {
                reason: "tag moved: 3.20 was sha256:000000000000, now sha256:988c95f23779; re-pinned (moved-tags.floating = quiet)".into(),
                notice: Notice::Quiet
            }
        );
        // Final review M1: a blocked move blocks the bump too (the same
        // text); `--accept-moved` lets it through with a warning.
        assert_eq!(
            def.bumped(&m, "1.2.0"),
            Err(format!(
                "{head} — possible supply-chain attack; verify it, then re-run with --accept-moved"
            ))
        );
        assert_eq!(
            accept.bumped(&m, "1.2.0"),
            Ok((
                "tag moved: 1.1.0 was e3262fdd0914, now a49a65de7a43; updated to 1.2.0".into(),
                Notice::Warn
            ))
        );
    }

    /// Every policy of the T2 space with a rule that matches `MATCHED`.
    const MATCHED: &str = "reg.example/team/app:1.2.3";
    fn policy_space() -> Vec<MovedPolicy> {
        let mut out = Vec::new();
        for git_exact in ACTIONS {
            for image_exact in ACTIONS {
                for floating in ACTIONS {
                    for accept in [false, true] {
                        for rule in [
                            None,
                            Some(MoveAction::Block),
                            Some(MoveAction::Warn),
                            Some(MoveAction::Quiet),
                        ] {
                            let rs: Vec<(&str, MoveAction)> =
                                rule.map(|a| ("team/app:", a)).into_iter().collect();
                            out.push(policy(MovedSpec {
                                git_exact,
                                image_exact,
                                floating,
                                accept,
                                ..spec(&rs)
                            }));
                        }
                    }
                }
            }
        }
        out
    }

    #[test]
    fn verdict_kind_follows_action() {
        for p in policy_space() {
            for family in FAMILIES {
                for class in CLASSES {
                    let m = Move {
                        family,
                        class,
                        full_ref: MATCHED,
                        version: "1.2.3",
                        old: SHA0,
                        new: SHA1,
                    };
                    let (a, _) = p.action(family, class, MATCHED);
                    let v = p.verdict(&m);
                    let ctx = format!("{:?} {family:?} {class:?} -> {a:?}: {v:?}", p.spec());
                    let reason = match (&v, a) {
                        (Verdict::Block(r), MoveAction::Block) => r,
                        (
                            Verdict::Repin {
                                reason,
                                notice: Notice::Warn,
                            },
                            MoveAction::Warn,
                        ) => reason,
                        (
                            Verdict::Repin {
                                reason,
                                notice: Notice::Quiet,
                            },
                            MoveAction::Quiet,
                        ) => reason,
                        _ => panic!("verdict kind does not follow the action: {ctx}"),
                    };
                    assert!(reason.starts_with(MOVED_PREFIX), "{ctx}");
                }
            }
        }
    }

    /// Final review M1 (orchestrator, D82): the bump blocks iff the action
    /// is `Block`, with the verdict's text; otherwise it carries the move
    /// with the action's notice.
    #[test]
    fn bumped_blocks_iff_action_blocks() {
        for p in policy_space() {
            for family in FAMILIES {
                for class in CLASSES {
                    let m = Move {
                        family,
                        class,
                        full_ref: MATCHED,
                        version: "1.1.0",
                        old: SHA0,
                        new: SHA1,
                    };
                    let (a, _) = p.action(family, class, MATCHED);
                    let ctx = format!("{:?} {family:?} {class:?} -> {a:?}", p.spec());
                    let head = "tag moved: 1.1.0 was e3262fdd0914, now a49a65de7a43";
                    let want = match a {
                        MoveAction::Block => Err(format!(
                            "{head} — possible supply-chain attack; verify it, then re-run with --accept-moved"
                        )),
                        MoveAction::Warn => Ok((format!("{head}; updated to 1.2.0"), Notice::Warn)),
                        MoveAction::Quiet => {
                            Ok((format!("{head}; updated to 1.2.0"), Notice::Quiet))
                        }
                    };
                    assert_eq!(p.bumped(&m, "1.2.0"), want, "{ctx}");
                    if let (Err(b), Verdict::Block(v)) = (&want, p.verdict(&m)) {
                        assert_eq!(*b, v, "the bump's block is the verdict's: {ctx}");
                    }
                }
            }
        }
    }

    /// Final review L1: block > warn > quiet; nothing is weaker than itself.
    #[test]
    fn weaker_than_orders_block_warn_quiet() {
        use MoveAction::{Block, Quiet, Warn};
        let weaker = [(Warn, Block), (Quiet, Block), (Quiet, Warn)];
        for a in ACTIONS {
            for b in ACTIONS {
                assert_eq!(a.weaker_than(b), weaker.contains(&(a, b)), "{a:?} < {b:?}");
            }
        }
    }

    #[test]
    fn defaults_are_owner_round_3() {
        assert_eq!(DEFAULT_GIT_EXACT, MoveAction::Block);
        assert_eq!(DEFAULT_IMAGE_EXACT, MoveAction::Warn);
        assert_eq!(DEFAULT_FLOATING, MoveAction::Quiet);
    }
}
