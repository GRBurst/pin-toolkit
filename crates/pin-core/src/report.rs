//! Result records and report rendering (human + JSON).

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::diag::Diagnostic;
use crate::term::escape;

/// Outcome of one reference. Serialises lowercase (`"pinned"`, …).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Pinned,
    Ok,
    Updated,
    Skipped,
    Unresolved,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Pinned => "pinned",
            Status::Ok => "ok",
            Status::Updated => "updated",
            Status::Skipped => "skipped",
            Status::Unresolved => "unresolved",
        }
    }
}

impl std::fmt::Display for Status {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// How a row's reason reaches a human (M4b-3): `Plain` in the row; `Warn`
/// in the row and as a stderr warning; `Quiet` JSON only, and a `-v` note.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Notice {
    #[default]
    Plain,
    Warn,
    Quiet,
}

/// One report row: one discovered reference and what happened to it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Row {
    /// Plugin that found the reference.
    pub plugin: &'static str,
    /// Reference kind within the plugin.
    pub kind: &'static str,
    /// As displayed: as passed for an explicit file, else relative to the
    /// cwd.
    pub file: String,
    /// 1-based.
    pub line: usize,
    pub reference: String,
    pub old: String,
    pub new: Option<String>,
    pub status: Status,
    /// Present for skipped/unresolved; also moved-tag notices on
    /// pinned/updated rows (M4b-3).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<Cow<'static, str>>,
    /// The skip's class (VD56, P §10.4); set with `reason` on skipped and
    /// unresolved rows only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason_class: Option<ReasonClass>,
    /// The variable keys of V §8 at the row's top level (D356); `None`
    /// on every row until the pass groups uses (V1d-2).
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    pub var: Option<VarKeys>,
    /// How `reason` reaches a human (not in JSON): `Quiet` hides it in
    /// [`Report::render_human`].
    #[serde(skip)]
    pub notice: Notice,
    /// The finding's follow-up note; collected into [`Report::follow_ups`].
    #[serde(skip)]
    pub follow_up: Option<String>,
}

/// One use of a group's variable (V §8): file as displayed, 1-based line,
/// and whether that file is a followed one (D466; in the JSON only when
/// `true`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UseAt {
    pub file: String,
    pub line: usize,
    #[serde(skip_serializing_if = "is_false")]
    pub external: bool,
}

impl UseAt {
    /// The use at `line` (1-based) of file `id`, displayed as `file`.
    pub fn new(file: String, line: usize, id: crate::origin::FileId) -> Self {
        Self {
            file,
            line,
            external: id.is_external(),
        }
    }
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// The keys a row of a variable group or a resolve-anyway pin adds
/// (V §8, V §5.9; D354, D356); absent or empty keys are omitted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VarKeys {
    /// The group's variable; `None` on use-site rows (V §8), e.g. a
    /// resolve-anyway pin (V §5.9).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variable: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub uses: Vec<UseAt>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub resolved_anyway: Vec<&'static str>,
    /// The variable names a resolve-anyway pin read, without `$`, sorted
    /// (the human suffix, V §5.9); never serialised.
    #[serde(skip)]
    pub names: Vec<String>,
}

/// A variable not resolved for a use that was not looked up (VD68, A3):
/// printed as a note at verbose, never serialised.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct VarNote {
    /// As displayed.
    pub file: String,
    /// 1-based.
    pub line: usize,
    /// Without `$`.
    pub name: String,
    /// The use's row reason, verbatim.
    pub reason: String,
}

/// A per-file failure (read, parse, write): the file is not processed, the
/// run goes on (spec §6.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ErrorEntry {
    /// As displayed (relative to the cwd, or as passed).
    pub file: String,
    /// 1-based, when the failure has a line (parse errors).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
    pub message: String,
}

/// One plugin's part of the report.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct PluginReport {
    pub summary: Summary,
    pub errors: Vec<ErrorEntry>,
}

/// The report of one run: JSON schema v1 (spec §6.4, D15), fields in
/// this order.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Report {
    /// [`Report::SCHEMA_VERSION`].
    pub schema_version: u32,
    pub results: Vec<Row>,
    pub summary: Summary,
    pub plugins: BTreeMap<String, PluginReport>,
    pub follow_ups: Vec<String>,
    /// The settled warnings (P §10.4, D220, D237); `None` (not serialised)
    /// unless the toolkit sets it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warnings: Option<Vec<Diagnostic>>,
    /// Definitions pinned in files reached only from orphan roots (VD61):
    /// `(file, line)`; filled by V1d, never serialised.
    #[serde(skip)]
    pub orphans: Vec<(String, usize)>,
    /// The A3 notes (VD68): variables not resolved for uses that were not
    /// looked up; filled by the pass, never serialised.
    #[serde(skip)]
    pub var_notes: Vec<VarNote>,
    /// Plugins that had at least one routed file (review-2 L7): the
    /// human per-plugin summary lines appear when more than one ran. An
    /// entry in `plugins` holding only errors recorded outside the run
    /// (routing conflicts, walk errors) is not in here. Never serialised.
    #[serde(skip)]
    pub ran: BTreeSet<String>,
    /// The reported projects (P §5.6, D167), serialised last; `None` (not
    /// serialised) unless the front end sets it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub projects: Option<Vec<ProjectReport>>,
}

/// One project of a run (P §5.6), fields in this order.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProjectReport {
    /// Display of the project root, relative to the cwd (P §5.5).
    pub root: String,
    /// The group config files that applied (empty until group configs).
    pub group_files: Vec<String>,
    /// The repository config file read or failed; `null` when none.
    pub repo_file: Option<String>,
    pub summary: Summary,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Summary {
    pub pinned: usize,
    pub ok: usize,
    pub updated: usize,
    pub skipped: usize,
    pub unresolved: usize,
}

impl Summary {
    fn count(&mut self, status: Status) {
        match status {
            Status::Pinned => self.pinned += 1,
            Status::Ok => self.ok += 1,
            Status::Updated => self.updated += 1,
            Status::Skipped => self.skipped += 1,
            Status::Unresolved => self.unresolved += 1,
        }
    }
}

impl Report {
    pub const SCHEMA_VERSION: u32 = 1;

    /// Build a report, filling the summaries from the results (plugin
    /// entries derived from the rows' plugin ids, no errors).
    pub fn new(results: Vec<Row>) -> Self {
        Self::assemble(results, &[], vec![])
    }

