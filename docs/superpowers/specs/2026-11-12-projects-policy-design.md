# Projects, group config, pinning policy and verbosity: design

Status: draft for owner review · 2026-11-12 · branch `vars` (code = `fda6286`, DF1 latest)
Main spec: `docs/superpowers/specs/2026-11-09-pin-toolkit-design.md` ("spec", D1–D72).
Sibling: `docs/superpowers/specs/2026-11-12-variable-resolution-design.md` ("variable design",
VD1–VD32). It depends on §5 (project boundary), §8.2 (`where`), §8.9 (decision interface),
§9.6 (`follow`) and §10 (diagnostics) of this document.
Owner input: `.superpowers/sdd/2026-11-12-variables/notes.md`, "round 2" and "round 2b".

Decisions in this document are numbered **PD1…**. On acceptance they get D-numbers after the
variable design's block. "Designer's call" marks a decision the owner did not make, with a
one-line reason. Everything else traces to the owner notes or the spec.

---

## 0. Summary

1. **Project** = one git repository (a directory with a `.git` entry, directory or file). A run
   finds every project below its walk start. Each project gets its own config, its own globs
   (relative to its own root), its own policy and its own pass. Rows stay one flat list; paths
   stay relative to the current directory. JSON gains `projects` and `warnings`.
2. **Group config**: a `.pin-toolkit.toml` in a non-repository directory above a project, below
   `$HOME`, owned by the current user. Same schema as a repo config. Layers:
   `default < global < group (outer…inner) < repo < env < cli`.
3. **One central defaults module** `crates/pin-toolkit/src/defaults.rs`. Code, `config show`
   and the README defaults block read it. A test compares the README block with
   `config show`.
4. **Pinning policy** `[pin]` (settings for every reference) plus `[[pin.rules]]` (settings
   for a category). Selectors: `what` (plugin or plugin:kind), `where` (`literal`, `variable`,
   `variable-part`; reserved `input-default`, `recipe`), `whose` (`own`, `third-party`).
   Settings: `style` (`digest`, `version`, `off`), `update`, `update-major`, `min-age-days`,
   `release-age-unknown`. The more specific rule wins. Env and CLI beat files, as today.
   `[update]`, `[release_age]` and `kinds` are removed.
5. **Verbosity**: `quiet < default < verbose < debug`. Four stderr classes: error, warning,
   note, debug. JSON stdout never depends on verbosity. Warnings never change the exit code.

---

## 1. Intent

The owner runs pin-toolkit in a **group folder**: a directory holding many clones. Today
(verified on the DF1 build) such a run walks every repository but treats the group folder as
one repository. Globs match from the group folder, so `a/.gitlab/ci/x.yml` is missed. Each
repository's `.pin-toolkit.toml` is ignored. The owner wants each repository handled as if the
tool ran inside it, plus a shared config for the whole group.

The variable design adds new places where a pin can be written (variable definitions). The
owner agreed to make "what gets pinned, how, and with which update policy" a category table,
not a growing set of booleans. The same owner round asked for verbosity levels so that new
warnings ("external include could not be read") have a defined home. And the owner wants every
default in one place.

## 2. Goals, non-goals, anti-goals

Goals

- G1. A run from a group folder gives, per repository, the same rows as a run inside that
  repository with `--repo-root` (same files, same config, same decisions), group config aside.
- G2. A group config applies to every repository below it. Each repository overrides it.
- G3. One rule table decides style and update policy per reference category. The common case
  stays one line (`[pin] update = true`).
- G4. Every user-visible default is defined once.
- G5. Four verbosity levels with a fixed message inventory; warnings visible in JSON.
- G6. A single-repository run without new config keys prints the same human report as today.

Non-goals

- N1. No parallel execution of projects (sequential; §5.9).
- N2. No new report status, no per-row `where`/`whose`/`style` keys in JSON.
- N3. No `--strict` (warnings → exit code). See §10.5.
- N4. No group layer in the global config and no `[pin]` in the global config.
- N5. No converting branch refs or floating component versions to tags under `style = version`
  (§8.7).
- N6. No compatibility layer for `[update]`, `[release_age]`, `kinds`, `--kind` (D33).

Anti-goals (must not happen)

- A1. A config file written by another user changes a run.
- A2. A group or repo config sets credentials, the primary GitLab host, `json` or
  `concurrency` (spec §7.3).
- A3. Variables, globs or config leak from one repository into another.
- A4. Any verbosity level changes stdout in `--json` mode, or the exit code.
- A5. A debug or verbose line contains a secret (D66 allow-list stays).
- A6. `style = version` removes an existing digest as a side effect.

## 3. Constraints

| Constraint | Source | Consequence here |
|---|---|---|
| Git root = first ancestor with a `.git` entry (dir or file) | spec §6.3, `walk::git_root` | a project root is the same test |
| Globs (`globset`, `literal_separator`) match the path relative to the git root | spec §6.3, D62 | relative to the **file's own** project root |
| Display paths relative to cwd for walked files, as passed for explicit ones | spec §6.3 | unchanged; rows need no project prefix |
| Repo config and repository content are untrusted | spec §7.3 | group/repo cannot set `hosts`; non-repo config files need an owner check (§6.4) |
| `json`, `concurrency`, `[hosts]` are global-only | spec §7.1, `repo::GLOBAL_ONLY` | also forbidden in group configs |
| Fatal → stdout empty, exit 2, also with `--json` | D43 | config errors stay fatal (§5.8) |
| Exit 0/1/2 = `Report::exit_code(check)` | spec §6.5 | computed once over the merged report |
| `--debug` is not a config key and changes no stdout | D66 | `verbosity` config key excludes `debug` |
| Presence-only flags, no `--no-*` twins | T-D8 | `-q`, `-v`, `--no-follow`, `--pin` |
| Unknown `PIN_TOOLKIT_*` only warns | spec §7.1 | new vars added to `KNOWN_VARS` |
| No real users yet | D33 | old keys are removed, not aliased |
| One file = one plugin; scan pure; resolve via `Ctx` | D10, D11, D38 | policy lookups go through `Ctx` |
| `ignore` crate: a nested `.git` stops the parent's `.gitignore`/`info/exclude`; `.ignore` crosses | `ignore` 0.4.34 `dir.rs` (`stops_at_git_dir`) | per-project gitignore is already what the walker does |

## 4. Approaches considered

### 4.1 Project boundary

| | A. One project per run (today) | B. One project per git repo found (**pick**) | C. One project per directory with a `.pin-toolkit.toml` |
|---|---|---|---|
| Group folder run | misses files, wrong config | same as per-repo runs | depends on where files happen to be |
| Variable scope | crosses repos | one repo (owner: "variables never cross repos") | arbitrary |
| Cost | none | discovery + per-project config load | same as B |

B is the owner's decision (round 2).

### 4.2 Group config lookup ceiling

| | Walk start only | Filesystem root | **Strictly below `$HOME`, owner-checked (pick)** |
|---|---|---|---|
| Same result from `G` and from `G/a` | no | yes | yes |
| `/tmp`, `/builds` (shared CI volumes) | n/a | read: another job can drop a policy file | never read |
| Server group folders outside `$HOME` | yes | yes | no (Q3) |

Designer's call (PD8): the owner's use case is a developer machine. `$HOME` is the one place
where only the user writes. The owner check catches files created by `sudo` or other users.

### 4.3 Rule precedence across layers

| | Layer first (closest layer decides, specificity inside) | **Specificity first in files, env/CLI above (pick)** | Specificity first everywhere (CSS) |
|---|---|---|---|
| Group `whose = third-party, min-age-days = 7`, repo `[pin] min-age-days = 1` | third-party gets 1 | third-party gets 7 | 7 |
| `--update` vs repo rule `whose = own, update = false` | CLI wins | CLI wins | repo wins (breaks "CLI wins") |
| Owner wording "more specific rule wins" | only inside one file | yes, across files | yes |

