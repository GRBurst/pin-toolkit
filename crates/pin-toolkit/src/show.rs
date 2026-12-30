//! `pin-toolkit config show` (spec §7.1, M5e', M2/D117): the effective
//! configuration as a TOML document of dotted registry keys
//! ([`pin_core::keys`]), one `key = value` per line; key segments are
//! quoted unless bare (`hosts."gitlab.example.com".kind = "gitlab"`),
//! values are `toml::Value`s. Meta keys that no file sets
//! (`config.global-file`, `config.repo-file`, `moved-tags.accept`;
//! `Show::Comment`) print as `# key = value` comments. Pure
//! over [`Loaded`]: no files, no env, no resolvers. Host bindings print
//! env-var NAMES only, never values (§7.3).
//!
//! With `--origin` each line ends `  # <origin>`: the highest layer that
//! sets the value (default, global, group, repo, env, cli; `default` when
//! none does; any number of group layers is one `group`), computed from
//! [`Loaded::layers`]. A list the nearest file layer replaces (`ignore`,
//! `image-paths`, `trusted-registries`; D515) names that file layer and
//! the env/CLI layers that add to it, in layer order, joined by `+`. In CI
//! `# ci = true` comes first; `config.global-file`'s origin says why that
//! file, or none, is read (D527).

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::fmt::Display;

use pin_core::keys::{self, name};
use pin_core::moved::RuleSpec;
use pin_core::plugin::DynPlugin;
use pin_core::policy::Rule;
use pin_core::policy::anyway::AnywayCase;
use pin_core::policy::remote_gate::Entry;
use pin_core::run::{AgePolicy, Undated};
use pin_core::term::is_unsafe;

use crate::config::global::HostBinding;
use crate::config::value::SourceValue;
use crate::config::{
    self, Effective, GlobalSource, Layer, Loaded, Origin, PluginLayer, origin_of, origins_of,
};
use crate::defaults;
use crate::enable::{files, selection};
use crate::known::{KNOWN, compiled_plugin};

/// `key = value` lines, each with `  # <origin>` when `with_origin`.
struct Lines {
    text: String,
    with_origin: bool,
}

impl Lines {
    fn line(&mut self, prefix: &str, key: &str, value: toml::Value, origin: impl Display) {
        self.text
            .push_str(&format!("{prefix}{key} = {}", one_line(&value)));
        if self.with_origin {
            self.text.push_str(&format!("  # {origin}"));
        }
        self.text.push('\n');
    }

    /// `{key} = {value}`.
    fn push(&mut self, key: &str, value: impl Into<toml::Value>, origin: impl Display) {
        self.line("", key, value.into(), origin);
    }

    /// `# {key} = {value}`: a meta key (`Show::Comment`).
    fn meta(&mut self, key: &str, value: impl Into<toml::Value>, origin: impl Display) {
        self.line("# ", key, value.into(), origin);
    }

    /// `{key} = {value}  # {note}`, with the origin `  # {origin} ({note})`:
    /// a widened switch and the gate's annotation (D256).
    fn annotated(&mut self, key: &str, value: impl Into<toml::Value>, origin: Origin, note: &str) {
        let comment = if self.with_origin {
            format!("{origin} ({note})")
        } else {
            note.to_string()
        };
        let value = one_line(&value.into());
        self.text
            .push_str(&format!("{key} = {value}  # {comment}\n"));
    }
}

/// What `config show` adds to [`Loaded`] (P §6.6, §9.10; D256, PD60): the
/// gate's annotation of the widened switch (already escaped) and the count
/// of remembered answers not in the configuration.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Extras {
    pub annotation: Option<String>,
    pub notice: usize,
}

/// A key segment: bare when TOML allows it, else a quoted string.
fn seg(s: &str) -> Cow<'_, str> {
    let bare = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
    if !s.is_empty() && s.bytes().all(bare) {
        s.into()
    } else {
        one_line(&toml::Value::String(s.into())).into()
    }
}

/// `v` as TOML on one line (D117, security review L2): `toml`'s rendering,
/// except that a string with a control character, which `toml` renders
/// as a multi-line string, or an invisible format character (P §17 item
/// 34, D207) is a basic string with `\uXXXX` escapes for both.
fn one_line(v: &toml::Value) -> String {
    fn has_control(v: &toml::Value) -> bool {
        match v {
            toml::Value::String(s) => s.chars().any(is_unsafe),
            toml::Value::Array(a) => a.iter().any(has_control),
            toml::Value::Table(t) => t
                .iter()
                .any(|(k, v)| k.chars().any(is_unsafe) || has_control(v)),
            _ => false,
        }
    }
    if !has_control(v) {
        return v.to_string();
    }
    match v {
        toml::Value::String(s) => {
            let mut q = String::from('"');
            for c in s.chars() {
                match c {
                    '"' | '\\' => q.extend(['\\', c]),
                    c if is_unsafe(c) => q.push_str(&format!("\\u{:04X}", u32::from(c))),
                    c => q.push(c),
                }
            }
            q.push('"');
            q
        }
        toml::Value::Array(a) => {
            let items: Vec<String> = a.iter().map(one_line).collect();
            format!("[{}]", items.join(", "))
        }
        toml::Value::Table(t) => {
            let items: Vec<String> = t
                .iter()
                .map(|(k, v)| format!("{} = {}", seg(k), one_line(v)))
                .collect();
            format!("{{ {} }}", items.join(", "))
        }
        v => v.to_string(),
    }
}

/// The registry name `template` with its `<…>` segments replaced by
/// `args` in order, each segment quoted unless bare.
fn key(template: &str, args: &[&str]) -> String {
    let mut args = args.iter();
    let segs: Vec<Cow<'_, str>> = template
        .split('.')
        .map(|s| match s.starts_with('<') {
            true => seg(args.next().expect("an argument per template segment")),
            false => seg(s),
        })
        .collect();
    segs.join(".")
}

/// A count as a TOML integer.
fn int(n: impl TryInto<i64>) -> toml::Value {
    toml::Value::Integer(n.try_into().unwrap_or(i64::MAX))
}

/// A list as a TOML array of strings.
fn list(items: &[String]) -> toml::Value {
    toml::Value::Array(items.iter().map(|s| s.as_str().into()).collect())
}

/// A `repo-remote-reads` list as inline tables (P §6.6, D272): `origin`,
/// `reads` and `hosts` appear only when set (an omitted `origin` stays
/// omitted).
fn entries(entries: &[Entry]) -> toml::Value {
    toml::Value::Array(
        entries
            .iter()
            .map(|e| {
                let mut t = toml::Table::new();
                t.insert("root".into(), e.root.to_string_lossy().into_owned().into());
                if let Some(origin) = &e.origin {
                    t.insert("origin".into(), origin.as_str().into());
                }
                if let Some(reads) = &e.reads {
                    t.insert("reads".into(), list(reads));
                }
                if let Some(hosts) = &e.hosts {
                    t.insert("hosts".into(), list(hosts));
                }
                toml::Value::Table(t)
            })
            .collect(),
    )
}

/// `[moved-tags] rules` as a TOML inline array of `{ action, match }`
/// tables (keys sorted, as `toml::Value` renders them).
fn rules(rules: &[RuleSpec]) -> toml::Value {
    toml::Value::Array(
        rules
            .iter()
            .map(|r| {
                let mut t = toml::Table::new();
                t.insert("action".into(), r.action.as_str().into());
                t.insert("match".into(), r.pattern.clone().into());
                toml::Value::Table(t)
            })
            .collect(),
    )
}

/// `pin.rules = [{ … }, …]` (D200, L2): the selector rules in ascending
/// precedence as one inline array, each table's keys in P §8.1 order;
/// with `--origin` one origin per element (`default` for none), a file
/// rule's with its file index (`repo pin.rules[2]`).
fn pin_rules(out: &mut Lines, rules: &[Rule]) {
    let selected: Vec<&Rule> = rules.iter().filter(|r| r.selectors() > 0).collect();
    let tables: Vec<String> = selected.iter().map(|r| pin_rule(r)).collect();
    let origins: Vec<String> = selected.iter().map(|r| rule_origin(r)).collect();
    let origin = match origins.is_empty() {
        true => Origin::Default.to_string(),
        false => origins.join(", "),
    };
    let value = format!("[{}]", tables.join(", "));
    out.text.push_str(&format!("{} = {value}", name::PIN_RULES));
    if out.with_origin {
        out.text.push_str(&format!("  # {origin}"));
    }
    out.text.push('\n');
}

/// A rule's origin comment: its layer, and for a file rule (the repository
/// layer) its index in the file, as its row label and its errors say
/// (D188 amended: T40 M2).
fn rule_origin(r: &Rule) -> String {
    match rank_origin(r.key.0) {
        Origin::Repo => format!("{} {}[{}]", Origin::Repo, name::PIN_RULES, r.key.3),
        o => o.to_string(),
    }
}

/// The layer of rank `rank` (D187); every group layer's is `group` (D517).
fn rank_origin(rank: u16) -> Origin {
    if config::is_group_rank(rank) {
        return Origin::Group;
    }
    [Origin::Repo, Origin::Env, Origin::Cli]
        .into_iter()
        .find(|o| o.rank() == rank)
        .unwrap_or(Origin::Default)
}

/// One rule as an inline table: `what`, `where`, `whose`, then the
/// settings in `[pin]` order (P §8.1).
fn pin_rule(r: &Rule) -> String {
    let s = &r.set;
    let age = |a: AgePolicy| match a {
        AgePolicy::Allow => "allow",
        AgePolicy::Block => "block",
    };
    let undated = |u: Undated| match u {
        Undated::Unknown => "unknown",
        Undated::CommitDate => "commit-date",
    };
    let str_value = |v: &str| toml::Value::String(v.into());
    let pairs: [(&str, Option<toml::Value>); 10] = [
        ("what", r.what.as_ref().map(|w| str_value(&w.to_string()))),
        ("where", r.where_.map(|w| str_value(w.as_str()))),
        ("whose", r.whose.map(|w| str_value(w.as_str()))),
        ("style", s.style.map(|v| str_value(v.as_str()))),
        ("update", s.update.map(Into::into)),
        ("update-major", s.update_major.map(Into::into)),
        ("min-age-days", s.min_age_days.map(int)),
        (
            "release-age-unknown",
            s.release_age_unknown.map(|a| str_value(age(a))),
        ),
        (
            "release-age-releases",
            s.release_age_releases.map(Into::into),
        ),
        (
            "release-age-undated",
            s.release_age_undated.map(|u| str_value(undated(u))),
        ),
    ];
    let set: Vec<String> = pairs
        .into_iter()
        .filter_map(|(k, v)| v.map(|v| format!("{k} = {}", one_line(&v))))
        .collect();
    format!("{{ {} }}", set.join(", "))
}

/// The layers a concatenated value comes from (`highest_first`, as
/// [`origins_of`] gives them) joined by `+` in layer order, the order the
/// items concatenate in: `global+repo` (`default` for none).
fn joined(highest_first: &[Origin]) -> String {
    if highest_first.is_empty() {
        return Origin::Default.to_string();
    }
    let names: Vec<String> = highest_first.iter().rev().map(Origin::to_string).collect();
    names.join("+")
}

