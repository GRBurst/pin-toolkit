# Plan: m-dp-defaults-projects
<!-- task-router plan v1. Edit only checkboxes; change the plan with amend_plan. -->
Request: Implement milestones M-D (defaults module) and M-P (projects) of the approved projects/policy design docs/superpowers/specs/2026-11-12-projects-policy-design.md (P; rev 8.3.1): M-D = P §7 (§7.1 constants for the settings that exist, §7.2 removals that belong to them, §7.3 consumers), accepted by PT-D1, all snapshots unchanged (V design docs/superpowers/specs/2026-11-12-variable-resolution-design.md §15.1 row 2, zero drift); M-P = P §5 (5.1–5.10) with per-project config errors (PD5) and no re-walk (PD4), accepted by PT-P1–PT-P13 (V §15.1 row 3); owner decisions in .superpowers/sdd/2026-11-12-variables/notes.md (round 2: every git repo the walk finds is its own project; group layer later in M-G; "all defaults defined centrally in one module"). Main spec docs/superpowers/specs/2026-11-09-pin-toolkit-design.md (§6.3–§6.5, §7.1, §14.1; decisions up to D155) and K as built (`pin_core::keys` registry, `defaults_match_registry`, generated README key table). Read "Design notes" (below the tasks) first: §A–§L hold the motivation, decisions D156–D174, snippets, scenario map and open items. BASE = `git rev-list -1 --grep='^M8a: spec .14.1 spot-check leftovers' HEAD` (3e9c005, the m8a head this branch starts from).
Invariants:
  - Cargo env for every check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH`. Feature legs: every task touching pin-toolkit runs `cargo test -p pin-toolkit` in the default build and with `--no-default-features`; tasks marked LEGS also `--no-default-features --features gitlab-ci` and `--no-default-features --features helm`. `bash scripts/gate.sh` in M-D.T4, M-P.T11, M-P.T17, M-P.T19; `bash scripts/nix-check.sh` in M-P.T19. One commit per task: `git -c commit.gpgsign=false commit`, message `M-D.Tn: <summary>` / `M-P.Tn: <summary>`.
  - RED first: a new symbol is first added as a stub (`todo!()`-free: `false`/`0`/`""`/`&[]`/`vec![]`/`None`/a no-op body) so the new tests compile and fail on an assertion. A test marked "guard (green at RED)" pins behaviour an earlier task already has: its planted violation is its red. Commit body: "red seen: <test>: <failure>" and "planted: <what> -> red seen". A REFACTOR task carries before/after evidence instead (the named suites green before and after, SNAPCHECK).
  - Existing tests stay unchanged except those named in a task (with the reason). Named list: M-D.T3 (pin-core `run.rs` test plugin, tests/run_pin_file.rs, tests/run_routes.rs: their `default_files` impls deleted; pin-gitlab-ci tests/plugin.rs l.21/l.96: the `DEFAULT_FILES` import and assert deleted; pin-helm src/lib.rs tests `meta` (l.198 assert deleted) and `default_files_glob_table`/`default_set` (moved to pin-toolkit `defaults` tests, M-D.T1); pin-toolkit src/walk.rs test helper `gitlab_ci()` (l.393) reads `defaults::plugin("gitlab-ci").files`); M-D.T2 (config/mod.rs test l.991 `DEFAULT_CONCURRENCY` → `defaults::CONCURRENCY`, same value); M-P.T4 (pin-core report.rs: none — `projects` is `None` there); M-P.T10 (config_layers.rs `repo_hosts_exits_2` stdout; exit_codes.rs row 9 stdout; moved_tags.rs `bad_rule_regex_is_fatal` stdout and doc comment); M-P.T12 (27 JSON snapshots, §I). Any other red existing test → stop and report, do not edit it.
  - Insta snapshots: M-D and M-P.T1–T11 change NO snapshot. SNAPCHECK0: `test -z "$(git diff --name-only --diff-filter=MD "$(git rev-list -1 --grep='^M8a: spec .14.1 spot-check leftovers' HEAD)" -- '*.snap')" && test -z "$(find crates -name '*.snap.new' -not -path '*/target/*')"`. From M-P.T12 on exactly the 27 pin-toolkit JSON snapshots change (each gains a top-level `projects` array, nothing else): SNAPCHECK1: `test -z "$(git diff --name-only --diff-filter=MD "$(git rev-list -1 --grep='^M8a: spec .14.1 spot-check leftovers' HEAD)" -- '*.snap' | grep -v '^crates/pin-toolkit/tests/snapshots/[^/]*__json\.snap$')" && test -z "$(find crates -name '*.snap.new' -not -path '*/target/*')"`. Human snapshots never change (PT-P10, PG6).
  - stdout contract: a one-project run prints today's human text byte for byte (no project lines, PD7). JSON stays `schema_version` 1; the only schema change is the additive top-level `projects` (M-P.T12; `warnings` is M-O, not here). Exit-code table unchanged; `Report::exit_code` is the only exit rule. Global/env/CLI config errors and `--config`/`PIN_TOOLKIT_CONFIG` file errors stay fatal (D43: exit 2, stdout empty); only a project's own `.pin-toolkit.toml` error becomes per-project (M-P.T10, PD5).
  - Messages naming a config key use `pin_core::keys::name::*` where a key is named and never echo a value (K D125). Every path or display printed to a terminal goes through `pin_core::term::escape` (human lines, warnings).
  - No network before every project's config is loaded and every route is built (P §5.8). Credentials code unchanged: `git diff --quiet "$(git rev-list -1 --grep='^M8a: spec .14.1 spot-check leftovers' HEAD)" -- crates/pin-core/src/oci/creds.rs crates/pin-core/src/net.rs crates/pin-core/src/net` after every task.
  - Tests write only under `$CARGO_MANIFEST_DIR/.tmp/` via the scratch helpers (`support::repo`, the new `support::group`, walk.rs `tmp`) — never `/tmp`. No real sleeps; no network (wiremock fakes only). Every new integration test sets its env map explicitly (empty unless stated; `CI` absent).
  - README changes only in M-D.T4 (the defaults block, its drift test needs it in the same commit) and M-P.T17. Main spec only in M-P.T19 (last). Existing README anchors stay (`scripts/check-readme-anchors.sh`).
  - Production size: M-D ≈ 110 added lines (+ ≈ 30 deleted); M-P ≈ 430. No task > 50 production lines (estimates per task).

## M-D: defaults module — P §7 constants for the settings that exist (pure refactor) (≈ 110 production lines, ≈ 250 test lines; 4 tasks). (branch: milestone; depends: —)
Acceptance: crates/pin-toolkit/src/defaults.rs exists and is the one place (besides the `pin_core::keys` rows it re-exports) that holds a default the toolkit applies for `json`, `walk.gitignore`, `concurrency`, `verbosity`, `gitlab-host`, `plugins.<id>.run`, `plugins.<id>.files`, `plugins.helm.values.tag-digest`; each typed view equals its registry row (unit test); `PLUGINS` ids = `KNOWN` ids in order; `PluginMeta::default_files`, `pin_gitlab_ci::DEFAULT_FILES`, `pin_helm::DEFAULT_FILES`, `config::DEFAULT_CONCURRENCY` are gone (type checker); README holds the `<!-- defaults:begin -->` block equal to a real `config show` with no config and an empty env (PT-D1, tests/readme_defaults.rs); every existing test green, SNAPCHECK0 holds. Already done by K/M8a and NOT re-planned (§A.2): registry defaults and `DEFAULT_*` constants, `defaults_match_registry`, the generated key table, `show::render` iterating `KNOWN` (the P §7.3 / spec §14.1 "hard-coded gitlab-ci" carry-over). Deferred to M-C by P §17 (D159): `PIN`, `MOVED_*`, removing `Default for UpdatePolicy`/`AgePolicy`/`MovedSpec`, removing `KindSpec::default_on`.
- [ ] M-D.T1: new module crates/pin-toolkit/src/defaults.rs (§F.1; `pub mod defaults;` in lib.rs): typed views `JSON`, `GITIGNORE`, `CONCURRENCY`, `VERBOSITY`, `GITLAB_HOST`, `HELM_VALUES_TAG_DIGEST`; `struct PluginDefaults { id, run, files }`, `PLUGINS: [PluginDefaults; 3]` (gitlab-ci: the 3 globs of `pin_gitlab_ci::DEFAULT_FILES`; helm: the 4 globs of `pin_helm::DEFAULT_FILES` (D134); github-actions: `&[]`; `run: true` for all), `pub fn plugin(id) -> &'static PluginDefaults` (panics `no defaults for plugin {id}`). No consumer yet. Stub first: every bool `false`, numbers `0`, strings `""`, files `&[]`. RED (unit tests in defaults.rs): `views_equal_registry` (∀ (name, view) in the §F.1 table: `keys::get(name).default` equals the view — `Dflt::Bool`/`Int`/`Str`; `VERBOSITY` compared through the string `config show` prints for it (`"default"`)), `plugin_ids_follow_known` (∀ i: `PLUGINS[i].id == known::KNOWN[i].id`, equal lengths), `plugin_unknown_id_panics` (`#[should_panic(expected = "no defaults for plugin nope")]`), `plugin_finds_each_known_id` (∀ k ∈ KNOWN: `plugin(k.id).id == k.id`), `gitlab_ci_default_files` (literal list, the criterion), `helm_default_files_glob_table` (the pin-helm `default_files_glob_table` rows verbatim, the GlobSet built with `enable::file_glob` — the builder the run uses; make it `pub(crate)` if private — over `plugin("helm").files`; cfg-free: it only needs globset), transitional `files_equal_plugin_consts` (`#[cfg(feature = "gitlab-ci")]`: gitlab-ci files == `pin_gitlab_ci::DEFAULT_FILES`; `#[cfg(feature = "helm")]` likewise; deleted in T3). Planted: (a) `GITIGNORE = false` -> `views_equal_registry` red; (b) swap the first two `PLUGINS` rows -> `plugin_ids_follow_known` red; (c) `plugin` returns `&PLUGINS[0]` for an unknown id -> `plugin_unknown_id_panics` red.
  files: crates/pin-toolkit/src/defaults.rs (new), crates/pin-toolkit/src/lib.rs (`pub mod defaults;`) · forbidden: any consumer change; constants of later milestones (`PIN`, `RULES`, trust, `MOVED_*`, `SUMMARY`, `follow`, `check_upstream`, `api_*`) · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-toolkit --lib defaults:: && cargo test -p pin-toolkit --no-default-features --lib defaults:: && cargo clippy -p pin-toolkit --all-targets -- -D warnings` · depends: —
- [ ] M-D.T2: REFACTOR: consumers read `defaults` (P §7.3 "default layer from defaults only" for the keys that exist): config/mod.rs `Effective::fold` — `concurrency: acc.concurrency.unwrap_or(defaults::CONCURRENCY)`, `gitignore: …unwrap_or(defaults::GITIGNORE)`, `json: …unwrap_or(defaults::JSON)`, `verbose: acc.verbosity.unwrap_or(defaults::VERBOSITY) == Verbosity::Verbose`; delete `pub const DEFAULT_CONCURRENCY` (mod.rs l.26) and point its test reader (l.991) at `defaults::CONCURRENCY` (same value 4: named change); enable.rs — the run default `eff.plugins.get(id).and_then(|p| p.run) != Some(false)` (l.81/88/98) becomes `….unwrap_or(defaults::plugin(id).run)`, `tag_digest: … .unwrap_or(defaults::HELM_VALUES_TAG_DIGEST)` (l.134); show.rs l.290 `pl.run.or(built.map(|_| defaults::plugin(id).run))`. Literals `unwrap_or(false)` for `update`, `update_major`, `check`, `dry_run`, `min_age_days`, `unknown_age`, `releases`, `undated` and `MovedSpec::default()` stay (M-C, D159; `check`/`dry_run` are CLI flags, not settings). Evidence before/after: `cargo test -p pin-toolkit` (all features and `--no-default-features`), `cargo test -p pin-core --all-features`, SNAPCHECK0. Planted: (a) `defaults::GITIGNORE = false` -> tests/walk_scope.rs `no_gitignore_flag_walks_ignored` red (its flag-less run must not see the ignored file) — proves the fold reads it; (b) `PLUGINS` helm `run: false` -> tests/helm_values.rs red; (c) `HELM_VALUES_TAG_DIGEST = false` -> helm_values maps snapshot test red. Grep after: `! grep -nE 'gitignore\.unwrap_or\(true\)|json\.unwrap_or\(false\)|DEFAULT_CONCURRENCY' crates/pin-toolkit/src/config/mod.rs` and `! grep -n 'tag_digest).unwrap_or(true)' crates/pin-toolkit/src/enable.rs`.
  files: crates/pin-toolkit/src/{config/mod.rs,enable.rs,show.rs} · forbidden: behaviour change; touching pin.*/moved-tags.* defaults · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && INSTA_UPDATE=no cargo test -p pin-toolkit && cargo test -p pin-toolkit --no-default-features && ! grep -nE 'gitignore\.unwrap_or\(true\)|json\.unwrap_or\(false\)|DEFAULT_CONCURRENCY' crates/pin-toolkit/src/config/mod.rs && test -z "$(git diff --name-only --diff-filter=MD "$(git rev-list -1 --grep='^M8a: spec .14.1 spot-check leftovers' HEAD)" -- '*.snap')" && test -z "$(find crates -name '*.snap.new' -not -path '*/target/*')"` · depends: M-D.T1
