//! The rule engine (P §8.4, §8.5): base settings, rules sorted by
//! precedence (closest layer first, then specificity, D187) and the trust
//! inputs `whose` is judged by. Pure: `whose` is computed by `Ctx` (D194).

use std::sync::Arc;

use super::anyway::{AnywayCase, AnywaySettings};
use super::{BaseSettings, Decision, Rule, Style, Subject, Trust, Where, Whose};

/// One project's pinning policy.
#[derive(Debug, Clone)]
pub struct Policy {
    base: BaseSettings,
    rules: Vec<Rule>,
    trust: Arc<Trust>,
    /// `[pin.resolve-anyway]` (V §5.9); every case off by default.
    anyway: AnywaySettings,
    /// `send-followed-text` (D448): followed text may go to registries
    /// that are not trusted; off by default.
    send_followed_text: bool,
}

impl Policy {
    /// `rules` in any order: sorted (stably) by their precedence key.
    pub fn new(base: BaseSettings, mut rules: Vec<Rule>, trust: Arc<Trust>) -> Self {
        rules.sort_by_key(|r| r.key);
        Self {
            base,
            rules,
            trust,
            anyway: AnywaySettings::default(),
            send_followed_text: false,
        }
    }

    /// This policy with `send-followed-text` set to `on` (D448).
    pub fn with_send_followed_text(mut self, on: bool) -> Self {
        self.send_followed_text = on;
        self
    }

    /// `send-followed-text` (D448).
    pub fn send_followed_text(&self) -> bool {
        self.send_followed_text
    }

    /// This policy with the resolve-anyway settings `a`.
    pub fn with_anyway(mut self, a: AnywaySettings) -> Self {
        self.anyway = a;
        self
    }

    /// `case` may pin the uses of variable `name` at their use sites.
    pub fn anyway(&self, case: AnywayCase, name: &str) -> bool {
        self.anyway.enabled(case, name)
    }

    /// `case` is on for some name: its key is `true` or it has a regex.
    pub fn anyway_any(&self, case: AnywayCase) -> bool {
        let (all, re) = self.anyway.setting(case);
        all || !re.is_empty()
    }

    /// `case` is on for every name: its key is `true` (the blanket key;
    /// D615: only it enables a use that reads no name).
    pub fn anyway_all(&self, case: AnywayCase) -> bool {
        self.anyway.setting(case).0
    }

    pub fn base(&self) -> &BaseSettings {
        &self.base
    }

    /// In precedence order: a later rule overrides an earlier one.
    pub fn rules(&self) -> &[Rule] {
        &self.rules
    }

    pub fn trust(&self) -> &Trust {
        &self.trust
    }

    /// A rule with a `whose` selector may apply to `plugin:kind`, so its
    /// decisions need the reference's `whose`.
    pub fn needs_whose(&self, plugin: &str, kind: &str) -> bool {
        self.rules.iter().any(|r| {
            r.whose.is_some()
                && r.what.as_ref().is_none_or(|w| {
                    w.plugin == plugin && w.kind.as_deref().is_none_or(|k| k == kind)
                })
        })
    }

    /// The base, then every matching rule in precedence order; the label is
    /// the one of the last rule that set `style`.
    pub fn decide(&self, s: &Subject) -> Decision {
        let mut d = Decision {
            style: self.base.style,
            update: self.base.update.clone(),
            rule: "defaults".to_string(),
        };
        for r in self.rules.iter().filter(|r| r.matches(s)) {
            r.set.apply(&mut d.update);
            if let Some(style) = r.set.style {
                d.style = style;
                d.rule.clone_from(&r.label);
            }
        }
        d
    }