/// The `config show` text: `config.*`, `pin.*`, `moved-tags.*`,
/// `concurrency`, `walk.gitignore`, `json`, `verbosity`,
/// `trusted-registries`, `trust-gitlab-registry`,
/// `own-path-api`, `limits.*`,
/// `gitlab-host` (`primary`, the host the run would use: it may come from
/// `GITLAB_URI`/`CI_SERVER_HOST`), `plugins.*`, then `hosts.*`; with
/// `origin`, each line ends with its origin.
pub fn render(l: &Loaded, primary: &str, origin: bool) -> String {
    render_with(l, primary, origin, &Extras::default())
}

/// [`render`] with the gate's lines `extras` (D256): the annotation on the
/// `own-path-api` line, the notice after the state-file line.
pub fn render_with(l: &Loaded, primary: &str, origin: bool, extras: &Extras) -> String {
    let e = &l.eff;
    let mut out = Lines {
        text: String::new(),
        with_origin: origin,
    };
    let at = |set: fn(&Layer) -> bool| origin_of(&l.layers, set);
    // A file is shown for the layer it was read as; no file, no layer.
    let file_origin =
        |file: &Option<String>, layer: Origin| file.as_ref().map_or(Origin::Default, |_| layer);
    let file = |f: &Option<String>| f.clone().unwrap_or_else(|| "none".into());
    // D527: in CI, first; then why this global file (or none).
    if l.ci {
        out.meta("ci", true, "CI");
    }
    let global_origin = match &l.global {
        GlobalSource::Named { origin, .. } => origin.to_string(),
        GlobalSource::Default(_) => Origin::Default.to_string(),
        GlobalSource::NoConfig => "--no-config".into(),
        GlobalSource::SkippedCi(_) => "not read in CI (PD44)".into(),
    };
    let global_file = l.global.file().and(l.global_file.clone());
    out.meta(name::CONFIG_GLOBAL_FILE, file(&global_file), global_origin);
    // D527: the group files read for this project, outermost first.
    let groups = if l.group_files.is_empty() {
        Origin::Default
    } else {
        Origin::Group
    };
    out.meta(name::CONFIG_GROUP_FILES, list(&l.group_files), groups);
    let repo_origin = file_origin(&l.repo_file, Origin::Repo);
    out.meta(name::CONFIG_REPO_FILE, file(&l.repo_file), repo_origin);
    // P §6.6, §9.10: the state file; "none" in CI (I-CI) or without a path.
    match (&l.state_file, l.ci) {
        (_, true) => out.meta(name::STATE_REMOTE_READS_FILE, "none", "not read in CI"),
        (None, false) => out.meta(name::STATE_REMOTE_READS_FILE, "none", Origin::Default),
        (Some((path, origin)), false) => out.meta(
            name::STATE_REMOTE_READS_FILE,
            path.to_string_lossy().into_owned(),
            origin,
        ),
    }
    // PD60: a comment line, so the output stays TOML; none in CI (I-CI).
    if extras.notice > 0 && !l.ci {
        out.text.push_str(&notice_line(extras.notice));
    }
    out.push(name::PIN_STYLE, e.style.as_str(), at(|x| x.style.is_some()));
    let u = &e.update;
    out.push(name::PIN_UPDATE, u.enabled, at(|x| x.update.is_some()));
    let major = at(|x| x.update_major.is_some());
    out.push(name::PIN_UPDATE_MAJOR, u.allow_major, major);
    let min_age = at(|x| x.min_age_days.is_some());
    out.push(name::PIN_MIN_AGE_DAYS, int(u.min_age_days), min_age);
    let unknown = match u.unknown_age {
        AgePolicy::Allow => "allow",
        AgePolicy::Block => "block",
    };
    let unknown_origin = at(|x| x.unknown_age.is_some());
    out.push(name::PIN_RELEASE_AGE_UNKNOWN, unknown, unknown_origin);
    let releases = at(|x| x.releases.is_some());
    out.push(name::PIN_RELEASE_AGE_RELEASES, u.releases, releases);
    let undated = match u.undated {
        Undated::Unknown => "unknown",
        Undated::CommitDate => "commit-date",
    };
    let undated_origin = at(|x| x.undated.is_some());
    out.push(name::PIN_RELEASE_AGE_UNDATED, undated, undated_origin);
    let own: Vec<String> = e.own.iter().map(ToString::to_string).collect();
    out.push(name::PIN_OWN, list(&own), at(|x| x.own.is_some()));
    pin_rules(&mut out, &e.rules);
    for (i, case) in AnywayCase::ALL.into_iter().enumerate() {
        let (all, re) = e.anyway.setting(case);
        let key = |stem: &str| format!("pin.resolve-anyway.{}{stem}", case.key());
        let all_origin = origin_of(&l.layers, move |x| x.anyway[i].0.is_some());
        let re_origin = origin_of(&l.layers, move |x| x.anyway[i].1.is_some());
        out.push(&key(""), all, all_origin);
        out.push(&key("-match"), re, re_origin);
    }
    let m = &e.moved;
    let git = at(|x| x.moved_git_exact.is_some());
    out.push(name::MOVED_TAGS_GIT_EXACT, m.git_exact.as_str(), git);
    let image = at(|x| x.moved_image_exact.is_some());
    out.push(name::MOVED_TAGS_IMAGE_EXACT, m.image_exact.as_str(), image);
    let floating = at(|x| x.moved_floating.is_some());
    out.push(name::MOVED_TAGS_FLOATING, m.floating.as_str(), floating);
    let rules_origin = at(|x| x.moved_rules.is_some());
    out.push(name::MOVED_TAGS_RULES, rules(&m.rules), rules_origin);
    let accept = at(|x| x.accept_moved.is_some());
    out.meta(name::MOVED_TAGS_ACCEPT, m.accept, accept);
    let concurrency = at(|x| x.concurrency.is_some());
    out.push(name::CONCURRENCY, int(e.concurrency), concurrency);
    let gitignore = at(|x| x.gitignore.is_some());
    out.push(name::WALK_GITIGNORE, e.gitignore, gitignore);
    let strict = at(|x| x.strict_resolution.is_some());
    out.push(name::STRICT_RESOLUTION, e.strict_resolution, strict);
    out.push(name::JSON, e.json, at(|x| x.json.is_some()));
    let verbosity = e.verbosity.as_str();
    out.push(name::VERBOSITY, verbosity, at(|x| x.verbosity.is_some()));
    out.push(name::SUMMARY, e.summary, at(|x| x.summary.is_some()));
    // P §6.1, PD44 (§11.6 order): the group trust keys of the global file.
    let groups = at(|x| x.trusted_groups.is_some());
    out.push(name::TRUSTED_GROUPS, list(&e.trusted_groups), groups);
    let group_ci = at(|x| x.group_config_in_ci.is_some());
    out.push(name::GROUP_CONFIG_IN_CI, e.group_config_in_ci, group_ci);
    // Trust (D201): concatenated across layers, like `ignore`.
    let trusted: Vec<String> = e
        .trusted_registries
        .iter()
        .map(ToString::to_string)
        .collect();
    let layers = origins_of(&l.layers, |x| {
        x.trusted_registries_set || !x.trusted_registries.is_empty()
    });
    out.push(name::TRUSTED_REGISTRIES, list(&trusted), joined(&layers));
    let trust_gitlab = at(|x| x.trust_gitlab_registry.is_some());
    out.push(
        name::TRUST_GITLAB_REGISTRY,
        e.trust_gitlab_registry,
        trust_gitlab,
    );
    let own_path_api = at(|x| x.own_path_api.is_some());
    match &extras.annotation {
        Some(note) => out.annotated(name::OWN_PATH_API, e.own_path_api, own_path_api, note),
        None => out.push(name::OWN_PATH_API, e.own_path_api, own_path_api),
    }
    // P §11.5: global only, shown with the other trust settings.
    let send = at(|x| x.send_followed_text.is_some());
    out.push(name::SEND_FOLLOWED_TEXT, e.send_followed_text, send);
    let repo_remote_reads = at(|x| x.repo_remote_reads.is_some());
    out.push(
        name::REPO_REMOTE_READS_MODE,
        e.repo_remote_reads.as_str(),
        repo_remote_reads,
    );
    let allow = at(|x| x.remote_allow.is_some());
    out.push(
        name::REPO_REMOTE_READS_ALLOW,
        entries(&e.remote_allow),
        allow,
    );
    let deny = at(|x| x.remote_deny.is_some());
    out.push(name::REPO_REMOTE_READS_DENY, entries(&e.remote_deny), deny);
    let (lim, n) = (&e.limits, &e.net);
    // `[limits]`: the caps and the network knobs (the same field names in
    // `Layer` and in `Limits`/`NetSettings`).
    macro_rules! limit {
        ($name:ident, $src:ident . $field:ident) => {
            out.push(name::$name, int($src.$field), at(|x| x.$field.is_some()))
        };
    }
    limit!(LIMITS_TAG_LIST_PAGES, lim.tag_list_pages);
    limit!(LIMITS_TAG_LIST_MIB, lim.tag_list_mib);
    limit!(LIMITS_RESPONSE_MIB, lim.response_mib);
    out.push(
        name::LIMITS_PROJECT_UNITS,
        int(e.project_units),
        at(|x| x.project_units.is_some()),
    );
    limit!(LIMITS_HTTP_TIMEOUT_SECS, n.http_timeout_secs);
    limit!(LIMITS_HELPER_TIMEOUT_SECS, n.helper_timeout_secs);
    limit!(LIMITS_RETRY_ATTEMPTS, n.retry_attempts);
    limit!(LIMITS_RETRY_BASE_MS, n.retry_base_ms);
    limit!(LIMITS_RETRY_CAP_MS, n.retry_cap_ms);
    limit!(LIMITS_RETRY_BUDGET_SECS, n.retry_budget_secs);
    limit!(LIMITS_RETRY_AFTER_MAX_SECS, n.retry_after_max_secs);
    // No layer names the host: the env vars the run reads (`GITLAB_URI`,
    // `CI_SERVER_HOST`) or the built-in default.
    let host_origin = match at(|x| x.gitlab_host.is_some()) {
        Origin::Default if l.env_primary => Origin::Env,
        o => o,
    };
    out.push(name::GITLAB_HOST, primary, host_origin);
    remote_read_hosts(&mut out, e, primary);
    plugins(&mut out, l);
    hosts(&mut out, l);
    out.text
}

/// `# {n} remembered answers are not in your configuration; …` (P §6.6;
/// `n` = 1: `answer is`), LF-terminated.
fn notice_line(n: usize) -> String {
    let what = if n == 1 {
        "1 remembered answer is".to_string()
    } else {
        format!("{n} remembered answers are")
    };
    format!("# {what} not in your configuration; run pin-toolkit state export\n")
}

/// `# remote-read-hosts` (derived, D201/D206): labelled by what allows
/// the hosts, `primary`, `global` (`[hosts]` entries), both, or `default`
/// when none is allowed.
fn remote_read_hosts(out: &mut Lines, e: &Effective, primary: &str) {
    let hosts: Vec<String> = config::remote_reads(e, primary).hosts.into_keys().collect();
    let by_primary = config::primary_reads_by_default(e, primary);
    let by_entry = config::reads_entries(e).next().is_some();
    let label = match (by_primary, by_entry) {
        (false, false) => "default",
        (true, false) => "primary",
        (false, true) => "global",
        (true, true) => "primary+global",
    };
    out.meta(name::REMOTE_READ_HOSTS, list(&hosts), label);
}