    /// Build a report: the total summary and one entry per plugin in `ran`
    /// (plugins with at least one routed file, an entry even without rows)
    /// or with a row or an error; per-plugin summaries partition the total.
    /// [`Report::ran`] = `ran` plus the plugins of the rows.
    /// Follow-ups: the rows' `follow_up`, deduplicated, first seen first.
    pub fn assemble(
        results: Vec<Row>,
        ran: &[&'static str],
        errors: Vec<(&'static str, ErrorEntry)>,
    ) -> Self {
        let mut summary = Summary::default();
        let mut plugins: BTreeMap<String, PluginReport> = ran
            .iter()
            .map(|p| (p.to_string(), PluginReport::default()))
            .collect();
        let mut ran_set: BTreeSet<String> = ran.iter().map(|p| p.to_string()).collect();
        let mut follow_ups: Vec<String> = Vec::new();
        for r in &results {
            ran_set.insert(r.plugin.to_string());
            summary.count(r.status);
            plugins
                .entry(r.plugin.to_string())
                .or_default()
                .summary
                .count(r.status);
            if let Some(f) = &r.follow_up
                && !follow_ups.contains(f)
            {
                follow_ups.push(f.clone());
            }
        }
        for (p, e) in errors {
            plugins.entry(p.to_string()).or_default().errors.push(e);
        }
        Self {
            schema_version: Self::SCHEMA_VERSION,
            results,
            summary,
            plugins,
            follow_ups,
            warnings: None,
            orphans: Vec::new(),
            var_notes: Vec::new(),
            ran: ran_set,
            projects: None,
        }
    }

    /// Merge `other` (one project's run) into this report (D170): rows
    /// appended, then stable-sorted by `file` (a file's rows keep their
    /// order); `ran` and the plugin entries united, plugin errors appended;
    /// the summaries and follow-ups recomputed from the rows, as
    /// [`Report::assemble`] computes them.
    pub fn absorb(&mut self, other: Report) {
        self.results.extend(other.results);
        self.results.sort_by(|a, b| a.file.cmp(&b.file));
        self.ran.extend(other.ran);
        self.orphans.extend(other.orphans);
        self.var_notes.extend(other.var_notes);
        for (id, p) in other.plugins {
            self.plugins.entry(id).or_default().errors.extend(p.errors);
        }
        self.summary = Summary::default();
        self.follow_ups.clear();
        for p in self.plugins.values_mut() {
            p.summary = Summary::default();
        }
        for r in &self.results {
            self.summary.count(r.status);
            let plugin = self.plugins.entry(r.plugin.to_string()).or_default();
            plugin.summary.count(r.status);
            if let Some(f) = &r.follow_up
                && !self.follow_ups.contains(f)
            {
                self.follow_ups.push(f.clone());
            }
        }
    }

    /// Exit code (spec §6.5, P-exit without fatal errors): 2 if any file
    /// error; else 1 if anything is unresolved, or with `check` if anything
    /// would be pinned or updated; else 0.
    pub fn exit_code(&self, check: bool) -> u8 {
        if self.plugins.values().any(|p| !p.errors.is_empty()) {
            2
        } else if self.summary.unresolved > 0
            || (check && self.summary.pinned + self.summary.updated > 0)
        {
            1
        } else {
            0
        }
    }

    /// Human report (T-D21, spec §6.4): one line per result, the total
    /// summary line, then one `{plugin}: …` summary line per plugin when
    /// more than one plugin ran ([`Report::ran`]), then one
    /// `project {root}: …` line per project when more than one is reported
    /// ([`Report::projects`], PD7), then the follow-ups:
    /// `{file}:{line}  {plugin}:{kind}  {status}{ (reason)}  {old} -> {new or "-"}  # {reference}{  ($NAME used at …)}`
    /// (the suffix of a variable group's row, V §8: at most three sites)
    /// (a [`Notice::Quiet`] reason is left out: JSON only)
    /// `pinned: {n}, ok: {n}, updated: {n}, skipped: {n}, unresolved: {n}`
    /// `{plugin}: pinned: {n}, …`
    /// `project {root}: pinned: {n}, …`
    /// `follow-up: {text}`
    ///
    /// Values from the repository or a server (file, reference, old, new,
    /// reason, follow-up) are [`escape`]d: no raw control or bidi
    /// character reaches the terminal (review M5 P1).
    pub fn render_human(&self) -> String {
        self.render_human_rows(|_| true)
    }

    /// [`Report::render_human`] with only the rows `keep` accepts (PD27,
    /// D224): the summary and every line after the rows are unchanged, so
    /// the totals keep counting every row.
    pub fn render_human_rows(&self, keep: impl Fn(&Row) -> bool) -> String {
        let mut out = String::new();
        for r in self.results.iter().filter(|r| keep(r)) {
            let status = match (&r.reason, r.notice) {
                (Some(reason), n) if n != Notice::Quiet => {
                    format!("{} ({})", r.status, escape(reason))
                }
                _ => r.status.to_string(),
            };
            let new = r.new.as_deref().unwrap_or("-");
            let used = r.var.as_ref().and_then(suffix).unwrap_or_default();
            out.push_str(&format!(
                "{}:{}  {}:{}  {}  {} -> {}  # {}{}\n",
                escape(&r.file),
                r.line,
                r.plugin,
                r.kind,
                status,
                escape(&r.old),
                escape(new),
                escape(&r.reference),
                used
            ));
        }
        out.push_str(&summary_line(&self.summary));
        if self.ran.len() > 1 {
            for id in &self.ran {
                let s = self.plugins.get(id).map(|p| &p.summary);
                out.push_str(&format!(
                    "{id}: {}",
                    summary_line(s.unwrap_or(&Summary::default()))
                ));
            }
        }
        if let Some(projects) = &self.projects
            && projects.len() > 1
        {
            for p in projects {
                let line = summary_line(&p.summary);
                out.push_str(&format!("project {}: {line}", escape(&p.root)));
            }
        }
        for f in &self.follow_ups {
            out.push_str(&format!("follow-up: {}\n", escape(f)));
        }
        out
    }

    /// `serde_json::to_string_pretty` of the report.
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("Report serializes to JSON")
    }
}

/// The human suffix of a variable group's row (V §8, VD30; D402):
/// `  ($NAME used at {file}:{line}[, …])`, at most three sites, then
/// `, … +{n} more`. `None` without a variable or without use sites. The
/// name and the files are repository text: [`escape`]d. A resolve-anyway
/// row lists the names it read, capped the same way (T18e).
fn suffix(v: &VarKeys) -> Option<String> {
    const SHOWN: usize = 3;
    if !v.resolved_anyway.is_empty() {
        let name = |n: &String| format!("${}", escape(n));
        let mut names: Vec<String> = v.names.iter().take(SHOWN).map(name).collect();
        if v.names.len() > SHOWN {
            names.push(format!("… +{} more", v.names.len() - SHOWN)); // T18e
        }
        let names = if names.is_empty() {
            String::new()
        } else {
            format!("; {}", names.join(", "))
        };
        let keys = v.resolved_anyway.join(", ");
        return Some(format!("  (resolved anyway: {keys}{names})"));
    }
    let name = v.variable.as_deref().filter(|_| !v.uses.is_empty())?;
    let site = |u: &UseAt| format!("{}:{}", escape(&u.file), u.line);
    let mut sites: Vec<String> = v.uses.iter().take(SHOWN).map(site).collect();
    if v.uses.len() > SHOWN {
        sites.push(format!("… +{} more", v.uses.len() - SHOWN));
    }
    Some(format!(
        "  (${} used at {})",
        escape(name),
        sites.join(", ")
    ))
}

/// `pinned: {n}, ok: {n}, updated: {n}, skipped: {n}, unresolved: {n}\n`
fn summary_line(s: &Summary) -> String {
    format!(
        "pinned: {}, ok: {}, updated: {}, skipped: {}, unresolved: {}\n",
        s.pinned, s.ok, s.updated, s.skipped, s.unresolved
    )
}

/// Why a reference was skipped or left unresolved (P §10.6, PD43, VD56).
/// Set where the skip is created, never from the text. Declaration order is
/// the summary order (`ORDER`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReasonClass {
    Moved,
    Trust,
    Follow,
    Error,
    Shared,
    Outside,
    UnknownValue,
    Frozen,
    Policy,
    Off,
}