Designer's call (PD13): it is the owner's principle literally, group rules act as a floor a repo
must override explicitly (an equally specific rule), and env/CLI keep today's "always wins".
Q1 asks the owner to confirm.

### 4.4 Rule table shape

| | `[pin.<selector-string>]` tables | **`[pin]` + `[[pin.rules]]` (pick)** | Booleans per category (`variable-part = false`) |
|---|---|---|---|
| Common case | `[pin."*"] update = true` | `[pin] update = true` | `[update] enabled = true` |
| New dimension later | new selector grammar | new optional key | new key per value |
| Readability | parse a string | plain TOML | fine until dimensions combine |

### 4.5 Verbosity transport

| | Each module prints | **Collect diagnostics, render once (pick)** |
|---|---|---|
| JSON `warnings` | impossible | free |
| Dedup ("include x unreadable" × 5 files) | no | yes |
| Ordering in tests | racy under concurrency | sorted |

Debug lines keep the existing live `Trace` (they must show where a slow run waits, D66).

---

## 5. Projects

### 5.1 Definitions

- **Project root**: a directory `R` that contains an entry named `.git` (directory, file or
  symlink; existence is the test, as in `walk::git_root`). This covers clones, worktrees and
  submodules (`.git` file with `gitdir:`). `.jj` alone does not make a project.
- **Loose project**: when a walk base (cwd, `--repo-root` target or explicit directory) is not
  inside any git repository, its files outside every nested repository belong to a loose
  project rooted at that base. An explicit file outside every repository belongs to a loose
  project rooted at its parent directory, or at the cwd loose project if it lies below cwd.
- **Project of a file** `f`: the innermost project root among the ancestors of `f`; if none,
  its loose project. Unique, independent of how `f` was reached (walk or explicit path).
- **rel(f)**: the path of `f` relative to its project root, `/`-separated. Globs match `rel(f)`.

### 5.2 Discovery

1. Walk bases as today (spec §6.3, D62): cwd; the git root of cwd with `--repo-root`; each
   explicit directory. The walker settings are today's (`hidden(false)`, `.git` filtered).
2. While walking, every directory `D ≠ base` with a `.git` entry is recorded as a project root.
   The walk continues into `D`. The `ignore` crate already stops the parent's `.gitignore` at
   `D` (it treats `D` as a new repository); `.ignore` files still cross, as today.
3. A nested repository hidden by its parent's `.gitignore` is not discovered (the walker never
   enters it). With `--no-gitignore` it is.
4. Each walked file is assigned to its project (§5.1).
5. Nested projects are included (owner: "every git repo found by the walk"). This includes
   submodules and vendored clones that are not git-ignored (PD2; risk R2; Q2).
6. A project's file set never contains a file of a nested project. Variable-design consequence:
   `ProjectFiles::get(rel)` also refuses paths inside a nested project root (GitLab cannot read
   files of a submodule either) (PD3).

### 5.3 Per-project `walk.gitignore`

`walk.gitignore` folds per project (§6). Discovery walks with the **start project's** value (the
project containing the walk base). After configs are loaded (§5.8), every project whose own
value differs is walked again from its root with its own value, pruning nested project roots;
the result replaces its files from the first walk (PD4: "own config" must include the walk
setting; a repo with `gitignore = false` works the same from the group folder).

### 5.4 Explicit paths

- Explicit file: project per §5.1, so it is pinned with **its own** project's config. This
  resolves spec §14.1 carry-over "explicit out-of-root path uses cwd repo's config".
- Explicit directory: a walk base (§5.2). Files directly in it belong to its enclosing project
  (possibly rooted above the directory, like a subdirectory run today).
- Dedup by normalised path as today; the display rule for duplicates is unchanged.
- `--repo-root` keeps D62: no PATHS; the walk starts at the git root of cwd (or cwd when not in
  a repository); nested projects below it are discovered as in §5.2.

### 5.5 Display

- File display: unchanged (relative to cwd for walked files, as passed for explicit files).
  Files of project `a` display as `a/…`, so rows need no prefix.
- Project display: the root relative to cwd, lexically (`.`, `a`, `..`, `../b`).

### 5.6 Report

- Rows: one flat list, sorted by display as today.
- Human: after the total line and the per-plugin lines, one line per project **only when the
  run has more than one project**: `project {display}: pinned: {n}, ok: {n}, updated: {n},
  skipped: {n}, unresolved: {n}` (`{display}` escaped). Then the follow-ups. A one-project run
  prints exactly today's text (G6, PD7).
- JSON (additive, `schema_version` stays 1, as VD20): top-level `projects`, always present:
  `[{"root": "<display>", "group_files": ["<display>", …], "repo_file": "<display>" | null,
  "summary": {…}}]`, sorted by `root`. Top-level `warnings` (§10.4).
- `plugins` keyset = union of the plugins enabled in any project (D46 per run).
- Per-plugin lines (`ran`) = plugins that ran in any project.

### 5.7 Exit codes

One merged report, one `Report::exit_code(check)` (spec §6.5). This equals the maximum of the
per-project codes, because each condition (any error; any unresolved; check and any change) is
an existential over rows and errors. No new rule.

### 5.8 Config loading and errors

Order: discovery walk → load every project's config (§6) → per-project re-walk (§5.3) → route
→ run. All configs are loaded before any network call. A config error in any project is
**fatal** as today (exit 2, stdout empty, message names the file) (PD5: keeps D43 and the
"validate before work" rule; one broken repository is fixed or bypassed with `--no-config`).
A group file shared by many projects is parsed once.

### 5.9 Execution and shared state

- Projects run one after another, sorted by root display; inside a project, as today
  (VD15: concurrency per plugin pass) (PD6: deterministic, and the shared memo serves later
  projects).
- Per run (shared): `ResolverEnv` (registry and GitLab base URLs, credentials, network trace),
  the lookup memo, the OCI client, the GitLab client cache keyed by host. GitLab clients are
  built for the union of all projects' resolve sets.
- Per project: the effective config, `Policy` (§8), the resolve set
  (`{primary} ∪ plugins.gitlab-ci.gitlab-hosts`; `Ctx::gitlab_enabled` checks it), the plan
  (enabled plugins, selections, globs), the routes.
- Credentials gating (D31, D37, D45) depends on the primary host, env and global bindings only,
  so it is the same for every project.
- Memo keys must not depend on project policy. Any memoised value that depends on
  `allow_major` or `min_age_days` must carry them in its key (builder verifies; R5).
- `Mode::Config` and `plugins` do not walk (§6.6).

### 5.10 Notices across projects

Plan notices (`skipped (plugin helm not in this build)`) are printed once per run, deduplicated
by text.

---

## 6. Group config

### 6.1 Lookup

For a project with root `P` (loose projects too), the group chain is every directory `D` with:

1. `D` a proper ancestor of `P`;
2. `D` strictly below `$HOME` (`HOME` absolute, same rule as `config::global_path`; no `HOME`
   → no group layer);
3. `D` is not a project root (has no `.git` entry). Such directories are skipped and the
   search continues above them (PD9: a group folder is a directory of repositories, not a
   repository; the group above still applies to a submodule);
4. `D/.pin-toolkit.toml` exists.

Order: outermost first (lowest precedence), innermost last. `$HOME/.pin-toolkit.toml` is never
read (the global config is the user-wide place; PD8).

The walk start plays no role: running in `G`, `G/a` or `G/a/sub` gives `a` the same chain (G1).

### 6.2 Layers

```
default < global < group₁ (outermost) < … < groupₙ (innermost) < repo < env < cli
```

`Effective::fold(&[Layer])` is unchanged in shape; group layers are ordinary layers between
global and repo. Fold rules per key stay (spec §7.1): scalars last wins; `files`,
`gitlab-hosts` replaced; `ignore` concatenates; `image-paths` concatenates and dedups. New:
`pin.rules` concatenates (each rule keeps its layer rank, §8.4); `pin.own` concatenates and
dedups; `plugins.<id>.sources` (variable design) merges per key, last wins.

### 6.3 Schema