- [ ] M-D.T3: REFACTOR (P §7.2 "plugins contribute no defaults"): `enable::files` (l.161–164) returns `plugins.<id>.files` else `defaults::plugin(p.id()).files`; delete the trait method `PluginMeta::default_files` (pin-core plugin.rs l.275) and every impl (pin-gitlab-ci lib.rs l.81, pin-helm lib.rs l.52, pin-core run.rs test plugin l.1375, tests/run_pin_file.rs l.49/l.97, tests/run_routes.rs l.33), `pin_gitlab_ci::DEFAULT_FILES` (lib.rs l.59) and `pin_helm::DEFAULT_FILES` (lib.rs l.32, its doc "(globs, D134)" moves to the `PLUGINS` helm row); named test changes: pin-gitlab-ci tests/plugin.rs (import l.21 and assert l.96 deleted), pin-helm lib.rs tests `meta` (assert l.198 deleted), `default_set`/`default_files_glob_table` deleted (moved in T1 to `defaults::helm_default_files_glob_table`), walk.rs test helper `gitlab_ci()` l.393 → `set(defaults::plugin("gitlab-ci").files)`, defaults.rs transitional `files_equal_plugin_consts` deleted. The type checker is the RED: no reader of the removed symbols may remain. Evidence before/after: `cargo test --workspace --all-features`, `cargo test -p pin-toolkit --no-default-features`, SNAPCHECK0. Planted: drop `".gitlab/ci/**/*.yml"` from the gitlab-ci row -> walk.rs/fixture tests (`root_walk_respects_gitignore_and_hidden` or tests/walk_scope.rs) red. Grep after: `! grep -rnE 'default_files|DEFAULT_FILES' crates/*/src crates/*/tests`. LEGS.
  files: crates/pin-core/src/{plugin.rs,run.rs}, crates/pin-core/tests/{run_pin_file.rs,run_routes.rs}, crates/pin-gitlab-ci/{src/lib.rs,tests/plugin.rs}, crates/pin-helm/src/lib.rs, crates/pin-toolkit/src/{enable.rs,walk.rs,defaults.rs} · forbidden: removing `KindSpec::default_on` (M-C, D159); changing glob semantics · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-core --all-features && cargo test -p pin-gitlab-ci && cargo test -p pin-helm && INSTA_UPDATE=no cargo test -p pin-toolkit && cargo test -p pin-toolkit --no-default-features && cargo test -p pin-toolkit --no-default-features --features gitlab-ci && cargo test -p pin-toolkit --no-default-features --features helm && ! grep -rnE 'default_files|DEFAULT_FILES' crates/*/src crates/*/tests && test -z "$(git diff --name-only --diff-filter=MD "$(git rev-list -1 --grep='^M8a: spec .14.1 spot-check leftovers' HEAD)" -- '*.snap')"` · depends: M-D.T2
- [ ] M-D.T4: PT-D1: README defaults block + crates/pin-toolkit/tests/readme_defaults.rs (P §7.3, D160). README: under `### config show` (after the `--origin` example) one sentence "With no configuration file and no environment, `config show` prints every default:" and a ```` ```toml ```` fence between `<!-- defaults:begin -->` and `<!-- defaults:end -->` holding exactly the stdout of `pin-toolkit config show` in a fresh scratch repo, empty env, default build (generate it by running the test with the block empty and pasting the printed `got`). Test `readme_defaults_block_equals_config_show` (file-level `#![cfg(all(feature = "gitlab-ci", feature = "helm"))]`): `support::repo("readme-defaults-block")` (no `.pin-toolkit.toml`), `support::run_in(&root, &["pin-toolkit", "config", "show"], &[])` (env map empty: no HOME, no XDG, no CI), assert code 0, stderr empty, and `block == stdout` (block = README text between the markers minus the fence lines; on mismatch print both). RED: markers present with an empty fence -> red; then paste. Planted: (a) `defaults::CONCURRENCY = 5` (with keys untouched) -> `readme_defaults_block_equals_config_show` red (and `views_equal_registry`); (b) README marker renamed -> red with "no defaults block". Note for later milestones: M-C/M-O keys (trust, summary) join this block in their milestones — this test forces it.
  files: README.md (the block and its sentence only), crates/pin-toolkit/tests/readme_defaults.rs (new) · forbidden: other README edits; `--origin` in the block · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-toolkit --test readme_defaults --test readme_keys && cargo test -p pin-toolkit --no-default-features --test readme_defaults && bash scripts/check-readme-anchors.sh && bash scripts/gate.sh && test -z "$(git diff --name-only --diff-filter=MD "$(git rev-list -1 --grep='^M8a: spec .14.1 spot-check leftovers' HEAD)" -- '*.snap')"` · depends: M-D.T3

## M-P: projects — every git repo the walk finds is its own project (P §5) (≈ 430 production lines, ≈ 1300 test lines; 19 tasks). (branch: milestone; depends: M-D)
Acceptance: every row of §D is executed by the check named in §E; a run in a group folder matches each repo's globs against paths relative to that repo and applies that repo's `.pin-toolkit.toml` (PT-P1–PT-P3, PT-P5); nested repos, `.git` files and loose folders are projects (PT-P3, PT-P4, PT-P12); explicit files use their own project's config (PT-P6, resolves spec §14.1/§7.1 l.794); `--repo-root` discovers nested projects (PT-P7); one merged report and exit code (PT-P8); a project's config error skips that project only, global/env/CLI/`--config` errors stay fatal (PT-P9); a one-project run prints today's human stdout byte for byte and JSON gains only `projects` (PT-P10, SNAPCHECK1); a nested `walk.gitignore` differing from the start project's warns once (PT-P11); `.ignore` hides a submodule (PT-P13); the helm plugin follows per-project config and globs like gitlab-ci; GitLab hosts are gated per project while clients are shared; plan notices print once per run; README documents projects; spec amended per P §18.
- [ ] M-P.T1: test seam for loose folders (D162): `Process` gains `pub git_ceiling: Option<PathBuf>` (`from_os` → `None`; doc: "test seam: `.git` lookups never test this directory or an ancestor of it"); walk.rs `pub fn git_root_below(dir, ceiling: Option<&Path>, exists) -> Option<PathBuf>` (§F.2) replaces `git_root_with`; `git_root(cwd)` = `git_root_below(cwd, None, |p| p.exists())`; new `pub fn inputs_in(cwd, root, paths, opts, ceiling: Option<&Path>) -> Inputs` (the old `inputs` = `inputs_in(.., None)`, so existing walk tests keep their calls; `WalkOpts` stays `Copy`), the ceiling used by `inputs_with`'s `base_of`; lib.rs start root = `git_root_below(&p.cwd, p.git_ceiling.as_deref(), …)` and calls `inputs_in(.., p.git_ceiling.as_deref())`. Every `Process { … }` literal adds `git_ceiling: None` (tests/support/mod.rs l.56 and any other `rg 'Process \{'` hit). support/mod.rs: `pub fn group(name) -> PathBuf` (`.tmp/{name}-{pid}/` WITHOUT `.git/`), `pub fn ceiling() -> PathBuf` (`$CARGO_MANIFEST_DIR/.tmp`), `pub async fn run_group(cwd, argv, vars, tune)` (= `run_tuned` with `git_ceiling: Some(ceiling())`). RED: new crates/pin-toolkit/tests/projects.rs `ceiling_makes_a_loose_folder`: `G = group("proj-loose-show")`, `G/.pin-toolkit.toml` = `version = 1\n[walk]\ngitignore = false\n`; `run_group(&G, ["pin-toolkit","config","show"], [], |_| {})` → stdout contains `# config.repo-file = ".pin-toolkit.toml"` and `walk.gitignore = false` (without the seam the root is this repository's worktree and its `.pin-toolkit.toml` is read). Unit: walk.rs `ceiling_stops_lookup` (`git_root_below("/a/b/c", Some("/a/b"), |p| p == "/a/.git")` → `None`; `Some("/x")` irrelevant ceiling → `Some("/a")`; `None` → `Some("/a")`). Planted: (a) ignore the ceiling in `git_root_below` -> both red; (b) `from_os` sets `Some(cwd)` -> grep check `rg -n 'git_ceiling: None' crates/pin-toolkit/src/lib.rs` fails (reviewer item).
  files: crates/pin-toolkit/src/{lib.rs,walk.rs}, crates/pin-toolkit/tests/support/mod.rs, crates/pin-toolkit/tests/projects.rs (new) · forbidden: an env var or flag for the ceiling (not user-visible, D162) · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && INSTA_UPDATE=no cargo test -p pin-toolkit && cargo test -p pin-toolkit --no-default-features && test -z "$(git diff --name-only --diff-filter=MD "$(git rev-list -1 --grep='^M8a: spec .14.1 spot-check leftovers' HEAD)" -- '*.snap')"` · depends: M-D.T4
- [ ] M-P.T2: walk.rs per-file project (P §5.1, D161; §F.3): `Input` gains `pub project: PathBuf` (normalised root); `rel` = path relative to `project` (always `Some` for walked and explicit files); project(f) = `git_root_below(parent(f), ceiling, exists)` memoised per directory, else the loose root: the cwd when the cwd has no git root (below the ceiling) and f is under the cwd, else the walk base (walked) or the parent dir (explicit). Dedup unchanged: the entry with the longer `rel` wins and carries its `project`; `explicit` is OR-ed. RED (walk.rs unit, real dirs under `tmp(..)` and `exists` restricted to that dir = the ceiling): `project_is_innermost_git_ancestor` (property, §G.1 enumerated trees: ∀ walked f: `f.project` = innermost ancestor of f inside the tree holding `.git` (dir or file), else the base; `f.rel` = f relative to `f.project`; `f.path.starts_with(f.project)`), `nested_repo_rel_is_relative_to_its_root` (`a/vendor/c/.gitlab-ci.yml` → project `a/vendor/c`, rel `.gitlab-ci.yml`), `git_file_is_a_project` (PT-P4 unit: `b/.git` a FILE `gitdir: ../x` → project `b`), `loose_roots` (table: walked file in a loose base → base; explicit file outside every repo, not under cwd → its parent; explicit file below a loose cwd → cwd; explicit file in a repo → that repo). Integration RED (tests/projects.rs): PT-P1 `group_folder_matches_globs_per_repo` (§G.2 tree P1, `run_group` in G, `--dry-run`, fakes: rows exactly `a/.gitlab/ci/x.yml:1` and `b/.gitlab-ci.yml:1`). Existing walk tests keep their asserted `(display, rel)` values (`explicit_dir_outside_the_root`, `no_git_root_falls_back_to_cwd`, `explicit_parent_path_from_subdir` …). Planted: (a) rel relative to the walk base -> PT-P1 and the property red; (b) outermost instead of innermost root -> property and `nested_repo_rel_is_relative_to_its_root` red; (c) `.git` tested with `is_dir()` -> `git_file_is_a_project` red.
  files: crates/pin-toolkit/src/walk.rs, crates/pin-toolkit/tests/projects.rs · forbidden: walker settings (`hidden`, `.git` filter, ignore flags); following symlinks · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-toolkit --lib walk:: && INSTA_UPDATE=no cargo test -p pin-toolkit && cargo test -p pin-toolkit --no-default-features && test -z "$(git diff --name-only --diff-filter=MD "$(git rev-list -1 --grep='^M8a: spec .14.1 spot-check leftovers' HEAD)" -- '*.snap')"` · depends: M-P.T1