/// `plugins.<id>.*` in [`KNOWN`] order: every key of a plugin compiled in
/// (defaults filled as enablement computes them); of a plugin that is not,
/// only the keys its config table sets (nothing without a table).
fn plugins(out: &mut Lines, l: &Loaded) {
    for k in &KNOWN {
        let built = compiled_plugin(k.id);
        let table = l.eff.plugins.get(k.id);
        if built.is_some() || table.is_some() {
            plugin(
                out,
                l,
                k.id,
                built,
                table.unwrap_or(&PluginLayer::default()),
            );
        }
    }
}

fn plugin(
    out: &mut Lines,
    l: &Loaded,
    id: &str,
    built: Option<&'static dyn DynPlugin>,
    pl: &PluginLayer,
) {
    let set_in = |set: &dyn Fn(&PluginLayer) -> bool| {
        origin_of(&l.layers, |x| x.plugins.get(id).is_some_and(set))
    };
    // A plugin-specific key (`plugins.gitlab-ci.image-paths`): shown for a
    // built plugin when the registry names it, else only when set.
    let own = |leaf: &str| {
        let k = format!("plugins.{}.{leaf}", seg(id));
        (built.is_some() && keys::get(&k).is_some(), k)
    };
    if let Some(run) = pl.run.or(built.map(|_| defaults::plugin(id).run)) {
        let origin = set_in(&|x| x.run.is_some());
        out.push(&key(name::PLUGINS_RUN, &[id]), run, origin);
    }
    if let Some(globs) = built.map(|p| files(&l.eff, p)).or_else(|| pl.files.clone()) {
        let origin = set_in(&|x| x.files.is_some());
        out.push(&key(name::PLUGINS_FILES, &[id]), list(&globs), origin);
    }
    if built.is_some() || !pl.ignore.is_empty() {
        let layers = origins_of(&l.layers, |x| {
            (x.plugins.get(id)).is_some_and(|x| x.ignore_set || !x.ignore.is_empty())
        });
        let k = key(name::PLUGINS_IGNORE, &[id]);
        out.push(&k, list(&pl.ignore), joined(&layers));
    }
    let (registered, k) = own("image-paths");
    if registered || !pl.image_paths.is_empty() {
        let layers = origins_of(&l.layers, |x| {
            (x.plugins.get(id)).is_some_and(|x| x.image_paths_set || !x.image_paths.is_empty())
        });
        out.push(&k, list(&pl.image_paths), joined(&layers));
    }
    let (registered, k) = own("gitlab-hosts");
    if let Some(hosts) = pl
        .gitlab_hosts
        .clone()
        .or_else(|| registered.then(Vec::new))
    {
        out.push(&k, list(&hosts), set_in(&|x| x.gitlab_hosts.is_some()));
    }
    // gitlab-ci `strict-resolution` (D349): shown while it decides; a
    // higher global key clears it (`Effective::strict_resolution_of`).
    if let Some(strict) = pl.strict_resolution {
        let origin = set_in(&|x| x.strict_resolution.is_some());
        out.push(&own("strict-resolution").1, strict, origin);
    }
    // P §9.6, §9.9, D481: the gitlab-ci switches `follow`, `api-includes`,
    // `api-sources`, `check-upstream` (D680; folded at the top level, shown here). Like every plugin key (`own`,
    // `strict-resolution`): a built plugin shows its effective value, an
    // unbuilt one only what a layer sets.
    if id == "gitlab-ci" {
        let origin = |set: fn(&Layer) -> bool| origin_of(&l.layers, set);
        let follow = origin(|x| x.follow.is_some());
        if built.is_some() || follow != Origin::Default {
            out.push(&key(name::PLUGINS_FOLLOW, &[id]), l.eff.follow, follow);
        }
        let api = origin(|x| x.api_includes.is_some());
        if built.is_some() || api != Origin::Default {
            out.push(name::GITLAB_CI_API_INCLUDES, l.eff.api_includes, api);
        }
        let sources = origin(|x| x.api_sources.is_some());
        if built.is_some() || sources != Origin::Default {
            out.push(name::GITLAB_CI_API_SOURCES, l.eff.api_sources, sources);
        }
        let upstream = origin(|x| x.check_upstream.is_some());
        if built.is_some() || upstream != Origin::Default {
            let on = l.eff.check_upstream;
            out.push(name::GITLAB_CI_CHECK_UPSTREAM, on, upstream);
        }
        source_entries(out, &l.eff.sources);
    }
    // [`name::HELM_VALUES_TAG_DIGEST`] (D142): the effective value for a
    // built helm, else only when a layer sets it.
    let helm = id == "helm";
    let effective = built
        .filter(|_| helm)
        .map(|p| selection(&l.eff, p).tag_digest);
    if let Some(on) = effective.or(pl.tag_digest.filter(|_| helm)) {
        let origin = set_in(&|x| x.tag_digest.is_some());
        out.push(name::HELM_VALUES_TAG_DIGEST, on, origin);
    }
    // The options table is replaced as a whole by the highest layer that has one.
    let options = set_in(&|x| x.options.is_some());
    for (name, value) in pl.options.iter().flatten() {
        option(
            out,
            &format!("plugins.{}.{}", seg(id), seg(name)),
            value,
            options,
        );
    }
}

/// Each effective `[plugins.gitlab-ci.sources]` entry (D485, VD74: the one
/// place its value is printed): by folded key, the global entry before the
/// repository's; the key as written, a URL as `https://<host>/<project>`.
fn source_entries(out: &mut Lines, s: &config::EffSources) {
    let text = |v: &SourceValue| match v {
        SourceValue::Url { host, project } => format!("https://{host}/{project}"),
        SourceValue::Local(path) => path.clone(),
    };
    let k = |written: &str| key(name::GITLAB_CI_SOURCES, &[written]);
    let keys: BTreeSet<&String> = s.trusted.keys().chain(s.repo.keys()).collect();
    for folded in keys {
        if let Some((written, v, origin)) = s.trusted.get(folded) {
            out.push(&k(written), text(v), *origin);
        }
        if let Some((written, v)) = s.repo.get(folded) {
            out.push(&k(written), text(v), Origin::Repo);
        }
    }
}

/// One plugin option (helm `aliases`): a table as dotted keys, any other
/// value as TOML.
fn option(out: &mut Lines, key: &str, value: &toml::Value, origin: Origin) {
    match value {
        toml::Value::Table(t) if !t.is_empty() => {
            for (name, v) in t {
                option(out, &format!("{key}.{}", seg(name)), v, origin);
            }
        }
        v => out.push(key, v.clone(), origin),
    }
}