Same parser and schema as a repository config (`config::repo::parse`), `version = 1` required.
`GLOBAL_ONLY` keys are refused with the layer named:
``{path}: `hosts` is a global-only key; it is not allowed in a group config``
(repo files keep "…in a repository config").

Paths inside any config file (today none; `plugins.gitlab-ci.sources` values from the variable
design) are relative to the directory of the file that contains them. Globs (`files`) are
relative to the project root of the file being matched (PD10: a group's `files` must mean the
same thing in every repository).

### 6.4 Ownership check (security)

A config file that does not sit at a git root (group files, and a loose project's
`.pin-toolkit.toml`) must be owned by the effective user (Unix: `metadata.uid() ==
geteuid()`). Otherwise exit 2:
`pin-toolkit: {path}: not owned by the current user (a config file outside a git repository must be)`
(PD11). On non-Unix targets the check is skipped.

Threats and answers:

| Threat | Answer |
|---|---|
| Another user drops `/tmp/.pin-toolkit.toml` or `/builds/.pin-toolkit.toml` (shared runner volume) to turn pinning off or `--check` green | never read: outside `$HOME` (§6.1) |
| A root-owned or foreign file under `$HOME` | owner check, exit 2 |
| A group file sets credentials or the primary host | refused like in a repo config (§6.3); no new trust |
| Same-uid attacker | out of scope: it can edit the trusted global config too (spec §7.3) |
| Group config makes local and CI runs differ | inherent: CI clones one repository. Documented (R3) |

### 6.5 `--no-config`, `--config`, `PIN_TOOLKIT_CONFIG`

- `--no-config`: no group and no repo layers for any project. The global layer stays (today's
  rule for the global file is unchanged).
- `--config F` (must exist) / `PIN_TOOLKIT_CONFIG=F`: `F` replaces the group **and** repo layers
  of every project, origin label `repo` (PD12: "use this file instead of the discovered ones"
  is one rule; a mixed chain would be hard to predict). No owner check on `F` (argv and env
  are trusted, spec §7.3).

### 6.6 `config show`

- `pin-toolkit config show [PATH]` (PD14: new optional positional). Shows the project that
  contains `PATH` (default cwd), without walking.
- New line after `config.global-file`: `config.group-files = ["../.pin-toolkit.toml"]`
  (outermost first; `[]` when none).
- `--origin` labels: `default`, `global`, `group`, `repo`, `env`, `cli`. All group files share
  the label `group`; `config.group-files` names them (PD15: keeps the label set closed).
  Concatenated keys join contributing layers in order, e.g. `# group+repo`.

---

## 7. Central defaults

### 7.1 Place and shape

New module `crates/pin-toolkit/src/defaults.rs` (the composition root; it already owns
`known::KNOWN` for every plugin, built or not):

```rust
//! Every user-visible default. Code, `config show` and the README
//! defaults block read from here; changing a default is one line here
//! plus the README block (checked by tests/readme_defaults.rs).
use pin_core::policy::{BaseSettings, Settings, Style, Where, Whose};
use pin_core::run::AgePolicy;

pub enum Verbosity { Quiet, Default, Verbose, Debug }   // Debug only via --debug/PIN_TOOLKIT_DEBUG

/// A built-in rule; becomes a `Rule` of layer `default` (rank 0, class 0).
pub struct DefaultRule {
    pub what: Option<(&'static str, Option<&'static str>)>,   // (plugin, kind)
    pub where_: Option<Where>,
    pub whose: Option<Whose>,
    pub set: Settings,
}
impl DefaultRule { pub const ANY: DefaultRule = DefaultRule { what: None, where_: None, whose: None, set: Settings::NONE }; }

pub const CONCURRENCY: usize = 4;
pub const JSON: bool = false;
pub const GITIGNORE: bool = true;
pub const VERBOSITY: Verbosity = Verbosity::Default;
pub const GITLAB_HOST: &str = "gitlab.com";            // end of the D40 chain

/// `[pin]` defaults: every setting, so a decision is always complete.
pub const PIN: BaseSettings = BaseSettings {
    style: Style::Digest,
    update: false,
    update_major: false,
    min_age_days: 0,
    release_age_unknown: AgePolicy::Allow,
};
/// Default rules, lowest precedence among rules (layer `default`).
/// Empty: `variable-part` is on (owner, round 2b). Turning it off is this one line:
/// DefaultRule { where_: Some(Where::VariablePart), set: Settings { style: Some(Style::Off), ..Settings::NONE }, ..DefaultRule::ANY },
pub const RULES: &[DefaultRule] = &[];
/// Default `[pin] own` entries.
pub const OWN: &[&str] = &[];
/// Hosts that never become `own` implicitly (§8.3).
pub const NEVER_IMPLICITLY_OWN: &[&str] = &["gitlab.com"];

pub struct PluginDefaults {
    pub id: &'static str,
    pub run: bool,
    pub files: &'static [&'static str],
    pub follow: Option<bool>,      // None: the plugin has no such key
}
pub const PLUGINS: [PluginDefaults; 3] = [
    PluginDefaults { id: "gitlab-ci", run: true,
        files: &[".gitlab-ci.yml", "**/*.gitlab-ci.yml", ".gitlab/ci/**/*.yml"],
        follow: Some(true) },
    PluginDefaults { id: "helm", run: true, files: &[], follow: None },
    PluginDefaults { id: "github-actions", run: true, files: &[], follow: None },
];
pub fn plugin(id: &str) -> &'static PluginDefaults;   // panics on an id not in KNOWN (test-covered)
```

`Verbosity` lives in `pin-toolkit` (§10). The exact type names in `pin_core::policy` are in §8.9.

### 7.2 How plugins contribute

They do not. Plugin crates export facts only (kind ids, help, scanning, resolving). Removed:
`KindSpec::default_on` (a kind that should be off by default is one `RULES` line
`what = "<p>:<k>", style = off`), `PluginMeta::default_files`/`pin_gitlab_ci::DEFAULT_FILES`
(moved to `PLUGINS`), `config::DEFAULT_CONCURRENCY`, the `gitlab.com` literal of the host
chain, `Default for AgePolicy` and any `Default` on `UpdatePolicy` (PD16: without `Default` the
type checker rejects a default defined anywhere else). Structural empties (`ImagePaths`
empty, `RefPatterns` empty) are not defaults and stay.

Internal limits (retry caps, Hub limits, cooldowns, the version probe cap of §8.7) are
constants, not settings; they stay in their modules.

### 7.3 Consumers

- The `default` layer of `Effective::fold` is built from `defaults` only.
- `show::render` prints default values from the folded result, origin `default`. It uses
  `PLUGINS` instead of the hard-coded `id == "gitlab-ci"` (spec §14.1 carry-over).
- README: one fenced block between `<!-- defaults:begin -->` and `<!-- defaults:end -->` holding
  the exact output of `pin-toolkit config show` with no config files, empty environment,
  default build. Other README sections link to it instead of restating values.
- `tests/readme_defaults.rs` compares that block with a real run (HOME unset, no repo config,
  empty env). A unit test asserts `PLUGINS` ids = `KNOWN` ids, in order.

---

## 8. Pinning policy

### 8.1 TOML

```toml
[pin]                              # applies to every reference (a rule with no selector)
style = "digest"                   # "digest" | "version" | "off"
update = false                     # = --update
update-major = false               # = --update-major
min-age-days = 0                   # = --min-age-days
release-age-unknown = "allow"      # "allow" | "block"
own = ["registry.example.com", "gitlab.com/my-group"]   # extra `own` locations (§8.3)

[[pin.rules]]                      # a category: ≥ 1 selector, ≥ 1 setting
what = "gitlab-ci:include"         # "<plugin>" or "<plugin>:<kind>"
style = "off"

[[pin.rules]]
whose = "third-party"              # "own" | "third-party"
min-age-days = 7

[[pin.rules]]
where = "variable-part"            # "literal" | "variable" | "variable-part"
style = "off"
```

Validation (exit 2, message names the file and key, e.g. `pin.rules[1].where`):