impl ReasonClass {
    /// Every class, in summary order.
    pub const ORDER: [ReasonClass; 10] = [
        ReasonClass::Moved,
        ReasonClass::Trust,
        ReasonClass::Follow,
        ReasonClass::Error,
        ReasonClass::Shared,
        ReasonClass::Outside,
        ReasonClass::UnknownValue,
        ReasonClass::Frozen,
        ReasonClass::Policy,
        ReasonClass::Off,
    ];

    /// The JSON value and the summary name (kebab-case).
    pub fn as_str(self) -> &'static str {
        match self {
            ReasonClass::Moved => "moved",
            ReasonClass::Trust => "trust",
            ReasonClass::Follow => "follow",
            ReasonClass::Error => "error",
            ReasonClass::Shared => "shared",
            ReasonClass::Outside => "outside",
            ReasonClass::UnknownValue => "unknown-value",
            ReasonClass::Frozen => "frozen",
            ReasonClass::Policy => "policy",
            ReasonClass::Off => "off",
        }
    }

    /// The fixed user-read explanation of the class (P §17, D222, D241).
    pub fn explanation(self) -> &'static str {
        match self {
            ReasonClass::Moved => {
                "a pinned tag now points to another digest or commit: possible supply-chain attack; verify the move, then re-run with --accept-moved"
            }
            ReasonClass::Trust => "a trust guard blocked it: untrusted host or registry",
            ReasonClass::Follow => {
                "an include could not be read, is not followed, or needs a remote read that is off"
            }
            ReasonClass::Error => "a lookup or internal step failed",
            ReasonClass::Shared => "a variable is also read elsewhere",
            ReasonClass::Outside => "the definition is not in this run's files",
            ReasonClass::UnknownValue => "the value is not known before run time",
            ReasonClass::Frozen => "the definition is in a place the tool must not edit",
            ReasonClass::Policy => "the tool's rules leave this reference alone",
            ReasonClass::Off => "pinning off by configuration",
        }
    }
}

/// A skip's class and its reason text, built together at the site that
/// decides the skip (D217).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skip {
    pub class: ReasonClass,
    /// Borrowed for a fixed text: a dense file repeats one reason per row
    /// (T26 N4).
    pub text: Cow<'static, str>,
}

impl Skip {
    pub fn new(class: ReasonClass, text: impl Into<Cow<'static, str>>) -> Self {
        Skip {
            class,
            text: text.into(),
        }
    }
}

#[cfg(test)]
mod reason_class_tests {
    use super::*;

    #[test]
    fn reason_class_names() {
        for c in ReasonClass::ORDER {
            assert_eq!(
                serde_json::to_string(&c).unwrap(),
                format!("\"{}\"", c.as_str()),
                "{c:?}"
            );
        }
        let names: Vec<&str> = ReasonClass::ORDER.iter().map(|c| c.as_str()).collect();
        assert_eq!(
            names,
            [
                "moved",
                "trust",
                "follow",
                "error",
                "shared",
                "outside",
                "unknown-value",
                "frozen",
                "policy",
                "off"
            ]
        );
        assert_eq!(ReasonClass::ORDER.len(), 10);
        assert!(
            ReasonClass::ORDER.windows(2).all(|w| w[0] < w[1]),
            "summary order"
        );
        assert_eq!(ReasonClass::ORDER[0], ReasonClass::Moved);
        assert_eq!(ReasonClass::ORDER[9], ReasonClass::Off);
    }

    #[test]
    fn explanations_are_fixed() {
        use ReasonClass::*;
        let table = [
            (
                Moved,
                "a pinned tag now points to another digest or commit: possible supply-chain attack; verify the move, then re-run with --accept-moved",
            ),
            (
                Trust,
                "a trust guard blocked it: untrusted host or registry",
            ),
            (
                Follow,
                "an include could not be read, is not followed, or needs a remote read that is off",
            ),
            (Error, "a lookup or internal step failed"),
            (Shared, "a variable is also read elsewhere"),
            (Outside, "the definition is not in this run's files"),
            (UnknownValue, "the value is not known before run time"),
            (
                Frozen,
                "the definition is in a place the tool must not edit",
            ),
            (Policy, "the tool's rules leave this reference alone"),
            (Off, "pinning off by configuration"),
        ];
        for (class, text) in table {
            assert_eq!(class.explanation(), text, "{class:?}");
        }
    }

