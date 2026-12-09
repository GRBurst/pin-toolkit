# Plan: mg-group-config
<!-- task-router plan v1. Edit only checkboxes; change the plan with amend_plan. -->

Request: Plan milestone M-G (group config): row 6 of V §15.1 (`docs/superpowers/specs/2026-11-12-variable-resolution-design.md` ~l.2679) and P §6 with everything it references (`docs/superpowers/specs/2026-11-12-projects-policy-design.md`: §6.1–§6.6, §11.6 rows, §13.1–§13.5, PD8–PD12, PD15, PD32–PD34, PD40, PD44–PD46, PD64, PD65, PD67, PD68, §17 M-G notes, §18): `trusted-groups`, the CI rule, `group-config-in-ci`, list replacement, the owner check; trust keys from the group layer (P §11.6); the global config in CI only when named (PD44, `--global-config`); a loose project's root file in a trusted folder as the group layer (PD46); `pin.own` from the group layer; refusing `[repo-remote-reads]` in group files; PT-C26's trusted-group and loose variants; the group half of PT-C21 (deferred by V1d-3, D411); the M-R group-file variants (D263); PT-G1–PT-G16. Main spec `docs/superpowers/specs/2026-11-09-pin-toolkit-design.md`: decisions up to D440 and every §14.1 carry-over naming M-G. Decisions D514–D534.

Main's brief (2026-12, spawn of the planner):
- Owner principles (`.superpowers/sdd/2026-11-12-variables/notes.md`, all rounds): group configs are ignored in CI by default; locally only `trusted-groups` from the global config apply; CI needs an explicit opt-in with a docs warning; a repository overrides the group, lists included; every leak-capable option has an allow-list; strict by default, a global flag plus a narrower override (round 9).
- V1e-1a (branch `v1e1`, D501–D513, keys `api-includes`, `send-followed-text`, `plugins.<id>.follow`) is implemented in parallel. **M-G merges after V1e-1a**: implementation starts on a base that contains it (T0); §B.4 names the files both branches touch.
- Format and process as `docs/plans/v1d3-resolve-anyway.md`. Router `check:` lines are grep-only. ≤ ~45 tasks (this plan: 40).

Branch and review status:
- Branch `mg` in `/home/pallon/projects/pin-ci-images/.worktrees/mg`, planned from `main` at `38fcca50`. T0 rebases the plan commit(s) onto the commit that carries V1e-1a (`main` after its merge, else the approved `v1e1` tip) and records it as `BG`. Until T0 the line numbers of §A.2 are those of `38fcca50`.
- Review files: `/home/pallon/projects/pin-ci-images/.superpowers/sdd/<date>-mg/` (not committed; named at T0).

Invariants:
- Environment for every cargo command: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=<T>`. `<T>` is **private per worktree**: `/home/pallon/projects/pin-ci-images/.worktrees/.target-mg` (serial work) and `.worktrees/.target-mg-<lane>` (lane `<lane>`); never shared. The orchestrator deletes a lane's target directory at its join and `.target-mg` after T39. Nix: `export XDG_CACHE_HOME=/home/pallon/projects/pin-ci-images/.tmp/nixcache`.
- Base commit, named, never a `merge-base` (D343): `BG` (T0). Gates run after `git add -N crates docs`, so new files appear in `git diff`.
- `TT <f>` filters match test **function** paths, not file names; where a task's change reaches tests it does not name, its `verify:` runs GATE.
- Two commands per task. `check:` is grep-only (the router's check env has no cargo); every grep uses a prefix ≤ 100 columns that survives rustfmt. `verify:` is what the implementer runs before the commit, quoted in the commit body; targeted per task; the full gate runs at each lane's last task, at every join and in the acceptance sweep. Abbreviations:
  - V_CORE, V_HELM, V_TK, LEGS, BUILDS, DRIFT, GATE (`bash scripts/gate.sh`), NIX (`bash scripts/nix-check.sh`): verbatim as in `docs/plans/v1b-pipeline-merge.md` §Invariants.
  - TC `<f>` = `cargo test -p pin-core --all-features -- <f> && cargo clippy -p pin-core --all-targets --all-features -- -D warnings`.
  - TT `<f>` = `INSTA_UPDATE=no cargo test -p pin-toolkit -- <f> && cargo clippy -p pin-toolkit --all-targets -- -D warnings`.
  - SNAP0: `test -z "$(git diff --no-renames --name-only "$BG" -- '*.snap')" && test -z "$(find crates -name '*.snap.new' -not -path '*/target/*')"`. **No task changes a snapshot** (the drift snapshots hold `group none` notes; no drift fixture has a group folder or `CI=true`). A red snapshot means: stop and report.
  - DRIFT0: `git diff --quiet "$BG" -- crates/pin-toolkit/tests/drift.rs`.
  - CARGO0: `git diff --quiet "$BG" -- Cargo.lock '*Cargo.toml'` (`rustix` with `fs` is already a unix dependency of pin-toolkit; properties are brute force, no `proptest`, D533).
  - SPEC0: `git diff --quiet "$BG" -- docs/superpowers` (until T38).
  - OPT0 = `SNAP0 && DRIFT0 && CARGO0` (every `verify:` ends with it).
- One commit per task: `git -c commit.gpgsign=false commit`, message `MG.Tn: <summary>`.
- Lanes: Lane 0 runs serially first. A **Fork** opens ≤ 6 lane worktrees (`.worktrees/mg-<lane>`, branches of the same names) from `mg`; each lane owns its files exclusively (§B.3) and ends with its full gate. A **Join** merges the lanes, runs GATE and DRIFT, removes the lane worktrees, branches and target directories. ≤ 7 tasks per lane, ≤ 6 tasks per implementer (150-request cap).
- RED first: every task writes its tests first and sees them fail against a `todo!()`-free stub (typed wrong value), then implements. Guard tests (green at RED) are named `guard` in their task. The commit body carries `red seen: <test>: <failure>` and, per planted violation, `planted: <what> -> <test> red seen` naming the test that actually went red. A refactor task carries before/after evidence instead.
- Existing tests are preserved. The permitted changes are listed per task (T1 key table/schemas/`resolve_anyway_keys_registered`, T3 `env_names_are_the_known_set`/defaults block, T4 refusal texts, T9 `config show` meta lines, T14 CI tests that relied on the default global file, T19 `ProjectEnv` literals). Any other change to an existing expectation: stop and report.
- Tests write only under `$CARGO_MANIFEST_DIR/.tmp/`; nothing writes to `/tmp`. Integration tests set `HOME` (and `XDG_CONFIG_HOME`) to a scratch folder **in the `Process` env map** and set `CI` explicitly (`""` outside CI); group discovery reads `HOME` from `Process::env`, never from the test process.
- Layering: pin-core gains vocabulary only (`Layers::GROUP`, `Merge::Nearest*`, `ProjectEnv.group_dirs`, `PrimarySource`); discovery, owner check, PD44 and messages stay in pin-toolkit `config/`.
- Build-up allowance (D337): an item unused outside tests until a later task carries `#[cfg_attr(not(test), allow(dead_code))] // build-up: MG.Tn`. T36 checks none is left.
- Size: ≤ 50 production lines per task (tests not counted), measured after rustfmt; over 50 → split (letter suffix) before the commit.
- Fix diffs: every review fix task is followed by a spot check of its diff by a fresh read-only subagent.

## M-G: group config, PD44, PD46 (≈ 830 production lines, ≈ 2100 test lines; 40 tasks, 21 with production code) (branch: mg; depends: V1e-1a at BG, M-O)

Acceptance:
- PT-G1–PT-G16, PG1, the §13.3 chain property, PT-C21 (group half), PT-C20/C22/C23/C24 group variants, PT-C26 trusted-group and loose variants — each by the check named in §E; every §E plant seen red.
- §14.1 carry-overs closed: M-P N1 (non-regular/FIFO bypass), `owner_of` reuse, M-C L9 (trust keys from the default global in CI), M-O group notes without producer, V1d-3 PT-C21 group half, D263 items, main spec l.1120 PD44 note.
- SNAP0, DRIFT0, CARGO0 at every commit; GATE, NIX, DRIFT, LEGS, BUILDS green at T36; no build-up marker left.

### Lane 0 — base, vocabulary, scaffold (serial)

- [ ] MG.T0: Base and inventory (no code; D534). Precondition: V1e-1a merged into `main` or its final `v1e1` tip approved by main — else stop and report. `git rebase --onto <V> 38fcca50 mg` (moves only the plan commits); record `BG = <sha>` and the review directory in this header; run §A.3 at `BG` and correct §A.2's line numbers in place; confirm the V1e-1a rows (`api-includes`, `send-followed-text`, `plugins.<id>.follow`) and record `N_E` = the count in `env_names_are_the_known_set`. A missing piece → stop and report. Size 0.
  files: docs/plans/mg-group-config.md · verify: §A.3 grep list, every line found · check: `grep -q 'BG = [0-9a-f]\{7\}' docs/plans/mg-group-config.md` · depends: —
- [ ] MG.T1: Registry vocabulary: the group layer and nearest-wins lists (D514, D515, D525, D526; §F.1). pin-core `keys.rs`: `Layers::GROUP` (bit 16); the shared consts holding `REPO` (`R`, `REC`, `GREC`, `RE`, `RC`, and any other) also hold `GROUP` (doc: "a `.pin-toolkit.toml`: repository and group files"); rows `trusted-registries` → `G|GROUP|E|C`, `trust-gitlab-registry` → `G|GROUP|E`; `Merge::Nearest` and `Merge::NearestDedup`; rows `trusted-registries` and `plugins.<id>.ignore` → `Nearest`, `plugins.gitlab-ci.image-paths` → `NearestDedup` (`pin.rules` stays `Concat`, P §6.2). `config/schema.rs`: x-pin-layers pair `(GROUP, "group")` between global and repo; x-pin-merge names `"nearest"`, `"nearest+dedup"`; `Scope::Repo` selects keys with `REPO` or `GROUP` (D525); regenerate `crates/pin-toolkit/schemas/{repo,global}.schema.json`. `config/mod.rs`: exhaustive `match`es on `Merge` (tests' `colls()`/`rows_for`/`fold2` helpers) treat `Nearest*` like today's `Concat*` (no behaviour change yet). README key table: legend `F group file`, letters in order `G F R E C`, merge column; `tests/readme_keys.rs` `layers()` gains `F`, `merge()` the two names. RED (`keys.rs` tests): `group_iff_repo_or_trust` (∀ k ∈ KEYS: GROUP(k) ⇔ REPO(k) ∨ k ∈ {TRUSTED_REGISTRIES, TRUST_GITLAB_REGISTRY}), `nearest_rows` (the `Nearest*` rows = exactly those three names). Stub: `GROUP` defined, consts unchanged. Permitted: `resolve_anyway_keys_registered` (REPO → REPO|GROUP; D411's "until M-G"), README key table, both schemas, `merge_concat`/`merge_concat_dedup` membership (if one asserts a non-empty key set, it is retargeted to `Nearest*`'s env/CLI half — name it). Guards: `readme_key_table_matches_registry`, `defaults_match_registry`, `key_names`. Planted: drop `GROUP` from `RC` → `group_iff_repo_or_trust` red. Size ≈ 30.
  files: crates/pin-core/src/keys.rs, crates/pin-toolkit/src/config/schema.rs, crates/pin-toolkit/src/config/mod.rs (match arms only), crates/pin-toolkit/schemas/{repo,global}.schema.json, README.md (key table), crates/pin-toolkit/tests/readme_keys.rs · verify: TC group_iff && TC nearest_rows && TT readme_ && TT schema && OPT0 · check: `grep -q 'fn group_iff_repo_or_trust' crates/pin-core/src/keys.rs && grep -q 'NearestDedup' crates/pin-core/src/keys.rs && grep -q '"group"' crates/pin-toolkit/src/config/schema.rs` · depends: T0
- [ ] MG.T2: Toolkit scaffold (D516–D523; §F.2–§F.6). `config/mod.rs`: `Origin::Group` (Display `group`), `RANK_GROUP` with ranks `0,1,2,3,4` = Default, Group, Repo, Env, Cli (D517), `Origin::is_file()`; `Layer` gains `trusted_groups: Option<Vec<String>>`, `group_config_in_ci: Option<bool>`, `trusted_registries_set: bool`; `PluginLayer` gains `ignore_set`, `image_paths_set`; `Effective` gains `trusted_groups: Vec<String>`, `group_config_in_ci: bool` (merged `over`); `GlobalSource` (§F.2); `RunConfig` gains `source: GlobalSource`, `trusted_groups: Vec<PathBuf>`, `ci: bool`; `Loaded` gains `global: GlobalSource`, `group_files: Vec<String>`, `group_dirs: Vec<PathBuf>`, `group_skips: Vec<GroupSkip>`, `gated: Option<usize>` — all filled with today's values (`gated` = the repo layer's index when a root file is read and not named). New files `config/group.rs` (types of §F.4; `chain` returns `Chain::default()`, `resolve_trusted` returns `Ok(Vec::new())`, `is_group_dir` returns `false`, `FsProbe` stub) and `config/owner.rs` (types of §F.6; `verdict` returns `Read`, `open_config` = `std::fs::File::open` mapped to `Opened`); `mod group; mod owner;`. Every exhaustive `match` on `Origin` (show.rs, gate.rs, lib.rs) gets a `Group` arm labelled `group`. Test support (`tests/support/mod.rs`): `home_tree(name) -> (Scratch, PathBuf)` (scratch with `home/`), `global_toml(home, text) -> PathBuf` (writes `home/.config/pin-toolkit/config.toml`), `home_env(home, ci: &str) -> Vec<(String, String)>` (`HOME`, `XDG_CONFIG_HOME`, `CI`); new files `tests/group_config.rs`, `tests/group_config_ci.rs` (`mod support;`, module doc). Support is frozen after this task. RED: none (scaffold); guard: GATE unchanged. Size ≈ 50 (split T2a types / T2b modules+support at measurement).
  files: crates/pin-toolkit/src/config/{mod.rs,group.rs,owner.rs}, crates/pin-toolkit/src/{show.rs,gate.rs,lib.rs} (Group arms only), crates/pin-toolkit/tests/support/mod.rs, crates/pin-toolkit/tests/{group_config.rs,group_config_ci.rs} · verify: GATE && OPT0 · check: `grep -q 'Group,' crates/pin-toolkit/src/config/mod.rs && grep -q 'pub enum GlobalSource' crates/pin-toolkit/src/config/mod.rs && grep -q 'pub fn chain' crates/pin-toolkit/src/config/group.rs && grep -q 'pub fn open_config' crates/pin-toolkit/src/config/owner.rs && grep -q 'pub fn home_env' crates/pin-toolkit/tests/support/mod.rs` · depends: T1