- unknown keys (`deny_unknown_fields`); wrong types;
- `what`: unknown plugin or kind → today's `unknown_plugin`/`unknown_kind` messages;
- `where = "input-default" | "recipe"` → ``{path}: pin.rules[{i}].where: `input-default` is
  reserved for a later version`` (PD17: accept later without breaking configs now);
- a rule without selector → ``{path}: pin.rules[{i}] has no selector; settings for every
  reference go in [pin]``; a rule without setting → ``{path}: pin.rules[{i}] sets nothing``;
- `own` entry not `host[:port][/path]` (host rules as `gitlab-hosts`, path `[a-z0-9._/-]+`,
  no trailing `/`) → ``{path}: invalid own entry `x` in pin.own``;
- `own` only in `[pin]`, not in a rule.

Selectors take one value each (PD18: lists multiply the specificity cases; two rules say the
same).

The global config does not accept `[pin]` (N4; spec keeps policy repository-level so that
everyone running a repository gets the same result).

### 8.2 `where` (interface for the variable design)

`where` classifies the **edit site** of a decision unit (the variable design's group), relative
to the reference it pins:

| Value | Edit site | Example (edit site in bold) |
|---|---|---|
| `literal` | text inside the reference value at the scanned position itself (`image:`, `services:`, component, include `ref`, image-path value) — also when other parts of that value are variables | **`image: alpine:3.20`**; `component: $CI_SERVER_FQDN/g/p/n@`**`1.2.0`** (VD S8) |
| `variable` | the value of a variable definition that is the **whole** composed reference | `IMG: `**`alpine:3.20`** + `image: $IMG` |
| `variable-part` | the value of a variable definition that is a **proper part** of the composed reference | `TAG: `**`"3.20"`** + `image: alpine:$TAG` |
| `input-default` | *reserved*: the default of a `spec:inputs` entry. Until it exists, image-path values are `literal` | — |
| `recipe` | *reserved*; meaning defined by its own design | — |

Every per-file finding today is `literal`. Default: all three are on (owner round 2b; `RULES`
is empty). The README states the caveat: programs that read a variable only from the
environment (make, build scripts, testcontainers) cannot be seen; switch `variable-part` off
for them.

### 8.3 `whose`

`own` iff the reference's **location** matches an entry of the own set; else `third-party`
(also when no location can be derived). Misclassifying toward `third-party` is the safe
direction (stricter rules usually target it).

Location per kind:

| Kind | Location |
|---|---|
| image, service, image-path | canonical registry host (`docker.io` when none; `index.docker.io`, `registry-1.docker.io` → `docker.io`, as `oci::creds::canonical_host`) + `/` + repository (`library/x` for a one-segment Docker Hub name) |
| component | host + `/` + project path (address without `/name@version`) |
| include (project) | primary GitLab host + `/` + project |
| a composed reference (variable design) | computed from the composed text |

Own set = `pin.own` entries (folded) ∪ implicit entries:

- the primary GitLab host when it is **explicit** (`--gitlab-host`, `PIN_TOOLKIT_GITLAB_HOST`,
  `GITLAB_URI`, `CI_SERVER_HOST`; not the built-in default), unless it is in
  `defaults::NEVER_IMPLICITLY_OWN`;
- every host key of the global `[hosts]`, with the same exception.

Matching: entry host = location host (an entry without port matches any port; with port, only
that port); entry path, when present, = the location path or a `/`-separated prefix of it.
No globs (PD19: predictable; `gitlab.com/my-group` is how to claim a namespace on a shared
host). Owner wording "own GitLab host, [hosts], listed registries" is kept; the `gitlab.com`
exception is a designer's call (PD20: on gitlab.com the host says nothing about ownership).
Q7 asks whether to drop the implicit entries for reproducibility.

### 8.4 Precedence

Every rule (each layer's `[pin]` table counts as a rule with no selector) gets a key:

```
key(r) = (class, n, k, layer, index)
class  = 0 for default/global/group/repo layers, 1 for env/cli
n      = number of selectors set (0–3)
k      = 1 if `what` names a kind (`plugin:kind`), else 0
layer  = rank: default 0, group₁…groupₙ 1…n, repo n+1, env n+2, cli n+3
index  = position in its file (or on the command line)
```

Rules sorted ascending by key; a decision applies every matching rule in that order, each
overwriting the settings it sets. So, per setting: env/CLI beat files; then the more specific
rule; then the closer layer; then the later rule. This order is total (index is unique per
layer).

Rule labels (used in `skipped (pinning off by …)`, the `-v`/debug lines and `Decision.rule`):
`defaults` (built-in base and `RULES`); `pin in {origin}` for a file's `[pin]` table;
`pin.rules[{i}] in {origin}` for a file rule, `{i}` = its index in the `config show` list
(§8.8), `{origin}` ∈ `group`, `repo`; for env the variable name (`PIN_TOOLKIT_UPDATE`,
`PIN_TOOLKIT_VARIABLES`, …); for cli the flag as given (`--update`, `--pin third-party=off`,
`--no-variables`).

### 8.5 Decision

```
decide(subject) = PIN (defaults, complete)
                  ⊕ every rule r with matches(r, subject), ascending key(r)
matches(r, s)   = (r.what  ∈ {∅, s.plugin, s.plugin:s.kind})
                ∧ (r.where ∈ {∅, s.where}) ∧ (r.whose ∈ {∅, s.whose})
```

`Decision = { style: Style, update: UpdatePolicy }` (UpdatePolicy unchanged:
`enabled, allow_major, min_age_days, unknown_age`).

Kind pre-filter: `kind_off(p, k) = ∀ w ∈ {literal, variable, variable-part}, ∀ o ∈ {own,
third-party}: decide(p, k, w, o).style = off`. `Selection.kinds` is built from it, so a plugin
does not even scan a kind that is off everywhere (today's `kinds = {x = false}` behaviour).

Variable pre-filter (variable design VD34: the project pass runs iff a variable class is on):
`where_off(p, w) = ∀ kind k of p, ∀ o: decide(p, k, w, o).style = off`.

`style = off` for a scanned reference or group: no lookup, no edit, one row
`skipped (pinning off by {rule})` at its site (edit site for a group), where `{rule}` is the
`Decision.rule` label (§8.9), e.g. `skipped (pinning off by pin.rules[1] in repo)`,
`skipped (pinning off by --no-variables)`. A kind that is off everywhere is not scanned and
has no rows (today's `kinds` behaviour). PD31: the variable design needs a visible row when a
definition is not pinned because of its class (its S17), and one rule for every scanned
reference is simpler than per-dimension exceptions. The unit still counts in the variable
design's sharing rules (its VD35).

### 8.6 Mapping from today

| Today | Now |
|---|---|
| `[update] enabled = X` | `[pin] update = X` |
| `[update] major = X` | `[pin] update-major = X` |
| `[release_age] min_days = N` | `[pin] min-age-days = N` |
| `[release_age] unknown = A` | `[pin] release-age-unknown = A` |
| `[plugins.P] kinds = { K = false }` | `[[pin.rules]] what = "P:K"`, `style = "off"` |
| `kinds = { K = true }` | nothing (default) |
| `--kind P:K=off` / `=on` | `--pin P:K=off` / `--pin P:K=digest` |
| `--update`, `--update-major`, `--min-age-days N`, `PIN_TOOLKIT_UPDATE`, `…_UPDATE_MAJOR`, `…_MIN_AGE_DAYS`, `…_RELEASE_AGE_UNKNOWN` | unchanged names; they set the `[pin]` field of the env/cli layer |
| global config: no `[update]` | no `[pin]` |

Old keys are unknown keys now, but with a pointer (cheap, not a compat layer; PD21):
``{path}: `update` moved to [pin] (see README "Pinning policy")``; same for `release_age` and
`plugins.<id>.kinds`.

### 8.7 `style` per kind

The style decides the form of every **write**. A reference that needs no write keeps its form.
A digest or commit sha already present is never removed (A6).

| Kind | `digest` (default, today) | `version` |
|---|---|---|
| image, service, image-path | `repo:tag@sha256:…` | `repo:<exact tag>`; see algorithm below |
| component | `host/p/n@<sha40>  # 1.2.0` | `@<sha40>` → ok. `~latest`, `.x`, partial → skipped `catalog-managed version` (unchanged). Exact semver → resolve to verify it exists → ok, no write. Anything else (branch) → skipped `not a version: {ref} (style = version)` |
| include (project) | `ref: <sha40>  # ref` | sha → ok; `$…` → skipped `templated reference` (unchanged); ref that `ver::docker::parse` reads with ≥ 3 release parts (`v` allowed) → resolve → ok, no write; else → skipped `not a version: {ref} (style = version)` |

Image `version` algorithm (`pin_core::oci::decide`, new `version_pin`):

1. `t` = tag (`latest` when none). Digest present → `Current` (ok).
2. `v = ver::docker::parse(t)`. If `v` has ≥ 3 release parts → HEAD the manifest (existence)
   → `Current`; errors as today (unresolved).
3. Else list tags (the `--update` tag list). Candidates `C` = stable tags `u` with the same
   suffix whose release strictly extends `v.release` (`3.20` → `3.20.x`); for `latest`, every
   stable tag with empty suffix; for another non-version tag (`bookworm`, `edge`) →
   skipped `no exact version for tag {t}`. If `v` exists and `C` is empty, `t` is exact →
   `Current`.
4. Resolve the digest `d` of `t`. Walk `C` from the highest version, at most
   `VERSION_PROBES = 10` HEADs; the first with digest `d` → write `repo:u`, status `pinned`.
5. None → skipped `no exact version tag for {t} (checked {n})`.

The release-age guard does not apply (same digest, not an update). With `update = true`:
first steps 1–5 (a floating tag becomes exact), then today's update from that exact version
(compatible = same suffix and release length; age guard as today), written as `repo:new`
without digest, status `updated`. Components and includes have no update yet (M4b-2).

PD22: converting floating image tags is the only way `version` can pin anything; for git refs
the equivalent (tags at a commit) is not built (N5, Q4).

`--check`: a `version` conversion is `pinned`, so exit 1, as any pin.

### 8.8 Env, CLI, `config show`

- CLI `--pin [SELECTOR=]STYLE`, repeatable, presence-only. No selector = the cli layer's
  `[pin] style`. `SELECTOR` = tokens joined by `+`; each token's dimension follows from its
  value (plugin id or `plugin:kind` → `what`; `literal|variable|variable-part` → `where`;
  `own|third-party` → `whose`). A dimension twice, an unknown token or a reserved `where` →
  exit 2 (clap usage error). Examples: `--pin gitlab-ci:include=off`,
  `--pin third-party=version`, `--pin gitlab-ci:image+variable-part=off`, `--pin version`.
  Replaces `--kind`. No env variable (like `--kind` today; PD23).
- `config show` lines (replacing `update.*`, `release-age.*`, `plugins.*.kinds.*`):

```
pin.style = digest  # default
pin.update = false  # default
pin.update-major = false  # default
pin.min-age-days = 0  # default
pin.release-age-unknown = allow  # default
pin.own = ["gitlab.example.com", "registry.example.com"]  # env+repo
pin.rules[0] = {what = "gitlab-ci:include", style = "off"}  # group
pin.rules[1] = {whose = "third-party", min-age-days = 7}  # repo
pin.rules[2] = {what = "gitlab-ci:image", where = "variable-part", style = "off"}  # cli
```

  `pin.rules` lines are in ascending precedence (§8.4); `pin.rules = []` when there are none.
  Values are inline TOML (round-trippable, a step on the §14.1 carry-over). `pin.own` lists the
  effective own set including implicit entries; the origin joins contributing layers (implicit
  primary host → `env` or `cli`; `[hosts]` → `global`).

### 8.9 Types (`pin_core::policy`, new module, pure)

```rust
#[non_exhaustive] pub enum Where { Literal, Variable, VariablePart }   // as_str: "literal", …
pub enum Whose { Own, ThirdParty }
pub enum Style { Digest, Version, Off }
pub struct What { pub plugin: String, pub kind: Option<String> }
pub struct Settings { pub style: Option<Style>, pub update: Option<bool>,
    pub update_major: Option<bool>, pub min_age_days: Option<u64>,
    pub release_age_unknown: Option<AgePolicy> }            // Settings::NONE
pub struct BaseSettings { pub style: Style, pub update: bool, pub update_major: bool,
    pub min_age_days: u64, pub release_age_unknown: AgePolicy }
pub struct Rule { pub what: Option<What>, pub where_: Option<Where>, pub whose: Option<Whose>,
    pub set: Settings, pub key: (u8, u8, u8, u16, u16), pub label: String /* §8.4, e.g. "pin.rules[1] in repo" */ }
pub struct OwnEntry { pub host: String, pub port: Option<u16>, pub path: Option<String> }
pub struct Location { pub host: String, pub port: Option<u16>, pub path: String }
pub struct Subject<'a> { pub plugin: &'a str, pub kind: &'a str, pub where_: Where, pub whose: Whose }
pub struct Decision { pub style: Style, pub update: UpdatePolicy, pub rule: String /* label of the last rule that set style */ }
pub struct Policy { base: BaseSettings, rules: Vec<Rule> /* sorted */, own: Vec<OwnEntry> }
impl Policy {
    pub fn new(base: BaseSettings, rules: Vec<Rule>, own: Vec<OwnEntry>) -> Policy; // sorts
    pub fn whose(&self, l: &Location) -> Whose;
    pub fn decide(&self, s: &Subject) -> Decision;
    pub fn kind_off(&self, plugin: &str, kind: &str) -> bool;
    pub fn where_off(&self, plugin: &str, kinds: &[&str], w: Where) -> bool;   // VD34
}
```

`Ctx` loses `pub update: UpdatePolicy` and gains `policy: Arc<Policy>` plus
`Ctx::decide(&Subject) -> Decision`. `decide_image(ctx, r)` becomes
`decide_image(ctx, r, &Decision)`. Plugins build the `Subject`: per-file targets use
`Where::Literal`; the variable design uses the group's edit-site `Where`. `whose` comes from
`Policy::whose(&location)`; `pin_core::oci` and `pin-gitlab-ci` provide the `Location` of
their references.

---

## 9. Interfaces for the variable-resolution design

### 9.1 Project boundary

One project pass per project (§5.1), per plugin. `ProjectEnv.git_root` = project root (for a
loose project: its root directory). `ProjectFiles` holds the project's run files; `get(rel)`
refuses paths that leave the root **or enter a nested project root** (§5.2.6). Variables,
context files and include resolution never cross projects (A3).

### 9.2 `ProjectEnv` additions

```rust
pub struct ProjectEnv {
    // … variable design fields …
    pub display_root: String,       // §5.5
    pub group_dirs: Vec<PathBuf>,   // §6.1 chain directories, innermost first, with or without a config file
    pub follow: bool,               // effective plugins.<id>.follow (§9.6)
}
```

`group_dirs` is where a sibling repository can be looked for (owner: "sibling repo in group
folder auto-mapped by git remote path"); the same `$HOME` and not-a-repo rules apply, so
following reads nothing outside `$HOME` either. `ProjectEnv` carries no policy; decisions go
through `Ctx::decide` (D38).

### 9.3 `where`, `whose`, `style`

§8.2–§8.5, §8.9. For a group: `where` from its edit site (its class, VD33); `whose` from the
composed reference; `style = off` → no edit, row `skipped (pinning off by {rule})`, still
counted for sharing. `Policy::where_off(plugin, where)` answers VD34.

### 9.4 Diagnostics

`Ctx::warn(file: Option<&str>, line: Option<usize>, message)` and `Ctx::note(…)` (§10.3).
"External include could not be read" is a warning; "include read from <path>" is a note.

### 9.5 Defaults

`follow` lives in `defaults::PLUGINS` (§7.1); `variable` and `variable-part` on = an empty
`defaults::RULES`. There is no `variables` key (variable design rev. 2, VD31).

The variable design's opt-out shorthands (its Q4, owner): `PIN_TOOLKIT_VARIABLES=false`
(boolean) and `--no-variables` (presence-only) add two rules at the env or cli layer:
`where = "variable", style = "off"` and `where = "variable-part", style = "off"`, labels
`PIN_TOOLKIT_VARIABLES` and `--no-variables`. `config show` lists them as `pin.rules[i]` with
origin `env`/`cli`. `PIN_TOOLKIT_VARIABLES=true` adds nothing.

### 9.6 `follow`

| | |
|---|---|
| Key | `[plugins.gitlab-ci] follow = true \| false` (group/repo; not global) |
| Default | `true` (`defaults::PLUGINS`, owner) |
| Env | `PIN_TOOLKIT_FOLLOW` (boolean, all plugins that have the key) |
| CLI | `--no-follow` (presence-only, like `--no-gitignore`) |
| `config show` | `plugins.gitlab-ci.follow = true  # default` |
| Meaning | `true`: the plugin may read external includes (sources and network use defined by the variable design); `false`: external includes are opaque (VD7) |

PD24: env and CLI exist because following can touch the network and offline runs need a switch.
Whether GitLab API fetching needs its own switch is Q5; if yes, it is
`plugins.gitlab-ci.follow-remote`, same layering.

---

## 10. Verbosity

### 10.1 Levels and settings

| Level | How |
|---|---|
| `quiet` | `-q`/`--quiet`; `PIN_TOOLKIT_VERBOSITY=quiet`; global `verbosity = "quiet"` |
| `default` | nothing set |
| `verbose` | `-v`/`--verbose`; `PIN_TOOLKIT_VERBOSITY=verbose`; global `verbosity = "verbose"` |
| `debug` | `--debug` or `PIN_TOOLKIT_DEBUG` (D66, unchanged) |

- `verbosity` folds like `json`: `default < global < env < cli`; global config only (PD25:
  output is a personal preference, as `json`). Values `quiet|default|verbose`; `debug` is not
  accepted (D66) → `PIN_TOOLKIT_VERBOSITY: expected quiet, default or verbose, got "x"`, exit 2.
- `-q` with `-v` → clap usage error, exit 2.
- Debug overrides: with `--debug`/`PIN_TOOLKIT_DEBUG` the level is `debug` whatever
  `verbosity` says (PD26: one rule, no conflicts to report).
- The debug flag is parsed once and carried in `Loaded` (spec §14.1 carry-over).
- `config show` prints `verbosity = default  # default` (never `debug`).

### 10.2 What each level prints

| Output | quiet | default | verbose | debug |
|---|---|---|---|---|
| stdout human rows `ok`, `skipped` | – | ✓ | ✓ | ✓ |
| stdout human rows `pinned`, `updated`, `unresolved`; total, per-plugin, per-project lines; `follow-up:` | ✓ | ✓ | ✓ | ✓ |
| stdout `--json` | identical at every level | | | |
| stderr errors (per-file errors, fatal) | ✓ | ✓ | ✓ | ✓ |
| stderr warnings | – | ✓ | ✓ | ✓ |
| stderr notes | – | – | ✓ | ✓ |
| stderr debug lines | – | – | – | ✓ |

PD27: quiet filters `ok`/`skipped` rows from the human report so a CI log shows only what
changes or fails; the totals still count them. Q6 asks the owner.

Message inventory (stderr; every interpolated value `term::escape`d):

| Message | Class |
|---|---|
| `pin-toolkit: {file}[:{line}]: {message}` (per-file error) | error |
| `pin-toolkit: {fatal}` | error |
| `pin-toolkit: warning: ignoring unknown environment variable {VAR}` (was without `warning:`) | warning |
| `pin-toolkit: warning: skipped (plugin {id} not in this build)` (was without `warning:`) | warning |
| `pin-toolkit: warning: plugin {id} not in this build (named by --only/PIN_TOOLKIT_ONLY; a run exits 2)` (was `note:`) | warning |
| `pin-toolkit: warning: {file}:{line}: {message}` (ignore-file line) | warning |
| variable design: unreadable external include, unfollowable include | warning |
| `pin-toolkit: note: project {display}: group {files or none}; repo {file or none}` (one per project) | note |
| variable design: include read from a local source | note |
| `pin-toolkit: debug: …` existing D66 lines | debug |
| `pin-toolkit: debug: policy {file}:{line} {plugin}:{kind} where={w} whose={o} -> style={s} update={on/off} major={…} min-age-days={n} ({rule})` | debug |

PD28: today's informational lines get the `warning:` prefix so every line has a class and a
grep-able form (test texts change; D33). The `policy` debug line holds repository text only
(paths, references, rule labels), no credentials; it goes through `Trace::emit`, so it is
escaped and follows the D66 rules.

### 10.3 Transport

`pin_core::diag`:

```rust
pub enum Severity { Warning, Note }
pub struct Diagnostic { pub severity: Severity, pub file: Option<String>, pub line: Option<usize>, pub message: String }
pub struct Diagnostics { /* Mutex<Vec<Diagnostic>> */ }
impl Diagnostics { pub fn warn(&self, …); pub fn note(&self, …); pub fn take(&self) -> Vec<Diagnostic>; }
```

One `Diagnostics` per run, shared through `Ctx`. The toolkit's own warnings (env, ignore files,
plan notices) go into it too. Rendering at the end: dedup by `(severity, file, line, message)`,
sort by `(file, line, message)` with file-less entries first, filter by level. stderr order:
debug lines (live, as today), then warnings and notes, then per-file error lines. On a fatal
exit the diagnostics collected so far (e.g. unknown environment variables) print, filtered by
level, before the fatal line.

### 10.4 JSON

Top-level `warnings` (always present, possibly empty): `[{"file": "<display>", "line": n,
"message": "…"}]`, `file`/`line` omitted when absent, `message` without the
`pin-toolkit: warning: ` prefix. Same dedup and order as stderr. Notes and debug lines are not
in JSON (PD29: notes are human diagnostics; JSON must not depend on the level, A4). Additive key,
`schema_version` stays 1 (VD20 precedent). A fatal run still prints no JSON (D43).

### 10.5 Exit codes

Warnings never change the exit code (PD30). A warning reports reduced reach (something could
not be read); its consequence on a reference already shows as a `skipped` or `unresolved` row,
and `unresolved` already gives exit 1. A `--strict` mode is N3.

---

## 11. Test strategy

### 11.1 Layers

| Layer | Covers | Needs |
|---|---|---|
| Unit, `pin_core::policy` | precedence, matching, `kind_off`, `whose`, own-entry parsing | nothing |
| Unit, `pin-toolkit` config | `[pin]` parsing and errors, group chain, owner predicate (pure fn over uid pairs), fold with group layers, `--pin` parsing | nothing |
| Unit, `pin_core::oci::decide` | `version_pin` steps 1–5 | fake registry (existing `Fakes`) |
| Unit, `pin-gitlab-ci` | component/include `version` table | fake GitLab |
| Integration `crates/pin-toolkit/tests/projects.rs` (new) | §5 scenarios | temp trees under `crates/pin-toolkit/.tmp`, empty `.git` dirs/files, `run_tuned` with `Fakes` |
| Integration `tests/group_config.rs` (new) | §6 | `HOME` set to the temp dir in the run's env map |
| Integration `tests/policy.rs` (new) | §8 end-to-end | `Fakes` |
| Integration `tests/verbosity.rs` (new) | §10 | `Fakes` |
| `tests/readme_defaults.rs` (new) | §7.3 | README path from `CARGO_MANIFEST_DIR` |
| Snapshots (`fixture_snapshots.rs`, insta) | G6: human text unchanged for one project | reviewed diffs: JSON gains `projects`, `warnings` |
| Existing tests | `config_layers`, `cli` (`config show` text), `exit_codes`, `walk_scope`, `debug` | updated where keys/texts change; each change named in its task |

`run_tuned` takes a `FnOnce` tune for `ResolverEnv`; that still works because `ResolverEnv`
stays per run (§5.9).

### 11.2 Scenarios

| # | Setup | Expected | Check |
|---|---|---|---|
| P1 | `G/` (no `.git`) with `a/.git/`, `a/.gitlab/ci/x.yml`, `b/.git/`, `b/.gitlab-ci.yml`; run in `G` | rows `a/.gitlab/ci/x.yml:1`, `b/.gitlab-ci.yml:1` | projects.rs `group_folder_matches_globs_per_repo` |
| P2 | P1 + `a/.pin-toolkit.toml` `ignore = ["alpine*"]` | no row for `a/…`, row for `b/…` | `repo_config_applies_only_to_its_repo` |
| P3 | `a/vendor/c/.git` + `a/vendor/c/.gitlab-ci.yml`, `c/.pin-toolkit.toml` `run = false` | no row for `a/vendor/c/…` (c's config), a's files pinned | `nested_repo_is_own_project` |
| P4 | `b/.git` is a file `gitdir: …` | b is a project | `git_file_is_a_project` |
| P5 | run in `G/a/sub` vs in `G` | `a`'s rows equal (modulo display prefix) | `same_rows_from_group_and_repo` (property) |
| P6 | cwd in `a`, explicit `../b/.gitlab-ci.yml`, b's config `ignore = ["alpine*"]`, a's config none | no row (b's config applied) | `explicit_file_uses_its_project_config` |
| P7 | `--repo-root` from `a/sub` with nested `c` | `c` pinned with c's config | `repo_root_discovers_nested` |
| P8 | a has an unresolved ref, b clean | exit 1; b walk error → 2 | `exit_code_merges_projects` |
| P9 | b's config invalid | exit 2, stdout empty, message names `b/.pin-toolkit.toml` | `config_error_is_fatal` |
| P10 | one-project run | human stdout byte-identical to before; no `project` lines | snapshots + `single_project_has_no_project_lines` |
| P11 | start `gitignore = true`, `c` has `[walk] gitignore = false` and an ignored CI file | c's ignored file pinned | `nested_gitignore_false_rewalks` |
| P12 | loose `G/x.gitlab-ci.yml`, `G/.pin-toolkit.toml` | pinned with G's file as `repo` | `loose_project_uses_its_root_config` |
| G1 | `G/.pin-toolkit.toml` (under HOME) `[pin] style = "off"`; `a` overrides `[pin] style = "digest"` | a pinned, b no rows | group_config.rs `group_applies_repo_overrides` |
| G2 | `H/G/a`, `H/.pin-toolkit.toml` and `H/G/.pin-toolkit.toml` disagree | inner wins | `inner_group_wins` |
| G3 | group dir outside HOME | ignored; `config.group-files = []` | `outside_home_ignored` |
| G4 | owner ≠ euid | exit 2 message | unit `owner_check` (pure) |
| G5 | `hosts` in group | exit 2 "…in a group config" | `group_rejects_global_only` |
| G6 | `--no-config`; `--config F` | no group/repo; F only | `no_config_and_config_flag` |
| G7 | `config show --origin` in `G/a`, and `config show a` from `G` | same text, `# group` labels, `config.group-files` | `config_show_group_origin` |
| G8 | `Q/.git`, `Q/.pin-toolkit.toml`, submodule `Q/m/.git` | Q's file is not a group file for m | `repo_root_is_not_a_group` |
| C1 | no `[pin]` | rows identical to today | snapshots |
| C2 | `what = "gitlab-ci:include", style = "off"` | no include rows, includes not scanned | policy.rs `kind_off_by_rule` |
| C3 | `[pin] update = true` | same rows as old `[update] enabled = true` | `pin_update_base` |
| C4 | `own = ["registry.example.com"]`, rule `whose = "third-party", min-age-days = 7` | own image updated, docker.io candidate guarded | `whose_splits_update_policy` |
| C5 | group `whose = "third-party", style = "version"`; repo `[pin] style = "digest"` → third-party version; repo `whose = "third-party", style = "digest"` → digest | precedence | unit `specificity_then_layer` |
| C6 | `--update` vs repo `whose = "own", update = false` | own updated | unit `cli_beats_files` |
| C7 | `--pin gitlab-ci:include=off` | no include rows | `pin_flag_off` |
| C8 | `version`: `node:20` → `node:20.11.1`; `debian:bookworm` → skipped; `alpine:3.20@sha256:…` → ok | | unit + `version_style_images` |
| C9 | `version`: component `@1.2.0` ok no write; `@main` skipped | | gitlab-ci unit |
| C10 | `[update]` in a repo file | exit 2 "moved to [pin]" | `old_keys_point_to_pin` |
| C11 | `where = "input-default"` | exit 2 reserved | unit |
| C12 | `GITLAB_URI=https://gitlab.example.com`: component there = own; `CI_SERVER_HOST=gitlab.com`: not own | | unit `implicit_own` |
| C13 | repo rule `whose = "third-party", style = "off"`; `alpine:3.20` | row `skipped (pinning off by pin.rules[0] in repo)`, no request | `off_rule_row` |
| C14 | `--no-variables` / `PIN_TOOLKIT_VARIABLES=false` | `config show` lists two `where` rules, origin `cli`/`env`; `where_off` true for both classes | unit + `config_show_no_variables` |
| V1 | default level | stderr texts per §10.2 inventory | verbosity.rs `default_prints_warnings` |
| V2 | `-q` | stdout rows only pinned/updated/unresolved + totals; stderr errors only | `quiet_filters` |
| V3 | `-v` | `note: project …` lines | `verbose_notes` |
| V4 | `--debug` | `debug: policy …` lines; stdout = default stdout | `debug_policy_lines` |
| V5 | `--json` with a warning | `warnings[0].message`; stdout equal for `-q`, default, `-v`, `--debug` | `json_ignores_level` (property) |
| V6 | any level | exit code equal to default level | property in `verbosity.rs` over all levels × fixtures |
| V7 | `-q -v` | exit 2 | `quiet_verbose_conflict` |
| V8 | `PIN_TOOLKIT_VERBOSITY=debug` | exit 2 message | `verbosity_env_rejects_debug` |
| D1 | README defaults block | equals `config show` with no config | readme_defaults.rs |

### 11.3 Properties

- ∀ walked file `f`: `project(f)` = innermost ancestor with `.git`; glob input = `rel(f)`.
  Checked by a unit test over generated trees (depth ≤ 3, random `.git` placement).
- `decide` = brute force: for every subject in the finite domain (plugins × kinds × 3 `where` ×
  2 `whose`) and a generated rule set, the optimised `decide` equals "for each setting, the
  matching rule with the maximal key that sets it, else base".
- ∀ level ∈ {quiet, default, verbose, debug}: exit code and JSON stdout equal those of
  `default`.
- G1 property: rows of project `a` from `G` = rows from `G/a` with `--repo-root`, after removing
  the `a/` display prefix (no group file).

### 11.4 Planted violations

| Check | Plant | Must fail | Seen red |
|---|---|---|---|
| P1 | match globs against path relative to the walk base (today) | `group_folder_matches_globs_per_repo` | [ ] |
| P3 | assign files to the outermost root | `nested_repo_is_own_project` | [ ] |
| P11 | skip the re-walk | `nested_gitignore_false_rewalks` | [ ] |
| G3 | drop the `$HOME` condition | `outside_home_ignored` | [ ] |
| G4 | return `true` from the owner predicate | `owner_check` | [ ] |
| G8 | treat git roots as group dirs | `repo_root_is_not_a_group` | [ ] |
| C5 | sort by layer before specificity | `specificity_then_layer` | [ ] |
| C6 | put env/cli in class 0 | `cli_beats_files` | [ ] |
| C8 | strip the digest in step 1 | `version_style_images` | [ ] |
| V5 | add a note to JSON at `-v` | `json_ignores_level` | [ ] |
| V6 | make warnings exit 1 | exit-code property | [ ] |
| D1 | change `CONCURRENCY` to 5 | `readme_defaults` | [ ] |
| brute force | drop `k` from the key | `decide` property | [ ] |

### 11.5 Coverage gap

- Real submodules and worktrees created by `git` (tests fake `.git` dirs/files): run by hand
  once in a real group folder (`~/projects` with worktrees) and compare with per-repo runs.
- The owner check against a file really owned by another user needs root; the pure predicate is
  tested, the `metadata` call is not.
- `version` conversion against Docker Hub (rate limits): one `live.rs` case behind the existing
  live gate.

---

## 12. Risks

| # | Risk | Mitigation |
|---|---|---|
| R1 | Group-folder runs change a lot: more files found, other configs apply | intended (owner); release note; P5 property |
| R2 | Submodules and vendored clones become projects and get written | they are git repositories (owner rule); `.gitignore` or `[plugins.gitlab-ci] run = false` in their path, or Q2 |
| R3 | Group config makes local and CI results differ (CI has no group folder) | README: group config is a local convenience; policy that must hold in CI belongs in the repo file |
| R4 | `version` costs a tag list and up to 10 HEADs per floating image (Docker Hub limits) | memo per (repo, tag); cap; only for floating tags |
| R5 | A memo entry computed under one project's policy is reused under another | memo keys carry every policy input (§5.9); a unit test runs two projects with different `update-major` on the same image |
| R6 | Specificity-first surprises a repo author whose `[pin]` does not beat a group rule | `-v` note and `debug: policy` line name the deciding rule; `config show` lists rules in precedence order; Q1 |
| R7 | Snapshot churn (JSON keys, warning prefixes, `config show` lines) | one reviewed task per change |
| R8 | Implicit `own` from an env-dependent primary host differs between machines | `gitlab.com` excluded; Q7 offers explicit-only |
| R9 | Size: walk, config, policy, verbosity and a core API change at once | milestone split in §14 |

## 13. Designer's calls

| # | Decision | Reason |
|---|---|---|
| PD1 | `.git` entry of any type marks a project | same test as `walk::git_root` and the `ignore` crate |
| PD2 | Nested repositories (also submodules) are projects | owner: every git repo the walk finds |
| PD3 | `ProjectFiles::get` refuses paths into nested projects | GitLab cannot read submodule files either |
| PD4 | Per-project `walk.gitignore` with re-walk | a repo's own config must hold from the group folder |
| PD5 | Config errors stay fatal for the whole run | D43; validate before work |
| PD6 | Projects run sequentially, shared memo | deterministic output; later projects reuse lookups |
| PD7 | Per-project lines only with > 1 project; JSON `projects` always | G6; a stable JSON shape |
| PD8 | Group lookup strictly below `$HOME`; `$HOME` itself excluded | only the user writes there; global config is the user-wide place |
| PD9 | Git roots in the ancestor chain are skipped, search continues | a group folder holds repos; the group still covers submodules |
| PD10 | Paths in config relative to the file; globs relative to the project | one meaning for a group's `files` in every repo |
| PD11 | Owner check on configs outside a git root | closes A1 for files not managed by a repository |
| PD12 | `--config`/`PIN_TOOLKIT_CONFIG` replace group and repo layers | one rule, predictable |
| PD13 | Precedence: class (files < env/cli), specificity, layer, index | owner principle + "CLI wins" kept |
| PD14 | `config show [PATH]` | inspect a repo of a group from the group folder |
| PD15 | One origin label `group` | closed label set; files listed separately |
| PD16 | No `Default` on policy types | the type checker enforces one defaults place |
| PD17 | `input-default`, `recipe` reserved, refused | later acceptance without breaking configs |
| PD18 | One value per selector | fewer specificity cases |
| PD19 | `own` entries: host[:port][/path prefix], no globs | predictable |
| PD20 | `gitlab.com` never implicitly own | the host says nothing about ownership there |
| PD21 | Old keys give a "moved to [pin]" message | cheap help, no alias |
| PD22 | `version` converts floating image tags by digest match, capped | the only way `version` can pin an image |
| PD23 | `--pin` CLI only, no env | same as `--kind` today |
| PD24 | `follow` has env and CLI | offline runs need a switch |
| PD25 | `verbosity` global-only | personal preference, like `json` |
| PD26 | Debug overrides `verbosity` | no conflict rules |
| PD27 | `quiet` hides `ok`/`skipped` rows | CI logs show what changes or fails |
| PD28 | Informational lines get `warning:` prefix | one class per line, grep-able |
| PD29 | Notes and debug not in JSON | JSON independent of level |
| PD30 | Warnings never change exit codes | consequences already show as rows |
| PD31 | A scanned reference turned off by a rule gets `skipped (pinning off by {rule})`; a kind off everywhere is not scanned | the variable design needs the row (its S17); one rule for all scanned references |

## 14. Open questions

- Q1. Precedence across files: specificity first (picked, §4.3) or closest layer first?
- Q2. Submodules: own projects (picked) or skipped unless named explicitly?
- Q3. Group folders outside `$HOME` (servers): need an opt-in (e.g. `PIN_TOOLKIT_GROUP_ROOT`)?
- Q4. `style = version` for branches and floating component versions: skip (picked) or search
  for a tag at the resolved commit?
- Q5. Does GitLab API fetching under `follow` need its own switch (`follow-remote`)?
- Q6. Should `quiet` hide `skipped` rows (picked) or only `ok` rows?
- Q7. Implicit `own` entries (explicit primary host, `[hosts]` keys): keep (picked, owner
  wording) or explicit `pin.own` only, for identical results on every machine?

## 15. Left to the builder

- Internal function and module names beyond the types in §8.9, §9.2, §10.3.
- Mechanics of the per-project re-walk (one `WalkBuilder` per differing project, pruning nested
  roots through `filter_entry`).
- The exact wording of new note texts (classes and placeholders are fixed above).
- Whether `version_pin` reuses the `--update` tag-list code path or shares a helper.
- Help texts for `-q`, `-v`, `--pin`, `--no-follow`, `config show [PATH]`.
- Suggested milestones, each green on its own:
  1. **M-D** defaults module (pure refactor; `config show` and snapshots unchanged; README block
     + `readme_defaults`).
  2. **M-P** projects (§5) — the variable design's project pass builds on this.
  3. **M-G** group config (§6).
  4. **M-C** policy: `[pin]`, rules, `whose`, `--pin`, old keys removed, styles `digest`/`off`
     (§8 without §8.7 `version`) — the variable design needs `Where` and `Ctx::decide` from here.
  5. **M-V** style `version` (§8.7).
  6. **M-O** verbosity, diagnostics, JSON `warnings` (§10) — needed before the variable design
     emits warnings.

## 16. Amendments on acceptance

| Where | Change |
|---|---|
| spec §6.3 | project definition, discovery, per-project globs and gitignore (§5) |
| spec §6.4 | per-project lines; JSON `projects`, `warnings` |
| spec §6.6 | `-q`, `-v`, `--pin` (replaces `--kind`), `--no-follow`, `--no-variables` (variable design), `config show [PATH]` |
| spec §6.7 / D66 | verbosity levels; `policy` debug line |
| spec §7.1 | group layer; `[pin]` replaces `[update]`, `[release_age]`, `kinds`; `verbosity` global key; env `PIN_TOOLKIT_VERBOSITY`, `PIN_TOOLKIT_FOLLOW`, `PIN_TOOLKIT_VARIABLES` in `KNOWN_VARS` |
| spec §7.3 | group lookup and owner check |
| spec §14.1 | carry-overs resolved: debug parsed once; `show.rs` plugin defaults; explicit path config; `config show` round-trip (rules) |
| README | Usage in a repo (group folders); Configuration (group config, `[pin]`, defaults block); `config show`; Environment table; Debugging → Verbosity; caveat for `variable-part` |