    /// `plugin:kind` is off wherever and whosever it is: the kind need not
    /// be scanned.
    pub fn kind_off(&self, plugin: &str, kind: &str) -> bool {
        Where::ALL.into_iter().all(|where_| {
            [Whose::Own, Whose::ThirdParty].into_iter().all(|whose| {
                let s = Subject {
                    plugin,
                    kind,
                    where_,
                    whose: Some(whose),
                };
                self.decide(&s).style == Style::Off
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::policy::{Settings, What};
    use crate::run::UpdatePolicy;

    fn rule(
        key: (u16, u8, u8, u16),
        what: Option<&str>,
        where_: Option<Where>,
        whose: Option<Whose>,
        set: Settings,
        label: &str,
    ) -> Rule {
        Rule {
            what: what.map(|w| What::parse(w).expect("test what parses")),
            where_,
            whose,
            set,
            key,
            label: label.into(),
        }
    }

    fn style(s: Style) -> Settings {
        Settings {
            style: Some(s),
            ..Settings::NONE
        }
    }

    fn update(on: bool) -> Settings {
        Settings {
            update: Some(on),
            ..Settings::NONE
        }
    }

    fn base() -> BaseSettings {
        BaseSettings {
            style: Style::Digest,
            update: UpdatePolicy::for_tests(),
        }
    }

    fn policy(rules: Vec<Rule>) -> Policy {
        Policy::new(base(), rules, Arc::default())
    }

    /// `Policy::anyway` is its settings' `enabled`; off without them.
    #[test]
    fn policy_anyway_delegates() {
        let mut spec = [(false, ""); 5];
        spec[AnywayCase::OtherReaders as usize] = (false, "TAG");
        let p = policy(vec![]).with_anyway(AnywaySettings::new(spec).unwrap());
        assert!(p.anyway(AnywayCase::OtherReaders, "TAG"));
        assert!(!p.anyway(AnywayCase::OtherReaders, "TAGS"));
        assert!(!p.anyway(AnywayCase::DifferentArtifacts, "TAG"));
        assert!(!policy(vec![]).anyway(AnywayCase::OtherReaders, "TAG"));
    }

    /// `anyway_any`: the key `true` or a regex set; off without settings.
    #[test]
    fn policy_anyway_any_is_key_or_regex() {
        let on = |all: bool, re: &str| {
            let mut spec = [(false, ""); 5];
            spec[AnywayCase::UnseenInclude as usize] = (all, re);
            policy(vec![]).with_anyway(AnywaySettings::new(spec).unwrap())
        };
        assert!(on(true, "").anyway_any(AnywayCase::UnseenInclude));
        assert!(on(false, "X").anyway_any(AnywayCase::UnseenInclude));
        assert!(!on(false, "").anyway_any(AnywayCase::UnseenInclude));
        assert!(!on(true, "").anyway_any(AnywayCase::FollowedDefinition));
        assert!(!policy(vec![]).anyway_any(AnywayCase::UnseenInclude));
    }

    fn subject<'a>(plugin: &'a str, kind: &'a str, whose: Option<Whose>) -> Subject<'a> {
        Subject {
            plugin,
            kind,
            where_: Where::Literal,
            whose,
        }
    }

    const THIRD: Option<Whose> = Some(Whose::ThirdParty);
    const OWN: Option<Whose> = Some(Whose::Own);

    /// PT-C5 adapted (no group, no `version`).
    #[test]
    fn closest_layer_then_specificity() {
        let repo_rule = rule(
            (1, 1, 0, 0),
            None,
            None,
            THIRD,
            style(Style::Off),
            "pin.rules[0] in repo",
        );
        let repo_base = rule(
            (1, 0, 0, 0),
            None,
            None,
            None,
            style(Style::Digest),
            "pin in repo",
        );
        let p = policy(vec![repo_rule.clone(), repo_base.clone()]);
        let d = p.decide(&subject("gitlab-ci", "image", THIRD));
        assert_eq!(
            (d.style, d.rule.as_str()),
            (Style::Off, "pin.rules[0] in repo")
        );
        let d = p.decide(&subject("gitlab-ci", "image", OWN));
        assert_eq!((d.style, d.rule.as_str()), (Style::Digest, "pin in repo"));

        let cli = rule(
            (3, 0, 0, 0),
            None,
            None,
            None,
            style(Style::Digest),
            "--pin digest",
        );
        let p = policy(vec![repo_rule, repo_base, cli]);
        let d = p.decide(&subject("gitlab-ci", "image", THIRD));
        assert_eq!((d.style, d.rule.as_str()), (Style::Digest, "--pin digest"));

        let two = rule(
            (1, 2, 0, 0),
            Some("gitlab-ci"),
            None,
            THIRD,
            style(Style::Digest),
            "two",
        );
        let one = rule((1, 1, 0, 1), None, None, THIRD, style(Style::Off), "one");
        let d = policy(vec![two, one]).decide(&subject("gitlab-ci", "image", THIRD));
        assert_eq!(d.rule, "two", "n=2 beats n=1 regardless of index");

        let kind = rule(
            (1, 1, 1, 0),
            Some("gitlab-ci:image"),
            None,
            None,
            style(Style::Off),
            "kind",
        );
        let plugin = rule(
            (1, 1, 0, 1),
            Some("gitlab-ci"),
            None,
            None,
            style(Style::Digest),
            "plugin",
        );
        let d = policy(vec![kind, plugin]).decide(&subject("gitlab-ci", "image", None));
        assert_eq!(d.rule, "kind", "k=1 beats k=0 at equal n");
    }

    /// PT-C6 core.
    #[test]
    fn cli_beats_files() {
        let repo = rule(
            (1, 1, 0, 0),
            None,
            None,
            OWN,
            update(false),
            "pin.rules[0] in repo",
        );
        let cli = rule((3, 0, 0, 0), None, None, None, update(true), "--update");
        let p = policy(vec![repo, cli]);
        assert!(p.decide(&subject("gitlab-ci", "image", OWN)).update.enabled);
    }

    #[test]
    fn decision_rule_label() {
        let d = policy(Vec::new()).decide(&subject("helm", "values-image", None));
        assert_eq!((d.style, d.rule.as_str()), (Style::Digest, "defaults"));

        let only_update = rule((1, 0, 0, 0), None, None, None, update(true), "pin in repo");
        let d = policy(vec![only_update]).decide(&subject("helm", "values-image", None));
        assert!(d.update.enabled);
        assert_eq!(
            d.rule, "defaults",
            "a rule setting only update leaves the label"
        );
    }

    #[test]
    fn settings_apply_overrides_each_set_field() {
        let mut u = UpdatePolicy::for_tests();
        Settings::NONE.apply(&mut u);
        assert_eq!(u, UpdatePolicy::for_tests());
        let all = Settings {
            style: Some(Style::Off),
            update: Some(true),
            update_major: Some(true),
            min_age_days: Some(7),
            release_age_unknown: Some(crate::run::AgePolicy::Block),
            release_age_releases: Some(false),
            release_age_undated: Some(crate::run::Undated::CommitDate),
        };
        all.apply(&mut u);
        assert_eq!(
            u,
            UpdatePolicy {
                enabled: true,
                allow_major: true,
                min_age_days: 7,
                unknown_age: crate::run::AgePolicy::Block,
                releases: false,
                undated: crate::run::Undated::CommitDate,
            }
        );
    }

    #[test]
    fn kind_off_needs_every_cell() {
        let off = rule(
            (1, 1, 1, 0),
            Some("gitlab-ci:include"),
            None,
            None,
            style(Style::Off),
            "r",
        );
        let p = policy(vec![off.clone()]);
        assert!(p.kind_off("gitlab-ci", "include"));
        assert!(!p.kind_off("gitlab-ci", "image"));

        let third_only = Rule {
            whose: THIRD,
            key: (1, 2, 1, 0),
            ..off
        };
        assert!(!policy(vec![third_only]).kind_off("gitlab-ci", "include"));

        let all_off = Policy::new(
            BaseSettings {
                style: Style::Off,
                ..base()
            },
            Vec::new(),
            Arc::default(),
        );
        for (p, k) in [
            ("gitlab-ci", "include"),
            ("gitlab-ci", "image"),
            ("helm", "values-image"),
        ] {
            assert!(all_off.kind_off(p, k), "{p}:{k}");
        }
    }

    #[test]
    fn needs_whose_scoped() {
        let own_helm = rule((1, 2, 0, 0), Some("helm"), None, OWN, update(true), "r");
        let p = policy(vec![own_helm]);
        assert!(p.needs_whose("helm", "values-image"));
        assert!(!p.needs_whose("gitlab-ci", "image"));

        let any = rule((1, 1, 0, 0), None, None, THIRD, style(Style::Off), "r");
        assert!(policy(vec![any]).needs_whose("gitlab-ci", "image"));

        let kind = rule(
            (1, 2, 1, 0),
            Some("gitlab-ci:include"),
            None,
            OWN,
            update(true),
            "r",
        );
        let p = policy(vec![kind]);
        assert!(p.needs_whose("gitlab-ci", "include"));
        assert!(!p.needs_whose("gitlab-ci", "image"));

        let no_whose = rule(
            (1, 1, 0, 0),
            Some("helm"),
            None,
            None,
            style(Style::Off),
            "r",
        );
        assert!(!policy(vec![no_whose]).needs_whose("helm", "values-image"));
    }

    /// Rules with distinct keys decide the same in any input order.
    #[test]
    fn decide_is_order_invariant() {
        let rules = vec![
            rule(
                (0, 0, 0, 0),
                None,
                None,
                None,
                update(false),
                "defaults rule",
            ),
            rule(
                (1, 0, 0, 0),
                None,
                None,
                None,
                style(Style::Digest),
                "pin in repo",
            ),
            rule(
                (1, 1, 0, 0),
                None,
                None,
                THIRD,
                style(Style::Off),
                "pin.rules[0] in repo",
            ),
            rule(
                (1, 1, 1, 1),
                Some("gitlab-ci:include"),
                None,
                None,
                update(true),
                "pin.rules[1] in repo",
            ),
            rule(
                (1, 2, 0, 2),
                Some("helm"),
                Some(Where::Variable),
                None,
                style(Style::Off),
                "pin.rules[2] in repo",
            ),
            rule(
                (2, 1, 0, 0),
                None,
                Some(Where::Literal),
                None,
                style(Style::Digest),
                "pin.rules[3] in env",
            ),
            rule(
                (3, 1, 0, 0),
                None,
                None,
                OWN,
                style(Style::Off),
                "--pin own=off",
            ),
            rule(
                (3, 2, 1, 1),
                Some("gitlab-ci:image"),
                None,
                THIRD,
                update(true),
                "--update",
            ),
        ];
        let reference = policy(rules.clone());
        let mut orders = vec![rules.iter().rev().cloned().collect::<Vec<_>>()];
        for shift in 1..rules.len() {
            let mut r = rules.clone();
            r.rotate_left(shift);
            orders.push(r);
        }
        let mut seed = 0x2545_f491_u32;
        for _ in 0..20 {
            let mut r = rules.clone();
            for i in (1..r.len()).rev() {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                r.swap(i, (seed >> 16) as usize % (i + 1));
            }
            orders.push(r);
        }
        let whoses = [None, OWN, THIRD];
        for order in orders {
            let p = policy(order);
            for plugin in ["gitlab-ci", "helm"] {
                for kind in ["image", "include"] {
                    for where_ in Where::ALL {
                        for whose in whoses {
                            let s = Subject {
                                plugin,
                                kind,
                                where_,
                                whose,
                            };
                            assert_eq!(p.decide(&s), reference.decide(&s), "{s:?}");
                        }
                    }
                }
            }
        }
    }
}