- [ ] MG.T3: Rows `trusted-groups`, `group-config-in-ci`, `config.group-files`; the global-file exceptions; HM options (D522; P §11.6, PD64; §F.1). `keys.rs`: `name::TRUSTED_GROUPS` (Layers `G`, string list, default `[]`, `Class::Trust`, `Merge::Replace`), `name::GROUP_CONFIG_IN_CI` (`G|E|C`, bool, default `false`, `Class::Trust`, `Merge::Last`, env `PIN_TOOLKIT_GROUP_CONFIG_IN_CI`, flags `--group-config-in-ci`/`--no-group-config-in-ci`), `name::CONFIG_GROUP_FILES` (meta, mirroring `CONFIG_GLOBAL_FILE`: `Layers::NONE`, `Show::Comment`, `Merge::Never`, `Dflt::Doc("[]")`); `CONFIG_GLOBAL_FILE` gains its PD64 exception rows (`FLAG_EXCEPTIONS` → `--global-config`, `ENV_EXCEPTIONS` → `PIN_TOOLKIT_GLOBAL_CONFIG`) mirroring `CONFIG_REPO_FILE`; `pub const GLOBAL_CONFIG_IN_CI: bool = false;` (re-exported by `defaults.rs`). `show.rs`: the two value lines after `summary` (P §11.6 order, values from `Effective`). README key table rows and defaults block; `nix/hm-module.nix`: `trusted-groups = nullOpt (lib.types.listOf lib.types.nonEmptyStr)`, `group-config-in-ci = nullOpt lib.types.bool` next to `trust-gitlab-registry`; regenerate `schemas/global.schema.json`. RED (`keys.rs`): `group_keys_registered` (layers, defaults, env and flag names above; `GLOBAL_CONFIG_IN_CI == false`). Permitted: `env_names_are_the_known_set` (`N_E + 2`), README key table and defaults block, `global.schema.json`. Guards: `readme_key_table_matches_registry`, `defaults_match_registry`, `readme_defaults_block_equals_config_show`, NIX. Planted: `GROUP` on `GROUP_CONFIG_IN_CI` → `group_keys_registered` and `group_iff_repo_or_trust` red; omit the HM option → NIX red. Size ≈ 45.
  files: crates/pin-core/src/keys.rs, crates/pin-toolkit/src/defaults.rs, crates/pin-toolkit/src/show.rs (two lines), crates/pin-toolkit/schemas/global.schema.json, README.md (key table, defaults block), nix/hm-module.nix · verify: TC group_keys && TT readme_ && TT schema && NIX && OPT0 · check: `grep -q 'GROUP_CONFIG_IN_CI' crates/pin-core/src/keys.rs && grep -q 'PIN_TOOLKIT_GLOBAL_CONFIG' crates/pin-core/src/keys.rs && grep -q 'group-config-in-ci' nix/hm-module.nix` · depends: T2

**Fork A** (orchestrator): open lanes P, L, C from `mg` after T3 (§B.3). Each lane's last task runs GATE.

### Lane P — parsers (`.worktrees/mg-p`; ∥ L, C; T4–T6)

- [ ] MG.T4: Group schema and refusal classes (D524; P §6.3, PD40, PD65; §F.5). `config/repo.rs`: `pub enum FileKind { Repo, Group }`; `pub fn parse_as(kind, path, text) -> Result<Layer, Fatal>`; `parse(path, text)` = `parse_as(FileKind::Repo, …)` (callers unchanged); the refusal loop runs before the typed parse: a top-level key is allowed iff some row with that first segment has the kind's bit (`GROUP` / `REPO`); otherwise `Refusal::{Personal, Trust, GlobalOnly}` (§F.5 order and texts); `RepoFile` gains optional `trusted-registries`, `trust-gitlab-registry` (reachable only for `Group`, the loop refuses them for `Repo`); `global_only()` keeps its meaning (no `GROUP`, no `REPO`). RED (`repo.rs` tests): `group_file_refusals` (∀ first segment s of rows without `GROUP`: `version = 1\n{s} = 0\n` as `Group` → `Err` whose text ends with the class text for s and names "a group config"; exact: `hosts` → "`hosts` is a global-only key; it is not allowed in a group config", `[repo-remote-reads]` → the Personal text), `group_file_trust_keys` (`trusted-registries = ["r.example/x"]`, `trust-gitlab-registry = true` → layer fields set), `repo_file_trust_refusal` (`trusted-registries` as `Repo` → Trust text). Stub: `parse_as` ignores `kind`. Permitted (texts only): `tests/config_layers.rs` (`trust-gitlab-registry`, `repo-remote-reads` refusals, ~l.1605, l.2292), `tests/projects.rs` `loose_project_uses_its_root_config`, `tests/exit_codes.rs`, `tests/limits.rs` — only assertions on a trust key or `repo-remote-reads`. Planted: allow `Personal` keys in `Group` → `group_file_refusals` red. Size ≈ 50.
  files: crates/pin-toolkit/src/config/repo.rs, crates/pin-toolkit/tests/{config_layers.rs,projects.rs,exit_codes.rs,limits.rs} (texts only) · verify: TT group_file_ && TT repo_file_trust && GATE && OPT0 · check: `grep -q 'pub fn parse_as' crates/pin-toolkit/src/config/repo.rs && grep -q 'is a personal setting; it is not allowed in a' crates/pin-toolkit/src/config/repo.rs` · depends: T3
- [ ] MG.T5: List presence and the global group keys (D516; P §6.2, §6.1). `repo.rs`: `ignore` and `image-paths` present (`[]` included) set `PluginLayer::{ignore_set, image_paths_set}`; `trusted-registries` (group kind) sets `Layer::trusted_registries_set`; `global.rs`: `GlobalFile` gains `trusted-groups` (string list) and `group-config-in-ci` (bool) → `Layer::{trusted_groups, group_config_in_ci}`; `trusted-registries` sets `trusted_registries_set`. RED: `lists_record_presence` (repo.rs: `ignore = []` → set ∧ empty; absent → not set; same for `image-paths`), `global_group_keys` (global.rs: both keys parsed; `trusted-registries = []` → set). Stub: flags never set, keys unread. Size ≈ 30.
  files: crates/pin-toolkit/src/config/{repo.rs,global.rs} · verify: TT lists_record && TT global_group_keys && OPT0 · check: `grep -q 'ignore_set' crates/pin-toolkit/src/config/repo.rs && grep -q 'trusted_groups' crates/pin-toolkit/src/config/global.rs` · depends: T4
- [ ] MG.T6: Env and command line (D522; PD44, PD64; §F.9). `env.rs`: `PIN_TOOLKIT_GROUP_CONFIG_IN_CI` → env layer `group_config_in_ci` (the existing env-bool parser); `pub fn global_config_path(vars) -> Option<PathBuf>` (non-empty `PIN_TOOLKIT_GLOBAL_CONFIG`, as `config_path`). `cli.rs`: `--global-config FILE` (`global = true`, `global_config: Option<PathBuf>`), pair `--group-config-in-ci`/`--no-group-config-in-ci` (`overrides_with`, `pair(…)` → cli layer `group_config_in_ci`), help texts §F.9. RED: `env_group_config_in_ci` (env.rs: `true`/`0`/unset), `cli_group_flags` (cli.rs: last of the pair wins; `--global-config x` parsed). Guards: the PD64 flag/env pairing tests. Lane end: GATE. Size ≈ 30.
  files: crates/pin-toolkit/src/config/env.rs, crates/pin-toolkit/src/cli.rs · verify: TT env_group_config && TT cli_group_flags && GATE && OPT0 · check: `grep -q 'PIN_TOOLKIT_GLOBAL_CONFIG' crates/pin-toolkit/src/config/env.rs && grep -q 'group-config-in-ci' crates/pin-toolkit/src/cli.rs` · depends: T5

### Lane L — fold and show (`.worktrees/mg-l`; ∥ P, C; T7–T9)

- [ ] MG.T7: Nearest file layer replaces lists (D515, D516; P §6.2; §F.3). `config/mod.rs`: `merge_list` (§F.3); `Layer::merge` uses it for `trusted_registries` (`Nearest`); `PluginLayer::merge(&mut self, other, file: bool)` for `ignore` (`Nearest`) and `image_paths` (`NearestDedup`; `image_paths_parsed` replaced in the same branch); `file = other.origin.is_file()`; the built-in `defaults::TRUSTED_REGISTRIES` stays the prefix of the effective list (the default layer is no file layer). `origins_of` for a `Nearest*` key = the last file layer with the flag set, plus env/CLI layers that add. RED (`mod.rs` tests): `nearest_list_replaces_unit` — ∀ row with `Merge::Nearest*` (from KEYS, via the existing `colls()`/`rows_for` helpers): [file a][file b] → b; [file a][file `[]`] → []; [file a][file unset] → a; [file a][env/CLI c] → a ++ c (deduplicated for `NearestDedup`). Stub: `merge_list` always extends. Planted: extend instead of replace → red. Size ≈ 35.
  files: crates/pin-toolkit/src/config/mod.rs (merge/fold only) · verify: TT nearest_list && TT merge_ && TT fold_ && OPT0 · check: `grep -q 'fn merge_list' crates/pin-toolkit/src/config/mod.rs && grep -q 'fn nearest_list_replaces_unit' crates/pin-toolkit/src/config/mod.rs` · depends: T3
