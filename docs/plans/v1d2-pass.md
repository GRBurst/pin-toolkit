# Plan: v1d2-pass
<!-- task-router plan v1. Edit only checkboxes; change the plan with amend_plan. -->

Request: Plan V1d-2 of the approved variable-resolution design: `docs/plans/v1d-outline.md` §2 (binding) with every row V1d-1 added (§5 incl. the T43/T45 rows, §7 close-out), main spec §14.1 "V1d-1 close-out" (`docs/superpowers/specs/2026-11-09-pin-toolkit-design.md` l.2072) and the V1d-1 reviews (`/home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-26-v1d/{final-review,review-t45,security-review}.md`). V1d-2 makes the project pass (V §5.4 steps 3–10 without 4a) user-visible, plus decision 7 (ignore files), memory-honest budget units with `[limits] project-units`, `--no-variables` (D288) and `strict-resolution` (D349). Main split it in two parts, both in full in this file: **Part A = V1d-2a** (foundations, mergeable alone) and **Part B = V1d-2b** (the pass and its output).

Main decided the following (backbrief and go-ahead, 2026-11-27):
- Q1: one file, Part A (`V1d2a.Tn`) and Part B (`V1d2b.Tn`), both in full; Part B starts with a Lane-0 inventory refresh.
- Q2: Part A = branch `v1d2`, Part B = branch `v1d2b` from `v1d2`. Decisions D380–D391 for Part A, D392–D409 for Part B (Part A takes more from the top of Part B's range and says so).
- Q3: yes (file name `docs/plans/v1d2-pass.md`).
- Assumptions A1–A9 accepted, with notes: the pass never writes when `Project.exceeded` or when an entry gate (R-3, R-4, R-6) is unmet (A2); decision 7 changes today's run path (`walk.rs`) and lands in Part A, its test changes are named and it is listed in README "Behaviour changes (V1d)" (A6); every `config show` change is listed by name (A8); the adversarial lane has one test per route class that would have caught each high finding of V1d-1: W1–W5, T45 H-1/H-2, R-1/R-2 (A9).
- Part A is mergeable alone, with no user-visible change except the new settings and decision 7, both documented honestly (§L L1 chooses: visible, effect stated).

Branch and review status:
- Part A: branch `v1d2` in `/home/pallon/projects/pin-ci-images/.worktrees/v1d2`, from `v1d` at `b0084fd` (V1d-1 done, rebased on `main` `70258e6`; the owner's merge of `v1d` is pending).
- Part B: branch `v1d2b` in `/home/pallon/projects/pin-ci-images/.worktrees/v1d2b`, from `v1d2` at Part A's last commit (`B2`, recorded by V1d2b.T0).
- Review files: `/home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-27-v1d2/` (not committed); Part A files end in `-2a.md`, Part B files in `-2b.md`.

Invariants (both parts):
- Environment for every cargo command: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=<T>`. `<T>` is **private per worktree**: `/home/pallon/projects/pin-ci-images/.worktrees/.target-v1d2` (serial work on `v1d2`), `.worktrees/.target-v1d2-<lane>` (Part A lane `<lane>`), `.worktrees/.target-v1d2b` and `.worktrees/.target-v1d2b-<lane>` (Part B). A target directory shared across worktrees is UNSAFE (V1d-1 §L.1a L4 revised: stale artefacts of another tree passed a gate). The orchestrator deletes a lane's target directory after its join. Nix: `export XDG_CACHE_HOME=/home/pallon/projects/pin-ci-images/.tmp/nixcache`.
- Base commits, named, never a `merge-base` (D343): Part A `B=b0084fd`; Part B `B2=<v1d2 head after V1d2a.T30>` (V1d2b.T0 writes the hash into this plan). If `main` moves, the orchestrator decides; no rebase is planned. Gates run after `git add -N crates docs`, so new files appear in `git diff`.
- Two commands per task. `check:` is grep-only (the router's check env has no cargo); every grep uses a prefix ≤ 100 columns that survives rustfmt. `verify:` is what the implementer runs before the commit, quoted in the commit body. Per-task `verify:` is **targeted**; the full gate runs once per lane (its last task), at every join and in the acceptance sweeps. Abbreviations:
  - V_CORE, V_HELM, V_TK, LEGS, BUILDS, DRIFT, GATE (`bash scripts/gate.sh`), NIX (`bash scripts/nix-check.sh`): verbatim as in `docs/plans/v1b-pipeline-merge.md` §Invariants. V_GL = `INSTA_UPDATE=no cargo test -p pin-gitlab-ci && cargo clippy -p pin-gitlab-ci --all-targets -- -D warnings`.
  - TC `<f>` = `cargo test -p pin-core --all-features -- <f> && cargo clippy -p pin-core --all-targets --all-features -- -D warnings`.
  - TG `<f>` = `INSTA_UPDATE=no cargo test -p pin-gitlab-ci -- <f> && cargo clippy -p pin-gitlab-ci --all-targets -- -D warnings`.
  - TT `<f>` = `INSTA_UPDATE=no cargo test -p pin-toolkit -- <f> && cargo clippy -p pin-toolkit --all-targets -- -D warnings`.
  - SNAP0 (`$X` = `$B` in Part A, `$B2` in Part B): `test -z "$(git diff --no-renames --name-only --diff-filter=MD "$X" -- '*.snap')" && test -z "$(find crates -name '*.snap.new' -not -path '*/target/*')"`.
  - DRIFT0: `git diff --quiet "$X" -- crates/pin-toolkit/tests/drift.rs`.
  - CARGO0: `git diff --quiet "$X" -- Cargo.lock '*Cargo.toml'`.
  - SPEC0: `git diff --quiet "$X" -- docs/superpowers` (until the part's close-out task).
  - WIRE0 (Part A's wiring fence; nothing in the binary calls the project model): `test -z "$(git add -N crates && git diff -U0 "$B" -- crates/pin-core/src/run.rs crates/pin-toolkit/src/lib.rs | grep -E '^[-+]' | grep -vE '^(\+\+\+|---) ' | grep -vE '^\+(mod ignore_files;|mod project_env;)$')"`.
  - ZERO_A = `SNAP0 && CARGO0 && DRIFT0 && WIRE0`. Part A's only output changes are decision 7 (walk warnings, files no longer hidden by an unsafe ignore file) and the three settings (`config show`, the schemas, the README keys table and settings reference), each listed in §D.1a.
  - ZERO_B = `SNAP0 && CARGO0 && DRIFT0 && git diff --quiet "$B2" -- crates/pin-toolkit/src/lib.rs` (Part B until V1d2b.T21 enables the pass).
  - VAR0 (Part B from V1d2b.T21 on): `test -z "$(git diff --no-renames --name-only --diff-filter=MD "$B2" -- '*.snap' | grep -vxF -f docs/plans/v1d2-snapshots.txt)" && test -z "$(find crates -name '*.snap.new' -not -path '*/target/*')"`.
- One commit per task: `git -c commit.gpgsign=false commit`, message `V1d2a.Tn: <summary>` / `V1d2b.Tn: <summary>`.
- Lanes: Lane 0 of each part runs serially first. A **Fork** opens ≤ 6 lane worktrees (`.worktrees/v1d2-<lane>` / `.worktrees/v1d2b-<lane>`, branches of the same names) from the part's branch; each lane owns its files exclusively (§B.3) and ends with its full gate. A **Join** merges the lanes, runs GATE and DRIFT, removes the lane worktrees, branches and target directories. Lane sizes respect the request cap: ≤ 6 tasks per implementer (V1d-1 lesson: the 150-request cap hits after about 6 tasks).
- RED first: every task writes its tests first and sees them fail against a `todo!()`-free stub (a stub returns a wrong but typed value), then implements. Guard tests (green at RED) are named as such. The commit body carries `red seen: <test>: <failure>` and, for every planted violation, `planted: <what> -> red seen`. A refactor task carries before/after evidence instead.
- Existing tests are preserved. A task that changes one names it and the reason (spec row or decision); any other change to an existing expectation means: stop and report to the orchestrator.
- Tests write only under `$CARGO_MANIFEST_DIR/.tmp/`; nothing writes to `/tmp`.
- Layering: pin-core gains generic vocabulary only (the pass, `RepoReader`, `plan_image`); GitLab words stay in pin-gitlab-ci; pin-toolkit's `FsFiles` and `ignore_files` know no plugin.
- Build-up allowance (D337): an item unused outside tests until a later task carries `#[cfg_attr(not(test), allow(dead_code))] // build-up: <task or part>` (`V1d2a.Tn`, `V1d2b.Tn`, `V1d-2b`, `V1d-3`). V1d2a.T27 checks no `build-up: V1d2a.` marker is left; V1d2b.T36 checks no `build-up: V1d2b.` and no `build-up: V1d-2b` marker is left (`V1d-3` markers stay, listed).
- Size: ≤ 50 production lines per task (tests not counted), measured after rustfmt; a task measured over 50 is split (letter suffix) before its commit.
- Hostile input (V1d-1 lesson): every new walk over alias-shared trees, variable graphs, uses, occurrences or directories is memoised or bounded and has a budget test: in pin-gitlab-ci it ticks `steps::tick()` (`#[cfg(test)] pub(crate)`, `pipeline/value.rs:121`; budget tests are src unit tests); the pin-core pass has its own `#[cfg(test)] mod steps` in `run/pass.rs` (V1d2b.T1) with the same `tick`/`budget` API. Every bound is named in §K R3.
- D78: every value written into a file comes from a validated source: digests from the registry (`decide_image`), commit SHAs from the GitLab API (`policy::decide`). No text from a CI file is ever written except bytes copied from the same scalar.
- Guards: a test green at RED is named `guard` in its task; acceptance and adversarial tests (V1d2b.T22–T34) expect no RED of their own: their planted violation is the red.

### Plan review fixes (T0)

| Id | Where in this plan | Change |
|---|---|---|
| — | — | filled by V1d2a.T0 |

# Part A — V1d-2a: foundations (branch `v1d2`)

## V1d-2a: decision 7, entry gates, budget units, settings, plugin plans (≈ 800 production lines, ≈ 1900 test lines; 31 tasks T0–T30 plus splits). (branch: v1d2; depends: V1d-1)

Acceptance:
- Decision 7: an in-repo `.gitignore`/`.ignore` that is a symlink, FIFO/device, unreadable or larger than 1 MiB is not read, treated as absent, and the run prints `pin-toolkit: warning: <path>: ignore file not read (<reason>)`; no error, no exit 2, no directory skipped. On trees without such files the walk lists exactly what it listed at `$B` (oracle property, V1d2a.T10). `FsFiles` follows the same rule (V1d2a.T12).
- Entry gates green: R-3 `conditional_added_binding_blocks_outer` and `conditional_added_job_key_blocks_default`, R-4 `alias_read_in_earlier_pipeline_blocks`, R-6 `fs_glob_listing_cap_marks_incomplete`; plus the T45 PI residual `alias_of_use_site_blocks`.
- Budget units are memory-honest (≤ 55 B/unit on every measured shape, V1d2a.T23a); the default rises after that (V1d2a.T24); `[limits] project-units` reaches the model through `ProjectEnv.units`.
- Settings: `--variables`/`--no-variables` and `PIN_TOOLKIT_VARIABLES` (PT-C14), `strict-resolution` and `plugins.gitlab-ci.strict-resolution` (D349 → `Selection.strict` → `Inputs.no_match`), `limits.project-units`: in `config show`, the schemas and the README keys table; no run output changes (guard `no_variables_changes_no_literal_row`).
- `GitlabCi::resolve_use` plans images (`oci::plan_image`), components (computed host trusted as a literal one, N8) and includes; unwired until Part B (WIRE0).
- ZERO_A green at every lane end and join; GATE and NIX green at V1d2a.T27; security review (T26) without open high finding; final review (T30, Opus) approves.

### Lane 0 — plan review and scaffold (serial, first, on `v1d2`)

- [ ] V1d2a.T0: PLAN REVIEW (review card, Opus read-only: `model: "anthropic/claude-opus-5-5"`). A fresh reviewer reads this whole file (Parts A and B) and `docs/plans/v1d-outline.md` against V §5.3–§5.7, §6.8, §7–§10, §16 C3b, main spec §14.1 "V1d-1 close-out", D283–D379 and the V1d-1 reviews. It checks:
  - every outline §2 item, §5 row and §7 note has one home (task or §D.3), nothing is dropped, and the split leaves Part A mergeable alone (ZERO_A by construction);
  - every scenario and row assigned to V1d-2 maps to one §E check with a planted violation;
  - the adversarial lane (V1d2b.T22–T26) has a test per high finding of V1d-1 (W1–W5, T45 H-1, H-2, R-1, R-2) and per route class (aliases, `!reference`, `extends`, conditional includes, matrix, forwarding);
  - lane disjointness (§B.3), dependency order, ≤ 50 production lines per task, ≤ 6 tasks per lane;
  - every walk in §K R3 has a bound and a budget test; every written value has a validated source (D78);
  - decisions D380–D409 against the spec (deviations named) and §L.
  Output `/home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-27-v1d2/plan-review.md`. Findings become amendments ("Plan review fixes (T0)" table) before T1.
  files: none · forbidden: any repository file · verify: — · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-27-v1d2/plan-review.md` · depends: —

- [ ] V1d2a.T1: Scaffold and cross-lane fields (D380, D388, D389, D391; §F.1). New modules with only their `//!` doc and an inner build-up marker: `mod ignore_files;` (pin-toolkit `lib.rs`, portable, marker `V1d2a.T11`) and `mod project_env;` (pin-toolkit `lib.rs`, marker `V1d-2b`). Cross-lane fields in pin-core `plugin.rs`: `Selection.strict: bool` (`From<KindSet>` sets `true`; doc of §F.1); `ProjectEnv.units: Option<usize>`; `Plugin::resolve_use` gains `d: &Decision` (D389; default body unchanged). Every struct literal gains the field: `enable.rs` `selection()` gets `strict: true` (V1d2a.T16 replaces it); full `ProjectEnv {` literals (the implementer lists them with `grep -rnE 'ProjectEnv \{|Selection \{' crates`) get `units: None`. No behaviour change.
  Evidence (refactor): `TC plugin`, `TG project`, `TT enable` counts before = after; ZERO_A green.
  files: crates/pin-core/src/plugin.rs, crates/pin-toolkit/src/{lib.rs, ignore_files.rs, project_env.rs, enable.rs}, the literal sites the grep lists (tests included) · verify: V_CORE && V_GL && V_HELM && TT enable && DRIFT && ZERO_A · check: `grep -q '^mod ignore_files;' crates/pin-toolkit/src/lib.rs && grep -q '^mod project_env;' crates/pin-toolkit/src/lib.rs && grep -q 'pub strict: bool,' crates/pin-core/src/plugin.rs && grep -q 'pub units: Option<usize>,' crates/pin-core/src/plugin.rs && grep -q 'd: &Decision' crates/pin-core/src/plugin.rs` · depends: T0

**Fork A1** (orchestrator): GATE and DRIFT on `v1d2`, then four lane worktrees from `v1d2`: `.worktrees/v1d2-g` (Lane G), `-i` (I), `-k` (K), `-r` (R). §M lists the batches.

### Lane G — entry gates in the model (`.worktrees/v1d2-g`; ∥ I, K, R)

All tests of this lane are pipeline unit tests (`crates/pin-gitlab-ci/src/pipeline/mod.rs` tests, or `project.rs` tests where named) built on `MemFiles` and `GitlabCi::project` + `share` as in V1d-1's `project_model.rs`; shapes in §G.1. The model expectation is the share outcome of the definition's group (the pass in Part B turns it into a row).

- [ ] V1d2a.T2: R-3a: a conditional include that ADDS a `variables:` key to a job (D383; review-t45 R-3; §F.2). `merge.rs` `overridden` (l.218) walks only common keys; it also records each key a conditional include's job map adds under `variables:` (`Shadowed.added: Vec<Added { job, name, rel }>`). At close, for each `Added`, the definition the job scope would read without the include (global, `default:`) gains an `Occurrence { at: <each use in that job reading name>, what: "not overridden when <rel> does not match" }`.
  RED (pipeline unit):
  - `conditional_added_binding_blocks_outer` (P5 shape, §G.1): the group of `.gitlab-ci.yml`'s `TAG` is not resolvable: `share::check` yields `AlsoUsed` with what `not overridden when over.yml does not match`; no `Ok` group holds `TAG`.
  - guard `unconditional_added_binding_overrides`: the same shape with `over.yml` included without `rules:` → `job` reads `over.yml`'s `TAG` only; the global `TAG` group has only `other`'s use (V1d-1 behaviour unchanged).
  - `added_bindings_budget` (steps::budget): 2000 jobs × 50 added keys → ticks ≤ 4 × (jobs × keys + uses).
  Stub: `added` always empty. Planted: drop the occurrence push → `conditional_added_binding_blocks_outer` red. Size ≈ 40.
  files: crates/pin-gitlab-ci/src/pipeline/{merge.rs, occur.rs, mod.rs} · verify: TG conditional_added && TG added_bindings_budget && TG pipeline && ZERO_A · check: `grep -q 'fn conditional_added_binding_blocks_outer' crates/pin-gitlab-ci/src/pipeline/mod.rs && grep -q 'not overridden when' crates/pin-gitlab-ci/src/pipeline/occur.rs` · depends: T1

- [ ] V1d2a.T3: R-3b: a conditional include that ADDS a job key hiding a `default:` value (D383; §F.2). `Added` also records non-`variables` keys a conditional job map adds; for a key `default:` supplies (`image`, `services`, `before_script`, …, the `default:` keys the model already expands), every variable the `default:` value reads in that job's scope becomes an occurrence `not overridden when <rel> does not match` of the definition it resolves to.
  RED (pipeline unit):
  - `conditional_added_job_key_blocks_default` (§G.1 R-3b shape): `TAG`'s group is not resolvable (`AlsoUsed`, same what).
  - guard `default_value_used_by_jobs_without_key`: no conditional include → the `default:` image's uses per job as in V1d-1.
  Stub: non-variables keys ignored. Planted: skip the `default:` expansion for added keys → red. Size ≈ 35.
  files: crates/pin-gitlab-ci/src/pipeline/{merge.rs, occur.rs, mod.rs} · verify: TG conditional_added && TG pipeline && ZERO_A · check: `grep -q 'fn conditional_added_job_key_blocks_default' crates/pin-gitlab-ci/src/pipeline/mod.rs` · depends: T2

- [ ] V1d2a.T4: R-4: an alias read in an earlier pipeline (D384; review-t45 R-4; §F.3). The occurrence scan records each site read through an alias or `!reference` during the per-pipeline scan (`mod.rs:393`) instead of resolving it with `Defs::at_site` (`vars.rs:334`) in that pipeline only; `occur::close` (l.570) resolves the recorded reads against every pipeline's definitions after `freeze_shadowed` (`mod.rs:398`), as D368 does for conditional values.
  RED (pipeline unit):
  - `alias_read_in_earlier_pipeline_blocks` (P6 shape, §G.1): `f.yml`'s `TAG` group is blocked (`AlsoUsed` naming the matrix read in `f.yml`), in both root orders (`.gitlab-ci.yml` first; `other.yml` first).
  - guard: T45 H-1 shapes PA, PB, PG, PH still block (the existing tests of `at_site`).
  - `recorded_reads_budget` (steps::budget): 1000 pipelines × 100 aliases → ticks ≤ 4 × (reads + defs).
  Stub: recorded reads dropped. Planted: resolve the reads before the loop → `alias_read_in_earlier_pipeline_blocks` red (one order). Size ≈ 45.
  files: crates/pin-gitlab-ci/src/pipeline/{occur.rs, mod.rs}, crates/pin-gitlab-ci/src/vars.rs · verify: TG alias_read && TG recorded_reads_budget && TG pipeline && ZERO_A · check: `grep -q 'fn alias_read_in_earlier_pipeline_blocks' crates/pin-gitlab-ci/src/pipeline/mod.rs` · depends: T3

- [ ] V1d2a.T5: PI: an alias of a use site (D385; final-review T45 H-1 residual PI; §F.3). A use whose scalar carries an anchor that an alias (or `!reference`) reads anywhere else becomes `Err(Failed { reason: "the reference is also read through an alias at <f>:<l>", defs: <its composed defs>, .. })` (first other read by (file, line); the text through `share::clip`). The edit would change the other reader's bytes too (VD16 cannot see a non-use reader).
  RED (pipeline unit):
  - `alias_of_use_site_blocks` (§G.1 PI shape): the use at `a`'s image is `Err` with that reason; its defs (`REG`) keep `Failed.defs`, so `REG`'s group is not `Ok`.
  - guard `w4_services_alias_still_conflicts`: W3b/W4 (`services: [*img]`) keeps its V1d-1 outcome (both uses, same anchored scalar, rule 1/4 as before).
  - guard `anchor_without_alias_resolves`: `image: &i reg.example.com/app:$TAG` with no `*i` → the use is `Ok`.
  - `use_alias_scan_budget` (steps::budget): 5000 anchors × 5000 aliases → ticks ≤ 4 × (anchors + aliases).
  Stub: no use marked. Planted: skip the mark → `alias_of_use_site_blocks` red. Size ≈ 35.
  files: crates/pin-gitlab-ci/src/pipeline/{occur.rs, mod.rs} · verify: TG alias_of_use && TG w4_ && TG use_alias_scan_budget && ZERO_A · check: `grep -q 'fn alias_of_use_site_blocks' crates/pin-gitlab-ci/src/pipeline/mod.rs && grep -q 'is also read through an alias at' crates/pin-gitlab-ci/src/pipeline/occur.rs` · depends: T4

- [ ] V1d2a.T6: `project()` reads `Selection.strict` and `ProjectEnv.units`; the run-time claim invariant (D348, D386, D387; §F.4). `inputs_of` (`project.rs:339`) sets `no_match: if sel.strict { NoMatch::Strict } else { NoMatch::GitLab }`; `project` uses `project_within(…, env.units.unwrap_or(budget::MAX_UNITS))`; after `block_duplicates`, `enforce_claims` claims every per-file target whose value contains `$` (not `%NAME%`) and whose `(FileId, start)` is not claimed, adding a use `Err(Failed { reason: "internal: reference not modelled" })` at its site (the `MAX_INCLUDES` cut-off exception of D308 L7 stays: those targets are claimed by `claim_over` already). `NoMatch::GitLab` loses its build-up marker.
  RED (`project.rs` tests):
  - `lenient_selection_includes_nothing_for_no_match` (`sel.strict = false`, `include: 'ci/*.yml'` with no match, `job: {image: reg.example.com/app:$TAG}`, `TAG` global) → the use is `Ok`; `sel.strict = true` → as today (`Err`, no-match).
  - `units_from_env_cap_the_model` (`env.units = Some(1)`) → `exceeded`.
  - `unclaimed_dollar_target_becomes_internal_use` (unit on `enforce_claims` with a hand-built `Project` and one synthetic target) → claimed, one `Err` use with that reason.
  - guard `claim_invariant_over_corpus` (V1d-1's property) still green.
  Stub: `no_match` stays `Strict`. Planted: ignore `env.units` → `units_from_env_cap_the_model` red. Size ≈ 35.
  files: crates/pin-gitlab-ci/src/project.rs, crates/pin-gitlab-ci/src/pipeline/include.rs (marker only) · verify: TG project && ZERO_A · check: `grep -q 'fn units_from_env_cap_the_model' crates/pin-gitlab-ci/src/project.rs && grep -q 'fn enforce_claims' crates/pin-gitlab-ci/src/project.rs` · depends: T5

- [ ] V1d2a.T7: G1 replacement in the model: component entries with a computed host are uses in both forms (D409 part; V §16 C3b; §F.4). `include: [{component: $CI_SERVER_FQDN/g/p/name@1.2.0}]` (list form) and `include: {component: ${CI_SERVER_FQDN}/g/p/name@1.2.0}` (single-map form), and `$CI_SERVER_HOST`, are `Ok` uses with a `Computed` host part and claimed, so Part B's pass drops the per-file `templated host` target.
  RED (`project.rs` tests): `component_entries_claimed_in_both_forms` (three spellings × two forms). If the model covers every case at RED, the task is test-only and the commit says `guard: all six green at RED` (then no production change).
  Stub: —. Planted: skip the single-map form in the entry walk → red. Size ≤ 20.
  files: crates/pin-gitlab-ci/src/{project.rs, discover.rs} · verify: TG component_entries && TG project && V_GL && ZERO_A (lane end: also GATE) · check: `grep -q 'fn component_entries_claimed_in_both_forms' crates/pin-gitlab-ci/src/project.rs` · depends: T6

### Lane I — decision 7: ignore files (`.worktrees/v1d2-i`; ∥ G, K, R)

Tests are unit tests in the named file on scratch roots under `$CARGO_MANIFEST_DIR/.tmp/` that hold a `.git` directory (V1d-1 review L11: otherwise the host repository's `.gitignore` hides every file). FIFOs come from `rustix::fs::mknodat` (unix tests only).

- [ ] V1d2a.T8: `ignore_files::read_ignore`: the safe read (D381; §F.5). `pub(crate) fn read_ignore(path: &Path, follow: bool) -> Result<Option<String>, &'static str>`: unix: `open(path, RDONLY | NONBLOCK | CLOEXEC | (NOFOLLOW unless follow))`, `fstat` regular, size ≤ `IGNORE_MAX` (moved here from `project_files.rs:23`), read capped at `IGNORE_MAX + 1`; non-unix: `symlink_metadata` pre-check, then `File::open` + capped read (TOCTOU residual named in §J). `Ok(None)` = absent; reasons `a symbolic link`, `not a regular file`, `larger than 1 MiB`, `not readable` (any other open/read error), `not UTF-8`.
  RED (unit, `ignore_files.rs`):
  - `reads_regular`, `absent_is_none`;
  - `link_refused_unless_followed` (`follow = true` reads the target);
  - `fifo_refused_without_blocking` (returns within the test; no reader on the FIFO);
  - `huge_refused` (1 MiB + 1 byte); `exactly_one_mib_read`.
  Stub: `Ok(None)` always. Planted: open without `NONBLOCK` → `fifo_refused_without_blocking` hangs (timeout under `cargo test -- --test-threads=1` with the test's own 5 s watchdog thread) → red. Size ≈ 40.
  files: crates/pin-toolkit/src/ignore_files.rs · verify: TT ignore_files && ZERO_A · check: `grep -q 'pub(crate) fn read_ignore' crates/pin-toolkit/src/ignore_files.rs && grep -q 'fn fifo_refused_without_blocking' crates/pin-toolkit/src/ignore_files.rs` · depends: T1

- [ ] V1d2a.T9: `IgnoreSet`: per-directory matchers (D381; §F.5). `pub(crate) struct IgnoreSet` with `new(root: &Path, names: &'static [&'static str], git: bool) -> Self`; per directory (memoised in a `Mutex<HashMap<PathBuf, Option<Arc<Gitignore>>>>`) it reads each name with `read_ignore(…, follow = above the git root)` and builds a `Gitignore` with `GitignoreBuilder::new(dir)` + `add_line(Some(path), line)` per line; an invalid line becomes `ignore::Error::WithPath { path, err: WithLineNumber { line, err } }` in `errors()` (so `walk.rs`'s `issues` renders it as today, D236); a refused file becomes a `NotRead { path, reason }` in `not_read()` and is treated as absent.
  RED (unit, `ignore_files.rs`):
  - `dir_matcher_reads_lines`, `invalid_line_reported_with_number`, `refused_file_is_absent_and_listed`, `matcher_memoised_per_dir` (two lookups, one read: a read counter).
  Stub: no matcher. Planted: drop the memo → `matcher_memoised_per_dir` red. Size ≈ 45.
  files: crates/pin-toolkit/src/ignore_files.rs · verify: TT ignore_files && ZERO_A · check: `grep -q 'pub(crate) struct IgnoreSet' crates/pin-toolkit/src/ignore_files.rs && grep -q 'fn matcher_memoised_per_dir' crates/pin-toolkit/src/ignore_files.rs` · depends: T8

- [ ] V1d2a.T10: `IgnoreSet::ignored`: precedence and the git conditions (D381; §F.5). `pub(crate) fn ignored(&self, path: &Path, is_dir: bool) -> bool`: from the entry's directory up to the walk root's highest ancestor the crate would read (`parents`), first non-`None` match wins: per directory `.ignore` before `.gitignore`; then `<git root>/.git/info/exclude` (read with `read_ignore`, `follow = false`; a `.git` *file* (gitdir indirection) → not read, §J), then git's global excludes (`Gitignore::global()`, the host's file, links followed). `.gitignore`, `info/exclude` and global excludes only when `git` and inside a git repository (the crate's `require_git`).
  RED (unit, `ignore_files.rs`):
  - `oracle_equals_walkbuilder_on_safe_trees` (property over the table of §G.2: negation, anchored, dir-only, nested `.gitignore`, `.ignore` over `.gitignore`, `info/exclude`, nested repository, outside a repository, `gitignore` on/off): the set of files a `WalkBuilder` with walk.rs's options lists = the set `IgnoreSet` keeps (oracle = the `ignore` crate at `$B`'s options).
  - `ignore_overrides_gitignore`, `deeper_negation_wins`, `outside_repo_reads_only_dot_ignore`.
  Stub: `ignored` = `false`. Planted: swap `.ignore`/`.gitignore` precedence → oracle red. Size ≈ 45.
  files: crates/pin-toolkit/src/ignore_files.rs · verify: TT ignore_files && ZERO_A · check: `grep -q 'fn oracle_equals_walkbuilder_on_safe_trees' crates/pin-toolkit/src/ignore_files.rs` · depends: T9

- [ ] V1d2a.T11: `walk.rs` reads ignore files through `IgnoreSet` (D381; outline item 20; §F.5). `walk(dir, gitignore)` (l.146) builds `WalkBuilder` with `.ignore(false).git_ignore(false).git_global(false).git_exclude(false).parents(false).hidden(false)` and a `filter_entry` that skips `.git` and every entry `IgnoreSet::ignored` (names `[".ignore", ".gitignore"]`, `git = gitignore`); `errors()` go through `issues` as before; every `NotRead` becomes a `WalkWarning { file: shown(path), line: None, message: "ignore file not read (<reason>)" }`, once per path. The marker of `ignore_files.rs` goes.
  RED (unit, `walk.rs`):
  - `linked_gitignore_is_absent_with_warning` (in-repo `.gitignore` → symlink to a file ignoring `*.yml`): the `.yml` files are listed, one warning `ignore file not read (a symbolic link)`, no error.
  - `fifo_ignore_does_not_hang` (`.ignore` FIFO) → walk returns, warning `not a regular file`.
  - `huge_gitignore_is_absent_with_warning`.
  - guard `linked_global_ignore_above_root_followed` (a linked `.gitignore` above the git root, outside the repo: still read; T43 M5's dotfile-manager case).
  - guards: `root_walk_respects_gitignore_and_hidden` (l.509), `git_exclude_follows_the_flag` (l.573), `no_gitignore_lists_ignored_files` (l.600), `dot_ignore_still_hides_without_gitignore` (l.631) and every other walk test unchanged.
  Stub: warnings dropped. Planted: keep `.git_ignore(gitignore)` (crate reads the link) → `linked_gitignore_is_absent_with_warning` red. Size ≈ 35. **Behaviour change** (listed in §D.1a and README, V1d2a.T28): before, a linked in-repo ignore file was followed, a FIFO hung the walk, a huge file was read.
  files: crates/pin-toolkit/src/{walk.rs, ignore_files.rs} · verify: TT walk && TT walk_scope && V_TK && ZERO_A · check: `grep -q 'fn linked_gitignore_is_absent_with_warning' crates/pin-toolkit/src/walk.rs && grep -q 'ignore file not read' crates/pin-toolkit/src/walk.rs` · depends: T10

- [ ] V1d2a.T12: `FsFiles` lists through `IgnoreSet`; R-6 (D381, D382; review-t45 R-6; §F.5). `list()` (`project_files.rs:184`) uses `IgnoreSet` (names `[".gitignore"]`, `git = true`; `.ignore(false)` stays, review L11) in its `filter_entry`; `unsafe_ignore`, `refused`, `unsafe_ignore_up` and their "refuse the listing" branches go (their reasons live in `read_ignore`); a refused file is absent and recorded: `pub(crate) fn not_read(&self) -> Vec<NotRead>`. The listing is incomplete only for an unreadable entry or the `caps.listed` cap.
  RED (unit, `project_files.rs`):
  - `fs_glob_listing_cap_marks_incomplete` (R-6: `caps.listed = 3`, 5 files) → `rels` empty **and** `incomplete == true`.
  - `fs_glob_unreadable_dir_marks_incomplete` (a `0o000` directory) → `incomplete == true`, the other files listed.
  - `fs_glob_reads_around_unsafe_gitignore` replaces `fs_glob_refuses_unsafe_gitignore` (≈ l.957; **existing test changed**, decision 7 / D382: the unsafe file is now absent, not a refusal): the files it would hide are listed, `incomplete == false`, `not_read()` names the file and reason.
  - guard: every other `fs_*` test and `files_contract` on `FsFiles` unchanged.
  Stub: `not_read()` empty. Planted: return `(Vec::new(), false)` at the cap → `fs_glob_listing_cap_marks_incomplete` red (R-6's plant). Size ≈ 30 (net negative: the refusal branches go).
  files: crates/pin-toolkit/src/project_files.rs · verify: TT project_files && V_TK && ZERO_A (lane end: also GATE) · check: `grep -q 'fn fs_glob_listing_cap_marks_incomplete' crates/pin-toolkit/src/project_files.rs && grep -q 'pub(crate) fn not_read' crates/pin-toolkit/src/project_files.rs` · depends: T11

### Lane K — settings (`.worktrees/v1d2-k`; ∥ G, I, R)

Each key task updates, as the existing tests demand: the `KEYS` row (pin-core `keys.rs`), the toolkit config parsers (`config/{env,global,repo,mod}.rs`), `cli.rs`, `show.rs`, the committed schemas (`crates/pin-toolkit/schemas/{global,repo}.schema.json`, regenerated by the schema test's documented command), and the README keys table between `<!-- keys:begin -->`/`<!-- keys:end -->` plus the settings reference and environment sections (`readme_keys.rs`). Existing tests that enumerate keys or env names (`env_names_are_the_known_set` `keys.rs:1077`, `flags_follow_leaf_rule` l.1171, `key_names.rs`, `readme_keys.rs`) change by the new names only; each commit names them (reason: D288/D349/D387).

- [ ] V1d2a.T13: `variables` pair: key row, env, flags (D288, D388; P §9.5; §F.6). `name::VARIABLES = "variables"`, `Kind::Bool`, `Dflt::Bool(true)`, layers `E.or(C)`, `Show::Hidden` (no file key, VD31), `.env("PIN_TOOLKIT_VARIABLES")` (parsed like `PIN_TOOLKIT_GITIGNORE`, D63), `.flags(&["--variables", "--no-variables"])` (a pair, P l.2464); `cli.rs` pair as `--gitignore` (l.179–182, l.433).
  RED (unit): `variables_env_parses_like_gitignore` (`false`, `0`, `true`, junk → config error naming the variable), `variables_flag_pair` (`--no-variables` → `false`; last wins as for other pairs), the leaf rule test.
  Stub: env ignored. Planted: parse the env as presence-only → `variables_env_parses_like_gitignore` red. Size ≈ 25.
  files: crates/pin-core/src/keys.rs, crates/pin-toolkit/src/{cli.rs, config/env.rs, config/mod.rs}, crates/pin-toolkit/tests/key_names.rs, README.md · verify: TC keys && TT key_names && TT readme_keys && TT config && ZERO_A · check: `grep -q 'PIN_TOOLKIT_VARIABLES' crates/pin-core/src/keys.rs && grep -q '"--no-variables"' crates/pin-core/src/keys.rs` · depends: T1

- [ ] V1d2a.T14: `--no-variables` adds two rules at its layer (PT-C14; P §9.5; §F.6). `variables = false` from env (cli) adds `where = "variable", style = "off"` and `where = "variable-part", style = "off"` to the effective rules at the env (cli) layer, labels `PIN_TOOLKIT_VARIABLES` (`--no-variables`); `true` adds nothing. `config show` lists them as `pin.rules[i]` with origin `env`/`cli` (`show.rs:207`).
  RED: `config_show_no_variables` (PT-C14; `tests/config_layers.rs`): `--no-variables` → two rules, origin `cli`, label `--no-variables`; `PIN_TOOLKIT_VARIABLES=false` → origin `env`; `PIN_TOOLKIT_VARIABLES=true` → none. `no_variables_rule_labels` (unit: `Decision.rule` = `--no-variables` for a variable subject). Guard `no_variables_changes_no_literal_row` (binary: the drift corpus with and without `--no-variables`: stdout, exit code, files byte-identical; Part A has no variable pass).
  Stub: rules not added. Planted: add them at the repo layer → origin red. Size ≈ 30. `config show` change: listed in §D.1a.
  files: crates/pin-toolkit/src/{config/mod.rs, show.rs}, crates/pin-toolkit/tests/config_layers.rs · verify: TT config_show && TT no_variables && ZERO_A · check: `grep -q 'fn config_show_no_variables' crates/pin-toolkit/tests/config_layers.rs && grep -q 'fn no_variables_changes_no_literal_row' crates/pin-toolkit/tests/config_layers.rs` · depends: T13

- [ ] V1d2a.T15: `strict-resolution` global key (D349, D388; §F.6). `name::STRICT_RESOLUTION = "strict-resolution"`, `Kind::Bool`, `Dflt::Bool(true)`, layers GREC, env `PIN_TOOLKIT_STRICT_RESOLUTION`, flags `--strict-resolution`/`--no-strict-resolution`, `Class::Guard`, `guard = true` (a weaker env/CLI value is named, D128). Global and repo file keys; schema; `config show` line `strict-resolution = true`.
  RED: `strict_resolution_layers` (unit: G false, R true → true; C false beats R true), `strict_resolution_weaker_value_named` (the D128 guard message names the env/CLI layer), schema and README tests.
  Stub: key parsed, value ignored. Planted: drop `guard = true` → `strict_resolution_weaker_value_named` red. Size ≈ 25.
  files: crates/pin-core/src/keys.rs, crates/pin-toolkit/src/{cli.rs, show.rs, config/{env,global,repo,mod,schema}.rs}, crates/pin-toolkit/schemas/{global,repo}.schema.json, crates/pin-toolkit/tests/config_layers.rs, README.md · verify: TC keys && TT config && TT readme_keys && TT schema && ZERO_A · check: `grep -q 'PIN_TOOLKIT_STRICT_RESOLUTION' crates/pin-core/src/keys.rs && grep -q 'strict-resolution' crates/pin-toolkit/schemas/global.schema.json` · depends: T14

- [ ] V1d2a.T16: `plugins.gitlab-ci.strict-resolution` and the effective value → `Selection.strict` (D349, D388; §F.6). Plugin key: global and repository layers (group config folds into the repository layer, PG2), no env, no flag. Effective value per plugin: the value from the highest layer of the two keys; on the same layer the plugin key wins (D349). `enable.rs` `selection()` fills `strict` with it.
  RED (unit, `enable.rs` tests): `strict_effective_value_table` (§G.3: 8 rows of layer combinations → expected), `selection_carries_strict`.
  Stub: global key only. Planted: plugin key always wins → the "CLI `--no-strict-resolution` vs repo plugin `true`" row red. Size ≈ 30. `config show` change: `[plugins.gitlab-ci] strict-resolution` line when set (§D.1a).
  files: crates/pin-core/src/keys.rs, crates/pin-toolkit/src/{enable.rs, show.rs, config/{global,repo,mod,schema}.rs}, crates/pin-toolkit/schemas/{global,repo}.schema.json, README.md · verify: TT enable && TT config && TT readme_keys && ZERO_A · check: `grep -q 'fn strict_effective_value_table' crates/pin-toolkit/src/enable.rs` · depends: T15

- [ ] V1d2a.T17: `limits.project-units` (D387, D388; outline §5 T45; §F.6). `name::LIMITS_PROJECT_UNITS`, `int(MIN_PROJECT_UNITS, MAX_PROJECT_UNITS)` = `[100_000, 20_000_000]` (§L L2), `Dflt::Int(DEFAULT_PROJECT_UNITS)` with `pub const DEFAULT_PROJECT_UNITS: usize = 2_500_000` in `keys.rs` (V1d2a.T24 raises it), layers GEC (global only, `[limits]` `global.rs:230`), env `PIN_TOOLKIT_PROJECT_UNITS`, flag `--project-units`, `Class::Resource`. `config show` `[limits]` gains `project-units = 2500000` (`show.rs:417`).
  RED (`tests/limits.rs`): `project_units_bounds_checked` (0, 99 999 and 20 000 001 → config error, exit 2; the bounds accepted), `project_units_global_only` (repo file → the existing global-only error text), `config_show_project_units`.
  Stub: no bounds. Planted: drop the lower bound → red. Size ≈ 25.
  files: crates/pin-core/src/keys.rs, crates/pin-toolkit/src/{cli.rs, show.rs, config/{env,global,schema}.rs}, crates/pin-toolkit/schemas/global.schema.json, crates/pin-toolkit/tests/limits.rs, README.md · verify: TC keys && TT limits && TT readme_keys && V_TK && ZERO_A (lane end: also GATE) · check: `grep -q 'pub const DEFAULT_PROJECT_UNITS: usize' crates/pin-core/src/keys.rs && grep -q 'PIN_TOOLKIT_PROJECT_UNITS' crates/pin-core/src/keys.rs` · depends: T16

### Lane R — plugin plans (`.worktrees/v1d2-r`; ∥ G, I, K)

- [ ] V1d2a.T18: `oci::plan_image` (D389; outline item 1; §F.7). `pub async fn plan_image(ctx: &Ctx, r: &ImageRef, d: &Decision, composed: &str) -> Plan` in `oci/decide.rs` next to `pin_inline_image` (l.195, untouched): `d.style == Off` → skipped `pinning off by {rule}`; else `decide_image(ctx, r, d)`: `Current` → `Ok`, no edit; `Pin` → `TextEdit { range: end..end, with: "@sha256:<d>" }`; `Repin` → replace the digest range, reason and notice kept; `Update` → replace the tag range (and digest) as `splice_update` does; an error → unresolved with its reason. Ranges are in `composed` coordinates; the pass routes them (Part B).
  RED (unit, `oci/decide.rs`):
  - `plan_image_matches_inline` (property over the cases of the existing `pin_inline_image` tests: applying the plan's edits to the unquoted value = `pin_inline_image`'s new token unquoted; same status, reason, notice);
  - `plan_image_off_is_skipped`, `plan_image_update_edits_tag_range`.
  Stub: status `Ok`, no edits. Planted: insert the digest at `0` → property red. Size ≈ 45.
  files: crates/pin-core/src/oci/decide.rs · verify: TC plan_image && TC decide && ZERO_A · check: `grep -q 'pub async fn plan_image' crates/pin-core/src/oci/decide.rs && grep -q 'fn plan_image_matches_inline' crates/pin-core/src/oci/decide.rs` · depends: T1

- [ ] V1d2a.T19: `GitlabCi::resolve_use`, images (D389; §F.7). `resolve_use(ctx, u, p, d)` overrides the default: `Parsed::Image(r)` → `plan_image(ctx, r, d, &composed)` with `composed = u.value.as_ref().map(Composed::text)`; any other arm keeps `unresolved (internal: no project policy)` until T20/T21.
  RED (`crates/pin-gitlab-ci/tests/resolve_use.rs`, fakes from `tests/common`): `resolve_use_pins_image` (`TAG` use `reg.example.com/app:$TAG` → one insertion at the composed end with the fake's digest), `resolve_use_update_moves_tag`, `resolve_use_off_skips_without_request` (fake registry sees no request).
  Stub: default plan. Planted: pass `Decision` with `style = Off` ignored → `resolve_use_off_skips_without_request` red. Size ≈ 20.
  files: crates/pin-gitlab-ci/src/lib.rs, crates/pin-gitlab-ci/tests/resolve_use.rs · verify: TG resolve_use && ZERO_A · check: `grep -q 'async fn resolve_use' crates/pin-gitlab-ci/src/lib.rs && grep -q 'fn resolve_use_pins_image' crates/pin-gitlab-ci/tests/resolve_use.rs` · depends: T18

- [ ] V1d2a.T20: components with a computed host (N8, D390; §F.7). `policy.rs` `resolve_component` (l.349) splits into `component_plan(ctx, at: (&str, usize), parts: &ComponentParts, d: &Decision) -> Plan` (the decide + API lookup, the edit `@<sha40>` at the version range, `Plan.comment = Some(" # <version>")`) and the per-file wrapper (output unchanged: snapshots, SNAP0). `resolve_use`'s `Parsed::Component(parts)` → `component_plan`. A computed host (`$CI_SERVER_FQDN` → `parts.host` from `parse_use` with `env`) takes the same `decide(…, COMPONENT, Some(&parts.host), …)` path, hence the same host gate (`gitlab-hosts`) and the same credential lookup by host as a literal host (N8).
  RED (`tests/resolve_use.rs`): `computed_host_component_uses_host_credentials` (the GitLab fake requires the token configured for `gitlab.example.com`; a computed-host use resolves with it), `computed_host_not_in_gitlab_hosts_skipped_like_literal` (same reason text as the literal spelling), guard: per-file component snapshots unchanged.
  Stub: `component_plan` unresolved. Planted: look credentials up by the literal text of the host part → red. Size ≈ 40.
  files: crates/pin-gitlab-ci/src/{policy.rs, lib.rs}, crates/pin-gitlab-ci/tests/resolve_use.rs · verify: TG resolve_use && TG policy && V_GL && ZERO_A · check: `grep -q 'fn component_plan' crates/pin-gitlab-ci/src/policy.rs && grep -q 'fn computed_host_component_uses_host_credentials' crates/pin-gitlab-ci/tests/resolve_use.rs` · depends: T19

- [ ] V1d2a.T21: includes (D390; V §5.5 table; §F.7). `resolve_include` (l.423) splits likewise into `include_plan(ctx, at, host, project, reference, d) -> Plan` (edit of the `ref:` range to `<sha40>`, `Plan.comment = Some(" # <ref>")`); `resolve_use`'s `Parsed::Include { .. }` → `include_plan`.
  RED (`tests/resolve_use.rs`): `resolve_use_pins_include_ref` (`{project: $CI_PROJECT_NAMESPACE/shared, ref: v1.2.3}` → edit `<sha40>` on the ref range, comment ` # v1.2.3`), `include_off_skipped`.
  Stub: unresolved. Planted: comment omitted → red. Size ≈ 30.
  files: crates/pin-gitlab-ci/src/{policy.rs, lib.rs}, crates/pin-gitlab-ci/tests/resolve_use.rs · verify: TG resolve_use && V_GL && ZERO_A (lane end: also GATE) · check: `grep -q 'fn include_plan' crates/pin-gitlab-ci/src/policy.rs && grep -q 'fn resolve_use_pins_include_ref' crates/pin-gitlab-ci/tests/resolve_use.rs` · depends: T20

**Join A1** (orchestrator): merge Lanes G, I, K, R into `v1d2`; GATE, DRIFT, ZERO_A; remove the four worktrees, branches and target directories.

- [ ] V1d2a.T22: CHECKPOINT REVIEW (review card, Sonnet high, read-only). Diff `$B..v1d2` after Join A1 against Lanes G/I/K/R's tasks, §C D381–D390 and §F: entry gates (P5, R-3b, P6, PI shapes reproduce the red when the fix is reverted in a scratch copy under `.tmp/`), decision 7 oracle coverage, keys vs P §9.5 and D349, `plan_image` property. Output `…/2026-11-27-v1d2/checkpoint-review-2a.md`; high findings become fix tasks before Fork A2.
  files: none · verify: — · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-27-v1d2/checkpoint-review-2a.md` · depends: Join A1

**Fork A2** (orchestrator): two lane worktrees from `v1d2`: `.worktrees/v1d2-u` (Lane U), `-e` (E).

### Lane U — memory-honest budget units (`.worktrees/v1d2-u`; ∥ E)

- [ ] V1d2a.T23a: The memory harness and weights for parse nodes and long keys (D387; final-review M-2; D366 amended T45; §F.8). New integration test `crates/pin-gitlab-ci/tests/budget_memory.rs` with a counting `#[global_allocator]` (peak live bytes, one test thread) runs `GitlabCi::project` with `ProjectEnv { units: Some(cap), .. }` on the shapes of §G.4 (flat, extends-heavy, merge fan-out, long keys, four flow sequences), each sized to exceed `cap = 400_000`, and asserts `peak − baseline ≤ 55 × cap` (baseline: the loaded texts). Weights in `budget.rs`: `NODE_UNITS` and the key/copy charge (`units(bytes)` split into `copy_units` and `key_units` where the measured cost differs) so the property holds.
  RED: `hostile_shapes_cost_at_most_55_bytes_per_unit` (red today: 130–170 B/unit for fan-out, long keys, flow sequences; D366 amended). Guards: `realistic_project_fits_half_the_budget` (`mod.rs:981`), `extends_heavy_project_fits_half_the_budget` (l.1097) at the current `MAX_UNITS` (both may go red: then T23b, not a guard change, decides).
  Stub: weights unchanged. Planted: `NODE_UNITS = 1` → red. Size ≈ 35; if the merge copies need their own charge, the call-site part is T23b.
  files: crates/pin-gitlab-ci/src/pipeline/budget.rs, crates/pin-gitlab-ci/src/pipeline/{load.rs, value.rs}, crates/pin-gitlab-ci/tests/budget_memory.rs · verify: `INSTA_UPDATE=no cargo test -p pin-gitlab-ci --test budget_memory -- --test-threads=1` && TG budget && ZERO_A · check: `grep -q 'fn hostile_shapes_cost_at_most_55_bytes_per_unit' crates/pin-gitlab-ci/tests/budget_memory.rs && grep -q 'global_allocator' crates/pin-gitlab-ci/tests/budget_memory.rs` · depends: Join A1, T22

- [ ] V1d2a.T23b: Weights for merge copies (D387; §F.8). Only if T23a measured the merge fan-out above 55 B/unit with node/key weights alone: the copy sites in `merge.rs`/`vars.rs`/`occur.rs`/`mod.rs` spend `copy_units`. Else this task records "not needed" in T23a's commit and is ticked without a commit.
  RED: the fan-out row of `hostile_shapes_cost_at_most_55_bytes_per_unit`. Planted: copy sites back on `units` → red. Size ≈ 30.
  files: crates/pin-gitlab-ci/src/pipeline/{merge.rs, mod.rs, occur.rs}, crates/pin-gitlab-ci/src/vars.rs · verify: same as T23a && TG pipeline · check: `grep -q 'fn copy_units' crates/pin-gitlab-ci/src/pipeline/budget.rs` · depends: T23a

- [ ] V1d2a.T24: Raise the default; one source (D387; §F.8). `DEFAULT_PROJECT_UNITS` (pin-core `keys.rs`) = ⌊500 MB / (measured max B/unit) / 0.5 M⌋ × 0.5 M (expected ≈ 9 M; the commit body carries the table); `budget::MAX_UNITS = pin_core::keys::DEFAULT_PROJECT_UNITS`. Release timing at the cap ≲ 5 s for every §G.4 shape (`cargo test --release -p pin-gitlab-ci --test budget_memory -- --ignored timing_at_cap`, output in the commit body).
  RED: `extends_heavy_2mb_fits_with_headroom` (12 000-job extends-heavy ≈ 2 MB ≤ 0.8 × `MAX_UNITS`; red at 2.5 M). Guards: T23a's property at the new cap ratio; the two `…_fits_half_the_budget` guards; `config_show_project_units` (derives the default from the constant, a property, not a literal).
  Stub: —. Planted: `MAX_UNITS` back to 2.5 M → red. Size ≈ 10. Behaviour: none in Part A (no project model in the run); Part B's limit text in README.
  files: crates/pin-core/src/keys.rs, crates/pin-gitlab-ci/src/pipeline/{budget.rs, mod.rs}, crates/pin-gitlab-ci/tests/budget_memory.rs, README.md (keys table default) · verify: TG budget && `INSTA_UPDATE=no cargo test -p pin-gitlab-ci --test budget_memory -- --test-threads=1` && TT readme_keys && TT limits && ZERO_A (lane end: also GATE) · check: `grep -q 'fn extends_heavy_2mb_fits_with_headroom' crates/pin-gitlab-ci/tests/budget_memory.rs && grep -q 'MAX_UNITS: usize = pin_core::keys::DEFAULT_PROJECT_UNITS' crates/pin-gitlab-ci/src/pipeline/budget.rs` · depends: T23b

### Lane E — the `ProjectEnv` builder (`.worktrees/v1d2-e`; ∥ U)

- [ ] V1d2a.T25: `project_env::build` (D391; outline item 2; §F.9). `pub(crate) fn build(root: &Path, gitlab: &GitlabEnv, hosts: &[String], origin: Option<Remote>, units: usize) -> ProjectEnv`: `git_root = root`; `gitlab_primary`/`gitlab_explicit` from the run's GitLab env (the source `Ctx::gitlab_primary`, `run.rs:1372`, reads); `gitlab_hosts` = the project's effective `plugins.gitlab-ci.gitlab-hosts` **in config order** (D339; not `ProjectSettings.hosts`, a `BTreeSet`); `origin` = the project's remote (as `own_path` uses); `units = Some(units)` from `limits.project-units`; `registry_image = None` (the pass's pre-scan fills it).
  RED (unit, `project_env.rs`): `hosts_in_config_order` (repo `["b.example", "a.example"]` → that order), `units_from_limits`, `primary_and_explicit_from_env`, `origin_from_remote`.
  Stub: `ProjectEnv::default()`. Planted: sort the hosts → `hosts_in_config_order` red. Size ≈ 35.
  files: crates/pin-toolkit/src/project_env.rs · verify: TT project_env && V_TK && ZERO_A (lane end: also GATE) · check: `grep -q 'pub(crate) fn build' crates/pin-toolkit/src/project_env.rs && grep -q 'fn hosts_in_config_order' crates/pin-toolkit/src/project_env.rs` · depends: Join A1, T22 (the pre-scan that fills `registry_image` is V1d2b.T16)

**Join A2** (orchestrator): merge Lanes U and E; GATE, DRIFT, ZERO_A; remove the worktrees, branches and target directories.

### Serial close (on `v1d2`)

- [ ] V1d2a.T26: SECURITY REVIEW (review card, Opus read-only: `model: "anthropic/claude-opus-5-5"`). Scope: decision 7 (`read_ignore` open flags, FIFO/device/huge/link, `follow` only above the git root, the non-unix TOCTOU fallback, `.git` file → `info/exclude` not read, host global excludes, the oracle's coverage), `FsFiles` after D382 (what a now-absent unsafe ignore file exposes to globs), the entry gates against the V1d-1 shapes (W1–W5, T45 H-1 PA–PH, PI, H-2, R-1–R-4), the units property (can a shape beat 55 B/unit: fan-out × long keys, deep flow nesting), `component_plan` credentials (N8: no token sent to a host the literal spelling would not get one for), `plan_image` (D78: digest only from `decide_image`). Output `…/2026-11-27-v1d2/security-review-2a.md`; high findings become fix tasks (T26a…) before T27.
  files: none · verify: — · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-27-v1d2/security-review-2a.md` · depends: Join A2

- [ ] V1d2a.T27: ACCEPTANCE SWEEP 2a. Re-plant every planted violation of Part A (T2–T25; list in the log) in a scratch commit, confirm red, revert. Run GATE, NIX, DRIFT, ZERO_A, LEGS, BUILDS. `grep -rn 'build-up: V1d2a\.' crates` is empty; `build-up: V1d-2b` markers listed. Log `…/2026-11-27-v1d2/acceptance-2a.md` (commands, counts per crate vs the V1d-1 close-out counts, each plant → red).
  files: none · verify: GATE && NIX && DRIFT && ZERO_A · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-27-v1d2/acceptance-2a.md` · depends: T26

- [ ] V1d2a.T28: README "Behaviour changes (V1d)", Part A entry (outline item 20, decision 7 half; §D.1a). After the `(M-R)` paragraph (README l.704–864): **Behaviour changes (V1d).** Ignore files: an in-repo `.gitignore`/`.ignore` (and `.git/info/exclude`) that is a symlink, a FIFO/device, unreadable or larger than 1 MiB is not read; it is treated as absent (as git ≥ 2.32 does for links) and the run prints `pin-toolkit: warning: <path>: ignore file not read (<reason>)`; no error, no exit 2, no directory is skipped (before: a FIFO hung the walk, a huge or linked file was read). Normal trees are unchanged; a linked global ignore file above the git root is still followed. New settings: `--variables`/`--no-variables` (`PIN_TOOLKIT_VARIABLES`), `strict-resolution` (+ `plugins.gitlab-ci.strict-resolution`; not P's rejected `--strict`, PN3) and `limits.project-units`, which the variable pass (V1d-2b) reads; until then they are shown and validated and change no output. Settings reference entries say the same.
  RED: `readme_behaviour_v1d_mentions_ignore_warning` (`tests/readme_keys.rs`: the entry contains the warning format verbatim). Planted: a different reason wording → red. Size: docs.
  files: README.md, crates/pin-toolkit/tests/readme_keys.rs · verify: TT readme && ZERO_A · check: `grep -q 'Behaviour changes (V1d)' README.md && grep -q 'ignore file not read' README.md` · depends: T27

- [ ] V1d2a.T29: CLOSE-OUT 2a. Main spec §12: rows D380–D391 (from §C, rationale and rejected alternatives verbatim); amend D357 (M5: decision 7, D382), D366 (memory-honest units, the new default, the table of T23a/T24), D348 (the key exists: D349 shape built). §14.1: bullet "V1d-2a close-out" (gate counts, what Part B inherits: build-up markers, `resolve_use`, `project_env::build`, `not_read()`). V spec §9: `--variables` pair (P §9.5 l.2464). `docs/plans/v1d-outline.md`: Part A items marked done with pointers. SPEC0 ends here.
  files: docs/superpowers/specs/{2026-11-09-pin-toolkit-design.md, 2026-11-12-variable-resolution-design.md}, docs/plans/v1d-outline.md · verify: GATE · check: `grep -q '| D391 |' docs/superpowers/specs/2026-11-09-pin-toolkit-design.md && grep -q 'V1d-2a close-out' docs/superpowers/specs/2026-11-09-pin-toolkit-design.md` · depends: T28

- [ ] V1d2a.T30: FINAL REVIEW 2a (review card, Opus read-only: `model: "anthropic/claude-opus-5-5"`). Diff `$B..v1d2` against this plan's Part A, §C, §D.1a, the outline, the V1d-1 reviews' open items (R-3, R-4, R-6, PI, M-2, L-2, L-4) and the principles (zero drift outside §D.1a; mergeable alone). Output `…/2026-11-27-v1d2/final-review-2a.md`; verdict approve / approve-with-fixes / reject. High findings block the owner's merge of `v1d2`.
  files: none · verify: — · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-27-v1d2/final-review-2a.md` · depends: T29

# Part B — V1d-2b: the pass (branch `v1d2b`)

## V1d-2b: the project pass, its rows and its acceptance (V §5.4 steps 3–10 without 4a) (≈ 740 production lines, ≈ 3400 test lines; 41 tasks T0–T39 with the split T1a/b). (branch: v1d2b; depends: V1d-2a)

Acceptance:
- Pass unit (pin-core `run/pass.rs` + `run/pass/*.rs`): every step of §5.4 3–10 (without 4a) on a fake plugin over `MemFiles`; VD15 (one semaphore per plugin pass); post-check (VD16) with its second round and the exceeded case (D397); touching splices (N1); rows (placement, order, `variable`/`uses`, VD30 suffix escaped, clip); orphans; pre-scan (D320, L10). Every walk has a budget test (§K R3).
- Library flow (`crates/pin-gitlab-ci/tests/pass_flow.rs`): `run_project_in` with the real plugin reproduces S1, S3, S4, S7 and the VD16 property over the fixture corpus.
- Binary: every S-scenario and §6.8 row assigned to V1d-2 (§E) at `crates/pin-toolkit/tests/variables_{groups,sources}.rs`; the adversarial lane (`variables_adversarial.rs`) writes files and checks bytes for every route class and every V1d-1 high finding; S14 (variables-free corpus byte-identical), S15 (fixpoint, D293).
- Output changes only as inventoried: VAR0 green from V1d2b.T21 on; drift corpus 1 byte-identical; corpus 2 recorded once in V1d2b.T33.
- Timing: the 2 MB extends-heavy config with variables runs within the D408 budget (V1d2b.T34).
- Security review (T35) without open high finding; GATE and NIX green at T36; final review (T39, Opus) approves.

### Lane 0 — inventory refresh, scaffold, snapshot inventory (serial, first, on `v1d2b`)

- [ ] V1d2b.T0: INVENTORY REFRESH (orchestrator with a planner card, docs only). Record `B2` (the hash of `v1d2` after V1d2a.T30, or after the owner's merge if it is squashed: then `B2` = that `main` commit and `v1d2b` starts there) in the Invariants. Regenerate §A.3 (the touch points of Part B, file:line at `B2`) with the grep list of §A.3; amend every Part B task whose file, function or line moved; carry Part A's review findings that target Part B (T22/T26/T30 reviews) into the "Plan review fixes" table. If a task's scope changes beyond file:line, the orchestrator asks for a delta plan review (Opus) before T1.
  files: docs/plans/v1d2-pass.md · verify: — · check: `grep -q '^- Base commits' docs/plans/v1d2-pass.md && ! grep -q 'B2=<v1d2 head' docs/plans/v1d2-pass.md` · depends: V1d2a.T30

- [ ] V1d2b.T1a: Scaffold B, types and entry (D392; §F.10). pin-core: `run.rs` declares `mod pass;`; `run/pass.rs` (inner build-up marker `V1d2b.T21`) declares `mod decide; mod route; mod post; mod rows; mod prescan;` (files `run/pass/*.rs`, each with its `//!` doc) and holds the cross-lane types `PassIn`, `PassOut`, `Planned` (+ `Planned::plain`), `UseState`, `GroupPlan`, `Routed`, plus `#[cfg(test)] pub(crate) mod steps` (`tick`, `budget`, as `pipeline/value.rs:121`). `plugin.rs`: `DynPlugin::plan_project` and the blanket impl calling `pass::plan` (stub: `None`). No behaviour change. Size ≈ 40.
  Evidence (refactor): test counts before = after; ZERO_B green.
  files: crates/pin-core/src/{run.rs, plugin.rs, run/pass.rs, run/pass/{decide,route,post,rows,prescan}.rs} · verify: V_CORE && V_GL && DRIFT && ZERO_B · check: `grep -q '^mod pass;' crates/pin-core/src/run.rs && grep -q 'fn plan_project' crates/pin-core/src/plugin.rs && grep -q 'pub struct Planned' crates/pin-core/src/run/pass.rs` · depends: T0

- [ ] V1d2b.T1b: Scaffold B, step stubs and test files (D392, D393; §F.10, §F.14). The typed, `todo!()`-free stubs of every step function of §F.10 in `run/pass/*.rs` and the driver body of `pass::plan` returning `None` (signatures binding for Lanes P, T, W, F). Toolkit test files with doc and `mod support;`: `tests/variables_adversarial.rs`, `tests/variables_groups.rs`, `tests/variables_sources.rs`, `tests/variables_timing.rs`; `tests/support/mod.rs` gains the shared helpers of §F.14 (`digest_of`, `assert_no_wrong_digest`, `run_pass_repo`) with their own unit tests (`assert_no_wrong_digest_rejects_foreign_digest`, `…_rejects_unlisted_change`, `…_accepts_listed_pin`). No behaviour change. Size ≈ 35 production (+ ≈ 120 test-support lines).
  RED: the helper tests against a stub `assert_no_wrong_digest` that accepts everything → `assert_no_wrong_digest_rejects_foreign_digest` red. Planted: compare digests by prefix only → red.
  files: crates/pin-core/src/run/{pass.rs, pass/{decide,route,post,rows,prescan}.rs}, crates/pin-toolkit/tests/{variables_adversarial.rs, variables_groups.rs, variables_sources.rs, variables_timing.rs, support/mod.rs} · verify: V_CORE && V_TK && DRIFT && ZERO_B · check: `grep -q 'pub fn assert_no_wrong_digest' crates/pin-toolkit/tests/support/mod.rs && grep -q 'fn edits' crates/pin-core/src/run/pass/route.rs` · depends: T1a

- [ ] V1d2b.T2: Snapshot inventory (outline items 15, 16; D406; §D.2b). `docs/plans/v1d2-snapshots.txt`: one path per line, the snapshots V1d2b.T21 may change. Start list: every `*.snap` containing `$[A-Z{]` (`grep -rlE '\$[A-Z{]' crates/*/tests/snapshots`); keep the ones the binary routes through the pass: `crates/pin-toolkit/tests/snapshots/fixture_snapshots__{ci-components,ci-images-edge,ci-include-components,ci-pipeline}__pin__{human,json}.snap` (8). Excluded with the reason in §D.2b: the 6 pin-gitlab-ci `…__file.snap` (the test driver is per-file `pin_file`, `tests/common/driver.rs:131`), `ci-update-helm-oci` ×4 (helm-oci script targets stay per-file). Additions (new snapshots, `--diff-filter=A`) are not fenced.
  files: docs/plans/v1d2-snapshots.txt · verify: VAR0 (trivially green) · check: `test "$(grep -c 'fixture_snapshots__' docs/plans/v1d2-snapshots.txt)" = 8` · depends: T1b

**Fork B1** (orchestrator): GATE and DRIFT on `v1d2b`, then four lane worktrees: `.worktrees/v1d2b-p` (Lane P), `-t` (T), `-w` (W), `-f` (F).

### Lane P — driver, decide, check, resolve (`.worktrees/v1d2b-p`; ∥ T, W, F)

Unit tests in the named file with the fake plugin of §F.10 (`FakeModel`: a hand-built `Project<FakeTarget>`, `parse_use`/`resolve_use`/`resolve` counting calls and in-flight requests) over `MemFiles`; `Ctx` from `Ctx::new(UpdatePolicy::for_tests(), 0, env())` as in `run.rs` tests.

- [ ] V1d2b.T3: Driver skeleton, per-file targets, VD15 (D392, D395; V §5.4 steps 2, 5; §F.10). `pass::plan<P: Plugin>`: `p.project(files, &env, sel)?`; per run file `scan_selected`, drop `sel.ignore` matches and every target whose `(FileId, start)` is in `claimed` (D373 join), resolve the rest with **one** `Semaphore(concurrency.max(1))` shared by every file and (T6) every group; per-file findings become `Planned { col: target start column }`; a scan error is that file's `Err(ScanError)`.
  RED (`run/pass.rs`): `project_none_is_none`, `claimed_targets_not_resolved` (resolve counter), `unclaimed_targets_resolved_per_file`, `one_semaphore_per_plugin_pass` (3 files × 4 targets, concurrency 2 → max in flight 2), `scan_error_is_file_error`.
  Stub: no per-file planning. Planted: a semaphore per file → `one_semaphore_per_plugin_pass` red. Size ≈ 45.
  files: crates/pin-core/src/run/pass.rs · verify: TC pass && ZERO_B · check: `grep -q 'fn one_semaphore_per_plugin_pass' crates/pin-core/src/run/pass.rs` · depends: Fork B1

- [ ] V1d2b.T4: Step 3: drop, parse, decide (D396; V §5.4 step 3, VD9, VD10, M4, T37 N8; §F.11). `decide::uses(p, ctx, project, env, sel) -> Vec<UseState>`: a use of a kind `Policy::kind_off` disables, or whose `ignore_key` (composed or written text, VD10) matches `sel.ignore`, is dropped (`Seen.dropped = Some(<rule or pattern>)`; becomes an occurrence `pinning off by <rule>` for the share check, VD9); every other `Ok` use: `parse_use` once, `location`, `artifact` (every parsed use, T37 N8), then `ctx.decide_at(site, plugin, kind, where_ = the group's class (M4: `share::groups` class, not the use's), location)` → `Seen.off`/`Seen.style`; the decision is kept for T6.
  RED (`run/pass/decide.rs`): `kind_off_use_dropped`, `ignore_matches_composed_or_written`, `parse_use_once_per_use` (counter = number of `Ok` uses), `decide_with_group_class` (a `variable-part` use in a `variable` group decides as `variable`), `artifact_for_every_parsed_use`, `decide_budget` (steps: ticks ≤ 2 × uses).
  Stub: nothing dropped, style `None`. Planted: decide with the use's own class → `decide_with_group_class` red. Size ≈ 45.
  files: crates/pin-core/src/run/pass/decide.rs · verify: TC decide && ZERO_B · check: `grep -q 'fn decide_with_group_class' crates/pin-core/src/run/pass/decide.rs` · depends: T3

- [ ] V1d2b.T5: Step 4: share check and leak guard (D396; V §5.4 steps 3–4b, VD38, VD47; §F.11). `decide::check(ctx, project, states, files) -> Vec<GroupPlan>`: `share::groups`; an all-off group → one outcome `skipped (pinning off by <rule>)` at its edit site, not looked up; computed tail → `the reference ends in $X (computed; nothing to edit)`; frozen tail → the frozen reason; then `share::check(Scene { in_run, display: from files.file(id) }, &Reach::new(project), g)` in VD38 order (first outcome wins the group's row; all outcomes kept for T13's per-use rows); the leak guard last: representative = first use by (file, line) (V1d-2 has no followed text, VD47's followed half is V1e-1); its `parse_use` error skips the group with that reason.
  RED (`decide.rs`): `all_off_group_one_outcome_at_edit_site` (row 66), `conflict_beats_context` (row 57), `computed_tail_text`, `representative_is_first_use`, `parse_error_skips_group`, `check_budget` (steps: ticks ≤ 4 × (uses + occurrences)).
  Stub: every group `Ok`. Planted: context before conflict → `conflict_beats_context` red. Size ≈ 45.
  files: crates/pin-core/src/run/pass/decide.rs · verify: TC decide && ZERO_B · check: `grep -q 'fn conflict_beats_context' crates/pin-core/src/run/pass/decide.rs` · depends: T4

- [ ] V1d2b.T6: Step 5: one `resolve_use` per surviving group (D389, D395; VD15, VD63; §F.10). In `pass::plan`, groups whose `GroupPlan.outcome` is `Ok(rep)` call `p.resolve_use(ctx, &uses[rep], &parsed[rep], &decision[rep])` under the shared semaphore, concurrently with the per-file targets (`join` of both sets).
  RED (`run/pass.rs`): `one_resolve_per_group` (5 uses, 1 group → 1 call, row 19), `resolve_gets_representative_decision`, `groups_and_targets_share_the_bound` (max in flight across both = concurrency), `vd63_request_host_is_location` (the fake records the host it was asked for = `location(parsed).host`).
  Stub: no group resolved. Planted: resolve every use → `one_resolve_per_group` red. Size ≈ 30. Lane end: GATE.
  files: crates/pin-core/src/run/pass.rs · verify: TC pass && V_CORE && ZERO_B · check: `grep -q 'fn one_resolve_per_group' crates/pin-core/src/run/pass.rs` · depends: T5

### Lane T — route, post-check, merge (`.worktrees/v1d2b-t`; ∥ P, W, F)

- [ ] V1d2b.T7: Step 6: route (D398; V §5.4 step 6, §5.5, V1c L2; §F.12). `route::edits(project, group, plan) -> Result<Vec<(FileId, Splice)>, Skip>`: each `TextEdit` of the representative's plan → `Composed::splice(range, with)` (an insertion at the composed end → `Use::splice_end`) for **every** use of the group; all uses must yield the same set, else `unresolved (internal: uses route differently)`; an edit site whose token has an escape → `skipped (edit site has escapes)` (row 36, policy class; checked before splicing, so `NOT_VERBATIM` stays an internal guard: `unresolved (internal: the value is not written verbatim)`); an edit outside the run files is impossible here (`Context` groups never resolve) and `debug_assert`ed.
  RED (`run/pass/route.rs`): `uses_route_to_same_splice` (S1: two uses of `GO_IMAGE` → one splice at the definition), `differing_routes_internal`, `edit_site_escape_row36`, `not_verbatim_is_internal`, `tag_edit_in_tail_leaf` (VD13: `--update` on `app:$TAG` edits `TAG`'s scalar), `tag_spanning_parts_pins_not_updates` (row 50).
  Stub: no splices. Planted: route only the representative → `differing_routes_internal` red. Size ≈ 45.
  files: crates/pin-core/src/run/pass/route.rs · verify: TC route && ZERO_B · check: `grep -q 'fn differing_routes_internal' crates/pin-core/src/run/pass/route.rs && grep -q 'edit site has escapes' crates/pin-core/src/run/pass/route.rs` · depends: Fork B1

- [ ] V1d2b.T8: Comments at the edit site (D398; V §5.4 step 6; §F.12). `Plan.comment` → `edit::trailing_comment` (l.101) on the edited scalar's line of its file; `None` (no safe place) → the group `skipped (no safe place for comment)`, its edits dropped.
  RED (`route.rs`): `component_comment_at_edit_line` (S8: `…@<sha40>  # 1.2.0`), `include_ref_comment` (`ref: <sha40>  # v1.2.3`), `no_safe_place_for_comment` (flow mapping line).
  Stub: comment dropped. Planted: comment on the use line instead of the edit line → red. Size ≈ 25.
  files: crates/pin-core/src/run/pass/route.rs · verify: TC route && ZERO_B · check: `grep -q 'fn no_safe_place_for_comment' crates/pin-core/src/run/pass/route.rs` · depends: T7

- [ ] V1d2b.T9: Step 7: post-check compare (D399; V §5.4 step 7, VD16; §F.12). `post::check(p, files, env, sel, project, routed) -> Routed`: apply every group's splices in memory (per file, `apply`), `Overlay::new(files, &edited)` (`files.rs:199`), `p.project(&overlay, env, sel)`; a group fails if (a) one of its uses does not compose to its planned text (the old composed text with the plan's edits applied) or (b) any use outside it composes differently from the first run (uses matched by `(FileId, start)` shifted through the splices); a failing group → `unresolved (internal: edit changes another reference)`, edits dropped.
  RED (`run/pass/post.rs`): `post_check_accepts_planned_text`, `post_check_refuses_edit_changing_other_use` (fake second model: another use changes), `post_check_refuses_wrong_planned_text`, `post_check_budget` (steps: ticks ≤ 4 × uses).
  Stub: identity. Planted: skip (b) → `post_check_refuses_edit_changing_other_use` red. Size ≈ 50.
  files: crates/pin-core/src/run/pass/post.rs · verify: TC post && ZERO_B · check: `grep -q 'fn post_check_refuses_edit_changing_other_use' crates/pin-core/src/run/pass/post.rs && grep -q 'internal: edit changes another reference' crates/pin-core/src/run/pass/post.rs` · depends: T8

- [ ] V1d2b.T10: Post-check rounds and the exceeded case (D397, D399; outline item 10; §F.12). One more round without the failing groups; if it fails too, every edited group gets `unresolved (internal: edit changes another reference)` and no project edit of the plugin is kept; a post-check model with `exceeded` → every edited group `unresolved (internal: the project model exceeds its limit)`, no project edit. The first model `exceeded` → no group is resolved at all (T5's uses are `Err(OVER)`), asserted here as a guard.
  RED (`post.rs`): `second_failure_drops_all_project_edits`, `second_round_keeps_good_groups`, `post_check_exceeded_unresolves_every_group`, guard `exceeded_model_resolves_no_group`.
  Stub: one round. Planted: keep edits of a second-round failure → red. Size ≈ 35.
  files: crates/pin-core/src/run/pass/post.rs · verify: TC post && ZERO_B · check: `grep -q 'fn post_check_exceeded_unresolves_every_group' crates/pin-core/src/run/pass/post.rs` · depends: T9

- [ ] V1d2b.T11: Step 8: merge with per-file findings; touching splices (D400; T43 N1; V §5.4 step 8; §F.12). `route::merge(per_file, routed) -> BTreeMap<FileId, Vec<Planned>>`: a per-file finding whose token is a group's edit site is dropped (the group row reports it: "one edit"); then a group splice and a per-file splice conflict when they overlap (`run.rs` `overlaps`) **or touch** (same insertion point, or one ends where the other starts) → both `unresolved (internal: overlapping edits)`, edits dropped. `run.rs` `overlaps` is unchanged (per-file comment insertions at one offset stay legal, `coalesce_comments`). Context files get no splice (assert).
  RED (`route.rs`): `image_paths_literal_def_one_edit` (outline RED; `variables.TOOLS_IMAGE: reg.example.com/tools:1.0` per-file image-paths target + group edit at the same scalar → one splice, the group row only), `touching_splices_conflict`, `separate_splices_kept`.
  Stub: concatenation. Planted: drop the edit-site dedup → two splices → red. Size ≈ 40. Lane end: GATE.
  files: crates/pin-core/src/run/pass/route.rs · verify: TC route && V_CORE && ZERO_B · check: `grep -q 'fn image_paths_literal_def_one_edit' crates/pin-core/src/run/pass/route.rs` · depends: T10

### Lane W — rows, suffix, orphans (`.worktrees/v1d2b-w`; ∥ P, T, F)

- [ ] V1d2b.T12: Step 9a: group rows (D401; V §5.4 step 9, §8; §F.13). `rows::group(project, group, outcome, edit, files) -> Option<Planned>`: one row per group at its edit site if that is a run file, else at the first use site in a run file (by route order, line, column), else none; kind = the first use's; reference = composed text; old/new = edit-site token before/after; `var = VarKeys { variable: Some(name) only at a definition edit site, uses: sorted deduped use sites, present when ≥ 1 differs from the row's site }`.
  RED (`run/pass/rows.rs`): `group_row_at_definition` (S1 shape: `variable = GO_IMAGE`, `uses` both sites), `uses_absent_when_all_at_site`, `use_site_row_has_no_variable` (S10: `$REG/app:1.2`), `context_edit_site_row_at_first_run_use` (S12/S25), `no_run_site_no_row`.
  Stub: `None`. Planted: `variable` at use-site rows → red. Size ≈ 45.
  files: crates/pin-core/src/run/pass/rows.rs · verify: TC rows && ZERO_B · check: `grep -q 'fn context_edit_site_row_at_first_run_use' crates/pin-core/src/run/pass/rows.rs` · depends: Fork B1

- [ ] V1d2b.T13: Step 9b: skipped rows per use site, order, clip (D401, D402; T43 M4; §F.13). `rows::skips(…)`: one row per distinct (use site, reason) for the skipped or blocked uses of a group, run files only; no dedup by `(at, context)` (two contexts at one site → two rows); `rows::order` sorts a file's rows (per-file and pass) by (line, column), stably; every text taken from `Use.context`, `Definition.name`, `Occurrence.what` goes through `share::clip` (NAME_MAX 64, TEXT_MAX 200).
  RED (`rows.rs`): `skip_rows_per_use_site_and_reason`, `same_site_two_contexts_two_rows`, `rows_ordered_line_column`, `long_names_clipped`, `rows_budget` (steps: ticks ≤ 2 × (uses + groups)).
  Stub: no skip rows. Planted: dedup by site → `same_site_two_contexts_two_rows` red. Size ≈ 45.
  files: crates/pin-core/src/run/pass/rows.rs · verify: TC rows && ZERO_B · check: `grep -q 'fn same_site_two_contexts_two_rows' crates/pin-core/src/run/pass/rows.rs` · depends: T12

- [ ] V1d2b.T14: Human suffix (D402; VD30; T43 N2; §F.13). `Report::render_human_rows` (`report.rs:312`) appends `  ($NAME used at {file}:{line}[, {file}:{line}][, … +{n} more])` (≤ 3 sites) to a row with `var.variable` and non-empty `uses`; name and files through `term::escape` (`term.rs:18`). JSON unchanged (the keys of V1d-1 D354).
  RED (`report.rs`): `human_suffix_three_sites`, `human_suffix_more`, `human_suffix_escapes_controls`, guard `json_has_no_suffix`.
  Stub: no suffix. Planted: no escape → red. Size ≈ 25.
  files: crates/pin-core/src/report.rs · verify: TC report && ZERO_B · check: `grep -q 'fn human_suffix_escapes_controls' crates/pin-core/src/report.rs` · depends: T13

- [ ] V1d2b.T15: Step 10: orphans (D403; VD61; S51, row 72; §F.13). `rows::orphans(project, routed, files) -> Vec<(String, usize)>`: every definition in a file of `Project.orphans` whose group is pinned or updated (display, 1-based line) → `PassOut.orphans`; `Report.orphans` (`report.rs:143`) is filled by the seam (V1d2b.T18) and rendered by M-O's `summary_orphan_note`.
  RED (`rows.rs`): `orphan_pinned_definition_listed`, `orphan_unpinned_not_listed`, `non_orphan_not_listed`.
  Stub: empty. Planted: list every orphan definition → red. Size ≈ 20. Lane end: GATE.
  files: crates/pin-core/src/run/pass/rows.rs · verify: TC rows && V_CORE && ZERO_B · check: `grep -q 'fn orphan_pinned_definition_listed' crates/pin-core/src/run/pass/rows.rs` · depends: T14

### Lane F — pre-scan and the seam (`.worktrees/v1d2b-f`; ∥ P, T, W)

- [ ] V1d2b.T16: Pre-scan (D320, D404; VD60, VD72, L10; §F.10). `prescan::env(ctx, files, env) -> ProjectEnv`: if `files::names_registry_vars(files)` (`files.rs:59`, run files, whole names) → `registry_image = Some(ctx.own_registry_path().await)`. `prescan::again(ctx, files, env) -> Option<ProjectEnv>`: if `registry_image` is `None` and a context file the model read (`files.file(FileId(i))` for `i ≥ first_free` until `None`; new `files::names_registry_vars_in(files, ids)`) names the registry → the env with it (the driver evaluates once more). No request otherwise.
  RED (`run/pass/prescan.rs`): `run_file_naming_registry_fetches_once`, `context_file_naming_registry_reevaluates` (L10), `bare_substring_does_not_fetch` (`CI_REGISTRY_USER`: S67(d)'s plant), `no_name_no_request`.
  Stub: env unchanged. Planted: substring match → `bare_substring_does_not_fetch` red. Size ≈ 35.
  files: crates/pin-core/src/run/pass/prescan.rs, crates/pin-core/src/files.rs · verify: TC prescan && TC files && ZERO_B · check: `grep -q 'fn context_file_naming_registry_reevaluates' crates/pin-core/src/run/pass/prescan.rs && grep -q 'pub fn names_registry_vars_in' crates/pin-core/src/files.rs` · depends: Fork B1

- [ ] V1d2b.T17: The seam: `RepoReader`, `Repo`, `run_project_in` (D393; outline item 5; §F.10). `run.rs`: `pub type RepoReader<'a> = dyn Fn(&Path, Vec<ProjectFile>, u32) -> Box<dyn ProjectFiles + Sync> + 'a`; `pub struct Repo<'a> { pub root: &'a Path, pub reader: &'a RepoReader<'a>, pub env: ProjectEnv }`; `pub async fn run_project_in(routes, ctx, o, repo: &Repo<'_>) -> Report` → `project_with(…, Some(repo))`; `run_project` unchanged (→ `None`, today's per-file loop for every plugin). The file table becomes `Vec<ProjectFile>` for the reader: `id = FileId(table index)`, `rel` = route path relative to `root` (a path outside `root` or not UTF-8 → no pass for this project: per-file, debug line), `display` = the first route's, `in_run = true`, `text` as read; `first_free = table length` (T37 M2). Called once per project.
  RED (`run.rs` tests, test reader over `MemFiles`): `reader_gets_table_ids_and_first_free`, `reader_never_called_without_repo`, `path_outside_root_falls_back_per_file`.
  Stub: reader not called. Planted: `first_free = 0` → red. Size ≈ 40.
  files: crates/pin-core/src/run.rs · verify: TC run_ && ZERO_B · check: `grep -q 'pub type RepoReader' crates/pin-core/src/run.rs && grep -q 'pub async fn run_project_in' crates/pin-core/src/run.rs` · depends: T16

- [ ] V1d2b.T18: Rounds, finish and report (D394, D403; D290, D291; §F.10). In `project_with` with a `Repo`: per plugin, per round (D291), `plan_project(ctx, PassIn { files: &Overlay::new(&*base, &written), env, sel, concurrency })`; `None` → today's `plan_file` loop for that plugin. The pass's per-file results replace `plan_file` for the round's routes; files without a route in the round: results discarded (their rows came earlier; a pinned group is `ok` by D293). `finish_file` takes `Vec<Planned>` (the per-file path wraps `Planned::plain`), writes once per file (D290), fills `Row.var` from `Planned.var`; written bytes go to the table and `written` (D291); `PassOut.orphans` → `Report.orphans` (absorbed per project, `report.rs:254`).
  RED (`run.rs` tests with `FakeModel`): `pass_rows_replace_per_file_rows`, `alias_round_plans_on_written_bytes` (round 2 sees round 1's pin → `ok`), `orphans_reach_report`, guard `run_project_unchanged` (every existing `run_project` test and `run_project_parity.rs`).
  Stub: pass result ignored. Planted: plan round 2 on the original text → red. Size ≈ 50. Lane end: GATE.
  files: crates/pin-core/src/run.rs · verify: TC run_ && V_CORE && TT run_project_parity && ZERO_B · check: `grep -q 'fn alias_round_plans_on_written_bytes' crates/pin-core/src/run.rs` · depends: T17

**Join B1** (orchestrator): merge Lanes P, T, W, F into `v1d2b`; GATE, DRIFT, ZERO_B; remove the worktrees, branches and target directories.

- [ ] V1d2b.T19: Library flow (D392–D404; §F.10). `crates/pin-gitlab-ci/tests/pass_flow.rs`: `run_project_in` with `GitlabCi`, a `MemFiles` reader and the fakes, on the S1, S3, S4, S7 shapes (rows, `var`, written bytes) and the VD16 property: for every fixture of `tests/fixtures` with `$`, run 1's edits change no use outside the edited groups (second model over the written bytes; derived, no literal). Also S15 at library level (run 2: no byte changed, rows `ok`/`skipped`/same unresolved, D293).
  RED: none expected (integration of joined lanes); planted: skip `post::check` in the driver → `vd16_property_over_fixtures` red only if a fixture needs it, else the planted shape of §G.5 → red.
  files: crates/pin-gitlab-ci/tests/pass_flow.rs · verify: TG pass_flow && V_GL && ZERO_B · check: `grep -q 'fn vd16_property_over_fixtures' crates/pin-gitlab-ci/tests/pass_flow.rs` · depends: Join B1

- [ ] V1d2b.T20: CHECKPOINT REVIEW 2b (review card, Opus read-only: `model: "anthropic/claude-opus-5-5"`). The pass before it is enabled: `$B2..v1d2b` against §F.10–§F.13, V §5.4 steps 3–10, D392–D404; focus: every way a digest could land at a site read by a use with another artifact (route, merge, post-check, aliases), concurrency (VD15), rows vs §8. Output `…/2026-11-27-v1d2/checkpoint-review-2b.md`; high findings become fix tasks before T21.
  files: none · verify: — · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-27-v1d2/checkpoint-review-2b.md` · depends: T19

- [ ] V1d2b.T21: ENABLE the pass in the binary (D393, D405; outline items 2, 5, 12; §F.10). **Entry gate**: the commit is made only if `TG conditional_added_binding_blocks_outer`, `TG conditional_added_job_key_blocks_default`, `TG alias_read_in_earlier_pipeline_blocks`, `TG alias_of_use_site_blocks`, `TT fs_glob_listing_cap_marks_incomplete` pass (output in the commit body). `lib.rs` (l.438–449): per project `let env = project_env::build(…)`; `#[cfg(unix)]` the reader closure `|root, run, first| Box::new(FsFiles::new(root, run, first))` keeps a handle to drain `not_read()` after the run; `run_project_in(&routes, &ctx, options, &Repo { … })`; `#[cfg(not(unix))]` `run_project` + one note per run `pin-toolkit: note: CI variables are resolved on Unix only; this run pins per file` (§L L3); `NotRead` warnings deduped by path with the walk's (D405) and printed as decision 7's warning. `RunOptions.concurrency` doc: per plugin pass (VD15). Build-up markers `V1d-2b`/`V1d2b.T21` in `project_env.rs`, `project_files.rs`, `run/pass.rs` and `files.rs` (`Overlay`) go.
  Output changes recorded once here (outline item 16): the 8 inventoried snapshots re-recorded (`cargo insta review`; the diff is reviewed against S1/S3/S8/C3b and quoted per snapshot in the commit body); existing toolkit tests asserting `skipped (templated host)` for a computed host change to the pinned row (V §16 C3b amended, D409; the implementer lists them with `grep -rn 'templated host' crates/pin-toolkit/tests` and names each).
  RED (binary, `tests/variables_groups.rs`): `pass_enabled_pins_definition` (S1 minimal) red before the wiring. Planted: drop the `Repo` (call `run_project`) → red.
  files: crates/pin-toolkit/src/{lib.rs, project_env.rs, project_files.rs}, crates/pin-core/src/{run.rs (doc), run/pass.rs, files.rs (markers)}, the 8 snapshots, the named tests, crates/pin-toolkit/tests/variables_groups.rs · verify: V_TK && LEGS && VAR0 && DRIFT · check: `grep -q 'run_project_in(' crates/pin-toolkit/src/lib.rs && grep -q 'fn pass_enabled_pins_definition' crates/pin-toolkit/tests/variables_groups.rs` · depends: T20

**Fork B2** (orchestrator): four lane worktrees from `v1d2b`: `.worktrees/v1d2b-x` (Lane X, adversarial), `-a` (Lane A, groups), `-s` (Lane S, sources), `-d` (Lane D, drift and timing). Tests only: no production file is touched in B2; a red that needs a production fix stops the lane and goes to the orchestrator.

### Lane X — adversarial: wrong-digest routes at the binary level (`.worktrees/v1d2b-x`; ∥ A, S, D)

Every test writes the files of its shape (§G.1) into a scratch repo, runs the binary against the fakes (distinct digest per `repo:tag`, `support::digest_of`), and asserts (1) the exact bytes of every file after the run, (2) `support::assert_no_wrong_digest(before, after, readers)` (D407, §F.14): every changed line is listed in `readers` with the composed reference of **every** job that reads it (author-derived from GitLab semantics, not from the SUT), all equal, and the added digest = `digest_of` that reference; (3) the exit code. A test per route class; each names the V1d-1 finding it would have caught. Planted violations (one per task, reverted): listed per task; each must make at least one test of the task red.

- [ ] V1d2b.T22: Aliases (D407). `adv_w1_alias_shared_definition` (W1), `adv_w2_alias_read_by_script` (W2), `adv_w3b_services_alias_other_scope` (W3b/W4), `adv_w3c_template_alias_extends_override` (W3c), `adv_pi_alias_of_use_site` (T45 PI). Planted: drop `Defs::at_site`'s alias occurrences → W1 red; drop V1d2a.T5's mark → PI red.
  files: crates/pin-toolkit/tests/variables_adversarial.rs · verify: TT adv_ · check: `grep -q 'fn adv_w1_alias_shared_definition' crates/pin-toolkit/tests/variables_adversarial.rs` · depends: Fork B2

- [ ] V1d2b.T23: `!reference` and matrix (D407). `adv_w5_reference_variable` (W5), `adv_h1_matrix_alias_of_definition` (PA), `adv_h1_rules_variables_alias` (PB), `adv_h1_script_reference` (PC2), `adv_h1_services_variables_alias` (PG), `adv_h1_include_inputs_alias` (PH), `adv_h1_realistic_python_matrix`, `adv_rule4_matrix_per_job` (row 35b). Planted: drop the `!reference` read occurrence → W5 red.
  files: crates/pin-toolkit/tests/variables_adversarial.rs · verify: TT adv_ · check: `grep -q 'fn adv_h1_realistic_python_matrix' crates/pin-toolkit/tests/variables_adversarial.rs` · depends: T22

- [ ] V1d2b.T24: `extends`, templates, conditional includes (D407). `adv_h2_conditional_override_reads_definition` (H-2), `adv_r1_conditional_template_override` (R-1 P1), `adv_r3_conditional_added_binding` (R-3 P5), `adv_r3_conditional_added_key_hides_default` (R-3b), `adv_m1_conditional_include_shadow` (D379, with the orphan `p2.yml`), `adv_extends_job_override` (S7 through `extends`). Planted: revert V1d2a.T2's occurrence → R-3 red; drop `Shadowed.values` (H-2 fix) → H-2 red.
  files: crates/pin-toolkit/tests/variables_adversarial.rs · verify: TT adv_ · check: `grep -q 'fn adv_r3_conditional_added_binding' crates/pin-toolkit/tests/variables_adversarial.rs` · depends: T23

- [ ] V1d2b.T25: Includes, globs, pipelines, forwarding (D407). `adv_r2_incomplete_glob` (R-2 P7, strict default), `adv_r2_lenient_no_match` (`--no-strict-resolution`, D348: the no-match glob includes nothing, `TAG` resolves), `adv_r4_alias_read_in_earlier_pipeline` (R-4 P6, both root orders), `adv_orphan_shared_include` (two pipelines share `base.yml`), `adv_trigger_forwarding` (row 44 both sides: parent `skipped ($X is also used at f:l (forwarded …))`, child `forwarded from the parent pipeline`). Planted: `Cause::Incomplete` treated as complete → R-2 red.
  files: crates/pin-toolkit/tests/variables_adversarial.rs · verify: TT adv_ · check: `grep -q 'fn adv_r4_alias_read_in_earlier_pipeline' crates/pin-toolkit/tests/variables_adversarial.rs` · depends: T24

- [ ] V1d2b.T26: Edit routing (D407). `adv_n1_image_paths_literal_def_one_edit` (N1, binary), `adv_touching_splices`, `adv_escaped_edit_site` (row 36), `adv_component_comment_line`, `adv_post_check_refusal` (§G.5 shape: only VD16 sees it), `adv_exceeded_writes_no_group_edit` (`--project-units 100000`, D397: literal pins still written, no group edit). Planted: skip `post::check` → `adv_post_check_refusal` red; ignore `exceeded` → red. Lane end: V_TK.
  files: crates/pin-toolkit/tests/variables_adversarial.rs · verify: TT adv_ && V_TK && VAR0 · check: `grep -q 'fn adv_post_check_refusal' crates/pin-toolkit/tests/variables_adversarial.rs` · depends: T25

### Lane A — binary acceptance: groups and policy (`.worktrees/v1d2b-a`; ∥ X, S, D)

Tests in `crates/pin-toolkit/tests/variables_groups.rs`, named `s<NN>_…`/`row<NN>_…`; human + JSON outputs and edited files as insta snapshots where V §10 asks (new snapshots: additions, not fenced), exit codes asserted. Each task's planted violations are the spec's (V §10) where one exists.

- [ ] V1d2b.T27: S1, S2, S3, S10, S11, S15, row 19 (V §6.8; §E). Planted: flip the `variable-part` default → `s03_` red (V §10).
  files: crates/pin-toolkit/tests/variables_groups.rs · verify: TT variables_groups · check: `grep -q 'fn s15_second_run_edits_nothing' crates/pin-toolkit/tests/variables_groups.rs` · depends: Fork B2

- [ ] V1d2b.T28: S4, S5, S18, S19, S20, S25, rows 16, 17, 35b, 53, 54, 55, 57. Planted: drop the occurrence rule → `s05_` writes `APP_VERSION` (red); drop `Failed.defs` → `s20_` writes `V` (red); skips before rule 1 → `row57_` red.
  files: crates/pin-toolkit/tests/variables_groups.rs · verify: TT variables_groups · check: `grep -q 'fn s20_' crates/pin-toolkit/tests/variables_groups.rs && grep -q 'fn row57_' crates/pin-toolkit/tests/variables_groups.rs` · depends: T27

- [ ] V1d2b.T29: S7, S12, S16 (rule, `PIN_TOOLKIT_VARIABLES=false`, `--no-variables`), S17, S35, rows 18, 45, 49, 50, 52, 56, 65, 66; PT-C14's run half (`--no-variables` row text `skipped (pinning off by --no-variables)`). Planted: skip the pass when both classes are off → `s16_` loses the `$REG/app:1.2` pin (red); drop off uses → `row56_`/mixed-off writes `TAG` (red); write a context file → `s12_` red. Lane end: V_TK.
  files: crates/pin-toolkit/tests/variables_groups.rs · verify: TT variables_groups && V_TK && VAR0 · check: `grep -q 'fn s16_' crates/pin-toolkit/tests/variables_groups.rs && grep -q 'fn row66_' crates/pin-toolkit/tests/variables_groups.rs` · depends: T28

### Lane S — binary acceptance: sources, components, registry, orphans (`.worktrees/v1d2b-s`; ∥ X, A, D)

Tests in `crates/pin-toolkit/tests/variables_sources.rs`, as Lane A.

- [ ] V1d2b.T30: S6, S8 (list and single-map forms; `$CI_SERVER_FQDN`, `${CI_SERVER_FQDN}`, `$CI_SERVER_HOST`; G1 replaced, D409), S9, S13 (this repository's `.gitlab-ci.yml` copied into the scratch repo: skipped, `--check` exit 0), S26, rows 36, 37, 38, 44, 51. Planted: per-file `templated host` kept for claimed components → `s08_` red.
  files: crates/pin-toolkit/tests/variables_sources.rs · verify: TT variables_sources · check: `grep -q 'fn s08_' crates/pin-toolkit/tests/variables_sources.rs && grep -q 'fn row38_' crates/pin-toolkit/tests/variables_sources.rs` · depends: Fork B2

- [ ] V1d2b.T31: S50 (and its CI variant: no request; repo-only `gitlab-hosts` → skipped own path unknown), S65 (no request, verbose note; gitlab.com offline; CI with the job's value), S67 (a), (c), (d) (fixture `registry-key`; (d): whole-name pre-scan, no request caused by `CI_REGISTRY_USER`), L10 (`CI_REGISTRY_IMAGE` only in an included context file → one request, pinned). Planted: pre-scan by substring → `s67d_` red; drop the whole-name `CI_REGISTRY_IMAGE` → `s50_` skipped (red).
  files: crates/pin-toolkit/tests/variables_sources.rs · verify: TT variables_sources · check: `grep -q 'fn s67d_' crates/pin-toolkit/tests/variables_sources.rs` · depends: T30

- [ ] V1d2b.T32: S51 and row 72 (summary note verbatim; `variables` for > 1; also when nothing else is summarised; `--no-summary`/`-q` print none; JSON unchanged), `strict-resolution` at the binary (default strict: no-match glob blocks; `--no-strict-resolution`, `PIN_TOOLKIT_STRICT_RESOLUTION=false`, repo `plugins.gitlab-ci.strict-resolution = false` resolve; CLI `--strict-resolution` beats the repo plugin key per D349), the decision-7 warning through the pass (an unsafe in-repo `.gitignore` → one warning line, not two: D405). Planted: orphan note only with other summary lines → `s51_` red (V §10); no dedup → two warnings (red). Lane end: V_TK.
  files: crates/pin-toolkit/tests/variables_sources.rs · verify: TT variables_sources && V_TK && VAR0 · check: `grep -q 'fn s51_' crates/pin-toolkit/tests/variables_sources.rs && grep -q 'fn strict_resolution_' crates/pin-toolkit/tests/variables_sources.rs` · depends: T31

### Lane D — drift corpora, debug trace, timing (`.worktrees/v1d2b-d`; ∥ X, A, S)

- [ ] V1d2b.T33: Drift corpus 2 and the D289 multiset (D406; outline items 14, 16; S14). `tests/drift.rs` (**existing harness extended**, reason D406): corpus 1 (today's, variables-free) stays byte-identical (S14; its snapshots untouched); corpus 2 = `ci-variables.yml` (§G.6: S1, S3, S5, S10, S16-off rule variant, a component with a computed host) with snapshots recorded once here (human, JSON, files) and reviewed against the S rows (quoted in the commit body); `drift_debug_policy_lines` gains corpus 2: the pass's decision lines as a sorted multiset at `--concurrency 1` (D289).
  Planted: a second `decide_at` per use in the pass → the multiset red.
  files: crates/pin-toolkit/tests/drift.rs, crates/pin-toolkit/tests/fixtures/drift/ci-variables.yml (path as the corpus files), new drift snapshots · verify: DRIFT && VAR0 · check: `grep -q 'ci-variables.yml' crates/pin-toolkit/tests/drift.rs` · depends: Fork B2

- [ ] V1d2b.T34: Timing and memory e2e (D408; outline item 18). `tests/variables_timing.rs` `#[ignore]` `pass_timing_large_config`: the 12 000-job extends-heavy config (≈ 2 MB, §G.4) with 200 variable uses, binary run against the fakes, `--check`: wall time; `crates/pin-gitlab-ci/tests/budget_memory.rs` gains `#[ignore]` `pass_peak_memory_large_config` (the same config through `run_project_in` under the counting allocator: peak). Budget (D408): release wall ≤ 5 s on this machine, peak ≤ 500 MB; results logged for T36.
  Planted: `MAX_UNITS` back to 2.5 M → the run reports everything `skipped (… exceeds its limit)` (the test asserts rows pinned) → red. Lane end: V_TK.
  files: crates/pin-toolkit/tests/variables_timing.rs, crates/pin-gitlab-ci/tests/budget_memory.rs · verify: `cargo test --release -p pin-toolkit --test variables_timing -- --ignored` && `cargo test --release -p pin-gitlab-ci --test budget_memory -- --ignored pass_peak_memory_large_config --test-threads=1` && V_TK · check: `grep -q 'fn pass_timing_large_config' crates/pin-toolkit/tests/variables_timing.rs` · depends: Fork B2

**Join B2** (orchestrator): merge Lanes X, A, S, D; GATE, DRIFT, VAR0; remove the worktrees, branches and target directories.

### Serial close (on `v1d2b`)

- [ ] V1d2b.T35: SECURITY REVIEW 2b (review card, Opus read-only: `model: "anthropic/claude-opus-5-5"`). Outline item 19: context files through `FsFiles` in the binary (no run file read twice: the table is the only reader, D357), `FsFiles` built from the file table, the `own_registry_path` request only after the whole-name pre-scan (L10: at most one extra evaluation), credentials for computed component hosts (N8), D78 on every written value (digests, SHAs; nothing copied from CI text), the post-check's coverage (what VD16 cannot see: non-use readers → V1d2a.T5), the exceeded path (D397), concurrency (VD15), terminal escaping of the suffix (N2), the decision-7 warning path, M5 residuals (TOCTOU, `.git` file, host excludes). Output `…/2026-11-27-v1d2/security-review-2b.md`; high findings become fix tasks (T35a…) before T36.
  files: none · verify: — · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-27-v1d2/security-review-2b.md` · depends: Join B2

- [ ] V1d2b.T36: ACCEPTANCE SWEEP 2b. Re-plant every planted violation of Part B (T3–T34) and V §10's planted list (§E maps each), confirm red, revert; GATE, NIX, DRIFT, VAR0, LEGS, BUILDS; `grep -rn 'build-up: V1d2b\.\|build-up: V1d-2b' crates` empty (`V1d-3` markers listed); T34's timing and memory numbers; per-crate test counts vs `acceptance-2a.md`. Log `…/2026-11-27-v1d2/acceptance-2b.md`.
  files: none · verify: GATE && NIX && DRIFT && VAR0 · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-27-v1d2/acceptance-2b.md` · depends: T35

- [ ] V1d2b.T37: README "Behaviour changes (V1d)", Part B (outline item 20). Extend the V1d entry: variables are resolved (classes `literal`/`variable`/`variable-part`; `--no-variables`; the reader rule: a variable also read elsewhere is skipped; the `variable-part` caveat R9: settings/CI/dotenv variables outrank the YAML value, N4), the new JSON keys `variable`/`uses` and the human suffix, the orphan note, `strict-resolution` now in effect (not P's rejected `--strict`, PN3), component includes with a computed host pinned (C3b), limits (`limits.project-units`: past it the project model stops and every variable reference is skipped; the default fits a 2 MB extends-heavy configuration; one file above ≈ 1.25 MB is refused, GitLab allows 2 MB; T45 M-4: a tracked-but-ignored file (`git add -f`) is not seen by include globs). Remove Part A's "until then" sentences.
  RED: `readme_behaviour_v1d_mentions_variables` (`tests/readme_keys.rs`: the entry names `--no-variables`, `variable`, `uses`, `strict-resolution`). Planted: drop a key name → red.
  files: README.md, crates/pin-toolkit/tests/readme_keys.rs · verify: TT readme · check: `grep -q 'used at' README.md && ! grep -q 'change no output' README.md` · depends: T36

- [ ] V1d2b.T38: CLOSE-OUT 2b (outline item 21). Main spec §12 rows D392–D409 (and any number Part A took from this range); §14.1 "V1d-2 close-out" (gate counts, timing, what V1d-3 inherits: resolve anyway step 4a, legacy `run` deletion, `run_project` callers); V §5.4 and §8 "as built" notes (step functions, rows, D397 exceeded, D400 touching); V §16 C3b amended (G1 replaced, D409); V §5.3 `resolve_use(…, d)` (D389); `docs/plans/v1d-outline.md` §2 V1d-2 marked done, §5 rows pointed at tasks.
  files: docs/superpowers/specs/{2026-11-09-pin-toolkit-design.md, 2026-11-12-variable-resolution-design.md}, docs/plans/v1d-outline.md · verify: GATE · check: `grep -q '| D409 |' docs/superpowers/specs/2026-11-09-pin-toolkit-design.md && grep -q 'V1d-2 close-out' docs/superpowers/specs/2026-11-09-pin-toolkit-design.md` · depends: T37

- [ ] V1d2b.T39: FINAL REVIEW 2b (review card, Opus read-only: `model: "anthropic/claude-opus-5-5"`). Diff `$B2..v1d2b` against Part B, §C, §E, the outline, V §5.4–§5.7, §8, §10; re-derive two adversarial shapes of its own choosing beyond §G.1 and run them (scratch repo under `.tmp/`). Output `…/2026-11-27-v1d2/final-review-2b.md`; verdict approve / approve-with-fixes / reject. High findings block the owner's merge of `v1d2b`.
  files: none · verify: — · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-27-v1d2/final-review-2b.md` · depends: T38

## Design notes (not router tasks; read first)

### §A Motivation

**A.1 Requirement.** V §5.4 makes one pass per plugin over the whole project: the project model (V1d-1) groups every use of a CI variable, the share check decides which groups may be edited, one lookup per group resolves it, the edit lands at the definition or use site the spec names (§5.5), a post-check proves no other reference changed (VD16), and the rows report it at the edit site with `variable`/`uses` (§8). V1d-1 built the model, the contract and the share check with zero drift; V1d-2 wires them into the binary, closes the model's open gates (R-3, R-4, R-6, PI) first, makes the work budget memory-honest and configurable, and aligns ignore-file reading with git (decision 7). The main risk is a digest of one artifact written where another artifact is read; every lane is built around refusing that.

**A.2 Inventory at `B=b0084fd`** (Part A touch points; the files to read first are this column).

| Piece | Where | Use in V1d-2 |
|---|---|---|
| `Selection` (no `Default`) | `crates/pin-core/src/plugin.rs:228`, `From<KindSet>` l.238 | + `strict` (A.T1) |
| `ProjectEnv` | `plugin.rs:335` | + `units` (A.T1); built by `project_env::build` (A.T25) |
| `Plugin` / `resolve_use` | `plugin.rs:352`–413, l.404 | + `d: &Decision` (A.T1, D389) |
| `DynPlugin`, blanket impl | `plugin.rs:417`, l.446 | + `plan_project` (B.T1) |
| `Ctx::decide_at`, `gitlab_primary`, `own_registry_path`, `trusted_destination` | `run.rs` (`decide_at` in `Ctx`), l.1372, l.952, l.872 | pass decisions (B.T4), env (A.T25), pre-scan (B.T16) |
| `run_project`, `project_with`, `file_table`, `rounds` | `run.rs:1617`, l.1629, l.1587, l.1600 | seam (B.T17, B.T18) |
| `plan_file`, `finish_file`, `ordered_splices`, `overlaps`, `mark_overlaps` | `run.rs:~1712`, `~1757`, l.1807, `~1825`, l.1835 | `finish_file(Vec<Planned>)` (B.T18); `overlaps` unchanged (D400) |
| `pin_inline_image`, `decide_image`, `splice_value`, `splice_update`, `has_escape` | `crates/pin-core/src/oci/decide.rs:195` and above | `plan_image` sibling (A.T18) |
| `Composed::splice`, `Use::splice_end`, `NOT_VERBATIM` | `crates/pin-core/src/origin.rs:313`, l.381, l.204 | route (B.T7) |
| `Project` (`claimed`, `orphans`, `exceeded`) | `origin.rs:160`–170 | driver, post-check, orphans |
| `share::{clip, Seen, Group, groups, Scene, Reach, Outcome, check}` | `crates/pin-core/src/share.rs:17, 26, 39, 49, 141, 150, 213, 247` | decide/check (B.T4, B.T5), clip (B.T13) |
| `files::{ProjectFiles, Globbed, names_registry_vars, Overlay}` | `crates/pin-core/src/files.rs:34, 46, 59, 199` | pre-scan, post-check |
| `Report.orphans`, `render_human_rows`, `VarKeys`, `UseAt` | `crates/pin-core/src/report.rs:143, 312, 96, 88` | suffix (B.T14), orphans (B.T18) |
| `term::escape`, `edit::{coalesce_comments, trailing_comment}` | `crates/pin-core/src/term.rs:18`, `edit.rs:60, 101` | suffix, comments |
| `KEYS`, `name`, rows `WALK_GITIGNORE`, `LIMITS_TAG_LIST_PAGES`, `SUMMARY` | `crates/pin-core/src/keys.rs:362, 177, 393, 402, 824`; tests l.1077, l.1171 | key rows (A.T13–T17) |
| `GitlabCi` `impl Plugin` | `crates/pin-gitlab-ci/src/lib.rs:81` | `resolve_use` (A.T19–T21) |
| `project`, `project_within`, `claim_over`, `inputs_of`, `facts_of` | `crates/pin-gitlab-ci/src/project.rs:201, 211, 239, 339, 327` | strict, units, `enforce_claims` (A.T6) |
| `resolve_component`, `resolve_include` | `crates/pin-gitlab-ci/src/policy.rs:349, 423` | `component_plan`, `include_plan` (A.T20, T21) |
| `Inputs.no_match`, `NoMatch` | `pipeline/mod.rs:77`, `include.rs:165` | A.T6 |
| budget (`MAX_UNITS`, `NODE_UNITS`, `units`, `Meter`) | `pipeline/budget.rs:16, 20, 31`; guards `mod.rs:981, 1097` | A.T23a–T24 |
| `overridden`, `Shadowed` | `pipeline/merge.rs:218, 34` | R-3 (A.T2, T3) |
| occurrence scan, `close`, `Defs::at_site` | `pipeline/occur.rs:324, 570`; `vars.rs:334`; per-pipeline scan `mod.rs:393`, `freeze_shadowed` l.398 | R-4, PI (A.T4, T5) |
| `walk`, `issues`, `WalkWarning`, `Inputs` | `crates/pin-toolkit/src/walk.rs:146, 115, 176, 187` | decision 7 (A.T11) |
| `FsFiles`, `list`, `unsafe_ignore`, `refused`, `unsafe_ignore_up`, `IGNORE_MAX` | `crates/pin-toolkit/src/project_files.rs:101, 184, 29, 34, 60, 23`; test ≈ l.957 | decision 7, R-6 (A.T12) |
| `selection()` | `crates/pin-toolkit/src/enable.rs:152` | `strict` (A.T16) |
| toolkit run loop | `crates/pin-toolkit/src/lib.rs:428–449` (`run_project` l.441), import l.32, walk warnings l.333 | enable (B.T21) |
| config / show / cli | `crates/pin-toolkit/src/config/{env,global,repo,mod,schema}.rs` (`[limits]` `global.rs:230`), `show.rs:207, 417`, `cli.rs:179–182, 433` | keys (A.T13–T17) |

**A.3 Part B touch points** (V1d2b.T0 regenerates the lines at `B2` with `grep -n` on: `fn run_project\b`, `fn project_with`, `fn finish_file`, `fn plan_file`, `fn render_human_rows`, `pub struct Report`, `fn names_registry_vars`, `pub struct Overlay`, `fn plan_project`, `fn resolve_use`, `fn component_plan`, `fn include_plan`, `fn plan_image`, `fn build` (`project_env.rs`), `fn not_read`, `run_project(&routes` (`lib.rs`)).

### §B Approach

**B.1 Pieces.** Part A: (1) entry gates in the model (Lane G); (2) decision 7 in one module used by `walk.rs` and `FsFiles` (Lane I); (3) the settings (Lane K); (4) plugin plans `plan_image`/`component_plan`/`include_plan` behind `resolve_use` (Lane R); (5) memory-honest units and the default (Lane U); (6) `project_env::build` (Lane E). Nothing in the binary calls the model (WIRE0). Part B: (7) the pass: driver + decide/check (Lane P), route/post/merge (Lane T), rows/suffix/orphans (Lane W), pre-scan + seam (Lane F); (8) the library flow test and the checkpoint; (9) the enabling commit with the inventoried snapshot changes; (10) adversarial, acceptance, drift and timing lanes (tests only); (11) reviews, README, close-out.

**B.2 Shape of the diff.** pin-core: `plugin.rs` (+2 fields, +1 parameter, +1 `DynPlugin` method), `oci/decide.rs` (+`plan_image`), `run.rs` (+`RepoReader`, `Repo`, `run_project_in`; `project_with` branches per plugin; `finish_file` takes `Planned`), new `run/pass.rs` + `run/pass/{decide,route,post,rows,prescan}.rs` (≈ 450 lines), `files.rs` (+`names_registry_vars_in`), `report.rs` (suffix), `keys.rs` (3 rows, 1 const). pin-gitlab-ci: model fixes in `pipeline/{merge,occur,mod}.rs`, `vars.rs`; `project.rs` (strict, units, `enforce_claims`); `policy.rs`/`lib.rs` (`resolve_use`); `budget.rs` weights. pin-toolkit: new `ignore_files.rs`, `project_env.rs`; `walk.rs`, `project_files.rs` on `IgnoreSet`; config/cli/show/schemas; `lib.rs` wiring (Part B only). Tests: ≈ 5300 lines.

**B.3 Lane disjointness.**

Part A:

| Lane | Tasks | Files (exclusive) |
|---|---|---|
| 0 | T0–T1 | `pin-core/src/plugin.rs`; toolkit `lib.rs`, `ignore_files.rs`/`project_env.rs` (doc only), `enable.rs` (one literal); literal sites |
| G | T2–T7 | gitlab-ci `pipeline/{merge,occur,mod,include}.rs`, `vars.rs`, `project.rs`, `discover.rs` |
| I | T8–T12 | toolkit `ignore_files.rs`, `walk.rs`, `project_files.rs` |
| K | T13–T17 | pin-core `keys.rs`; toolkit `cli.rs`, `show.rs`, `config/*`, `enable.rs`, `schemas/*`, tests `key_names.rs`, `config_layers.rs`, `limits.rs`, `readme_keys.rs`; `README.md` |
| R | T18–T21 | pin-core `oci/decide.rs`; gitlab-ci `lib.rs`, `policy.rs`, `tests/resolve_use.rs` |
| U (batch A2) | T23a–T24 | gitlab-ci `pipeline/{budget,load,value,merge,mod,occur}.rs`, `vars.rs`, `tests/budget_memory.rs`; pin-core `keys.rs` (one const); `README.md` (one default) |
| E (batch A2) | T25 | toolkit `project_env.rs` |

U overlaps G and K by file, hence batch A2 after Join A1. Cross-lane contracts (fixed by A.T1): `Selection.strict` (K writes, G reads), `ProjectEnv.units` (E writes, G reads), `resolve_use(…, d)` (R implements, Part B calls), `DEFAULT_PROJECT_UNITS` (K defines, U raises).

Part B:

| Lane | Tasks | Files (exclusive) |
|---|---|---|
| 0 | T0–T2 (T1a/b) | this plan; pin-core `run.rs` (`mod pass;`), `plugin.rs`, `run/pass.rs` + `run/pass/*.rs` (stubs); toolkit test files + `tests/support/mod.rs`; `docs/plans/v1d2-snapshots.txt` |
| P | T3–T6 | `run/pass.rs`, `run/pass/decide.rs` |
| T | T7–T11 | `run/pass/route.rs`, `run/pass/post.rs` |
| W | T12–T15 | `run/pass/rows.rs`, `report.rs` |
| F | T16–T18 | `run/pass/prescan.rs`, `files.rs`, `run.rs` |
| X (batch B2) | T22–T26 | toolkit `tests/variables_adversarial.rs` |
| A (batch B2) | T27–T29 | toolkit `tests/variables_groups.rs` + its new snapshots |
| S (batch B2) | T30–T32 | toolkit `tests/variables_sources.rs` + its new snapshots |
| D (batch B2) | T33–T34 | toolkit `tests/drift.rs`, drift fixture/snapshots, `tests/variables_timing.rs`; gitlab-ci `tests/budget_memory.rs` |

Cross-lane contracts (fixed by B.T1, §F.10): the types `PassIn`, `PassOut`, `Planned`, `UseState`, `GroupPlan`, `Routed` and every step signature; the driver (Lane P) calls the other lanes' functions from T3 on (their stubs return "nothing happens": no drop, no group, no splice, no row).

**B.4 Order inside a task.** Read the files named → write the RED tests → stub (typed, `todo!()`-free) → see red (quote it) → implement → green → plant each violation, see red, revert → rustfmt, clippy, measure production lines → `verify:` → commit.

### §C Decisions

| # | Choice | Rationale | Rejected alternative, why |
|---|---|---|---|
| D380 | V1d-2 in two parts: 2a (foundations, branch `v1d2`, zero drift except decision 7 and the three settings) and 2b (the pass, branch `v1d2b`); each mergeable alone | the whole is ≈ 70 tasks; the entry gates and decision 7 stand alone; the pass's output change is reviewed on its own | one plan of ≈ 70 tasks (beyond one review's reach); pass pieces unwired in 2a (2b would be wiring only, 2a unreviewable as behaviour) |
| D381 | Decision 7: own per-directory ignore matching (`ignore_files::IgnoreSet`): files read with `read_ignore` (`O_NOFOLLOW` in the repo, `O_NONBLOCK`, regular, ≤ 1 MiB), matchers built with `GitignoreBuilder::add_line`; the crate's own file reads are off; precedence `.ignore` > `.gitignore` (deepest first) > `info/exclude` > global; one module for `walk.rs` and `FsFiles`; amends D357's M5 text | git ≥ 2.32 does not follow in-tree links; a FIFO must not hang the walk; one reader for both walks (V1d-1 plan review L11) | pre-checking files then letting the crate read them (TOCTOU, and the crate cannot treat one file as absent); refusing the whole listing (today's FsFiles: hides every file from globs and differs from git) |
| D382 | `FsFiles`: an unsafe ignore file is absent and recorded (`not_read()`), the listing stays complete; R-6 re-scoped to the remaining incomplete causes (listing cap, unreadable entry) | follows D381; R-6's intent (assert `incomplete`) applies where incompleteness remains | keeping the refusal for FsFiles only (two rules for one file) |
| D383 | R-3: a conditional include's job map that adds a `variables:` key (or a key `default:` supplies) makes the outer definition the job would read without it occur at that job's readers with `not overridden when <rel> does not match` | the model merges as if every conditional include matched; the unmatched case reads the outer definition | freezing the outer definition outright (blocks unrelated jobs); modelling both branches (two models) |
| D384 | R-4: alias/`!reference` site reads are recorded during the per-pipeline scan and resolved in `close` against every pipeline's definitions (D368 pattern) | a read in an earlier pipeline must see a later pipeline's definitions | a second full scan per pipeline (cost) |
| D385 | PI: a use whose scalar carries an anchor read by an alias elsewhere is `Err` with `the reference is also read through an alias at <f>:<l>` | the edit changes the alias reader's bytes; VD16 sees only uses | relying on the post-check (misses non-use readers) |
| D386 | The claim invariant runs in `GitlabCi::project` (`enforce_claims`): an unclaimed `$` target becomes a claimed `Err` use `internal: reference not modelled` | pin-core cannot tell a `$` target; the plugin can; an internal row is visible, a silent per-file pin is not | checking in pin-core (GitLab syntax in pin-core) |
| D387 | Units weighted so every measured shape costs ≤ 55 B/unit (harness `budget_memory.rs`, counting allocator); the default `keys::DEFAULT_PROJECT_UNITS` rises after that to ⌊500 MB / max B/unit⌋ (≈ 9 M), and `budget::MAX_UNITS` is that constant (one source) | T45 binding row: ≤ 500 MB at the cap, 2 MB extends-heavy fits | raising the cap first (hostile 0.9–2.8 GB, D366 amended); a byte-proportional allowance (padding defeats it) |
| D388 | Settings: `variables` (EC, hidden, pair, two rules labelled `PIN_TOOLKIT_VARIABLES`/`--no-variables`); `strict-resolution` (GREC, Guard) + `plugins.gitlab-ci.strict-resolution` (GR) → `Selection.strict` → `Inputs.no_match`; `limits.project-units` (GEC, `[100 000, 20 000 000]`, Resource) → `ProjectEnv.units`. Visible in Part A, documented as read by the pass (§L L1) | P §9.5, D349, T45 row; one output change for config (Part A), one for the pass (Part B) | hidden until Part B (a `Show` change now and a second schema change later); keys in Part B (2a would ship the gates without their switch) |
| D389 | `resolve_use(ctx, u, p, d: &Decision)`: the pass decides once per use (one debug line, D289) and hands the representative's decision to the plugin; `oci::plan_image` is a sibling of `pin_inline_image` sharing `decide_image`, which stays untouched | no second decision, no drift in the per-file path | the plugin deciding again (duplicate policy lines, possible disagreement); rewriting `pin_inline_image` on top of `plan_image` (drift risk in every image snapshot) |
| D390 | N8: a computed component host takes the literal host's path (`decide(…, Some(&parts.host), …)`): same host gate, same credential lookup by host; `component_plan`/`include_plan` split from the per-file wrappers | the computed value is the host GitLab uses; trust follows the host, not the spelling | a separate trust rule for computed hosts (two rules to keep in sync) |
| D391 | `project_env::build` in the toolkit: hosts in config order (D339) from the effective `gitlab-hosts`, primary/explicit from the GitLab env, origin from the remote, `units` from `limits.project-units`, `registry_image` left to the pre-scan | the toolkit owns config; pin-core stays generic | building it in pin-core (config types do not live there) |
| D392 | Pass entry `DynPlugin::plan_project` + generic `pass::plan<P>`; steps in `run/pass/{decide,route,post,rows,prescan}.rs`; output `Planned { finding, var, col }` per run file | object safety (D353) with typed steps; submodules give lanes disjoint files | one big `pass.rs` (no parallel lanes); a `Finding.var` field (dozens of literals) |
| D393 | Seam `run_project_in(routes, ctx, o, &Repo { root, reader, env })`, `RepoReader = dyn Fn(&Path, Vec<ProjectFile>, u32) -> Box<dyn ProjectFiles + Sync>`; `run_project` keeps today's per-file behaviour (oracle, tests); off Unix the toolkit calls `run_project` and prints one note | `FsFiles` is `pub(crate)` in the toolkit and `#![cfg(unix)]` (T37 N5) | a portable reader now (a second reader, V1g); silently per-file off Unix (a user would not know) |
| D394 | Rounds (D291) run the pass over `Overlay(base, written)`; results for files without a route in the round are discarded | a later name plans on written bytes; a pinned group is `ok` (D293) | one pass for all rounds (alias names would get no rows) |
| D395 | VD15: one semaphore per plugin pass shared by group resolves and per-file targets; `RunOptions.concurrency` documented per pass | D286 deferred this to V1d | a semaphore per file (unbounded total) |
| D396 | Step 3: dropped uses (kind off, `ignore` on composed or written text) become occurrences; every `Ok` use parsed once and decided with its group's class (M4); step 4: share outcomes in VD38 order, leak guard last with the first use as representative | V §5.4 as built; M4 | deciding by the use's own class (a `variable-part` use in a `variable` group would decide differently from its group) |
| D397 | `Project.exceeded`: no group is resolved or written (uses are `Err(OVER)` → skipped rows); per-file targets without `$` are unaffected; a post-check model that exceeds → every edited group `unresolved (internal: the project model exceeds its limit)`, no project edit | main's A2 note; literal pins are today's behaviour (S14) | blocking literal pins too (S14 breaks for large configs) |
| D398 | Route: the representative's edits through `Composed::splice`/`splice_end` for every use; disagreement → `internal: uses route differently`; an escaped edit-site token → `skipped (edit site has escapes)` before splicing (row 36), `NOT_VERBATIM` stays internal; `Plan.comment` via `trailing_comment` on the edit line, none → `skipped (no safe place for comment)` | V §5.4 step 6, V1c L2 unification | showing `NOT_VERBATIM` to users (an internal text for a policy case) |
| D399 | Post-check: apply in memory, model again over `Overlay`, (a) planned text per edited use, (b) every other use unchanged; failing groups lose edits; one more round; a second failure keeps no project edit | VD16 | comparing only edited files (misses a use elsewhere reading a changed scalar) |
| D400 | Merge: a per-file finding at a group's edit site is dropped (one edit, the group row); remaining group/per-file splices that overlap **or touch** → both `internal: overlapping edits`; `run.rs` `overlaps` unchanged | T43 N1 (`image_paths_literal_def_one_edit`); per-file comment insertions at one offset stay legal | changing `overlaps` globally (per-file drift); two edits at one scalar (double digest) |
| D401 | Rows: group row at the edit site (run file) else the first run use site else none; skip rows per distinct (use site, reason); order (line, column) per file; no dedup by (at, context); `variable` only at definition edit sites; `uses` when a site differs | V §5.4 step 9, §8, D285 | dedup by site (hides a second context) |
| D402 | VD30 suffix (≤ 3 sites, `… +n more`) through `term::escape`; texts from `Use.context`, `Definition.name`, `Occurrence.what` through `share::clip` | T43 N2, M4 | escaping only the name |
| D403 | Orphan note: pinned/updated definitions in `Project.orphans` files → `PassOut.orphans` → `Report.orphans` → `summary_orphan_note` | VD61, S51, row 72 | listing every orphan definition (noise) |
| D404 | Pre-scan: whole names `CI_REGISTRY_IMAGE`/`CI_REGISTRY` in run files → one `own_registry_path` before the model; a context file the model read naming them while the env has none → fetch and evaluate once more (L10) | D320, VD60, VD72, L10 | scanning every repository file (reads outside the model) |
| D405 | `FsFiles::not_read()` drained after each project and printed as decision 7's warning, deduped by path with the walk's warnings | one warning per file per run | printing both (duplicates) |
| D406 | Snapshot inventory (`docs/plans/v1d2-snapshots.txt`, 8 files) and VAR0; drift corpus 1 byte-identical (S14), corpus 2 with variables recorded once (B.T33); D289 multiset extended to the pass's decision lines | outline items 14–16 | re-recording all snapshots (hides drift) |
| D407 | Adversarial lane at the binary: exact bytes + `assert_no_wrong_digest` with author-derived readers per job + distinct fake digests per `repo:tag` | V1d-1's highs were found by hand at this level; bytes are the criterion | model-level assertions only (miss routing and merge) |
| D408 | Timing/memory budget on the 2 MB extends-heavy config with variables: release wall ≤ 5 s, peak heap ≤ 500 MB | T45 binding row; outline item 18 | no budget (regressions unseen) |
| D409 | G1's per-file `skipped (templated host)` is replaced by the model's entry uses in both forms (V §16 C3b amended); the per-file text stays reachable only without the pass (off Unix, exceeded) | outline item 12 | keeping both rows (duplicate rows for one site) |

Part A uses D380–D391 (12 numbers, none taken from Part B's range).

### §D Behaviour

**D.1a Part A output changes (complete list).** (1) Walk (`walk.rs`): an unsafe in-repo `.gitignore`/`.ignore`/`info/exclude` → warning line `pin-toolkit: warning: <path>: ignore file not read (<reason>)` and the files it would hide are walked (before: followed, read, or hung). (2) `config show`: `strict-resolution = true` (global section), `[limits] project-units = <default>`, with `--no-variables`/`PIN_TOOLKIT_VARIABLES=false` two `pin.rules[i]` lines origin `cli`/`env`, `[plugins.gitlab-ci] strict-resolution = …` when set. (3) Schemas `crates/pin-toolkit/schemas/{global,repo}.schema.json`: `strict-resolution`, `plugins.gitlab-ci.strict-resolution`, `limits.project-units` (global only). (4) README: keys table rows, settings reference, environment list (`PIN_TOOLKIT_VARIABLES`, `PIN_TOOLKIT_STRICT_RESOLUTION`, `PIN_TOOLKIT_PROJECT_UNITS`), the V1d behaviour entry. (5) CLI: `--variables`/`--no-variables`, `--strict-resolution`/`--no-strict-resolution`, `--project-units`. Tests changed by name: `fs_glob_refuses_unsafe_gitignore` (replaced, D382), `env_names_are_the_known_set`, `flags_follow_leaf_rule` data, `key_names.rs`, `readme_keys.rs` expectations (new names only). No snapshot changes (SNAP0).

**D.1b Part B output changes.** Variable references resolved per V §5.4/§5.5 (rows at edit sites, `variable`/`uses` JSON keys, human suffix, skipped rows with the §5.6 texts, the orphan summary note, the G1 replacement), `strict-resolution` and `limits.project-units` in effect, decision 7 warnings from `FsFiles`, the off-Unix note. The 8 inventoried snapshots change in B.T21; existing tests asserting `templated host` for computed hosts change in B.T21 (named there).

**D.2a Why Part A cannot drift otherwise.** WIRE0 keeps `run.rs` and the toolkit's `lib.rs` untouched (bar two `mod` lines), so no project model runs in the binary; `plan_image` is a sibling (D389); `component_plan`/`include_plan` keep the per-file wrappers' output (SNAP0); the `--no-variables` rules match only variable subjects, which the per-file path never decides (guard `no_variables_changes_no_literal_row`); decision 7 on safe trees equals the crate (oracle, A.T10).

**D.2b Snapshot inventory reasons.** In: the 4 fixtures with variable references the binary now groups (`ci-components`: computed-host components; `ci-images-edge`, `ci-include-components`, `ci-pipeline`: `$` images/includes) × `pin` × {human, json}. Out: pin-gitlab-ci `…__file.snap` (per-file driver), `ci-update-helm-oci` × 4 (helm-oci script targets stay per-file; expected unchanged, VAR0 proves it), drift snapshots (corpus 1 has no `$`).

**D.3 Carry-overs (outline §2, §5, §7; §14.1; reviews) → home.**

| Item | Home |
|---|---|
| Outline 1 DynPlugin entry + resolve_use (images, components N8, includes) | B.T1, A.T18–T21 |
| 2 ProjectEnv + pre-scan L10 (D320) | A.T25, B.T16 |
| 3 keys (D288, D349, D348 wiring) | A.T13–T16, A.T6 |
| 4 image-paths, kinds, ignore in the pass (D334, VD9, VD10) | A.T6 (via `Selection`), B.T4 |
| 5 FsFiles from the table, seam, cfg(unix), Overlay, claims dropped, invariant, `%NAME%` per-file | B.T17, B.T18, B.T21, B.T3, A.T6 |
| 6–8 steps 3–5, VD15, VD63 | B.T4–T6 |
| 9 route, comments, row 36 vs NOT_VERBATIM, N1, PI | B.T7, B.T8, B.T11, A.T5 |
| 10 post-check, `Project.exceeded` | B.T9, B.T10 |
| 11 write once, context never written, D78 | B.T18, B.T11, Invariants |
| 12 rows, VD30, N2, C3b/G1 | B.T12–T14, A.T7, B.T21, B.T30 |
| 13 orphan note | B.T15, B.T18, B.T32 |
| 14 D289 | B.T33 |
| 15–16 inventory, VAR0, corpora | B.T2, B.T21, B.T33 |
| 17 binary acceptance | B.T27–T32 (§E) |
| 18 timing | A.T24 (cap), B.T34 |
| 19 reviews | A.T22, A.T26, A.T30, B.T20, B.T35, B.T39 |
| 20 README | A.T28, B.T37 |
| 21 close-out | A.T29, B.T38 |
| §5 T45: memory-honest units, `project-units` | A.T23a–T24, A.T17, A.T6 |
| §5 decision 7 (walk.rs + FsFiles) | A.T8–T12 |
| §5 R-3, R-4, R-6 (entry gates) | A.T2, A.T3, A.T4, A.T12; enforced at B.T21 |
| §5 M4 clip, N2 escape, N4 close-out text | B.T13, B.T14, B.T37 |
| §5 M2 residuals (1.25 MB file; project() twice, budget per run) | B.T37 (README), B.T9 (post-check model has its own meter: `project()` starts a fresh `Meter`), B.T35 |
| §5 M5 residuals (TOCTOU, `.git` file, host excludes) | A.T26, B.T35, §J |
| §5 T45 M-4 (git index) | §J, B.T37, §L L11 |
| §5 shared ignore builder (third copy) | A.T9–T12 |
| §5 rows no dedup, D285 order, D291–D293 | B.T13, B.T18, B.T27 (S15) |
| §5 new pass walks memoised + budget tests | §K R3 |
| §5 GitLab ground truth | §J (owner-run) |
| R-7 (field doc of `exceeded`) | A.T6 (doc line: the occurrence-scan cut is not covered) |

### §E Scenario coverage

Binary tests unless marked. File: G = `variables_groups.rs`, S = `variables_sources.rs`, X = `variables_adversarial.rs`, D = `drift.rs`, C = `config_layers.rs`.

| Scenario / row | Check (task) | Planted violation → red |
|---|---|---|
| S1 | G `s01_shared_image_variable` (T27); unit `group_row_at_definition` (B.T12) | `variable` at use-site rows → B.T12 red; stop dropping claimed targets → duplicate rows in `s01_` |
| S2 | G `s02_already_pinned_ok` (T27) | pin again → red |
| S3 | G `s03_tag_variable_part` (T27) | flip `variable-part` default → red |
| S4 | G `s04_two_artifacts_unresolved` (T28) | skip rule 1 → writes `TAG` (red) |
| S5 | G `s05_also_used_skipped` (T28) | drop the occurrence rule → writes `APP_VERSION` |
| S6 | S `s06_undefined_skipped` (T30) | — (V1c text; plant: drop the undefined reason → red) |
| S7 | G `s07_job_override` (T29); X `adv_extends_job_override` (T24) | bind job var in global scope → red |
| S8 | S `s08_computed_host_component` × forms/spellings (T30) | keep per-file `templated host` → red |
| S9 | S `s09_ref_variable_in_include` (T30) | resolve the ref variable → red |
| S10 | G `s10_composed_definition_tag` (T27) | route to the use site → red |
| S11 | G `s11_update_at_tag` (T27) | update at use site → red |
| S12 | G `s12_context_definition_skipped` (T29) | write a context file → red |
| S13 | S `s13_this_repo_ci_file` (T30) | — (`--check` exit 0; plant: treat `$[[ … ]]` as a name → red) |
| S14 | D corpus 1 byte-identical (T33) | any per-file drift → DRIFT red |
| S15 | G `s15_second_run_edits_nothing` (T27); `pass_flow` (B.T19) | pin again on run 2 → red |
| S16 | G `s16_both_classes_off_{rule,env,flag}` (T29) | skip the pass when both off → `$REG/app:1.2` not pinned |
| S17 | G `s17_variable_part_off` (T29) | — (plant: off applies to `variable` → red) |
| S18 | G `s18_push_args_reader` (T28) | push-args writes `TAG` |
| S19 | G `s19_env_only_reader` (T28) | env-only chain writes `TAG` |
| S20 | G `s20_unresolvable_sibling` (T28) | drop `Failed.defs` → writes `V` |
| S25 | G `s25_conflict_in_context` (T28) | skips before rule 1 → shows skipped |
| S26 | S `s26_ci_env_equal_output` (T30) | read `GITLAB_CI` env into facts → red |
| S35 | G `s35_service_style_off_reader` (T29) | drop off uses → writes `TAG` |
| S50 | S `s50_own_registry_api` (+ CI, repo-only host) (T31) | drop whole-name `CI_REGISTRY_IMAGE` → skipped |
| S51 / row 72 | S `s51_orphan_note` (T32); unit `orphan_pinned_definition_listed` (B.T15) | note only with other summary lines → red |
| S65 | S `s65_own_path_api_off` (T31) | request without the switch → red |
| S67 (a)(c)(d) | S `s67a_`, `s67c_`, `s67d_` (T31) | pre-scan by substring → (d) request |
| rows 16, 17, 35b, 53, 54, 55, 57 | G `row16_`, `row17_`, `row35b_`, `row53_`, `row54_`, `row55_`, `row57_` (T28) | as S4/S5/S18–S20/S25 |
| rows 18, 45, 49, 50, 52, 56, 65, 66 | G `row18_`, `row45_`, `row49_`, `row50_`, `row52_`, `row56_`, `row65_`, `row66_` (T29) | waive rule 2 without `explicit` → `row49_`; update across parts → `row50_` |
| row 19 | G `row19_one_lookup_five_uses` (T27); unit `one_resolve_per_group` (B.T6) | resolve every use → red |
| rows 36, 37, 38, 44, 51 | S `row36_`, `row37_`, `row38_`, `row44_`, `row51_` (T30) | splice an escaped site → `row36_` red |
| PT-C14 | C `config_show_no_variables` (A.T14); G `s16_both_classes_off_flag` (B.T29) | rules at the repo layer → red |
| D348/D349 at the binary | S `strict_resolution_*` (T32); X `adv_r2_lenient_no_match` (T25) | plugin key always wins → red |
| VD16 | `vd16_property_over_fixtures` (B.T19); X `adv_post_check_refusal` (T26) | skip post-check + rule 1 off → red |
| V1d-1 highs W1–W5, H-1 (PA–PH, realistic), PI, H-2, R-1–R-4, M1, N1 | X T22–T26 (one test each, §G.1) | per task |
| Decision 7 | unit A.T8–T12; S warning dedup (T32) | per task |

### §F Snippets

**F.1 Part A scaffold fields** (`plugin.rs`).

```rust
pub struct Selection {
    // …existing fields…
    /// `strict-resolution` for this plugin (D349): the model's strict half,
    /// e.g. a no-match include glob is an error (D348); `From<KindSet>`: true.
    pub strict: bool,
}
pub struct ProjectEnv {
    // …existing fields…
    /// The project model's work budget (`limits.project-units`, D387);
    /// `None` = the plugin's default.
    pub units: Option<usize>,
}
async fn resolve_use(&self, _ctx: &Ctx, _u: &Use<Self::Target>, _p: &Self::Parsed, _d: &Decision) -> Plan;
```

**F.2 R-3** (`merge.rs`, `occur.rs`).

```rust
/// A key a conditional include's job map adds (D383).
pub(crate) struct Added { pub job: String, pub key: AddedKey, pub rel: String }
pub(crate) enum AddedKey { Variable(String), Job(String) }
// Shadowed { …, pub added: Vec<Added> }
// close: for a in &shadowed.added {
//   Variable(n): def = outer_def(job, n)  (global or default: binding the job would read)
//                for u in uses_in(job) reading n: occurrences.push(Occurrence { def, at: u.at, what: format!("not overridden when {} does not match", a.rel) })
//   Job(k) if default supplies k: for each var v the default value of k reads in job's scope:
//                occurrences.push(Occurrence { def: def_of(v), at: default_site(k), what: …same… })
// } each step ticks steps::tick()
```

**F.3 R-4 and PI** (`occur.rs`, `mod.rs`).

```rust
// R-4: per pipeline: scan records Read { site, at, what } instead of Defs::at_site(site);
// close(uses, scan, defs): for r in reads { for d in defs.at_site_all(r.site) { push Occurrence } }  (all pipelines' defs, after freeze_shadowed)
// PI: anchors: HashMap<Site /*anchored scalar*/, Vec<At /*alias reads*/>>, built once per file (memo);
// for each Use u with value Ok and u.at's scalar in anchors with a read outside u.at:
//   u.value = Err(Failed { reason: Skip::new(Policy, format!("the reference is also read through an alias at {}:{}", clip(f), l)), defs: composed_defs(u), as_seen: None })
```

**F.4 `project.rs`.**

```rust
pub(crate) fn inputs_of(env: &ProjectEnv, sel: &Selection) -> Inputs {
    Inputs {
        image_paths: sel.image_paths.clone(),
        no_match: if sel.strict { NoMatch::Strict } else { NoMatch::GitLab },
        ..Inputs::new(predefined::computed(&facts_of(env)))
    }
}
fn project(…) -> Option<Project<Target>> { Some(project_within(files, env, sel, env.units.unwrap_or(budget::MAX_UNITS))) }
/// Claims every `$` target the model missed (D386); `MAX_INCLUDES` cut-offs are claimed by `claim_over`.
fn enforce_claims(p: &mut Project<Target>, targets: &[(FileId, Target)]);
```

**F.5 `ignore_files.rs`.**

```rust
pub(crate) const IGNORE_MAX: u64 = 1 << 20;
pub(crate) struct NotRead { pub path: PathBuf, pub reason: &'static str }
/// `Ok(None)` absent; `Err(reason)` refused (D381).
pub(crate) fn read_ignore(path: &Path, follow: bool) -> Result<Option<String>, &'static str>;
pub(crate) struct IgnoreSet {
    names: &'static [&'static str], git: bool, git_root: Option<PathBuf>,
    dirs: Mutex<HashMap<PathBuf, Option<Arc<Gitignore>>>>,
    exclude: Option<Gitignore>, global: Option<Gitignore>,
    not_read: Mutex<Vec<NotRead>>, errors: Mutex<Vec<ignore::Error>>,
}
impl IgnoreSet {
    pub(crate) fn new(root: &Path, names: &'static [&'static str], git: bool) -> Self;
    pub(crate) fn ignored(&self, path: &Path, is_dir: bool) -> bool; // deepest dir first; .ignore before .gitignore; then exclude; then global
    pub(crate) fn not_read(&self) -> Vec<NotRead>;
    pub(crate) fn errors(&self) -> Vec<ignore::Error>;
}
// walk.rs: WalkBuilder::new(dir).ignore(false).git_ignore(false).git_global(false).git_exclude(false)
//   .parents(false).hidden(false).filter_entry(move |e| e.file_name() != ".git" && !set.ignored(e.path(), is_dir(e)))
```

**F.6 Key rows** (`keys.rs`).

```rust
Key::new(name::VARIABLES, Kind::Bool, Dflt::Bool(true), E.or(C), "Resolve CI variables (off: two where rules)")
    .env("PIN_TOOLKIT_VARIABLES").flags(&["--variables", "--no-variables"]).show(Show::Hidden),
Key::new(name::STRICT_RESOLUTION, Kind::Bool, Dflt::Bool(true), GREC, "Strict model resolution (e.g. no-match include globs)")
    .env("PIN_TOOLKIT_STRICT_RESOLUTION").flags(&["--strict-resolution", "--no-strict-resolution"]).class(Class::Guard).guard(true),
Key::new(name::GITLAB_CI_STRICT_RESOLUTION, Kind::Bool, Dflt::Unset, G.or(R), "strict-resolution for gitlab-ci"),
Key::new(name::LIMITS_PROJECT_UNITS, int(MIN_PROJECT_UNITS as u64, MAX_PROJECT_UNITS as u64), Dflt::Int(DEFAULT_PROJECT_UNITS as u64), GEC, "Max work units of one project model")
    .env("PIN_TOOLKIT_PROJECT_UNITS").flags(&["--project-units"]).class(Class::Resource),
// effective strict per plugin (D349): max layer of (global key, plugin key); tie → plugin key
```
(The builder method names follow `keys.rs`; `guard(true)` is whatever the existing `Class::Guard` rows use.)

**F.7 Plans** (`oci/decide.rs`, `policy.rs`, `lib.rs`).

```rust
pub async fn plan_image(ctx: &Ctx, r: &ImageRef, d: &Decision, composed: &str) -> Plan;
pub(crate) async fn component_plan(ctx: &Ctx, at: (&str, usize), parts: &ComponentParts, d: &Decision) -> Plan;
pub(crate) async fn include_plan(ctx: &Ctx, at: (&str, usize), host: &str, project: &str, reference: &str, d: &Decision) -> Plan;
async fn resolve_use(&self, ctx: &Ctx, u: &Use<Target>, p: &Parsed, d: &Decision) -> Plan {
    let at = (/* display of u.at.file */, u.at.line);
    match p {
        Parsed::Image(r) => plan_image(ctx, r, d, &composed_text(u)).await,
        Parsed::Component(parts) => policy::component_plan(ctx, at, parts, d).await,
        Parsed::Include { host, project, reference } => policy::include_plan(ctx, at, host, project, reference, d).await,
    }
}
```

**F.8 Budget** (`budget.rs`). `NODE_UNITS`, `copy_units(bytes)`, `key_units(bytes)` set from the harness table; `pub(crate) const MAX_UNITS: usize = pin_core::keys::DEFAULT_PROJECT_UNITS;`. Harness: `#[global_allocator] static A: Peak = Peak::new();` (`alloc`/`dealloc` update `live` and `peak` atomics; `reset_peak()`); per shape: build texts → `reset_peak()` → `GitlabCi.project(&files, &env, &sel)` → assert `exceeded` and `peak − baseline ≤ 55 × cap`.

**F.9 `project_env::build`** — signature in A.T25; the GitLab env type is whatever `Ctx` is built from (`env.gitlab.primary`, `env.gitlab.hosts`, `run.rs` tests l.2500); the implementer reads `lib.rs` around l.420 for where the run builds it and where the project's remote is known (`own_path`).

**F.10 The pass** (`run/pass.rs`; B.T1 declares, Lanes fill).

```rust
pub struct PassIn<'a> { pub files: &'a dyn ProjectFiles, pub env: &'a ProjectEnv, pub sel: &'a Selection, pub concurrency: usize }
pub struct PassOut {
    pub files: BTreeMap<FileId, Result<Vec<Planned>, ScanError>>, // every run file of the round
    pub orphans: Vec<(String, usize)>,
}
pub struct Planned { pub finding: Finding, pub var: Option<VarKeys>, pub col: usize }
impl Planned { pub fn plain(finding: Finding) -> Self { Self { finding, var: None, col: 0 } } }
pub(crate) struct UseState { pub seen: Seen, pub decision: Option<Decision>, pub location: Option<Location>, pub parse_err: Option<Skip> }
pub(crate) struct GroupPlan { pub group: Group, pub outcomes: Vec<Outcome>, pub row: Option<Skip>, pub rep: Option<usize> }
pub(crate) struct Routed { pub group: usize, pub plan: Plan, pub splices: Vec<(FileId, Splice)>, pub row: Option<Skip> }

// DynPlugin (plugin.rs):
fn plan_project<'a>(&'a self, ctx: &'a Ctx, i: PassIn<'a>) -> LocalBoxFuture<'a, Option<PassOut>>;
// blanket impl: Box::pin(pass::plan(self, ctx, i))

pub(crate) async fn plan<P: Plugin>(p: &P, ctx: &Ctx, i: PassIn<'_>) -> Option<PassOut> {
    let env = prescan::env(ctx, i.files, i.env).await;                       // Lane F
    let mut project = p.project(i.files, &env, i.sel)?;
    let env = match prescan::again(ctx, i.files, &env).await {               // Lane F (L10)
        Some(e) => { project = p.project(i.files, &e, i.sel)?; e }
        None => env,
    };
    let (states, parsed) = decide::uses(p, ctx, &project, &env, i.sel).await; // Lane P
    let groups = decide::check(&project, &states, &parsed, i.files);           // Lane P
    let sem = Semaphore::new(i.concurrency.max(1));                            // VD15
    let (per_file, plans) = both(per_file(p, ctx, &i, &project.claimed, &sem),
                                 resolve(p, ctx, &project, &states, &parsed, &groups, &sem)).await;
    let routed = route::edits(&project, &groups, plans, i.files);              // Lane T
    let routed = post::check(p, &i, &env, &project, routed);                   // Lane T
    let merged = route::merge(per_file, &routed, &groups, &project, i.files);  // Lane T
    Some(rows::assemble(&project, &states, &groups, &routed, merged, i.files)) // Lane W
}
// prescan.rs
pub(crate) async fn env(ctx: &Ctx, files: &dyn ProjectFiles, env: &ProjectEnv) -> ProjectEnv;
pub(crate) async fn again(ctx: &Ctx, files: &dyn ProjectFiles, env: &ProjectEnv) -> Option<ProjectEnv>;
// run.rs (Lane F)
pub type RepoReader<'a> = dyn Fn(&Path, Vec<ProjectFile>, u32) -> Box<dyn ProjectFiles + Sync> + 'a;
pub struct Repo<'a> { pub root: &'a Path, pub reader: &'a RepoReader<'a>, pub env: ProjectEnv }
pub async fn run_project_in(routes: &[Route<'_>], ctx: &Ctx, o: RunOptions, repo: &Repo<'_>) -> Report;
```
`both` = the crate's own `join_all` pattern (`plugin.rs`, after the blanket impl) over two futures; no new dependency. Stubs (B.T1): `prescan::env` → `env.clone()`, `again` → `None`, `decide::uses` → every use `UseState::default()`, `check` → no group, `route::edits` → empty, `post::check` → identity, `merge` → per-file only, `rows::assemble` → per-file rows only.

**F.11 Decide** (`decide.rs`): `pub(crate) async fn uses<P: Plugin>(p, ctx, project, env, sel) -> (Vec<UseState>, Vec<Option<P::Parsed>>)`; `pub(crate) fn check<T>(project: &Project<T>, states: &[UseState], parse_err: &[Option<Skip>], files: &dyn ProjectFiles) -> Vec<GroupPlan>`; group class → `Where` by `Class` (literal / variable / variable-part).

**F.12 Route, post, merge**: `pub(crate) fn edits<T>(project: &Project<T>, groups: &[GroupPlan], plans: Vec<(usize, Plan)>, files: &dyn ProjectFiles) -> Vec<Routed>`; `pub(crate) fn check<P: Plugin>(p: &P, i: &PassIn<'_>, env: &ProjectEnv, first: &Project<P::Target>, routed: Vec<Routed>) -> Vec<Routed>`; `pub(crate) fn merge<T>(per_file: BTreeMap<FileId, Result<Vec<Planned>, ScanError>>, routed: &[Routed], groups: &[GroupPlan], project: &Project<T>, files: &dyn ProjectFiles) -> BTreeMap<FileId, Result<Vec<Planned>, ScanError>>`; `fn touch(a: &Splice, b: &Splice) -> bool { a.start == b.start || a.end == b.start || b.end == a.start }` (applied with `overlaps` between a group splice and a per-file splice only).

**F.13 Rows**: `pub(crate) fn assemble<T>(…) -> PassOut` = `group` + `skips` per group, `orphans`, then `order` per file (stable by (line, col)); suffix in `report.rs`: `fn suffix(v: &VarKeys) -> Option<String>` = `format!("  (${} used at {})", escape(name), sites)`, sites = first 3 `file:line` escaped, joined `, `, then `, … +{n} more`.

**F.14 Test helpers** (`crates/pin-toolkit/tests/support/mod.rs`, B.T1).

```rust
/// The digest the fakes serve for `reference` (`repo:tag`), distinct per reference.
pub fn digest_of(reference: &str) -> String;
/// Every line that differs between `before` and `after` (file → text) is listed in `readers` as
/// (file, 1-based line, composed reference of every job reading it); they are one artifact and the
/// digest added on that line is `digest_of` it. Lines not listed are unchanged.
pub fn assert_no_wrong_digest(before: &BTreeMap<String, String>, after: &BTreeMap<String, String>, readers: &[(&str, usize, &[&str])]);
/// Writes `files` into a scratch repo, runs the binary with `args` against the fakes; (output, files after).
pub fn run_pass_repo(files: &[(&str, &str)], args: &[&str]) -> (Output, BTreeMap<String, String>);
```
B.T1 first checks that `tests/common` fakes serve distinct digests per `repo:tag`; if they do not, `support` registers per-reference manifests on the wiremock registry itself (pin-gitlab-ci's `tests/common` stays untouched).

### §G Test data

**G.1 Shapes** (files are `.gitlab-ci.yml` unless named; `reg` = `reg.example.com`).
- W1: `variables: {A: &v "1.0", B: *v}`; `a: {image: reg/app:$A}`; `b: {image: reg/lib:$B}` → nothing pinned at `A`'s scalar (read as app and lib).
- W2: `variables: {A: &v reg/app:1.0, B: *v}`; `a: {image: $A}`; `b: {script: [echo $B]}` → `A` skipped (also read).
- W3b/W4: `variables: {REG: r1.example.com, IMG: &img "$REG/app:1.0"}`; `a: {image: $IMG}`; `b: {variables: {REG: r2.example.com}, services: [*img]}`.
- W3c: `a: {image: $IMG}`; `.tpl: {image: &img "$REG/app:1.0"}`; `variables: {REG: r1.example.com, IMG: *img}`; `c: {extends: .tpl, variables: {REG: r2.example.com}}`.
- W5: `.vars: {variables: {A: "1.0"}}`; `a: {variables: {B: !reference [.vars, variables, A]}, image: reg/lib:$B}`; `c: {extends: .vars, image: reg/app:$A}`.
- H-1 PA: `variables: {TAG: &t "1.0"}`; `a: {image: reg/app:$TAG}`; `b: {parallel: {matrix: [{VER: [*t]}]}, image: reg/lib:$VER}`. PB: rules variables `*t`. PC2: `script: [!reference [variables, TAG]]`. PG: services variables `*t`. PH: include inputs `*t`. Realistic: `variables: {PY: &py "3.12"}`; `test: {parallel: {matrix: [{V: [*py, "3.11"]}]}, image: python:$V-slim}`; `build: {image: python:$PY}`.
- PI: `variables: {REG: r1.example.com}`; `a: {image: &i "$REG/app:1.0"}`; `b: {parallel: {matrix: [{IMG: [*i]}]}, script: [docker pull $IMG]}`.
- H-2: `variables: {VERSION: "1.0", IMAGE: registry.example.com/app:$VERSION}`; `include: [{local: ci/arm.yml, rules: [{if: $ARM}]}]`; `build: {image: $IMAGE}`; `ci/arm.yml`: `variables: {IMAGE: registry.example.com/app-arm:$VERSION}`.
- R-1 P1: `include: [base.yml, {local: over.yml, rules: [{if: $X}]}]`; `other: {image: reg/app:$TAG}`; `job: {extends: .tpl, variables: {TAG: "2.0"}}`; `base.yml`: `.tpl: {image: reg/lib:$TAG}`; `over.yml`: `.tpl: {image: reg/app:$TAG}`.
- R-2 P7: `include: 'ci/*.yml'`; `b: {image: reg/lib:$TAG}`; `ci/a.yml`: `variables: {TAG: "1.0"}`, `job: {image: reg/app:$TAG}`; listing made incomplete (unreadable `ci/sub/`).
- R-3 P5: `include: [base.yml, {local: over.yml, rules: [{if: $X}]}]`; `variables: {TAG: "1.0"}`; `other: {image: reg/app:$TAG}`; `base.yml`: `job: {image: reg/lib:$TAG}`; `over.yml`: `job: {variables: {TAG: "2.0"}}`.
- R-3b: `include: [base.yml, {local: over.yml, rules: [{if: $X}]}]`; `variables: {TAG: "1.0"}`; `base.yml`: `default: {image: reg/lib:$TAG}`, `job: {script: [x]}`, `other: {image: reg/app:$TAG}`; `over.yml`: `job: {image: reg/app:$TAG}`.
- R-4 P6: run files `.gitlab-ci.yml` (`include: [f.yml, g.yml]`, `g.yml` overrides `TAG`) and `other.yml` (orphan root: `include: f.yml`, `a: {image: reg/app:$TAG}`, `b: {parallel: {matrix: [{VER: ["2"]}]}}`); `f.yml`: `variables: {TAG: &t "1.0"}`, `b: {parallel: {matrix: [{VER: [*t]}]}, image: reg/lib:$VER}`.
- M1 (D379): `include: [{local: base.yml}, {local: over.yml, rules: [{if: $X}]}]`; `a: {image: other:$TAG}`; `base.yml` `TAG: 1.0`; `over.yml` `TAG: 2.0`; orphan `p2.yml`: `include: base.yml`, `b: {image: app:$TAG}`.
- N1: `plugins.gitlab-ci.image-paths = ["variables.TOOLS_IMAGE"]`; `variables: {TOOLS_IMAGE: reg/tools:1.0}`; `job: {image: $TOOLS_IMAGE}` → one edit at `TOOLS_IMAGE`, one row (group, `variable = TOOLS_IMAGE`).
- Trigger (row 44): parent `variables: {TAG: "1.0"}`, `deploy: {trigger: {include: child.yml, forward: {yaml_variables: true}}}`, `build: {image: reg/app:$TAG}`; `child.yml`: `job: {image: reg/lib:$TAG}`.

**G.2 Oracle trees** (A.T10): (1) `*.yml` + `!keep.yml`; (2) `/top.yml` anchored; (3) `build/` dir-only; (4) `a/.gitignore` `*.yml`, `a/b/.gitignore` `!x.yml`; (5) `.ignore` `x.yml` vs `.gitignore` `!x.yml`; (6) `.git/info/exclude` `secret.yml`; (7) nested repository `sub/.git` with its own `.gitignore`; (8) no `.git` (outside a repository: only `.ignore`); (9)–(16) = (1)–(8) with `gitignore = false`. Oracle: `WalkBuilder` with `$B`'s `walk.rs` options; property: equal file sets.

**G.3 Strict table** (A.T16): (global key layer/value, plugin key layer/value) → effective: (G t, —) t; (G f, —) f; (G t, G f) f (tie → plugin); (G f, R t) t; (R f, R t) t (tie → plugin); (C f, R t) f; (E f, G t) f; (—, —) t.

**G.4 Budget shapes** (A.T23a/T24, B.T34): flat (2000 jobs × 200 globals × 50 includes, `mod.rs:981`), extends-heavy (60 globals; `.rules-a` 35 rules; `.base` image, before_script, cache, artifacts, 20 variables; jobs `extends: [.base, .rules-a]` with 3 variables and a 4-line script; 2500 jobs ≈ 413 KB, 12 000 jobs ≈ 1.98 MB), merge fan-out (`<<:` K = M = 1560), long keys (keys of 4 KB), four 1 MB flow sequences. B.T34 adds 200 `image: $IMG_<n>` uses with `IMG_<n>` globals.

**G.5 Post-check backstop shape** (B.T19, B.T26): `variables: {TAG: "1.0"}`; `j1: {image: reg/app:$TAG}`; `j2: {image: reg/app:$TAG-slim}` → rule 1 refuses (`app:1.0` vs `app:1.0-slim`); with rule 1 planted off, the post-check refuses (`unresolved (internal: edit changes another reference)`); with both off, red.

**G.6 Drift corpus 2** (B.T33): `ci-variables.yml` = S1 (`GO_IMAGE` used twice), S3 (`TAG` + `app:$TAG`), S5 (`APP_VERSION` also in `script`), S10 (`IMG: "$REG/app:$TAG2"`), `image: $REG/app:1.2`, a component `$CI_SERVER_FQDN/g/p/name@1.2.0`, and one literal image (per-file).

### §H Type checking and testing strategy

- No principles document exists in the repository (no `AGENTS.md`); the gate is the Invariants above, checked per task (verify/check) and per part (sweeps T27/B.T36, reviews).
- Type checker: `rustc` + `clippy -D warnings` (per task in `verify:`, every feature leg at lane ends via LEGS/V_CORE). Expected rejections: missing `strict`/`units` fields in literals (A.T1 lists them), the `resolve_use` arity (A.T1), private types in `DynPlugin::plan_project` (the pass types are `pub` in a private module, D392), `#![cfg(unix)]` `FsFiles` used off Unix (B.T21's `cfg` gate; `cargo check --target` for a non-unix target is not available offline: §J).
- pin-core unit: pass steps on a fake plugin over `MemFiles` (B.T3–T18); `plan_image` ≡ `pin_inline_image` property (A.T18); suffix (B.T14); key rows (A.T13–T17). Needs `--all-features` (MemFiles, yaml).
- pin-gitlab-ci pipeline unit: entry gates and budget tests (A.T2–T7); integration with wiremock fakes: `tests/resolve_use.rs` (A.T19–T21), `tests/budget_memory.rs` (counting allocator, one test thread; A.T23a–T24, B.T34), `tests/pass_flow.rs` (B.T19).
- pin-toolkit unit: `ignore_files`, `walk`, `project_files`, `project_env`, `enable` (scratch roots with `.git`); integration (binary): `config_layers.rs`, `limits.rs`, `readme_keys.rs`, `variables_*.rs`, `drift.rs`.
- Properties (expectations derived, not pinned): decision-7 oracle (A.T10); `plan_image` equivalence (A.T18); VD16 and "bytes outside the edits identical" over the fixture corpus (B.T19, V §10); idempotence (S15, D293); `assert_no_wrong_digest` (B.T22–T26); claim invariant (guard, V1d-1); units ≤ 55 B/unit (A.T23a). Literals only where the literal is the criterion: reason texts, the warning line, the suffix, the summary note, the exact bytes of adversarial files.
- E2E: the binary against wiremock registry + GitLab fakes (support `fakes`), human + JSON + files, exit codes.
- Nix: NIX at both sweeps.
- A layer that does not apply: property-based fuzzing of YAML shapes (not in the toolchain; the adversarial table and the oracle stand in; §J).

### §J Coverage gap (what a human runs)

- GitLab ground truth (owner-run, outline §5): a project with the S1/S3/S8 shapes pushed to a real GitLab, the pinned pipeline runs and pulls the pinned digests; Runner expansion of `$VAR` in `image:` and `services:`; settings/group/instance variables overriding a pinned definition (N4, documented caveat).
- Off Unix: the per-file fallback and the note are compile-gated only (no Windows/macOS runner here); `read_ignore`'s non-unix TOCTOU between `symlink_metadata` and `open`.
- `.git` as a file (worktrees, submodules: gitdir indirection): `info/exclude` is not read (D381), git reads it; host global excludes follow the host's `core.excludesFile` (outside the repo, links followed by design).
- Tracked-but-ignored files (`git add -f`) are invisible to include globs (T45 M-4; README); a git-index listing is not built (§L L11).
- Timing and memory on other machines (D408 numbers are this machine's; heap measured by the allocator, not RSS).
- `CI_JOB_TOKEN` fetches and relative URL roots of `CI_SERVER_FQDN` (V §10 human list).

### §K Risks

- R1 (top) A digest of one artifact written where another is read. Mitigation: entry gates before enabling (B.T21 refuses to commit otherwise), share check, post-check (VD16), merge rule (D400), PI (D385), the adversarial lane at the binary with author-derived readers (D407), two reviews at the pass (B.T20, B.T35), final review re-deriving shapes (B.T39).
- R2 Decision 7 changes which files a normal walk lists. Mitigation: oracle property against the crate on 16 trees (A.T10), every existing walk test kept.
- R3 Unbounded work on hostile input. Every new walk and its bound: added bindings (`added_bindings_budget`, A.T2), recorded alias reads (`recorded_reads_budget`, A.T4), anchors × aliases (`use_alias_scan_budget`, A.T5), ignore matchers (memo per directory, `matcher_memoised_per_dir`, A.T9; directory count bounded by the walk / `caps.listed`), decide (`decide_budget`, B.T4), check (`check_budget`, B.T5), post-check compare (`post_check_budget`, B.T9; its model is metered by its own `Meter`), rows (`rows_budget`, B.T13), pre-scan (≤ 1 re-evaluation, B.T16), units (`hostile_shapes_cost_at_most_55_bytes_per_unit`, A.T23a).
- R4 Implementers hit the 150-request cap. Mitigation: ≤ 6 tasks per lane, B2 lanes are tests only, large tasks split (T23a/b), every task names its files.
- R5 Reweighting units moves the existing guards. Mitigation: guards preserved; T24 sets the default from measurement; a guard that goes red stops the lane (orchestrator).
- R6 Part A's settings look effective before Part B. Mitigation: documented (README, settings reference), guard `no_variables_changes_no_literal_row`; §L L1.
- R7 Alias rounds (D291) with the pass. Mitigation: `alias_round_plans_on_written_bytes` (B.T18), S15.
- R8 Snapshot drift beyond the inventory. Mitigation: VAR0 in every Part B verify from T21 on.
- R9 VD15 changes request interleaving and debug order. Mitigation: D289 multiset (B.T33); stdout of corpus 1 byte-identical.
- R10 Unit tests run on `MemFiles`, the binary on `FsFiles`. Mitigation: binary lanes X/A/S; `files_contract` on both (V1d-1).

### §L Open for main

**L.1 Decisions** (recommendation first; main may veto any).
- L1 [decided by the planner per main's instruction] Part A's settings are **visible** (config show, schemas, README keys table, CLI) and documented as read by the variable pass (V1d-2b), with "until then they are shown and validated and change no output" in README; B.T37 removes the sentence. Why: `KEYS` renders the README table and the schemas, so hiding needs a `Show` change now and a second output change later; the guard `no_variables_changes_no_literal_row` proves the no-op. Rejected: hidden until 2b; keys only in 2b (2a would merge the gates without their switch).
- L2 [open] `limits.project-units` bounds `[100 000, 20 000 000]` (20 M × 55 B ≈ 1.1 GB: an operator may raise it knowingly, D387) and the default from A.T24's measurement (expected ≈ 9 M). Recommend: accept; the owner may prefer a lower maximum (e.g. 10 M ≈ 550 MB).
- L3 [open] Off Unix: per-file only, one default-level note per run `pin-toolkit: note: CI variables are resolved on Unix only; this run pins per file`. Recommend: default level (silent degradation would surprise); alternative: verbose only.
- L4 [open] D397: with `Project.exceeded`, literal per-file pins still happen (S14), only groups are blocked. Recommend: accept (main's A2 note read as "no project edit").
- L5 [open] New user-visible texts: `not overridden when <rel> does not match` (outline), `the reference is also read through an alias at <f>:<l>` (PI), `internal: reference not modelled` (D386), and the spec's `edit site has escapes`, `no safe place for comment`, `internal: uses route differently`, `internal: edit changes another reference`. Recommend: accept the three new ones.
- L6 [open] Above the git root, an ignore file that is a FIFO/device, unreadable or > 1 MiB is now absent with the warning (today `FsFiles` refuses the whole listing; `walk.rs` reads it). Links there are still followed. Recommend: accept (one rule everywhere).
- L7 [open] `.git/info/exclude` goes through the safe reader too (in-repo file); with a `.git` *file* (gitdir indirection) it is not read (git reads it). Recommend: accept now, follow the gitdir in V1g with `Walker::new`.
- L8 [open] If the owner squashes `v1d2` into `main`, `B2` = that `main` commit and `v1d2b` is created from it (B.T0). Recommend: accept.
- L9 [open] D408 numbers (release wall ≤ 5 s, peak heap ≤ 500 MB on the 2 MB config). Recommend: accept; they mirror the T45 row.
- L10 [open] Review file naming: one directory `2026-11-27-v1d2/` for both parts, files suffixed `-2a`/`-2b`; the plan review covers both parts once (A.T0), Part B gets a delta review only if B.T0 changes scope. Recommend: accept.
- L11 [open] T45 M-4 (tracked-but-ignored files) stays a documented limit; a git-index listing would need `git` or a `gix` dependency (Cargo change). Recommend: document, decide in V1g.

#### §L.1a Orchestrator decisions (2026-11-27)

- L1 accepted: the Part A settings are visible and documented as "read by the pass (V1d-2b); until then they change no output", guarded by `no_variables_changes_no_literal_row`.
- L2 accepted: `project-units` bounds 100k–20M. The default comes from Lane U's measurement and is recorded with its numbers.
- L3, L5, L8, L9, L10, L11 accepted as recommended.
- L4 accepted: consistent with D373 as amended in T43; literal per-file pins are unaffected by `exceeded`.
- L6 accepted: one rule for unsafe ignore files everywhere. Links above the git root stay followed, because user-level excludes (e.g. `~/.config/git/ignore`) are often symlinks from dotfile managers such as Home Manager.
- L7 accepted, provided today's binary does not read `info/exclude` through a `.git` file either (verify in Lane I; if it does, keep reading it through the M-C trusted-gitdir seam, D182). Not reading it would be a regression for worktree users.

### §M Suggested batches

| Batch | Tasks | Notes |
|---|---|---|
| A-0 | V1d2a.T0, T1 | serial on `v1d2`; T0 Opus |
| A-1 (Fork A1) | G: T2–T7 ∥ I: T8–T12 ∥ K: T13–T17 ∥ R: T18–T21 | 4 lanes, private target dirs |
| A-2 | Join A1, T22 | checkpoint before units |
| A-3 (Fork A2) | U: T23a, T23b, T24 ∥ E: T25 | 2 lanes |
| A-4 | Join A2, T26, T27, T28, T29, T30 | security (Opus), sweep, README, close-out, final (Opus); owner merges `v1d2` |
| B-0 | V1d2b.T0, T1a, T1b, T2 | serial on `v1d2b` |
| B-1 (Fork B1) | P: T3–T6 ∥ T: T7–T11 ∥ W: T12–T15 ∥ F: T16–T18 | 4 lanes |
| B-2 | Join B1, T19, T20, T21 | library flow, checkpoint (Opus), enable |
| B-3 (Fork B2) | X: T22–T26 ∥ A: T27–T29 ∥ S: T30–T32 ∥ D: T33, T34 | tests only |
| B-4 | Join B2, T35, T36, T37, T38, T39 | security (Opus), sweep, README, close-out, final (Opus); owner merges `v1d2b` |