- [ ] M-P.T3: pin-core `Ctx::set_project` (P §5.9, D164; §F.4): private field `project_hosts: Option<BTreeSet<String>>` (`None` in `new`); `pub fn set_project(&mut self, update: UpdatePolicy, moved: MovedPolicy, hosts: &BTreeSet<String>)` sets `update`, `moved` and the normalised host set; `gitlab_enabled(host)` = primary ∨ (project set if `Some`, else `env.gitlab.hosts`). Memo, TLS, OCI and GitLab clients are untouched (shared per run; clients for `env.gitlab.resolve_set()`). RED (run.rs unit): `set_project_gates_hosts` (env hosts {x, y}; after `set_project(.., {x})`: x ∧ primary enabled, y not; after `set_project(.., {})`: only primary; `resolve_set()` unchanged {primary, x, y}), `set_project_keeps_shared_state` (a `with_oci`/`with_gitlab` client set before `set_project` is still returned after it; `resolvers_built()` unchanged; `update`/`moved` replaced). Guard (green at RED): existing `gitlab_enabled` tests (l.1836). Planted: (a) `set_project` ignores hosts -> red; (b) `set_project` resets the GitLab `OnceCell` -> `set_project_keeps_shared_state` red. R5 evidence in the commit body: `Memos` keys are host/repo/tag/project/ref only (no policy field).
  files: crates/pin-core/src/run.rs · forbidden: changing `GitlabEnv`, credential selection, memo keys · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-core --all-features && cargo test -p pin-core --no-default-features && cargo test -p pin-gitlab-ci` · depends: M-P.T2
- [ ] M-P.T4: pin-core report: `ProjectReport { root, group_files, repo_file: Option<String>, summary }` (Serialize, field order as P §5.6), `Report.projects: Option<Vec<ProjectReport>>` serialised last with `skip_serializing_if = "Option::is_none"` (D167; `new`/`assemble` set `None`, so every existing report, test and plugin-crate driver is unchanged), `render_human` prints after the per-plugin lines and before the follow-ups `project {escape(root)}: {summary_line}` for each project only when `projects` holds more than one (PD7), and `pub fn absorb(&mut self, other: Report)` (§F.5: rows appended then stable-sorted by `file`; summaries and follow-ups recomputed from the rows; plugin errors appended; `ran` and plugin keys united). RED (report.rs unit): `project_lines_only_with_two_projects` (None, one, two projects → exact human text; two-project text ends `…\nproject a: pinned: 1, ok: 0, updated: 0, skipped: 0, unresolved: 0\nproject b: …\nfollow-up: x\n`), `project_root_is_escaped` (root `a\u{1b}b` → `a\u{1b}b` escaped as `escape` does), `projects_serialised_last` (keys with `Some(vec![])` = the existing five + `"projects"`; entry keys `root, group_files, repo_file, summary`; `repo_file: None` → `null`), `absorb_equals_assemble` (property over §G.3: ∀ row set R, ∀ partition of R's files into ≤ 3 parts: folding `absorb` over the parts' `assemble` reports = `assemble(R sorted by file)` incl. `ran`, plugin summaries, errors and follow-ups), `absorb_of_one_is_identity`. Guard: the existing keys test (≈ l.464) unchanged. Planted: (a) lines when `len() == 1` -> red; (b) `sort_by` → unstable `sort_unstable_by` with equal-file rows reordered (use a row set with two rows in one file in reverse line order) -> `absorb_equals_assemble` red; (c) follow-ups not recomputed -> red.
  files: crates/pin-core/src/report.rs · forbidden: changing existing field order or `schema_version`; making `projects` non-optional in pin-core · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-core --all-features && cargo test -p pin-gitlab-ci && cargo test -p pin-helm && INSTA_UPDATE=no cargo test -p pin-toolkit && test -z "$(git diff --name-only --diff-filter=MD "$(git rev-list -1 --grep='^M8a: spec .14.1 spot-check leftovers' HEAD)" -- '*.snap')"` · depends: M-P.T3