- [ ] MG.T8: Group layers in rules, scalars and anyway rows (D517; PT-C21 group half, D187, D411). `Origin::rank` → `RANK_GROUP` for `Group`; `fold_rules` keeps `(rank, pos, …)` so several group layers order outermost < innermost by position; labels `pin.rules[{i}] in group`; `weaker_than_start` names rules of `RANK_GROUP` like `RANK_REPO` (both are files a user edits). RED (`mod.rs` tests): `fold_group_layers` ([Global, Group outer, Group inner, Repo]: `pin.style` inner beats outer, Repo beats both; `[pin.resolve-anyway] other-readers` group `true`, repo `false` → off, repo absent → on; a group rule's key rank = `RANK_GROUP` and its label says `group`; inner group rule beats outer one of equal selectors). Stub: T2's rank. Planted: rank Group as `RANK_DEFAULTS` → red (label/rank). Size ≈ 25.
  files: crates/pin-toolkit/src/config/mod.rs (rank/fold_rules/weaker_than_start only) · verify: TT fold_group_layers && TT fold_ && OPT0 · check: `grep -q 'Origin::Group => RANK_GROUP' crates/pin-toolkit/src/config/mod.rs && grep -q 'fn fold_group_layers' crates/pin-toolkit/src/config/mod.rs` · depends: T7
- [ ] MG.T9: `config show` meta lines and the `group` label (D527; P §6.6, PD15, D263). `show.rs` `render_with`: `# ci = true  # CI` first when `l.ci`; `# config.global-file` per `l.global` (§F.10); `# config.group-files = [..]  # group` (or `[]  # default`) right after it; `rank_origin` includes `Group`; one `group` label for any number of group layers; module doc updated (`ignore` origins: nearest file + env/CLI). RED (`show.rs` tests): `show_group_meta` (hand-built `Loaded`: each `GlobalSource` variant's line; ci line first only when `ci`; group-files line after global-file; `style` from a group layer → `# group`; `ignore` set by group and repo → `# repo`). Permitted: `show.rs` expectations at ~l.689, ~l.1075, ~l.1268 (`config.global-file` origin label `default`/`cli`/`env`, §L L3) and every `tests/cli.rs` `config show` expectation containing `config.global-file` (gains the group-files line) — listed in the commit body from `grep -rn 'config.global-file' crates/pin-toolkit/tests crates/pin-toolkit/src/show.rs`. Guard: `readme_defaults_block_equals_config_show` (meta lines are comments). Lane end: GATE. Size ≈ 40.
  files: crates/pin-toolkit/src/show.rs, crates/pin-toolkit/tests/cli.rs (expectations only) · verify: TT show_ && GATE && OPT0 · check: `grep -q 'config.group-files' crates/pin-toolkit/src/show.rs && grep -q 'not read in CI (PD44)' crates/pin-toolkit/src/show.rs && grep -q 'fn show_group_meta' crates/pin-toolkit/src/show.rs` · depends: T8

### Lane C — chain and owner (`.worktrees/mg-c`; ∥ P, L; T10–T13)

- [ ] MG.T10: The group chain, pure (D518; P §6.1 conditions 1–4, 6; §F.4). `config/group.rs` `chain(&ChainInput, &impl Probe) -> Chain` (§F.4 algorithm). RED (`group.rs` tests): `chain_conditions` (examples: PT-G2 nesting `H/G/a` with H and H/G trusted → files outermost first; PT-G8 `Q/.git` → neither Q nor Q/sub is a group for `Q/m` or `Q/sub/n`, G above Q is; root outside home → empty; CI without named global → every file `Skip::Ci`; named, untrusted → `Skip::Untrusted`; named, trusted, no opt-in → `Skip::Ci`; `dirs` keep trusted dirs without a file), `chain_property` (brute force, §G.2: ∀ trees of depth ≤ 4 below home × git/file flags × trusted entry × ci × named × opt-in: d ∈ dirs ⇔ spec predicate 1–4 ∧ 6 computed independently; files ⊆ dirs/F in order; every file of a dir meeting 1–3 not applied is in `skipped` with D518's reason). Stub: T2's `Chain::default()`. Planted (one each, reverted): test `.git` only at d (not its ancestors) → `chain_property` red; drop the HOME bound → red; drop trusted → red; drop the CI condition → red. Size ≈ 50.
  files: crates/pin-toolkit/src/config/group.rs · verify: TT chain_ && OPT0 · check: `grep -q 'fn chain_property' crates/pin-toolkit/src/config/group.rs && grep -q 'Skip::Untrusted' crates/pin-toolkit/src/config/group.rs` · depends: T3
- [ ] MG.T11: Loose root, `FsProbe`, `is_group_dir` (D523, D530; PD46). `chain` fills `loose` (§F.4: root without `.git`, not inside a repo, with a file, meeting 2–4; CI rules as D523); `is_group_dir(dir, home, trusted, probe) -> bool` (conditions 2–4); `FsProbe` (`symlink_metadata(d/.git).is_ok()`; `symlink_metadata(d/.pin-toolkit.toml).is_ok()` so a symlinked file is found and then refused by the owner check); `canonical_home(vars) -> Option<PathBuf>` (absolute `HOME` only, same rule as `config::global_path`, then `canonicalize`). RED: `loose_root_is_group` (pure: trusted loose root → `loose`; untrusted → `None`, not skipped; CI unnamed → `None`; CI named no opt-in → root file in `skipped`), `fs_probe_sees_git_files` (scratch: `.git` **file** (submodule) counts; symlinked `.pin-toolkit.toml` reported). Stub: `loose` never set. Size ≈ 40.
  files: crates/pin-toolkit/src/config/group.rs · verify: TT loose_root_is_group && TT fs_probe && OPT0 · check: `grep -q 'pub fn is_group_dir' crates/pin-toolkit/src/config/group.rs && grep -q 'pub struct FsProbe' crates/pin-toolkit/src/config/group.rs` · depends: T10
- [ ] MG.T12: `trusted-groups` entry rules (D519; P §6.1). `resolve_trusted(entries, home: Option<&Path>, global: &str) -> Result<Vec<PathBuf>, Fatal>` (§F.4). RED (`group.rs`): `trusted_groups_entry_rules_unit` (`relative/x`, `/etc`, `~`, `~/a/../..`, a symlink below home to a folder outside → `Fatal` text ``{global}: trusted-groups entry `{e}` must be a folder below $HOME``; `~/p` and `<home>/p` → canonical `home/p`; missing `~/gone` → kept, no error; `home = None` with a non-empty list → `Fatal`; empty list → `Ok([])`). Stub: `Ok(Vec::new())`. Planted: accept entries outside home → red. Size ≈ 35.
  files: crates/pin-toolkit/src/config/group.rs · verify: TT trusted_groups_entry && OPT0 · check: `grep -q 'must be a folder below \$HOME' crates/pin-toolkit/src/config/group.rs` · depends: T11
- [ ] MG.T13: Owner verdict and the no-follow, no-block opener (D520, D521; P §6.4; M-P N1; §F.6). `config/owner.rs`: `verdict(kind: EntryKind, owner: Owner) -> Verdict` (pure); `open_config(path, checked) -> io::Result<Opened>` (unix: `rustix::fs::open` with `RDONLY|CLOEXEC|NONBLOCK`, `NOFOLLOW` when `checked`; `NOENT` → `Absent`; `LOOP` when checked → `Refused(Symlink)`; `fstat` non-regular → `Refused(NotRegular)`; else `File`; non-unix: `std::fs::File::open` + `symlink_metadata`, owner skipped); owner taken from the open handle by `config::owner_of` (reused, D182) or the `Process::owner_check` seam — the caller combines. RED (`owner.rs`): `owner_check` (∀ `EntryKind` × `Owner`: `Read` ⇔ `Regular` ∧ owner ≠ `Other` — PT-G4 unit), `open_config_refuses_symlink_and_fifo` (unix scratch: symlink → `Refused(Symlink)` checked, `File` unchecked; FIFO made with `rustix::fs::mknodat(CWD, p, FileType::Fifo, 0o600, 0)` → `Refused(NotRegular)` without blocking; directory → `Refused(NotRegular)`). Stub: T2's. Planted: `verdict` returns `Read` → `owner_check` red; drop `NOFOLLOW` → `open_config_refuses…` red. Lane end: GATE. Size ≈ 50.
  files: crates/pin-toolkit/src/config/owner.rs · verify: TT owner_check && TT open_config_ && GATE && OPT0 · check: `grep -q 'OFlags::NOFOLLOW' crates/pin-toolkit/src/config/owner.rs && grep -q 'OFlags::NONBLOCK' crates/pin-toolkit/src/config/owner.rs && grep -q 'fn owner_check' crates/pin-toolkit/src/config/owner.rs` · depends: T3

**Join A** (orchestrator): merge lanes P, L, C into `mg`; GATE, DRIFT, OPT0; remove the lane worktrees, branches and target directories.

### Serial after Join A — wiring

- [ ] MG.T14: Global config source, PD44 (D522, D519; P §6.5, PD44, PD68; M-C L9; §F.7). `config/mod.rs` `load_run`/`global_layer`: `GlobalSource` per §F.7 (`--no-config` first: nothing read, named paths unchecked; `--global-config` > `PIN_TOOLKIT_GLOBAL_CONFIG`, relative to `p.cwd`, missing → `Fatal` "config file not found: {display}" exit 2; CI (`pin_core::ci::is_ci(&p.env)`) without a named file → default path not read unless `GLOBAL_CONFIG_IN_CI`); `RunConfig::{source, ci, trusted_groups}` (`resolve_trusted` on the global layer's `trusted_groups`, `canonical_home(&p.env)`); `lib.rs`: one note at `-v` when `SkippedCi(Some(path))` (§F.9), `global_shown(p)` returns the resolved file (messages and ask-once writes name the file actually read). RED (`tests/group_config_ci.rs`): `ci_ignores_global_config` (PT-G15 rows: CI=true, default global with `trusted-groups`, `[hosts]`, `send-followed-text`, `trusted-registries` → none applied (`config show`), note at `-v`, `# config.global-file = "none"  # not read in CI (PD44)`; `--global-config F` and `PIN_TOOLKIT_GLOBAL_CONFIG=F` read, CLI beats env; F missing → exit 2, stdout empty; outside CI `--global-config F` replaces the default). Permitted: tests that set `CI` truthy **and** rely on a key of the default global file switch to `PIN_TOOLKIT_GLOBAL_CONFIG` (candidates: `config_layers.rs` `remote_switch_layers`, `own_path.rs` `derived_own_path_registry_key`, `remote_gate.rs` `state_file_ci` and ~l.789, `variables_sources.rs` ~l.453/733, `projects.rs` ~l.953, `gate.rs` unit ~l.1007/1061); each named in the commit body with "PD44". Planted: read the default global in CI → `ci_ignores_global_config` red. Size ≈ 50.
  files: crates/pin-toolkit/src/config/mod.rs (load_run, global_layer), crates/pin-toolkit/src/lib.rs, crates/pin-toolkit/tests/group_config_ci.rs, permitted tests above · verify: TT ci_ignores_global && GATE && OPT0 · check: `grep -q 'fn ci_ignores_global_config' crates/pin-toolkit/tests/group_config_ci.rs && grep -q 'GlobalSource::SkippedCi' crates/pin-toolkit/src/config/mod.rs` · depends: Join A
- [ ] MG.T15: Group layers in `load_project` (D518, D520; P §6.1, §6.2, PD12; §F.8). When neither `--no-config` nor a named `--config`: `chain` over `FsProbe` with `RunConfig`'s inputs (`opt_in` = `run.eff().group_config_in_ci`); per file `owner::open_config(path, true)` → `Refused`/foreign owner → `GroupSkip::Foreign` (file not read); else read, `repo::parse_as(Group, …)` (errors → the project's `ErrorEntry`, D124); layers `[global?, group₁..groupₙ, repo?, env, cli]`; `Loaded::{group_files (display, outermost first), group_dirs (innermost first), group_skips}`. RED (`tests/group_config.rs`): `group_applies_repo_overrides` (PT-G1: trusted G with `[pin] style = "off"`, repo `G/a` sets `style = "digest"`, repo `G/b` none → `a` pinned, `b` untouched; `config show --origin` in b → `style … # group`). Planted: fold groups after the repo layer → red. Size ≈ 50.
  files: crates/pin-toolkit/src/config/mod.rs (load_project), crates/pin-toolkit/tests/group_config.rs · verify: TT group_applies && GATE && OPT0 · check: `grep -q 'fn group_applies_repo_overrides' crates/pin-toolkit/tests/group_config.rs && grep -q 'parse_as(FileKind::Group' crates/pin-toolkit/src/config/mod.rs` · depends: T14
- [ ] MG.T16: The loose project's root file; N1 at every root (D523, D521; PD46, P §6.4; §F.8). `root_layer`: `chain.loose` → read as the innermost group layer (no repo layer; `gated = Some(that index)`); the root file in `skipped` → no repo layer either; otherwise as built, but opened by `owner::open_config(path, owner_checked)` (replaces `std::fs::File::open`; loose untrusted file: `Refused(_)` → `RootFile::Foreign` with D520's text; git-root file: `Refused(NotRegular)` → `ErrorEntry` "{display}: not a regular file"). RED (`tests/group_config.rs`): `loose_project_in_trusted_group` (PT-G16 local rows: loose files of G and repo `G/a` both get G's file as `# group`, its `trusted-registries` applied, no error; CI=true with `--global-config F` listing G, no opt-in → ignored for both (note); CI=true unnamed → G's own loose files read it as the repository layer → trust-key config error, `a` without group (D523, §L L2)). Planted: read a trusted loose root as the repository layer → red (trust-key error). Size ≈ 45.
  files: crates/pin-toolkit/src/config/mod.rs (root_layer), crates/pin-toolkit/tests/group_config.rs · verify: TT loose_project && GATE && OPT0 · check: `grep -q 'fn loose_project_in_trusted_group' crates/pin-toolkit/tests/group_config.rs && grep -q 'chain.loose' crates/pin-toolkit/src/config/mod.rs` · depends: T15
- [ ] MG.T17: Group messages, once per file per run; the D233 note (D528; P §6.1, §10.2, D228, D233; M-O producer). `lib.rs`: collect `group_skips` of every project into a `BTreeMap<file, reason>`; emit per entry: `Untrusted` → trust-class warning, `Ci` → note (shown at `-v`), `Foreign(r)` → trust-class warning with D520's text (§F.9); the D233 note `project {display}: group {g₁, g₂ | none}; repo {file | none}`. RED (`tests/group_config.rs`): `untrusted_group_ignored` (PT-G9: untrusted G above repos `a`, `b` → not applied, exactly one warning naming `G/.pin-toolkit.toml` and the global config path; `-v` with a trusted G → `group ../.pin-toolkit.toml` in the note). Guards: `verbosity.rs`, `debug.rs`, `moved_tags.rs`, `own_path.rs`, `own_path_helm.rs` `group none` lines unchanged; SNAP0. Planted: emit per project → red (two lines). Size ≈ 40.
  files: crates/pin-toolkit/src/lib.rs, crates/pin-toolkit/tests/group_config.rs · verify: TT untrusted_group && TT verbosity && TT debug && OPT0 · check: `grep -q 'group config ignored: ' crates/pin-toolkit/src/lib.rs && grep -q 'group config ignored in CI (it needs' crates/pin-toolkit/src/lib.rs` · depends: T16
- [ ] MG.T18: The gate reads `gated` (D523; P §9.10 rev. 8.1 M2, P8.1-2; PT-C26 loose). `gate.rs`: `request` returns `None` iff `l.gated.is_none()` (replaces `repo_named || repo_file.is_none()`); `v_minus` folds every layer except `layers[gated]`; the request's file is that layer's display (`Loaded::gated_file()`); group layers are never gated. RED (`tests/remote_gate.rs`): `gate_loose_trusted_group` (G trusted, loose `G/x` without `.git`, `.gitlab-ci.yml` and `G/x/.pin-toolkit.toml` with a remote switch `true` (`api-includes` from V1e-1a or `own-path-api`) under `mode = "deny"` → not applied, the deny warning names `G/x/.pin-toolkit.toml`; repo `G/x/r` below → group layer, not gated, no gate line). Guard: the whole `remote_gate` suite (the refactor half). Planted: `gated = None` for a loose trusted root → red. Size ≈ 30.
  files: crates/pin-toolkit/src/gate.rs, crates/pin-toolkit/src/config/mod.rs (`gated_file` only), crates/pin-toolkit/tests/remote_gate.rs · verify: TT gate_ && GATE && OPT0 · check: `grep -q 'fn gate_loose_trusted_group' crates/pin-toolkit/tests/remote_gate.rs && grep -q 'l.gated' crates/pin-toolkit/src/gate.rs` · depends: T17
- [ ] MG.T19: JSON `group_files` and `ProjectEnv.group_dirs` (D529; D167; P l.1406). `projects.rs` report → `group_files: loaded.group_files.clone()`; pin-core `plugin.rs` `ProjectEnv.group_dirs: Vec<PathBuf>` (innermost first; doc "group folders of P §6.1 conditions 1–4 and 6, with or without a file; V1e-2 reads them"); `project_env::build` copies `loaded.group_dirs`. RED: `json_group_files` (`tests/projects.rs`: trusted G → `projects[0].group_files == ["<display of G/.pin-toolkit.toml>"]`), `group_dirs_innermost_first` (`project_env.rs` unit). Permitted: `ProjectEnv { … }` literals gain `group_dirs: Vec::new()` (construction only). Guard: `tests/projects.rs` `group_files: []` (~l.1631). Size ≈ 20.
  files: crates/pin-toolkit/src/{projects.rs,project_env.rs}, crates/pin-core/src/plugin.rs, ProjectEnv literal sites, crates/pin-toolkit/tests/projects.rs · verify: TT json_group_files && TT group_dirs && V_CORE && OPT0 · check: `grep -q 'pub group_dirs: Vec<PathBuf>' crates/pin-core/src/plugin.rs && grep -q 'fn json_group_files' crates/pin-toolkit/tests/projects.rs` · depends: T18
- [ ] MG.T20: `config check` of a group file (D530). `config::check(p, file, global)`: not global ∧ `is_group_dir(parent, …)` → `parse_as(Group, …)`; else as built. RED (`tests/group_config.rs`): `config_check_group_file` (trusted `G/.pin-toolkit.toml` with `trusted-registries` → OK; the same file in an untrusted folder → the Trust refusal). Size ≈ 15.
  files: crates/pin-toolkit/src/config/mod.rs (check), crates/pin-toolkit/tests/group_config.rs · verify: TT config_check && OPT0 · check: `grep -q 'fn config_check_group_file' crates/pin-toolkit/tests/group_config.rs` · depends: T19
- [ ] MG.T21: Refactor: `GitlabEnv::primary_source` (D531; open-questions item 35, P §17). pin-core `run.rs`: `pub enum PrimarySource { Flag, Env, Global, GitlabUri, CiServerHost, Default }`; `GitlabEnv::from_vars` takes the layer value with its source; `primary_source()`; `show.rs` derives the `gitlab-host` origin from it; `Loaded::env_primary` and `RunConfig::env_primary` removed. RED: `primary_source_order` (`run.rs` unit, ∀ subsets of {flag, env, global, `GITLAB_URI`, `CI_SERVER_HOST`} → the first present in that order; stub `Default`). Before/after: `origin_gitlab_host` and the whole GATE identical (commit body). Size ≈ 40.
  files: crates/pin-core/src/run.rs, crates/pin-toolkit/src/{show.rs,config/mod.rs,lib.rs} · verify: TC primary_source && TT origin_gitlab_host && GATE && OPT0 · check: `grep -q 'pub enum PrimarySource' crates/pin-core/src/run.rs && ! grep -q 'env_primary' crates/pin-toolkit/src/show.rs` · depends: T20
- [ ] MG.T22: CHECKPOINT REVIEW (fresh read-only subagent, `review` card; not Opus). Input: `git diff $BG..HEAD -- crates nix` and §B, §C, §D, §F. Questions: chain conditions exactly P §6.1 (canonical paths, `.git` on ancestors, strictly below HOME); CI rule cannot be bypassed (default global never read in CI unnamed; opt-in useless without a named file); group files never gated, loose trusted file always gated; refusals by class for every key; list replacement only between file layers; owner check on the open handle, no TOCTOU, no FIFO hang. Output `.superpowers/sdd/<date>-mg/checkpoint.md`; fixes T22a… (RED first, then fix, then spot check by a fresh subagent). Size 0.
  files: — · verify: — · check: `grep -q 'MG.T22' docs/plans/mg-group-config.md` · depends: T21

**Fork B** (orchestrator): open test-only lanes A, B, X, Y from `mg` after T22 and its fixes. No production file changes (test modules inside `src/` count as tests); a red that needs one → stop and report. Each scenario test is green on arrival; its plant (§E) is its red.

### Lane A — local scenarios (`.worktrees/mg-a`; ∥ B, X, Y; T23–T27; file `tests/group_config.rs`)

- [ ] MG.T23: PT-G2 `inner_group_wins` (H and H/G trusted, disagree on `style` → H/G wins; `config.group-files` lists both, outermost first) and PT-G8 `repo_dirs_are_not_groups` (`Q/.git`, `Q/.pin-toolkit.toml`, submodule `Q/m/.git` file; `Q/sub/.pin-toolkit.toml` + `Q/sub/n/.git` → neither file a group for m or n; G above Q applies to both). Plants: reverse the chain order → `inner_group_wins` red; `.git` checked only at d → `repo_dirs_are_not_groups` red. Size 0 production.
  files: crates/pin-toolkit/tests/group_config.rs · verify: TT inner_group_wins && TT repo_dirs_are_not && OPT0 · check: `grep -q 'fn inner_group_wins' crates/pin-toolkit/tests/group_config.rs && grep -q 'fn repo_dirs_are_not_groups' crates/pin-toolkit/tests/group_config.rs` · depends: T22
- [ ] MG.T24: PT-G3 `outside_home_ignored` (a listed folder outside HOME → global config error exit 2; an unlisted folder outside HOME with a file → ignored silently, `config.group-files = []`) and PT-G4 `owner_check_files` (`run_group_seamed` with `Owner::Other` → G's file ignored, one trust warning; a symlinked group file → ignored, symlink text; a non-regular `.pin-toolkit.toml` → ignored). Plants: drop the HOME bound → `outside_home_ignored` red; follow symlinks → `owner_check_files` red. Size 0.
  files: crates/pin-toolkit/tests/group_config.rs · verify: TT outside_home && TT owner_check_files && OPT0 · check: `grep -q 'fn outside_home_ignored' crates/pin-toolkit/tests/group_config.rs && grep -q 'fn owner_check_files' crates/pin-toolkit/tests/group_config.rs` · depends: T23
- [ ] MG.T25: PT-G5 `group_rejects_global_only` (`[hosts]` in a group file → config error "…is a global-only key; it is not allowed in a group config" for every project below) and PT-G14 `group_trust_keys` (group `trusted-registries`, `trust-gitlab-registry` applied, origin `# group`; `send-followed-text` or `trusted-groups` in a group file → error naming key and layer). Plants: accept global-only keys in group files → red; refuse trust keys in group files → `group_trust_keys` red. Size 0.
  files: crates/pin-toolkit/tests/group_config.rs · verify: TT group_rejects && TT group_trust_keys && OPT0 · check: `grep -q 'fn group_rejects_global_only' crates/pin-toolkit/tests/group_config.rs && grep -q 'fn group_trust_keys' crates/pin-toolkit/tests/group_config.rs` · depends: T24
- [ ] MG.T26: PT-G6 `no_config_and_config_flag` (`--no-config`; `--config F`; `PIN_TOOLKIT_CONFIG=F`; `--global-config G`; `--no-config --global-config missing` → no group layers, F/G not read, no error, `# config.global-file = "none"  # --no-config`; `--config F` replaces group and repo) and PT-G7 `config_show_group_origin` (`config show --origin` in `G/a` → `# group` labels, `# config.group-files = [...]`). Plants: chain under `--config F` → `no_config_and_config_flag` red; drop the group-files line → `config_show_group_origin` red. Size 0.
  files: crates/pin-toolkit/tests/group_config.rs · verify: TT no_config_and && TT config_show_group && OPT0 · check: `grep -q 'fn no_config_and_config_flag' crates/pin-toolkit/tests/group_config.rs && grep -q 'fn config_show_group_origin' crates/pin-toolkit/tests/group_config.rs` · depends: T25
- [ ] MG.T27: PT-G12 `nearer_list_replaces` (group `ignore = ["alpine*"]`; repo `ignore = []` → alpine pinned; repo `["node*"]` → alpine pinned, node not; `--image-path` adds to a group/repo `image-paths`) and PG1 `walk_start_irrelevant` (the same project from cwd = G, G/a, G/a/sub → identical `group_files` in `--json`). Plants: concatenate `ignore` → `nearer_list_replaces` red; chain from cwd instead of the project root → `walk_start_irrelevant` red. Lane end: GATE. Size 0.
  files: crates/pin-toolkit/tests/group_config.rs · verify: TT nearer_list && TT walk_start && GATE && OPT0 · check: `grep -q 'fn nearer_list_replaces' crates/pin-toolkit/tests/group_config.rs && grep -q 'fn walk_start_irrelevant' crates/pin-toolkit/tests/group_config.rs` · depends: T26

### Lane B — CI scenarios (`.worktrees/mg-b`; ∥ A, X, Y; T28–T29; file `tests/group_config_ci.rs`)

- [ ] MG.T28: PT-G10 `ci_ignores_group_config` (PT-G1 with `CI=true` → group not applied, one note at `-v`, `# ci = true  # CI` first line of `config show`; `CI=false`, `CI=0`, `CI=` behave as unset) and PT-G13 `trusted_groups_entry_rules` (`trusted-groups = ["relative/x"]` and `["/etc"]` → global config error, exit 2, stdout empty). Plants: drop the CI condition → `ci_ignores_group_config` red; accept relative entries → `trusted_groups_entry_rules` red. Size 0.
  files: crates/pin-toolkit/tests/group_config_ci.rs · verify: TT ci_ignores_group && TT trusted_groups_entry_rules && OPT0 · check: `grep -q 'fn ci_ignores_group_config' crates/pin-toolkit/tests/group_config_ci.rs && grep -q 'fn trusted_groups_entry_rules' crates/pin-toolkit/tests/group_config_ci.rs` · depends: T22
- [ ] MG.T29: PT-G11 `group_config_in_ci_opt_in` (`CI=true` + `--global-config F` listing G; opt-in by `group-config-in-ci = true` in F, by `PIN_TOOLKIT_GROUP_CONFIG_IN_CI=true`, by `--group-config-in-ci` → applied in each; `--no-group-config-in-ci` after the flag → not applied; opt-in without a named file → not applied, one note naming `--global-config`; the key in a group file → config error). Plant: opt-in honoured with the default global in CI → red. Lane end: GATE. Size 0.
  files: crates/pin-toolkit/tests/group_config_ci.rs · verify: TT group_config_in_ci_opt_in && GATE && OPT0 · check: `grep -q 'fn group_config_in_ci_opt_in' crates/pin-toolkit/tests/group_config_ci.rs` · depends: T28

### Lane X — layer variants of existing scenarios (`.worktrees/mg-x`; ∥ A, B, Y; T30–T32; files `tests/config_layers.rs`, `tests/own_path.rs`)

- [ ] MG.T30: PT-C21 group half: new `resolve_anyway_keys_group` and `config_show_resolve_anyway_group` next to the existing ones (group `[pin.resolve-anyway] other-readers = true` applies, origin `# group`; repo `other-readers = false` beats it). Plant: fold the anyway rows of group layers after the repo → red. Size 0.
  files: crates/pin-toolkit/tests/config_layers.rs · verify: TT resolve_anyway_keys && TT config_show_resolve_anyway && OPT0 · check: `grep -q 'fn resolve_anyway_keys_group' crates/pin-toolkit/tests/config_layers.rs` · depends: T22
- [ ] MG.T31: PT-C20/C22/C23 group variants as new `…_group` functions next to the existing ones: `pin_own_config_group` (`pin.own` in a group file applies, repo overrides), `remote_switch_layers_group` (remote switch `true` in a trusted group → origin `group`, not gated), `moved_and_release_age_layers_group` (`[moved-tags] git-exact = "warn"` and `release-age-*` in a group → origin `group`). Plants: refuse `pin.own` in group files → `pin_own_config` red; label group values `repo` → the other two red. Size 0.
  files: crates/pin-toolkit/tests/config_layers.rs · verify: TT pin_own_config && TT remote_switch_layers && TT moved_and_release && OPT0 · check: `grep -q 'fn pin_own_config_group' crates/pin-toolkit/tests/config_layers.rs && grep -q 'fn remote_switch_layers_group' crates/pin-toolkit/tests/config_layers.rs` · depends: T30
- [ ] MG.T32: PT-C24 M-G parts as new functions: `registry_key_rules_group` (`[hosts] registry` in a group file → the hosts global-only error), `derived_own_path_registry_key_ci` (`CI=true` without a named global: the default global's registry key not read, own path unknown; with `PIN_TOOLKIT_GLOBAL_CONFIG` read). Plants: read the default global in CI → `derived_own_path_registry_key` red. Lane end: GATE. Size 0.
  files: crates/pin-toolkit/tests/{config_layers.rs,own_path.rs} · verify: TT registry_key_rules && TT derived_own_path && GATE && OPT0 · check: `grep -q 'fn derived_own_path_registry_key_ci' crates/pin-toolkit/tests/own_path.rs && grep -q 'fn registry_key_rules_group' crates/pin-toolkit/tests/config_layers.rs` · depends: T31

### Lane Y — gate variants (`.worktrees/mg-y`; ∥ A, B, X; T33–T34; files `tests/remote_gate.rs`, `src/gate.rs` tests module)

- [ ] MG.T33: PT-C26 trusted group: `gate_trusted_group_not_gated` (a trusted group holding `api-includes = true` / `own-path-api = true` under `mode = "deny"` → no gate line, the reads are made) and `gate_group_rejects_repo_remote_reads` (`[repo-remote-reads]` in a group file → config error naming key and layer). Plants: gate group layers like the repo file → `gate_trusted_group_not_gated` red. Size 0.
  files: crates/pin-toolkit/tests/remote_gate.rs · verify: TT gate_trusted_group && TT gate_group_rejects && OPT0 · check: `grep -q 'fn gate_trusted_group_not_gated' crates/pin-toolkit/tests/remote_gate.rs` · depends: T22
- [ ] MG.T34: PT-C26 loose ask-once and the gated-layer property: `gate_loose_trusted_prompt` (`mode = "ask-once"`, interactive `ScriptedTerminal` → prompt body contains `no origin`; answer `a` writes `origin = ""` to the named global file); `gated_layer_property` (`gate.rs` tests, brute force over `Loaded` shapes {named?, root file?, loose trusted?, 0–2 group layers}: `request` is `Some` ⇔ `gated` is `Some`; `v_minus` = fold of every layer but `layers[gated]`). Plants: v₋ folded with the loose file → `gate_loose_trusted_prompt` red (no prompt). Lane end: GATE. Size 0.
  files: crates/pin-toolkit/tests/remote_gate.rs, crates/pin-toolkit/src/gate.rs (tests module only) · verify: TT gate_loose_trusted_prompt && TT gated_layer_property && GATE && OPT0 · check: `grep -q 'fn gated_layer_property' crates/pin-toolkit/src/gate.rs` · depends: T33

**Join B** (orchestrator): merge lanes A, B, X, Y; GATE, DRIFT, OPT0; remove worktrees, branches, target directories.

### Serial close

- [ ] MG.T35: SECURITY REVIEW (Opus card, `model: "anthropic/claude-opus-5-5"`). Focus: a hostile or foreign `.pin-toolkit.toml` above a checkout (shared runner, `/home` on a shared host, `.git` planted in an ancestor, symlink, FIFO, TOCTOU between probe and open); can any path make CI read a group or the default global without a named file and opt-in; can a group file widen trust it may not (`send-followed-text`, `trusted-groups`, `[repo-remote-reads]`, `[hosts]`); can the loose file escape the gate; HOME edge cases (unset, relative, symlinked, `/`); `--global-config` from env in CI. Output `.superpowers/sdd/<date>-mg/security-review.md`; fixes T35a… with spot checks. Size 0.
  files: — · verify: — · check: `grep -q 'MG.T35' docs/plans/mg-group-config.md` · depends: Join B
- [ ] MG.T36: ACCEPTANCE SWEEP. Re-plant every planted violation (commit bodies, §E), run **the named test filter only**, confirm red, revert; GATE, NIX, DRIFT, LEGS, BUILDS, OPT0, SPEC0; no build-up marker; §E has no row without a check; log `.superpowers/sdd/<date>-mg/acceptance.md`. Size 0.
  files: — · verify: as listed · check: `! grep -rqn 'build-up: MG\.' crates` · depends: T35
- [ ] MG.T37: README (P §18, D263, R3, R14). "Behaviour changes (M-G)" block (§D list); Usage in a repo: group folders and `trusted-groups`; Configuration: the group config (schema, trust keys, list replacement, owner rule, symlinks refused); Global config file: `trusted-groups`, `--global-config`/`PIN_TOOLKIT_GLOBAL_CONFIG`, not read in CI unless named (recipe `PIN_TOOLKIT_GLOBAL_CONFIG: $CI_PROJECT_DIR/ci/pin-global.toml`); `group-config-in-ci` with the **warning** (§F.9); `config show` (`# ci`, `config.global-file` states, `config.group-files`); Environment table (two variables); Remote reads: one sentence on a loose folder below `trusted-groups` (gated as the repository file); Trust: the refusal texts. RED (`tests/readme_keys.rs`): `readme_behaviour_mg_mentions_global_config_in_ci` (the block names `--global-config` and `group-config-in-ci`). Guards: `scripts/check-readme-anchors.sh`, `readme_key_table_matches_registry`, `readme_defaults_block_equals_config_show`, NIX. Size 0 production.
  files: README.md, crates/pin-toolkit/tests/readme_keys.rs · verify: TT readme_ && `bash scripts/check-readme-anchors.sh` && NIX && OPT0 · check: `grep -q 'Behaviour changes (M-G)' README.md && grep -q 'fn readme_behaviour_mg_mentions_global_config_in_ci' crates/pin-toolkit/tests/readme_keys.rs` · depends: T36
- [ ] MG.T38: CLOSE-OUT. Main spec: decision rows D514–D534 (§C, final wording, T35 fixes appended), §7.1 (group layer, list replacement, global keys) and §7.3 (group lookup, owner check, PD44), §14.1 "M-G close-out" (gate counts, review fixes with commits, carry-overs closed: M-P N1, `owner_of` reuse, M-C L9, M-O group notes, V1d-3 PT-C21, D263, l.1120 note; new carry-overs), D167/D233/D411 "until M-G" notes resolved; V §15.1 row 6 Built; P as-built (§6.3 README reference, §6.4 per §L L1, §6.6 quoting, PT-G16 per §L L2); this plan's §L answers. SPEC0 ends. Size 0.
  files: docs/superpowers/specs/*.md, docs/plans/mg-group-config.md · verify: `bash scripts/check-readme-anchors.sh` · check: `grep -q '| D534 ' docs/superpowers/specs/2026-11-09-pin-toolkit-design.md` · depends: T37
- [ ] MG.T39: FINAL REVIEW (Opus card, `model: "anthropic/claude-opus-5-5"`, read-only). Input: `git diff $BG..HEAD`, this plan, the review files. Re-derive §E from the spec rows, check each check executes its row, each plant was seen red, every owner principle (§H.1) holds. Verdict `.superpowers/sdd/<date>-mg/final-review.md`; fixes T39a… with spot checks. Size 0.
  files: — · verify: — · check: `grep -q 'MG.T39' docs/plans/mg-group-config.md` · depends: T38

## Design notes (not router tasks; read first)

### §A Motivation

**§A.1** M-G turns `.pin-toolkit.toml` files in trusted folders above a repository into **group layers** between the global and the repository layer (P §6.1–§6.2), with mise-style trust: locally only folders the global `trusted-groups` lists apply; in CI nothing applies unless a global config is **named** (`--global-config`, PD44) and the run opts in (`group-config-in-ci`). A repository overrides its groups, lists included (nearest file layer replaces, `[]` clears). Group files carry the repository schema plus the two trust keys; personal and global-only keys are refused with class messages. Files outside a git root pass an owner check on the open handle. A loose project in a trusted folder takes its own file as its innermost group layer, yet the remote-read gate treats it as that project's repository file.

**§A.2 Inventory** (at `38fcca50`; T0 corrects at `BG`): pin-core `keys.rs` (`Layers` l.90, consts l.352–361, `Merge`, `FLAG_EXCEPTIONS` l.280, `ENV_EXCEPTIONS` l.291, `CONFIG_GLOBAL_FILE` row ~l.997, `env_names()` l.1085, tests l.1207/l.1263), `ci.rs` `is_ci` l.9, `plugin.rs` `ProjectEnv` l.341, `report.rs` `group_files` l.185, `run.rs` `GitlabEnv` l.134/`from_vars` l.255; pin-toolkit `config/mod.rs` (`Layer` l.86, `PluginLayer` l.194, `Effective` l.264, `fold` l.335, ranks l.466–481, `fold_rules` l.545, `anyway_settings` l.617, `Layer::merge` ~l.630, `global_path` l.774, `Origin` l.801, `Loaded` ~l.822, `weaker_than_start` ~l.1056, `load_run` l.1287, `Owner` l.1313, `owner_of` l.1344, `owner_checked` l.1390, `load_project` l.1416, `global_layer` l.1490, `root_layer` l.1523, `check` l.1572), `config/repo.rs` (`global_only` l.26, `RepoFile` l.39, `parse` l.305), `config/global.rs` (`GlobalFile` l.123, `parse` l.360), `config/env.rs` `config_path` l.248, `config/schema.rs` (`Scope` l.19, x-pin-layers ~l.115/l.420, x-pin-merge ~l.141/l.443), `cli.rs` (summary pair l.152, `config` l.175, `no_config` l.178, `pair` l.449), `lib.rs` (`Process.owner_check` l.62, `load_run` call l.281, D233 note l.352–365, foreign warning l.366, `RunGate::new` l.373, `global_shown` l.738), `projects.rs` (`Project` l.32, `collect` l.148, `group_files: vec![]` l.293), `project_env.rs` `build` l.19, `show.rs` (`rank_origin` l.235, `render_with` l.308, gitlab-host origin l.450), `gate.rs` (`v_minus` l.118, `request` l.130, identity l.166); tests: `support/mod.rs` (`run_in`, `run_group`, `run_group_seamed`, `process()` l.282), `readme_keys.rs` (`layers()` l.56, `merge()` l.74), `config_layers.rs` (l.1200, l.1449, l.1605, l.1613, l.1713, l.2292, l.3052, l.3108), `own_path.rs` l.355, `remote_gate.rs` (l.287–377, l.729, l.836), `projects.rs` (l.1614, l.1631); `nix/hm-module.nix` l.137–146; `nix/checks.nix` l.72–82; README (Settings reference l.1437, Global config file l.1118, `config show` l.1312, Environment l.1634, Trust l.1826, Remote reads l.1938).

**§A.3 Grep list** (T0 runs at `BG`; every line must be found): `grep -n 'pub struct Layers' crates/pin-core/src/keys.rs`; `grep -n 'pub const ENV_EXCEPTIONS' crates/pin-core/src/keys.rs`; `grep -n 'name::API_INCLUDES\|SEND_FOLLOWED_TEXT' crates/pin-core/src/keys.rs`; `grep -n 'pub enum Origin' crates/pin-toolkit/src/config/mod.rs`; `grep -n 'pub fn load_project' crates/pin-toolkit/src/config/mod.rs`; `grep -n 'fn root_layer' crates/pin-toolkit/src/config/mod.rs`; `grep -n 'pub fn owner_of' crates/pin-toolkit/src/config/mod.rs`; `grep -n 'global-only key; it is not allowed' crates/pin-toolkit/src/config/repo.rs`; `grep -n 'fn request' crates/pin-toolkit/src/gate.rs`; `grep -n 'group none' crates/pin-toolkit/src/lib.rs`; `grep -n 'group_files: vec' crates/pin-toolkit/src/projects.rs`; `grep -n 'pub struct ProjectEnv' crates/pin-core/src/plugin.rs`; `grep -n 'enum Scope' crates/pin-toolkit/src/config/schema.rs`; `grep -n 'trust-gitlab-registry' nix/hm-module.nix`; `grep -n 'fn run_group_seamed' crates/pin-toolkit/tests/support/mod.rs`.

**§A.4 Read first** (implementers; listed, not read by the planner): P §6 (l.~610–760), §11.6 (l.~2409–2440), §13 (l.~2700–2900); V §15.1 row 6; main spec D124, D167, D178, D182, D187, D228, D233, D243, D263, D411, §14.1 M-P/M-C/M-O/V1d-3 carry-overs; `.superpowers/sdd/2026-11-12-variables/notes.md`; the open-questions items 4, 6, 7, 35; then the §A.2 files of the task.

### §B Approach

**§B.1** Vocabulary first (T1–T3, serial): `Layers::GROUP` through the shared consts, `Merge::Nearest*`, `Origin::Group`, the new rows and the scaffold types, so the parallel lanes compile against one shape. **§B.2** Lanes: parsers (P), fold/show (L), chain/owner (C) own disjoint files; the wiring of `load_run`/`load_project`/messages/gate (T14–T21) is serial in `config/mod.rs`, `lib.rs`, `gate.rs`. Test-only lanes add the scenario variants after the checkpoint.

**§B.3 Lane files** — Lane 0: everything it names. P: `config/{repo,global,env}.rs`, `cli.rs`, texts in `tests/{config_layers,projects,exit_codes,limits}.rs`. L: `config/mod.rs` (merge/fold/rank/`origins_of` regions), `show.rs`, `tests/cli.rs` expectations. C: `config/{group,owner}.rs`. A: `tests/group_config.rs`. B: `tests/group_config_ci.rs`. X: `tests/{config_layers,own_path}.rs`. Y: `tests/remote_gate.rs`, `gate.rs` tests module. Lanes P and X both touch `tests/config_layers.rs`, but in different forks.

**§B.4 Files shared with V1e-1a (`v1e1`)** — both branches edit: `README.md` (key table, defaults block, Behaviour changes, Environment, Remote reads); pin-core `keys.rs` (rows, consts, `env_names`), `plugin.rs` (`ProjectEnv`), `run.rs` (`GitlabEnv`), `report.rs`, `remote_gate.rs`; pin-toolkit `config/{mod,repo,global,env}.rs`, `cli.rs`, `defaults.rs`, `show.rs`, `gate.rs` (v1e1 +~200 lines), `lib.rs`, `project_env.rs`, `projects.rs`, `schemas/{global,repo}.schema.json`; tests `cli.rs`, `config_layers.rs`, `readme_keys.rs`, `verbosity.rs`; `nix/hm-module.nix`. Semantic couplings: (1) V1e-1a's `api-includes` (GREC) and `plugins.<id>.follow` (REC) gain `GROUP` through T1's consts — as P §11.6 wants; `send-followed-text` (GEC) stays out of groups (PT-G14 relies on it); (2) `N_E` rises by 2; (3) T18 must keep V1e-1a's new gated keys gated through `gated`; (4) PT-C26's `api-includes` variant needs V1e-1a. Hence T0's precondition; no M-G code is written on `38fcca50`.

### §C Decisions (D514–D534)

| D | Decision | Rationale | Rejected |
|---|---|---|---|
| D514 | `Layers::GROUP` (bit 16) is added to the shared consts holding `REPO`; `GROUP ∧ ¬REPO` = {`trusted-registries`, `trust-gitlab-registry`}; test `group_iff_repo_or_trust` | P §11.6: every repo key is a group key, plus the two trust keys; a const edit composes with V1e-1a's new rows | per-row edits: dozens of lines, rebase conflicts |
| D515 | `Merge::Nearest` (`trusted-registries`, `plugins.<id>.ignore`) and `Merge::NearestDedup` (`image-paths`): the nearest file layer that sets the list replaces it, `[]` clears; env/CLI add (dedup for `NearestDedup`); `files`, `gitlab-hosts` stay `Replace`; `pin.rules` stays `Concat`; built-in `TRUSTED_REGISTRIES` stays the prefix | P §6.2; the default layer is no file layer | one variant with dedup everywhere: changes env/CLI duplicates of `trusted-registries` silently |
| D516 | Presence flags (`Layer::trusted_registries_set`, `PluginLayer::{ignore_set, image_paths_set}`) and one `merge_list` | `[]` must clear; `PluginLayer` doubles as the effective type read at ~68 sites | `Option<Vec<_>>` fields: ripples through every reader |
| D517 | `Origin::Group`; ranks Default 0, Group 1, Repo 2, Env 3, Cli 4; group layers share a rank and order by position (inner wins); one `group` label (PD15); `weaker_than_start` covers group rules | D187 "M-G inserts groups" | a rank per group depth: unbounded, and PD15 shows one label |
| D518 | Pure `group::chain(&ChainInput, &impl Probe)`; reason order for a file of a dir meeting 1–3: CI without a named global → `Ci`; untrusted → `Untrusted`; CI without opt-in → `Ci`; brute-force property | P §6.1 messages; pure core testable without a filesystem | discovery inside `load_project`: untestable property |
| D519 | `trusted-groups`: absolute or `~/…`; canonical, strictly below canonical `HOME`, else fatal (exit 2); a missing folder is kept in its lexical form (no `..`) and never matches; no `HOME` with a non-empty list → fatal | P §6.1, strict; a deleted folder must not break every run (§L L4) | fatal on a missing folder |
| D520 | Group and loose files: one predicate — regular, not a symlink, owned by you or root (D178/D182) — on the handle opened `O_NOFOLLOW|O_NONBLOCK|O_CLOEXEC`; failing → **ignored with one trust warning** (D178 texts + symlink/non-regular texts, §F.9) | one rule for the file PD46 serves in two roles; ignoring only drops trust (fail-safe for leaks); built tests stay | P §6.4's config error — **§L L1** |
| D521 | M-P N1: owner-checked files refuse non-regular entries; git-root repo files open with `O_NONBLOCK` (no FIFO hang), non-regular → config error "{display}: not a regular file"; symlinks at a git root still followed | carry-over N1 | following symlinks for group files (P §6.4 forbids) |
| D522 | `GlobalSource` (§F.2): `--no-config` > `--global-config` > `PIN_TOOLKIT_GLOBAL_CONFIG` > default; named path relative to cwd, must exist (exit 2), never owner-checked; CI unnamed → default unread (`GLOBAL_CONFIG_IN_CI = false`), one note when it exists; `global_shown` = the resolved file | PD44, PD68, item 7; ask-once must write the file it read | keeping `global_shown` = default path: writes to an unread file |
| D523 | PD46: `Chain::loose`; `Loaded::gated` = index of the layer the gate treats as the repository file (root repo file not named, or the loose group layer); PT-G16 in CI: unnamed → literal §6.1 (repository layer; a trust key → config error); named F listing G, no opt-in → ignored (note) | one index replaces `repo_named ∨ repo_file = None`; the literal rule needs no default global in CI | ignoring every loose file in CI (§L L2) |
| D524 | `repo::parse_as(FileKind, …)`; refusal classes Personal (`repo-remote-reads`) > Trust (`GROUP ∧ ¬REPO`, repo files) > GlobalOnly, texts §F.5; the Trust text cites README "Trust" | PD65; README has no "Leak guard" section (§L L6) | adding a "Leak guard" heading only for a message |
| D525 | `repo.schema.json` describes `.pin-toolkit.toml` in both roles (keys with `REPO` or `GROUP`); x-pin-layers tells them apart | one file name, editors cannot know the role | a third `group.schema.json` + CLI scope |
| D526 | README layer letter `F` (group file), order `G F R E C` | `G` is taken | lowercase `g`: easily misread |
| D527 | `config show`: `# ci = true  # CI` first in CI; `# config.global-file = "<path>"  # cli\|env\|default`, `"none"  # --no-config`, `"none"  # not read in CI (PD44)`, `"none"  # default`; `# config.group-files = [...]` next; values quoted as built | P §6.6; quoting as the built state-file line | unquoted `none` (spec illustration) |
| D528 | Group skips are collected over all projects and printed once per file per run; untrusted → trust warning, CI → note, foreign → trust warning; D233 note `group {f₁, f₂}` | P §6.1 "one per file per run" | per-project lines |
| D529 | `ProjectEnv.group_dirs` innermost first (P l.1406); JSON `group_files` outermost first, displayed like `repo_file` | P; D167 | — |
| D530 | `config check FILE` parses with the group schema when `FILE`'s folder meets conditions 2–4 | the same predicate as PD46; otherwise a valid group file "fails" | a `--group` flag |
| D531 | `GitlabEnv::primary_source` (item 35) lands in M-G as a refactor | P §17 schedules it here (§L L5) | deferring again |
| D532 | Integration tests in `tests/group_config.rs` (local) and `tests/group_config_ci.rs` (CI/global source) | disjoint files for Fork B lanes | one file (P §13.1): serial lanes |
| D533 | Properties are brute force over small trees/shapes | CARGO0; exhaustive beats sampled here | `proptest` |
| D534 | M-G starts on `BG` ⊇ V1e-1a; `mg` is rebased there at T0 | shared files §B.4; PT-G14/PT-C26 need V1e-1a keys | parallel implementation and a late merge |

### §D Behaviour (user-visible; the README "Behaviour changes (M-G)" block)

1. **CI no longer reads the default global config** (PD44): name it with `--global-config` or `PIN_TOOLKIT_GLOBAL_CONFIG`; a `-v` note says so when the default file exists. Without it in CI: no `[hosts]`, `trusted-groups`, `[repo-remote-reads]`, trust keys, verbosity/json/summary/concurrency from the global file.
2. Group configs: `.pin-toolkit.toml` in a folder above a repository, below `$HOME`, not inside a repository, listed (or below an entry) in the global `trusted-groups`; inner groups beat outer, the repository beats groups. An untrusted one: one warning per run. In CI: ignored unless `group-config-in-ci` and a named global file — with a warning in the docs.
3. List keys between files: the nearest file that sets `ignore`, `image-paths` or `trusted-registries` replaces the list (`[]` clears); env and command line still add. Only visible with groups (a group's `trusted-registries` replaces the global list).
4. Refusal texts: `trusted-registries`/`trust-gitlab-registry` in a repository file and `[repo-remote-reads]` in any `.pin-toolkit.toml` get class texts.
5. A loose folder's `.pin-toolkit.toml` that is a symlink or not a regular file is ignored with a warning; a non-regular file at a git root is a config error (no hang on a FIFO).
6. `config show`: `# ci = true`, `config.global-file` origin (`default`/`cli`/`env`) and states, `config.group-files`; `--json` `group_files` filled; `-v` note names group files.

### §E Scenario coverage (scenario → check → task; plant)

| Scenario | Check | Task | Plant (must go red) |
|---|---|---|---|
| PT-G1 | `group_applies_repo_overrides` | T15 | groups after repo |
| PT-G2 | `inner_group_wins`; `chain_conditions` | T23; T10 | reversed chain |
| PT-G3 | `outside_home_ignored`; `trusted_groups_entry_rules_unit` | T24; T12 | drop HOME bound |
| PT-G4 | `owner_check` (pure); `owner_check_files` | T13; T24 | predicate `Read`; follow symlinks |
| PT-G5 | `group_rejects_global_only`; `group_file_refusals` | T25; T4 | accept global-only in group |
| PT-G6 | `no_config_and_config_flag` | T26 | chain under `--config` |
| PT-G7 | `config_show_group_origin`; `show_group_meta` | T26; T9 | drop group-files line |
| PT-G8 | `repo_dirs_are_not_groups`; `chain_property` | T23; T10 | `.git` only at d |
| PT-G9 | `untrusted_group_ignored` | T17 | drop trusted cond.; per-project lines |
| PT-G10 | `ci_ignores_group_config` | T28 | drop CI cond. |
| PT-G11 | `group_config_in_ci_opt_in` | T29 | opt-in with default global |
| PT-G12 | `nearer_list_replaces`; `nearest_list_replaces_unit` | T27; T7 | concatenate `ignore` |
| PT-G13 | `trusted_groups_entry_rules` | T28 | accept relative entries |
| PT-G14 | `group_trust_keys`; `group_file_trust_keys` | T25; T4 | refuse trust keys in group |
| PT-G15 | `ci_ignores_global_config` | T14 | read default global in CI |
| PT-G16 | `loose_project_in_trusted_group` | T16 | trusted loose file as repo layer |
| PG1 | `walk_start_irrelevant` | T27 | chain from cwd |
| §13.3 chain property | `chain_property` | T10 | each of 4 plants |
| §13.3 gate property | `gated_layer_property` | T34 | loose file in v₋ |
| PT-C21 group | `resolve_anyway_keys`, `config_show_resolve_anyway`; `fold_group_layers` | T30; T8 | group rows after repo |
| PT-C20 group | `pin_own_config` | T31 | refuse `pin.own` in group |
| PT-C22 group | `remote_switch_layers` | T31 | label `repo` |
| PT-C23 group | `moved_and_release_age_layers` | T31 | label `repo` |
| PT-C24 M-G | `registry_key_rules`, `derived_own_path_registry_key` | T32 | default global read in CI |
| PT-C26 trusted group | `gate_trusted_group_not_gated` | T33 | gate group layers |
| PT-C26 `[repo-remote-reads]` in group | `gate_group_rejects_repo_remote_reads`; `group_file_refusals` | T33; T4 | allow Personal in group |
| PT-C26 loose deny / repo below | `gate_loose_trusted_group` | T18 | `gated = None` for loose |
| PT-C26 loose ask-once | `gate_loose_trusted_prompt` | T34 | loose file in v₋ |
| D263 `# ci = true` | `show_group_meta`, `ci_ignores_group_config` | T9; T28 | omit ci line |
| M-P N1 | `open_config_refuses_symlink_and_fifo` | T13 | drop `NOFOLLOW` |
| M-C L9 | `ci_ignores_global_config` (trust keys row) | T14 | read default global in CI |
| D167 / D233 | `json_group_files`; `untrusted_group_ignored` (`-v`) | T19; T17 | `group_files: vec![]` |
| registry | `group_iff_repo_or_trust`, `nearest_rows`, `group_keys_registered` | T1; T3 | drop GROUP from RC |
| item 35 | `primary_source_order` | T21 | stub `Default` |
| `config check` | `config_check_group_file` | T20 | repo schema always |

### §F Snippets

**§F.1 Registry** (`pin-core/src/keys.rs`)
```rust
impl Layers {
    pub const GROUP: Self = Self(16); // a group `.pin-toolkit.toml` (P §6.1)
}
// every shared const that holds REPO also holds GROUP (P §11.6), e.g.
const R: Layers = Layers::REPO.or(Layers::GROUP);
pub enum Merge { Last, Replace, Concat, ConcatDedup, Nearest, NearestDedup, Never }
pub const GLOBAL_CONFIG_IN_CI: bool = false; // PD44
```

**§F.2 Toolkit types** (`config/mod.rs`)
```rust
pub enum Origin { Default, Global, Group, Repo, Env, Cli }
impl Origin { pub fn is_file(self) -> bool { matches!(self, Self::Global | Self::Group | Self::Repo) } }
const RANK_DEFAULTS: u8 = 0; const RANK_GROUP: u8 = 1; const RANK_REPO: u8 = 2;
const RANK_ENV: u8 = 3; const RANK_CLI: u8 = 4;

/// Where the global config came from (P §6.5, PD44, PD68).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GlobalSource {
    Named { path: PathBuf, origin: Origin },   // Cli | Env; must exist
    Default(Option<PathBuf>),                  // read outside CI; None = absent
    NoConfig,                                  // nothing read, nothing checked
    SkippedCi(Option<PathBuf>),                // CI unnamed; Some = default exists (note)
}
impl GlobalSource { pub fn named(&self) -> bool; pub fn file(&self) -> Option<&Path>; }

pub enum GroupSkipReason { Untrusted, Ci, Foreign(owner::Refusal) }
pub struct GroupSkip { pub file: String, pub dir: String, pub reason: GroupSkipReason }
```

**§F.3 List merge** (`config/mod.rs`)
```rust
/// P §6.2: a file layer that sets the list replaces it (`[]` clears); env and CLI add.
fn merge_list<T: Clone + PartialEq>(acc: &mut Vec<T>, acc_set: &mut bool, other: &[T],
                                    other_set: bool, file: bool, dedup: bool) {
    if file {
        if other_set { acc.clear(); acc.extend_from_slice(other); *acc_set = true; }
        return;
    }
    for v in other { if !dedup || !acc.contains(v) { acc.push(v.clone()); } }
}
```

**§F.4 Chain** (`config/group.rs`)
```rust
pub const FILE: &str = ".pin-toolkit.toml";
pub struct ChainInput<'a> {
    pub root: &'a Path,          // canonical project root
    pub home: Option<&'a Path>,  // canonical absolute $HOME
    pub trusted: &'a [PathBuf],  // canonical trusted-groups ([] when no global file was read)
    pub ci: bool, pub named_global: bool, pub opt_in: bool,
}
pub trait Probe { fn git(&self, dir: &Path) -> bool; fn file(&self, dir: &Path) -> bool; }
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Chain {
    pub dirs: Vec<PathBuf>,             // meet 1–4 and 6, outermost first, with or without a file
    pub files: Vec<PathBuf>,            // dir/FILE for dirs with a file, outermost first
    pub loose: Option<PathBuf>,         // PD46: root/FILE as innermost group layer
    pub skipped: Vec<(PathBuf, Skip)>,  // files not applied (messages)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum Skip { Untrusted, Ci }

fn reason(i: &ChainInput, d: &Path) -> Option<Skip> {
    let trusted = i.trusted.iter().any(|t| d.starts_with(t));
    if i.ci && !i.named_global { Some(Skip::Ci) }
    else if !trusted { Some(Skip::Untrusted) }
    else if i.ci && !i.opt_in { Some(Skip::Ci) }
    else { None }
}
// chain: home = i.home?; cands = ancestors of root strictly below home, root excluded, outermost first.
// for d in cands { if probe.git(d) { inside = true; break } (3: d and all deeper excluded)
//   match reason(i, d) { None => { dirs.push(d); if probe.file(d) { files.push(d/FILE) } }
//                        Some(r) => if probe.file(d) { skipped.push((d/FILE, r)) } } }
// loose: !inside && root strictly below home && !probe.git(root) && probe.file(root) →
//   match reason(i, root) { None => loose = Some(root/FILE),
//     Some(Skip::Ci) if i.named_global => skipped.push((root/FILE, Ci)),   // ignored for both
//     _ => {} }                                                            // repository layer
// resolve_trusted: e = "~/x" → home/x; relative or "~" alone → fatal; canonicalize (NotFound →
//   lexical, reject `..`); require c != home && c.starts_with(home); else fatal
//   format!("{global}: trusted-groups entry `{e}` must be a folder below $HOME").
```

**§F.5 Refusals** (`config/repo.rs`; `{f}` = `repository` | `group`)
```text
Personal  : {path}: `{key}` is a personal setting; it is not allowed in a {f} config (a repository cannot loosen its own gate; see README "Remote reads")
Trust     : {path}: `{key}` is not allowed in a repository config (a repository cannot mark destinations as trusted; see README "Trust")
GlobalOnly: {path}: `{key}` is a global-only key; it is not allowed in a {f} config
```
Order: Personal if the first segment is `repo-remote-reads`; else allowed iff some row of that first segment has the kind's bit; else Trust if it has `GROUP` (only reachable for repository files); else GlobalOnly.

**§F.6 Owner** (`config/owner.rs`)
```rust
pub enum EntryKind { Regular, Symlink, Other }
pub enum Refusal { NotOwned, Symlink, NotRegular }
pub enum Verdict { Read, Refuse(Refusal) }
pub enum Opened { Absent, Refused(Refusal), File(std::fs::File) }
pub fn verdict(kind: EntryKind, owner: Owner) -> Verdict;      // Read ⇔ Regular ∧ owner ≠ Other
#[cfg(unix)]
pub fn open_config(path: &Path, checked: bool) -> io::Result<Opened> {
    use rustix::fs::{fstat, open, FileType, Mode, OFlags};
    let mut fl = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK;
    if checked { fl |= OFlags::NOFOLLOW; }
    let fd = match open(path, fl, Mode::empty()) {
        Ok(fd) => fd,
        Err(rustix::io::Errno::NOENT) => return Ok(Opened::Absent),
        Err(rustix::io::Errno::LOOP) if checked => return Ok(Opened::Refused(Refusal::Symlink)),
        Err(e) => return Err(e.into()),
    };
    if FileType::from_raw_mode(fstat(&fd)?.st_mode) != FileType::RegularFile {
        return Ok(Opened::Refused(Refusal::NotRegular));
    }
    Ok(Opened::File(std::fs::File::from(fd)))
}
// caller (checked): owner = p.owner_check.map_or_else(|| owner_of(&file), |f| f(path));
//   Owner::Other → Refusal::NotOwned. Non-unix: File::open + symlink_metadata; owner skipped.
```

**§F.7 `load_run`**
```text
source = if cli.no_config                       → NoConfig
    else if let Some(f) = cli.global_config      → Named{cwd.join(f), Cli}   (must exist, else Fatal)
    else if let Some(f) = env::global_config_path → Named{cwd.join(f), Env}  (must exist, else Fatal)
    else if is_ci(env) && !GLOBAL_CONFIG_IN_CI   → SkippedCi(global_path(env).filter(exists))
    else                                         → Default(global_path(env).filter(exists))
global layer = parse(source.file()); trusted = resolve_trusted(global.trusted_groups, canonical_home(env), display)
opt_in = eff(global, env, cli).group_config_in_ci;  named = source.named()
```

**§F.8 `load_project`** — `named --config` → `[global?, named(Repo), env, cli]`, no chain. `--no-config` → no global, no chain, no root file. Else `chain(root canonical)`; `layers = [global?] ++ groups(files) ++ [loose group? | repo?] ++ [env, cli]`; `gated` = index of loose group or repo (not named); `group_files` = files (+ loose) displayed; `group_dirs` = `dirs` reversed.

**§F.9 Texts**
```text
warning (trust): {file}: group config ignored: {dir} is not in trusted-groups ({global config path})
note           : {file}: group config ignored in CI (it needs group-config-in-ci and a global config named with --global-config whose trusted-groups lists its folder)
note           : {path}: global config ignored in CI (name it with --global-config or PIN_TOOLKIT_GLOBAL_CONFIG)
warning (trust): {file}: not owned by you or root; ignored (a config file is read only if you or root own it, or own the .git entry of its folder)   [D178, unchanged]
warning (trust): {file}: is a symbolic link; ignored (a config file outside a git repository must not be one)
warning (trust): {file}: not a regular file; ignored (a config file outside a git repository must be one)
error          : {file}: not a regular file                                       [git root, D521]
help --global-config FILE    : Read FILE as the global config instead of the default (env PIN_TOOLKIT_GLOBAL_CONFIG); in CI the default is not read
help --group-config-in-ci    : Apply group configs in CI too (needs --global-config); any .pin-toolkit.toml in a trusted folder above the checkout then configures CI runs
help --no-group-config-in-ci : Ignore group configs in CI (default)
README warning: enable group-config-in-ci only on runners whose folders above the checkout you control; anyone who can write a .pin-toolkit.toml there configures your CI runs (trusted registries included).
```

**§F.10 `config show` meta** (comment lines, K D117; order): `# ci = true  # CI` (CI only) · `# config.global-file = …` (D527) · `# config.group-files = ["../.pin-toolkit.toml"]  # group` | `[]  # default` · `# config.repo-file = …` · state file · … · after `summary`: `trusted-groups = [...]  # global|default`, `group-config-in-ci = false  # default`.

### §G Test data

**§G.1 Trees** (under `$CARGO_MANIFEST_DIR/.tmp/<test>/`): `home/` = `HOME`; `home/.config/pin-toolkit/config.toml` = default global (`XDG_CONFIG_HOME=home/.config`); `home/projects/` = G (trusted by `trusted-groups = ["~/projects"]`); repos `G/a`, `G/b` via the existing repo helper (`.git` dir) with `.gitlab-ci.yml` `image: alpine:3.19` / `node:20`; named globals `home/ci/pin-global.toml`. Pins use the fake-registry setup of the existing `config_layers.rs` style tests; layer facts are asserted through `config show --origin` (no registry). `CI` is always explicit in the env map.

**§G.2 Brute force** (T10): levels `home/d1/d2/d3/root`; per level `git ∈ {0,1}`, `file ∈ {0,1}`; trusted entry ∈ {none, d1, d2, d3, root}; `ci`, `named`, `opt_in` ∈ bool → 2⁸·5·8 = 10 240 cases; the oracle evaluates P §6.1 conditions per dir directly (ancestor `.git` scan, prefix test), not via `chain`. T34: `Loaded` shapes {named ∈ bool} × {root file ∈ none/repo/loose-trusted/loose-untrusted} × {0,1,2 groups}.

### §H Type checking and testing strategy

- **Typechecker** (`cargo clippy -D warnings`): new `Origin::Group` and `Merge::Nearest*` variants break every exhaustive `match` — the compiler lists the sites (T1, T2); `GlobalSource` replaces `Option<String>` uses of the global file; `PrimarySource` removes `env_primary` (T21: any leftover reader fails to compile).
- **Unit (pin-core)**: registry invariants (T1, T3), `primary_source_order` (T21). **Unit (toolkit)**: chain + property (T10–T12), owner (T13), parse/refusals (T4–T6), fold/merge (T7, T8), show (T9), gate property (T34). **Integration** (`tests/group_config*.rs`, `remote_gate.rs`, `config_layers.rs`, `own_path.rs`, `projects.rs`): every PT row through `run_in`/`run_group`/`run_group_seamed`. **Snapshots**: none change (SNAP0). **Nix**: NIX (HM options vs `global.schema.json`). **README**: `readme_keys.rs` guards, anchors script.

**§H.1 Principles check** (owner notes): group configs ignored in CI by default — PASS (`ci_ignores_group_config`, D518); locally only `trusted-groups` from the global config — PASS (`trusted-groups` is `G` only; `untrusted_group_ignored`); explicit CI opt-in with a docs warning — PASS (`group-config-in-ci` + named file; §F.9 warning, T37); repo overrides group incl. lists — PASS (D515, `nearer_list_replaces`); every leak-capable option has an allow-list — PASS (group trust keys ride on `trusted-groups`; `send-followed-text`, `[repo-remote-reads]`, `[hosts]` refused in groups); strict by default, global flag plus narrower override — PASS (global `group-config-in-ci` + env/CLI pair; `trusted-groups` per folder). No VIOLATION.

### §J Coverage gap (manual)

Real foreign owner (needs root; seam covers it); real `git submodule`/`git worktree` `.git` files (scratch `.git` files stand in); PD44 on a real shared GitLab runner; macOS `/private/var` canonicalisation and non-Linux FIFO semantics (CI is Linux); non-Unix owner skip; Home Manager `home.file`-managed group files (symlinks into `/nix/store`, refused by design). Run by hand once before T39: a group folder in the real `$HOME` with `pin-toolkit config show --origin` in and out of `CI=true`.

### §K Risks

R1 (P R14) CI silently loses the default global — mitigated by the `-v` note, Behaviour changes, recipe; existing CI-flavoured tests must be audited (T14 list). R2 rebase onto V1e-1a: 25+ shared files (§B.4); T0 re-inventories; v1e1's `gate.rs` rewrite may move `request`/`v_minus`. R3 (P R3) local vs CI differ by design — README. R4 a group `trusted-registries` replaces the global list (surprise) — Behaviour changes item 3. R5 owner outcome contested (§L L1). R6 TOCTOU: probe (`symlink_metadata`) then `open_config` — the decision is taken on the handle, the probe only finds candidates. R7 HOME canonicalisation in tests: scratch under the repo's `.tmp` (the worktree's own `.git` lies above HOME, so condition 3 is unaffected). R8 (P R11) CI detection: `is_ci` (D243) only.

### §L Open for main (recommended defaults; the plan follows them)

- **L1** Owner outcome for group and loose files: P §6.4 says *config error*; built D178/D182 (loose root) says *ignored with a trust warning*, owner you **or root**. Default: D520 (ignore + warning, one predicate for both roles; symlink and non-regular refused). Alternative: config error for group files only (spec) — the PD46 file would then behave differently per role.
- **L2** PT-G16 "with `CI=true` the file is ignored for both": literal §6.1 makes the unnamed-CI case a repository layer (trust key → config error). Default: D523 (literal; "ignored for both" holds with a named global listing G and no opt-in). Confirm or amend P.
- **L3** `config.global-file` origin label changes from `# global` to `# default`/`# cli`/`# env` (P §6.6), changing existing expectations (T9). Default: follow P.
- **L4** A `trusted-groups` entry whose folder does not exist: default tolerated (D519); alternative fatal.
- **L5** Item 35 (`primary_source`) in M-G (T21): default yes; droppable without effect on other tasks.
- **L6** P §6.3's trust refusal cites README "Leak guard", which does not exist. Default: cite "Trust".
- **L7** Group files managed by Home Manager are symlinks and are refused (P §6.4). Default: keep, document; HM manages only the global file.

### §M Suggested batches

| Batch | Tasks | Notes |
|---|---|---|
| Lane 0 | T0–T3 | one implementer, serial |
| Fork A | P: T4–T6; L: T7–T9; C: T10–T13 | three implementers in parallel |
| Join A + serial | T14–T21, T22 (+ fixes) | one implementer for T14–T18, one for T19–T21; T22 a fresh reviewer |
| Fork B | A: T23–T27; B: T28–T29; X: T30–T32; Y: T33–T34 | four test-only implementers |
| Close | T35–T39 | Opus review, sweep, README, close-out, Opus final |