    #[test]
    fn skip_new_keeps_class_and_text() {
        let s = Skip::new(ReasonClass::Policy, "templated reference");
        assert_eq!(s.class, ReasonClass::Policy);
        assert_eq!(s.text, "templated reference");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// PD27 (D224): quiet keeps the rows that are neither ok nor skipped;
    /// the summary and the lines after the rows are those of the full text.
    #[test]
    fn quiet_rows_keep_totals() {
        let r = Report::new(vec![
            row_of("gitlab-ci", Status::Ok, None),
            row_of("gitlab-ci", Status::Pinned, None),
            row_of("gitlab-ci", Status::Skipped, None),
            row_of("gitlab-ci", Status::Unresolved, None),
        ]);
        assert_eq!(r.render_human(), r.render_human_rows(|_| true));
        let full: Vec<String> = r.render_human().lines().map(String::from).collect();
        let quiet: Vec<String> = r
            .render_human_rows(|row| !matches!(row.status, Status::Ok | Status::Skipped))
            .lines()
            .map(String::from)
            .collect();
        assert_eq!(full.len(), 5, "{full:?}");
        assert_eq!(quiet.len(), 3, "{quiet:?}");
        assert_eq!(quiet[0], full[1]);
        assert_eq!(quiet[1], full[3]);
        assert_eq!(quiet[2..], full[4..]);
    }

    /// P §10.4: `warnings` follows `follow_ups` and is absent when unset.
    #[test]
    fn warnings_key_order() {
        let mut r = Report::new(vec![]);
        assert_eq!(
            keys(&r),
            [
                "schema_version",
                "results",
                "summary",
                "plugins",
                "follow_ups"
            ]
        );
        r.warnings = Some(vec![Diagnostic {
            severity: crate::diag::Severity::Warning,
            class: crate::diag::WarnClass::Config,
            file: None,
            line: None,
            message: "w".into(),
        }]);
        r.projects = Some(vec![]);
        assert_eq!(
            keys(&r),
            [
                "schema_version",
                "results",
                "summary",
                "plugins",
                "follow_ups",
                "warnings",
                "projects"
            ]
        );
    }

    #[test]
    fn human_render_exact() {
        let r = Report::new(vec![
            Row {
                plugin: "gitlab-ci",
                kind: "image",
                file: "ci/.gitlab-ci.yml".into(),
                line: 2,
                reference: "alpine:3.20".into(),
                old: "alpine:3.20".into(),
                new: Some("alpine:3.20@sha256:abc".into()),
                status: Status::Pinned,
                reason: None,
                reason_class: None,
                var: None,
                follow_up: None,
                notice: Notice::Plain,
            },
            Row {
                plugin: "gitlab-ci",
                kind: "image",
                file: "ci/.gitlab-ci.yml".into(),
                line: 4,
                reference: "alpine:3.20".into(),
                old: "alpine:3.20".into(),
                new: Some("alpine:3.24@sha256:def".into()),
                status: Status::Updated,
                reason: None,
                reason_class: None,
                var: None,
                follow_up: None,
                notice: Notice::Plain,
            },
            Row {
                plugin: "gitlab-ci",
                kind: "image",
                file: "ci/.gitlab-ci.yml".into(),
                line: 5,
                reference: "ghcr.io/o/i:v1".into(),
                old: "ghcr.io/o/i:v1".into(),
                new: None,
                status: Status::Skipped,
                reason: Some("registry not enabled: ghcr.io".into()),
                reason_class: None,
                var: None,
                follow_up: None,
                notice: Notice::Plain,
            },
        ]);
        let expected = "ci/.gitlab-ci.yml:2  gitlab-ci:image  pinned  alpine:3.20 -> alpine:3.20@sha256:abc  # alpine:3.20\n\
                    ci/.gitlab-ci.yml:4  gitlab-ci:image  updated  alpine:3.20 -> alpine:3.24@sha256:def  # alpine:3.20\n\
                    ci/.gitlab-ci.yml:5  gitlab-ci:image  skipped (registry not enabled: ghcr.io)  ghcr.io/o/i:v1 -> -  # ghcr.io/o/i:v1\n\
                    pinned: 1, ok: 0, updated: 1, skipped: 1, unresolved: 0\n";
        assert_eq!(r.render_human(), expected);
    }

    /// Review M5 P1: repository values (file, reference, old, new,
    /// reason, follow-up) never reach the terminal with a raw control or
    /// bidi character; each is escaped visibly. The JSON keeps the values.
    #[test]
    fn human_render_escapes_controls() {
        let evil = "evil\x1b]0;PWNED\x07.example/x:1";
        let mut r = Report::new(vec![Row {
            plugin: "gitlab-ci",
            kind: "image",
            file: "ci/a\nb\r.yml".into(),
            line: 2,
            reference: evil.into(),
            old: evil.into(),
            new: Some("x\u{9b}2J".into()),
            status: Status::Unresolved,
            reason: Some("bad \u{202e}ref".into()),
            reason_class: None,
            var: None,
            follow_up: None,
            notice: Notice::Plain,
        }]);
        r.follow_ups.push("see\x1b[2J".into());
        let esc = "evil\\u{1b}]0;PWNED\\u{7}.example/x:1";
        let expected = format!(
            "ci/a\\u{{a}}b\\u{{d}}.yml:2  gitlab-ci:image  unresolved (bad \\u{{202e}}ref)  {esc} -> x\\u{{9b}}2J  # {esc}\n\
             pinned: 0, ok: 0, updated: 0, skipped: 0, unresolved: 1\n\
             follow-up: see\\u{{1b}}[2J\n"
        );
        assert_eq!(r.render_human(), expected);
        assert!(
            r.to_json()
                .contains(r#""evil\u001b]0;PWNED\u0007.example/x:1""#)
        );
    }

    #[test]
    fn status_serde_and_display() {
        let all = [
            (Status::Pinned, "pinned"),
            (Status::Ok, "ok"),
            (Status::Updated, "updated"),
            (Status::Skipped, "skipped"),
            (Status::Unresolved, "unresolved"),
        ];
        for (status, name) in all {
            assert_eq!(
                serde_json::to_string(&status).unwrap(),
                format!("\"{name}\"")
            );
            assert_eq!(status.to_string(), name);
            assert_eq!(status.as_str(), name);
        }
        assert_eq!(Status::Updated.as_str(), "updated");
    }

    #[test]
    fn json_render_roundtrip() {
        let r = Report::new(vec![Row {
            plugin: "gitlab-ci",
            kind: "image",
            file: "f".into(),
            line: 1,
            reference: "x".into(),
            old: "x".into(),
            new: None,
            status: Status::Unresolved,
            reason: Some("boom".into()),
            reason_class: None,
            var: None,
            follow_up: None,
            notice: Notice::Plain,
        }]);
        let v: serde_json::Value = serde_json::from_str(&r.to_json()).unwrap();
        assert_eq!(v["summary"]["unresolved"], 1);
        assert_eq!(v["results"][0]["reason"], "boom");
        assert_eq!(v["schema_version"], 1);
        assert_eq!(v["results"][0]["plugin"], "gitlab-ci");
        assert_eq!(v["results"][0]["kind"], "image");
        assert_eq!(v["plugins"]["gitlab-ci"]["summary"]["unresolved"], 1);
    }

    /// M4b-3: a quiet moved-tag reason is JSON only; warn and plain
    /// reasons stay in the human row.
    #[test]
    fn human_hides_quiet_reason_json_keeps_it() {
        let pinned = |notice| Row {
            reason: Some("tag moved: why".into()),
            reason_class: None,
            var: None,
            new: Some("new".into()),
            old: "old".into(),
            reference: "ref".into(),
            notice,
            ..row_of("p", Status::Pinned, None)
        };
        let quiet = Report::new(vec![pinned(Notice::Quiet)]);
        assert_eq!(
            quiet.render_human().lines().next(),
            Some("f:1  p:k  pinned  old -> new  # ref")
        );
        let v: serde_json::Value = serde_json::from_str(&quiet.to_json()).unwrap();
        assert_eq!(v["results"][0]["reason"], "tag moved: why");
        for notice in [Notice::Warn, Notice::Plain] {
            let r = Report::new(vec![pinned(notice)]);
            assert_eq!(
                r.render_human().lines().next(),
                Some("f:1  p:k  pinned (tag moved: why)  old -> new  # ref"),
                "{notice:?}"
            );
            let v: serde_json::Value = serde_json::from_str(&r.to_json()).unwrap();
            assert_eq!(v["results"][0]["reason"], "tag moved: why", "{notice:?}");
        }
    }

    /// The keys of a pretty-printed JSON object, in order (lines indented
    /// by exactly two spaces).
    fn keys<T: Serialize>(value: &T) -> Vec<String> {
        serde_json::to_string_pretty(value)
            .unwrap()
            .lines()
            .filter_map(|l| l.strip_prefix("  \""))
            .map(|l| l[..l.find('"').unwrap()].to_string())
            .collect()
    }

    /// Spec §6.4, D15: JSON v1 fields and their order; `ran` and a row's
    /// `follow_up` are not part of it; every plugin entry of the report is
    /// serialised (review-2 L7: the toolkit seeds the enabled plugins).
    #[test]
    fn json_schema_v1() {
        let rows = vec![
            row_of("a", Status::Pinned, Some("x")),
            Row {
                reason: Some("why".into()),
                reason_class: None,
                var: None,
                ..row_of("a", Status::Skipped, None)
            },
        ];
        let with_line = ErrorEntry {
            line: Some(2),
            ..entry("e")
        };
        let r = Report::assemble(
            rows,
            &["a", "b"],
            vec![("a", with_line.clone()), ("a", entry("f"))],
        );
        assert_eq!(
            keys(&r),
            [
                "schema_version",
                "results",
                "summary",
                "plugins",
                "follow_ups"
            ]
        );
        assert_eq!(
            keys(&r.results[1]),
            [
                "plugin",
                "kind",
                "file",
                "line",
                "reference",
                "old",
                "new",
                "status",
                "reason"
            ]
        );
        assert_eq!(
            keys(&r.results[0]),
            [
                "plugin",
                "kind",
                "file",
                "line",
                "reference",
                "old",
                "new",
                "status"
            ]
        );
        assert_eq!(keys(&r.plugins["a"]), ["summary", "errors"]);
        assert_eq!(keys(&with_line), ["file", "line", "message"]);
        assert_eq!(keys(&entry("f")), ["file", "message"]);
        let v: serde_json::Value = serde_json::from_str(&r.to_json()).unwrap();
        assert_eq!(v["schema_version"], 1);
        assert_eq!(v["follow_ups"], serde_json::json!(["x"]));
        let zero =
            serde_json::json!({"pinned": 0, "ok": 0, "updated": 0, "skipped": 0, "unresolved": 0});
        assert_eq!(
            v["plugins"],
            serde_json::json!({
                "a": {
                    "summary": {"pinned": 1, "ok": 0, "updated": 0, "skipped": 1, "unresolved": 0},
                    "errors": [
                        {"file": "e", "line": 2, "message": "m"},
                        {"file": "f", "message": "m"}
                    ]
                },
                "b": {"summary": zero, "errors": []}
            })
        );
        assert_eq!(v["results"][0]["plugin"], "a");
        assert_eq!(v["results"][0]["kind"], "k");
    }

    const ALL: [Status; 5] = [
        Status::Pinned,
        Status::Ok,
        Status::Updated,
        Status::Skipped,
        Status::Unresolved,
    ];

    fn row_of(plugin: &'static str, status: Status, follow_up: Option<&str>) -> Row {
        Row {
            plugin,
            kind: "k",
            file: "f".into(),
            line: 1,
            reference: "r".into(),
            old: "r".into(),
            new: None,
            status,
            reason: None,
            reason_class: None,
            var: None,
            follow_up: follow_up.map(String::from),
            notice: Notice::Plain,
        }
    }

    fn json_of(var: Option<VarKeys>) -> serde_json::Value {
        let row = Row {
            var,
            ..row_of("p", Status::Pinned, None)
        };
        serde_json::to_value(&row).unwrap()
    }

    fn use_at(file: &str, line: usize) -> UseAt {
        UseAt {
            file: file.into(),
            line,
            external: false,
        }
    }

    /// D466 (VD56): a use in a followed file carries `"external": true`.
    #[test]
    fn use_at_external_true_for_followed() {
        let ext = crate::origin::FileId(crate::origin::FileId::EXTERNAL_BASE);
        let at = UseAt::new("teama/ci-lib:vars.yml".into(), 3, ext);
        assert!(at.external);
        assert_eq!(
            serde_json::to_value(&at).unwrap(),
            serde_json::json!({"file": "teama/ci-lib:vars.yml", "line": 3, "external": true})
        );
    }

    /// Guard (D466): a use in a run or context file serializes as BA's
    /// (no `external` key).
    #[test]
    fn use_at_json_unchanged_for_run_files() {
        for id in [0, 1] {
            let at = UseAt::new("a.yml".into(), 3, crate::origin::FileId(id));
            assert_eq!(at, use_at("a.yml", 3));
            assert_eq!(
                serde_json::to_value(&at).unwrap(),
                serde_json::json!({"file": "a.yml", "line": 3})
            );
        }
    }

    /// V §8, D356: a group row carries `variable` and `uses` at the row's
    /// top level; an empty `resolved_anyway` is absent.
    #[test]
    fn var_keys_serialize() {
        let v = json_of(Some(VarKeys {
            variable: Some("TAG".into()),
            uses: vec![use_at("a.yml", 3), use_at("b.yml", 7)],
            resolved_anyway: vec![],
            names: Vec::new(),
        }));
        assert_eq!(v["variable"], "TAG");
        assert_eq!(
            v["uses"],
            serde_json::json!([{"file": "a.yml", "line": 3}, {"file": "b.yml", "line": 7}])
        );
        assert!(v.get("resolved_anyway").is_none());
        assert!(v.get("var").is_none());
    }

    /// Review M3 (V §8, V §5.9): a resolve-anyway pin is a use-site row,
    /// with `resolved_anyway` and no `variable`.
    #[test]
    fn var_keys_resolved_anyway_only() {
        let v = json_of(Some(VarKeys {
            variable: None,
            uses: vec![],
            resolved_anyway: vec!["different-artifacts"],
            names: Vec::new(),
        }));
        assert_eq!(
            v["resolved_anyway"],
            serde_json::json!(["different-artifacts"])
        );
        assert!(v.get("variable").is_none());
        assert!(v.get("uses").is_none());
    }

    /// D356: absent and empty keys are omitted: the row's keys are those
    /// of a row without variable keys.
    #[test]
    fn var_keys_omit_empty() {
        let empty = json_of(Some(VarKeys {
            variable: None,
            uses: vec![],
            resolved_anyway: vec![],
            names: Vec::new(),
        }));
        assert_eq!(empty, json_of(None));
    }

    /// Guard (V1d3.T1b): `var_notes` and `VarKeys.names` never reach the
    /// JSON; `absorb` appends `var_notes` in call order.
    #[test]
    fn report_json_ignores_var_notes_and_names() {
        let keys = |names: Vec<String>| VarKeys {
            variable: None,
            uses: vec![],
            resolved_anyway: vec!["other-readers"],
            names,
        };
        let named = json_of(Some(keys(vec!["TAG".into()])));
        assert_eq!(named, json_of(Some(keys(Vec::new()))));
        let note = |line| VarNote {
            file: "a.yml".into(),
            line,
            name: "TAG".into(),
            reason: "why".into(),
        };
        let mut a = Report::assemble(vec![], &[], vec![]);
        let plain = serde_json::to_value(&a).unwrap();
        a.var_notes.push(note(1));
        assert_eq!(serde_json::to_value(&a).unwrap(), plain);
        let mut b = Report::assemble(vec![], &[], vec![]);
        b.var_notes.push(note(2));
        a.absorb(b);
        assert_eq!(a.var_notes, vec![note(1), note(2)]);
    }

    /// Guard (zero drift): `var: None` adds no key to a row.
    #[test]
    fn var_none_serializes_nothing() {
        let keys: Vec<String> = json_of(None).as_object().unwrap().keys().cloned().collect();
        assert_eq!(
            keys,
            [
                "file",
                "kind",
                "line",
                "new",
                "old",
                "plugin",
                "reference",
                "status"
            ]
        );
    }

    fn entry(file: &str) -> ErrorEntry {
        ErrorEntry {
            file: file.into(),
            line: None,
            message: "m".into(),
        }
    }

    /// P-exit without "fatal": 2 iff a file error; else 1 iff unresolved,
    /// or `--check` and something would be pinned/updated; else 0.
    #[test]
    fn exit_code_rules() {
        fn reference(statuses: &[Status], check: bool, errors: bool) -> u8 {
            let has = |s: Status| statuses.contains(&s);
            if errors {
                2
            } else if has(Status::Unresolved)
                || (check && (has(Status::Pinned) || has(Status::Updated)))
            {
                1
            } else {
                0
            }
        }
        for mask in 0u32..(1 << ALL.len()) {
            let statuses: Vec<Status> = (0..ALL.len())
                .filter(|i| mask & (1 << i) != 0)
                .map(|i| ALL[i])
                .collect();
            let rows: Vec<Row> = statuses.iter().map(|s| row_of("p", *s, None)).collect();
            for check in [false, true] {
                for errors in [false, true] {
                    let errs = if errors {
                        vec![("p", entry("bad"))]
                    } else {
                        vec![]
                    };
                    let r = Report::assemble(rows.clone(), &["p"], errs);
                    assert_eq!(
                        r.exit_code(check),
                        reference(&statuses, check, errors),
                        "{statuses:?} check={check} errors={errors}"
                    );
                }
            }
        }
    }

    /// P-sum: per-plugin summaries partition the total; a plugin that ran
    /// without rows still has an entry.
    #[test]
    fn plugin_summaries_partition_total() {
        let rows = vec![
            row_of("a", Status::Pinned, None),
            row_of("b", Status::Skipped, None),
            row_of("a", Status::Unresolved, None),
            row_of("b", Status::Ok, None),
            row_of("a", Status::Updated, None),
        ];
        let r = Report::assemble(rows, &["a", "b", "c"], vec![("b", entry("x"))]);
        assert_eq!(r.schema_version, Report::SCHEMA_VERSION);
        assert_eq!(
            r.plugins.keys().map(String::as_str).collect::<Vec<_>>(),
            ["a", "b", "c"]
        );
        assert_eq!(r.plugins["c"], PluginReport::default());
        assert_eq!(r.plugins["b"].errors, [entry("x")]);
        let mut sum = Summary::default();
        for p in r.plugins.values() {
            sum.pinned += p.summary.pinned;
            sum.ok += p.summary.ok;
            sum.updated += p.summary.updated;
            sum.skipped += p.summary.skipped;
            sum.unresolved += p.summary.unresolved;
        }
        assert_eq!(sum, r.summary);
        assert_eq!(
            r.plugins["a"].summary,
            Summary {
                pinned: 1,
                ok: 0,
                updated: 1,
                skipped: 0,
                unresolved: 1
            }
        );
        // `new` derives the plugin entries from the rows.
        let n = Report::new(vec![row_of("a", Status::Ok, None)]);
        assert_eq!(n.plugins.keys().collect::<Vec<_>>(), ["a"]);
    }

    /// T-D21 (§6.4, PR-L1): rows, the total line, one line per plugin when
    /// more than one plugin ran, then the follow-ups. "Ran" = had a routed
    /// file (review-2 L7): an entry holding only routing/walk errors does
    /// not count.
    #[test]
    fn human_render_multi_plugin() {
        let rows = vec![
            row_of("a", Status::Pinned, Some("x")),
            row_of("b", Status::Skipped, None),
            row_of("a", Status::Ok, Some("x")),
        ];
        let r = Report::assemble(rows.clone(), &["a", "b"], vec![]);
        assert_eq!(
            r.render_human(),
            "f:1  a:k  pinned  r -> -  # r\n\
             f:1  b:k  skipped  r -> -  # r\n\
             f:1  a:k  ok  r -> -  # r\n\
             pinned: 1, ok: 1, updated: 0, skipped: 1, unresolved: 0\n\
             a: pinned: 1, ok: 1, updated: 0, skipped: 0, unresolved: 0\n\
             b: pinned: 0, ok: 0, updated: 0, skipped: 1, unresolved: 0\n\
             follow-up: x\n"
        );
        // A plugin that ran over files without findings still counts.
        let quiet = Report::assemble(vec![row_of("a", Status::Ok, None)], &["a", "b"], vec![]);
        assert!(
            quiet
                .render_human()
                .ends_with("b: pinned: 0, ok: 0, updated: 0, skipped: 0, unresolved: 0\n"),
            "{}",
            quiet.render_human()
        );
        // Single plugin: rows and the total line only.
        let one = Report::assemble(vec![row_of("a", Status::Ok, None)], &["a"], vec![]);
        assert_eq!(
            one.render_human(),
            "f:1  a:k  ok  r -> -  # r\n\
             pinned: 0, ok: 1, updated: 0, skipped: 0, unresolved: 0\n"
        );
        // An entry with only errors recorded after the run (conflicts, walk
        // errors) is not a plugin that ran.
        let mut conflict = one.clone();
        conflict
            .plugins
            .entry("b".into())
            .or_default()
            .errors
            .push(entry("x"));
        assert_eq!(conflict.render_human(), one.render_human());
    }

    #[test]
    fn follow_ups_dedup_first_seen() {
        let rows = vec![
            row_of("a", Status::Pinned, Some("x")),
            row_of("a", Status::Ok, None),
            row_of("a", Status::Pinned, Some("y")),
            row_of("a", Status::Pinned, Some("x")),
        ];
        let r = Report::assemble(rows, &["a"], vec![]);
        assert_eq!(r.follow_ups, ["x", "y"]);
    }

    // ── M-P.T4: projects and absorb (P §5.6, D167, D170) ────

    fn project(root: &str, summary: Summary) -> ProjectReport {
        ProjectReport {
            root: root.into(),
            group_files: vec![],
            repo_file: None,
            summary,
        }
    }

    fn pinned(n: usize) -> Summary {
        Summary {
            pinned: n,
            ..Summary::default()
        }
    }

    /// PD7: the per-project lines follow the per-plugin lines and precede
    /// the follow-ups, only when more than one project is reported.
    #[test]
    fn project_lines_only_with_two_projects() {
        let rows = vec![
            row_of("a", Status::Pinned, Some("x")),
            row_of("a", Status::Pinned, None),
        ];
        let base = Report::assemble(rows, &["a"], vec![]);
        let plain = "f:1  a:k  pinned  r -> -  # r\n\
                     f:1  a:k  pinned  r -> -  # r\n\
                     pinned: 2, ok: 0, updated: 0, skipped: 0, unresolved: 0\n\
                     follow-up: x\n";
        assert_eq!(base.render_human(), plain);
        let one = Report {
            projects: Some(vec![project(".", pinned(2))]),
            ..base.clone()
        };
        assert_eq!(one.render_human(), plain);
        let two = Report {
            projects: Some(vec![project("a", pinned(1)), project("b", pinned(1))]),
            ..base
        };
        assert_eq!(
            two.render_human(),
            "f:1  a:k  pinned  r -> -  # r\n\
             f:1  a:k  pinned  r -> -  # r\n\
             pinned: 2, ok: 0, updated: 0, skipped: 0, unresolved: 0\n\
             project a: pinned: 1, ok: 0, updated: 0, skipped: 0, unresolved: 0\n\
             project b: pinned: 1, ok: 0, updated: 0, skipped: 0, unresolved: 0\n\
             follow-up: x\n"
        );
    }

    #[test]
    fn project_root_is_escaped() {
        let r = Report {
            projects: Some(vec![
                project("a\u{1b}b", Summary::default()),
                project("c", Summary::default()),
            ]),
            ..Report::new(vec![])
        };
        let human = r.render_human();
        assert!(!human.contains('\u{1b}'), "{human:?}");
        assert!(
            human.contains(&format!(
                "project {}: pinned: 0, ok: 0, updated: 0, skipped: 0, unresolved: 0\n",
                escape("a\u{1b}b")
            )),
            "{human:?}"
        );
    }

    /// D167: `projects` is the last key when set, absent when `None`.
    #[test]
    fn projects_serialised_last() {
        let r = Report {
            projects: Some(vec![]),
            ..Report::new(vec![])
        };
        assert_eq!(
            keys(&r),
            [
                "schema_version",
                "results",
                "summary",
                "plugins",
                "follow_ups",
                "projects"
            ]
        );
        let p = project("a", Summary::default());
        assert_eq!(keys(&p), ["root", "group_files", "repo_file", "summary"]);
        let v: serde_json::Value = serde_json::to_value(&p).unwrap();
        assert_eq!(v["repo_file"], serde_json::Value::Null);
        assert_eq!(v["group_files"], serde_json::json!([]));
        let v: serde_json::Value = serde_json::to_value(Report {
            projects: Some(vec![p]),
            ..Report::new(vec![])
        })
        .unwrap();
        assert_eq!(v["projects"][0]["root"], "a");
    }

    /// One file of §G.3: name, rows, plugins its part ran, errors.
    type G3File = (
        &'static str,
        Vec<Row>,
        Vec<&'static str>,
        Vec<(&'static str, ErrorEntry)>,
    );

    /// §G.3: rows of files `a/x` (two, in line order), `a/y`, `b/z` (two),
    /// mixed statuses and follow-ups; errors on plugin `p`; the plugins a
    /// part ran (`k` ran over `b/z`'s part without rows).
    fn g3() -> Vec<G3File> {
        let row = |plugin, file: &str, line, status, follow_up: Option<&str>| Row {
            file: file.into(),
            line,
            ..row_of(plugin, status, follow_up)
        };
        vec![
            (
                "a/x",
                vec![
                    row("g", "a/x", 1, Status::Pinned, Some("f1")),
                    row("g", "a/x", 3, Status::Ok, None),
                ],
                vec!["g"],
                vec![],
            ),
            (
                "a/y",
                vec![row("h", "a/y", 2, Status::Unresolved, Some("f2"))],
                vec!["h"],
                vec![("p", entry("a/y"))],
            ),
            (
                "b/z",
                vec![
                    row("g", "b/z", 1, Status::Updated, Some("f1")),
                    row("g", "b/z", 5, Status::Skipped, Some("f3")),
                ],
                vec!["g", "k"],
                vec![("p", entry("b/z"))],
            ),
        ]
    }

    /// Every ordered partition of `n` items into at most 3 non-empty parts.
    fn ordered_partitions(n: usize) -> Vec<Vec<Vec<usize>>> {
        let mut out = Vec::new();
        // Assign each item a part label 0..3, keep surjective labelings onto
        // 0..k, then every order of the k parts.
        for code in 0..3usize.pow(n as u32) {
            let labels: Vec<usize> = (0..n).map(|i| code / 3usize.pow(i as u32) % 3).collect();
            let k = labels.iter().max().map_or(0, |m| m + 1);
            if (0..k).any(|l| !labels.contains(&l)) {
                continue;
            }
            let parts: Vec<Vec<usize>> = (0..k)
                .map(|l| (0..n).filter(|i| labels[*i] == l).collect())
                .collect();
            if parts.windows(2).any(|w| w[0][0] > w[1][0]) {
                continue; // one canonical labeling per set partition
            }
            let orders: &[&[usize]] = match k {
                1 => &[&[0]],
                2 => &[&[0, 1], &[1, 0]],
                _ => &[
                    &[0, 1, 2],
                    &[0, 2, 1],
                    &[1, 0, 2],
                    &[1, 2, 0],
                    &[2, 0, 1],
                    &[2, 1, 0],
                ],
            };
            for o in orders {
                out.push(o.iter().map(|i| parts[*i].clone()).collect());
            }
        }
        out
    }

    /// P2 (§G.3): absorbing the parts' reports in any order equals
    /// assembling all rows sorted by file — `ran`, plugin summaries,
    /// errors (appended in part order) and follow-ups included.
    #[test]
    fn absorb_equals_assemble() {
        let files = g3();
        let partitions = ordered_partitions(files.len());
        assert_eq!(partitions.len(), 13);
        for parts in partitions {
            let mut merged = Report::assemble(vec![], &[], vec![]);
            let (mut ran, mut errors) = (Vec::new(), Vec::new());
            for part in &parts {
                let (mut rows, mut part_ran, mut part_errors) = (vec![], vec![], vec![]);
                for i in part {
                    let (_, r, pr, e) = &files[*i];
                    rows.extend(r.clone());
                    part_ran.extend(pr.iter().copied());
                    part_errors.extend(e.iter().cloned());
                }
                ran.extend(part_ran.iter().copied());
                errors.extend(part_errors.iter().cloned());
                merged.absorb(Report::assemble(rows, &part_ran, part_errors));
            }
            let all: Vec<Row> = files.iter().flat_map(|(_, r, _, _)| r.clone()).collect();
            assert_eq!(merged, Report::assemble(all, &ran, errors), "{parts:?}");
        }
    }

    /// Final review N6 (VD61 hook): `absorb` appends the other report's
    /// `orphans` in call order.
    #[test]
    fn absorb_merges_orphans() {
        let mut a = Report::assemble(vec![], &[], vec![]);
        a.orphans.push(("x.yml".into(), 1));
        let mut b = Report::assemble(vec![], &[], vec![]);
        b.orphans.push(("y.yml".into(), 2));
        a.absorb(b);
        assert_eq!(a.orphans, vec![("x.yml".into(), 1), ("y.yml".into(), 2)]);
    }

    #[test]
    fn absorb_of_one_is_identity() {
        let files = g3();
        let rows: Vec<Row> = files.iter().flat_map(|(_, r, _, _)| r.clone()).collect();
        let one = Report::assemble(rows, &["g", "h", "k"], vec![("p", entry("b/z"))]);
        let mut merged = Report::assemble(vec![], &[], vec![]);
        merged.absorb(one.clone());
        assert_eq!(merged, one);
    }

    /// A pinned group row of `variable` read at `sites` (file, line).
    fn group_row(variable: Option<&str>, sites: &[(&str, usize)]) -> Row {
        let keys = VarKeys {
            variable: variable.map(String::from),
            uses: sites.iter().map(|(f, l)| use_at(f, *l)).collect(),
            resolved_anyway: vec![],
            names: Vec::new(),
        };
        Row {
            var: Some(keys),
            ..row_of("p", Status::Pinned, None)
        }
    }

    fn human_line(row: Row) -> String {
        let human = Report::new(vec![row]).render_human();
        human.lines().next().unwrap().to_string()
    }

    /// V §8, VD30: the human line of a variable group ends with its use
    /// sites, up to three.
    #[test]
    fn human_suffix_three_sites() {
        let row = group_row(Some("TAG"), &[("a.yml", 3), ("b.yml", 7), ("c.yml", 1)]);
        let want = "f:1  p:k  pinned  r -> -  # r  ($TAG used at a.yml:3, b.yml:7, c.yml:1)";
        assert_eq!(human_line(row), want);
    }

    /// More than three sites: the first three, then `… +n more`.
    #[test]
    fn human_suffix_more() {
        let sites = [
            ("a.yml", 1),
            ("a.yml", 2),
            ("a.yml", 3),
            ("a.yml", 4),
            ("b.yml", 5),
        ];
        let line = human_line(group_row(Some("TAG"), &sites));
        assert!(
            line.ends_with("  ($TAG used at a.yml:1, a.yml:2, a.yml:3, … +2 more)"),
            "{line}"
        );
    }

    /// T43 N2: the name and the files are repository text: escaped, so no
    /// raw control character reaches the terminal.
    #[test]
    fn human_suffix_escapes_controls() {
        let row = group_row(Some("T\u{1b}[31mAG"), &[("a\nb.yml", 3)]);
        let line = human_line(row);
        assert!(
            line.ends_with("  ($T\\u{1b}[31mAG used at a\\u{a}b.yml:3)"),
            "{line}"
        );
        assert!(!line.contains(['\u{1b}', '\r']), "{line:?}");
    }

    /// A row with no variable, or with no use sites, has no suffix.
    #[test]
    fn human_suffix_needs_variable_and_uses() {
        let plain = "f:1  p:k  pinned  r -> -  # r";
        assert_eq!(human_line(group_row(None, &[("a.yml", 3)])), plain);
        assert_eq!(human_line(group_row(Some("TAG"), &[])), plain);
        assert_eq!(human_line(row_of("p", Status::Pinned, None)), plain);
    }

    /// Guard (D354): the suffix is human only; JSON keeps its keys.
    #[test]
    fn json_has_no_suffix() {
        let row = group_row(Some("TAG"), &[("a.yml", 3), ("b.yml", 7)]);
        let json = Report::new(vec![row]).to_json();
        assert!(!json.contains("used at"), "{json}");
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["results"][0]["variable"], "TAG");
        assert_eq!(v["results"][0]["uses"][1]["line"], 7);
    }

    /// V1d3.T18 (V §5.9, D421): a site row's suffix names the keys it
    /// resolved anyway and the names it read, escaped.
    #[test]
    fn suffix_resolved_anyway() {
        let v = VarKeys {
            variable: None,
            uses: Vec::new(),
            resolved_anyway: vec!["different-artifacts", "other-readers"],
            names: vec!["SVC_VERSION".to_string(), "A\u{1b}B".to_string()],
        };
        let want =
            "  (resolved anyway: different-artifacts, other-readers; $SVC_VERSION, $A\\u{1b}B)";
        assert_eq!(suffix(&v).as_deref(), Some(want));
    }

    /// T18e (security N): the names list is capped like `uses`: three,
    /// then `… +{n} more`.
    #[test]
    fn suffix_resolved_anyway_caps_names() {
        let v = VarKeys {
            variable: None,
            uses: Vec::new(),
            resolved_anyway: vec!["unseen-include"],
            names: ["A", "B", "C", "D", "E"].map(String::from).to_vec(),
        };
        let want = "  (resolved anyway: unseen-include; $A, $B, $C, … +2 more)";
        assert_eq!(suffix(&v).as_deref(), Some(want));
    }
}