- [ ] M-P.T5: config split (P §5.8, D163; §F.6): `pub struct RunConfig` (global layer + `global_file`, `named: Option<(String, Layer)>` = the `--config`/`PIN_TOOLKIT_CONFIG` file parsed once, env layer, CLI layer, `env_primary`, `ignored_gitlab_host`) with `pub fn load_run(p, cli) -> Result<RunConfig, Fatal>` (every error fatal, texts unchanged) and `RunConfig::eff(&self) -> Effective` (fold of global, env, CLI — no repo layer); `pub fn load_project(p, run: &RunConfig, root: &Path, cli) -> Result<Loaded, ErrorEntry>` (repo layer = `named` if set, else `<root>/.pin-toolkit.toml` if it exists, none with `--no-config`; read/parse error → `ErrorEntry { file: walk::shown(cwd, path), line: None, message }` where `message` is today's text after the `"{display}: "` prefix); `load_sources(p, root, cli)` = `load_run` then `load_project` mapped back to `Fatal(format!("{file}: {message}"))` — `config show`, `plugins`, `config check` keep it (no behaviour change). RED (config/mod.rs unit or tests/config_layers.rs via a `load_project_in` helper): `project_error_is_an_entry` (repo file `json = true` → `Err(ErrorEntry{file: ".pin-toolkit.toml", line: None, message: "`json` is a global-only key; it is not allowed in a repository config"})`), `project_error_from_another_root` (cwd a, root `../b` → file `../b/.pin-toolkit.toml`), `named_file_error_stays_fatal` (`--config bad.toml` with `version = 2` → `load_run` Err `bad.toml: unsupported version (expected 1)`), `run_eff_has_no_repo_layer` (repo `[walk] gitignore = false` → `run.eff().gitignore == true`, `load_project(..).eff.gitignore == false`). Guard: every existing `load`/`load_sources` test unchanged. Planted: (a) `load_project` returns the error with the prefix kept -> `project_error_is_an_entry` red; (b) `named` parsed lazily per project with errors as entries -> `named_file_error_stays_fatal` red.
  files: crates/pin-toolkit/src/config/mod.rs (+ tests/config_layers.rs helper if used) · forbidden: changing any message text; reading a repo file twice · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && INSTA_UPDATE=no cargo test -p pin-toolkit && cargo test -p pin-toolkit --no-default-features && test -z "$(git diff --name-only --diff-filter=MD "$(git rev-list -1 --grep='^M8a: spec .14.1 spot-check leftovers' HEAD)" -- '*.snap')"` · depends: M-P.T4
- [ ] M-P.T6: new module crates/pin-toolkit/src/projects.rs (D165; §F.7): `pub struct Project { root: PathBuf, display: String, inputs: Vec<Input>, loaded: Result<Loaded, ErrorEntry> }` and `pub fn collect(p, cli, run: &RunConfig, start: Project, inputs: Vec<Input>) -> Vec<Project>`: groups inputs by `Input.project`; the start project (built by the caller BEFORE the walk: root = start root, `loaded = load_project(start root)`) is always present and receives its inputs; every other project is loaded once with `load_project`; result sorted by `display` (= `walk::shown(cwd, root)`: `.`, `..`, `../b`, `a`). RED (projects.rs unit, tmp trees with `.git` dirs): `inputs_grouped_by_project` (§G.2 tree P3: 3 projects, each input in exactly one, ∪ = all inputs), `start_project_always_present` (start with no inputs → present with empty inputs), `projects_sorted_by_display` (cwd a: `.`, `../b` → order `.`, `../b`; cwd G: `a`, `b`), `config_loaded_per_project` (a with `ignore`, b without → `a.loaded.eff.plugins["gitlab-ci"].ignore` set, b's empty; a broken c → `c.loaded` is `Err` naming `vendor/c/.pin-toolkit.toml` relative to cwd). Planted: (a) all projects share the start project's `Loaded` -> `config_loaded_per_project` red; (b) sort by root path instead of display -> `projects_sorted_by_display` red (use cwd a with `../b` and `.`).
  files: crates/pin-toolkit/src/{projects.rs (new),lib.rs (`mod projects;`)} · forbidden: network; walking inside `collect` · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-toolkit --lib projects:: && cargo test -p pin-toolkit --no-default-features --lib projects::` · depends: M-P.T5
- [ ] M-P.T7: projects.rs `prepare` (P §5.8 "route before run"; §F.7): `pub struct Prepared<'a> { project: &'a Project, plan: Plan, routed: Routed }` and `pub fn prepare(projects: &[Project], mode: &Mode, forced: Option<&'static str>) -> Result<Vec<Prepared>, Fatal>`: for each project with `Ok(loaded)`: `enable(&loaded.eff, mode)` (an `Err` here is still `Fatal` in this task — T10 makes it per-project), claims from that plan, `walk::route(project.inputs, &claims, forced)?` (explicit unclaimed stays Fatal, text unchanged); projects with `Err` config are returned as `Fatal(format!("{file}: {message}"))` for now (today's behaviour; T10). RED (unit): `routes_use_each_project_plan` (a with `[plugins.gitlab-ci] files = ["ci.yml"]` and `a/ci.yml`, b default with `b/ci.yml` and `b/.gitlab-ci.yml` → a routes `ci.yml`, b routes only `.gitlab-ci.yml`), `explicit_unclaimed_is_fatal` (text `no plugin claims …` unchanged), `forced_plugin_routes_explicit` (Mode::Plugin("gitlab-ci") + explicit `b/x.txt` → routed). Planted: claims from the first project's plan for all -> `routes_use_each_project_plan` red.
  files: crates/pin-toolkit/src/projects.rs · forbidden: network; changing `walk::route` · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-toolkit --lib projects:: && cargo test -p pin-toolkit --no-default-features --lib projects::` · depends: M-P.T6
- [ ] M-P.T8: lib.rs run path per project (P §5.9, D164, D165, D170, D171; §F.8): for `Mode::All`/`Mode::Plugin` replace the single `load_sources` with `load_run` + start `load_project`; run-level settings (`json`, `concurrency`, `limits`, `hosts`, `gitlab-host`, `verbosity`, `dry_run`, `check`, debug) from `run.eff()` (they are repo-forbidden, so every project agrees); `ResolverEnv::from_vars` as today (early, fatal on bad CI vars); walk with the start project's `walk.gitignore` (run-level value if its config failed); `projects::collect` → `prepare`; then ONE `Ctx` (`Ctx::new(run_eff.update, now, renv).with_moved(compile(run_eff.moved)?)`), and per prepared project in order: `ctx.set_project(eff.update.clone(), compile(eff.moved)?, &gitlab_hosts(eff))`, `run(&routes, &ctx, options).await`, `merged.absorb(r)`; conflicts/walk errors recorded as today (walk errors under the first id of the union of the projects' plan ids, else the start plan's); `finish_report(&mut merged, &union_ids)`; plan notices: the start project's only (T15 widens). `config show`/`plugins`/`config check`/`schema` paths unchanged (`load_sources`, cwd project, no walk, §6.6). RED (tests/projects.rs, fakes, `--dry-run`): PT-P2 `repo_config_applies_only_to_its_repo`, PT-P3 `nested_repo_is_own_project`, PT-P6 `explicit_file_uses_its_project_config` (§G.2 trees; exact rows). Guards (green at RED): PT-P1 (T2), tests/run.rs `explicit_dir_outside_the_git_root`, all existing suites. Planted: (a) every project runs with the start project's `update`/`moved`/plan -> PT-P2 red; (b) outermost-root assignment (walk) -> PT-P3 red; (c) explicit files grouped into the start project -> PT-P6 red. Size: ≈ 50 (the old single-project body is replaced, not duplicated; move helpers into projects.rs if over).
  files: crates/pin-toolkit/src/{lib.rs,projects.rs}, crates/pin-toolkit/tests/projects.rs · forbidden: network before `prepare` returns; changing stderr order of the existing lines; touching `config show` · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && INSTA_UPDATE=no cargo test -p pin-toolkit && cargo test -p pin-toolkit --no-default-features && cargo test -p pin-toolkit --no-default-features --features gitlab-ci && cargo test -p pin-toolkit --no-default-features --features helm && test -z "$(git diff --name-only --diff-filter=MD "$(git rev-list -1 --grep='^M8a: spec .14.1 spot-check leftovers' HEAD)" -- '*.snap')"` · depends: M-P.T7
- [ ] M-P.T9: GitLab hosts per project (P §5.9, D164): before `tune`/`Ctx::new`, `renv.gitlab.hosts.extend(∪ over Ok projects of gitlab_hosts(eff), each normalise_host'd)`; per project `set_project(.., &gitlab_hosts(eff_p))` (already wired in T8). RED (tests/projects.rs, fake GitLab as in tests/include_components.rs): `gitlab_hosts_follow_each_project` — G loose; `a/.pin-toolkit.toml` `[plugins.gitlab-ci]\ngitlab-hosts = ["gitlab.example.com"]`; `a/.gitlab-ci.yml` and `b/.gitlab-ci.yml` both include the component `gitlab.example.com/grp/comp/x@1.0.0`; run in G → a's component row pinned (fake answered), b's row has the existing not-enabled outcome of pin-gitlab-ci policy.rs l.303 (same status and reason text as a single-repo run without `gitlab-hosts`; assert by running b alone and comparing the row), and the fake saw no request for b's project path. Planted: (a) no union → a's row unresolved with `gitlab: no client for gitlab.example.com` -> red; (b) `set_project` given the union → b pinned -> red.
  files: crates/pin-toolkit/src/lib.rs, crates/pin-toolkit/tests/projects.rs · forbidden: credential changes (GITLAB_TOKEN stays primary-only, D31) · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && INSTA_UPDATE=no cargo test -p pin-toolkit && cargo test -p pin-toolkit --no-default-features && test -z "$(git diff --name-only --diff-filter=MD "$(git rev-list -1 --grep='^M8a: spec .14.1 spot-check leftovers' HEAD)" -- '*.snap')"` · depends: M-P.T8
- [ ] M-P.T10: per-project config errors (PD5, D168): `prepare` no longer fails on a project whose `loaded` is `Err(e)` or whose `enable` fails: it returns the project with no routes and records `e` (an `enable` error becomes `ErrorEntry { file: <that project's repo_file display>, line: None, message }`) in a `config_errors` list; lib.rs records them like walk errors (first union id, else the run plan's first id; with no id at all → `Fatal("{file}: {message}")`, today's text); the run continues with the other projects; exit 2 via `Report::exit_code`. One-project consequence (design-settled, P §5.8): stdout carries the empty report instead of nothing. Named existing-test changes: config_layers.rs `repo_hosts_exits_2` (l.81: stdout `""` → `"pinned: 0, ok: 0, updated: 0, skipped: 0, unresolved: 0\n"`; stderr unchanged), exit_codes.rs row 9 (`--json`: stdout `""` → a JSON report with zero summary and the error under `plugins["gitlab-ci"].errors`; "nothing written" unchanged), moved_tags.rs `bad_rule_regex_is_fatal` (stdout `""` → the empty human report; doc comment "exit 2, stdout carries the empty report"; name kept). RED (tests/projects.rs): PT-P9 `project_config_error_skips_project` (§G.2 tree P9: b's file `json = true` → a's row present, no `b/` row, stderr contains exactly one line `pin-toolkit: b/.pin-toolkit.toml: \`json\` is a global-only key; it is not allowed in a repository config`, exit 2; then a global config (XDG_CONFIG_HOME) with `version = 2` → exit 2, stdout `""` (fatal)), `project_config_error_json` (`--json`: `plugins["gitlab-ci"].errors` holds `{file: "b/.pin-toolkit.toml", line: null, message: …}`; a's row in `results`), `project_config_error_never_echoes_value` (b's file sets `[pin]\nmin-age-days = "glpat-SECRETSECRETSECRET"` → neither stdout (human and `--json`) nor stderr contains `SECRETSECRET`), `no_request_before_all_projects_prepared` (b holds an explicit unclaimed file → fatal exit 2 and the fake registry saw 0 requests). Planted: (a) a project error → `Fatal` (T8 behaviour) -> PT-P9 red; (b) error recorded twice (once per project loading the same named file) -> exact-one-line assert red.
  files: crates/pin-toolkit/src/{lib.rs,projects.rs}, crates/pin-toolkit/tests/{projects.rs,config_layers.rs,exit_codes.rs,moved_tags.rs} · forbidden: other existing-test edits; making global/env/CLI/named-file errors per-project · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && INSTA_UPDATE=no cargo test -p pin-toolkit && cargo test -p pin-toolkit --no-default-features && cargo test -p pin-toolkit --no-default-features --features gitlab-ci && cargo test -p pin-toolkit --no-default-features --features helm && test -z "$(git diff --name-only --diff-filter=MD "$(git rev-list -1 --grep='^M8a: spec .14.1 spot-check leftovers' HEAD)" -- '*.snap')"` · depends: M-P.T9
- [ ] M-P.T11: SECURITY/CORRECTNESS CHECKPOINT (review card, `review`; no production change unless a finding): reviewer confirms with evidence the §H checklist over `git diff "$BASE"..HEAD` (config loading, per-project errors, host gating, discovery, the seam); runs `bash scripts/gate.sh`. Output: review notes at `/home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-09-pin-toolkit/m-dp-security-review.md` (not committed); a finding becomes a fix task (amend_plan) before M-P.T12.
  files: none (notes outside the repo) · forbidden: code changes in this task · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-09-pin-toolkit/m-dp-security-review.md` · depends: M-P.T10
- [ ] M-P.T12: report projects (P §5.6, D166, D167): lib.rs sets `merged.projects = Some(…)` — the reported projects = the collected projects with ≥ 1 routed file or a config error (open item L1), in `display` order, each `ProjectReport { root: display, group_files: vec![], repo_file: the loaded/failed repo file display (named file with `--config`; `None` with `--no-config` or no file), summary: that project's run summary (zero if none ran) }`; human project lines then follow from T4. Snapshots: the 27 JSON snapshots gain `"projects": [{"root": ".", "group_files": [], "repo_file": <their repo file or null>, "summary": <equal to the top-level summary>}]` — review each diff: nothing else may change (SNAPCHECK1); human snapshots unchanged. RED (tests/projects.rs): PT-P10 `single_project_has_no_project_lines` (repo with nested `vendor/c/.git` holding only `README.md`, and a CI file at the root → stdout has no line starting `project `; JSON `projects` has one entry `.`), `project_lines_for_two_projects` (G with a, b → the human text ends with `project a: pinned: 1, …\nproject b: pinned: 1, …\n` in that order after the total line), `json_projects_entries` (roots `["a","b"]`, a's `repo_file` `"a/.pin-toolkit.toml"`, b's `null`, `group_files` `[]`, summaries per project; sum of project summaries = top-level summary — property over the PT-P1/P2/P3 trees), `json_projects_always_present` (empty repo → `"projects": []`), `config_error_project_is_reported` (PT-P9 tree → b listed with zero summary and `repo_file` `"b/.pin-toolkit.toml"`), `project_display_is_escaped` (cfg(unix) dir `a\u{1b}x` with `.git` and a CI file + b → human line `project a\u{1b}x: …` with the escape of `pin_core::term::escape`). Planted: (a) report all collected projects -> `single_project_has_no_project_lines` and tests/run.rs `explicit_dir_outside_the_git_root` red; (b) summary of the whole run per project -> `json_projects_entries` red.
  files: crates/pin-toolkit/src/lib.rs, crates/pin-toolkit/tests/projects.rs, crates/pin-toolkit/tests/snapshots/*__json.snap (27, reviewed) · forbidden: any other snapshot change; human output change for one project · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && INSTA_UPDATE=no cargo test -p pin-toolkit && cargo test -p pin-toolkit --no-default-features && test -z "$(git diff --name-only --diff-filter=MD "$(git rev-list -1 --grep='^M8a: spec .14.1 spot-check leftovers' HEAD)" -- '*.snap' | grep -v '^crates/pin-toolkit/tests/snapshots/[^/]*__json\.snap$')" && test -z "$(find crates -name '*.snap.new' -not -path '*/target/*')"` · depends: M-P.T11
- [ ] M-P.T13: nested `walk.gitignore` warning (P §5.3, PD4, D172): after the walk warnings, for each collected project ≠ start with `Ok(loaded)` whose `loaded.eff.gitignore` ≠ the value the walk used, stderr `pin-toolkit: warning: project {display}: walk.gitignore = {v} from its config does not apply in a run started in {start display}; run inside it` (`display`s escaped; `{v}` = `true`/`false`); no re-walk. RED (tests/projects.rs): PT-P11 `nested_gitignore_warns` (§G.2 tree P11, loose G: run in G → `c/.gitlab-ci.yml` pinned, `c/ignored.gitlab-ci.yml` not, exactly one warning line naming `project c` and `run started in .`; run inside c → both pinned, no warning). Guard: tests/walk_scope.rs `repo_config_gitignore_false` (single project, no warning). Planted: (a) no warning -> red; (b) warn for the start project too -> the inside-c half of `nested_gitignore_warns` (asserts stderr has no `does not apply`) red. tests/walk_scope.rs stays unchanged.
  files: crates/pin-toolkit/src/{lib.rs,projects.rs}, crates/pin-toolkit/tests/projects.rs · forbidden: re-walking a project · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && INSTA_UPDATE=no cargo test -p pin-toolkit && cargo test -p pin-toolkit --no-default-features && test -z "$(git diff --name-only --diff-filter=MD "$(git rev-list -1 --grep='^M8a: spec .14.1 spot-check leftovers' HEAD)" -- '*.snap' | grep -v '^crates/pin-toolkit/tests/snapshots/[^/]*__json\.snap$')"` · depends: M-P.T12
- [ ] M-P.T14: helm per project (gap: P predates M8a; D173): no production change expected — a guard task proving helm takes per-project config, globs relative to the project root and `values.tag-digest` per project. Guards (tests/projects.rs, `#[cfg(feature = "helm")]`, fake registry as tests/helm_values.rs): `helm_follows_each_project_config` (loose G: `a/.git`, `a/values.yaml` `image: nginx:1.25\n`, `a/.pin-toolkit.toml` `[plugins.helm]\nrun = false`; `b/.git`, `b/charts/x/values.yaml` same → only `b/charts/x/values.yaml:1` row, plugin `helm`), `helm_tag_digest_per_project` (a: `[plugins.helm.values]\ntag-digest = false` with an H3 map without digest key → skipped/unchanged per D143; b default → tag rewritten `…@sha256:…`), `helm_and_gitlab_ci_union_lines` (a has only helm files, b only gitlab-ci → per-plugin lines for both (`ran` union) and project lines for a and b). Planted: (a) helm's `Selection` taken from the start project -> `helm_follows_each_project_config` red; (b) `HELM_VALUES_TAG_DIGEST` read instead of the project's key -> `helm_tag_digest_per_project` red. If a guard is red at RED: stop and report (unplanned production change).
  files: crates/pin-toolkit/tests/projects.rs · forbidden: production code (unless reported and amended) · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-toolkit --test projects && cargo test -p pin-toolkit --no-default-features --features helm --test projects && cargo test -p pin-toolkit --no-default-features --features gitlab-ci --test projects` · depends: M-P.T13
- [ ] M-P.T15: notices and config warnings across projects (P §5.10, D169): plan notices of every collected project with `Ok` config, printed once each (dedup by text, first-seen order over projects in display order); `config::repo_bypassed` per collected project root (each bypassed file named once) and `config::guard_weakened` per project, dedup by text, at today's place in stderr. RED (tests/projects.rs): `plan_notices_once_per_run` (default build; a and b each `[plugins.github-actions]\nrun = true` → stderr has exactly one `pin-toolkit: skipped (plugin github-actions not in this build)`), `config_flag_bypasses_every_project_file` (`--config shared.toml` in G with `a/.pin-toolkit.toml` and `b/.pin-toolkit.toml` → one bypass warning per file, texts as `repo_bypassed` builds them; JSON `repo_file` of a and b = `"shared.toml"`), `guard_weakening_once` (the env value of the existing config_layers.rs `guard_weakened` integration test, with a and b's files both setting that guard stronger → its warning once). Planted: (a) no dedup -> `plan_notices_once_per_run` red; (b) start project only -> `config_flag_bypasses_every_project_file` red.
  files: crates/pin-toolkit/src/{lib.rs,projects.rs}, crates/pin-toolkit/tests/projects.rs · forbidden: changing notice/warning texts · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && INSTA_UPDATE=no cargo test -p pin-toolkit && cargo test -p pin-toolkit --no-default-features` · depends: M-P.T14
- [ ] M-P.T16: scenario guards (tests only; each green at RED, its planted violation is its red): PT-P4 `git_file_is_a_project` (integration: `b/.git` file `gitdir: ../x`), PT-P5 `same_rows_from_group_and_repo` (property over the §G.4 tree variants: map every row's display to its path relative to `G/a` (`normalize(cwd.join(display))` stripped of `G/a`); the rows of a run in G whose path lies under `G/a`, and the rows of a run with cwd `G/a/sub` and `--repo-root`, give equal lists of `(path relative to a, line, status, new)`), PT-P7 `repo_root_discovers_nested` (cwd `a/sub`, `--repo-root`, nested `a/vendor/c` with `[plugins.gitlab-ci]\nfiles = ["ci.yml"]` and `c/ci.yml` → row `../vendor/c/ci.yml:1`), PT-P8 `exit_code_merges_projects` (a: an image the fake registry 404s → unresolved, b clean → exit 1; then cfg(unix) an unreadable dir in b (as tests/run.rs `walk_errors_exit_2_ignore_file_lines_warn`) → exit 2, a's rows still present), PT-P12 `loose_project_uses_its_root_config` (`run_group` in G: `x.gitlab-ci.yml`, `.pin-toolkit.toml` `version = 1\n[pin]\nmin-age-days = 0\n` → row pinned, JSON `projects` = `[{"root": ".", "repo_file": ".pin-toolkit.toml", …}]`; then the file adds `trusted-registries = ["r"]` → project config error naming `.pin-toolkit.toml` and `trusted-registries`, exit 2, no rows), PT-P13 `ignore_line_hides_submodule` (`a/.ignore` = `vendor/c\n`, `a/vendor/c/.git`, CI file in c → no `vendor/c` row, JSON `projects` has no `vendor/c`). Planted: (a) `.git` tested with `is_dir()` -> PT-P4 red; (b) globs against the walk base -> PT-P5 red; (c) `--repo-root` base stops at nested repos (skip dirs with `.git`) -> PT-P7 red; (d) per-project exit codes, last wins -> PT-P8 red; (e) loose root = parent of the file's dir -> PT-P12 red (put the file in `G/ci/` for this variant); (f) walker `ignore(false)` -> PT-P13 red.
  files: crates/pin-toolkit/tests/projects.rs · forbidden: production code (unless reported and amended) · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-toolkit --test projects && cargo test -p pin-toolkit --no-default-features --features gitlab-ci --test projects` · depends: M-P.T15
- [ ] M-P.T17: README (P §5, §18; D174): new section "Projects" (under "Which files are pinned"): project = directory with a `.git` entry (dir or file; submodules and nested clones included), loose folder rule, globs and `.pin-toolkit.toml` per project, `--repo-root`/explicit paths (an explicit file uses its own project's config — replaces the l.556–560 sentence "An explicit path outside the …"), nested `walk.gitignore` warning, escape hatches (`.ignore` line, `[plugins.<id>] run = false`), per-project config errors (exit 2, other projects run), per-project summary lines (only with more than one project), JSON `projects` (fields, `group_files` empty until group configs), `--config` replaces every project's file; every "relative to the git root" sentence (l.177–193, 252–258, 289, 336–357, 1999) says "project root"; a "Behaviour change" note (R1): runs in a folder holding several repos now pin each repo's files by its own globs and config (compare with `--dry-run` first). Check: README anchors script, `readme_keys`, `readme_defaults`, gate.
  files: README.md · forbidden: code · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && bash scripts/check-readme-anchors.sh && cargo test -p pin-toolkit --test readme_keys --test readme_defaults && bash scripts/gate.sh` · depends: M-P.T16
- [ ] M-P.T18: FINAL REVIEW (review card, Opus: `model: "anthropic/claude-opus-5-5"`): whole diff `git diff "$BASE"..HEAD` against this plan, §D/§E, P §5/§7/§13/§17/§18, V §15.1 rows 2–3, the 27 JSON snapshot diffs (only `projects`), README; findings → fix tasks via amend_plan (each RED→GREEN) or recorded for T19 §14.1. Review notes at `/home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-09-pin-toolkit/m-dp-final-review.md`.
  files: none · forbidden: unreviewed fixes · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-09-pin-toolkit/m-dp-final-review.md` · depends: M-P.T17
- [ ] M-P.T19: spec close-out: main spec header line ("M-D and M-P built (branch `mdp`, D156–D174); next: M-C"); §6.3 project definition, discovery, per-project globs, loose projects, the start project's `walk.gitignore` + warning (P §18); §6.4 per-project lines and JSON `projects` (`group_files` empty until M-G); §6.5 per-project config errors (global/env/CLI/`--config` fatal); §7.1: the as-built line l.794 "An explicit path outside the cwd repo pins with the cwd repo's config…" replaced by "an explicit file uses its own project's config (M-P)"; defaults module note (`crates/pin-toolkit/src/defaults.rs`, README defaults block, PT-D1); §14.1: the explicit-path carry-over and the show.rs defaults carry-over resolved (the latter already by K/M8a — say so), open items left by the reviews; decisions D156–D174 appended (§C); V design §15.1 rows 2–3 and P §17 rows M-D/M-P marked built (one line each, no other P/V edit); plan ticks. Check: gate + nix-check + SNAPCHECK1.
  files: docs/superpowers/specs/2026-11-09-pin-toolkit-design.md, docs/superpowers/specs/2026-11-12-projects-policy-design.md (status lines), docs/superpowers/specs/2026-11-12-variable-resolution-design.md (status lines), docs/plans/m-dp-defaults-projects.md (ticks) · forbidden: code · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && bash scripts/gate.sh && bash scripts/nix-check.sh && test -z "$(git diff --name-only --diff-filter=MD "$(git rev-list -1 --grep='^M8a: spec .14.1 spot-check leftovers' HEAD)" -- '*.snap' | grep -v '^crates/pin-toolkit/tests/snapshots/[^/]*__json\.snap$')"` · depends: M-P.T18

## Design notes (not router tasks; read first)

### A. Motivation

**A.1 Requirement.** Owner (round 2): every git repo the walk finds is its own project with its own `.pin-toolkit.toml` and globs relative to its own root — verified bug on df1: a run in a group folder matched globs from the group folder (so `a/.gitlab/ci/x.yml` was never claimed) and ignored nested repo configs. Owner: all defaults are defined centrally in one module, so switching a default is a one-line change and `config show`/docs read from it. P §5 (projects) and P §7 (defaults) specify both; V §15.1 schedules them as M-D (pure refactor, zero drift) then M-P.

**A.2 What K/M8a already did for M-D (finding).** Done: (1) every registry key's default lives in its `pin_core::keys` row, with `DEFAULT_*` constants for `concurrency`, `gitlab-host`, `[limits]`, retry/timeouts, consumed by `NetSettings::default`, `Limits::default`, `GitlabEnv` (so "the gitlab.com literal of the host chain" is already gone); (2) `defaults_match_registry` (tests/readme_keys.rs) ties `config show`, README `# default` lines and the HM module to the registry; (3) the README key table is generated (`<!-- keys:begin -->`); (4) `show::render` iterates `KNOWN` — the spec §14.1 "hard-coded `id == "gitlab-ci"`" carry-over is done (only the helm-specific `tag-digest` key remains plugin-specific, correctly). Not done (this plan): `defaults.rs` does not exist; `json`/`walk.gitignore`/`verbosity` defaults are inline literals in `Effective::fold`; `config::DEFAULT_CONCURRENCY` still exists; `plugins.<id>.run` default `true` is implicit (`!= Some(false)`) in enable.rs/show.rs; helm `tag-digest` default `unwrap_or(true)` inline; default files live in the plugin crates (`PluginMeta::default_files`, `DEFAULT_FILES`); no `PLUGINS`/`plugin(id)`; no README defaults block, no tests/readme_defaults.rs (PT-D1). Deferred by P §17 to M-C: `PIN`, `MOVED_*`, removal of `Default for UpdatePolicy`/`AgePolicy`/`MovedSpec`, `KindSpec::default_on` (needs `RULES`).

### B. Approach

M-D: add `defaults.rs` with typed views (equal to registry rows by unit test) and `PLUGINS`; rewire the fold, `enable` and `show` to read it; delete the plugin-side default files (type checker proves no reader is left); generate a README block from a real `config show` and pin it with PT-D1. No output changes.

M-P: (1) a test seam so integration tests can build a truly loose folder inside this repository; (2) walk assigns each file its project (innermost `.git` ancestor, else a loose root) and computes `rel` against it — this alone fixes globs per repo; (3) pin-core: `Ctx::set_project` (policy + host set per project, shared memo/clients) and `Report::absorb` + `projects` (optional in core, always set by the toolkit); (4) config loading split into run-level (global, env, CLI, named file — fatal) and per-project (repo file — `ErrorEntry`); (5) `projects.rs`: collect projects (start project always), prepare plans/routes for all of them before any network, then run project by project with one `Ctx`, merging reports; (6) config errors per project, JSON/human project reporting, the gitignore warning, notice dedup; (7) guards for the remaining scenarios incl. helm; README; reviews; spec.

Shape of the diff: walk.rs (+≈60), config/mod.rs (+≈50, reshuffle), new projects.rs (≈150), lib.rs run path rewritten (≈ net +60), pin-core run.rs (+≈20), report.rs (+≈60), defaults.rs (≈70), deletions in plugin crates. New test file tests/projects.rs (≈ 900 lines), tests/readme_defaults.rs (≈ 40).

### C. Decisions (new numbers continue after D155)

| # | Choice | Rationale | Rejected alternative, why |
|---|---|---|---|
| D156 | `crates/pin-toolkit/src/defaults.rs` holds typed views `JSON`, `GITIGNORE`, `CONCURRENCY`, `VERBOSITY`, `GITLAB_HOST`, `HELM_VALUES_TAG_DIGEST` and the non-key data `PLUGINS`; each view equals its registry row (unit test `views_equal_registry`) | PD65: registry rows stay the source; one module for every toolkit default (owner) | `DEFAULT_*` constants for every key in pin_core::keys — K F.1 did not add them for these keys and PD65 allows literals + equality test |
| D157 | `PluginDefaults { id, run, files }` only; helm `files` = the four D134 values globs | P §17: fields land with the milestone that reads them (`follow`, `check_upstream`, `api_*` later); P §7.1 shows helm `&[]` because it predates M8a (gap noted) | all sketch fields now — unused fields with guessed values |
| D158 | `PluginMeta::default_files`, `pin_gitlab_ci::DEFAULT_FILES`, `pin_helm::DEFAULT_FILES` deleted; glob-table tests move to `defaults` | P §7.2 "plugins contribute no defaults"; one source; the type checker rejects any reader left | keep consts and re-export — two sources, drift |
| D159 | `PIN`, `MOVED_*`, `Default` removals on `UpdatePolicy`/`AgePolicy`/`MovedSpec`, `KindSpec::default_on` stay for M-C | P §17 assigns them to M-C (policy types, `RULES`); doing them now is throwaway work | moving them now — needs `BaseSettings`/`RULES` that do not exist |
| D160 | README `<!-- defaults:begin -->` block under `### config show` = exact `config show` stdout (fresh repo, empty env, default build); tests/readme_defaults.rs compares, cfg default features | P §7.3; PT-D1; a real run, not a re-rendering | rendering the block from `defaults.rs` — would not test `config show` |
| D161 | project(f) = innermost ancestor of f's dir with a `.git` entry (memoised per dir), else loose root (cwd if the cwd is loose and f under it; else walk base / explicit file's parent); `rel` relative to project(f); dedup keeps the longer `rel` with its project | P §5.1; per-file, so walked and explicit files agree; no change to the walker | recording roots during the walk — needs walker hooks, same result |
| D162 | `Process::git_ceiling` (test seam, `None` in `from_os`): `.git` lookups never test the ceiling or above | integration tests live under this repository (never `/tmp`), so a loose folder is otherwise impossible; not reachable from argv/env | honouring `GIT_CEILING_DIRECTORIES` — a user-visible feature nobody asked for; unit-only loose tests — PT-P1/PT-P12 are integration scenarios |
| D163 | config split: `load_run` (global, env, CLI, `--config`/`PIN_TOOLKIT_CONFIG` file: all fatal) + `load_project` (repo file → `ErrorEntry`); `config show`/`plugins`/`config check` keep `load_sources` (cwd project, fatal, no walk) | P §5.8 (global/env/CLI fatal), §6.6; a named file is a CLI/env argument and replaces every project's file (PD12) — one bad file would fail every project anyway | named-file errors per project — N identical errors for one CLI mistake (open item L3) |
| D164 | run-level settings (`json`, `concurrency`, `limits`, `hosts`, `gitlab-host`, `verbosity`, flags) from `run.eff()`; one `ResolverEnv` (from_vars early as today) whose `gitlab.hosts` = ∪ projects' `gitlab-hosts`; per project `Ctx::set_project(update, moved, hosts)` | these keys are repo-forbidden, so all projects agree; P §5.9 shared clients, per-project gating; credentials unchanged | a `Ctx` per project — loses the shared memo/clients (PD6) |
| D165 | start project = project of the cwd (= of the root with `--repo-root`), loaded before the walk and always collected; its `walk.gitignore` (run-level value if its config failed) walks every base; collected = {start} ∪ {project(f) : f input} | P §5.3 (one start value), today's single walk value; a broken cwd config is still reported | per-base start projects for explicit dirs — needs per-input walk values; open item L2 |
| D166 | reported projects (JSON `projects`, human lines, "more than one project") = collected projects with ≥ 1 routed file or a config error | keeps one-repo runs with nested clones/submodules lacking CI files (and `--check ../other`) byte-identical; group runs list only repos with work | every collected project — noisy (30 lines for 30 repos), breaks `explicit_dir_outside_the_git_root`; open item L1 |
| D167 | pin-core `Report.projects: Option<Vec<ProjectReport>>`, skipped when `None`; the toolkit always sets `Some` (possibly empty); `group_files` `[]` until M-G; `repo_file` = the file read or failed (named file with `--config`, `null` with `--no-config`/none) | P §5.6 "always present" for the toolkit; plugin-crate drivers and core tests unchanged; one snapshot change | non-optional `Vec` — two snapshot churns (`[]` then filled) |
| D168 | a project's config error (repo file, or `enable` failure from it) = `ErrorEntry { file, line: None, message }` recorded once, under the first id of the union of plans (else the run plan's; none → today's `Fatal`); its project gets no routes | P §5.8; stderr line byte-identical to today's fatal line; same home as walk errors | a new top-level `config_errors` JSON field — P says "JSON as today's per-file errors"; open item L4 for the plugin choice |
| D169 | plan notices, `repo_bypassed`, `guard_weakened` computed per collected project, printed once each (dedup by text, project order) | P §5.10; one line per fact | per project — duplicate lines |
| D170 | rows of all projects merged by `Report::absorb`: stable sort by `file` display, summaries/follow-ups recomputed | P §5.6 "one flat list sorted by display as today"; one project → identity | concatenation in project order — not today's order across projects |
| D171 | walk errors, routing conflicts unchanged in text and home (first union id) | no behaviour change for one project | per-project error homes — invisible difference, more code |
| D172 | gitignore warning: `pin-toolkit: warning: project {display}: walk.gitignore = {v} from its config does not apply in a run started in {start display}; run inside it`, after the walk warnings, for each collected `Ok` project ≠ start whose folded value differs | P §5.3 text verbatim; M-O will classify it (`config`) | re-walk (PD4 rejects) |
| D173 | helm needs no project-specific code: `Selection`, globs and `values.tag-digest` come from each project's plan; guarded by M-P.T14 | P predates M8a; the generic per-project plan covers every plugin | helm-specific design rows — nothing helm-specific to decide |
| D174 | README documents projects with a behaviour-change note (R1); spec §6.3–§6.5/§7.1/§14.1 amended per P §18 | R1 mitigation; P §18 | release-note file — repo has none |

### Gate

| Principle | Result |
|---|---|
| RED before GREEN; one failing scenario at a time | PASS — stubs per task; T2 carries PT-P1 because rel-per-project is exactly what fixes it; refactor tasks (M-D.T2, T3) carry before/after evidence and the type checker as RED |
| Every feature leg green at every task | PASS — LEGS on tasks touching plugin wiring (M-D.T3, M-P.T8, T10); readme_defaults cfg-gated to the default build |
| Planted violations for every new check | PASS — per task, summary below |
| Existing tests unchanged except named | PASS — named in Invariants and in M-D.T2/T3, M-P.T10, M-P.T12 with reasons; others → stop |
| Snapshots | PASS — M-D zero; M-P exactly 27 JSON (`projects` added, design-named, V §15.1 baseline); human zero (SNAPCHECK0/1) |
| stdout / JSON v1 / exit table | PASS — one-project human byte-identical; JSON additive `projects`; one exit rule; one-project config error stdout = empty report (P §5.8, named) |
| D43 fatal contract | PASS — global/env/CLI/named file fatal (D163) |
| pin-core never reads env / files | PASS — `set_project`, `absorb`, `ProjectReport` pure |
| No new external deps | PASS — property tests enumerate trees (no proptest; none in the workspace) |
| D38 / credentials D31/D37/D45 | PASS — no new resolver path; GitLab gating per project only narrows (T9); creds code diff empty (invariant) |
| No secret in output; D125 | PASS — T10 `project_config_error_never_echoes_value`; messages unchanged |
| Terminal escaping | PASS — project displays escaped (T4, T12, T13) |
| No network before all configs/routes | PASS — `prepare` before the first `run`; T10 test |
| Tests write only scratch | PASS — `.tmp` helpers; the seam avoids `/tmp` |
| README in its tasks, spec last | PASS — M-D.T4, M-P.T17, M-P.T19 |
| ≤ 50 production lines per task | PASS (one marginal) — M-P.T8 ≈ 50 (move helpers to projects.rs if over); others ≤ 45 |
| Determinism | PASS — projects sorted by display; stable row sort |

### Files to read first (implementor; not read while planning)

crates/pin-toolkit/src/{lib.rs (run_mode l.135–311, finish_report, record_file_errors, gitlab_hosts, plugin_of, error_lines, Process), walk.rs (git_root*, Input, inputs_with l.203, route, tests l.360+), config/mod.rs (Effective::fold l.206–265, Origin, Loaded l.377, load_sources l.621, global/repo layer, repo_bypassed, guard_weakened, Fatal), config/repo.rs (parse l.174, global_only), enable.rs (Plan, enable, selection, files, globs, file_glob), show.rs (render, plugin lines l.280–300), known.rs}; crates/pin-core/src/{keys.rs (Dflt, Key, get, name, rows l.330–680), plugin.rs (KindSpec, PluginMeta), run.rs (GitlabEnv l.118–295, Ctx l.735–800, Route, run l.1169), report.rs (Report, assemble, render_human, keys test ≈l.464), term.rs (escape)}; crates/pin-gitlab-ci/src/{lib.rs,policy.rs l.290–320}; crates/pin-helm/src/lib.rs; tests: crates/pin-toolkit/tests/{support/mod.rs, walk_scope.rs, run.rs, config_layers.rs, exit_codes.rs, moved_tags.rs, helm_values.rs, include_components.rs, readme_keys.rs}; README "Which files are pinned", "config show", "Global config file"; P §5, §7, §13, §17, §18.

### Type checking

`cargo check`/clippy `-D warnings` per task. Expected rejections: M-D.T3 every reader of `default_files`/`DEFAULT_FILES` (must be zero after); M-D.T2 readers of `config::DEFAULT_CONCURRENCY`; M-P.T1 every `Process { .. }` literal without `git_ceiling`; M-P.T2 `Input` literals without `project`; M-P.T4 none (Option field, `Report` built only in report.rs); M-P.T5 callers of the old loader signatures if changed.

### Testing strategy (per layer)

- Unit (pin-core): `set_project` gating/sharing; `absorb` property; project lines/serialisation. Needs nothing external.
- Unit (pin-toolkit): `defaults` equality and tables; walk project assignment (property over enumerated trees, real dirs in `.tmp`, `exists` bounded by the ceiling); `load_project`/`load_run`; `collect`/`prepare` with tmp trees.
- Integration (tests/projects.rs, new): every PT-P scenario through `execute_with` (`run_tuned`/`run_group`) with wiremock fakes (registry; GitLab for T9), explicit env maps, `--dry-run` unless writing is the point. tests/readme_defaults.rs: PT-D1.
- Snapshot: fixture snapshots — M-D none; M-P only JSON `projects`.
- Drift: readme_keys (existing) + readme_defaults (new).
- E2E/live: not applicable (no new network behaviour; live test unchanged).
- Manual: §J.

### D. Behaviour table

| # | Situation | Expected |
|---|---|---|
| B1 | `config show`, no config, empty env | the README defaults block, byte for byte |
| B2 | run in group G (loose) with repos a, b | each repo's files matched by its globs relative to its root; rows sorted by display; project lines `project a`, `project b` when both have routed files |
| B3 | a's `.pin-toolkit.toml` | applies to a's files only |
| B4 | nested repo c inside a (incl. `.git` file) | c is its own project with its own config and globs; a's file set excludes c's files |
| B5 | explicit file `../b/x` from a | b's config and globs |
| B6 | `--repo-root` from a/sub | walk a; nested c discovered with c's config |
| B7 | b's config invalid (or forbidden key) | stderr `pin-toolkit: b/.pin-toolkit.toml: <message naming the key>` once; no b rows; others run; exit 2; JSON: the error under the first plugin's `errors`, b in `projects` with zero summary |
| B8 | global/env/CLI/`--config` file invalid | fatal: exit 2, stdout empty (today) |
| B9 | one project | human stdout identical to today; JSON + `projects: [{root: ".", …}]` |
| B10 | nested c `walk.gitignore` differs from start | not re-walked; one warning naming c and the start display |
| B11 | `.ignore` line hides c | c not discovered |
| B12 | a lists `gitlab-hosts = [H]` | a's components on H resolve; b's on H do not (as without H) |
| B13 | same notice from several projects | printed once |
| B14 | helm values in a (helm off in a's config) and b | only b's values pinned |
| B15 | exit codes | one merged report; unresolved anywhere → 1; any error → 2 |
| B16 | loose G with `.pin-toolkit.toml` | it is the loose project's repo file (`repo_file: ".pin-toolkit.toml"`); a key it may not set is that project's error |

### E. Scenario coverage

| Scenario | Check (task) |
|---|---|
| PT-D1 | readme_defaults.rs `readme_defaults_block_equals_config_show` (M-D.T4) |
| PT-P1 | projects.rs `group_folder_matches_globs_per_repo` (M-P.T2) |
| PT-P2 | `repo_config_applies_only_to_its_repo` (M-P.T8) |
| PT-P3 | `nested_repo_is_own_project` (M-P.T8); walk unit `nested_repo_rel_is_relative_to_its_root` (T2) |
| PT-P4 | walk unit `git_file_is_a_project` (T2); integration `git_file_is_a_project` (T16) |
| PT-P5 | `same_rows_from_group_and_repo` property (T16) |
| PT-P6 | `explicit_file_uses_its_project_config` (T8) |
| PT-P7 | `repo_root_discovers_nested` (T16) |
| PT-P8 | `exit_code_merges_projects` (T16) |
| PT-P9 | `project_config_error_skips_project` (T10) |
| PT-P10 | `single_project_has_no_project_lines` (T12) + human snapshots unchanged (SNAPCHECK1) |
| PT-P11 | `nested_gitignore_warns` (T13) |
| PT-P12 | `loose_project_uses_its_root_config` (T16); seam `ceiling_makes_a_loose_folder` (T1) |
| PT-P13 | `ignore_line_hides_submodule` (T16) |
| B12 | `gitlab_hosts_follow_each_project` (T9) |
| B13 | `plan_notices_once_per_run`, `config_flag_bypasses_every_project_file`, `guard_weakening_once` (T15) |
| B14 | `helm_follows_each_project_config`, `helm_tag_digest_per_project`, `helm_and_gitlab_ci_union_lines` (T14) |
| §5.6 JSON | `json_projects_entries`, `json_projects_always_present`, `config_error_project_is_reported` (T12) |

### Properties

- P1 (T2): ∀ enumerated tree T, ∀ walked f: `f.project` = innermost ancestor of f (inside T) with a `.git` entry, else the base; `f.rel` = `relative(f.project, f.path)`; `f.path.starts_with(f.project)`. Expectation derived from the tree definition, not from the walker.
- P2 (T4): ∀ row set R, ∀ partition of R's files into ≤ 3 parts: `fold(absorb, parts.map(assemble)) == assemble(sort_stable_by_file(R))`.
- P3 (T12): Σ projects[i].summary = top-level summary (when no project has a config error, the projects partition the rows).
- P4 (T16, PG1): ∀ tree variant: rows(a from G) with `a/` stripped = rows(run in G/a with `--repo-root`).
- P5 (M-D.T1): ∀ (name, view) ∈ §F.1 table: `keys::get(name).default` ≅ view; ∀ i: `PLUGINS[i].id = KNOWN[i].id`.

### F. Snippets

**F.1 defaults.rs (M-D.T1)**
```rust
//! Every default the toolkit applies (P §7; owner round 2: one module,
//! switching a default is a one-line change). Registry keys keep their
//! value in their `pin_core::keys` row (K D100, PD65); this module holds
//! typed views equal to those rows and the data that is not one key.
use crate::config::Verbosity;
use pin_core::keys;

pub const JSON: bool = false;                                   // keys row `json`
pub const GITIGNORE: bool = true;                               // `walk.gitignore`
pub const CONCURRENCY: usize = keys::DEFAULT_CONCURRENCY as usize;
pub const VERBOSITY: Verbosity = Verbosity::Default;            // `verbosity`
pub const GITLAB_HOST: &str = keys::DEFAULT_GITLAB_HOST;        // `gitlab-host`
pub const HELM_VALUES_TAG_DIGEST: bool = true;                  // `plugins.helm.values.tag-digest` (O2)

/// One plugin's defaults (P §7.1; later fields land with their milestone).
pub struct PluginDefaults {
    pub id: &'static str,
    pub run: bool,
    /// Globs matched against the path relative to the project root.
    pub files: &'static [&'static str],
}

/// In `known::KNOWN` order (test).
pub const PLUGINS: [PluginDefaults; 3] = [
    PluginDefaults { id: "gitlab-ci", run: true,
        files: &[".gitlab-ci.yml", "**/*.gitlab-ci.yml", ".gitlab/ci/**/*.yml"] },
    PluginDefaults { id: "helm", run: true,            // D134
        files: &["**/values.yaml", "**/values.yml", "**/values[-.]*.yaml", "**/values[-.]*.yml"] },
    PluginDefaults { id: "github-actions", run: true, files: &[] },
];

/// The defaults of known plugin `id`; panics on any other id (a bug).
pub fn plugin(id: &str) -> &'static PluginDefaults {
    PLUGINS.iter().find(|p| p.id == id)
        .unwrap_or_else(|| panic!("no defaults for plugin {id}"))
}
```
`views_equal_registry` table: `(name::JSON, Dflt::Bool(JSON))`, `(name::WALK_GITIGNORE, Dflt::Bool(GITIGNORE))`, `(name::CONCURRENCY, Dflt::Int(CONCURRENCY as u64))`, `(name::GITLAB_HOST, Dflt::Str(GITLAB_HOST))`, `(name::HELM_VALUES_TAG_DIGEST, Dflt::Bool(HELM_VALUES_TAG_DIGEST))`, `(name::VERBOSITY, Dflt::Str("default"))` with `"default"` = the text show.rs prints for `VERBOSITY` (use the same mapping function; add a tiny `Verbosity::as_str` if none exists — counts toward T1). If `Dflt` lacks `PartialEq`/`Debug`, compare with `matches!`.

**F.2 git_root_below (M-P.T1)**
```rust
/// The innermost of `dir` and its ancestors holding a `.git` entry (any
/// type, P §5.1 / PD1), never testing `ceiling` or above it (D162).
pub fn git_root_below(dir: &Path, ceiling: Option<&Path>, exists: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    dir.ancestors()
        .take_while(|d| ceiling.is_none_or(|c| d.starts_with(c) && *d != c))
        .find(|d| exists(&d.join(".git")))
        .map(Path::to_path_buf)
}
```

**F.3 per-file project in inputs_with (M-P.T2)**
```rust
let cwd_loose = git_root_below(&cwd, ceiling, &exists).is_none();
let mut memo: HashMap<PathBuf, Option<PathBuf>> = HashMap::new();
let mut project_of = |path: &Path, loose: &Path| -> PathBuf {
    let dir = path.parent().unwrap_or(path).to_path_buf();
    let found = memo.entry(dir.clone())
        .or_insert_with(|| git_root_below(&dir, ceiling, &exists)).clone();
    found.unwrap_or_else(|| if cwd_loose && path.starts_with(&cwd) { cwd.clone() } else { loose.to_path_buf() })
};
// walked from base B: project = project_of(&path, B); explicit file: project_of(&path, parent)
// rel = rel_to(&project, &path)
```
(Two closures borrowing `memo` mutably cannot coexist — make `project_of` a small fn taking `&mut memo`.)

**F.4 Ctx::set_project (M-P.T3)**
```rust
/// One project's policy and resolvable GitLab hosts (P §5.9). The memo,
/// TLS, OCI and GitLab clients stay the run's (PD6, R5: memo keys hold no policy).
pub fn set_project(&mut self, update: UpdatePolicy, moved: MovedPolicy, hosts: &BTreeSet<String>) {
    self.update = update;
    self.moved = moved;
    self.project_hosts = Some(hosts.iter().map(|h| normalise_host(h)).collect());
}
pub fn gitlab_enabled(&self, host: &str) -> bool {
    match &self.project_hosts {
        None => self.env.gitlab.enabled(host),
        Some(set) => {
            let h = normalise_host(host);
            h == self.env.gitlab.primary || set.contains(&h)
        }
    }
}
```

**F.5 report (M-P.T4)**
```rust
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProjectReport {
    pub root: String,              // display, relative to cwd (P §5.5)
    pub group_files: Vec<String>,  // empty until M-G
    pub repo_file: Option<String>, // `null` when none
    pub summary: Summary,
}
// in Report, after follow_ups:
#[serde(skip_serializing_if = "Option::is_none")]
pub projects: Option<Vec<ProjectReport>>,

pub fn absorb(&mut self, other: Report) {
    self.results.extend(other.results);
    self.results.sort_by(|a, b| a.file.cmp(&b.file)); // stable: a file's rows keep their order
    self.ran.extend(other.ran);
    for (id, p) in other.plugins {
        self.plugins.entry(id).or_default().errors.extend(p.errors);
    }
    self.summary = Summary::default();
    self.follow_ups.clear();
    for p in self.plugins.values_mut() { p.summary = Summary::default(); }
    for r in &self.results {
        self.summary.count(r.status);
        self.plugins.entry(r.plugin.to_string()).or_default().summary.count(r.status);
        if let Some(f) = &r.follow_up && !self.follow_ups.contains(f) { self.follow_ups.push(f.clone()); }
    }
}
// render_human, after the per-plugin lines:
if let Some(ps) = &self.projects && ps.len() > 1 {
    for p in ps { out.push_str(&format!("project {}: {}", escape(&p.root), summary_line(&p.summary))); }
}
```

**F.6 config split (M-P.T5)**
```rust
pub struct RunConfig {
    global: Option<Layer>, pub global_file: Option<String>,
    named: Option<(String, Layer)>,          // --config / PIN_TOOLKIT_CONFIG, parsed once
    env: Layer, cli: Layer,
    pub env_primary: bool, pub ignored_gitlab_host: Option<String>,
}
pub fn load_run(p: &Process, cli: &Cli) -> Result<RunConfig, Fatal>;
impl RunConfig { pub fn eff(&self) -> Effective; /* fold [global?, env, cli] */ }
pub fn load_project(p: &Process, run: &RunConfig, root: &Path, cli: &Cli) -> Result<Loaded, ErrorEntry>;
pub fn load_sources(p: &Process, root: &Path, cli: &Cli) -> Result<Loaded, Fatal> {
    let run = load_run(p, cli)?;
    load_project(p, &run, root, cli).map_err(|e| Fatal(format!("{}: {}", e.file, e.message)))
}
```
Keep the existing `Loaded.layers` order (global, repo, env, CLI) so `guard_weakened`/`origin` stay correct.

**F.7 projects.rs (M-P.T6/T7)**
```rust
pub struct Project {
    pub root: PathBuf,
    pub display: String,                     // walk::shown(cwd, root)
    pub inputs: Vec<Input>,
    pub loaded: Result<Loaded, ErrorEntry>,
}
impl Project {
    /// No inputs yet; `display` = `walk::shown(cwd, &root)`.
    pub fn new(cwd: &Path, root: PathBuf, loaded: Result<Loaded, ErrorEntry>) -> Self;
}
pub fn collect(p: &Process, cli: &Cli, run: &RunConfig, start: Project, inputs: Vec<Input>) -> Vec<Project>;
pub struct Prepared<'a> { pub project: &'a Project, pub plan: Option<Plan>, pub routed: Routed }
pub struct Preparation<'a> { pub prepared: Vec<Prepared<'a>>, pub config_errors: Vec<ErrorEntry> } // T10
pub fn prepare<'a>(projects: &'a [Project], mode: &Mode, forced: Option<&'static str>)
    -> Result<Preparation<'a>, Fatal>;
