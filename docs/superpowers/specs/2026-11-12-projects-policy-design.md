# Projects, group config, pinning policy, trust and verbosity: design

Status: draft rev. 3 for owner review · 2026-11-12 · branch `vars` (code = `fda6286`, DF1 latest)
Main spec: `docs/superpowers/specs/2026-11-09-pin-toolkit-design.md` ("spec", D1–D72).
Sibling: `docs/superpowers/specs/2026-11-12-variable-resolution-design.md` ("variable design",
cited *V §n*, decisions VD1–VD57). The variable design uses this document's project boundary
(§5, §9.1), pinning policy and decision interface (§8, §9.3), defaults (§7, §9.5), `follow`
(§9.6), diagnostics and end-of-run summary (§10) and trust settings (§11).
Owner input: `.superpowers/sdd/2026-11-12-variables/notes.md`, rounds 2, 2b, 3 and 4 (rounds 3
and 4 override earlier text). Review: `design-review.md` (same directory). Policy answers:
`open-questions-policy.md`. Research: `owner-questions-research.md`, `git-lib-eval.md`.

Decisions in this document are numbered **PD1…**. On acceptance they get D-numbers after the
variable design's block. "Designer's call" marks a decision the owner did not make, with a
one-line reason. Everything else traces to the owner notes, the review or the spec. Scenario
IDs carry the prefix `PT-`, goals `PG`, non-goals `PN`, anti-goals `PA` (review nit: the
variable design has its own G/S IDs).

---

## Revision 3 (2026-11-12): change log

| # | Input | Change | By | Where |
|---|---|---|---|---|
| P3-1 | owner round 3 Q5, round 4 Q5; policy Q3; review M7 | Group configs are read only in folders listed in the global `trusted-groups` (entries strictly below `$HOME`); never outside `$HOME`; a directory inside a repository (it or an ancestor up to `$HOME` has `.git`) is never a group folder. An untrusted group file is a `trust` warning | owner, review | §6.1, §6.4, PD8, PD9, PD32 |
| P3-2 | owner round 4 Q5 | With `CI` set, no group layer and no group folders (also not as follow sources, V §6.1) unless `group-config-in-ci` (global key, `PIN_TOOLKIT_GROUP_CONFIG_IN_CI`, `--group-config-in-ci`); README warning | owner | §6.1, §11.6, §12.3, PD33 |
| P3-3 | owner round 3 (review M8) | Between file layers a nearer list replaces a farther one; `[]` clears. `pin.rules` keep their per-layer ranks | owner | §6.2, PD34 |
| P3-4 | policy Q1 | Precedence: closest layer first, then specificity. Key `(layer, n, k, index)`; `class` dropped | owner | §4.3, §8.4, PD13 |
| P3-5 | owner round 3 Q6, round 4 Q1+Q6; policy Q7 | One list `trusted-registries` ("ours": safe destination **and** `own`) replaces `pin.own` and the implicit own entries. Default: the project's own registry path (derived, §11.2). `trust-gitlab-registry` opt-in for a self-managed GitLab's whole registry host. Never a whole public registry | owner | §8.3, §11, PD35–PD38 |
| P3-6 | owner round 3 (general principle) | Every option that may leak has an allow-list; table of options and lists | owner | §11.1, PD39 |
| P3-7 | owner round 4 (end-of-run report) | End-of-run summary on stderr, grouped by reason class, with warnings; `--no-summary`; JSON gains `reason_class` and `warnings[].class` (additive, schema 1) | owner | §10.2, §10.4, §10.6, PD41, PD43 |
| P3-8 | owner round 3 Q1 (`--help`, man page, README) | `--help` trust notice, man page from clap (`clap_mangen`) shipped in the Nix package and dist, README "Leak guard" | owner | §12, PD42 |
| P3-9 | owner (all defaults central) | `defaults.rs` gains every new default; `OWN`, `NEVER_IMPLICITLY_OWN` and the version probe cap removed | owner | §7.1, §7.2 |
| P3-10 | review M5; policy Q5 | `follow = false` means V's skip (VD41), not "opaque"; one switch (key, `PIN_TOOLKIT_FOLLOW`, `--no-follow`), no `follow-remote` | review, owner | §9.6, PD24 |
| P3-11 | review M3; owner round 3 Q3 | `where_off` removed: the variable pass always runs (VD34 rev. 3); PD31 rows apply to definition groups too | owner, review | §8.5, §9.3 |
| P3-12 | review M10 b | `style = version` checks exactness only (≥ 3 release parts → existence check); converting floating tags is deferred | review | §8.7, PD22, §19 |
| P3-13 | review M10 d | `config show [PATH]` (PD14) and the per-project gitignore re-walk (PD4) deferred | review | §5.3, §6.6, §19 |
| P3-14 | review L9 | A project's config error skips that project; exit 2 at the end; global/env/CLI errors stay fatal | review | §5.8, PD5 |
| P3-15 | review L1, L2 | Header fixed (VD1–VD57, dependency sentence); passes run per project, then per plugin | review | header, §5.9 |
| P3-16 | review M6 | One milestone order for both designs, in V §15.1; §17 points there with this document's acceptance scenarios | review | §17 |
| P3-17 | policy Q2 | Submodules stay projects; R2 gets escape hatches and a README note on dirty submodules | owner | §5.2, R2 |
| P3-18 | policy Q6 | `quiet` hides `ok` and `skipped` rows (PD27 confirmed) and the summary | owner | §10.2 |
| P3-19 | policy Q4 | `style = version` skips branches and floating component versions (PN5 kept, Q4 closed) | owner | §8.7 |
| P3-20 | owner round 4 Q4 (downstream pipelines) | The reader rule (pull is fine, non-pull uses block) is stated once in V §5.6 (VD53); here only its summary class and README place | owner | §9.7, §12.3 |
| P3-21 | `git-lib-eval.md` (foreign-owned checkouts) | `trusted-groups` is also the allow-list for checkouts owned by another user (VD49), like git's `safe.directory` | designer | §11.1 |
| P3-22 | review L7 | Owner check refuses symbolic links and compares canonical paths | review | §6.4, PD11 |
| P3-23 | review nit | Prefixed IDs (`PT-`, `PG`, `PN`, `PA`) | review | everywhere |

Revision 2 (aligned with the variable design rev. 2): no `variables` key, `--no-variables`
rules, `off` rows, `where_off`. Revision 1: first draft.

---

## 0. Summary

1. **Project** = one git repository (a directory with a `.git` entry, directory or file). A run
   finds every project below its walk start. Each project gets its own config, its own globs
   (relative to its own root), its own policy and its own pass. Rows stay one flat list; paths
   stay relative to the current directory. JSON gains `projects` and `warnings`.
2. **Group config**: a `.pin-toolkit.toml` in a non-repository directory above a project,
   inside a folder the user listed in the global `trusted-groups`, below `$HOME`, owned by the
   current user. Ignored in CI unless `group-config-in-ci`. Layers:
   `default < global < group (outer…inner) < repo < env < cli`; a nearer list replaces.
3. **One central defaults module** `crates/pin-toolkit/src/defaults.rs`. Code, `config show`
   and the README defaults block read it. A test compares the README block with
   `config show`.
4. **Pinning policy** `[pin]` (settings for every reference) plus `[[pin.rules]]` (settings
   for a category). Selectors: `what` (plugin or plugin:kind), `where` (`literal`, `variable`,
   `variable-part`; reserved `input-default`, `recipe`), `whose` (`own`, `third-party`).
   Settings: `style` (`digest`, `version`, `off`), `update`, `update-major`, `min-age-days`,
   `release-age-unknown`. The closest layer wins, then the more specific rule. `[update]`,
   `[release_age]` and `kinds` are removed.