/// `hosts.<host>.*`: the binding's kind, the env-var names it names and
/// its `ca-file` path (never read here, D50). The map is replaced as a
/// whole by the highest layer that has one.
fn hosts(out: &mut Lines, l: &Loaded) {
    let origin = origin_of(&l.layers, |x| x.hosts.is_some());
    let path = |p: &std::path::Path| p.display().to_string();
    for (host, binding) in &l.eff.hosts {
        let k = |template: &str| key(template, &[host]);
        match binding {
            HostBinding::Gitlab {
                token_env,
                ca_file,
                registry,
                remote_reads,
                remote_read_paths,
            } => {
                out.push(&k(name::HOSTS_KIND), "gitlab", origin);
                if let Some(token_env) = token_env {
                    out.push(&k(name::HOSTS_TOKEN_ENV), token_env.as_str(), origin);
                }
                if let Some(ca_file) = ca_file {
                    out.push(&k(name::HOSTS_CA_FILE), path(ca_file), origin);
                }
                if let Some(registry) = registry {
                    out.push(&k(name::HOSTS_REGISTRY), registry.to_string(), origin);
                }
                let reads = k(name::HOSTS_REMOTE_READS);
                match (remote_reads, remote_read_paths) {
                    (Some(set), _) => out.push(&reads, *set, origin),
                    // Implied by the paths (P §9.11 rev 8.3.1, r83 L4).
                    (None, Some(_)) => {
                        out.push(&reads, true, format!("{origin} (remote-read-paths)"))
                    }
                    (None, None) => {}
                }
                if let Some(paths) = remote_read_paths {
                    out.push(&k(name::HOSTS_REMOTE_READ_PATHS), list(paths), origin);
                }
            }
            HostBinding::HelmRepo {
                username_env,
                password_env,
            } => {
                out.push(&k(name::HOSTS_KIND), "helm-repo", origin);
                out.push(&k(name::HOSTS_USERNAME_ENV), username_env.as_str(), origin);
                out.push(&k(name::HOSTS_PASSWORD_ENV), password_env.as_str(), origin);
            }
            HostBinding::Oci { ca_file } => {
                out.push(&k(name::HOSTS_KIND), "oci", origin);
                out.push(&k(name::HOSTS_CA_FILE), path(ca_file), origin);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Effective, Layer, Origin, Verbosity};
    use pin_core::moved::{MoveAction, RuleSpec};
    use pin_core::run::Undated;

    /// A `Loaded` over `layers` (lowest first) read from the given files.
    fn loaded(global: Option<&str>, repo: Option<&str>, layers: Vec<(Origin, Layer)>) -> Loaded {
        let plain: Vec<Layer> = layers.iter().map(|(_, l)| l.clone()).collect();
        Loaded {
            eff: Effective::fold(&plain),
            global_file: global.map(String::from),
            repo_file: repo.map(String::from),
            repo_named: false,
            gated: (layers.iter().position(|(o, _)| *o == Origin::Repo))
                .filter(|_| repo.is_some())
                .into_iter()
                .collect(),
            layers,
            env_primary: false,
            ignored_gitlab_host: None,
            state_file: None,
            ci: false,
            global: crate::config::GlobalSource::Default(global.map(std::path::PathBuf::from)),
            group_files: Vec::new(),
            group_dirs: Vec::new(),
            group_skips: Vec::new(),
            group_dropped: Vec::new(),
        }
    }

    /// The lines of `text` that are not `plugins.*` (those are pinned by
    /// `plugins_*`, and depend on the plugins compiled in).
    fn core(text: &str) -> Vec<&str> {
        text.lines()
            .filter(|l| !l.starts_with("plugins."))
            .collect()
    }

    #[test]
    fn renders_defaults() {
        let l = loaded(None, None, vec![(Origin::Env, Layer::default())]);
        assert_eq!(
            core(&render(&l, "gitlab.com", false)),
            [
                "# config.global-file = \"none\"",
                "# config.group-files = []",
                "# config.repo-file = \"none\"",
                "# state.remote-reads-file = \"none\"",
                "pin.style = \"digest\"",
                "pin.update = false",
                "pin.update-major = false",
                "pin.min-age-days = 0",
                "pin.release-age-unknown = \"allow\"",
                "pin.release-age-releases = true",
                "pin.release-age-undated = \"unknown\"",
                "pin.own = []",
                "pin.rules = []",
                "pin.resolve-anyway.different-artifacts = false",
                "pin.resolve-anyway.different-artifacts-match = \"\"",
                "pin.resolve-anyway.other-readers = false",
                "pin.resolve-anyway.other-readers-match = \"\"",
                "pin.resolve-anyway.outside-run = false",
                "pin.resolve-anyway.outside-run-match = \"\"",
                "pin.resolve-anyway.followed-definition = false",
                "pin.resolve-anyway.followed-definition-match = \"\"",
                "pin.resolve-anyway.unseen-include = false",
                "pin.resolve-anyway.unseen-include-match = \"\"",
                "moved-tags.git-exact = \"block\"",
                "moved-tags.image-exact = \"warn\"",
                "moved-tags.floating = \"quiet\"",
                "moved-tags.rules = []",
                "# moved-tags.accept = false",
                "concurrency = 4",
                "walk.gitignore = true",
                "strict-resolution = true",
                "json = false",
                "verbosity = \"default\"",
                "summary = true",
                "trusted-groups = []",
                "group-config-in-ci = false",
                "trusted-registries = []",
                "trust-gitlab-registry = false",
                "own-path-api = false",
                "send-followed-text = false",
                "repo-remote-reads.mode = \"allow\"",
                "repo-remote-reads.allow = []",
                "repo-remote-reads.deny = []",
                "limits.tag-list-pages = 1000",
                "limits.tag-list-mib = 64",
                "limits.response-mib = 32",
                &format!("limits.project-units = {}", keys::DEFAULT_PROJECT_UNITS),
                "limits.http-timeout-secs = 30",
                "limits.helper-timeout-secs = 30",
                "limits.retry-attempts = 4",
                "limits.retry-base-ms = 1000",
                "limits.retry-cap-ms = 8000",
                "limits.retry-budget-secs = 60",
                "limits.retry-after-max-secs = 30",
                "gitlab-host = \"gitlab.com\"",
                "# remote-read-hosts = []",
            ]
        );
    }

    #[test]
    fn renders_set_values_and_files() {
        let global = Layer {
            json: Some(true),
            concurrency: Some(2),
            ..Layer::default()
        };
        let repo = Layer {
            update: Some(true),
            update_major: Some(true),
            min_age_days: Some(7),
            unknown_age: Some(AgePolicy::Block),
            releases: Some(false),
            undated: Some(Undated::CommitDate),
            moved_git_exact: Some(MoveAction::Warn),
            moved_image_exact: Some(MoveAction::Block),
            ..Layer::default()
        };
        let l = loaded(
            Some("xdg/pin-toolkit/config.toml"),
            Some(".pin-toolkit.toml"),
            vec![(Origin::Global, global), (Origin::Repo, repo)],
        );
        assert_eq!(
            core(&render(&l, "gitlab.example.com:8443", false)),
            [
                "# config.global-file = \"xdg/pin-toolkit/config.toml\"",
                "# config.group-files = []",
                "# config.repo-file = \".pin-toolkit.toml\"",
                "# state.remote-reads-file = \"none\"",
                "pin.style = \"digest\"",
                "pin.update = true",
                "pin.update-major = true",
                "pin.min-age-days = 7",
                "pin.release-age-unknown = \"block\"",
                "pin.release-age-releases = false",
                "pin.release-age-undated = \"commit-date\"",
                "pin.own = []",
                "pin.rules = []",
                "pin.resolve-anyway.different-artifacts = false",
                "pin.resolve-anyway.different-artifacts-match = \"\"",
                "pin.resolve-anyway.other-readers = false",
                "pin.resolve-anyway.other-readers-match = \"\"",
                "pin.resolve-anyway.outside-run = false",
                "pin.resolve-anyway.outside-run-match = \"\"",
                "pin.resolve-anyway.followed-definition = false",
                "pin.resolve-anyway.followed-definition-match = \"\"",
                "pin.resolve-anyway.unseen-include = false",
                "pin.resolve-anyway.unseen-include-match = \"\"",
                "moved-tags.git-exact = \"warn\"",
                "moved-tags.image-exact = \"block\"",
                "moved-tags.floating = \"quiet\"",
                "moved-tags.rules = []",
                "# moved-tags.accept = false",
                "concurrency = 2",
                "walk.gitignore = true",
                "strict-resolution = true",
                "json = true",
                "verbosity = \"default\"",
                "summary = true",
                "trusted-groups = []",
                "group-config-in-ci = false",
                "trusted-registries = []",
                "trust-gitlab-registry = false",
                "own-path-api = false",
                "send-followed-text = false",
                "repo-remote-reads.mode = \"allow\"",
                "repo-remote-reads.allow = []",
                "repo-remote-reads.deny = []",
                "limits.tag-list-pages = 1000",
                "limits.tag-list-mib = 64",
                "limits.response-mib = 32",
                &format!("limits.project-units = {}", keys::DEFAULT_PROJECT_UNITS),
                "limits.http-timeout-secs = 30",
                "limits.helper-timeout-secs = 30",
                "limits.retry-attempts = 4",
                "limits.retry-base-ms = 1000",
                "limits.retry-cap-ms = 8000",
                "limits.retry-budget-secs = 60",
                "limits.retry-after-max-secs = 30",
                "gitlab-host = \"gitlab.example.com:8443\"",
                "# remote-read-hosts = [\"gitlab.example.com:8443\"]",
            ]
        );
    }

    #[test]
    fn renders_hosts_with_env_var_names_only() {
        let global = Layer {
            hosts: Some(
                [
                    (
                        "gitlab.example.com".to_string(),
                        HostBinding::Gitlab {
                            token_env: Some("GITLAB_EXAMPLE_TOKEN".into()),
                            ca_file: None,
                            registry: None,
                            remote_reads: None,
                            remote_read_paths: None,
                        },
                    ),
                    (
                        "gitlab.corp".to_string(),
                        HostBinding::Gitlab {
                            token_env: Some("CORP_TOKEN".into()),
                            ca_file: Some("/etc/ssl/corp-gitlab.pem".into()),
                            registry: None,
                            remote_reads: None,
                            remote_read_paths: None,
                        },
                    ),
                    (
                        "charts.example.com".to_string(),
                        HostBinding::HelmRepo {
                            username_env: "CHARTS_USER".into(),
                            password_env: "CHARTS_PASSWORD".into(),
                        },
                    ),
                    (
                        "registry.example.com".to_string(),
                        HostBinding::Oci {
                            ca_file: "/etc/ssl/corp-ca.pem".into(),
                        },
                    ),
                ]
                .into(),
            ),
            ..Layer::default()
        };
        let l = loaded(None, None, vec![(Origin::Global, global)]);
        let text = render(&l, "gitlab.com", false);
        let hosts: Vec<&str> = text.lines().filter(|l| l.starts_with("hosts.")).collect();
        assert_eq!(
            hosts,
            [
                "hosts.\"charts.example.com\".kind = \"helm-repo\"",
                "hosts.\"charts.example.com\".username-env = \"CHARTS_USER\"",
                "hosts.\"charts.example.com\".password-env = \"CHARTS_PASSWORD\"",
                "hosts.\"gitlab.corp\".kind = \"gitlab\"",
                "hosts.\"gitlab.corp\".token-env = \"CORP_TOKEN\"",
                "hosts.\"gitlab.corp\".ca-file = \"/etc/ssl/corp-gitlab.pem\"",
                "hosts.\"gitlab.example.com\".kind = \"gitlab\"",
                "hosts.\"gitlab.example.com\".token-env = \"GITLAB_EXAMPLE_TOKEN\"",
                "hosts.\"registry.example.com\".kind = \"oci\"",
                "hosts.\"registry.example.com\".ca-file = \"/etc/ssl/corp-ca.pem\"",
            ]
        );
        assert!(text.ends_with('\n'), "every line ends with a newline");
    }

    /// The lines of `text` under `prefix`.
    fn under<'a>(text: &'a str, prefix: &str) -> Vec<&'a str> {
        text.lines().filter(|l| l.starts_with(prefix)).collect()
    }

    fn strings(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    /// `v` parsed as `image-paths` (valid by construction).
    fn parsed(v: &[&str]) -> pin_core::plugin::ImagePaths {
        pin_core::plugin::ImagePaths::parse_all(v.iter().copied()).unwrap()
    }

    fn with_plugin(id: &str, pl: PluginLayer) -> Loaded {
        let layer = Layer {
            plugins: [(id.to_string(), pl)].into(),
            ..Layer::default()
        };
        loaded(None, None, vec![(Origin::Repo, layer)])
    }

    /// The defaults enablement computes: every compiled kind (all on), the
    /// default globs, no ignore patterns, no extra GitLab hosts.
    #[cfg(feature = "gitlab-ci")]
    #[test]
    fn plugins_gitlab_ci_defaults() {
        let l = loaded(None, None, vec![(Origin::Env, Layer::default())]);
        let text = render(&l, "gitlab.com", false);
        assert_eq!(
            under(&text, "plugins.gitlab-ci."),
            [
                "plugins.gitlab-ci.run = true",
                r#"plugins.gitlab-ci.files = [".gitlab-ci.yml", "**/*.gitlab-ci.yml", ".gitlab/ci/**/*.yml"]"#,
                "plugins.gitlab-ci.ignore = []",
                "plugins.gitlab-ci.image-paths = []",
                "plugins.gitlab-ci.gitlab-hosts = []",
                "plugins.gitlab-ci.follow = true",
                "plugins.gitlab-ci.api-includes = false",
                "plugins.gitlab-ci.api-sources = false",
                "plugins.gitlab-ci.check-upstream = false",
            ]
        );
        let all: Vec<&str> = text.lines().collect();
        let first = all.iter().position(|l| l.starts_with("plugins.")).unwrap();
        assert_eq!(
            all[first - 2..first],
            ["gitlab-host = \"gitlab.com\"", "# remote-read-hosts = []"],
            "after gitlab-host"
        );
    }

    #[cfg(feature = "gitlab-ci")]
    #[test]
    fn plugins_gitlab_ci_configured() {
        let global = PluginLayer {
            ignore: strings(&["a/*"]),
            ..PluginLayer::default()
        };
        let repo = PluginLayer {
            run: Some(false),
            files: Some(strings(&["ci/*.yml", "q\"x"])),
            ignore: strings(&["b/*"]),
            gitlab_hosts: Some(strings(&["gitlab.example.com"])),
            ..PluginLayer::default()
        };
        let layer = |pl| Layer {
            plugins: [("gitlab-ci".to_string(), pl)].into(),
            ..Layer::default()
        };
        let l = loaded(
            None,
            None,
            vec![(Origin::Global, layer(global)), (Origin::Repo, layer(repo))],
        );
        assert_eq!(
            under(&render(&l, "gitlab.com", false), "plugins.gitlab-ci."),
            [
                "plugins.gitlab-ci.run = false",
                // A TOML literal string where a basic one would need escapes.
                r#"plugins.gitlab-ci.files = ["ci/*.yml", 'q"x']"#,
                r#"plugins.gitlab-ci.ignore = ["a/*", "b/*"]"#,
                "plugins.gitlab-ci.image-paths = []",
                r#"plugins.gitlab-ci.gitlab-hosts = ["gitlab.example.com"]"#,
                "plugins.gitlab-ci.follow = true",
                "plugins.gitlab-ci.api-includes = false",
                "plugins.gitlab-ci.api-sources = false",
                "plugins.gitlab-ci.check-upstream = false",
            ]
        );
    }

    /// A plugin table for a known plugin that is not compiled in lists only
    /// the keys it sets; no table, no lines.
    #[test]
    fn plugins_unbuilt_lists_set_keys_only() {
        let options: toml::Table = toml::from_str("x = { y = true }\nextra = [1, 2]").unwrap();
        let l = with_plugin(
            "github-actions",
            PluginLayer {
                run: Some(true),
                ignore: strings(&["x"]),
                options: Some(options),
                ..PluginLayer::default()
            },
        );
        let text = render(&l, "gitlab.com", false);
        assert_eq!(
            under(&text, "plugins.github-actions."),
            [
                "plugins.github-actions.run = true",
                r#"plugins.github-actions.ignore = ["x"]"#,
                "plugins.github-actions.extra = [1, 2]",
                "plugins.github-actions.x.y = true",
            ]
        );

        // No table, no lines; an empty table sets nothing.
        let none = loaded(None, None, vec![(Origin::Env, Layer::default())]);
        assert!(
            under(
                &render(&none, "gitlab.com", false),
                "plugins.github-actions."
            )
            .is_empty(),
            "no table"
        );
        let l = with_plugin("github-actions", PluginLayer::default());
        assert!(under(&render(&l, "gitlab.com", false), "plugins.github-actions.").is_empty());
    }

    /// Without the gitlab-ci plugin (`--no-default-features`) its table is
    /// listed like any other unbuilt one: set keys only, no defaults.
    #[cfg(not(feature = "gitlab-ci"))]
    #[test]
    fn plugins_gitlab_ci_unbuilt() {
        let l = loaded(None, None, vec![(Origin::Env, Layer::default())]);
        assert!(under(&render(&l, "gitlab.com", false), "plugins.gitlab-ci.").is_empty());
        let mut set = plugin_layer("gitlab-ci", PluginLayer::default());
        set.follow = Some(false);
        set.api_includes = Some(true);
        set.api_sources = Some(true);
        set.check_upstream = Some(true);
        let l = loaded(None, None, vec![(Origin::Env, set)]);
        assert_eq!(
            under(&render(&l, "gitlab.com", false), "plugins.gitlab-ci."),
            [
                "plugins.gitlab-ci.follow = false",
                "plugins.gitlab-ci.api-includes = true",
                "plugins.gitlab-ci.api-sources = true",
                "plugins.gitlab-ci.check-upstream = true",
            ]
        );
        let l = with_plugin(
            "gitlab-ci",
            PluginLayer {
                gitlab_hosts: Some(strings(&["gitlab.example.com"])),
                ..PluginLayer::default()
            },
        );
        assert_eq!(
            under(&render(&l, "gitlab.com", false), "plugins.gitlab-ci."),
            [r#"plugins.gitlab-ci.gitlab-hosts = ["gitlab.example.com"]"#]
        );
    }

    /// `text` without the `  # <origin>` suffixes.
    fn plain(text: &str) -> String {
        text.lines()
            .map(|l| format!("{}\n", l.rsplit_once("  # ").map_or(l, |(a, _)| a)))
            .collect()
    }

    fn layer_of(f: impl FnOnce(&mut Layer)) -> Layer {
        let mut l = Layer::default();
        f(&mut l);
        l
    }

    fn ignoring(patterns: &[&str]) -> PluginLayer {
        PluginLayer {
            ignore: strings(patterns),
            ..PluginLayer::default()
        }
    }

    fn plugin_layer(id: &str, pl: PluginLayer) -> Layer {
        layer_of(|l| {
            l.plugins.insert(id.to_string(), pl);
        })
    }

    /// Nothing set anywhere: every line says `default`.
    #[test]
    fn origin_defaults() {
        let l = loaded(
            None,
            None,
            vec![
                (Origin::Env, Layer::default()),
                (Origin::Cli, Layer::default()),
            ],
        );
        let text = render(&l, "gitlab.com", true);
        assert_eq!(
            core(&text),
            [
                "# config.global-file = \"none\"  # default",
                "# config.group-files = []  # default",
                "# config.repo-file = \"none\"  # default",
                "# state.remote-reads-file = \"none\"  # default",
                "pin.style = \"digest\"  # default",
                "pin.update = false  # default",
                "pin.update-major = false  # default",
                "pin.min-age-days = 0  # default",
                "pin.release-age-unknown = \"allow\"  # default",
                "pin.release-age-releases = true  # default",
                "pin.release-age-undated = \"unknown\"  # default",
                "pin.own = []  # default",
                "pin.rules = []  # default",
                "pin.resolve-anyway.different-artifacts = false  # default",
                "pin.resolve-anyway.different-artifacts-match = \"\"  # default",
                "pin.resolve-anyway.other-readers = false  # default",
                "pin.resolve-anyway.other-readers-match = \"\"  # default",
                "pin.resolve-anyway.outside-run = false  # default",
                "pin.resolve-anyway.outside-run-match = \"\"  # default",
                "pin.resolve-anyway.followed-definition = false  # default",
                "pin.resolve-anyway.followed-definition-match = \"\"  # default",
                "pin.resolve-anyway.unseen-include = false  # default",
                "pin.resolve-anyway.unseen-include-match = \"\"  # default",
                "moved-tags.git-exact = \"block\"  # default",
                "moved-tags.image-exact = \"warn\"  # default",
                "moved-tags.floating = \"quiet\"  # default",
                "moved-tags.rules = []  # default",
                "# moved-tags.accept = false  # default",
                "concurrency = 4  # default",
                "walk.gitignore = true  # default",
                "strict-resolution = true  # default",
                "json = false  # default",
                "verbosity = \"default\"  # default",
                "summary = true  # default",
                "trusted-groups = []  # default",
                "group-config-in-ci = false  # default",
                "trusted-registries = []  # default",
                "trust-gitlab-registry = false  # default",
                "own-path-api = false  # default",
                "send-followed-text = false  # default",
                "repo-remote-reads.mode = \"allow\"  # default",
                "repo-remote-reads.allow = []  # default",
                "repo-remote-reads.deny = []  # default",
                "limits.tag-list-pages = 1000  # default",
                "limits.tag-list-mib = 64  # default",
                "limits.response-mib = 32  # default",
                &format!(
                    "limits.project-units = {}  # default",
                    keys::DEFAULT_PROJECT_UNITS
                ),
                "limits.http-timeout-secs = 30  # default",
                "limits.helper-timeout-secs = 30  # default",
                "limits.retry-attempts = 4  # default",
                "limits.retry-base-ms = 1000  # default",
                "limits.retry-cap-ms = 8000  # default",
                "limits.retry-budget-secs = 60  # default",
                "limits.retry-after-max-secs = 30  # default",
                "gitlab-host = \"gitlab.com\"  # default",
                "# remote-read-hosts = []  # default",
            ]
        );
        assert!(text.lines().all(|l| l.ends_with("  # default")), "{text}");
    }

    /// M-C.T17 (P §8.8, D200): `pin.style` is the first `pin.` line and
    /// names the layer that sets it.
    #[test]
    fn pin_style_origin() {
        let repo = layer_of(|l| l.style = Some(pin_core::policy::Style::Off));
        let l = loaded(None, Some("r.toml"), vec![(Origin::Repo, repo)]);
        let text = render(&l, "gitlab.com", true);
        let first = text.lines().find(|l| l.starts_with("pin."));
        assert_eq!(first, Some("pin.style = \"off\"  # repo"), "{text}");
    }

    /// MG.T8 (D517, PD15): every group layer's rank shows as `group`.
    #[test]
    fn fold_group_rule_origin() {
        use crate::config::{RANK_DEFAULTS, RANK_GROUP_BASE, RANK_REPO};
        for r in [RANK_GROUP_BASE, RANK_GROUP_BASE + 1, RANK_REPO - 1] {
            assert_eq!(rank_origin(r), Origin::Group, "{r}");
        }
        assert_eq!(rank_origin(RANK_DEFAULTS), Origin::Default);
        assert_eq!(rank_origin(RANK_REPO), Origin::Repo);
    }

    /// MG.T9 (D527, P §6.6, PD15; review L6): `# ci` first in CI only; the
    /// global file's line per [`GlobalSource`](crate::config::GlobalSource),
    /// the group files next; any number of group layers is one `group`;
    /// the nearest file layer that sets a list ends its origins.
    #[test]
    fn show_group_meta() {
        use crate::config::GlobalSource;
        use pin_core::policy::{RegistryPrefix, Style};
        use std::path::PathBuf;
        let at = |o: Origin, f: &dyn Fn(&mut Layer)| {
            let mut l = layer_of(f);
            l.origin = o;
            (o, l)
        };
        let build = |layers: Vec<(Origin, Layer)>| {
            let mut l = loaded(None, None, Vec::new());
            let plain: Vec<Layer> = layers.iter().map(|(_, x)| x.clone()).collect();
            l.eff = Effective::fold(&plain);
            l.layers = layers;
            l
        };
        let g = "/home/u/g.toml";
        let file = |p: &str| Some(PathBuf::from(p));
        for (source, shown, ci, want) in [
            (
                GlobalSource::Named {
                    path: PathBuf::from(g),
                    origin: Origin::Cli,
                },
                Some(g),
                false,
                &["# config.global-file = \"/home/u/g.toml\"  # cli"][..],
            ),
            (
                GlobalSource::Named {
                    path: PathBuf::from(g),
                    origin: Origin::Env,
                },
                Some(g),
                true,
                &[
                    "# ci = true  # CI",
                    "# config.global-file = \"/home/u/g.toml\"  # env",
                ],
            ),
            (
                GlobalSource::Default(file(g)),
                Some(g),
                false,
                &["# config.global-file = \"/home/u/g.toml\"  # default"],
            ),
            (
                GlobalSource::Default(None),
                None,
                false,
                &["# config.global-file = \"none\"  # default"],
            ),
            (
                GlobalSource::NoConfig,
                None,
                false,
                &["# config.global-file = \"none\"  # --no-config"],
            ),
            (
                GlobalSource::SkippedCi(file(g)),
                Some(g),
                true,
                &[
                    "# ci = true  # CI",
                    "# config.global-file = \"none\"  # not read in CI (PD44)",
                ],
            ),
        ] {
            let mut l = build(vec![]);
            (l.global, l.global_file, l.ci) = (source, shown.map(String::from), ci);
            l.group_files = strings(&["../.pin-toolkit.toml"]);
            let out = render(&l, "gitlab.com", true);
            let lines: Vec<&str> = out.lines().collect();
            assert_eq!(lines[..want.len()], *want, "{out}");
            let groups = "# config.group-files = [\"../.pin-toolkit.toml\"]  # group";
            assert_eq!(lines[want.len()], groups, "{out}");
            assert_eq!(out.contains("# ci"), ci, "{out}");
            let plain = render(&l, "gitlab.com", false);
            assert_eq!(plain.starts_with("# ci = true\n"), ci, "{plain}");
        }
        let style = |l: &mut Layer| l.style = Some(Style::Off);
        let parse = |es: &[&str]| -> Vec<RegistryPrefix> {
            let entry = |e: &&str| RegistryPrefix::parse_entry(e).unwrap();
            es.iter().map(entry).collect()
        };
        let prefixes = |es: &'static [&'static str]| {
            move |l: &mut Layer| {
                l.trusted_registries_set = true;
                l.trusted_registries = parse(es);
            }
        };
        let ignore = |es: &'static [&'static str]| {
            move |l: &mut Layer| {
                let mut pl = ignoring(es);
                pl.ignore_set = true;
                l.plugins.insert("helm".into(), pl);
            }
        };
        let none = |_: &mut Layer| {};
        let l = build(vec![
            at(Origin::Global, &prefixes(&["a.example"])),
            at(Origin::Group, &|l| (style(l), ignore(&["g/*"])(l)).1),
            at(Origin::Group, &prefixes(&["b.example"])),
            at(Origin::Repo, &ignore(&["r/*"])),
            at(Origin::Env, &none),
        ]);
        let out = render(&l, "gitlab.com", true);
        for want in [
            "pin.style = \"off\"  # group\n",
            "plugins.helm.ignore = [\"r/*\"]  # repo\n",
            "trusted-registries = [\"b.example\"]  # group\n",
        ] {
            assert!(out.contains(want), "{want}{out}");
        }
        // A file layer's `[]` clears the list: it is the origin.
        for (env, trusted) in [
            (&[][..], "[]  # group"),
            (&["c.example"], "[\"c.example\"]  # group+env"),
        ] {
            let l = build(vec![
                at(Origin::Global, &prefixes(&["a.example"])),
                at(Origin::Group, &|l| {
                    (prefixes(&[])(l), ignore(&["g/*"])(l)).1
                }),
                at(Origin::Repo, &ignore(&[])),
                at(Origin::Env, &|l| l.trusted_registries = parse(env)),
            ]);
            let out = render(&l, "gitlab.com", true);
            let want = format!("trusted-registries = {trusted}\n");
            assert!(out.contains(&want), "{want}{out}");
            // An empty list prints only for a plugin built in.
            let helm = "plugins.helm.ignore = []  # repo\n";
            let built = compiled_plugin("helm").is_some();
            assert_eq!(out.contains(helm), built, "{out}");
        }
    }

    /// M-C.T19 (P §8.8, D200, L2): `pin.rules` is one inline array in
    /// ascending precedence, keys in P §8.1 order, one origin per element
    /// (a file rule's with its index in the file, T40 M2); the line reads
    /// back through `toml` as the specs.
    #[test]
    fn renders_pin_rules() {
        use crate::config::PinRuleSpec;
        use pin_core::policy::{Settings, Style, What, Where, Whose};
        let spec = |what: &str, where_, whose, set, index| PinRuleSpec {
            what: What::parse(what),
            where_,
            whose,
            set,
            index,
            label: None,
        };
        let full = Settings {
            style: Some(Style::Off),
            update: Some(true),
            update_major: Some(true),
            min_age_days: Some(3),
            release_age_unknown: Some(AgePolicy::Block),
            release_age_releases: Some(false),
            release_age_undated: Some(Undated::CommitDate),
        };
        let off = Settings {
            style: Some(Style::Off),
            ..Settings::NONE
        };
        let repo = layer_of(|l| {
            l.origin = Origin::Repo;
            l.rules = Some(vec![spec(
                "gitlab-ci",
                Some(Where::Literal),
                Some(Whose::Own),
                full,
                2,
            )]);
        });
        let cli = layer_of(|l| {
            l.origin = Origin::Cli;
            l.rules = Some(vec![spec("", None, Some(Whose::ThirdParty), off, 0)]);
        });
        let l = loaded(None, None, vec![(Origin::Repo, repo), (Origin::Cli, cli)]);
        let text = render(&l, "gitlab.com", true);
        let line = text.lines().find(|l| l.starts_with("pin.rules = "));
        let want = "pin.rules = [{ what = \"gitlab-ci\", where = \"literal\", whose = \"own\", \
                    style = \"off\", update = true, update-major = true, min-age-days = 3, \
                    release-age-unknown = \"block\", release-age-releases = false, \
                    release-age-undated = \"commit-date\" }, \
                    { whose = \"third-party\", style = \"off\" }]  # repo pin.rules[2], cli";
        assert_eq!(line, Some(want), "{text}");
        let doc: toml::Table = toml::from_str(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
        let want: toml::Value = toml::from_str::<toml::Table>(
            "v = [{ what = \"gitlab-ci\", where = \"literal\", whose = \"own\", style = \"off\", \
             update = true, update-major = true, min-age-days = 3, \
             release-age-unknown = \"block\", release-age-releases = false, \
             release-age-undated = \"commit-date\" }, { whose = \"third-party\", style = \"off\" }]",
        )
        .unwrap()["v"]
            .clone();
        assert_eq!(doc["pin"]["rules"], want, "{text}");
        let plain = render(&l, "gitlab.com", false);
        assert!(plain.contains("\npin.rules = [{ what"), "{plain}");
    }

    /// The suffix is the only difference from the plain output.
    #[test]
    fn origin_suffix_is_the_only_difference() {
        let layers = vec![
            (Origin::Global, layer_of(|l| l.json = Some(true))),
            (Origin::Repo, plugin_layer("helm", ignoring(&["x", "y"]))),
            (Origin::Cli, layer_of(|l| l.update = Some(true))),
        ];
        let l = loaded(Some("g.toml"), Some("r.toml"), layers);
        let with = render(&l, "gitlab.com", true);
        assert_ne!(with, render(&l, "gitlab.com", false));
        assert_eq!(plain(&with), render(&l, "gitlab.com", false));
    }

    /// A scalar's origin is the highest layer that sets it; a file's is the
    /// layer it was read as.
    #[test]
    fn origin_scalars_name_the_highest_layer() {
        let global = layer_of(|l| {
            l.json = Some(true);
            l.concurrency = Some(2);
            l.update = Some(false);
            l.tag_list_pages = Some(2000);
        });
        let repo = layer_of(|l| {
            l.update = Some(true);
            l.update_major = Some(true);
            l.min_age_days = Some(7);
            l.releases = Some(false);
            l.moved_git_exact = Some(MoveAction::Warn);
        });
        let env = layer_of(|l| {
            l.concurrency = Some(5);
            l.unknown_age = Some(AgePolicy::Block);
            l.response_mib = Some(16);
            l.undated = Some(Undated::CommitDate);
            l.moved_image_exact = Some(MoveAction::Quiet);
            l.verbosity = Some(Verbosity::Verbose);
        });
        let cli = layer_of(|l| {
            l.min_age_days = Some(30);
            l.accept_moved = Some(true);
        });
        let l = loaded(
            Some("g.toml"),
            Some(".pin-toolkit.toml"),
            vec![
                (Origin::Global, global),
                (Origin::Repo, repo),
                (Origin::Env, env),
                (Origin::Cli, cli),
            ],
        );
        assert_eq!(
            core(&render(&l, "gitlab.com", true)),
            [
                "# config.global-file = \"g.toml\"  # default",
                "# config.group-files = []  # default",
                "# config.repo-file = \".pin-toolkit.toml\"  # repo",
                "# state.remote-reads-file = \"none\"  # default",
                "pin.style = \"digest\"  # default",
                "pin.update = true  # repo",
                "pin.update-major = true  # repo",
                "pin.min-age-days = 30  # cli",
                "pin.release-age-unknown = \"block\"  # env",
                "pin.release-age-releases = false  # repo",
                "pin.release-age-undated = \"commit-date\"  # env",
                "pin.own = []  # default",
                "pin.rules = []  # default",
                "pin.resolve-anyway.different-artifacts = false  # default",
                "pin.resolve-anyway.different-artifacts-match = \"\"  # default",
                "pin.resolve-anyway.other-readers = false  # default",
                "pin.resolve-anyway.other-readers-match = \"\"  # default",
                "pin.resolve-anyway.outside-run = false  # default",
                "pin.resolve-anyway.outside-run-match = \"\"  # default",
                "pin.resolve-anyway.followed-definition = false  # default",
                "pin.resolve-anyway.followed-definition-match = \"\"  # default",
                "pin.resolve-anyway.unseen-include = false  # default",
                "pin.resolve-anyway.unseen-include-match = \"\"  # default",
                "moved-tags.git-exact = \"warn\"  # repo",
                "moved-tags.image-exact = \"quiet\"  # env",
                "moved-tags.floating = \"quiet\"  # default",
                "moved-tags.rules = []  # default",
                "# moved-tags.accept = true  # cli",
                "concurrency = 5  # env",
                "walk.gitignore = true  # default",
                "strict-resolution = true  # default",
                "json = true  # global",
                "verbosity = \"verbose\"  # env",
                "summary = true  # default",
                "trusted-groups = []  # default",
                "group-config-in-ci = false  # default",
                "trusted-registries = []  # default",
                "trust-gitlab-registry = false  # default",
                "own-path-api = false  # default",
                "send-followed-text = false  # default",
                "repo-remote-reads.mode = \"allow\"  # default",
                "repo-remote-reads.allow = []  # default",
                "repo-remote-reads.deny = []  # default",
                "limits.tag-list-pages = 2000  # global",
                "limits.tag-list-mib = 64  # default",
                "limits.response-mib = 16  # env",
                &format!(
                    "limits.project-units = {}  # default",
                    keys::DEFAULT_PROJECT_UNITS
                ),
                "limits.http-timeout-secs = 30  # default",
                "limits.helper-timeout-secs = 30  # default",
                "limits.retry-attempts = 4  # default",
                "limits.retry-base-ms = 1000  # default",
                "limits.retry-cap-ms = 8000  # default",
                "limits.retry-budget-secs = 60  # default",
                "limits.retry-after-max-secs = 30  # default",
                "gitlab-host = \"gitlab.com\"  # default",
                "# remote-read-hosts = []  # default",
            ]
        );
    }

    /// M4b-3 (D81): repo rules render as a TOML inline array (keys
    /// sorted); a higher layer's class setting and `--accept-moved` name
    /// their layer.
    #[test]
    fn renders_moved_rules_and_origins() {
        let repo = layer_of(|l| {
            l.moved_rules = Some(vec![RuleSpec {
                pattern: r"^docker\.io/library/".into(),
                action: MoveAction::Warn,
            }]);
            l.moved_floating = Some(MoveAction::Block);
        });
        let env = layer_of(|l| l.moved_floating = Some(MoveAction::Warn));
        let cli = layer_of(|l| l.accept_moved = Some(true));
        let l = loaded(
            None,
            Some(".pin-toolkit.toml"),
            vec![(Origin::Repo, repo), (Origin::Env, env), (Origin::Cli, cli)],
        );
        let text = render(&l, "gitlab.com", true);
        // `moved-tags.accept` is a meta comment (`# moved-tags.accept = …`).
        let meta_or_value = |l: &&str| l.trim_start_matches("# ").starts_with("moved-tags.");
        assert_eq!(
            text.lines().filter(meta_or_value).collect::<Vec<_>>(),
            [
                "moved-tags.git-exact = \"block\"  # default",
                "moved-tags.image-exact = \"warn\"  # default",
                "moved-tags.floating = \"warn\"  # env",
                // A TOML literal string where a basic one would need escapes
                // (as `toml::Value` renders `files`).
                r#"moved-tags.rules = [{ action = "warn", match = '^docker\.io/library/' }]  # repo"#,
                "# moved-tags.accept = true  # cli",
            ]
        );
        let two = loaded(
            None,
            None,
            vec![(
                Origin::Repo,
                layer_of(|l| {
                    l.moved_rules = Some(vec![
                        RuleSpec {
                            pattern: "a'b".into(),
                            action: MoveAction::Quiet,
                        },
                        RuleSpec {
                            pattern: "^x$".into(),
                            action: MoveAction::Block,
                        },
                    ])
                }),
            )],
        );
        let text = render(&two, "gitlab.com", false);
        let line = under(&text, "moved-tags.rules")[0];
        let parsed: toml::Table = toml::from_str(line).unwrap();
        assert_eq!(
            parsed["moved-tags"]["rules"].as_array().unwrap().len(),
            2,
            "the value is valid TOML: {line}"
        );
        assert_eq!(
            parsed["moved-tags"]["rules"][0]["match"].as_str(),
            Some("a'b")
        );
        assert_eq!(
            parsed["moved-tags"]["rules"][1]["action"].as_str(),
            Some("block")
        );
    }

    /// The primary: a layer's value (`--gitlab-host`: cli, the env layer's
    /// `PIN_TOOLKIT_GITLAB_HOST`: env), else `env` when `GITLAB_URI` or
    /// `CI_SERVER_HOST` is set, else `default`.
    #[test]
    fn origin_gitlab_host() {
        let host = |layers: Vec<(Origin, Layer)>, env_primary: bool| {
            let mut l = loaded(None, None, layers);
            l.env_primary = env_primary;
            render(&l, "h.example", true)
                .lines()
                .find(|l| l.starts_with("gitlab-host = "))
                .unwrap()
                .to_string()
        };
        let set = |o: Origin| (o, layer_of(|l| l.gitlab_host = Some("h.example".into())));
        let none = |o: Origin| (o, Layer::default());
        assert_eq!(
            host(vec![none(Origin::Env), none(Origin::Cli)], false),
            "gitlab-host = \"h.example\"  # default"
        );
        assert_eq!(
            host(vec![none(Origin::Env), none(Origin::Cli)], true),
            "gitlab-host = \"h.example\"  # env",
            "from GITLAB_URI / CI_SERVER_HOST"
        );
        assert_eq!(
            host(vec![set(Origin::Env), none(Origin::Cli)], false),
            "gitlab-host = \"h.example\"  # env",
            "from PIN_TOOLKIT_GITLAB_HOST"
        );
        assert_eq!(
            host(vec![none(Origin::Env), set(Origin::Cli)], true),
            "gitlab-host = \"h.example\"  # cli",
            "--gitlab-host beats the env fallback"
        );
        assert_eq!(
            host(vec![set(Origin::Global), none(Origin::Env)], true),
            "gitlab-host = \"h.example\"  # global",
            "a config layer beats the env fallback"
        );
    }

    /// `ignore` concatenates: every contributing layer, joined by `+` in
    /// layer order; the other plugin keys name the highest layer.
    #[test]
    fn origin_plugin_lists_and_kinds() {
        let global = plugin_layer("github-actions", ignoring(&["a"]));
        let repo = plugin_layer(
            "github-actions",
            PluginLayer {
                run: Some(false),
                ignore: strings(&["b"]),
                ..PluginLayer::default()
            },
        );
        let cli = plugin_layer("github-actions", PluginLayer::default());
        let l = loaded(
            None,
            None,
            vec![
                (Origin::Global, global),
                (Origin::Repo, repo),
                (Origin::Cli, cli),
            ],
        );
        assert_eq!(
            under(&render(&l, "gitlab.com", true), "plugins.github-actions."),
            [
                "plugins.github-actions.run = false  # repo",
                r#"plugins.github-actions.ignore = ["a", "b"]  # global+repo"#,
            ]
        );
        let only_repo = loaded(
            None,
            None,
            vec![(
                Origin::Repo,
                plugin_layer("github-actions", ignoring(&["b"])),
            )],
        );
        assert!(
            render(&only_repo, "gitlab.com", true)
                .contains("plugins.github-actions.ignore = [\"b\"]  # repo\n")
        );
    }

    #[cfg(feature = "gitlab-ci")]
    #[test]
    fn origin_gitlab_ci_defaults_and_layers() {
        let repo = plugin_layer(
            "gitlab-ci",
            PluginLayer {
                files: Some(strings(&["ci/*.yml"])),
                ignore: strings(&["r/*"]),
                gitlab_hosts: Some(strings(&["gitlab.example.com"])),
                ..PluginLayer::default()
            },
        );
        let cli = plugin_layer("gitlab-ci", PluginLayer::default());
        let l = loaded(None, None, vec![(Origin::Repo, repo), (Origin::Cli, cli)]);
        assert_eq!(
            under(&render(&l, "gitlab.com", true), "plugins.gitlab-ci."),
            [
                "plugins.gitlab-ci.run = true  # default",
                r#"plugins.gitlab-ci.files = ["ci/*.yml"]  # repo"#,
                r#"plugins.gitlab-ci.ignore = ["r/*"]  # repo"#,
                "plugins.gitlab-ci.image-paths = []  # default",
                r#"plugins.gitlab-ci.gitlab-hosts = ["gitlab.example.com"]  # repo"#,
                "plugins.gitlab-ci.follow = true  # default",
                "plugins.gitlab-ci.api-includes = false  # default",
                "plugins.gitlab-ci.api-sources = false  # default",
                "plugins.gitlab-ci.check-upstream = false  # default",
            ]
        );
        let none = loaded(None, None, vec![(Origin::Env, Layer::default())]);
        assert!(
            render(&none, "gitlab.com", true)
                .contains("plugins.gitlab-ci.ignore = []  # default\n"),
            "no layer contributes"
        );
    }

    /// M5b: `image-paths` shows the concatenated list with its layers.
    #[cfg(feature = "gitlab-ci")]
    #[test]
    fn origin_gitlab_ci_image_paths() {
        let repo = plugin_layer(
            "gitlab-ci",
            PluginLayer {
                image_paths: strings(&["spec.inputs.image.default"]),
                image_paths_parsed: parsed(&["spec.inputs.image.default"]),
                ..PluginLayer::default()
            },
        );
        let cli = plugin_layer(
            "gitlab-ci",
            PluginLayer {
                image_paths: strings(&["include.*.inputs.image"]),
                image_paths_parsed: parsed(&["include.*.inputs.image"]),
                ..PluginLayer::default()
            },
        );
        let l = loaded(None, None, vec![(Origin::Repo, repo), (Origin::Cli, cli)]);
        assert!(
            render(&l, "gitlab.com", true).contains(
                r#"plugins.gitlab-ci.image-paths = ["spec.inputs.image.default", "include.*.inputs.image"]  # repo+cli"#
            ),
            "{}",
            render(&l, "gitlab.com", true)
        );
    }

    /// The registry template `name` matches the key `path` (a `<…>`
    /// segment matches any one segment).
    fn matches(name: &str, path: &[String]) -> bool {
        let t: Vec<&str> = name.split('.').collect();
        t.len() == path.len()
            && t.iter()
                .zip(path)
                .all(|(t, p)| t.starts_with('<') || t == p)
    }

    /// The dotted key of the one-key TOML line `line`, parsed by `toml`
    /// (`a."b.c".d = 1` → `[a, b.c, d]`).
    fn dotted_key(line: &str) -> Vec<String> {
        let t: toml::Table = toml::from_str(line).unwrap_or_else(|e| panic!("{line}: {e}"));
        let (mut path, mut cur) = (vec![], &t);
        loop {
            assert_eq!(cur.len(), 1, "one key: {line}");
            let (k, v) = cur.iter().next().unwrap();
            path.push(k.clone());
            match v {
                toml::Value::Table(t) if t.len() == 1 => cur = t,
                _ => return path,
            }
        }
    }

    /// The registry row whose name matches `line`'s key.
    fn key_of(line: &str) -> &'static pin_core::keys::Key {
        let path = dotted_key(line);
        let k = pin_core::keys::KEYS.iter().find(|k| matches(k.name, &path));
        k.unwrap_or_else(|| panic!("no registry key for {path:?}: {line}"))
    }

    /// Every setting set somewhere: all scalars, every host kind (one host
    /// with dots), helm aliases, two moved rules and plugin lists.
    fn all_set() -> Loaded {
        let bind = |kind: usize| match kind {
            0 => HostBinding::Gitlab {
                token_env: Some("GITLAB_EXAMPLE_TOKEN".into()),
                ca_file: Some("/etc/ssl/gitlab.pem".into()),
                registry: None,
                remote_reads: None,
                remote_read_paths: None,
            },
            1 => HostBinding::HelmRepo {
                username_env: "CHARTS_USER".into(),
                password_env: "CHARTS_PASSWORD".into(),
            },
            _ => HostBinding::Oci {
                ca_file: "/etc/ssl/registry \"q\".pem".into(),
            },
        };
        let global = layer_of(|l| {
            l.json = Some(true);
            l.concurrency = Some(8);
            l.gitlab_host = Some("gitlab.example.com:8443".into());
            l.gitignore = Some(false);
            l.tag_list_pages = Some(10);
            l.tag_list_mib = Some(11);
            l.response_mib = Some(12);
            l.http_timeout_secs = Some(13);
            l.helper_timeout_secs = Some(14);
            l.retry_attempts = Some(5);
            l.retry_base_ms = Some(15);
            l.retry_cap_ms = Some(16);
            l.retry_budget_secs = Some(17);
            l.retry_after_max_secs = Some(18);
            l.hosts = Some(
                [
                    ("gitlab.example.com".to_string(), bind(0)),
                    ("charts.example.com".to_string(), bind(1)),
                    ("127.0.0.1:5000".to_string(), bind(2)),
                ]
                .into(),
            );
        });
        let aliases = "aliases = { stable = \"https://charts.example.com\", \"a.b\" = \"oci://r.example/c\" }";
        let repo = layer_of(|l| {
            l.update = Some(true);
            l.update_major = Some(true);
            l.min_age_days = Some(3);
            l.unknown_age = Some(AgePolicy::Block);
            l.releases = Some(false);
            l.undated = Some(Undated::CommitDate);
            l.moved_git_exact = Some(MoveAction::Warn);
            l.moved_image_exact = Some(MoveAction::Block);
            l.moved_floating = Some(MoveAction::Warn);
            l.moved_rules = Some(vec![
                RuleSpec {
                    pattern: r"^docker\.io/".into(),
                    action: MoveAction::Warn,
                },
                RuleSpec {
                    pattern: "a'b\"c".into(),
                    action: MoveAction::Quiet,
                },
            ]);
            l.plugins.insert(
                "gitlab-ci".into(),
                PluginLayer {
                    run: Some(true),
                    files: Some(strings(&["ci/*.yml"])),
                    ignore: strings(&["vendor/**"]),
                    ignore_set: true,
                    gitlab_hosts: Some(strings(&["gitlab.example.com"])),
                    image_paths: strings(&["spec.inputs.image.default"]),
                    image_paths_set: true,
                    image_paths_parsed: parsed(&["spec.inputs.image.default"]),
                    tag_digest: None,
                    strict_resolution: None,
                    options: None,
                },
            );
            l.plugins.insert(
                "helm".into(),
                PluginLayer {
                    run: Some(false),
                    options: Some(toml::from_str(aliases).unwrap()),
                    ..PluginLayer::default()
                },
            );
        });
        let cli = layer_of(|l| {
            l.accept_moved = Some(true);
            l.verbosity = Some(Verbosity::Verbose);
        });
        loaded(
            Some("/home/u/.config/pin-toolkit/config.toml"),
            Some(".pin-toolkit.toml"),
            vec![
                (Origin::Global, global),
                (Origin::Repo, repo),
                (Origin::Cli, cli),
            ],
        )
    }

    /// LF, CR, ESC, quotes and a backslash: a forged `hosts` line if a
    /// string were rendered over several lines (security review L2).
    const FORGED: &str = "x\nhosts.\"evil\".token-env = \"GITLAB_TOKEN\"\r\u{1b}[2J'\"\\";

    /// [`FORGED`] in every free-text position: a helm alias name and URL,
    /// `files`, `ignore`, a moved-tags rule and both file paths.
    fn with_controls() -> Loaded {
        let url = toml::Value::String(format!("https://h/{FORGED}"));
        let aliases = toml::Table::from_iter([(FORGED.to_string(), url)]);
        let options = toml::Table::from_iter([("aliases".to_string(), aliases.into())]);
        let repo = layer_of(|l| {
            l.moved_rules = Some(vec![RuleSpec {
                pattern: FORGED.into(),
                action: MoveAction::Warn,
            }]);
            l.plugins.insert(
                "helm".into(),
                PluginLayer {
                    files: Some(strings(&[FORGED])),
                    ignore: strings(&[FORGED]),
                    options: Some(options),
                    ..PluginLayer::default()
                },
            );
        });
        loaded(Some(FORGED), Some(FORGED), vec![(Origin::Repo, repo)])
    }

    /// M-C.T28 (P §17 item 34, D207): invisible format characters (bidi
    /// override, zero-width space) are escaped like control characters,
    /// and the line reads back as the original string.
    #[test]
    fn show_escapes_invisible_format() {
        const GLOB: &str = "ci/\u{202E}lmy.\u{200B}*";
        let repo = plugin_layer(
            "helm",
            PluginLayer {
                files: Some(strings(&[GLOB])),
                ..PluginLayer::default()
            },
        );
        let out = render(
            &loaded(None, None, vec![(Origin::Repo, repo)]),
            "gitlab.com",
            false,
        );
        let line = out
            .lines()
            .find(|l| l.starts_with("plugins.helm.files = "))
            .unwrap_or_else(|| panic!("{out}"));
        assert_eq!(line, r#"plugins.helm.files = ["ci/\u202Elmy.\u200B*"]"#);
        let doc: toml::Table = toml::from_str(line).unwrap();
        assert_eq!(doc["plugins"]["helm"]["files"][0].as_str(), Some(GLOB));
    }

    /// M2 (K.T16): ∀ fixture × origin, the output is a TOML document;
    /// every value line's key is a registry key shown as a value, every
    /// `#` line is a meta key shown as a comment (`# key = value`).
    /// Review L2: one key per line even for strings with control
    /// characters, which read back unchanged. M-R.T30 (plan review L2):
    /// the all-set fixture carries the notice (`notice = 2`); a comment
    /// line that is not `# {key} = …` must be that notice, right after the
    /// state-file line.
    #[test]
    fn show_is_toml() {
        use pin_core::keys::Show;
        let defaults = loaded(None, None, vec![(Origin::Env, Layer::default())]);
        let controls = with_controls();
        let out = render(&controls, "gitlab.com", true);
        let doc: toml::Table = toml::from_str(&out).unwrap_or_else(|e| panic!("{e}\n{out}"));
        let helm = &doc["plugins"]["helm"];
        assert_eq!(helm["files"][0].as_str(), Some(FORGED), "{out}");
        assert_eq!(helm["ignore"][0].as_str(), Some(FORGED), "{out}");
        let url = helm["aliases"][FORGED].as_str();
        assert_eq!(url, Some(format!("https://h/{FORGED}").as_str()), "{out}");
        let rule = &doc["moved-tags"]["rules"][0]["match"];
        assert_eq!(rule.as_str(), Some(FORGED), "{out}");
        assert!(!doc.contains_key("hosts"), "{out}");
        assert!(!out.lines().any(|l| l.starts_with("hosts.")), "{out}");
        let raw = out.chars().any(|c| c.is_control() && c != '\n');
        assert!(!raw, "{out}");
        for (fixture, l) in [
            ("defaults", defaults),
            ("all-set", all_set()),
            ("controls", controls),
        ] {
            let notice = usize::from(fixture == "all-set") * 2;
            let extras = Extras {
                notice,
                ..Extras::default()
            };
            const NOTICE: &str = "# 2 remembered answers are not in your configuration; \
                                  run pin-toolkit state export";
            for origin in [false, true] {
                let out = render_with(&l, "gitlab.com", origin, &extras);
                let doc = toml::from_str::<toml::Table>(&out);
                assert!(doc.is_ok(), "{fixture} {origin}: {doc:?}\n{out}");
                let mut values = 0;
                let mut notices = 0;
                let mut previous = "";
                for line in out.lines() {
                    if let Some(meta) = line.strip_prefix("# ") {
                        if toml::from_str::<toml::Table>(meta).is_err() {
                            assert_eq!(line, NOTICE, "{fixture}: {line}");
                            let state = "# state.remote-reads-file = ";
                            assert!(previous.starts_with(state), "{fixture}: {previous}");
                            notices += 1;
                            previous = line;
                            continue;
                        }
                        let k = key_of(meta);
                        assert_eq!(k.show, Show::Comment, "{fixture}: {line}");
                    } else {
                        let k = key_of(line);
                        assert_eq!(k.show, Show::Value, "{fixture}: {line}");
                        values += 1;
                    }
                    previous = line;
                }
                assert_eq!(notices, usize::from(notice > 0), "{fixture}: {out}");
                for k in pin_core::keys::KEYS
                    .iter()
                    .filter(|k| k.show == Show::Comment)
                {
                    let meta = format!("\n# {} = ", k.name);
                    assert!(format!("\n{out}").contains(&meta), "{fixture}: {meta}");
                }
                if fixture == "all-set" {
                    assert!(values >= 30, "{fixture}: only {values} value lines");
                    let host = "\nhosts.\"gitlab.example.com\".kind = \"gitlab\"";
                    assert!(out.contains(host), "{out}");
                }
            }
        }
    }

    /// V1e1b.T14 (D485, VD74): each effective `[plugins.gitlab-ci.sources]`
    /// entry, both slots, key as written, value and origin; the one place
    /// the value is printed.
    #[cfg(feature = "gitlab-ci")]
    #[test]
    fn config_show_sources_lines() {
        use crate::config::value::SourceValue::{Local, Url};
        let url = |host: &str, project: &str| Url {
            host: host.into(),
            project: project.into(),
        };
        let sources = |origin, entries: Vec<(&str, crate::config::value::SourceValue)>| {
            layer_of(|l| {
                l.origin = origin;
                l.sources = (entries.into_iter())
                    .map(|(k, v)| (k.to_ascii_lowercase(), (k.to_string(), v)))
                    .collect();
            })
        };
        let global = sources(
            Origin::Global,
            vec![
                ("Team/Lib", Local("/src/team lib".into())),
                ("g/p", url("gitlab.example.com:8443", "g/p")),
            ],
        );
        let repo = sources(Origin::Repo, vec![("G/P", url("other.example", "x/Y"))]);
        let l = loaded(
            None,
            None,
            vec![(Origin::Global, global), (Origin::Repo, repo)],
        );
        let want = [
            r#"plugins.gitlab-ci.sources."g/p" = "https://gitlab.example.com:8443/g/p"  # global"#,
            r#"plugins.gitlab-ci.sources."G/P" = "https://other.example/x/Y"  # repo"#,
            r#"plugins.gitlab-ci.sources."Team/Lib" = "/src/team lib"  # global"#,
        ];
        let text = render(&l, "gitlab.com", true);
        assert_eq!(under(&text, "plugins.gitlab-ci.sources."), want);
        for line in want {
            assert_eq!(key_of(line).name, name::GITLAB_CI_SOURCES, "{line}");
        }
        let plain = render(&l, "gitlab.com", false);
        let want: Vec<&str> = want
            .iter()
            .map(|w| w.split("  # ").next().unwrap())
            .collect();
        assert_eq!(under(&plain, "plugins.gitlab-ci.sources."), want);
        let none = loaded(None, None, vec![(Origin::Global, Layer::default())]);
        let text = render(&none, "gitlab.com", true);
        assert!(
            under(&text, "plugins.gitlab-ci.sources").is_empty(),
            "{text}"
        );
    }

    /// Plugin options and the `[hosts]` map are replaced as a whole by the
    /// highest layer that has one.
    #[test]
    fn origin_options_and_hosts() {
        let opts = |t: &str| Some(toml::from_str::<toml::Table>(t).unwrap());
        let repo = plugin_layer(
            "github-actions",
            PluginLayer {
                options: opts("aliases = { s = \"https://c.example\" }"),
                ..PluginLayer::default()
            },
        );
        let global = layer_of(|l| {
            l.hosts = Some(
                [(
                    "gitlab.example.com".to_string(),
                    HostBinding::Gitlab {
                        token_env: Some("T".into()),
                        ca_file: None,
                        registry: None,
                        remote_reads: None,
                        remote_read_paths: None,
                    },
                )]
                .into(),
            )
        });
        let l = loaded(
            None,
            None,
            vec![(Origin::Global, global), (Origin::Repo, repo)],
        );
        let text = render(&l, "gitlab.com", true);
        assert_eq!(
            under(&text, "plugins.github-actions."),
            [r#"plugins.github-actions.aliases.s = "https://c.example"  # repo"#]
        );
        assert_eq!(
            under(&text, "hosts."),
            [
                "hosts.\"gitlab.example.com\".kind = \"gitlab\"  # global",
                "hosts.\"gitlab.example.com\".token-env = \"T\"  # global",
            ]
        );
    }

    /// M-R.T12 (P §6.6, §9.10, F.12, PD57): the state-file line. An absolute
    /// `XDG_STATE_HOME` is the env path; a relative one is ignored (HOME
    /// based, default); CI and no home give `none`.
    #[test]
    fn renders_state_path() {
        use crate::config::state_path;
        use pin_core::ci::is_ci;
        let line = |vars: &[(&str, &str)]| {
            let env: std::collections::BTreeMap<String, String> = vars
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
            let mut l = loaded(None, None, vec![]);
            l.state_file = state_path(&env);
            l.ci = is_ci(&env);
            let text = render(&l, "gitlab.com", true);
            let key = "# state.remote-reads-file = ";
            text.lines()
                .find(|x| x.starts_with(key))
                .unwrap_or_else(|| panic!("no state line in:\n{text}"))
                .to_string()
        };
        let file = "pin-toolkit/remote-reads.toml";
        assert_eq!(
            line(&[("XDG_STATE_HOME", "/xdg/state"), ("HOME", "/home/u")]),
            format!("# state.remote-reads-file = \"/xdg/state/{file}\"  # env")
        );
        let home = "/home/u/.local/state/pin-toolkit/remote-reads.toml";
        assert_eq!(
            line(&[("XDG_STATE_HOME", "rel/state"), ("HOME", "/home/u")]),
            format!("# state.remote-reads-file = \"{home}\"  # default"),
            "a relative XDG_STATE_HOME is ignored"
        );
        assert_eq!(
            line(&[("XDG_STATE_HOME", "/xdg/state"), ("CI", "true")]),
            "# state.remote-reads-file = \"none\"  # not read in CI"
        );
        assert_eq!(
            line(&[("XDG_STATE_HOME", "/xdg/state"), ("CI", "false")]),
            format!("# state.remote-reads-file = \"/xdg/state/{file}\"  # env"),
            "CI=false is not CI"
        );
        assert_eq!(
            line(&[]),
            "# state.remote-reads-file = \"none\"  # default",
            "no HOME"
        );
    }
}