pub fn union_ids(prepared: &[Prepared]) -> Vec<&'static str>; // compiled() order, deduped
```

**F.8 run loop (M-P.T8)**
```rust
let run = config::load_run(p, cli)?;
let run_eff = run.eff();
let start_root = walk::git_root_below(&p.cwd, p.git_ceiling.as_deref(), |x| x.exists())
    .unwrap_or_else(|| p.cwd.clone());
let start = Project::new(&p.cwd, start_root.clone(), config::load_project(p, &run, &start_root, cli));
let gitignore = start.loaded.as_ref().map_or(run_eff.gitignore, |l| l.eff.gitignore);
// … from_vars, warnings, host_cas, run plan (fatal checks) as today, from run_eff …
let found = walk::inputs_in(&p.cwd, &start_root, cli.paths(), WalkOpts { from_root, gitignore }, p.git_ceiling.as_deref());
let projects = projects::collect(p, cli, &run, start, found.files);
let prep = projects::prepare(&projects, &mode, forced)?;      // all routes before any network
renv.gitlab.hosts.extend(/* ∪ gitlab_hosts(eff_p), normalised */);   // T9
tune(&mut renv);
let mut ctx = Ctx::new(run_eff.update.clone(), now_unix(), renv).with_moved(compile(&run_eff.moved)?);
let mut merged = Report::assemble(vec![], &[], vec![]);
for pr in &prep.prepared {
    let Some(plan) = &pr.plan else { continue };
    let eff = &pr.project.loaded.as_ref().expect("prepared").eff;
    ctx.set_project(eff.update.clone(), compile(&eff.moved)?, &gitlab_hosts(eff));
    let routes = /* pr.routed.routes → Route via plugin_of(plan, id) */;
    let r = run(&routes, &ctx, options).await;
    summaries.push((pr.project, r.summary.clone()));                   // T12
    merged.absorb(r);
}
```

### G. Test data

- G.1 (T2 property): trees over dirs `{., a, a/s, a/s/t, b, b/u}` (depth ≤ 3); each dir gets a `.gitlab-ci.yml` and an `x.txt`; `.git` placement enumerated over all subsets of `{a, a/s, a/s/t, b}` (16 trees) × `.git` kind {dir, file} for `a/s` (17 total distinct); bases `.` and `a`. Expected project computed from the subset by "longest prefix in the subset", independent of the code.
- G.2 (integration trees, all under `support::group` G unless "repo"): P1 `a/.git/`, `a/.gitlab/ci/x.yml`, `b/.git/`, `b/.gitlab-ci.yml` (both `image: alpine:3.20\n`); P2 = P1 + `a/.pin-toolkit.toml` `version = 1\n[plugins.gitlab-ci]\nignore = ["alpine*"]\n` → only `b/.gitlab-ci.yml:1`; P3 repo a with `.gitlab-ci.yml`, `vendor/c/.git/`, `vendor/c/.gitlab-ci.yml`, `vendor/c/.pin-toolkit.toml` `version = 1\n[plugins.gitlab-ci]\nrun = false\n` → only `.gitlab-ci.yml:1` (cwd a); P6 G with a (`.git`, no config, `.gitlab-ci.yml`) and b (`.git`, `.gitlab-ci.yml`, `.pin-toolkit.toml` with `ignore = ["alpine*"]`), cwd a, argv `--dry-run ../b/.gitlab-ci.yml` → no row (summary all zero, exit 0); P9 = P1 + `b/.pin-toolkit.toml` `version = 1\njson = true\n`; P11 G with `c/.git/`, `c/.gitlab-ci.yml`, `c/.gitignore` `ignored.gitlab-ci.yml\n`, `c/ignored.gitlab-ci.yml`, `c/.pin-toolkit.toml` `version = 1\n[walk]\ngitignore = false\n`.
- G.3 (T4 property): rows over files `{a/x, a/y, b/z}` with 1–2 rows each (two rows of one file in line order), statuses mixed, follow-ups on some rows, errors on plugin `p`; every partition of the 3 files into ≤ 3 ordered parts (13).
- G.4 (T16 PT-P5 variants): (i) P1; (ii) P1 + `a/sub/.gitlab-ci.yml`; (iii) P1 + nested `a/vendor/c/.git` with `c/.gitlab-ci.yml`; (iv) (iii) + `a/.pin-toolkit.toml` `files = ["**/*.yml"]`.
- Images: `alpine:3.20` with the existing fake-registry digest helpers (see tests/walk_scope.rs/run.rs `start_fakes`/`tune`).

### H. Security/correctness checklist (M-P.T11; evidence each)

1. Credentials: creds/net diff empty (invariant); `GITLAB_TOKEN` primary-only and `gitlab-host` global-only (repo parser rejects it in any project file: test exists `repo_hosts_exits_2`-style); `CI_JOB_TOKEN` only to `CI_SERVER_HOST`; bound tokens only from the global `[hosts]`.
2. Host gating: every `gitlab_resolve`/`gitlab_tags`/`gitlab_releases` call site in pin-gitlab-ci is reached only after `ctx.gitlab_enabled(host)` for that project (grep evidence); a project's `gitlab-hosts` cannot enable a host for another project (T9 test); the union only builds anonymous clients (no credential added by a repo file).
3. A nested/vendored repo's config affects only its own files; it cannot set global-only keys (parser), cannot change discovery (`walk.gitignore` not applied, PD4 warning), cannot change run-level settings (D164).
4. Config errors: messages name file and key, never a value (T10 `…never_echoes_value`, stdout JSON included); printed escaped; each file once.
5. Fatal contract: global/env/CLI/named file errors still fatal with stdout empty (T10 second half; config_layers tests unchanged).
6. No network before all configs are loaded and routes built (T10 `no_request_before_all_projects_prepared`).
7. Escaping: project displays in human lines and warnings (T12/T13).
8. The seam: `git_ceiling` unreachable from argv/env; `from_os` sets `None` (grep).
9. Discovery: `.git` of any type counts; walker settings unchanged (`hidden(false)`, `.git` filtered, no symlink following); `.ignore` still hides nested repos (PT-P13).
10. Memo keys policy-free (R5): `Memos` key types listed with evidence.
11. Determinism: projects sorted by display, rows stable-sorted; no HashMap iteration order reaches output.

### I. Interactions

- Snapshots changed by M-P.T12 (27, `projects` only): all 25 `crates/pin-toolkit/tests/snapshots/fixture_snapshots__*__json.snap` and `helm_values__maps__pin__json.snap`, `helm_values__strings__pin__json.snap`; exact list = `ls crates/pin-toolkit/tests/snapshots/*__json.snap` (27 at BASE). The 25 human and 2 helm human snapshots, and every pin-gitlab-ci/pin-helm snapshot, stay unchanged.
- M-C builds on `Ctx::set_project` (adds `Policy`/`Trust` per project), `PIN`/`MOVED_*`/`RULES` in `defaults.rs`, removes `default_on` and the `Default` impls; M-O adds JSON `warnings` (the gitignore warning becomes class `config`) and the summary; M-G fills `group_files` and turns a loose root's file into a group layer (PD46); V's `ProjectFiles` reads `Project.inputs`.
- `config show [PATH]` stays deferred (PD14): `config show` shows the cwd project.
- `pin-ci` alias and plugin subcommands use the same per-project path (`Mode::Plugin`).

### Planted violations (summary; tick in the commit body when the red was seen)

- [ ] M-D.T1 (a) GITIGNORE=false (b) PLUGINS order (c) unknown id
- [ ] M-D.T2 (a) GITIGNORE=false (b) helm run=false (c) tag-digest false
- [ ] M-D.T3 dropped gitlab-ci glob
- [ ] M-D.T4 (a) CONCURRENCY=5 (b) marker renamed
- [ ] M-P.T1 (a) ceiling ignored (b) from_os Some
- [ ] M-P.T2 (a) rel vs base (b) outermost root (c) `.git` is_dir
- [ ] M-P.T3 (a) hosts ignored (b) client reset
- [ ] M-P.T4 (a) lines with 1 project (b) unstable sort (c) follow-ups stale
- [ ] M-P.T5 (a) prefix kept (b) named lazily per project
- [ ] M-P.T6 (a) shared Loaded (b) sort by path
- [ ] M-P.T7 first plan for all
- [ ] M-P.T8 (a) start policy for all (b) outermost (c) explicit → start
- [ ] M-P.T9 (a) no union (b) union gating
- [ ] M-P.T10 (a) Fatal (b) duplicate error
- [ ] M-P.T12 (a) all collected reported (b) whole-run summary
- [ ] M-P.T13 (a) no warning (b) start warned
- [ ] M-P.T14 (a) start selection (b) default tag-digest
- [ ] M-P.T15 (a) no dedup (b) start only
- [ ] M-P.T16 (a)–(f)

### J. Coverage gap (run by hand)

The automated run fakes `.git` (empty dirs/files) and the network. By hand, before T19: (1) in a real group folder (e.g. the df1 group checkout) run `pin-toolkit --dry-run --json` in the folder and inside two of its repos; compare rows per repo (PG1) and inspect `projects`; (2) a repo with a real `git submodule add` (`.git` file → superproject `.git/modules`) and one `git worktree add` checkout: both are projects; `.ignore` hides the submodule; (3) a symlinked `.git`; (4) timing on the largest available group folder (per-directory memo keeps `.git` stats ≈ one per directory). Record results in the final review notes.

### K. Risks

- R1 (P): group-folder runs change a lot (many more files claimed) — intended; README behaviour note; PT-P5.
- R2 (P): vendored clones/submodules become projects with their own config — escape hatches documented (`.ignore`, `run = false`); D166 keeps runs quiet when they hold no claimed files.
- R5 (P): shared memo with per-project policy — memo keys hold no policy (T3 evidence; reviewer item 10).
- R6: run_mode restructure changes stderr order or a fatal path — mitigated by the unchanged existing suites (config_layers, cli, exit_codes, credentials, debug, tls) and the T10 named list; any other red → stop.
- R7: loose-root edge (same file walked from a loose explicit dir and named explicitly from a subdir) — dedup keeps the longer `rel` with its project (deterministic); documented in D161.
- R8: M-P.T8 size — move helpers into projects.rs; split T8 via amend_plan if > 55 lines.

### L. Open for main (with recommendation)

1. **Which projects are reported** (JSON `projects`, human per-project lines, the "more than one project" count; P §5.6 does not define it). Recommendation: projects with ≥ 1 routed file or a config error (D166) — keeps one-repo runs with nested clones byte-identical and `--check ../other` unchanged; alternative: every collected project (start project + every project owning any walked file) — a group of 30 repos prints 30 lines, `tests/run.rs explicit_dir_outside_the_git_root` changes.
2. **walk.gitignore with explicit directories** (P §5.3 says "the project containing the walk base"). Recommendation: one start project per run = the cwd's project; its value walks every base, and a differing project (also an explicit dir's) gets the PD4 warning (D165) — same single value as today, no per-base bookkeeping; alternative: per-base value (an explicit `../other` walks with other's own setting, no warning).
3. **`--config F`/`PIN_TOOLKIT_CONFIG` errors** (PD12 makes F every project's repo layer; P §5.8 makes repo-file errors per-project). Recommendation: stay fatal, as today (D163) — the file is a CLI/env argument and would fail every project identically; alternative: per-project error once, run continues with no rows at all (exit 2, empty report).
4. **Which plugin's `errors` hold a project config error in JSON** (P §5.8: "JSON as today's per-file errors"). Recommendation: the first enabled plugin of the run, like walk errors (D168); alternative: a new top-level `config_errors` array (schema addition beyond P).