5. **Trust**: `trusted-registries` lists what is "ours": registries that may receive text from
   followed files (V's leak guard) and that count as `own`. Default: the project's own
   registry path. Every option that may leak has such an allow-list (§11.1).
6. **Verbosity**: `quiet < default < verbose < debug`. Four stderr classes: error, warning,
   note, debug. An **end-of-run summary** groups what was skipped or blocked and why, with the
   warnings. JSON stdout never depends on verbosity. Warnings never change the exit code.
7. **Help**: `--help` and a man page (generated from clap) carry a short trust notice; the
   README explains the leak issue in plain language.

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

Rev. 3: following includes of other projects (V §6.1) means text from files the repository
does not control can end up in a registry request, and a hostile repository could make the
tool read local files (review H1). The owner's answer is an allow-list per leaking option
(§11.1), one list of trusted registries, group configs only from trusted folders and never in
CI by default, an end-of-run summary that shows what the guards blocked, and documentation in
`--help`, the man page and the README.

## 2. Goals, non-goals, anti-goals

Goals

- PG1. A run from a group folder gives, per repository, the same rows as a run inside that
  repository with `--repo-root` (same files, same config, same decisions), group config aside.
  Exception: `walk.gitignore` of a nested project (§5.3, deferred).
- PG2. A group config applies to every repository below it. Each repository overrides it.
- PG3. One rule table decides style and update policy per reference category. The common case
  stays one line (`[pin] update = true`).
- PG4. Every user-visible default is defined once.
- PG5. Four verbosity levels with a fixed message inventory; warnings visible in JSON.
- PG6. A single-repository run without new config keys prints the same human report on
  stdout as today.
- PG7. Every option that may leak data has an allow-list, and the default list is the
  smallest useful one (§11.1).
- PG8. One end-of-run summary tells the user what was skipped or blocked and why (§10.6).

Non-goals

- PN1. No parallel execution of projects (sequential; §5.9).
- PN2. No new report status, no per-row `where`/`whose`/`style` keys in JSON.
- PN3. No `--strict` (warnings → exit code). See §10.5.
- PN4. No group layer in the global config and no `[pin]` in the global config.
- PN5. No converting branch refs or floating component versions to tags under `style = version`
  (§8.7; policy Q4).
- PN6. No compatibility layer for `[update]`, `[release_age]`, `kinds`, `--kind` (D33).
- PN7. No group folders outside `$HOME` (policy Q3; a later `PIN_TOOLKIT_GROUP_ROOT` can add it).
- PN8. Items deferred in §19 (`config show [PATH]`, per-project re-walk, floating-tag
  conversion).

Anti-goals (must not happen)

- PA1. A config file written by another user, or a group config in a folder the user did not
  list in `trusted-groups`, changes a run.
- PA2. A group or repo config sets credentials, the primary GitLab host, `json` or
  `concurrency` (spec §7.3).
- PA3. Variables, globs or config leak from one repository into another. (Followed includes
  are read as text by the variable design, V §6.1; their variables never become another
  project's.)
- PA4. Any verbosity level, or the summary switch, changes stdout in `--json` mode, or the
  exit code.
- PA5. A debug or verbose line contains a secret (D66 allow-list stays).
- PA6. `style = version` removes an existing digest as a side effect.
- PA7. A repository config marks a destination as trusted, or chooses which local files the
  tool reads (review H1).
- PA8. A CI job reads a configuration file outside its checkout by default (shared runner
  build directories, `owner-questions-research.md`).

## 3. Constraints

| Constraint | Source | Consequence here |
|---|---|---|
| Git root = first ancestor with a `.git` entry (dir or file) | spec §6.3, `walk::git_root` | a project root is the same test |
| Globs (`globset`, `literal_separator`) match the path relative to the git root | spec §6.3, D62 | relative to the **file's own** project root |
| Display paths relative to cwd for walked files, as passed for explicit ones | spec §6.3 | unchanged; rows need no project prefix |
| Repo config and repository content are untrusted | spec §7.3 | group/repo cannot set `hosts`; repo cannot set trust keys (§11.6); non-repo config files need an owner check (§6.4) |
| Argv and environment are trusted | spec §7.3 | trust keys may come from env and CLI |
| `json`, `concurrency`, `[hosts]` are global-only | spec §7.1, `repo::GLOBAL_ONLY` | also forbidden in group configs; new global-only keys in §11.6 |
| Fatal → stdout empty, exit 2, also with `--json` | D43 | global/env/CLI config errors stay fatal; a project's config error is not (§5.8) |
| Exit 0/1/2 = `Report::exit_code(check)` | spec §6.5 | computed once over the merged report |
| `--debug` is not a config key and changes no stdout | D66 | `verbosity` config key excludes `debug` |
| Presence-only flags, no `--no-*` twins | T-D8 | `-q`, `-v`, `--no-follow`, `--pin`, `--no-summary`, `--send-followed-text`, `--group-config-in-ci` |
| Unknown `PIN_TOOLKIT_*` only warns | spec §7.1 | new vars added to `KNOWN_VARS` |
| No real users yet | D33 | old keys are removed, not aliased |
| One file = one plugin; scan pure; resolve via `Ctx` | D10, D11, D38 | policy and trust lookups go through `Ctx` |
| `ignore` crate: a nested `.git` stops the parent's `.gitignore`/`info/exclude`; `.ignore` crosses | `ignore` 0.4.34 `dir.rs` (`stops_at_git_dir`) | discovery of nested projects needs no new walker |
| `CI_JOB_TOKEN` cannot call `GET /projects/:id` | GitLab "Job token access" | in CI the own registry path comes from `CI_REGISTRY_IMAGE` (§11.2) |
| GitLab projects API returns `container_registry_image_prefix` | GitLab API | the own registry path of a self-managed project (§11.2) |
| Shell-executor build directories can lie below the runner's `$HOME`, shared by jobs of one uid | `owner-questions-research.md` | no group layer in CI by default (PD33) |

## 4. Approaches considered

### 4.1 Project boundary

| | A. One project per run (today) | B. One project per git repo found (**pick**) | C. One project per directory with a `.pin-toolkit.toml` |
|---|---|---|---|
| Group folder run | misses files, wrong config | same as per-repo runs | depends on where files happen to be |
| Variable scope | crosses repos | one repo (owner: "variables never cross repos") | arbitrary |
| Cost | none | discovery + per-project config load | same as B |

B is the owner's decision (round 2).

### 4.2 Group config lookup

| | Walk start only | Filesystem root | Strictly below `$HOME`, owner-checked | **Below `$HOME`, in a `trusted-groups` folder, owner-checked, not in CI (pick)** |
|---|---|---|---|---|
| Same result from `G` and from `G/a` | no | yes | yes | yes |
| `/tmp`, `/builds` (shared CI volumes) | n/a | read: another job can drop a policy file | never read | never read |
| A clone of someone else's repository that contains a stray `.pin-toolkit.toml` in a subfolder holding further clones | read | read | read | read only if the user listed that folder |
| Shell-executor CI below the runner's `$HOME` | n/a | read | read | not read (CI) |
| Server group folders outside `$HOME` | yes | yes | no | no (PN7) |

The pick is the owner's (rounds 3 and 4, Q5); the `$HOME` bound stays (policy Q3).

### 4.3 Rule precedence across layers

| | **Layer first: closest layer decides, specificity inside (pick)** | Specificity first in files, env/CLI above (rev. 2) | Specificity first everywhere (CSS) |
|---|---|---|---|
| Group `whose = third-party, min-age-days = 7`, repo `[pin] min-age-days = 1` | third-party gets 1 | third-party gets 7 | 7 |
| `--update` vs repo rule `whose = own, update = false` | CLI wins | CLI wins | repo wins (breaks "CLI wins") |
| A repository author predicts the result from its own file | yes | needs every group file | needs every file |

Owner decision (policy Q1, PD13): closest layer first, then specificity, then order. A
repository's file decides every setting it sets.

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
| End-of-run summary | impossible | free |

Debug lines keep the existing live `Trace` (they must show where a slow run waits, D66).

### 4.6 Own and safe registries

| | `pin.own` + implicit own entries + a separate safe list (rev. 2 + review) | **One list `trusted-registries` (pick)** |
|---|---|---|
| What the user maintains | two lists with overlapping meaning | one list: "ours" |
| Same result on every machine | no (implicit entries from env) | yes, except the derived own path, which depends only on the project |
| Repository can widen it | `pin.own` in a repo file (then not usable as a safe list) | no (PA7) |

Owner decision (round 4, Q1+Q6).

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
- **Origin of a project** (rev. 3): host and path parsed from its `remote.origin.url`
  (`pin_core::git::origin`, V's `.git/config` parser, VD24). Used for the derived own registry path
  (§11.2). A loose project or a repository without `origin` has none.

### 5.2 Discovery

1. Walk bases as today (spec §6.3, D62): cwd; the git root of cwd with `--repo-root`; each
   explicit directory. The walker settings are today's (`hidden(false)`, `.git` filtered).
2. While walking, every directory `D ≠ base` with a `.git` entry is recorded as a project root.
   The walk continues into `D`. The `ignore` crate already stops the parent's `.gitignore` at
   `D` (it treats `D` as a new repository); `.ignore` files still cross, as today.
3. A nested repository hidden by its parent's `.gitignore` is not discovered (the walker never
   enters it). With `--no-gitignore` it is.
4. Each walked file is assigned to its project (§5.1).
5. Nested projects are included (owner: "every git repo found by the walk"; policy Q2). This
   includes submodules and vendored clones that are not git-ignored (PD2). Escape hatches
   (R2): a `.ignore` or `.gitignore` line in the superproject naming the path (the walker never
   enters it); or a repository config inside the nested clone with
   `[plugins.gitlab-ci] run = false` (the README notes that a new file makes a submodule
   dirty, so the `.ignore` line is the usual choice).
6. A project's file set never contains a file of a nested project. Variable-design consequence:
   `ProjectFiles::get(rel)` also refuses paths inside a nested project root (GitLab cannot read
   files of a submodule either) (PD3).

### 5.3 Per-project `walk.gitignore`

Discovery walks with the **start project's** value (the project containing the walk base) for
every project. Rev. 3 (review M10 d): the per-project re-walk is deferred (§19). A project
whose own folded `walk.gitignore` differs from the start project's gets one `config` warning:
`project {display}: walk.gitignore = {v} from its config does not apply in a run started in
{start display}; run inside it` (PD4). A run inside the project applies its value as today.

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
  prints exactly today's text on stdout (PG6, PD7).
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

Order: discovery walk → load the global config, env and CLI, then every project's group and
repo layers (§6) → route → run. All configs are loaded before any network call. A group file
shared by many projects is parsed once.

Errors (rev. 3, review L9, PD5):

- Global config, environment and CLI errors are **fatal** as today (exit 2, stdout empty, D43).
- An error in a group or repo file, or a key that layer may not set (§11.6), is an error **of
  each project that loads the file**: the message names the file and key, that project's files
  are not processed (no rows), the other projects run, and the run exits 2 at the end. The
  error is reported once per file as a per-file error of the config file (spec §6.5: stderr
  line `pin-toolkit: {file}: {message}`; JSON as today's per-file errors).
- A one-project run therefore prints the error and no rows, exit 2 — as today, except that
  stdout carries the (empty) report instead of nothing.

### 5.9 Execution and shared state

- Projects run one after another, sorted by root display; inside a project the plugins run
  in route order, as today (VD15: concurrency per plugin pass) (PD6: deterministic, and the
  shared memo serves later projects). Rev. 3 (review L2): the unit of work is (project,
  plugin), project-major.
- Per run (shared): `ResolverEnv` (registry and GitLab base URLs, credentials, network trace),
  the lookup memo, the OCI client, the GitLab client cache keyed by host, `Diagnostics`
  (§10.3), the derived-own-path memo (§11.2). GitLab clients are built for the union of all
  projects' resolve sets.
- Per project: the effective config, `Policy` (§8), `Trust` (§11.3), the resolve set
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
   → no group layer); compared on canonical paths (§6.4);
3. `D` is not inside a repository: neither `D` nor any ancestor of `D` strictly below `$HOME`
   has a `.git` entry (rev. 3, review M7, PD9). A submodule's superproject is skipped, and the
   group folder above the superproject still applies to the submodule;
4. `D` is a folder listed in the global `trusted-groups`, or lies below one (rev. 3, PD32);
5. `D/.pin-toolkit.toml` exists and passes the owner check (§6.4);
6. no CI (rev. 3, PD33): the environment variable `CI` is unset, empty, `false` or `0`, or
   `group-config-in-ci` is on.

Order: outermost first (lowest precedence), innermost last. `$HOME/.pin-toolkit.toml` is never
read (the global config is the user-wide place; PD8).

A `.pin-toolkit.toml` that meets 1–3 but fails 4 is ignored with one `trust` warning per file
and run: ``{path}: group config ignored: {dir} is not in trusted-groups ({global config
path})``. One that fails 6 is ignored with one note: ``{path}: group config ignored in CI (set
group-config-in-ci to use it)``.

`trusted-groups` (global config only, §11.6): a list of absolute paths or `~/…` paths, each
strictly below `$HOME` after canonicalisation; otherwise the global config is invalid (fatal):
``{global path}: trusted-groups entry `{e}` must be a folder below $HOME``. An entry trusts
the folder and its subtree. Default: empty (no group layer until the user opts in).

**Group folders** (`ProjectEnv.group_dirs`, §9.2) are the chain's directories meeting 1–4 and
6, with or without a config file. They are where V looks for sibling checkouts (V §6.1), so
following reads no checkout outside a trusted folder and none in CI by default.

The walk start plays no role: running in `G`, `G/a` or `G/a/sub` gives `a` the same chain (PG1).

### 6.2 Layers

```
default < global < group₁ (outermost) < … < groupₙ (innermost) < repo < env < cli
```

`Effective::fold(&[Layer])` is unchanged in shape; group layers are ordinary layers between
global and repo. Fold rules per key (rev. 3, PD34):

- Scalars: last wins (spec §7.1).
- **List keys between file layers** (global, group, repo): the nearest layer that sets the key
  replaces every farther value; `[]` clears. This covers `files`, `gitlab-hosts` (already
  replaced), `ignore` and `image-paths` (concatenated before rev. 3) and `trusted-registries`.
- List keys from env and CLI: as today (`--image-path` adds to the folded file value and dedups);
  `PIN_TOOLKIT_TRUSTED_REGISTRIES` and `--trusted-registry` add the same way (§11.2).
- `pin.rules`: not a list in this sense; every layer's rules stay and carry their layer rank
  (§8.4). With closest layer first, a repository's `[pin]` already overrides every group rule
  for the settings it sets (designer's call: replacing would also drop group rules for
  settings the repository never mentions).
- `plugins.<id>.sources` (variable design): merges per key, last wins.

### 6.3 Schema

Same parser and schema as a repository config (`config::repo::parse`), `version = 1` required,
plus the group-layer trust keys of §11.6 (`trusted-registries`, `trust-gitlab-registry`) and
local paths in `[plugins.gitlab-ci.sources]` (VD48). `GLOBAL_ONLY` keys are refused with the
layer named:
``{path}: `hosts` is a global-only key; it is not allowed in a group config``
(repo files keep "…in a repository config"). A repository file setting a trust key:
``{path}: `trusted-registries` is not allowed in a repository config (a repository cannot mark
destinations as trusted; see README "Leak guard")``.

Paths inside any config file (`plugins.gitlab-ci.sources` values from the variable design) are
relative to the directory of the file that contains them. Globs (`files`) are relative to the
project root of the file being matched (PD10: a group's `files` must mean the same thing in
every repository).

### 6.4 Ownership check (security)

A config file that does not sit at a git root (group files, and a loose project's
`.pin-toolkit.toml`) must be a regular file (not a symbolic link; `symlink_metadata`) owned by
the effective user (Unix: `uid() == geteuid()`), and its directory is compared on its
canonical path for the `$HOME` and `trusted-groups` tests (rev. 3, review L7). Otherwise it is
a config error of every project that would load it (§5.8):
`pin-toolkit: {path}: not owned by the current user (a config file outside a git repository must be)`
or `… is a symbolic link (a config file outside a git repository must not be)` (PD11). On
non-Unix targets the owner part is skipped.

Threats and answers:

| Threat | Answer |
|---|---|
| Another user drops `/tmp/.pin-toolkit.toml` or `/builds/.pin-toolkit.toml` (shared runner volume) to turn pinning off or `--check` green | never read: outside `$HOME` (§6.1) |
| Another job of the same runner uid drops a file in a shell-executor build directory below `$HOME` | never read in CI by default (PD33) |
| A cloned repository brings a folder of further clones with its own `.pin-toolkit.toml` | read only if the user listed that folder in `trusted-groups` (PD32); else a `trust` warning |
| A root-owned or foreign file under `$HOME`, or a symlink to one | owner and symlink check, config error |
| A group file sets credentials or the primary host | refused like in a repo config (§6.3); no new trust |
| A repository config sets `trusted-registries` or a local `sources` path | refused (§6.3, VD48; PA7) |
| Same-uid attacker outside CI | out of scope: it can edit the trusted global config too (spec §7.3) |
| Group config makes local and CI runs differ | inherent: CI clones one repository and ignores group files by default. Documented (R3) |

### 6.5 `--no-config`, `--config`, `PIN_TOOLKIT_CONFIG`

- `--no-config`: no group and no repo layers for any project. The global layer stays (today's
  rule for the global file is unchanged).
- `--config F` (must exist) / `PIN_TOOLKIT_CONFIG=F`: `F` replaces the group **and** repo layers
  of every project, origin label `repo`, parsed with the repository schema (no trust keys)
  (PD12: "use this file instead of the discovered ones" is one rule; a mixed chain would be
  hard to predict). No owner check on `F` (argv and env are trusted, spec §7.3).

### 6.6 `config show`

- `pin-toolkit config show` shows the project that contains the cwd, without walking.
  `config show [PATH]` (PD14) is deferred (§19); `cd a && pin-toolkit config show` does the
  same.
- New lines after `config.global-file`: `config.group-files = ["../.pin-toolkit.toml"]`
  (outermost first; `[]` when none, also when ignored in CI or untrusted) and the trust keys
  of §11.6.
- `--origin` labels: `default`, `global`, `group`, `repo`, `env`, `cli`. All group files share
  the label `group`; `config.group-files` names them (PD15: keeps the label set closed). Keys
  with contributions from several layers (env/CLI additions to a list) join them in order,
  e.g. `# global+cli`.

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

/// A built-in rule; becomes a `Rule` of layer `default` (rank 0).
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

// ---- Trust (§11; rev. 3) ----
/// `trusted-registries`: configured entries. The project's own registry path (§11.2)
/// is added at run time whatever this list says.
pub const TRUSTED_REGISTRIES: &[&str] = &[];
/// `trust-gitlab-registry`: the whole registry host of a self-managed GitLab (§11.4).
pub const TRUST_GITLAB_REGISTRY: bool = false;
/// `send-followed-text`: V's leak-guard opt-in (VD47).
pub const SEND_FOLLOWED_TEXT: bool = false;
/// `trusted-groups`: folders whose group configs are read (§6.1).
pub const TRUSTED_GROUPS: &[&str] = &[];
/// `group-config-in-ci`: read group configs although `CI` is set (§6.1).
pub const GROUP_CONFIG_IN_CI: bool = false;
/// The public GitLab and its registry: never `own` by host, no derived lookup needed (§11.2).
pub const PUBLIC_GITLAB: &str = "gitlab.com";
pub const PUBLIC_GITLAB_REGISTRY: &str = "registry.gitlab.com";
/// Public registries: a `trusted-registries` entry for one of these must name a path (§11.2).
pub const PUBLIC_REGISTRIES: &[&str] = &["docker.io", "ghcr.io", "quay.io", "registry.gitlab.com",
    "gcr.io", "public.ecr.aws", "mcr.microsoft.com", "registry.k8s.io", "nvcr.io"];

// ---- Output (§10; rev. 3) ----
/// End-of-run summary on stderr (§10.6).
pub const SUMMARY: bool = true;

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

Removed in rev. 3: `OWN` and `NEVER_IMPLICITLY_OWN` (replaced by the trust constants, §11),
the `VERSION_PROBES` cap (§8.7, floating-tag conversion deferred). `Verbosity` lives in
`pin-toolkit` (§10). The exact type names in `pin_core::policy` are in §8.9.

### 7.2 How plugins contribute

They do not. Plugin crates export facts only (kind ids, help, scanning, resolving). Removed:
`KindSpec::default_on` (a kind that should be off by default is one `RULES` line
`what = "<p>:<k>", style = off`), `PluginMeta::default_files`/`pin_gitlab_ci::DEFAULT_FILES`
(moved to `PLUGINS`), `config::DEFAULT_CONCURRENCY`, the `gitlab.com` literal of the host
chain, `Default for AgePolicy` and any `Default` on `UpdatePolicy` (PD16: without `Default` the
type checker rejects a default defined anywhere else). Structural empties (`ImagePaths`
empty, `RefPatterns` empty) are not defaults and stay.

Internal limits are constants, not settings; they stay in their modules: retry caps, Hub
limits, cooldowns, V's follow budget (VD54: 1 MiB, 100 000 nodes), the number of sites per
summary line (§10.6: 3).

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

[[pin.rules]]                      # a category: ≥ 1 selector, ≥ 1 setting
what = "gitlab-ci:include"         # "<plugin>" or "<plugin>:<kind>"
style = "off"

[[pin.rules]]
whose = "third-party"              # "own" | "third-party"  (own = trusted-registries, §8.3)
min-age-days = 7

[[pin.rules]]
where = "variable-part"            # "literal" | "variable" | "variable-part"
style = "off"
```

Validation (an error of the file's projects, §5.8; message names the file and key, e.g.
`pin.rules[1].where`):

- unknown keys (`deny_unknown_fields`); wrong types;
- `what`: unknown plugin or kind → today's `unknown_plugin`/`unknown_kind` messages;
- `where = "input-default" | "recipe"` → ``{path}: pin.rules[{i}].where: `input-default` is
  reserved for a later version`` (PD17: accept later without breaking configs now);
- a rule without selector → ``{path}: pin.rules[{i}] has no selector; settings for every
  reference go in [pin]``; a rule without setting → ``{path}: pin.rules[{i}] sets nothing``.

Selectors take one value each (PD18: lists multiply the specificity cases; two rules say the
same). Rev. 3: `pin.own` is gone; `own` is defined by the top-level `trusted-registries`
(§8.3, §11.2), which a repository file cannot set.

The global config does not accept `[pin]` (PN4; spec keeps policy repository-level so that
everyone running a repository gets the same result).

### 8.2 `where` (interface for the variable design)

`where` classifies the **edit site** of a decision unit (the variable design's group), relative
to the reference it pins:

| Value | Edit site | Example (edit site in bold) |
|---|---|---|
| `literal` | text inside the reference value at the scanned position itself (`image:`, `services:`, component, include `ref`, image-path value) — also when other parts of that value are variables | **`image: alpine:3.20`**; `component: $CI_SERVER_FQDN/g/p/n@`**`1.2.0`** (V S8); `image: $REG/app:`**`1.2`** |
| `variable` | the value of a variable definition that is the **whole** composed reference | `IMG: `**`alpine:3.20`** + `image: $IMG` |
| `variable-part` | the value of a variable definition that is a **proper part** of the composed reference | `TAG: `**`"3.20"`** + `image: alpine:$TAG` |
| `input-default` | *reserved*: the default of a `spec:inputs` entry. Until it exists, image-path values are `literal` | — |
| `recipe` | *reserved*; meaning defined by its own design | — |

Every per-file finding today is `literal`. Default: all three are on (owner round 2b; `RULES`
is empty). Turning `variable` and `variable-part` off does not stop use-site literals such as
`$REG/app:1.2` from being pinned (owner round 3 Q3; V VD34). The README states the caveat:
programs that read a variable only from the environment (make, build scripts,
testcontainers) cannot be seen; switch `variable-part` off for them.

### 8.3 `whose`

`own` iff the reference's **location** is "ours" (`Trust::ours`, §11.3); else `third-party`
(also when no location can be derived). Misclassifying toward `third-party` is the safe
direction (stricter rules usually target it).

Location per kind (`Location`, §8.9; the variable design's `Plugin::location()` returns the
same):

| Kind | Location |
|---|---|
| image, service, image-path | canonical registry host (`docker.io` when none; `index.docker.io`, `registry-1.docker.io` → `docker.io`, as `oci::creds::canonical_host`) + `/` + repository (`library/x` for a one-segment Docker Hub name) |
| component | host + `/` + project path (address without `/name@version`) |
| include (project) | the GitLab server it is fetched from (V §6.5; rev. 3, review L5) + `/` + project |
| a composed reference (variable design) | computed from the composed text |

"Ours" (rev. 3, owner round 4, PD38) = the location matches an entry of `trusted-registries`
(folded, §11.2), or the project's derived own registry path (§11.2), or — with
`trust-gitlab-registry` — the registry host of the project's self-managed GitLab (§11.4); or
the location is a component or project include on the project's GitLab server (V §6.5) and
that server is not `gitlab.com` (owner round 3 Q6: "own = GitLab host + trusted registries";
on the public host the host says nothing about ownership).

Matching (PD19): entry host = location host (an entry without port matches any port; with
port, only that port); entry path, when present, = the location path or a `/`-separated prefix
of it (`registry.example.com/team` matches `registry.example.com/team/app`, not
`registry.example.com/teamx`). No globs. Hosts compare case-insensitively, paths as written
(registries lowercase repository paths; GitLab paths are compared lowercased, §11.2).

Rev. 3 removed the implicit entries (explicit primary host, `[hosts]` keys) and `pin.own`
(policy Q7 superseded by owner round 4): one list, the same on every machine except the
derived path, which depends only on the project.

### 8.4 Precedence

Every rule (each layer's `[pin]` table counts as a rule with no selector) gets a key
(rev. 3, owner via policy Q1, PD13):

```
key(r) = (layer, n, k, index)
layer  = rank: default 0, group₁…groupₙ 1…n, repo n+1, env n+2, cli n+3
n      = number of selectors set (0–3)
k      = 1 if `what` names a kind (`plugin:kind`), else 0
index  = position in its file (or on the command line)
```

Rules sorted ascending by key; a decision applies every matching rule in that order, each
overwriting the settings it sets. So, per setting: the closest layer wins (CLI, then env, then
the repository file, then the inner group files); inside a layer the more specific rule; then
the later rule. This order is total (index is unique per layer).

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

`Decision = { style: Style, update: UpdatePolicy, rule }` (UpdatePolicy unchanged:
`enabled, allow_major, min_age_days, unknown_age`).

Kind pre-filter: `kind_off(p, k) = ∀ w ∈ {literal, variable, variable-part}, ∀ o ∈ {own,
third-party}: decide(p, k, w, o).style = off`. `Selection.kinds` is built from it, so a plugin
does not even scan a kind that is off everywhere (today's `kinds = {x = false}` behaviour).

Rev. 3 (review M3, owner round 3 Q3): the variable pre-filter `where_off` is removed. The
variable design's pass always runs (V VD34); groups whose class is off get the row below.

`style = off` for a scanned reference or group: no lookup, no edit, one row
`skipped (pinning off by {rule})` at its site (edit site for a group), where `{rule}` is the
`Decision.rule` label (§8.9), e.g. `skipped (pinning off by pin.rules[1] in repo)`,
`skipped (pinning off by --no-variables)`, reason class `off` (§10.6). A kind that is off
everywhere is not scanned and has no rows (today's `kinds` behaviour). PD31: the variable
design needs a visible row when a definition is not pinned because of its class (its S17),
and one rule for every scanned reference is simpler than per-dimension exceptions. The unit
still counts in the variable design's sharing rules (VD35).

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
A digest or commit sha already present is never removed (PA6).

| Kind | `digest` (default, today) | `version` |
|---|---|---|
| image, service, image-path | `repo:tag@sha256:…` | see below |
| component | `host/p/n@<sha40>  # 1.2.0` | `@<sha40>` → ok. `~latest`, `.x`, partial → skipped `catalog-managed version` (unchanged). Exact semver → resolve to verify it exists → ok, no write. Anything else (branch) → skipped `not a version: {ref} (style = version)` |
| include (project) | `ref: <sha40>  # ref` | sha → ok; `$…` → skipped `templated reference` (unchanged); ref that `ver::docker::parse` reads with ≥ 3 release parts (`v` allowed) → resolve → ok, no write; else → skipped `not a version: {ref} (style = version)` |

Image `version` (rev. 3, review M10 b: exactness only; `pin_core::oci::decide`, new
`version_check`):

1. `t` = tag (`latest` when none). Digest present → `Current` (ok).
2. `v = ver::docker::parse(t)`. If `v` has ≥ 3 release parts → HEAD the manifest (existence)
   → `Current` (ok, no write); errors as today (unresolved).
3. Else → skipped `no exact version for tag {t} (style = version)`, reason class `policy`.

The release-age guard does not apply (nothing is updated). With `update = true`: an exact tag
is updated as today (compatible = same suffix and release length; age guard as today),
written as `repo:new` without digest, status `updated`; a floating tag stays skipped.
Components and includes have no update yet (M4b-2).

PD22 (revised): `version` means "keep exact versions, without digests". Converting floating
tags (`node:20` → `node:20.11.1`) by digest match is deferred (§19). Branches and floating
component versions are skipped (PN5; policy Q4).

`--check`: a `version` run writes nothing for exact tags, so it adds no exit 1 of its own.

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
pin.rules[0] = {what = "gitlab-ci:include", style = "off"}  # group
pin.rules[1] = {whose = "third-party", min-age-days = 7}  # repo
pin.rules[2] = {what = "gitlab-ci:image", where = "variable-part", style = "off"}  # cli
```

  `pin.rules` lines are in ascending precedence (§8.4); `pin.rules = []` when there are none.
  Values are inline TOML (round-trippable, a step on the §14.1 carry-over). Trust lines: §11.6.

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
    pub set: Settings, pub key: (u16, u8, u8, u16), pub label: String /* §8.4, e.g. "pin.rules[1] in repo" */ }
pub struct Location { pub host: String, pub port: Option<u16>, pub path: String,
    pub kind: LocationKind }                                 // Registry | GitLabProject (component, include)
pub struct Subject<'a> { pub plugin: &'a str, pub kind: &'a str, pub where_: Where, pub whose: Whose }
pub struct Decision { pub style: Style, pub update: UpdatePolicy, pub rule: String /* label of the last rule that set style */ }
pub struct Policy { base: BaseSettings, rules: Vec<Rule> /* sorted */, trust: Arc<Trust> /* §11.3 */ }
impl Policy {
    pub fn new(base: BaseSettings, rules: Vec<Rule>, trust: Arc<Trust>) -> Policy; // sorts
    pub fn whose(&self, l: &Location) -> Whose;          // = if trust.ours(l) { Own } else { ThirdParty }
    pub fn decide(&self, s: &Subject) -> Decision;
    pub fn kind_off(&self, plugin: &str, kind: &str) -> bool;
}
```

`Ctx` loses `pub update: UpdatePolicy` and gains `policy: Arc<Policy>` plus
`Ctx::decide(&Subject) -> Decision` and `Ctx::trusted_destination(&Location) -> bool` (§11.3).
`decide_image(ctx, r)` becomes `decide_image(ctx, r, &Decision)`. Plugins build the
`Subject`: per-file targets use `Where::Literal`; the variable design uses the group's
edit-site `Where`. `whose` comes from `Policy::whose(&location)`; `pin_core::oci` and
`pin-gitlab-ci` provide the `Location` of their references.

---

## 9. Interfaces for the variable-resolution design

### 9.1 Project boundary

One project pass per (project, plugin) (§5.1, §5.9). `ProjectEnv.git_root` = project root (for
a loose project: its root directory). `ProjectFiles` holds the project's run files;
`get(rel)` refuses paths that leave the root **or enter a nested project root** (§5.2.6).
Variables, context files and include resolution never cross projects (PA3).

### 9.2 `ProjectEnv` additions

```rust
pub struct ProjectEnv {
    // … variable design fields …
    pub display_root: String,       // §5.5
    pub group_dirs: Vec<PathBuf>,   // §6.1 group folders (trusted, not in CI by default), innermost first, with or without a config file
    pub follow: bool,               // effective plugins.<id>.follow (§9.6)
    pub origin: Option<Origin>,     // §5.1: host + path of remote.origin.url
}
```

`group_dirs` is where a sibling repository can be looked for (owner: "sibling repo in group
folder auto-mapped by git remote path"); the `$HOME`, not-in-a-repository, `trusted-groups`
and CI rules of §6.1 apply, so following reads nothing outside a trusted folder either.
`ProjectEnv` carries no policy; decisions and trust go through `Ctx` (D38).

### 9.3 `where`, `whose`, `style`

§8.2–§8.5, §8.9. For a group: `where` from its edit site (its class, VD33); `whose` from the
composed reference; `style = off` → no edit, row `skipped (pinning off by {rule})`, still
counted for sharing (VD35).

### 9.4 Diagnostics

`Ctx::warn(class, file: Option<&str>, line: Option<usize>, message)` and `Ctx::note(…)`
(§10.3). "External include could not be read" is a `follow` warning; "include read from
<path>" is a note; V's leak-guard opt-in notice and foreign-owned checkouts are `trust`
warnings.

### 9.5 Defaults

`follow` lives in `defaults::PLUGINS` (§7.1); `variable` and `variable-part` on = an empty
`defaults::RULES`; the trust defaults are in §7.1. There is no `variables` key (V VD31).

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
| Meaning | `true`: the plugin reads external includes and downstream pipelines (sources and network use defined by V §6.1, §6.3); `false`: they are not read, and the variable uses of pipelines that have any are skipped (V VD41: an unseen include may read anything; there is no "assume they read nothing" mode) |

PD24: env and CLI exist because following can touch the network and offline runs need a
switch. Rev. 3 (policy Q5): one switch; there is no `follow-remote`. The README places
`--no-follow` next to `--no-variables` for repositories with external includes.

### 9.7 Downstream pipelines and the reader rule

The variable design states the rule once (V §5.6, VD53): a use that only **pulls** the same
artifact (here or in a followed downstream pipeline) does not block a pin; a **non-pull** use
(push target, a script or argument that reads the variable) blocks it. This document adds
nothing to the rule; its skips have reason class `shared` (§10.6), and the README quotes the
rule verbatim (§12.3).

---

## 10. Verbosity, diagnostics and the end-of-run summary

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
- Rev. 3, the summary switch (§10.6): global `summary = true|false`, `PIN_TOOLKIT_SUMMARY`
  (boolean), `--no-summary` (presence-only); folds like `verbosity`; default
  `defaults::SUMMARY = true`.

### 10.2 What each level prints

| Output | quiet | default | verbose | debug |
|---|---|---|---|---|
| stdout human rows `ok`, `skipped` | – | ✓ | ✓ | ✓ |
| stdout human rows `pinned`, `updated`, `unresolved`; total, per-plugin, per-project lines; `follow-up:` | ✓ | ✓ | ✓ | ✓ |
| stdout `--json` | identical at every level, with or without the summary | | | |
| stderr errors (per-file errors, project config errors, fatal) | ✓ | ✓ | ✓ | ✓ |
| stderr warnings | – | ✓ | ✓ | ✓ |
| stderr notes | – | – | ✓ | ✓ |
| stderr debug lines | – | – | – | ✓ |
| stderr end-of-run summary (§10.6), when on | – | ✓ (≤ 3 sites per line) | ✓ (all sites) | ✓ (all sites) |

PD27 (confirmed, policy Q6): quiet filters `ok`/`skipped` rows from the human report so a CI
log shows only what changes or fails; the totals still count them. Quiet also hides the
summary (it is about skips and warnings, which quiet hides).

Message inventory (stderr; every interpolated value `term::escape`d):

| Message | Class |
|---|---|
| `pin-toolkit: {file}[:{line}]: {message}` (per-file error, project config error) | error |
| `pin-toolkit: {fatal}` | error |
| `pin-toolkit: warning: ignoring unknown environment variable {VAR}` (was without `warning:`) | warning (`config`) |
| `pin-toolkit: warning: skipped (plugin {id} not in this build)` (was without `warning:`) | warning (`config`) |
| `pin-toolkit: warning: plugin {id} not in this build (named by --only/PIN_TOOLKIT_ONLY; a run exits 2)` (was `note:`) | warning (`config`) |
| `pin-toolkit: warning: {file}:{line}: {message}` (ignore-file line) | warning (`config`) |
| `pin-toolkit: warning: project {display}: walk.gitignore = … does not apply …` (§5.3) | warning (`config`) |
| `pin-toolkit: warning: {path}: group config ignored: {dir} is not in trusted-groups (…)` (§6.1) | warning (`trust`) |
| `pin-toolkit: warning: own registry path of {display} unknown ({reason}); only trusted-registries count` (§11.2) | warning (`trust`) |
| variable design: unreadable external include or downstream pipeline, unfollowable include, bad `sources` entry | warning (`follow`) |
| variable design: `send-followed-text` notice, foreign-owned checkout | warning (`trust`) |
| `pin-toolkit: note: project {display}: group {files or none}; repo {file or none}` (one per project) | note |
| `pin-toolkit: note: {path}: group config ignored in CI (set group-config-in-ci to use it)` | note |
| `pin-toolkit: note: project {display}: own registry path {prefix} ({from})`, `{from}` ∈ `gitlab.com`, `GitLab API`, `CI_REGISTRY_IMAGE` | note |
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
pub enum WarnClass { Follow, Trust, Config, Other }      // as_str: "follow", "trust", "config", "other" (PD43)
pub struct Diagnostic { pub severity: Severity, pub class: WarnClass, pub file: Option<String>,
    pub line: Option<usize>, pub message: String }       // notes use WarnClass::Other
pub struct Diagnostics { /* Mutex<Vec<Diagnostic>> */ }
impl Diagnostics { pub fn warn(&self, class: WarnClass, …); pub fn note(&self, …); pub fn take(&self) -> Vec<Diagnostic>; }
```

One `Diagnostics` per run, shared through `Ctx`. The toolkit's own warnings (env, ignore files,
plan notices, trust) go into it too. Rendering at the end: dedup by `(severity, file, line,
message)` (V: followed files dedup without line, L3), sort by `(file, line, message)` with
file-less entries first, filter by level.

stderr order: debug lines (live, as today); notes; per-file and project config error lines;
then **either** the summary block (summary on and level ≥ default; it contains the warnings,
§10.6) **or** the warnings (summary off). Warnings are printed once. On a fatal exit the
diagnostics collected so far (e.g. unknown environment variables) print, filtered by level,
before the fatal line, and no summary is printed.

### 10.4 JSON

Top-level `warnings` (always present, possibly empty): `[{"class": "follow", "file":
"<display>", "line": n, "message": "…"}]`, `file`/`line` omitted when absent, `message` without
the `pin-toolkit: warning: ` prefix, `class` from the closed set of §10.3 (rev. 3). Same dedup
and order as stderr. Rows with status `skipped` or `unresolved` carry `reason_class` (§10.6;
V VD56). Notes, debug lines and the summary block are not in JSON (PD29: notes are human
diagnostics; JSON must not depend on the level or the summary switch, PA4; the summary is
derivable from `results[].reason_class` and `warnings`). Additive keys, `schema_version` stays
1 (VD20 precedent). A fatal run still prints no JSON (D43).

### 10.5 Exit codes

Warnings never change the exit code (PD30). A warning reports reduced reach (something could
not be read); its consequence on a reference already shows as a `skipped` or `unresolved` row,
and `unresolved` already gives exit 1. A `--strict` mode is PN3. The summary changes nothing
either.

### 10.6 End-of-run summary (rev. 3, owner round 4)

At the very end of stderr, one block that answers "what did not get pinned, and why". Printed
when the summary is on (§10.1), the level is `default` or higher, and there is anything to
report (≥ 1 `skipped` or `unresolved` row, or ≥ 1 warning); otherwise nothing.

```
pin-toolkit: summary: 9 skipped, 1 unresolved, 2 warnings
pin-toolkit: summary: trust: 3 skipped (leak guard: text from followed files, untrusted registry; see trusted-registries): .gitlab-ci.yml:12, .gitlab/ci/b.yml:4, b/.gitlab-ci.yml:9
pin-toolkit: summary: follow: 2 skipped (an include could not be read or is not followed): .gitlab-ci.yml:30, .gitlab-ci.yml:31
pin-toolkit: summary: error: 1 unresolved (lookup failed): .gitlab-ci.yml:40
pin-toolkit: summary: shared: 1 skipped (a variable is also read elsewhere): .gitlab-ci.yml:3
pin-toolkit: summary: off: 3 skipped (pinning off by configuration)
pin-toolkit: warning: teama/ci-lib:build.yml: include could not be read (403 Forbidden; …)
pin-toolkit: warning: send-followed-text is on: text from followed files was sent to evil.example.com
```

- Line 1: counts. Then one line per reason class present, in the fixed order `trust`,
  `follow`, `error`, `shared`, `outside`, `unknown-value`, `frozen`, `policy`, `off` (most
  actionable first; designer's call), with the count, a fixed explanation per class, and the
  sites (`file:line`, sorted, deduped): at most 3 then `, … +{n} more` at `default`, all at
  `verbose`/`debug`. Class `off` lists no sites (the configuration chose it).
- Then the run's warnings (all classes, the §10.3 order and text), which are not printed
  elsewhere.
- Prefix `pin-toolkit: summary: ` on every summary line, so a log grep finds it; every value
  escaped.

**Reason classes** (closed set, PD43; `Row.reason_class`, JSON `reason_class`). The builder
maps every reason text to one class (table left to the builder, V §15):

| Class | Meaning | Examples |
|---|---|---|
| `trust` | a trust guard blocked it | V leak guard `skipped (text from … (leak guard))`; D45 `unresolved (<host>: not trusted for credentials …)` |
| `follow` | an include or downstream pipeline could not be read, or is not followed | `skipped (include … could not be read (…))`, `… is not followed (follow = false)`, `… template:… is not followed in this version` |
| `error` | a lookup or internal step failed | today's `unresolved (…)` network and not-found reasons; `unresolved (internal: …)` |
| `shared` | the value is also used elsewhere in a way that blocks the pin, or for different artifacts (V §5.6, VD53) | `skipped ($TAG is also used at f:l (script))`; `unresolved ($TAG is used for different artifacts: …)` |
| `outside` | the definition is not in this run's files | `skipped ($X is defined in f, which is not in this run's files)` |
| `unknown-value` | the value is not known before run time | `skipped ($CI_COMMIT_TAG is set at run time)`; `… is not defined in the CI files …` |
| `frozen` | the definition is in a place the tool must not edit (V `frozen`) | conditional-include definitions (V §6.1) |
| `policy` | the tool's rules leave this form alone | `templated reference`, `catalog-managed version`, `not a version: …`, `no exact version for tag …`, `unparseable reference`, `no safe place for comment`, ignore-pattern skips |
| `off` | a pinning rule turned it off | `skipped (pinning off by …)` |

PD41: the summary uses the collected diagnostics and the rows (no new state); JSON gets only
the two class keys, because consumers can group themselves and JSON must not depend on the
switch.

---

## 11. Trust (rev. 3)

### 11.1 General rule: every leaking option has an allow-list

Owner round 3: every option that may send data somewhere, or read data the user did not
choose, is bounded by an allow-list of safe items, and the default list is the smallest
useful one (PG7, PD39). New options must add a row here.

| Option or behaviour | What may leak | Allow-list (and default) | Who may widen it |
|---|---|---|---|
| Registry lookups whose text comes from followed files (V VD47, leak guard) | text of another project's files (possibly secrets via `!reference`) in a registry request (path, tag, DNS name) | `trusted-registries` (§11.2); default: the project's own registry path; plus the project's self-managed GitLab server for components and includes. Opt-out: `send-followed-text` (§11.5), with a warning | global, trusted group, env, CLI (§11.6) |
| Whole registry of a self-managed GitLab | as above | `trust-gitlab-registry` (§11.4); default off; never on `gitlab.com` | global, trusted group, env |
| Public registries | as above, to a host anyone can publish on | a `trusted-registries` entry for a host in `PUBLIC_REGISTRIES` must name a path (designer's call, §11.2) | — |
| Group configs (§6.1) | a foreign or stray file changes policy, `--check` results or trust | `trusted-groups` (folders); default: none. In CI: none unless `group-config-in-ci` | global only (list); global, env, CLI (CI opt-in) |
| Local follow sources (V §6.1, VD48) | the tool reads local files a repository chose (review H1) | local `sources` paths only from the global config or a trusted group config; a checkout must have the project as its origin | global, trusted group |
| Sibling checkouts in group folders (V §6.1) | as above | `group_dirs` = trusted group folders (§6.1); none in CI by default | as group configs |
| Checkouts owned by another user (V VD49) | a foreign file read with reduced trust | inside a `trusted-groups` folder only (like git's `safe.directory`) | global only |
| GitLab credentials (D31, D37, D45) | a token sent to a host | primary host + global `[hosts]` bindings (unchanged) | global, env, CLI (unchanged) |
| GitLab API reads while following (V §6.1) | include addresses (written in the repository) and the token to a GitLab host | the resolve set `{primary} ∪ gitlab-hosts` (D40) and the credential bindings above | unchanged |
| Registry credentials | registry auth sent to a host | the per-host entries of the user's registry auth file (unchanged) | the user |
| Debug output (D66) | secrets in logs | the D66 field allow-list (unchanged) | — |

### 11.2 `trusted-registries`

```toml
trusted-registries = ["registry.example.com/team", "harbor.internal:8443", "docker.io/myorg"]
```

- Top-level key; entries `host[:port][/path]` (host rules as `gitlab-hosts`, path
  `[a-z0-9._/-]+`, no trailing `/`), matched as prefixes (§8.3, PD19). Invalid entry →
  ``{path}: invalid trusted-registries entry `x` ``.
- An entry without path whose host is in `defaults::PUBLIC_REGISTRIES` is invalid:
  ``{path}: trusted-registries entry `docker.io` would trust a whole public registry; name a
  path (e.g. docker.io/myorg)`` (owner: never whole public registries; designer's call to make
  it an error, not just a default).
- Meaning: "ours" (PD35): a safe destination for V's leak guard **and** `own` for `whose`
  (§8.3). One list (owner round 4).
- Layers (§11.6): global, trusted group, env `PIN_TOOLKIT_TRUSTED_REGISTRIES` (comma-separated),
  CLI `--trusted-registry PREFIX` (repeatable). Between file layers the nearest list replaces
  (PD34); env and CLI add to it (designer's call: their use is "also trust this one for this
  run", e.g. in a CI job).

**Derived own registry path** (owner round 4, PD36): every project also trusts its own
registry path, whatever the list says (designer's call: the path lives on the server that
already holds the project; clearing it protects nothing). It is derived from the project's
origin (§5.1), lazily (only when the leak guard or a `whose` selector needs it), memoised per
project:

1. Origin host = `PUBLIC_GITLAB` (`gitlab.com`): `registry.gitlab.com/<origin path,
   lowercased>`, offline.
2. In GitLab CI (`GITLAB_CI=true`) and `CI_PROJECT_PATH` equals the origin path and
   `CI_SERVER_HOST` the origin host (case-insensitive): `CI_REGISTRY_IMAGE`.
3. Else, if the origin host is in the project's resolve set: `GET /projects/:id` on it (with
   the credentials D31/D37/D45 allow), field `container_registry_image_prefix`.
4. Else, or on failure (no token, 4xx/5xx, field empty because the registry is off): no
   derived path; when the leak guard or a `whose` rule needed it, one `trust` warning per
   project: `own registry path of {display} unknown ({reason}); only trusted-registries count`.

Reconciliation with V (designer's call): V removed CI environment variables as **variable
sources** (`$CI_REGISTRY_IMAGE` is never expanded from the environment, V §6.5). Step 2 reads
`CI_REGISTRY_IMAGE` only as a trust input, because `CI_JOB_TOKEN` cannot call
`GET /projects/:id`, so in CI the API step would always fail. Environment input is trusted
(spec §7.3), and the path check ties it to the project being processed: in a group-folder run
inside CI only the CI project itself matches.

### 11.3 Interface

```rust
// pin_core::policy (pure)
pub struct RegistryPrefix { pub host: String, pub port: Option<u16>, pub path: Option<String> }
pub struct Trust {
    pub registries: Vec<RegistryPrefix>,       // folded trusted-registries (+ env/cli additions)
    pub derived: OnceLock<Option<RegistryPrefix>>, // §11.2, filled lazily by the toolkit
    pub gitlab_registry: Option<RegistryPrefix>,   // §11.4: host-only entry when opted in
    pub gitlab_server: Option<(String, Option<u16>)>, // project's self-managed GitLab server; None on gitlab.com
}
impl Trust {
    /// "Ours" (§8.3): registries ∪ derived ∪ gitlab_registry match a Registry location;
    /// gitlab_server matches a GitLabProject location.
    pub fn ours(&self, l: &Location) -> bool;
    pub fn parse_entry(s: &str) -> Result<RegistryPrefix, String>;   // §11.2 rules
}
```

`Ctx::trusted_destination(&Location) -> bool` = `trust.ours(l)` after the derived path is
filled (it may call the GitLab API once per project, through the run's GitLab client cache).
V's leak guard calls it (V §5.4 step 4b); `Policy::whose` calls the same predicate, so "own"
and "safe" can never differ.

### 11.4 `trust-gitlab-registry`

`trust-gitlab-registry = true` (global, trusted group, env `PIN_TOOLKIT_TRUST_GITLAB_REGISTRY`;
default false) adds the registry **host** of the project's GitLab server as a host-only entry:
the host part of the derived path (§11.2 steps 2–3), or `CI_REGISTRY` in GitLab CI. Owner
round 4: opt-in, for a self-managed GitLab whose registry only the organisation uses. When
the server is `gitlab.com` the setting is ignored with a note (`trust-gitlab-registry has no
effect on gitlab.com`): `registry.gitlab.com` is a public registry.

### 11.5 `send-followed-text`

V VD47's opt-in: look up uses whose text comes from followed files even when the destination
is not trusted. Global key `send-followed-text`, env `PIN_TOOLKIT_SEND_FOLLOWED_TEXT`, flag
`--send-followed-text`; default false. When it lets any lookup through, one `trust` warning
per run names the hosts (V S30). Not settable in group configs (designer's call: accepting a
leak risk is a personal choice, like credentials; a shared folder file should not make it).

### 11.6 Which layer may set what

| Key | default | global | group (trusted) | repo | env | cli |
|---|---|---|---|---|---|---|
| `trusted-registries` | `[]` (+ derived) | ✓ | ✓ | ✗ (error) | `PIN_TOOLKIT_TRUSTED_REGISTRIES` (adds) | `--trusted-registry` (adds) |
| `trust-gitlab-registry` | `false` | ✓ | ✓ | ✗ | `PIN_TOOLKIT_TRUST_GITLAB_REGISTRY` | — |
| `send-followed-text` | `false` | ✓ | ✗ | ✗ | `PIN_TOOLKIT_SEND_FOLLOWED_TEXT` | `--send-followed-text` |
| `trusted-groups` | `[]` | ✓ | ✗ | ✗ | — | — |
| `group-config-in-ci` | `false` | ✓ | ✗ | ✗ | `PIN_TOOLKIT_GROUP_CONFIG_IN_CI` | `--group-config-in-ci` |
| `[plugins.gitlab-ci.sources]` local paths (V VD48) | none | ✓ | ✓ | ✗ (error) | — | — |
| `[plugins.gitlab-ci.sources]` URLs | none | ✓ | ✓ | ✓ | — | — |
| `summary` | `true` | ✓ | ✗ | ✗ | `PIN_TOOLKIT_SUMMARY` | `--no-summary` |

PD40 (designer's call per key): `trusted-groups` and `group-config-in-ci` cannot come from a
group file (a folder must not trust itself); `send-followed-text` is personal (§11.5); a
repository sets none of them (PA7); `trust-gitlab-registry` has no CLI flag (a standing
choice per installation, not per run). ✗ in a group or repo file is a config error of that
file's projects (§5.8), naming the key and layer.

`config show` lines (after `verbosity`; `trusted-registries` shows the folded list, the derived
path appears in the `-v` note of a real run because it may need the network):

```
summary = true  # default
trusted-groups = ["/home/u/projects"]  # global
group-config-in-ci = false  # default
trusted-registries = ["registry.example.com/team"]  # group
trust-gitlab-registry = false  # default
send-followed-text = false  # default
```

`KNOWN_VARS` gains `PIN_TOOLKIT_VERBOSITY`, `PIN_TOOLKIT_FOLLOW`, `PIN_TOOLKIT_VARIABLES`,
`PIN_TOOLKIT_SUMMARY`, `PIN_TOOLKIT_TRUSTED_REGISTRIES`, `PIN_TOOLKIT_TRUST_GITLAB_REGISTRY`,
`PIN_TOOLKIT_SEND_FOLLOWED_TEXT`, `PIN_TOOLKIT_GROUP_CONFIG_IN_CI`. The tool also reads `CI`,
`GITLAB_CI`, `CI_PROJECT_PATH`, `CI_REGISTRY_IMAGE`, `CI_REGISTRY` (trust inputs only) and, as
today, `CI_SERVER_HOST`.

---

## 12. Help, man page, README (rev. 3, owner round 3 Q1)

### 12.1 `--help`

The top-level command's `after_help` (and `after_long_help`) ends with this notice, one
constant `cli::TRUST_NOTICE` (PD42):

```
Trust: pin-toolkit reads included files of other projects to resolve variables.
Text from those files is sent only to trusted registries (trusted-registries;
default: this project's own registry path); other lookups are skipped, see the
summary. --send-followed-text sends it anyway. Group configs apply only in
folders listed in trusted-groups, and not in CI. See README "Leak guard" and
pin-toolkit(1).
```

The help of `--send-followed-text`, `--trusted-registry`, `--group-config-in-ci` and
`--no-follow` names the same README section.

### 12.2 Man page

- Generated from the same clap `Command` with `clap_mangen` (`Man::new(cmd).render`); the
  notice reaches the page through `after_long_help` (clap_mangen's extra section). A hidden
  subcommand `pin-toolkit man` writes the roff page to stdout; it reads no config, walks
  nothing and makes no request (designer's call: no `build.rs` copy of the CLI types, and the
  page always matches the binary).
- Nix (`nix/package.nix`): `nativeBuildInputs` gains `installShellFiles`; `postInstall` runs
  `$out/bin/pin-toolkit man > pin-toolkit.1` and `installManPage pin-toolkit.1`
  (`share/man/man1/pin-toolkit.1`). The static build (`pin-toolkit-static`) runs on the build
  host, so the same step works; a cross build would take the page from the native package
  (builder notes it if one appears).
- `nix/dist.nix` copies `share/man/man1/pin-toolkit.1` into the tarball next to `README.md`.
- `nix/checks.nix` gains a check that the package contains the page and that it contains the
  notice's first line.

### 12.3 README

- New section **"Leak guard"** in plain language: what a followed include is; why text from it
  must not go to an arbitrary registry (an include can hold a secret via `!reference`, and a
  registry request carries its path, tag and host name); what the tool does by default (skips,
  shown in the summary); how to trust a registry (one line of `trusted-registries`); what
  `send-followed-text` does and why it warns; that a repository config can never trust
  anything. It contains `cli::TRUST_NOTICE` verbatim between `<!-- trust-notice:begin -->`
  and `<!-- trust-notice:end -->`.
- Section **"Trust settings"**: the §11.6 table, the §11.1 allow-list table, the derived own
  path and its CI source.
- Group configs: `trusted-groups` setup; **warning** next to `group-config-in-ci`: in CI a
  group folder can be shared with other jobs of the same runner; enable it only on runners
  whose build directories no other project uses.
- The reader rule of V §5.6 verbatim, with the pull/push example of downstream pipelines.
- End-of-run summary: the classes table of §10.6 and `--no-summary`.
- Submodules (R2): they are projects; the `.ignore` hatch; a new file in a submodule makes it
  dirty.
- The defaults block (§7.3) covers every new key.

---

## 13. Test strategy

### 13.1 Layers

| Layer | Covers | Needs |
|---|---|---|
| Unit, `pin_core::policy` | precedence, matching, `kind_off`, `whose`, `Trust::ours`, entry parsing | nothing |
| Unit, `pin-toolkit` config | `[pin]` parsing and errors, group chain (trusted-groups, CI, M7), owner predicate (pure fn over uid pairs and file type), fold with group layers and list replacement, layer table §11.6, `--pin` parsing | nothing |
| Unit, `pin-toolkit` trust | derived own path steps 1–4 (§11.2) | fake GitLab, env map |
| Unit, `pin_core::oci::decide` | `version_check` steps 1–3 | fake registry (existing `Fakes`) |
| Unit, `pin-gitlab-ci` | component/include `version` table | fake GitLab |
| Unit, summary renderer | grouping, order, site cap, warnings inside | rows and diagnostics values |
| Integration `crates/pin-toolkit/tests/projects.rs` (new) | §5 scenarios | temp trees under `crates/pin-toolkit/.tmp`, empty `.git` dirs/files, `run_tuned` with `Fakes` |
| Integration `tests/group_config.rs` (new) | §6 | `HOME` set to the temp dir and `CI` unset/set in the run's env map; a global config with `trusted-groups` |
| Integration `tests/policy.rs` (new) | §8, §11 end-to-end | `Fakes` |
| Integration `tests/verbosity.rs` (new) | §10 incl. summary | `Fakes` |
| Integration `tests/help.rs` (new) | §12.1, §12.2 | the binary |
| `tests/readme_defaults.rs` (new) | §7.3 and the trust notice block (§12.3) | README path from `CARGO_MANIFEST_DIR` |
| Nix check | §12.2 page in the package and the dist tarball | `nix flake check` |
| Snapshots (`fixture_snapshots.rs`, insta) | PG6: human stdout unchanged for one project | reviewed diffs: JSON gains `projects`, `warnings`, `reason_class`; stderr gains the summary |
| Existing tests | `config_layers`, `cli` (`config show` text), `exit_codes`, `walk_scope`, `debug` | updated where keys/texts change; each change named in its task |

`run_tuned` takes a `FnOnce` tune for `ResolverEnv`; that still works because `ResolverEnv`
stays per run (§5.9). Every integration test sets `CI` explicitly in its env map (the test
runner itself may run in CI).

### 13.2 Scenarios

| # | Setup | Expected | Check |
|---|---|---|---|
| PT-P1 | `G/` (no `.git`) with `a/.git/`, `a/.gitlab/ci/x.yml`, `b/.git/`, `b/.gitlab-ci.yml`; run in `G` | rows `a/.gitlab/ci/x.yml:1`, `b/.gitlab-ci.yml:1` | projects.rs `group_folder_matches_globs_per_repo` |
| PT-P2 | PT-P1 + `a/.pin-toolkit.toml` `ignore = ["alpine*"]` | no row for `a/…`, row for `b/…` | `repo_config_applies_only_to_its_repo` |
| PT-P3 | `a/vendor/c/.git` + `a/vendor/c/.gitlab-ci.yml`, `c/.pin-toolkit.toml` `[plugins.gitlab-ci] run = false` | no row for `a/vendor/c/…` (c's config), a's files pinned | `nested_repo_is_own_project` |
| PT-P4 | `b/.git` is a file `gitdir: …` | b is a project | `git_file_is_a_project` |
| PT-P5 | run in `G/a/sub` vs in `G` | `a`'s rows equal (modulo display prefix) | `same_rows_from_group_and_repo` (property) |
| PT-P6 | cwd in `a`, explicit `../b/.gitlab-ci.yml`, b's config `ignore = ["alpine*"]`, a's config none | no row (b's config applied) | `explicit_file_uses_its_project_config` |
| PT-P7 | `--repo-root` from `a/sub` with nested `c` | `c` pinned with c's config | `repo_root_discovers_nested` |
| PT-P8 | a has an unresolved ref, b clean | exit 1; b walk error → 2 | `exit_code_merges_projects` |
| PT-P9 | (rev. 3, L9) b's config invalid | a's rows printed, no b rows, stderr names `b/.pin-toolkit.toml` and the key, exit 2; a global config error stays fatal (stdout empty) | `project_config_error_skips_project` |
| PT-P10 | one-project run | human stdout byte-identical to before; no `project` lines | snapshots + `single_project_has_no_project_lines` |
| PT-P11 | (rev. 3) start `gitignore = true`, `c` has `[walk] gitignore = false` and an ignored CI file; run in `G` | c's ignored file not pinned; one `config` warning naming `c`; run inside `c` pins it | `nested_gitignore_warns` |
| PT-P12 | loose `G/x.gitlab-ci.yml`, `G/.pin-toolkit.toml` | pinned with G's file as `repo` | `loose_project_uses_its_root_config` |
| PT-P13 | (policy Q2) `a/.ignore` holds `vendor/c`; `a/vendor/c/.git` | `c` not discovered, no rows for it | `ignore_line_hides_submodule` |
| PT-G1 | `G` in `trusted-groups`; `G/.pin-toolkit.toml` `[pin] style = "off"`; `a` overrides `[pin] style = "digest"` | a pinned, b `off` rows | group_config.rs `group_applies_repo_overrides` |
| PT-G2 | `H/G/a`, `H` in `trusted-groups`; `H/.pin-toolkit.toml` and `H/G/.pin-toolkit.toml` disagree | inner wins | `inner_group_wins` |
| PT-G3 | group dir outside HOME (also listed) | global config error for the entry; without the entry: ignored, `config.group-files = []` | `outside_home_ignored` |
| PT-G4 | owner ≠ euid; config file is a symlink | config error naming the file | unit `owner_check` (pure) |
| PT-G5 | `hosts` in group | error "…in a group config" | `group_rejects_global_only` |
| PT-G6 | `--no-config`; `--config F` | no group/repo; F only | `no_config_and_config_flag` |
| PT-G7 | `config show --origin` in `G/a` | `# group` labels, `config.group-files` | `config_show_group_origin` |
| PT-G8 | `Q/.git`, `Q/.pin-toolkit.toml`, submodule `Q/m/.git`; and (M7) `Q/sub/.pin-toolkit.toml` with nested `Q/sub/n/.git` | neither file is a group file for `m` or `n`; `G/.pin-toolkit.toml` above `Q` applies to both | `repo_dirs_are_not_groups` |
| PT-G9 | `G/.pin-toolkit.toml`, `G` not in `trusted-groups` | not applied; one `trust` warning naming the file and the global config | `untrusted_group_ignored` |
| PT-G10 | PT-G1 with `CI=true` | group file not applied; `group_dirs` empty; note at `-v`; `CI=false`, `CI=0` behave as unset | `ci_ignores_group_config` |
| PT-G11 | PT-G10 with `group-config-in-ci = true` (global), `PIN_TOOLKIT_GROUP_CONFIG_IN_CI=true`, `--group-config-in-ci` | group file applied in each variant; the key in a group file → error | `group_config_in_ci_opt_in` |
| PT-G12 | (M8) group `ignore = ["alpine*"]`; repo `ignore = []` → alpine pinned; repo `ignore = ["node*"]` → alpine pinned, node not; `--image-path` still adds | list replacement | `nearer_list_replaces` |
| PT-G13 | `trusted-groups = ["relative/x"]`, `["/etc"]` | global config error, exit 2, stdout empty | `trusted_groups_entry_rules` |
| PT-G14 | trusted group sets `trusted-registries = ["registry.example.com/team"]` and `trust-gitlab-registry = true`; sets `send-followed-text` / `trusted-groups` | first two applied (`config show` origin `group`); last two → error naming key and layer | `group_trust_keys` |
| PT-C1 | no `[pin]` | rows identical to today | snapshots |
| PT-C2 | `what = "gitlab-ci:include", style = "off"` | no include rows, includes not scanned | policy.rs `kind_off_by_rule` |
| PT-C3 | `[pin] update = true` | same rows as old `[update] enabled = true` | `pin_update_base` |
| PT-C4 | global `trusted-registries = ["registry.example.com"]`, rule `whose = "third-party", min-age-days = 7` | own image updated, docker.io candidate guarded | `whose_splits_update_policy` |
| PT-C5 | (rev. 3, Q1) group `whose = "third-party", style = "version"`; repo `[pin] style = "digest"` | third-party → digest (repo layer wins); repo `whose = "third-party", style = "off"` + repo `[pin] style = "digest"` → off (specificity inside the layer) | unit `closest_layer_then_specificity` |
| PT-C6 | `--update` vs repo `whose = "own", update = false` | own updated | unit `cli_beats_files` |
| PT-C7 | `--pin gitlab-ci:include=off` | no include rows | `pin_flag_off` |
| PT-C8 | (M-V) `version`: `node:20.11.1` → ok after one HEAD; `node:20` → skipped `no exact version for tag 20 (style = version)`; `alpine:3.20@sha256:…` → ok, digest kept | | unit + `version_style_images` |
| PT-C9 | (M-V) `version`: component `@1.2.0` ok no write; `@main` skipped | | gitlab-ci unit |
| PT-C10 | `[update]` in a repo file | error "moved to [pin]" | `old_keys_point_to_pin` |
| PT-C11 | `where = "input-default"` | error reserved | unit |
| PT-C12 | (rev. 3) derived own path: origin `gitlab.com/G/P` → `registry.gitlab.com/g/p` (no request); self-managed origin → API stub `container_registry_image_prefix`; `GITLAB_CI=true` + matching `CI_PROJECT_PATH`/`CI_SERVER_HOST` → `CI_REGISTRY_IMAGE`, no API call; mismatching path → API step; API 403 → no path + one `trust` warning | | unit `derived_own_path` |
| PT-C13 | repo rule `whose = "third-party", style = "off"`; `alpine:3.20` | row `skipped (pinning off by pin.rules[0] in repo)`, `reason_class = off`, no request | `off_rule_row` |
| PT-C14 | `--no-variables` / `PIN_TOOLKIT_VARIABLES=false` | `config show` lists two `where` rules, origin `cli`/`env` (that use-site literals stay pinned is V S16) | unit + `config_show_no_variables` |
| PT-C15 | entry `registry.example.com/team`; locations `…/team/app` (ours), `…/teamx/app` (not), `registry.example.com:5000/team/app` (ours: entry has no port); entry `h:5000` vs `h/x` (not) | prefix and port rules | unit `trusted_prefix_matching` |
| PT-C16 | repo config `trusted-registries = ["evil.example.com"]` | that project: config error naming the key, no rows; other projects run; exit 2 | `repo_cannot_trust` |
| PT-C17 | `trust-gitlab-registry = true`, self-managed server with registry `registry.gitlab.example.com` → `registry.gitlab.example.com/other/x` ours; on `gitlab.com` → no effect + note | | unit `trust_gitlab_registry` |
| PT-C18 | `trusted-registries = ["docker.io"]` → error; `["docker.io/myorg"]` → ok | | unit `public_registry_needs_path` |
| PT-C19 | component on the self-managed primary server = `own`; on `gitlab.com` = `third-party`; `PIN_TOOLKIT_TRUSTED_REGISTRIES=a.example,b.example` and `--trusted-registry c.example` add to the file list | | unit `ours_gitlab_server_and_additions` |
| PT-V1 | default level | stderr texts per §10.2 inventory | verbosity.rs `default_prints_warnings` |
| PT-V2 | `-q` | stdout rows only pinned/updated/unresolved + totals; stderr errors only, no summary | `quiet_filters` |
| PT-V3 | `-v` | `note: project …` lines | `verbose_notes` |
| PT-V4 | `--debug` | `debug: policy …` lines; stdout = default stdout | `debug_policy_lines` |
| PT-V5 | `--json` with a warning | `warnings[0].message`, `warnings[0].class`; stdout equal for `-q`, default, `-v`, `--debug`, `--no-summary` | `json_ignores_level` (property) |
| PT-V6 | any level, summary on/off | exit code equal to default level | property in `verbosity.rs` over all levels × switch × fixtures |
| PT-V7 | `-q -v` | exit 2 | `quiet_verbose_conflict` |
| PT-V8 | `PIN_TOOLKIT_VERBOSITY=debug` | exit 2 message | `verbosity_env_rejects_debug` |
| PT-V9 | rows of classes `trust`, `follow`, `shared`, `off` (≥ 4 sites in one class) and two warnings | summary block last on stderr, lines in class order, ≤ 3 sites + `… +n more`, `off` without sites, each warning printed once (inside the block) | unit `summary_groups_by_class` (renderer over constructed rows and diagnostics; V's classes arrive later) + E2E snapshot with `off`, `policy`, `error` rows |
| PT-V10 | `--no-summary`, `PIN_TOOLKIT_SUMMARY=false`, global `summary = false` | no block; warnings in their own place, once | `summary_switch` |
| PT-V11 | `--json` | every `skipped`/`unresolved` row has a `reason_class` from the closed set; no other key changes | `json_reason_class` (property over fixtures) |
| PT-V12 | `-v` → all sites; a run with only `pinned`/`ok` rows and no warning → no block | | `summary_verbose_and_empty` |
| PT-H1 | `pin-toolkit --help` | ends with `cli::TRUST_NOTICE` | help.rs `help_has_trust_notice` |
| PT-H2 | `pin-toolkit man` with an invalid repo config and no network | exit 0; roff with `.TH`, the OPTIONS section and the notice's first line | `man_page_renders_offline` |
| PT-H3 | Nix package and dist tarball | contain `share/man/man1/pin-toolkit.1` holding the notice's first line | `nix/checks.nix` `man-page` |
| PT-H4 | README | block between `trust-notice` markers = `cli::TRUST_NOTICE` | readme_defaults.rs `readme_trust_notice` |
| PT-D1 | README defaults block | equals `config show` with no config, including the trust and summary keys | readme_defaults.rs |

### 13.3 Properties

- ∀ walked file `f`: `project(f)` = innermost ancestor with `.git`; glob input = `rel(f)`.
  Checked by a unit test over generated trees (depth ≤ 3, random `.git` placement).
- ∀ generated tree and `trusted-groups`: every group dir `D` satisfies §6.1 1–4 and 6, i.e.
  no ancestor of `D` up to `$HOME` has `.git`, and `D` is below an entry.
- `decide` = brute force: for every subject in the finite domain (plugins × kinds × 3 `where` ×
  2 `whose`) and a generated rule set, the optimised `decide` equals "for each setting, the
  matching rule with the maximal key `(layer, n, k, index)` that sets it, else base".
- ∀ location `l`: `Policy::whose(l) = Own ⇔ Ctx::trusted_destination(l)` (one predicate).
- ∀ level ∈ {quiet, default, verbose, debug} × summary ∈ {on, off}: exit code and JSON stdout
  equal those of `default` with the summary on.
- ∀ run: every warning appears exactly once on stderr (summary on or off).
- PG1 property: rows of project `a` from `G` = rows from `G/a` with `--repo-root`, after
  removing the `a/` display prefix (no group file, no nested `walk.gitignore` difference).

### 13.4 Planted violations

| Check | Plant | Must fail | Seen red |
|---|---|---|---|
| PT-P1 | match globs against path relative to the walk base (today) | `group_folder_matches_globs_per_repo` | [ ] |
| PT-P3 | assign files to the outermost root | `nested_repo_is_own_project` | [ ] |
| PT-P9 | make a project config error fatal | `project_config_error_skips_project` | [ ] |
| PT-G3 | drop the `$HOME` condition | `outside_home_ignored` | [ ] |
| PT-G4 | return `true` from the owner predicate; follow symlinks | `owner_check` | [ ] |
| PT-G8 | test only `D` itself for `.git` (not its ancestors) | `repo_dirs_are_not_groups` | [ ] |
| PT-G9 | drop the `trusted-groups` condition | `untrusted_group_ignored` | [ ] |
| PT-G10 | drop the CI condition | `ci_ignores_group_config` | [ ] |
| PT-G12 | concatenate `ignore` across file layers | `nearer_list_replaces` | [ ] |
| PT-C5 | sort by specificity before layer | `closest_layer_then_specificity` | [ ] |
| PT-C6 | rank env/cli below repo | `cli_beats_files` | [ ] |
| PT-C8 | strip the digest in step 1 | `version_style_images` | [ ] |
| PT-C12 | accept `CI_REGISTRY_IMAGE` without the `CI_PROJECT_PATH` check | `derived_own_path` | [ ] |
| PT-C15 | match prefixes by string, not by `/` segment | `trusted_prefix_matching` | [ ] |
| PT-C16 | accept `trusted-registries` in a repository config | `repo_cannot_trust` (and V's planted violation) | [ ] |
| PT-C18 | accept host-only public entries | `public_registry_needs_path` | [ ] |
| PT-V5 | add a note to JSON at `-v` | `json_ignores_level` | [ ] |
| PT-V6 | make warnings exit 1 | exit-code property | [ ] |
| PT-V9 | print warnings before the block too | `summary_groups_by_class` / once-property | [ ] |
| PT-V2 | print the summary at `quiet` | `quiet_filters` | [ ] |
| PT-H4 | change one word of `TRUST_NOTICE` only | `readme_trust_notice` | [ ] |
| PT-D1 | change `CONCURRENCY` to 5 | `readme_defaults` | [ ] |
| brute force | drop `k` from the key | `decide` property | [ ] |

### 13.5 Coverage gap

- Real submodules and worktrees created by `git` (tests fake `.git` dirs/files): run by hand
  once in a real group folder (`~/projects` with worktrees, listed in `trusted-groups`) and
  compare with per-repo runs.
- The owner check against a file really owned by another user needs root; the pure predicate is
  tested, the `metadata` call is not.
- The derived own path against a real self-managed GitLab and inside a real GitLab CI job
  (`CI_REGISTRY_IMAGE`): one manual run each; the API field name is from GitLab's docs.
- `version` against Docker Hub (rate limits): one `live.rs` case behind the existing live gate.
- `man pin-toolkit` rendering in a real pager: by hand once.

---

## 14. Risks

| # | Risk | Mitigation |
|---|---|---|
| R1 | Group-folder runs change a lot: more files found, other configs apply | intended (owner); release note; PT-P5 property |
| R2 | Submodules and vendored clones become projects and get written | they are git repositories (owner, policy Q2); hatches: an `.ignore`/`.gitignore` line, or `run = false` in their own config (README: makes a submodule dirty) |
| R3 | Group config makes local and CI results differ (CI has no group folder, and ignores one by default) | README: group config is a local convenience; policy that must hold in CI belongs in the repo file |
| R4 | `version` HEAD per exact image tag (Docker Hub limits) | memo per (repo, tag); only under `style = version`; floating-tag probing deferred |
| R5 | A memo entry computed under one project's policy is reused under another | memo keys carry every policy input (§5.9); a unit test runs two projects with different `update-major` on the same image |
| R6 | A group rule the repository does not mention still applies (closest layer first decides per setting) | `-v` note and `debug: policy` line name the deciding rule; `config show` lists rules in precedence order |
| R7 | Snapshot churn (JSON keys, warning prefixes, `config show` lines, summary) | one reviewed task per change |
| R8 | The derived own path needs the network or CI variables; offline on self-managed it is missing and V's leak guard skips more | one `trust` warning names the cause; `trusted-registries` makes it explicit; gitlab.com needs no request |
| R9 | Size: walk, config, policy, trust, verbosity and a core API change at once | milestone split in V §15.1 |
| R10 | Users disable the guard with `send-followed-text` everywhere | warning on every run that uses it; not settable in group configs; README explains the risk |
| R11 | `CI` detection misses a CI system that sets no `CI`, or a developer shell exports `CI=true` | the first runs group files (as before rev. 3; README advises `trusted-groups` hygiene); the second loses group configs locally, with a `-v` note naming the cause |
| R12 | Man page generation in the Nix build fails on a cross target | the native package's page; check in `nix/checks.nix` |

## 15. Designer's calls

Rev. 3 status in brackets: *owner* = the owner decided it since; *revised*/*new* = changed in
rev. 3.

| # | Decision | Reason |
|---|---|---|
| PD1 | `.git` entry of any type marks a project | same test as `walk::git_root` and the `ignore` crate |
| PD2 | Nested repositories (also submodules) are projects [*owner*, policy Q2] | owner: every git repo the walk finds; R2 hatches |
| PD3 | `ProjectFiles::get` refuses paths into nested projects | GitLab cannot read submodule files either |
| PD4 | [*revised*, review M10 d] No per-project re-walk; the start project's `walk.gitignore` applies, a differing project gets a `config` warning | the re-walk is cost without an owner request; the warning keeps PG1's exception visible |
| PD5 | [*revised*, review L9] A group/repo config error skips its projects, exit 2 at the end; global/env/CLI errors stay fatal | one broken repository must not stop a group run; D43 holds where the whole run depends on the input |
| PD6 | Projects run sequentially, shared memo; per project, then per plugin | deterministic output; later projects reuse lookups |
| PD7 | Per-project lines only with > 1 project; JSON `projects` always | PG6; a stable JSON shape |
| PD8 | [*owner*, rounds 3–4, policy Q3] Group lookup strictly below `$HOME`, `$HOME` itself excluded, only in `trusted-groups` folders | only the user writes there, and only folders the user named |
| PD9 | [*revised*, review M7] A directory inside a repository (it or an ancestor up to `$HOME` has `.git`) is never a group folder; the search continues above repositories | a group folder holds repositories; a folder inside a clone is the clone's content |
| PD10 | Paths in config relative to the file; globs relative to the project | one meaning for a group's `files` in every repo |
| PD11 | [*revised*, review L7] Owner check and no symlinks on configs outside a git root; canonical paths for the directory tests | closes PA1 for files not managed by a repository; a symlink would defeat the owner test |
| PD12 | `--config`/`PIN_TOOLKIT_CONFIG` replace group and repo layers; parsed with the repository schema | one rule, predictable; no trust from a replacement file |
| PD13 | [*owner*, policy Q1] Precedence: layer, specificity, index | a repository's file decides every setting it sets; CLI wins |
| PD14 | [*deferred*, review M10 d] `config show [PATH]` | `cd PATH && config show` does the same |
| PD15 | One origin label `group` | closed label set; files listed separately |
| PD16 | No `Default` on policy types | the type checker enforces one defaults place |
| PD17 | `input-default`, `recipe` reserved, refused | later acceptance without breaking configs |
| PD18 | One value per selector | fewer specificity cases |
| PD19 | Trusted entries: host[:port][/path prefix], no globs (was: `own` entries) | predictable |
| PD20 | [*replaced* by PD35–PD38] `gitlab.com` never implicitly own | now: `gitlab.com` is never "ours" by host (PD38), its registry is public (PD35) |
| PD21 | Old keys give a "moved to [pin]" message | cheap help, no alias |
| PD22 | [*revised*, review M10 b] `version` = keep exact versions: existence check for ≥ 3 release parts; floating tags skipped | the cheap, predictable part; conversion deferred |
| PD23 | `--pin` CLI only, no env | same as `--kind` today |
| PD24 | `follow` has env and CLI; one switch [*owner*, policy Q5] | offline runs need a switch |
| PD25 | `verbosity` global-only | personal preference, like `json` |
| PD26 | Debug overrides `verbosity` | no conflict rules |
| PD27 | `quiet` hides `ok`/`skipped` rows and the summary [*owner*, policy Q6] | CI logs show what changes or fails |
| PD28 | Informational lines get `warning:` prefix | one class per line, grep-able |
| PD29 | Notes, debug lines and the summary not in JSON | JSON independent of level and switch |
| PD30 | Warnings never change exit codes | consequences already show as rows |
| PD31 | A scanned reference or group turned off by a rule gets `skipped (pinning off by {rule})`; a kind off everywhere is not scanned | the variable design needs the row (its S17); one rule for all scanned references |
| PD32 | [*new*, owner] Group configs only in `trusted-groups` folders (global key; entries below `$HOME`); an untrusted group file is a `trust` warning | owner rounds 3–4; the warning tells the user why a file has no effect (designer's call: warning, not note) |
| PD33 | [*new*, owner] With `CI` set no group layer and no group folders unless `group-config-in-ci` (global, env, CLI). *Designer's call*: "CI set" = non-empty and not `false`/`0` | owner round 4; some CI systems set `CI=1`; erring toward CI is the safe side |
| PD34 | [*new*, owner M8] Between file layers a nearer list replaces, `[]` clears; env/CLI lists add; *designer's call*: `pin.rules` exempt | owner round 3; rules already yield to the closest layer per setting |
| PD35 | [*new*, owner] `trusted-registries` = "ours" (safe destination and `own`); replaces `pin.own` and implicit own entries; layers global, group, env, CLI; never repo. *Designer's call*: host-only entries for public registries are errors; env/CLI add | owner round 4; a repository must not widen what is trusted (PA7); "never whole public registries" holds also against typos |
| PD36 | [*new*, owner; designer's call on sources] Derived own registry path, always included: gitlab.com offline; `CI_REGISTRY_IMAGE` in GitLab CI when `CI_PROJECT_PATH`/`CI_SERVER_HOST` match the origin; else projects API `container_registry_image_prefix`; else none + warning | owner round 4; `CI_JOB_TOKEN` cannot call the projects API; env is trusted input; V keeps CI variables out of variable values |
| PD37 | [*new*, owner] `trust-gitlab-registry` opt-in adds the self-managed GitLab registry host; no effect on gitlab.com | owner round 4 |
| PD38 | [*new*] `own` ⇔ "ours" (`Trust::ours`): trusted registries, derived path, opted-in GitLab registry, components/includes on the project's self-managed GitLab server (V §6.5) | owner round 3 Q6 ("own = GitLab host + trusted registries"); one predicate for `whose` and V's leak guard (designer's call) |
| PD39 | [*new*, owner] Every leaking option has an allow-list (§11.1 table) | owner round 3 general principle |
| PD40 | [*new*, designer's call] Layer table §11.6 | no folder trusts itself; risk acceptance is personal; repositories trust nothing |
| PD41 | [*new*, owner; designer's calls on form] End-of-run summary on stderr: grouped by reason class in a fixed order, ≤ 3 sites at default, warnings printed inside it, hidden at `quiet`, `--no-summary`/env/global switch; JSON only `reason_class` and `warnings[].class` | owner round 4; one place at the end of a long log; JSON stays level-independent |
| PD42 | [*new*, owner; designer's call on mechanism] `--help` notice constant, man page via `clap_mangen` from a hidden `pin-toolkit man`, installed by Nix and shipped in dist; README "Leak guard" holds the notice verbatim (test) | owner round 3; the page always matches the binary |
| PD43 | [*new*, designer's call] Closed sets: reason classes (9) and warning classes (`follow`, `trust`, `config`, `other`) | grouping and JSON consumers need stable keys |

## 16. Open questions

Closed in rev. 3: Q1 (closest layer first, PD13), Q2 (submodules are projects, PD2), Q3 (no
group folders outside `$HOME`, PN7), Q4 (skip, PN5), Q5 (one `follow` switch, PD24), Q6 (quiet
hides `ok` and `skipped`, PD27), Q7 (superseded by `trusted-registries`, PD35).

New (designer's calls the owner may want to change):

- Q8. The derived own registry path is always trusted, even when `trusted-registries` is set
  (PD36). Should setting the list replace it instead?
- Q9. Host-only entries for public registries are errors (PD35); is the `PUBLIC_REGISTRIES`
  list (§7.1) right?
- Q10. Warnings move into the summary block instead of printing twice (PD41). Keep, or print
  them in place and only count them in the summary?
- Q11. `send-followed-text` cannot be set in a trusted group config (PD40). Allow it?
- Q12. An untrusted group config file is a warning on every run (PD32). Note instead?

## 17. Left to the builder; milestones

- Internal function and module names beyond the types in §8.9, §9.2, §10.3, §11.3.
- The exact wording of new note texts (classes and placeholders are fixed above) and the
  per-class explanation texts of the summary.
- The reason → reason class table (§10.6 fixes classes and examples).
- Help texts for `-q`, `-v`, `--pin`, `--no-follow`, `--no-summary`, `--trusted-registry`,
  `--send-followed-text`, `--group-config-in-ci`.
- `pin_core::git::origin` (§5.1; V VD24, no `gix`) lands with M-C, which needs the origin for
  the derived path (§11.2); V1e reuses it. `gix` stays a V1e dependency.

**Milestones**: one order for both designs, in V §15.1 (review M6): G1 → M-D → M-P → M-C →
M-O → M-G → V1a … V1g → M-H, M-V optional last. This document's acceptance scenarios per
milestone:

| Milestone | Scope here | Accepted by |
|---|---|---|
| M-D | §7 (all constants of §7.1; pure refactor) | PT-D1; snapshots unchanged |
| M-P | §5 (per-project config errors; no re-walk) | PT-P1–PT-P13 |
| M-C | §8 without §8.7, §11.2–§11.4 for the global/env/CLI layers, `Trust`, `--pin`, old keys removed, `git::origin` (VD24) | PT-C1–PT-C7, PT-C10–PT-C19 |
| M-O | §10 incl. §10.6 summary, `reason_class`, `warnings[].class` | PT-V1–PT-V12 |
| M-G | §6 incl. `trusted-groups`, CI rule, list replacement, owner check; trust keys from the group layer (§11.6) | PT-G1–PT-G14 |
| M-H | §12 help, man page, Nix, README | PT-H1–PT-H4 |
| M-V | §8.7 (optional, last) | PT-C8, PT-C9 |

## 18. Amendments on acceptance

| Where | Change |
|---|---|
| spec §6.3 | project definition, discovery, per-project globs (§5) |
| spec §6.4 | per-project lines; JSON `projects`, `warnings` (with `class`), `reason_class` |
| spec §6.5 | project config errors are per-project (exit 2 at the end) |
| spec §6.6 | `-q`, `-v`, `--pin` (replaces `--kind`), `--no-follow`, `--no-variables` (variable design), `--no-summary`, `--trusted-registry`, `--send-followed-text`, `--group-config-in-ci`, hidden `man` |
| spec §6.7 / D66 | verbosity levels; `policy` debug line; end-of-run summary |
| spec §7.1 | group layer; list replacement between file layers; `[pin]` replaces `[update]`, `[release_age]`, `kinds`; global keys `verbosity`, `summary`, `trusted-groups`, `group-config-in-ci`, `send-followed-text`; `trusted-registries`, `trust-gitlab-registry`; env vars of §11.6 in `KNOWN_VARS` |
| spec §7.3 | group lookup (`trusted-groups`, CI rule), owner and symlink check; trust model §11 |
| spec §8 (packaging) | man page in the package and the dist tarball |
| spec §14.1 | carry-overs resolved: debug parsed once; `show.rs` plugin defaults; explicit path config; `config show` round-trip (rules) |
| README | Usage in a repo (group folders, `trusted-groups`); Configuration (group config, `[pin]`, defaults block); `config show`; Environment table; Debugging → Verbosity and summary; caveat for `variable-part`; "Leak guard"; "Trust settings"; submodules |

## 19. Deferred (rev. 3)

| Item | Reason | Revisit when |
|---|---|---|
| `config show [PATH]` (PD14) | review M10 d: not requested by the owner; `cd PATH` does it | a user asks |
| Per-project `walk.gitignore` re-walk (PD4) | review M10 d: second walker pass for a rare setting; a warning covers it | a nested project needs its own value from a group run |
| `style = version` converting floating tags by digest match (rev. 2 §8.7 steps 3–5, `VERSION_PROBES`) | review M10 b: tag lists and up to 10 HEADs per image, Docker Hub limits | the owner asks for `version` on floating tags |
| `style = version` finding a tag for a branch or floating component (PN5) | policy Q4: skip | — |
| Group folders outside `$HOME` (`PIN_TOOLKIT_GROUP_ROOT`) | policy Q3 | server group folders are needed |
| A CLI flag for `trust-gitlab-registry` | standing choice; env covers a one-off run | asked for |
| A `summary` object in JSON | derivable from `reason_class` and `warnings` | a consumer needs it |
