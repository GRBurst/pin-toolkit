# Plan: v1d1-project-model
<!-- task-router plan v1. Edit only checkboxes; change the plan with amend_plan. -->

Request: Plan milestone V1d of the approved variable-resolution design: V §15.1 row 10 (docs/superpowers/specs/2026-11-12-variable-resolution-design.md l.2655) plus every item earlier milestones moved to V1d (main spec §14.1 "V1a close-out", "V1b close-out", "V1c close-out"; `.superpowers/sdd/2026-11-26-v1c/handoff-notes.md`). Main split V1d in three parts (D347). **This file is V1d-1 in full**: the plugin contract, the project model of pin-gitlab-ci (claims, occurrences, forwarding, the carried-over model residuals), the filesystem `ProjectFiles`, and the pure share check, all with zero output drift. The binding outline of V1d-2 and V1d-3 is `docs/plans/v1d-outline.md`.

Main decided the following (backbrief and go-ahead, 2026-11-26):
- Q1: three parts. V1d-1 = contract and model, zero drift. V1d-2 = the pass, output changes, security review of the wiring. V1d-3 = resolve anyway, A3 notes, deletion of the legacy `run`.
- Q2: V1d-1 in full now; V1d-2 and V1d-3 as a binding outline (`docs/plans/v1d-outline.md`); their detailed plans follow after V1d-1 lands.
- Q3: file name `docs/plans/v1d1-project-model.md`.
- Assumptions accepted: (1) following external files, cases D and E of §5.9, `Failed.as_seen` and the followed branch of the leak guard are V1e-1; (2) no Cargo change; (3) `B=e0fcb09`; (4) literal include entries stay per-file with G1 (D301); (5) D300 stays the default (see D348 for the owner's round-9 switch); (6) branches `v1d` (V1d-1), `v1d2`, `v1d3`.
- Risk (4) of the backbrief: every bound of the occurrence scan gets a `steps::budget` test in V1d-1 (§K R7).
- V1d-1's types carry what V1d-2/3 need (`Use::splice_end`, `Use::recorded_tag`, `Row` keys `variable`/`uses`/`resolved_anyway`, `Project.orphans`, `files::Overlay`); they exist unused until then (D354).
- Owner decisions round 9 (2026-11-26, `.superpowers/sdd/2026-11-12-variables/notes.md` l.76–79): no-match include glob stays strict by default and becomes configurable; general rule: a strict mode that is foreseeably useful gets a global switch, overridable per module, strict by default (D348, D349).

Branch and review status:
- Branch `v1d` in worktree `/home/pallon/projects/pin-ci-images/.worktrees/v1d`, from `v1c` at `e0fcb09` (V1b and V1c await the owner's merge; `main` = `972e002`).
- Review files go to `/home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-26-v1d/` (not committed).

Invariants:
- Environment for every cargo command: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/home/pallon/projects/pin-ci-images/.tmp/target-v1d` (one target directory for `v1d` and every lane worktree: disk is tight; cargo's lock serialises concurrent builds). Nix: `export XDG_CACHE_HOME=/home/pallon/projects/pin-ci-images/.tmp/nixcache`.
- Base commit: `B=e0fcb09` (V1c close-out), a named commit, not a `merge-base` (squash-safe, D343). At T44, if V1b and V1c have been squash-merged, `git rebase --onto main e0fcb09 v1d` and set `B=$(git rev-parse main)` (recorded in the T44 log); until then `B=e0fcb09`. Gates run after `git add -N crates`, so new files appear in `git diff`.
- Two commands per task. `check:` is grep-only (the router's check env has no cargo); every grep uses a prefix ≤ 100 columns that survives rustfmt. `verify:` is what the implementer runs before the commit; its output is quoted in the commit body. Per-task `verify:` runs **targeted** tests; the full gate runs once per lane (its last task) and at Join 1 and T44. Abbreviations:
  - V_CORE, V_HELM, V_TK, LEGS, BUILDS, DRIFT, GATE (`bash scripts/gate.sh`), NIX (`bash scripts/nix-check.sh`): verbatim as in `docs/plans/v1b-pipeline-merge.md` §Invariants. V_GL = `INSTA_UPDATE=no cargo test -p pin-gitlab-ci && cargo clippy -p pin-gitlab-ci --all-targets -- -D warnings`.
  - TC `<f>` = `cargo test -p pin-core --all-features -- <f> && cargo clippy -p pin-core --all-targets --all-features -- -D warnings`.
  - TG `<f>` = `INSTA_UPDATE=no cargo test -p pin-gitlab-ci -- <f> && cargo clippy -p pin-gitlab-ci --all-targets -- -D warnings`.
  - TT `<f>` = `INSTA_UPDATE=no cargo test -p pin-toolkit -- <f> && cargo clippy -p pin-toolkit --all-targets -- -D warnings`.
  - SNAP0: `test -z "$(git diff --no-renames --name-only --diff-filter=MD "$B" -- '*.snap')" && test -z "$(find crates -name '*.snap.new' -not -path '*/target/*')"`.
  - DRIFT0: `git diff --quiet "$B" -- crates/pin-toolkit/tests/drift.rs`.
  - CARGO0: `git diff --quiet "$B" -- Cargo.lock '*Cargo.toml'`.
  - RUN0 (the wiring fence of V1d-1): `test -z "$(git add -N crates && git diff -U0 "$B" -- crates/pin-core/src/run.rs crates/pin-toolkit/src crates/pin-helm/src ':(exclude)crates/pin-toolkit/src/project_files.rs' | grep -E '^[-+]' | grep -vE '^(\+\+\+|---) ' | grep -vE '^\+ *(type Parsed = \(\);|var: None,|mod project_files;)$')"`: outside `project_files.rs`, the driver, the toolkit and pin-helm gain only the three named lines, so nothing calls the new API.
  - DOC0: `git diff --quiet "$B" -- README.md docs/superpowers` (until T46).
  - ZERO: `SNAP0 && CARGO0 && DRIFT0 && RUN0 && DOC0`.
- One commit per task: `git -c commit.gpgsign=false commit`, message `V1d1.Tn: <summary>`.
- Lanes: Lane 0 runs serially first on `v1d`. **Fork 1** opens six lane worktrees from `v1d` (`.worktrees/v1d-c`, `-s`, `-t`, `-o`, `-m`, `-p`; branches of the same names); each lane owns its files exclusively (§B.3) and ends with its full gate. **Join 1**: the orchestrator merges the six lanes into `v1d`, runs GATE and DRIFT, and removes the lane worktrees and branches. The rest is serial on `v1d`.
- RED first: every task writes its tests first and sees them fail against a `todo!()`-free stub (a stub returns a wrong but typed value), then implements. Guard tests (green at RED) are named as such. The commit body carries `red seen: <test>: <failure>` and, for every planted violation, `planted: <what> -> red seen`. A refactor task carries before/after evidence instead of a red.
- Existing tests are preserved. A task that must change one says which and why (spec row or decision); any other change to an existing expectation means: stop and report to the orchestrator.
- Zero drift: nothing is wired (RUN0). The binary's output, the snapshots and the drift harness are byte-identical to `$B`.
- Tests write only under `$CARGO_MANIFEST_DIR/.tmp/`; nothing writes to `/tmp`.
- Layering: pin-core gains generic vocabulary only (`ProjectEnv`, `share`, `Overlay`); GitLab words stay in pin-gitlab-ci; pin-toolkit's `FsFiles` knows no plugin.
- Build-up allowance (D337): an item unused outside tests until a later part carries `#[cfg_attr(not(test), allow(dead_code))] // build-up: V1d-2` (or `V1d-3`, or `V1d1.Tn` for a later task of this plan); a module may carry the inner form. T44 checks that no `build-up: V1d1.` marker is left; `V1d-2`/`V1d-3` markers stay and are listed in the T44 log.
- Size: ≤ 50 production lines per task (tests not counted), measured after rustfmt; a task measured over 50 is split (letter suffix) before its commit.
- Hostile input (V1b/V1c lesson): every new walk over alias-shared trees or variable graphs is memoised or bounded and has a `steps::budget` test (§K R7). V1d-1 writes no value into any file (D78 applies from V1d-2 on).

### Plan review fixes (T0)

| Id | Where in this plan | Change |
|---|---|---|
| — | — | (filled from `plan-review.md` before T1) |

## V1d-1: project model and contract (V §15.1 row 10, first part) (≈ 1180 production lines, ≈ 2700 test lines; 48 tasks: T0–T46 with the split T39a/T39b). (branch: v1d; depends: V1c)

Acceptance:
- Unit (pin-core): `Use::splice_end`, `Use::recorded_tag`, `Overlay`, the share check (`share.rs`: grouping, class, rules 1, 2, 2b, 4, VD35–VD38 order, every reason text of §5.6 and S4, S5, S12, S18–S20, rows 35b, 65, 66), the `ProjectFiles` contract.
- Unit (pin-toolkit): `FsFiles` passes the contract and refuses `..`, absolute paths, symlinks out of the root and non-regular files; caps hold.
- Pipeline unit (pin-gitlab-ci): occurrences (§6.7) with VD36, forwarding (row 44, L3, L4), the model residuals (L9, T28 L3, N5, N6, checkpoint N, D348), the claim invariant over the fixture corpus.
- Model acceptance (`crates/pin-gitlab-ci/tests/project_model.rs`): `GitlabCi::project` + `share` reproduce the outcome texts of S1, S3, S4, S5, S7, S10, S12, S18, S19, S20, S25 and rows 19, 35b, 44, 65 (the binary-level rows follow in V1d-2).
- Every walk bound has a `steps::budget` test (§K R7); every §E check has been seen red by its planted violation (T44 re-plants all).
- Zero drift: ZERO and DRIFT green at every lane end, at Join 1 and at T44; GATE and NIX green at T44.
- Security review (T43) has no open high finding.

### Lane 0 — plan review, scaffold, contract (serial, first, on `v1d`)

- [ ] V1d1.T0: PLAN REVIEW (review card, Opus read-only: `model: "anthropic/claude-opus-5-5"`). A fresh reviewer reads this plan and `docs/plans/v1d-outline.md` against V §5.2–§5.6, §6.3, §6.7, §6.8, §10, §15, §15.1 row 10, main spec §14.1 V1a/V1b/V1c close-outs and D283–D346. It checks:
  - every carry-over of §14.1 and of the V1c handoff notes has one home (this plan's §D.3 or the outline), and nothing is dropped;
  - every scenario/row assigned to V1d-1 maps to one §E check with a planted violation;
  - zero drift holds by construction (RUN0 fence, no snapshot change);
  - lane disjointness (§B.3), dependency order, ≤ 50 production lines per task;
  - every walk in §K R7 has a bound and a budget test;
  - the decisions D347–D376 against the spec (deviations named), and §L.
  Output `/home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-26-v1d/plan-review.md` (not committed). Findings become amendments of this plan (the "Plan review fixes (T0)" table) before T1.
  files: none · forbidden: any repository file · verify: — · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-26-v1d/plan-review.md` · depends: —

- [ ] V1d1.T1: Scaffold + `build(&Inputs)` refactor (§B.1, §F.1). Declares every new module with only its `//!` doc (§F.1) and its visibility: `pub mod share;` (pin-core `lib.rs`), `mod project_files;` (pin-toolkit `lib.rs`, inner `#![cfg_attr(not(test), allow(dead_code))] // build-up: V1d-2`), `mod occur;` (pin-gitlab-ci `pipeline/mod.rs`), `mod project;` (pin-gitlab-ci `lib.rs`); `occur.rs` also gets the cross-lane type `pub(super) enum Child` (§F.1, §B.3). Refactor: `pipeline::build(loader, files, computed, root)` becomes `build(loader, files, inputs: &Inputs, root)` (both call sites in `evaluate` pass `inputs`), so that Lane M (D348) and Lane O call one signature. No behaviour change.
  Evidence (refactor): before/after `TG pipeline` test counts equal; DRIFT and ZERO green.
  files: crates/pin-core/src/{lib.rs, share.rs}, crates/pin-toolkit/src/{lib.rs, project_files.rs}, crates/pin-gitlab-ci/src/{lib.rs, project.rs}, crates/pin-gitlab-ci/src/pipeline/{mod.rs, occur.rs} · verify: V_CORE && V_GL && TT walk && DRIFT && ZERO · check: `grep -q '^pub mod share;' crates/pin-core/src/lib.rs && grep -q '^mod project_files;' crates/pin-toolkit/src/lib.rs && grep -q '^mod occur;' crates/pin-gitlab-ci/src/pipeline/mod.rs && grep -q '^mod project;' crates/pin-gitlab-ci/src/lib.rs && grep -q 'build(&mut loader, files, inputs, &root)' crates/pin-gitlab-ci/src/pipeline/mod.rs && grep -q 'pub(super) enum Child' crates/pin-gitlab-ci/src/pipeline/occur.rs` · depends: T0

- [ ] V1d1.T2: Plugin contract (V §5.3; D350–D353, D375; §F.2). `ProjectEnv` (pin-core `plugin.rs`, `Default`); `Plugin` gains `type Parsed;`, `project`, `parse_use(u, text, env)`, `location`, `artifact`, `async fn resolve_use` with the default bodies of §F.2 and `pub const NO_POLICY: &str = "internal: no project policy"`; `Project` gains `orphans: Vec<FileId>` (+ `Default`). Every existing impl gains `type Parsed = ();` (production: pin-gitlab-ci `lib.rs`, pin-helm `lib.rs`, the `Fake` in `run.rs` tests; tests: `pin-core/tests/run_project.rs` ×2, `run_pin_file.rs` ×2, `run_routes.rs`); the one `Project {` literal (`origin.rs` test at l.683) gains `orphans: vec![]` (D375, no expectation changes).
  RED (unit, `plugin.rs` tests):
  - `project_default_is_none`: a minimal plugin's `project(&MemFiles, &ProjectEnv::default(), &Selection::default())` is `None`.
  - `parse_use_default_no_policy`: `parse_use` → `Err(skip)` with `skip.text == NO_POLICY`.
  - `location_and_artifact_default_none`.
  - `resolve_use_default_unresolved`: status `Unresolved`, reason `NO_POLICY`, no edits.
  Stub: `project` returns `Some(Project::default())`, `parse_use` an `Err` with an empty text, `resolve_use` status `Ok`. Planted: `project` default `Some(..)` → `project_default_is_none` red. Size ≈ 45.
  files: crates/pin-core/src/{plugin.rs, origin.rs, run.rs}, crates/pin-core/tests/{run_project.rs, run_pin_file.rs, run_routes.rs}, crates/pin-gitlab-ci/src/lib.rs, crates/pin-helm/src/lib.rs · verify: TC plugin && TC run_ && V_GL && V_HELM && ZERO · check: `grep -q 'pub struct ProjectEnv' crates/pin-core/src/plugin.rs && grep -q 'type Parsed;' crates/pin-core/src/plugin.rs && grep -q 'fn project_default_is_none' crates/pin-core/src/plugin.rs && grep -q 'pub orphans: Vec<FileId>' crates/pin-core/src/origin.rs` · depends: T1

- [ ] V1d1.T3: Row keys `variable`, `uses`, `resolved_anyway` (V §8; D354, D356; §F.3). `report.rs`: `pub struct VarKeys`, `pub struct UseAt`, `Row.var: Option<VarKeys>` with `#[serde(flatten, skip_serializing_if = "Option::is_none")]`. Every `Row {` struct literal gains `var: None,` (report.rs ×11, diag.rs ×2, run.rs, yaml.rs; pin-gitlab-ci tests `common/mod.rs` ×2, `e2e.rs` ×2, `fixture_properties.rs` ×2; patterns with `..` need nothing; the implementer confirms with `grep -rnE '\bRow \{' crates`). No expectation changes.
  RED (unit, `report.rs` tests):
  - `var_keys_serialize`: a row with `var: Some(VarKeys { variable: "TAG", uses: [a.yml:3, b.yml:7], resolved_anyway: ["different-artifacts"] })` serializes `"variable":"TAG"`, `"uses":[{"file":"a.yml","line":3},…]`, `"resolved_anyway":["different-artifacts"]` at the row's top level.
  - `var_keys_omit_empty`: empty `uses` and `resolved_anyway` are absent.
  - guard `var_none_serializes_nothing`: `var: None` → the JSON equals the row without the field (key set unchanged).
  Stub: `var` not flattened. Planted: drop `flatten` → `var_keys_serialize` red. Size ≈ 25 (+ 22 one-line literals).
  files: crates/pin-core/src/{report.rs, diag.rs, run.rs, yaml.rs}, crates/pin-gitlab-ci/tests/{common/mod.rs, e2e.rs, fixture_properties.rs} · verify: TC report && V_GL && ZERO · check: `grep -q 'pub struct VarKeys' crates/pin-core/src/report.rs && grep -q 'fn var_keys_serialize' crates/pin-core/src/report.rs` · depends: T2

- [ ] V1d1.T4: `ProjectFiles` contract (D358; §F.4). `test_support.rs`: `pub struct Entry`, `pub fn files_contract<F: ProjectFiles>(build: impl Fn(&[Entry]) -> F)` asserting the trait doc (`files.rs` l.24–28) case by case (§F.4). `files.rs` test `mem_files_contract` (gated `#[cfg(all(feature = "test-support", feature = "yaml"))]`) runs it on `MemFiles`. Existing MemFiles tests stay.
  RED: `mem_files_contract` against a contract stub that asserts `get("../x").is_some()` → red; then the real assertions, green on MemFiles. Planted: MemFiles `get` without the `..` refusal → `mem_files_contract` red. Size ≈ 0 production (test support only; ≈ 70 test lines).
  files: crates/pin-core/src/{test_support.rs, files.rs} · verify: TC files && V_CORE && DRIFT && ZERO · check: `grep -q 'pub fn files_contract<F: ProjectFiles>' crates/pin-core/src/test_support.rs && grep -q 'fn mem_files_contract' crates/pin-core/src/files.rs` · depends: T3

**Fork 1** (orchestrator): GATE and DRIFT on `v1d` (Lane 0's full gate), then six lane worktrees from `v1d`: `.worktrees/v1d-c` (Lane C), `v1d-s` (S), `v1d-t` (T), `v1d-o` (O), `v1d-m` (M), `v1d-p` (P). §M lists the batches.

### Lane C — `Use` edit helpers and the overlay (`.worktrees/v1d-c`; ∥ S, T, O, M, P)

- [ ] V1d1.T5: `Use::splice_end`, one-line tokens (V §5.2 rev. 6, VD65; D355; §F.5). `pub fn splice_end(&self, text: &str, with: &str) -> Result<(FileId, Splice), String>`: `verbatim` = `Some(r)` → insertion at `r.end`; a one-line quoted token → insertion before the closing quote unless its end is an escape (§F.5 rule) → `Err(NOT_VERBATIM)`.
  RED (unit, `origin.rs`):
  - `splice_end_plain`: `image: app:$TAG` → insert at the end of `app:$TAG`.
  - `splice_end_double_quoted`: `"app:$TAG"` → before the closing `"`.
  - `splice_end_single_quoted_with_inner_escape`: `'it''s:$T'` (escape inside, not at the end) → before the closing `'`.
  - `splice_end_escape_at_end_refused`: `"app:\x41"`, `"a\"b:1\\"`, `'a:b'''` → `Err(NOT_VERBATIM)`.
  - property `splice_end_appends`: ∀ accepted cases, applying the splice to `text` and re-reading the token gives `decoded + with` (decode by `pin_core::yaml` scalar reading).
  Stub: always `Err(NOT_VERBATIM)`. Planted: no escape check → `splice_end_escape_at_end_refused` red. Size ≈ 30.
  files: crates/pin-core/src/origin.rs · verify: TC splice_end && ZERO · check: `grep -q 'pub fn splice_end(&self, text: &str, with: &str)' crates/pin-core/src/origin.rs && grep -q 'fn splice_end_escape_at_end_refused' crates/pin-core/src/origin.rs` · depends: T4

- [ ] V1d1.T6: `Use::splice_end`, multi-line tokens (V §15 freedom; D355). Plain multi-line → insertion at `span.end`; block scalar (`|`, `>`, with indicators) → at the end of its last non-empty content line, before the line break; quoted multi-line → as T5 on its last line.
  RED (unit, `origin.rs`): `splice_end_plain_multiline`, `splice_end_block_literal`, `splice_end_block_folded_keep` (`>+` with trailing empty lines → the last content line), `splice_end_quoted_multiline`; property `splice_end_appends` extended to these cases.
  Stub: block → `Err(NOT_VERBATIM)`. Planted: insertion at `span.end` for block scalars → `splice_end_block_folded_keep` red. Size ≈ 25.
  files: crates/pin-core/src/origin.rs · verify: TC splice_end && ZERO · check: `grep -q 'fn splice_end_block_folded_keep' crates/pin-core/src/origin.rs` · depends: T5

- [ ] V1d1.T7: `Use::recorded_tag` (V §5.2 rev. 7 H1, S62; D355). `pub fn recorded_tag<'t>(&self, text: &'t str) -> Option<&'t str>`: the trailing comment of the line holding the end of the use-site token; `Some(word)` iff the comment is `#` + one or more blanks + exactly one word (no blank inside) + optional trailing blanks.
  RED (unit, `origin.rs`): `recorded_tag_one_word` (`image: a:$T@sha256:… # 2.4.1` → `2.4.1`), `recorded_tag_none_without_comment`, `recorded_tag_none_for_two_words`, `recorded_tag_hash_inside_quotes_ignored` (`"a#b" # 1.0` → `1.0`), `recorded_tag_multiline_token_uses_last_line`.
  Stub: `None`. Planted: take the first word of a two-word comment → `recorded_tag_none_for_two_words` red. Size ≈ 20.
  files: crates/pin-core/src/origin.rs · verify: TC recorded_tag && ZERO · check: `grep -q "pub fn recorded_tag<'t>(&self, text: &'t str)" crates/pin-core/src/origin.rs` · depends: T6

- [ ] V1d1.T8: `files::Overlay` (V §5.4 step 7; D359; §F.6). `pub struct Overlay<'a>` over a base `&dyn ProjectFiles` and edited run-file texts (`Vec<(FileId, Arc<str>)>`): `run_files` = the base's with those texts replaced; `get` serves the replaced run file, else the base; `glob` delegates. Build-up marker `V1d-2`.
  RED (unit, `files.rs`): `overlay_replaces_run_text`, `overlay_get_serves_edited`, `overlay_passes_others_through`, `overlay_ignores_non_run_ids` (an id of no run file is ignored: context files are never written), and `overlay_files_contract` (`files_contract` over an overlay with no edits, gated as T4).
  Stub: `run_files` = base unchanged. Planted: `get` returns the base file for an edited rel → `overlay_get_serves_edited` red. Size ≈ 35. Lane end: V_CORE && DRIFT.
  files: crates/pin-core/src/files.rs · verify: TC overlay && V_CORE && DRIFT && ZERO · check: `grep -q "pub struct Overlay<'a>" crates/pin-core/src/files.rs && grep -q 'fn overlay_get_serves_edited' crates/pin-core/src/files.rs` · depends: T7

### Lane S — share check (`.worktrees/v1d-s`; ∥ C, T, O, M, P)

All Lane S tests are unit tests in `crates/pin-core/src/share.rs` over hand-built `Project<()>` values (helper `fx()` of §G.1); every reason text is the exact text of V §5.6 / §6.8 / the S row named.

- [ ] V1d1.T9: Groups (V §5.4 step 3; D360; §F.7). `pub struct Seen`, `pub struct Group`, `pub fn groups<T>(p: &Project<T>, seen: &[Seen]) -> Vec<Group>`: each `Ok` use without `seen[i].dropped` goes to the group keyed by its tail leaf's site `(file, span.start)`; `def` = the innermost `via` definition of the tail (`None`: use-site literal); class = the strongest of the uses' `class()` (`Literal < Variable < VariablePart`); uses in `(file, line, span.start)` order; groups in the order of their first use.
  RED: `groups_by_tail_site` (S1: two uses of `GO_IMAGE` → one group at `GO_IMAGE`), `group_class_strongest` (`image: $TAG` + `image: app:$TAG` → one group, `VariablePart`), `err_uses_form_no_group`, `dropped_uses_form_no_group`, `use_site_literal_group_has_no_def` (row 35b shape: one site, two contexts → one group, `def == None`).
  Stub: one group per use. Planted: class of the first use → `group_class_strongest` red. Size ≈ 45.
  files: crates/pin-core/src/share.rs · verify: TC share && ZERO · check: `grep -q 'pub fn groups<T>(p: &Project<T>, seen: &\[Seen\]) -> Vec<Group>' crates/pin-core/src/share.rs` · depends: T4

- [ ] V1d1.T10: Marks: computed and frozen tails (V §5.4 step 3; D360). `Group.mark: Option<Skip>`: tail `Leaf::Computed` → `the reference ends in $X (computed; nothing to edit)` (group keyed by the innermost `via` definition's site, else the use site); tail definition `frozen` → its frozen `Skip`.
  RED: `computed_tail_marked` (text exact), `computed_tail_via_def_keyed_at_def`, `frozen_tail_marked` (row 34 shape: the frozen reason unchanged).
  Stub: `mark: None`. Planted: computed tail grouped at the use site although read through a definition → `computed_tail_via_def_keyed_at_def` red. Size ≈ 25.
  files: crates/pin-core/src/share.rs · verify: TC share && ZERO · check: `grep -q 'fn computed_tail_via_def_keyed_at_def' crates/pin-core/src/share.rs` · depends: T9

- [ ] V1d1.T11: Reach index + rule 1 (V §5.6 rule 1; D361; §F.7). `pub struct Scene<'a, T>`, `pub struct Reach` (built once: def → uses reading it, def → failed uses, def → occurrences), `pub enum Outcome`, `pub fn check<T>(s: &Scene<T>, r: &Reach, g: &Group) -> Vec<Outcome>` with rule 1 only: the non-dropped, non-`off` `Ok` uses of Reach(D) must share one key `(artifact, tail site)`; else `Outcome::Conflict` with `$NAME is used for different artifacts: <ref> (f:l), <ref> (f:l)[, … +n]`.
  RED: `rule1_same_artifact_no_outcome` (S1), `rule1_different_artifacts` (S4, exact text), `rule1_other_tail_conflicts` (`app:$TAG` + `app:$TAG-alpine` → conflict at `TAG`), `rule1_plus_n` (four artifacts → two listed + `, … +2`), `rule1_artifact_identity` (`alpine:3.20` vs `docker.io/library/alpine:3.20` with equal `artifact` → no conflict), `rule1_off_uses_not_compared`.
  Stub: `check` → `vec![]`. Planted: compare composed text instead of `Seen.artifact` → `rule1_artifact_identity` red. Size ≈ 50.
  files: crates/pin-core/src/share.rs · verify: TC share && ZERO · check: `grep -q 'pub fn check<T>(s: &Scene<T>, r: &Reach, g: &Group) -> Vec<Outcome>' crates/pin-core/src/share.rs && grep -q 'fn rule1_plus_n' crates/pin-core/src/share.rs` · depends: T10

- [ ] V1d1.T12: All-off and mixed-off groups (V §5.4 step 3, VD35, rows 65, 66; D361). All uses `off` → `[Outcome::Off]` with `pinning off by <rule>` and nothing else; a mixed group: each `off` use is a rule-2 candidate with `<what>` = `pinning off by <rule>` (emitted by T13).
  RED: `all_off_only_outcome` (row 66 / S16: exactly one outcome even with a conflict present), `all_off_rule_of_first_use`.
  Stub: no Off outcome. Planted: Off appended after rule 1 → `all_off_only_outcome` red. Size ≈ 15.
  files: crates/pin-core/src/share.rs · verify: TC share && ZERO · check: `grep -q 'fn all_off_only_outcome' crates/pin-core/src/share.rs` · depends: T11

- [ ] V1d1.T13: Rule 2 and VD11 (V §5.6 rule 2, VD9–VD11, rows 17, 18, 49, 65; D361). Candidates for D: `Project.occurrences` of D (waived when a use of G is `explicit`), dropped uses reading D (`<what>` = their `dropped` text), `off` uses reading D (`pinning off by <rule>`); the first by `(file, line, span.start)` → `Outcome::AlsoUsed` `$NAME is also used at f:l (<what>)`.
  RED: `rule2_first_in_file_order` (S5), `rule2_explicit_waives_occurrences` (row 49), `rule2_explicit_keeps_off_uses`, `rule2_dropped_use_is_reader` (row 18: `ignored`), `rule2_mixed_off` (row 65 / S35: `$TAG is also used at f:l (pinning off by pin.rules[0] in repo)`), `rule2_not_for_use_site_groups` (rule 4's site: no rule 2).
  Stub: occurrences ignored. Planted: first occurrence in vector order instead of file order → `rule2_first_in_file_order` red. Size ≈ 40.
  files: crates/pin-core/src/share.rs · verify: TC share && ZERO · check: `grep -q 'fn rule2_explicit_waives_occurrences' crates/pin-core/src/share.rs && grep -q 'fn rule2_mixed_off' crates/pin-core/src/share.rs` · depends: T12

- [ ] V1d1.T14: Rule 2b (V §5.6 rule 2b, VD37, S20, row 55; D361). The first failed use whose `Failed.defs` holds D → `Outcome::Unresolvable` `$NAME is also used at f:l, which cannot be resolved (<reason>)`.
  RED: `rule2b_text` (S20: `$V is also used at f:l, which cannot be resolved ($CI_COMMIT_TAG is set at run time)`), `rule2b_not_compared_by_rule1`.
  Stub: none emitted. Planted: failed uses compared by rule 1 → `rule2b_not_compared_by_rule1` red. Size ≈ 15.
  files: crates/pin-core/src/share.rs · verify: TC share && ZERO · check: `grep -q 'fn rule2b_text' crates/pin-core/src/share.rs` · depends: T13

- [ ] V1d1.T15: Rule 4 (V §5.6 rule 4, row 35b; D361). A use-site group whose uses (one site, several contexts) have more than one `artifact` → `Outcome::Conflict` `resolves to different artifacts per job: <ref> (<context>), <ref> (<context>)[, … +n]`.
  RED: `rule4_text` (two jobs `job a`, `job b`), `rule4_equal_artifacts_no_outcome`, `rule4_plus_n`.
  Stub: none emitted. Planted: compare text instead of artifact → `rule4_equal_artifacts_no_outcome` red (fixture: equal artifacts, different spellings). Size ≈ 20.
  files: crates/pin-core/src/share.rs · verify: TC share && ZERO · check: `grep -q 'fn rule4_text' crates/pin-core/src/share.rs` · depends: T14

- [ ] V1d1.T16: Context, marks, styles and the VD38 order (V §5.6 rule 6, VD35, VD38, S12, S25; D361, D362). `check` records every outcome in VD38 order: Off (alone) → Conflict → Context (`$NAME is defined in <f>, which is not in this run's files`) → the mark → Unresolvable → AlsoUsed → Styles (`$NAME is pinned in different styles by its uses: <a> (f:l), <b> (f:l)`). Property `prop_groups_partition`: every `Ok`, non-dropped use is in exactly one group; group sites are distinct.
  RED: `outcomes_in_vd38_order` (one group with conflict, context, frozen mark, 2b, 2 → five outcomes in that order), `conflict_beats_context` (S25), `context_text` (S12), `styles_differ`, `prop_groups_partition`.
  Stub: outcomes in rule order of implementation. Planted: Context before Conflict → `conflict_beats_context` red. Size ≈ 40. Lane end: V_CORE && DRIFT.
  files: crates/pin-core/src/share.rs · verify: TC share && V_CORE && DRIFT && ZERO · check: `grep -q 'fn outcomes_in_vd38_order' crates/pin-core/src/share.rs && grep -q 'fn prop_groups_partition' crates/pin-core/src/share.rs` · depends: T15

### Lane T — filesystem `ProjectFiles` (`.worktrees/v1d-t`; ∥ C, S, O, M, P)

All Lane T tests are unit tests in `crates/pin-toolkit/src/project_files.rs` on directories under `$CARGO_MANIFEST_DIR/.tmp/` (the `state.rs` `scratch` helper or its pattern).

- [ ] V1d1.T17: `FsFiles` run files and `get` (V §5.3; D357; §F.8). `pub(crate) struct FsFiles`; `FsFiles::new(root, run: Vec<RunFile>)` reads every run file at construction exactly as `run::read_text` does (ids `0..n` in the given order, `in_run = true`); `get(rel)` serves a run file by `rel`, else reads the file below the root once, caches it (`OnceLock` arena: stable `&ProjectFile` from `&self`, no `unsafe`), `in_run = false`, ids continue after the run files. `FsFiles: Sync`.
  RED: `fs_run_files_in_order`, `fs_get_reads_once` (the second `get` returns the same reference: `std::ptr::eq`; the file changed on disk between the calls is not re-read), `fs_get_missing_none`, `fs_unreadable_is_err` (a file with mode `000`; skipped when running as root, with a printed note), `fs_ids_unique`, guard `fs_files_is_sync` (compile-time `fn assert_sync<T: Sync>()`).
  Stub: `get` → `None`. Planted: cache keyed by full path but re-read on every call → `fs_get_reads_once` red. Size ≈ 50.
  files: crates/pin-toolkit/src/project_files.rs · verify: TT project_files && ZERO · check: `grep -q 'pub(crate) struct FsFiles' crates/pin-toolkit/src/project_files.rs && grep -q 'fn fs_get_reads_once' crates/pin-toolkit/src/project_files.rs` · depends: T4

- [ ] V1d1.T18: Confinement (V §5.3 "refuses `..`, absolute, symlink outside root"; D357). `get` returns `None` for: an absolute `rel`; any `..`, `.` or empty component; a path whose canonical form lies outside the canonical root (symlink out); a target that is not a regular file (directory, FIFO, socket, device). The check runs on the canonical path before any read; the FIFO check uses `metadata` (no open).
  RED: `fs_refuses_dotdot`, `fs_refuses_absolute`, `fs_refuses_symlink_out` (`ci/x.yml` → `../../outside.yml`), `fs_allows_symlink_in` (a link to a file inside the root is served), `fs_refuses_fifo` (`mkfifo` via `nix`-free `std::process::Command("mkfifo")`; the test must finish within 1 s: a blocking read would hang), `fs_refuses_dir`.
  Stub: join and read. Planted: skip the canonical-root check → `fs_refuses_symlink_out` red. Size ≈ 30.
  files: crates/pin-toolkit/src/project_files.rs · verify: TT project_files && ZERO · check: `grep -q 'fn fs_refuses_symlink_out' crates/pin-toolkit/src/project_files.rs && grep -q 'fn fs_refuses_fifo' crates/pin-toolkit/src/project_files.rs` · depends: T17

- [ ] V1d1.T19: Caps (D357; §K R7). Non-run files only: at most `MAX_READ_FILES = 1000` reads per `FsFiles` (the 1001st distinct `get` → `Some` with `Err("more than 1000 files read in one project")`), each at most `MAX_FILE_BYTES = 4 MiB` (larger → `Err("<display> is larger than 4 MiB")`, read through `take`, so a huge file is never loaded). Run files keep `read_text`'s behaviour (zero drift in V1d-2).
  RED: `fs_read_cap` (test seam `FsFiles::with_caps(.., files: 3, bytes: 16)`), `fs_size_cap_never_loads` (a sparse 1 GiB file via `set_len`; the test finishes fast and reads ≤ cap bytes), guard `fs_run_files_uncapped`.
  Stub: no caps. Planted: size check after `read_to_string` → `fs_size_cap_never_loads` red (timing bound 2 s). Size ≈ 25.
  files: crates/pin-toolkit/src/project_files.rs · verify: TT project_files && ZERO · check: `grep -q 'const MAX_READ_FILES: usize = 1000;' crates/pin-toolkit/src/project_files.rs && grep -q 'fn fs_size_cap_never_loads' crates/pin-toolkit/src/project_files.rs` · depends: T18

- [ ] V1d1.T20: `glob` (V §5.3, §6.1; D357). The first `glob` builds the listing once (`ignore::WalkBuilder` with walk.rs's options: `git_ignore`, `git_global`, `git_exclude`, `hidden(false)`, no symlink following, `.git` skipped, files only), relative paths with `/`, sorted, at most `MAX_LISTED = 200_000` entries (beyond: the listing is marked truncated and every `glob` returns nothing); each `glob(pattern)` filters it with `files::include_glob(pattern)` (`None` → nothing).
  RED: `fs_glob_sorted_skips_gitignored`, `fs_glob_star_stays_in_dir`, `fs_glob_double_star`, `fs_glob_lists_once` (a file created after the first glob is not listed), `fs_glob_truncated_matches_nothing` (seam `with_caps(.., listed: 2)`).
  Stub: `vec![]`. Planted: list without `.gitignore` → `fs_glob_sorted_skips_gitignored` red. Size ≈ 35.
  files: crates/pin-toolkit/src/project_files.rs · verify: TT project_files && ZERO · check: `grep -q 'const MAX_LISTED: usize = 200_000;' crates/pin-toolkit/src/project_files.rs && grep -q 'fn fs_glob_lists_once' crates/pin-toolkit/src/project_files.rs` · depends: T19

- [ ] V1d1.T21: `FsFiles` passes the contract (D358). `fs_files_contract`: `files_contract(|entries| …)` writes the entries under a scratch root (`ignored` entries via a `.gitignore`), builds `FsFiles` with the `run` entries, and returns it. No production change expected; a contract failure is fixed here (≤ 50 lines) or reported.
  RED: the contract run against `FsFiles` with T20's planted `.gitignore` bypass → red; then green. Lane end: V_TK && LEGS && DRIFT.
  files: crates/pin-toolkit/src/project_files.rs · verify: V_TK && LEGS && DRIFT && ZERO · check: `grep -q 'fn fs_files_contract' crates/pin-toolkit/src/project_files.rs` · depends: T20

### Lane O — occurrences (`.worktrees/v1d-o`; ∥ C, S, T, M, P)

All Lane O tests are unit tests in `crates/pin-gitlab-ci/src/pipeline/occur.rs` over `MemFiles` pipelines built with `super::build` (T1's signature). The scan is not yet called by `evaluate` (T38).

- [ ] V1d1.T22: Job scalars (V §6.7; D363, D366 B1/B2; §F.9). `pub(super) fn scan(built: &Built, scope: &mut dyn FnMut(Option<&str>) -> Rc<Scope>, defs: &Defs, out: &mut Scan)` (`scope(None)` = the global scope, `scope(Some(job))` = that job's; Lane O tests build them with `vars::global_bindings`/`job_scope`, T38 passes `uses_of`'s scopes): for every non-hidden job, every string scalar except the target positions (those `uses::job_targets` and `entries` read), `variables:` maps (job, `rules[].variables`, `parallel.matrix`), and `extends`; each `$NAME`/`${NAME}`/`%NAME%` (via `vars::lex`) bound in the job scope to `Def`/`Raw` → `Occurrence { def, at: scalar site, what: <job key> }`. Subtree name lists memoised by `Rc::as_ptr` and deduped by `(name, site)` (B1).
  RED: `occ_script_reads_tag` (what `script`), `occ_rules_if` (what `rules`), `occ_target_not_occurrence` (`image: app:$TAG` gives none), `occ_variables_not_scanned`, `occ_hidden_job_not_scanned`, `occ_alias_fanout_linear` (`steps::budget`: an anchor tree of depth 20 aliased twice per level under `script:` stays within `budget(2_000)`).
  Stub: no occurrences. Planted: memo removed → `occ_alias_fanout_linear` red ("step budget exhausted"). Size ≈ 50.
  files: crates/pin-gitlab-ci/src/pipeline/occur.rs · verify: TG occ_ && ZERO · check: `grep -q 'pub(super) fn scan(' crates/pin-gitlab-ci/src/pipeline/occur.rs && grep -q 'fn occ_alias_fanout_linear' crates/pin-gitlab-ci/src/pipeline/occur.rs` · depends: T4

- [ ] V1d1.T23: Top level, include inputs, services variables (V §6.7; D363). Top-level keys other than jobs, `variables`, `default`, `stages` and the include entries' target positions, in the global scope, what = the key (`workflow`, `include`); `include: inputs:` values (unless an image-paths target) in the global scope, what `include inputs`; `services[].variables` values in the job scope, what `services`.
  RED: `occ_workflow_rules`, `occ_include_inputs` (S13 shape), `occ_services_variables`, `occ_default_not_scanned_twice` (a `default: before_script` read appears once per job, at the job, not at top level).
  Stub: top level skipped. Planted: include inputs scanned with a job scope → `occ_include_inputs` red (the job overrides the name). Size ≈ 35.
  files: crates/pin-gitlab-ci/src/pipeline/occur.rs · verify: TG occ_ && ZERO · check: `grep -q 'fn occ_include_inputs' crates/pin-gitlab-ci/src/pipeline/occur.rs` · depends: T22

- [ ] V1d1.T24: Definition reads and the VD36 closure (V §5.6 VD36, S10, S18, S19, rows 52–54; D364, D366 B3/B4; §F.9). `Scan.reads: BTreeMap<DefId, BTreeSet<DefId>>` = for every scope and every binding `F` in it, the definitions bound to the names of F's value in that scope (memo per `(F, scope id)`); `pub(super) fn close(uses: &[Use<Target>], scan: Scan, defs: &[Definition]) -> Vec<Occurrence>`: worklist as §F.9; emits the scalar occurrences plus, for every `F` that is env-only or other-read, one occurrence of each `D ∈ reads(F)` at F's site with `$F` / `$F, read only through the environment`; each definition processed once.
  RED: `vd36_part_of_reference` (S10: `IMG: "$REG/app:$TAG"`, `image: $IMG` → no occurrence of `TAG`/`REG`), `vd36_push_args` (S18: occurrence of `TAG` at `PUSH_ARGS`'s site, what `$PUSH_ARGS`), `vd36_env_only` (S19: what `$TC_IMAGE, read only through the environment`), `vd36_transitive` (`A` reads `B` reads `C`, `A` read by `script` → occurrences of `B` (`$A`) and `C` (`$B`)), `vd36_job_override_reads` (a global `F` read in a job that overrides `TAG` reads that job's `TAG`), `vd36_closure_linear` (`steps::budget`: a chain of 64 definitions and a fan of 1000 readers stays within `budget(10_000)`).
  Stub: `close` returns the scalar occurrences only. Planted: worklist without the processed set → `vd36_closure_linear` red. Size ≈ 50.
  files: crates/pin-gitlab-ci/src/pipeline/occur.rs · verify: TG vd36_ && ZERO · check: `grep -q 'pub(super) fn close(' crates/pin-gitlab-ci/src/pipeline/occur.rs && grep -q 'fn vd36_closure_linear' crates/pin-gitlab-ci/src/pipeline/occur.rs` · depends: T23

- [ ] V1d1.T25: Forwarding occurrences (V §6.3 VD19, VD52, row 44; D365). `pub(super) fn forwarding(built, scope, defs, child: &dyn Fn(&Map, &Scope) -> Child, out: &mut Scan)`: every job with `trigger:` and forwarding on (`trigger:forward:yaml_variables` not `false`) → one occurrence per forwarded name (its global and job bindings after `inherit`), at the site of `trigger`'s first string scalar, what from an injected `child: &dyn Fn(&Map, &Scope) -> Child` (§F.9): `forwarded to child pipeline <rel>`, `forwarded to child pipeline <path>, which cannot be read (<cause>)`, or `forwarded to downstream <project> (not followed in this version)`.
  RED: `fwd_child_texts` (stub `child` closure: readable child), `fwd_unreadable_child_text`, `fwd_downstream_text`, `fwd_off_no_occurrence` (`forward: {yaml_variables: false}`), `fwd_inherit_false` (`inherit: {variables: false}` forwards job variables only).
  Stub: no forwarding. Planted: `forward:yaml_variables: false` ignored → `fwd_off_no_occurrence` red. Size ≈ 40.
  files: crates/pin-gitlab-ci/src/pipeline/occur.rs · verify: TG fwd_ && ZERO · check: `grep -q 'fn fwd_downstream_text' crates/pin-gitlab-ci/src/pipeline/occur.rs` · depends: T24

- [ ] V1d1.T26: Scan cap and fail-safe (D366 B2; §K R7). `MAX_OCC_STEPS = 2_000_000` steps per project; on reaching it the scan stops and `close` emits one occurrence of **every** definition of the pipelines scanned, what `the occurrence scan stopped at its limit`, so no definition is written (safe side).
  RED: `occ_cap_blocks_every_definition` (seam `scan_with_cap(.., 10)`), `occ_jobs_times_lists_linear` (`steps::budget`: 200 jobs sharing one anchored `script:` list of 50 names stay within `budget(200 * 50 + 1_000)`).
  Stub: cap ignored. Planted: fail-safe emits nothing → `occ_cap_blocks_every_definition` red. Size ≈ 20. Lane end: V_GL && DRIFT.
  files: crates/pin-gitlab-ci/src/pipeline/occur.rs · verify: V_GL && DRIFT && ZERO · check: `grep -q 'const MAX_OCC_STEPS: usize = 2_000_000;' crates/pin-gitlab-ci/src/pipeline/occur.rs && grep -q 'fn occ_cap_blocks_every_definition' crates/pin-gitlab-ci/src/pipeline/occur.rs` · depends: T25

### Lane M — model residuals (`.worktrees/v1d-m`; ∥ C, S, T, O, P)

Tests: pipeline unit in `crates/pin-gitlab-ci/tests/pipeline.rs` unless named otherwise.

- [ ] V1d1.T27: One kind spelling (L9, final L4 (b); D369). `uses.rs` `job_targets` returns `IMAGE`/`SERVICE` (`use crate::{IMAGE, SERVICE};`, values `"image"`/`"service"`) instead of `"IMAGE"`/`"SERVICE"`. Changes the three `uses.rs` unit expectations at l.87, l.90, l.99–101 (`"IMAGE"` → `IMAGE`, `"SERVICE"` → `SERVICE`), named by L9.
  RED: `job_kinds_are_consts` (pipeline unit: every use's `kind` ∈ `KINDS` ids). Planted: `"IMAGE"` back → red. Size ≈ 2.
  files: crates/pin-gitlab-ci/src/pipeline/uses.rs, crates/pin-gitlab-ci/tests/pipeline.rs · verify: TG kinds && TG uses:: && ZERO · check: `grep -q 'out.push((IMAGE, s));' crates/pin-gitlab-ci/src/pipeline/uses.rs && grep -q 'fn job_kinds_are_consts' crates/pin-gitlab-ci/tests/pipeline.rs` · depends: T4

- [ ] V1d1.T28: `tail_check` after the loop (T28 L3; D368). `uses_of` and `entry_uses_of` settle with `finish` only; `evaluate` applies `tail_check` to every `Ok` use once, after the loop, with the final `Defs`.
  RED: `tail_check_root_order_independent`: the row-42 shape (a definition frozen by a later pipeline) evaluated with the two root orders (file names chosen so the order flips) gives equal outcomes for every use (both: the frozen reason). Planted: `tail_check` in `settle` again → red. Size ≈ 15.
  files: crates/pin-gitlab-ci/src/pipeline/mod.rs, crates/pin-gitlab-ci/tests/pipeline.rs · verify: TG tail_check && TG pipeline && ZERO · check: `grep -q 'fn tail_check_root_order_independent' crates/pin-gitlab-ci/tests/pipeline.rs` · depends: T27

- [ ] V1d1.T29: Pipelines without run files (D367). A pipeline none of whose files is a run file is still built (children, forwarded names) but contributes no uses (and, from T38, no occurrences).
  RED: `no_run_file_pipeline_has_no_uses` (two primary roots, run files = one of them), guard `run_file_in_include_counts` (a root that is not a run file but includes one keeps its uses). Planted: test on the root file only → `run_file_in_include_counts` red. Size ≈ 10.
  files: crates/pin-gitlab-ci/src/pipeline/mod.rs, crates/pin-gitlab-ci/tests/pipeline.rs · verify: TG run_file && ZERO · check: `grep -q 'fn no_run_file_pipeline_has_no_uses' crates/pin-gitlab-ci/tests/pipeline.rs` · depends: T28

- [ ] V1d1.T30: No-match include strictness, model half (owner round 9; D348; §F.10). `include.rs` `pub enum NoMatch { Strict, GitLab }` (`Default` = `Strict`); `Inputs.no_match` (`Inputs::new` sets `Strict`, D294); `merge.rs` and `roots.rs`: with `GitLab`, a glob include with no match includes nothing and adds no `Unfollowable`; with `Strict`, today's `no file matches` (D300).
  RED: `no_match_gitlab_includes_nothing` (pipeline complete, its uses `Ok`), guard `no_match_strict_default` (row text unchanged), `no_match_gitlab_exact_local_still_fails` (a missing exact `local:` file stays an error in both modes). Planted: `GitLab` mode also drops a missing exact local file → `no_match_gitlab_exact_local_still_fails` red. Size ≈ 20.
  files: crates/pin-gitlab-ci/src/pipeline/{include.rs, merge.rs, roots.rs, mod.rs}, crates/pin-gitlab-ci/tests/pipeline.rs · verify: TG no_match && ZERO · check: `grep -q 'pub enum NoMatch' crates/pin-gitlab-ci/src/pipeline/include.rs && grep -q 'pub no_match: NoMatch,' crates/pin-gitlab-ci/src/pipeline/mod.rs` · depends: T29

- [ ] V1d1.T31: Typed plain `ref:` (final N5; D370). An entry use whose `ref:` is a plain scalar that Psych types (`vars::typed` → `pub(crate)`) to a text other than the written one → `Err(Failed)` with the policy reason `the ref <written> is read by GitLab as <typed>; quote it`.
  RED: `typed_ref_skipped` (`ref: 1.20` beside `project: $P` → the text with `1.2`), guard `quoted_ref_ok` (`ref: "1.20"`), guard `plain_ref_string_ok` (`ref: v1.2`). Planted: compare after trimming zeros → `typed_ref_skipped` red. Size ≈ 15.
  files: crates/pin-gitlab-ci/src/{vars.rs, pipeline/mod.rs, pipeline/entries.rs}, crates/pin-gitlab-ci/tests/pipeline.rs · verify: TG typed_ref && ZERO · check: `grep -q 'fn typed_ref_skipped' crates/pin-gitlab-ci/tests/pipeline.rs` · depends: T30

- [ ] V1d1.T32: Forwarded names in child pipelines (VD19, row 44 child side, V1b M4; D365). The L9 pre-loop also builds `forwarded: BTreeMap<String, BTreeSet<String>>` (child rel → union of names forwarded by every trigger job reaching it, with `forward`/`inherit` as T25); a `Child` pipeline binds each forwarded name to `Binding::Unreadable(policy("$X is forwarded from the parent pipeline (not modelled)"))` above its own variables in the global scope and every job scope.
  RED: `row44_child_use_forwarded` (child `image: app:$TAG`, child also defines `TAG` → `Err` with the text), `row44_union_of_triggers` (two parents forward different names), guard `row44_not_forwarded_ok` (a child name the parent does not forward composes as before), `forwarded_off` (`forward: {yaml_variables: false}` → no forwarded names). Planted: bindings inserted below the job's variables → `row44_child_use_forwarded` red. Size ≈ 40.
  files: crates/pin-gitlab-ci/src/pipeline/mod.rs, crates/pin-gitlab-ci/src/vars.rs, crates/pin-gitlab-ci/tests/pipeline.rs · verify: TG row44 && TG forwarded && ZERO · check: `grep -q 'fn row44_child_use_forwarded' crates/pin-gitlab-ci/tests/pipeline.rs` · depends: T31

- [ ] V1d1.T33: `$` in trigger include paths (final L3, L4; D371). `pub(crate) fn trigger_child(job: &Map, scope: &Scope, computed: &Computed, files: &dyn ProjectFiles) -> Child` (§F.9 `Child`): the path composed in the trigger job's scope; `Ok` literal → normalized rel → `Child::Read(rel)` when the file exists, else `Child::Unread { path, cause }`; a failed composition → `Child::Unread { path, cause: <reason> }`; `project:` → `Child::Downstream(project)`. `child_rels` and `roots.rs` `edges` use it, so a composed `$` path is an edge.
  RED: `l3_trigger_path_composed` (`include: child-$ENV.yml`, `ENV: prod` → `child-prod.yml` is a Child), `l3_trigger_path_runtime_unread` (`$CI_COMMIT_REF_NAME` → `Unread` with the run-time cause; `child-$ENV.yml` on disk stays an Orphan, row 47), `l4_trigger_path_missing_unread`, `l4_trigger_path_rejected_unread` (`../x.yml`). Planted: literal path kept → `l3_trigger_path_composed` red. Size ≈ 45.
  files: crates/pin-gitlab-ci/src/pipeline/{mod.rs, roots.rs, structure.rs}, crates/pin-gitlab-ci/tests/pipeline.rs · verify: TG l3_ && TG l4_ && ZERO · check: `grep -q 'pub(crate) fn trigger_child(' crates/pin-gitlab-ci/src/pipeline/mod.rs && grep -q 'fn l3_trigger_path_composed' crates/pin-gitlab-ci/tests/pipeline.rs` · depends: T32

- [ ] V1d1.T34: `extends` on keyword maps and non-name entries (V1b checkpoint N; D372). `extend_all` extends every top-level map that has `extends` (keywords too, as GitLab's `Extendable`); `bases` turns a list entry that is not a non-empty string scalar into the pipeline error `extends: entry <n> is not a job name` (n 1-based).
  RED: `n_variables_extends_merged` (`.vars: {A: "1"}`, `variables: {extends: .vars, B: "2"}` → `$A` composes), `n_extends_null_entry_error` (`extends: [.a, null]` → pipeline error text), guard `n_extends_string_ok`. Planted: KEYWORDS skip back → `n_variables_extends_merged` red. Size ≈ 15. Lane end: V_GL && DRIFT.
  files: crates/pin-gitlab-ci/src/pipeline/structure.rs, crates/pin-gitlab-ci/tests/pipeline.rs · verify: V_GL && DRIFT && ZERO · check: `grep -q 'fn n_extends_null_entry_error' crates/pin-gitlab-ci/tests/pipeline.rs` · depends: T33

### Lane P — plugin glue: facts, parse (`.worktrees/v1d-p`; ∥ C, S, T, O, M)

- [ ] V1d1.T35: `ProjectEnv` → `Facts`, `Inputs` (D319, D334, D339; D350; §F.11). `project.rs`: `pub(crate) fn facts_of(env: &ProjectEnv) -> Facts` (field by field; `gitlab_hosts` in config order), `pub(crate) fn inputs_of(env: &ProjectEnv, sel: &Selection) -> Inputs` (`Inputs::new(predefined::computed(&facts_of(env)))` with `image_paths = sel.image_paths.clone()`).
  RED (unit, `project.rs`): `facts_field_by_field`, `facts_hosts_keep_order` (D339), `inputs_take_image_paths` (D334), `inputs_registry_image` (`env.registry_image = Some(Ok(p))` → `computed` has `CI_REGISTRY_IMAGE = p`). Stub: `Facts::default()`-like values. Planted: hosts sorted → `facts_hosts_keep_order` red. Size ≈ 25.
  files: crates/pin-gitlab-ci/src/project.rs · verify: TG project:: && ZERO · check: `grep -q 'pub(crate) fn facts_of(env: &ProjectEnv) -> Facts' crates/pin-gitlab-ci/src/project.rs` · depends: T4

- [ ] V1d1.T36: `parse_use`, `location`, `artifact` (V §5.3, VD63; D351, D352; §F.11). `pub enum Parsed { Image(ImageRef), Component(ComponentParts), Include { host, project, reference } }`; `GitlabCi`: `type Parsed = project::Parsed;` and the three methods (images: `ImageRef::parse`, the per-file parse-failure text; components: discover's component parser, host from the text; includes: `{project}@{ref}` split at the last `@`, host = `env.gitlab_primary`); `location` = `Location::image` / `Location::project(host, project)`; `artifact` = images `host/api_repo:tag@digest` (absent parts empty), components `host/project/name@version`, includes `host/project@ref`.
  RED (unit, `project.rs`): `parse_image_ok`, `parse_image_err_text` (equals the per-file text for the same value), `parse_component_host_from_text`, `parse_include_host_is_primary` (VD63), `artifact_docker_hub_equal` (`alpine:3.20` = `docker.io/library/alpine:3.20`), `location_host_equals_request_host` (property over a list of uses: `location(p).host` = the host `artifact` names). Stub: `Err(NO_POLICY)`. Planted: include host from `env.gitlab_hosts[0]` → `parse_include_host_is_primary` red. Size ≈ 50. Lane end: V_GL && DRIFT.
  files: crates/pin-gitlab-ci/src/{project.rs, lib.rs} · verify: V_GL && DRIFT && ZERO · check: `grep -q 'pub enum Parsed' crates/pin-gitlab-ci/src/project.rs && grep -q 'type Parsed = project::Parsed;' crates/pin-gitlab-ci/src/lib.rs` · depends: T35

**Join 1** (orchestrator): merge lanes C, S, T, O, M, P into `v1d` (conflicts are a plan bug: §B.3), GATE and DRIFT on `v1d`, remove the six lane worktrees and branches.

### Serial — checkpoint, wiring of the model, acceptance at model level (on `v1d`)

- [ ] V1d1.T37: CHECKPOINT (review card, Sonnet high or Opus, read-only). Reads `git diff e0fcb09..HEAD` after Join 1. Focus: (a) the share rules against V §5.6 text by text; (b) every walk bound of §K R7 and its budget test; (c) occurrences vs §6.7 (what is scanned, what is not); (d) zero drift (RUN0 fence intact, no snapshot change); (e) `FsFiles` against the contract and D357. Output `.superpowers/sdd/2026-11-26-v1d/checkpoint-review.md`; fixes as `V1d1.T37 fix: <ids>` commits (each ≤ 50 lines, RED first) or §L entries; then `git commit --allow-empty` with the verdict.
  files: none (review) · verify: — · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-26-v1d/checkpoint-review.md` · depends: Join 1

- [ ] V1d1.T38: Wire occurrences into `evaluate` (§6.7, D363–D367, L4). `evaluate` runs `occur::scan` and `occur::forwarding` per pipeline with run files (T29), with `uses_of`'s scopes and `child = trigger_child` (T33), then `occur::close` once after the loop; `Evaluated.project.occurrences` is filled. The fail-safe (T26) covers the whole project.
  RED (pipeline unit): `row17_occurrence_at_push` (Ex1), `row44_parent_occurrence` (what `forwarded to child pipeline child.yml`), `l4_parent_occurrence_names_cause`, `occurrences_only_from_run_pipelines`, `vd36_across_pipelines` (`F` in a shared include, read by a target use in pipeline A and by nothing in pipeline B → no env-only occurrence), `evaluate_occurrence_budget` (`steps::budget` over a 30-level alias tree used by 100 jobs). Planted: `close` per pipeline instead of once → `vd36_across_pipelines` red. Size ≈ 30.
  files: crates/pin-gitlab-ci/src/pipeline/mod.rs, crates/pin-gitlab-ci/tests/pipeline.rs · verify: TG row17 && TG row44 && TG l4_ && TG occurrence && ZERO · check: `grep -q 'occur::close(' crates/pin-gitlab-ci/src/pipeline/mod.rs && grep -q 'fn row44_parent_occurrence' crates/pin-gitlab-ci/tests/pipeline.rs` · depends: T37

- [ ] V1d1.T39a: Claim join, pure (V §5.4 step 2, D308 P-claim; D373; §F.12). `project.rs` `pub(crate) fn join(p: Project<Target>, targets: &BTreeMap<FileId, Vec<PinTarget>>) -> Project<PinTarget>`: each use joins the per-file target with the same `(file, start)` and kind; `claimed` = the joined `(FileId, start)`; a use without a joined target carries `PinTarget::Unsupported { reason: "internal: no file target at the use site", .. }` and becomes `Err(Failed { reason: that text (class Error), defs: its defs, as_seen: None })`.
  RED (unit, `project.rs`): `join_by_site`, `join_two_targets_one_line` (flow sequence `services: [a:$X, b:$Y]`), `join_kind_must_match`, `join_without_target_fails_internal` (its `Failed.defs` keep the use's definitions, VD37), `join_in_list_anchor_claims_once` (V1c handoff: two uses at one site join one target; `claimed` has it once). Stub: every use unjoined. Planted: join by line only → `join_two_targets_one_line` red. Size ≈ 40.
  files: crates/pin-gitlab-ci/src/project.rs · verify: TG project:: && ZERO · check: `grep -q 'pub(crate) fn join(' crates/pin-gitlab-ci/src/project.rs && grep -q 'fn join_two_targets_one_line' crates/pin-gitlab-ci/src/project.rs` · depends: T38

- [ ] V1d1.T39b: `GitlabCi::project` (V §5.3, §5.4 step 2; D373, D375; §F.12). `project.rs` `pub(crate) fn project(files, env, sel) -> Project<PinTarget>`: `evaluate(files, &inputs_of(env, sel))`; per file of a use, `discover_with(text, &sel.image_paths)` once (memo by `FileId`); `join`; `orphans` = Orphan roots with ≥ 1 use. `Plugin::project` returns `Some(..)`; selection kinds are applied by the pass (V1d-2), not here.
  RED (`crates/pin-gitlab-ci/tests/project_model.rs`, new): `project_is_some`, `orphans_listed`, property `every_dollar_target_claimed` (over every fixture directory of `crates/pin-gitlab-ci/tests/fixtures`, read into `MemFiles`: ∀ per-file target `t` with `$` in `value(t)` in a file reached by an evaluated pipeline: `(file(t), start(t)) ∈ claimed`), guard `no_claim_without_dollar` (literal targets are never claimed, D376). Planted: `discover` instead of `discover_with(.., image_paths)` → `every_dollar_target_claimed` red on the image-paths fixture. Size ≈ 30.
  files: crates/pin-gitlab-ci/src/{project.rs, lib.rs}, crates/pin-gitlab-ci/tests/project_model.rs · verify: TG project_model && TG project:: && ZERO · check: `grep -q 'fn every_dollar_target_claimed' crates/pin-gitlab-ci/tests/project_model.rs && grep -q 'fn project(' crates/pin-gitlab-ci/src/lib.rs` · depends: T39a

- [ ] V1d1.T40: Duplicate keys in an include entry (final N6; D374). When an entry mapping holds a duplicate `project`, `ref` or `component` key, the model's use (last key, D299) and discover's target (first key) differ: `project()` claims every per-file target inside the entry's lines and fails the use with the policy text `the include entry has duplicate keys`.
  RED: `n6_duplicate_ref_claimed_and_skipped`, guard `n6_single_keys_join`. Planted: claim only the target at the use's line → `n6_duplicate_ref_claimed_and_skipped` red. Size ≈ 25.
  files: crates/pin-gitlab-ci/src/{project.rs, pipeline/entries.rs}, crates/pin-gitlab-ci/tests/project_model.rs · verify: TG n6_ && ZERO · check: `grep -q 'fn n6_duplicate_ref_claimed_and_skipped' crates/pin-gitlab-ci/tests/project_model.rs` · depends: T39b

- [ ] V1d1.T41: Model acceptance, groups (S1, S3, S7, S10, S12, row 19). `project_model.rs` helper `outcomes(files, env) -> Vec<(String, Vec<String>)>` (§G.2): `project()` → `Seen` per use from `parse_use` + `artifact` (no policy: `off`/`dropped` `None`) → `share::groups` → `share::check` → `(edit site "f:l", reason texts)`.
  RED: `s1_one_group_two_sites`, `s3_variable_part_at_tag`, `s7_job_override_two_groups`, `s10_img_part_of_reference` (group at `TAG`, no outcome), `s12_context_definition` (exact text), `row19_five_uses_one_group`. No production change expected (a failure is a bug in T9–T39: fixed here ≤ 50 lines, or reported). Planted: T24's VD36 rule inverted → `s10_img_part_of_reference` red.
  files: crates/pin-gitlab-ci/tests/project_model.rs · verify: TG project_model && ZERO · check: `grep -q 'fn s10_img_part_of_reference' crates/pin-gitlab-ci/tests/project_model.rs` · depends: T40

- [ ] V1d1.T42: Model acceptance, sharing (S4, S5, S18, S19, S20, S25, rows 35b, 44, 65). Same helper; row 65 sets `off` on the service use (`pin.rules[0] in repo`).
  RED: `s4_conflict_text`, `s5_also_used_script`, `s18_push_args`, `s19_env_only`, `s20_cannot_be_resolved`, `s25_conflict_before_context`, `row35b_per_job`, `row44_both_sides` (parent `TAG`: `$TAG is also used at .gitlab-ci.yml:<l> (forwarded to child pipeline child.yml)`; child use: `$TAG is forwarded from the parent pipeline (not modelled)`), `row65_mixed_off`. Planted: forwarding occurrences removed → `row44_both_sides` red.
  files: crates/pin-gitlab-ci/tests/project_model.rs · verify: TG project_model && V_GL && DRIFT && ZERO · check: `grep -q 'fn row44_both_sides' crates/pin-gitlab-ci/tests/project_model.rs && grep -q 'fn s19_env_only' crates/pin-gitlab-ci/tests/project_model.rs` · depends: T41

- [ ] V1d1.T43: SECURITY REVIEW (review card, Opus read-only: `model: "anthropic/claude-opus-5-5"`). Scope: `crates/pin-toolkit/src/project_files.rs` (read confinement: `..`, absolute, symlinks, TOCTOU between canonicalize and open, FIFO/device, size and count caps, listing cap, `.gitignore` handling), the occurrence scan and VD36 closure bounds (hostile YAML: alias bombs, merge-key fan-out, 10k jobs, deep definition chains), the claim invariant (no `$` per-file target left unclaimed in an evaluated pipeline → no double edit in V1d-2), and the parse texts (no value from a file reaches a reason unescaped beyond today's per-file texts). Output `.superpowers/sdd/2026-11-26-v1d/security-review.md`; high findings are fixed as `V1d1.T43 fix: <ids>` (RED first) before T44; others go to §L. Commit `--allow-empty` with the verdict.
  files: none (review) · verify: — · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-26-v1d/security-review.md` · depends: T42

### Join — acceptance, final review, close-out (on `v1d`)

- [ ] V1d1.T44: ACCEPTANCE SWEEP. Rebase note (Invariants: `git rebase --onto main e0fcb09 v1d` when V1b and V1c are on `main`). Runs GATE, NIX, BUILDS, LEGS, ZERO, DRIFT twice (D289 multiset holds trivially: nothing wired); re-plants every §E violation one at a time and records the red; lists the `build-up:` markers (none `V1d1.`; the `V1d-2`/`V1d-3` ones with the item they guard). Output `.superpowers/sdd/2026-11-26-v1d/acceptance.md`; `git commit --allow-empty` with the gate table.
  files: none · verify: GATE && NIX && BUILDS && LEGS && ZERO && DRIFT · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-26-v1d/acceptance.md && ! grep -rq 'build-up: V1d1\.' crates` · depends: T43

- [ ] V1d1.T45: FINAL REVIEW (review card, Opus read-only: `model: "anthropic/claude-opus-5-5"`). Reads the whole diff `e0fcb09..HEAD`, this plan, the outline, and the three review files. Output `.superpowers/sdd/2026-11-26-v1d/final-review.md`; fixes as `V1d1.T45 fix: <ids>` (RED first), the rest to §L and the outline.
  files: none (review) · verify: — · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-26-v1d/final-review.md` · depends: T44

- [ ] V1d1.T46: Spec close-out (docs only). Main spec: Status line; §12 rows D347–D376 (as built); `D300 amended` (D348: the strict default stays, the model honours `NoMatch`; the switch comes with V1d-2), `D308 amended` (claim join by site, D373), `D309 amended` (occurrences and `claimed` filled); §14.1 "V1d-1 close-out" entry (reviews, gates, carry-overs to V1d-2/V1d-3 as listed in the outline). V spec: as-built notes in §5.2 (`splice_end`/`recorded_tag` take the file text, D355), §5.3 (`parse_use` takes `env`, `artifact`, `ProjectEnv.gitlab_hosts` is a list in config order, D350–D352), §5.6 (texts of D361/D362), §6.3 (forwarding texts, D365), §6.7 (scan scope and bounds, D363, D366), §15.1 row 10 "V1d-1 built". `docs/plans/v1d-outline.md`: carry-overs and decisions found during V1d-1 appended. README: none (no behaviour change; V1d-2 writes "Behaviour changes (V1d)").
  files: docs/superpowers/specs/2026-11-09-pin-toolkit-design.md, docs/superpowers/specs/2026-11-12-variable-resolution-design.md, docs/plans/v1d-outline.md · verify: `bash scripts/check-readme-anchors.sh` · check: `grep -q '^| D347 ' docs/superpowers/specs/2026-11-09-pin-toolkit-design.md && grep -q '^| D376 ' docs/superpowers/specs/2026-11-09-pin-toolkit-design.md && grep -q 'V1d-1 close-out' docs/superpowers/specs/2026-11-09-pin-toolkit-design.md` · depends: T45

## Design notes (not router tasks; read first)

### A. Motivation

#### A.1 Requirement

V §15.1 row 10 wires the V1b/V1c model into the binary: grouping, classes, per-group decisions, sharing, edits routed to definitions, one parse per group, post-check, rows with `variable`/`uses`, the orphan note, resolve anyway, A3 notes, the recorded tag. That is more than one mergeable step (backbrief: > 45 tasks), so V1d is split (D347). V1d-1 builds everything that can be proven **without changing output**: the plugin contract the pass will call, a project model complete enough for the reader rule (claims, occurrences, forwarding, the residuals of V1b/V1c), the filesystem `ProjectFiles` that the pass will read context files through, and the share check as a pure function. V1d-2 then only wires and renders; V1d-3 adds resolve anyway.

#### A.2 Inventory at `$B` (`e0fcb09`)

| Piece | Where | Use in V1d-1 |
|---|---|---|
| `ProjectFile`, `ProjectFiles` (run_files, get, glob), contract doc | `crates/pin-core/src/files.rs:12-35` | contract (T4), `FsFiles` (T17–T21), `Overlay` (T8) |
| `names_registry_vars`, `include_glob` | `files.rs:40`, `files.rs:63` | `FsFiles::glob` filter (T20); pre-scan stays for V1d-2 |
| `MemFiles` (+ tests) | `files.rs:76-150`, tests `files.rs:161+` | contract run (T4) |
| `test_support` (feature `test-support` + `yaml`) | `crates/pin-core/src/lib.rs:24-26`, `test_support.rs` | `files_contract` (T4) |
| `Site`, `Site::new` | `crates/pin-core/src/origin.rs:20-63` | `splice_end`, `recorded_tag` (T5–T7) |
| `Use<T>`, `Failed`, `Class`, `Occurrence`, `Project<T>` (+ Default), `Plan`, `TextEdit` | `origin.rs:124-192` | `Project.orphans` (T2), share (T9–T16) |
| `Composed::{text, defs, tail, splice, class}` | `origin.rs:273-360` | groups, rule 1 (T9–T11) |
| refusal consts `OUTSIDE`/`CROSSES`/`COMPUTED`/`NOT_VERBATIM` | `origin.rs:194-197` | `splice_end` errors (T5) |
| `Splice` | `crates/pin-core/src/edit.rs:9` | `splice_end` result |
| `ReasonClass`, `Skip::new` | `crates/pin-core/src/report.rs:352`, `report.rs:426` | reason texts (share, project) |
| `Row` (Serialize, no Default) | `report.rs:50-80` | `var` (T3) |
| `ImagePaths`, `Selection`, `Plugin` (Target, scan, scan_selected, ignore_key, resolve), `DynPlugin`, blanket impl | `crates/pin-core/src/plugin.rs:158-185, 224, 332-356, 361-422` | contract (T2) |
| `Plugin` impls | `crates/pin-gitlab-ci/src/lib.rs:76`, `crates/pin-helm/src/lib.rs:59`, `crates/pin-core/src/run.rs:1944`, `pin-core/tests/run_project.rs:34, 433`, `run_pin_file.rs:47, 92`, `run_routes.rs:33` | `type Parsed = ();` (T2) |
| `run::read_text` (no cap), `run_project`, `Route` | `crates/pin-core/src/run.rs:1709, 1617, 1476` | `FsFiles` reads run files like `read_text` (T17); not changed (RUN0) |
| `Policy::kind_off`, `decide` | `crates/pin-core/src/policy/decide.rs:68, 50` | V1d-2 (fills `Seen.off`/`dropped`) |
| `Location::image`, `Location::project` | `crates/pin-core/src/policy/mod.rs:278, 294` | `location` (T36) |
| `ImageRef::parse`, `api_repo` | `crates/pin-core/src/oci/image_ref.rs:33, 142` | `parse_use`, `artifact` (T36) |
| keys registry (`Key`, layers, env/flag leaf rules) | `crates/pin-core/src/keys.rs:154, 80, 1142` | D349 key shape (V1d-2) |
| `walk` (ignore options), `scratch` helper | `crates/pin-toolkit/src/walk.rs:146`, `state.rs:707` | `FsFiles::glob` options (T20), tests |
| GitlabCi, kinds `IMAGE`/`SERVICE`/`COMPONENT`/`INCLUDE` | `crates/pin-gitlab-ci/src/lib.rs:22-36, 64-136` | L9 (T27), `project` (T39) |
| `PinTarget` (Image, Component, IncludeRef, Unsupported; `start` = token start incl. quotes) | `crates/pin-gitlab-ci/src/discover.rs:37-140`, `discover_with` l.266 | claim join (T39) |
| `Inputs`, `Inputs::new`, `Target`, `Evaluated`, `Built`, `build`, `child_rels`, `evaluate`, `uses_of`, `entry_uses_of`, `settle` | `crates/pin-gitlab-ci/src/pipeline/mod.rs:64-80, 83, 93, 99, 115, 147, 156-237, 242-385, 392-445, 480` | T1, T28–T33, T38 |
| `job_targets` (`"IMAGE"`, `"SERVICE"`) | `crates/pin-gitlab-ci/src/pipeline/uses.rs:22-27` | L9 (T27) |
| `lex`, `Binding`, `Defs`, `ScopeCtx`, `Scope`, `global_bindings`, `job_scope`, `typed` (private), `MAX_DEPTH`, `tail_check`, `Computed` | `crates/pin-gitlab-ci/src/vars.rs:33, 125, 134, 144, 160, 451, 474, 248, 637, 808, 830` | occur (T22–T26), N5 (T31), forwarding (T32) |
| `steps::budget`/`tick` (test-only) | `crates/pin-gitlab-ci/src/pipeline/value.rs:121-139` | every budget test |
| `Facts`, `computed` | `crates/pin-gitlab-ci/src/predefined.rs:10-20, 137` | `facts_of`, `inputs_of` (T35) |
| `glob_targets` (no hit → `Cause::NoMatch`), `render` | `crates/pin-gitlab-ci/src/pipeline/include.rs:215-231, 234`; callers `merge.rs:101`, `roots.rs:43` | D348 (T30) |
| `extend_all` (KEYWORDS skip l.172), `bases` (drops null) | `crates/pin-gitlab-ci/src/pipeline/structure.rs:161-185, 51` | checkpoint N (T34) |
| `trigger_includes`, `children`, `jobs` | `structure.rs:440, 460, 469` | `trigger_child` (T33), occur (T22, T25) |
| `edges`, `primary_roots` | `crates/pin-gitlab-ci/src/pipeline/roots.rs:16, 63` | L3 (T33) |

### B. Approach

#### B.1 Pieces

1. **Contract** (pin-core, Lane 0): `ProjectEnv`; `Plugin::{Parsed, project, parse_use, location, artifact, resolve_use}` with defaults; `Project.orphans`; `Row.var`; the `ProjectFiles` contract as a reusable test.
2. **Edit helpers** (pin-core `origin.rs`, `files.rs`): `Use::splice_end`, `Use::recorded_tag`, `Overlay`.
3. **Share check** (pin-core `share.rs`): pure groups and outcomes in VD38 order; inputs the pass computes (`Seen`) are plain data.
4. **FsFiles** (pin-toolkit `project_files.rs`): confined, capped, cached reads; ignore-aware glob.
5. **Occurrences** (pin-gitlab-ci `pipeline/occur.rs`): scalar reads, definition reads, the VD36 closure, forwarding; bounded.
6. **Model residuals** (pin-gitlab-ci `pipeline/*`): L9, T28 L3, run-file pipelines, D348, N5, row 44 child side, L3/L4, checkpoint N.
7. **Plugin glue** (pin-gitlab-ci `project.rs`): facts, inputs, parse/location/artifact, `project()` with the claim join, N6.
8. **Model acceptance** (`tests/project_model.rs`): the S rows through `project()` + `share`.

#### B.2 Shape of the diff

New files: `pin-core/src/share.rs` (≈ 330 prod), `pin-toolkit/src/project_files.rs` (≈ 190), `pin-gitlab-ci/src/pipeline/occur.rs` (≈ 230), `pin-gitlab-ci/src/project.rs` (≈ 160), `pin-gitlab-ci/tests/project_model.rs` (tests). Changed: `plugin.rs` (+45), `origin.rs` (+75), `files.rs` (+35), `report.rs` (+25) and 22 `Row` literals, `test_support.rs` (tests), `pipeline/{mod,uses,entries,include,merge,roots,structure}.rs` and `vars.rs` (≈ +170), `lib.rs` of three crates (a few lines). No change to `run.rs` beyond `type Parsed = ();` and `var: None,`; none to the toolkit outside `project_files.rs` and its `mod` line; no `Cargo.toml` change.

#### B.3 Lane disjointness

| Lane | Tasks | Files (exclusive) |
|---|---|---|
| 0 | T0–T4 | pin-core `lib.rs`, `plugin.rs`, `report.rs`, `diag.rs`, `run.rs`, `yaml.rs`, `test_support.rs`, `origin.rs` (T2 only), `files.rs` (T4 only); `tests/run_*.rs`; pin-helm `lib.rs`; pin-toolkit `lib.rs`; pin-gitlab-ci `lib.rs`, `pipeline/mod.rs` (T1 only), tests `common/mod.rs`, `e2e.rs`, `fixture_properties.rs`, `plugin.rs`; scaffold files |
| C | T5–T8 | pin-core `origin.rs`, `files.rs` |
| S | T9–T16 | pin-core `share.rs` |
| T | T17–T21 | pin-toolkit `project_files.rs` |
| O | T22–T26 | pin-gitlab-ci `pipeline/occur.rs` |
| M | T27–T34 | pin-gitlab-ci `pipeline/{mod,uses,entries,include,merge,roots,structure}.rs`, `vars.rs`, `tests/pipeline.rs` |
| P | T35–T36 | pin-gitlab-ci `project.rs`, `lib.rs` |
| Serial | T37–T46 (T39a, T39b) | `pipeline/mod.rs`, `project.rs`, `lib.rs`, `pipeline/entries.rs`, `tests/pipeline.rs`, `tests/project_model.rs`, docs |

Cross-lane contracts fixed in Lane 0: `build(loader, files, &Inputs, root)` (T1); `Plugin`/`ProjectEnv`/`Project.orphans` (T2); `files_contract` (T4). Lane O uses `vars::{lex, job_scope, global_bindings}` read-only and `Built` fields that Lane M does not rename (Lane M adds, never renames; a rename is a plan bug, reported). Lane O's forwarding takes the child resolution as a parameter (`Child`, §F.9), defined in `occur.rs`; T33 (Lane M) implements `trigger_child` returning `occur::Child` (T33 depends on T25's type only by name: Lane M declares `use super::occur::Child;` — the type is introduced by T1's scaffold as `pub(super) enum Child { Read(String), Unread { path: String, cause: String }, Downstream(String) }` so both lanes compile independently).

#### B.4 Order inside a task

Tests (RED, the named failure seen) → minimum change (GREEN) → rustfmt, clippy, size count (CLEAN) → targeted `verify:` → commit with `red seen:` and `planted:` lines.

### C. Decisions (continue the main spec at D347; V1d-1 owns D347–D379, V1d-2 D380–D409, V1d-3 D410–D429)

| # | Choice | Rationale | Rejected alternative, why |
|---|---|---|---|
| D347 | V1d is three mergeable parts: V1d-1 (contract + model, zero drift, branch `v1d`), V1d-2 (pass, output, security, branch `v1d2` from `v1d`), V1d-3 (resolve anyway, A3 notes, legacy `run` deleted, branch `v1d3` from `v1d2`) | > 45 tasks in one plan (backbrief); each part has its own acceptance and review; zero drift in V1d-1 keeps its merge risk low (main Q1) | One V1d plan (unreviewable size); splitting by crate (no part mergeable alone) |
| D348 | No-match include glob (owner round 9): `pipeline::include::NoMatch { Strict, GitLab }` in `Inputs.no_match`, `Strict` by default (D300 unchanged). `GitLab`: a glob include with no match includes nothing and the pipeline stays complete. An exact `local:` path that does not exist stays an error in both modes (GitLab rejects it too). The setting that selects it comes with V1d-2 (D349) | the model half is testable now with zero drift; the key changes `config show` and the schema, which is output | Key in V1d-1 (drift in `config show`); a bool `lenient_includes` (a second lenient switch would need a second bool; the enum names the GitLab behaviour) |
| D349 | Owner's general strictness rule: one global key `strict` (Bool, default `true`) and a per-plugin override `plugins.<id>.strict`; every strict-vs-lenient behaviour reads the plugin's effective value; the first consumer is D348. Proposed shape for V1d-2 (§L L1): `strict` layers GREC, env `PIN_TOOLKIT_STRICT`, flags `--strict`/`--no-strict`, `Class::Guard` with `guard = true` (a weaker env/CLI value is named, D128); `plugins.gitlab-ci.strict` layers global + repository (group config folds into the repository layer, PG2), no env, no flag. Effective value: the value from the highest layer of the two keys; on the same layer the plugin key wins | owner: "a global flag (overridable per module) … strict default"; one switch per module instead of one per behaviour; the cross-key rule keeps `--no-strict` from being silently overridden by a repository file | A key per behaviour (`include-no-match = strict|gitlab`, grows with every case); plugin key always beating the CLI (a CLI flag that does nothing) |
| D350 | `ProjectEnv` lives in `pin_core::plugin` with pub fields and `Default` (V1e adds fields without changing callers, as D294): `git_root`, `gitlab_primary`, `gitlab_explicit`, `gitlab_hosts: Vec<String>` (config order, D339; amends V §5.3's `BTreeSet`), `origin: Option<Remote>`, `registry_image: Option<Result<String, String>>`. `Plugin` gains `type Parsed`, `project`, `parse_use`, `location`, `artifact`, `resolve_use` with defaults (`None`; `Err(NO_POLICY)`; `None`; `None`; `unresolved (internal: no project policy)`) | V §5.3; defaults keep pin-helm and test plugins one line each | A separate `ProjectPlugin` trait (two blanket impls, the pass would need both) |
| D351 | `parse_use(&self, u, text, env: &ProjectEnv)`: an include's host is `env.gitlab_primary` (VD63: one parse; the request host is the location host) | the host is a fact of the project, not of the text; amends V §5.3's two-argument form | Host inside `PinTarget` (churns discover and its tests); `Ctx` in `parse_use` (impure, async) |
| D352 | `Plugin::artifact(&Parsed) -> Option<String>`: rule 1's identity; `None` compares composed text. gitlab-ci: images `host/api_repo:tag@digest`, components `host/project/name@version`, includes `host/project@ref` | §5.6 rule 1 defines equality per plugin; a string keeps `share` generic | `Parsed: Eq` in pin-core (`share` would need the plugin type) |
| D353 | The `DynPlugin` pass entry and gitlab-ci's `resolve_use` come with V1d-2 | their inputs (the group decision, class, recorded tag) are pass outputs and their only caller is the pass; built now they would be tested through a pass stand-in and rewritten | Building them in V1d-1 as the backbrief listed (dead API with a second test harness) |
| D354 | Types for V1d-2/3 exist now, unused (main): `Row.var: Option<VarKeys>` (`variable`, `uses`, `resolved_anyway`), `Use::splice_end`, `Use::recorded_tag`, `Project.orphans`, `files::Overlay`; build-up markers name `V1d-2`/`V1d-3` | V1d-2/3 then add no type churn across crates | Adding them where first used (cross-crate churn in output-changing tasks) |
| D355 | `splice_end(&self, text, with)` and `recorded_tag(&self, text)` take the file text; the run-file check stays with the pass. The end is refused (`NOT_VERBATIM`) when a quoted token's last decoded character may come from an escape: double-quoted: any `\` within the last 10 bytes of the inner text (the longest escape, `\UXXXXXXXX`, is 10 bytes; this refuses more than needed, never less); single-quoted: the inner text ends with `''`. Block scalar: end of the last non-empty content line. `recorded_tag`: `#`, blanks, one word, optional blanks | `Use` holds a `Site`, not the text (§15 freedom: "splice_end for block scalars"); the simplified escape rule can only skip a site, never corrupt one | Storing the text in `Site` (a copy per use); exact escape parsing (a second YAML decoder) |
| D356 | `Row.var` is `#[serde(flatten, skip_serializing_if = "Option::is_none")]`; `uses` and `resolved_anyway` are omitted when empty; `variable` is present whenever `var` is | V §8 keys at the row's top level; JSON schema 1 unchanged for rows without variables | Three separate optional fields on `Row` (three literals per constructor) |
| D357 | `FsFiles` (pin-toolkit): run files read at construction like `read_text` (no cap; zero drift for V1d-2); other files on first `get`, once, cached in a `OnceLock` arena (stable `&ProjectFile` from `&self`, `Sync`, no `unsafe`); `get` refuses absolute paths, `..`/`.`/empty components, canonical paths outside the canonical root, and non-regular files (checked with `metadata` before opening); caps: 1000 non-run reads (`Err("more than 1000 files read in one project")`), 4 MiB per non-run file (read through `take`), a listing of 200 000 entries (beyond: every `glob` matches nothing, so the include is a no-match); `glob` = the cached ignore-aware listing filtered by `include_glob` | V1b carry-over and V §5.3 contract; a hostile repository must not hang (FIFO) or exhaust memory (huge file, huge tree) | `Box::leak` for stable references (leaks per run); `unsafe` arena; reading every file up front (cost) |
| D358 | `test_support::files_contract` is the one executable form of the `ProjectFiles` contract; `MemFiles`, `Overlay` and `FsFiles` run it | V1b carry-over "contract tests mirroring MemFiles'"; one source of truth | Copying MemFiles' tests per implementation (drift between copies) |
| D359 | `Overlay`: run-file texts replaced by edited bytes; other files and `glob` delegate | post-check reads the result of this pass only for run files; context files are never written (§5.4 step 8) | Overlaying arbitrary rels (no writer exists for them) |
| D360 | `share` is two calls: `groups(project, seen)` (step 3, before decisions) and `check(scene, reach, group)` (step 4); `Seen { dropped, off, artifact, style }` per use is plain data from the pass. Group key = the tail leaf's site `(file, span.start)`; a computed tail is keyed by its innermost `via` definition's site, else its use site, and marked. Group class = the strongest of its uses' classes, `Literal < Variable < VariablePart` (D283's "disagreement") | the rule table needs the group's class before the uses are decided (§5.4 step 3, M4); `VariablePart` is the class whose switch protects env readers (R9), so a mixed group follows it | One call taking the `Policy` (pin-core share would know policy evaluation order); class of the first use (order-dependent) |
| D361 | Rule details. Rule 1 compares the non-dropped, non-`off` `Ok` uses of Reach(D) by `(artifact, tail site)`; entries in first-use order, two shown, then `, … +n`. Rule 2's candidates: `Project.occurrences` of D (waived by an `explicit` use, VD11), dropped uses reading D (`<what>` = their drop text: `pinning off by <rule>` or `ignored`), `off` uses reading D (`pinning off by <rule>`); first by `(file, line, span.start)`. Rule 2b: first failed use by the same order. Rule 4: the group's uses by `artifact`, entries `<ref> (<context>)`, two shown, `, … +n`. `f:l` = file display and 1-based line | the spec texts; one ordering key for every "first" | Explicit waiving off uses too (an `off` use is an image read the user switched off, not a non-image reader) |
| D362 | Differing styles (VD35) text: `$NAME is pinned in different styles by its uses: <style> (f:l), <style> (f:l)`; with today's styles (`digest`, `off`) it cannot fire and is tested on hand-built `Seen` | VD35 names the outcome, not its text | Leaving it out until M-V (VD38's order would be incomplete) |
| D363 | Occurrence scan (§6.7) per evaluated pipeline with run files: in every non-hidden job, every string scalar except the target positions, `variables:` maps (job, `rules[].variables`, `parallel.matrix`) and `extends`; at top level every key except jobs, `variables`, `default` (in the jobs already), `stages` and the include entries' target positions; `include: inputs:` and top-level keys in the global scope; `services[].variables` in the job scope; `<what>` = the job key (`script`, `rules`, …) or the top-level key, `include inputs` for inputs; `at` = the scalar's site. Variable values are not scanned as scalars: they are definitions, handled by VD36 (D364) | §6.7 lists what GitLab reads; scanning variable values directly would make S10's `IMG` block `TAG` | `<what>` as a full key path (per-job paths defeat the subtree memo; the key is enough for the user to find it) |
| D364 | VD36 closure after all pipelines (`occur::close`): `reads(F)` = definitions bound to the names of F's value in each scope where F is bound; `target(F)` ⇔ some use's `defs` (`Ok` or `Failed`) holds F; `other(F)` ⇔ a scalar occurrence of F, or some `G` with `F ∈ reads(G)` is other or env-only; `envonly(F)` ⇔ ¬target(F) ∧ no scalar occurrence ∧ no definition reads F. For each F with other(F) ∨ envonly(F) and each D ∈ reads(F): occurrence of D at F's site, `<what>` = `$F` (other) or `$F, read only through the environment` (env-only) | VD36 text; definitions are shared across pipelines (`Defs`), so the closure must see every pipeline's uses | Per-pipeline closure (a child's target use of a parent definition would be missed) |
| D365 | Forwarding: every trigger job with `forward:yaml_variables` not `false` gives one occurrence per forwarded name at the site of `trigger`'s first string scalar: `forwarded to child pipeline <rel>`; `forwarded to child pipeline <path>, which cannot be read (<cause>)` (L4); `forwarded to downstream <project> (not followed in this version)` (V1e-1 follows; then VD52's texts). Child side: the union of forwarded names over all triggering jobs (L9 pre-loop) is bound `Unreadable` with `$X is forwarded from the parent pipeline (not modelled)` (§6.3 text) above the child's own variables in every scope | row 44 and §6.3: both sides blocked; the union makes the child's result independent of trigger order | Only the first trigger's names (order-dependent); §6.8 row 44's short text `forwarded from the parent pipeline` (§6.3 has the full sentence; the close-out aligns row 44) |
| D366 | Bounds of the scan (§K R7): B1 subtree name lists memoised by `Rc::as_ptr`, deduped by `(name, site)` (in-list anchors are separate `Rc`s, V1c handoff: dedupe covers them); B2 one tick per (job, list entry), cap `MAX_OCC_STEPS = 2_000_000` per project, fail-safe on reaching it: one occurrence of every definition (`the occurrence scan stopped at its limit`), so nothing is written; B3 `reads` memoised per `(F, scope)`, nesting through `visited` (no recursion beyond `MAX_DEPTH` 64); B4 closure worklist, each definition once | hostile-input lesson; the fail-safe errs on "skip" | Linear-only bounds without a cap (jobs × lists is quadratic in file size); a cut-off that silently drops occurrences (would write blocked definitions) |
| D367 | A pipeline none of whose files is a run file contributes no uses and no occurrences; it is still built (children, forwarded names) | its definitions lie in non-run files, which are never written, and its uses cannot give rows; it saves work in large monorepos | Evaluating everything (cost, rows discarded later) |
| D368 | `tail_check` runs once after the loop over the final `Defs` (T28 L3) | root-order independence | Accepting the order dependence (two runs of one repository could differ by file names) |
| D369 | Job uses spell kinds with the `IMAGE`/`SERVICE` consts (L9) | one spelling for the claim join and the report | Mapping spellings in the join (two spellings live on) |
| D370 | Typed plain `ref:` (N5): an entry use whose plain `ref:` Psych types to another text is `Err` with `the ref <written> is read by GitLab as <typed>; quote it` | pinning `1.20` would pin a ref GitLab does not read | Applying `typed` and pinning the typed text (the edit site would not be the written bytes) |
| D371 | `$` in trigger include paths (L3) is composed in the trigger job's scope by `trigger_child`; `Ok` literal → that child (and an edge for root classification); otherwise unread with the cause (L4), shown through the forwarding occurrence | GitLab expands the path; an unread child must still block the parent's forwarded definitions | Keeping the literal path (a file named `child-$ENV.yml` is never what GitLab loads) |
| D372 | Checkpoint N: `extend_all` extends every top-level map with `extends`, keywords included (GitLab `Extendable` visits every top-level hash); a list entry that is not a non-empty string scalar is the pipeline error `extends: entry <n> is not a job name` | pin must not work on a pipeline GitLab rejects or merges differently | A pipeline error for keyword maps with `extends` (GitLab merges them) |
| D373 | Claim join (P-claim): each use joins the per-file target with the same `(FileId, start)` (token start incl. quotes = `Site.span.start`) and kind; `claimed` = the joined keys; a use with no joined target becomes `Err` `internal: no file target at the use site` (it still blocks its definitions, VD37) and carries `PinTarget::Unsupported`; files cut off by `MAX_INCLUDES` have no uses and are not claimed (D308 L7) | the pass drops claimed per-file targets; the invariant property proves coverage over the fixture corpus | Joining by line (two flow-sequence targets share a line) |
| D374 | Duplicate keys in an include entry (N6): every per-file target inside the entry's lines is claimed and the use fails with `the include entry has duplicate keys` | GitLab reads the last key (Psych), discover the first: neither is safe to write | Writing the last key's site (discover would also write the first, a double edit) |
| D375 | `Project.orphans: Vec<FileId>` = Orphan roots with at least one use: the producer of M-O's VD61 note feed (`Report.orphans`), consumed in V1d-2 | the plugin is the only one that knows roots; one field instead of a side channel | A second plugin method (another default in every impl) |
| D376 | Literal include entries (no `$`) stay per-file with G1 (assumption 4; D301): only entries with `$` are model uses and claimed | V1d reads no external file; a literal entry gains nothing from the model | Routing literal entries through the model (no behaviour gain, more claims to prove) |

#### C.1 GitLab sources

- `trigger:forward:yaml_variables` (default `true`) and the forwarding of top-level and job variables to child and downstream pipelines: GitLab docs "Pass CI/CD variables to a downstream pipeline" and `lib/gitlab/ci/config/entry/trigger.rb` (`forward`); `inherit:variables` limits the top-level part (`entry/inherit/variables.rb`).
- `Extendable` visits every top-level hash with `extends`: `lib/gitlab/ci/config/extendable.rb` (`@hash.each … next unless value.is_a?(Hash) && value.key?(:extends)` as quoted by the V1b checkpoint review, `.superpowers/sdd/2026-11-26-v1b/checkpoint-review.md:59`). T34's implementer re-reads `extendable/entry.rb` for the handling of a `nil` list entry and records the GitLab text in the commit body (pin keeps its own wording, D372).
- Trigger include paths are expanded with the pipeline's variables: GitLab docs "trigger:include" (`include:local` with variables) — the reason L3 composes them.

### D. Behaviour

#### D.1 What V1d-1 adds

Nothing a user sees. Every new item is either called only by tests (share, project, FsFiles, Overlay, splice_end, recorded_tag) or changes the model that only tests read (`evaluate`'s uses and occurrences). The `var` field of `Row` is `None` everywhere.

#### D.2 Why output cannot drift

RUN0 fences the driver (`run.rs`), the toolkit (except `project_files.rs` and its `mod` line) and pin-helm to three named one-line additions; `Plugin::project` is called by nobody outside tests; `Row.var` is `None` in every constructor and skipped in JSON; SNAP0, DRIFT0 and DRIFT prove it per lane and at the joins.

#### D.3 Carry-overs and where they go

Done in V1d-1: D283's group-class disagreement (D360); D308/D309 occurrences and `claimed` (D363–D366, D373); V1b: FS `ProjectFiles` + contract (D357, D358), `Plugin::project` (D350), claiming (D373), occurrences (D363), the run-file-pipeline question (D367), budget cut-off unclaimed (D373), row-44 child side and M4 queue names (D365), every whole-tree walk memoised + budget test (D366), final L3/L4 (D371), checkpoint N (D372); V1c: `ProjectEnv` → `Facts` (D319, T35), `Inputs.image_paths` (D334, T35), join by kind (L9, D369), D339 (T35), frozen tails incl. row 34 (T10), N5 typed ref (D370), N6 (D374), T28 L3 (D368), in-list anchors (D366 B1, T39); owner round 9 model half (D348).
Everything else is placed in `docs/plans/v1d-outline.md` §3 (V1d-2, V1d-3, later).

### E. Scenario coverage

| # | Scenario / property | Check (task) | Planted violation → red |
|---|---|---|---|
| E1 | Plugin defaults | `project_default_is_none` … (T2) | default `Some` |
| E2 | Row var keys | `var_keys_serialize`, `var_none_serializes_nothing` (T3) | no `flatten` |
| E3 | ProjectFiles contract | `mem_files_contract` (T4), `overlay_files_contract` (T8), `fs_files_contract` (T21) | `..` accepted; `.gitignore` bypass |
| E4 | splice_end | `splice_end_*`, property `splice_end_appends` (T5, T6) | no escape check; block at `span.end` |
| E5 | recorded_tag (S62 input) | `recorded_tag_*` (T7) | first of two words |
| E6 | Overlay | `overlay_*` (T8) | base served for edited rel |
| E7 | groups, class (D283) | `groups_by_tail_site`, `group_class_strongest` (T9) | class of first use |
| E8 | computed/frozen marks (row 34) | `computed_tail_*`, `frozen_tail_marked` (T10) | computed keyed at use site |
| E9 | rule 1 (S4, row 16) | `rule1_*` (T11) | text instead of artifact |
| E10 | all-off (S16, row 66) | `all_off_only_outcome` (T12) | Off after rule 1 |
| E11 | rule 2, VD11, mixed off (S5, S35, rows 17, 18, 49, 65) | `rule2_*` (T13) | vector order |
| E12 | rule 2b (S20, row 55) | `rule2b_*` (T14) | failed uses in rule 1 |
| E13 | rule 4 (row 35b) | `rule4_*` (T15) | text compare |
| E14 | VD38 order, S12, S25, VD35 styles | `outcomes_in_vd38_order`, `conflict_beats_context`, `context_text`, `styles_differ`, `prop_groups_partition` (T16) | Context before Conflict |
| E15 | FsFiles reads | `fs_*` (T17) | re-read |
| E16 | FsFiles confinement | `fs_refuses_*` (T18) | no canonical-root check |
| E17 | FsFiles caps | `fs_read_cap`, `fs_size_cap_never_loads` (T19) | size check after read |
| E18 | FsFiles glob | `fs_glob_*` (T20) | no `.gitignore` |
| E19 | job scalar occurrences + B1 | `occ_*`, `occ_alias_fanout_linear` (T22) | memo removed |
| E20 | top-level, inputs (S13), services | `occ_*` (T23) | inputs in job scope |
| E21 | VD36 (S10, S18, S19, rows 52–54) + B3/B4 | `vd36_*` (T24) | no processed set |
| E22 | forwarding texts (row 44, L4) | `fwd_*` (T25) | `yaml_variables: false` ignored |
| E23 | scan cap fail-safe (B2) | `occ_cap_blocks_every_definition`, `occ_jobs_times_lists_linear` (T26) | fail-safe emits nothing |
| E24 | L9 | `job_kinds_are_consts` (T27) | `"IMAGE"` back |
| E25 | T28 L3 | `tail_check_root_order_independent` (T28) | tail_check in settle |
| E26 | run-file pipelines | `no_run_file_pipeline_has_no_uses`, `run_file_in_include_counts` (T29) | root file only |
| E27 | D348 | `no_match_*` (T30) | exact local dropped |
| E28 | N5 | `typed_ref_skipped` (T31) | zero trimming |
| E29 | row 44 child, M4 | `row44_*`, `forwarded_off` (T32) | bindings below job vars |
| E30 | L3/L4 | `l3_*`, `l4_*` (T33) | literal path kept |
| E31 | checkpoint N | `n_*` (T34) | KEYWORDS skip back |
| E32 | facts/inputs (D319, D334, D339) | `facts_*`, `inputs_*` (T35) | hosts sorted |
| E33 | parse/location/artifact (VD63) | `parse_*`, `artifact_*`, `location_host_equals_request_host` (T36) | include host from `gitlab_hosts[0]` |
| E34 | occurrences wired, row 17, row 44 parent, VD36 across pipelines | `row17_*`, `row44_parent_occurrence`, `l4_parent_occurrence_names_cause`, `vd36_across_pipelines`, `evaluate_occurrence_budget` (T38) | close per pipeline |
| E35 | claim join + invariant (P-claim) | `join_*` (T39a), `every_dollar_target_claimed`, `no_claim_without_dollar` (T39b) | join by line; `discover` without image-paths |
| E36 | N6 | `n6_*` (T40) | claim at use line only |
| E37 | model acceptance S1, S3, S7, S10, S12, row 19 | `s1_*` … (T41) | VD36 inverted |
| E38 | model acceptance S4, S5, S18–S20, S25, rows 35b, 44, 65 | `s4_*` … (T42) | forwarding removed |
| E39 | zero drift | ZERO + DRIFT (every lane end, Join 1, T44) | — (a gate, not a test; T44 plants `var: Some` in one constructor → DRIFT red) |

### F. Snippets

#### F.1 Module docs (T1)

```rust
// crates/pin-core/src/share.rs
//! The share check (V §5.4 steps 3–4, §5.6): uses grouped by edit site,
//! and every sharing outcome of a group in VD38 order. Pure; the pass
//! supplies what policy decided (`Seen`).

// crates/pin-toolkit/src/project_files.rs
//! `ProjectFiles` over the filesystem (V §5.3): run files read up front,
//! other files once on demand, confined to the project root and capped.

// crates/pin-gitlab-ci/src/pipeline/occur.rs
//! Occurrences (V §6.7): every read of a definition that is not a target
//! use, including definitions read outside a pulled reference (VD36) and
//! names forwarded to other pipelines (VD19). Bounded (D366).

// crates/pin-gitlab-ci/src/project.rs
//! The project model of this plugin (V §5.3): facts and inputs from the
//! `ProjectEnv`, one parse per use, and the claim join with the per-file
//! targets.
```
T1 also declares in `occur.rs`: `pub(super) enum Child { Read(String), Unread { path: String, cause: String }, Downstream(String) }` with `#[cfg_attr(not(test), allow(dead_code))] // build-up: V1d1.T38` (B.3).

#### F.2 Contract (T2)

```rust
/// What a project's model needs besides its files (V §5.3).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectEnv {
    pub git_root: PathBuf,
    pub gitlab_primary: String,
    pub gitlab_explicit: bool,
    /// Config order (D339).
    pub gitlab_hosts: Vec<String>,
    pub origin: Option<Remote>,
    /// `Ctx::own_registry_path()` when a run file names the registry (VD60).
    pub registry_image: Option<Result<String, String>>,
}

pub const NO_POLICY: &str = "internal: no project policy";

// in `pub trait Plugin`
    type Parsed;
    fn project(&self, _files: &dyn ProjectFiles, _env: &ProjectEnv, _sel: &Selection)
        -> Option<Project<Self::Target>> { None }
    fn parse_use(&self, _u: &Use<Self::Target>, _text: &str, _env: &ProjectEnv)
        -> Result<Self::Parsed, Skip> { Err(Skip::new(ReasonClass::Error, NO_POLICY)) }
    fn location(&self, _p: &Self::Parsed) -> Option<Location> { None }
    fn artifact(&self, _p: &Self::Parsed) -> Option<String> { None }
    async fn resolve_use(&self, _ctx: &Ctx, _u: &Use<Self::Target>, _p: &Self::Parsed) -> Plan {
        Plan { status: Status::Unresolved,
               reason: Some(Skip::new(ReasonClass::Error, NO_POLICY)),
               edits: Vec::new(), comment: None }
    }
```
`Remote` = `pin_core::git::Remote` (`git.rs:35`). `ReasonClass::Error` matches the other `internal:` reasons (`run.rs:1850`).

#### F.3 Row keys (T3)

```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UseAt { pub file: String, pub line: usize }

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VarKeys {
    pub variable: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub uses: Vec<UseAt>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub resolved_anyway: Vec<&'static str>,
}

// in Row, after `reason_class`:
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    pub var: Option<VarKeys>,
```
`line` is 1-based as `Row.line`.

#### F.4 Contract cases (T4)

`Entry { rel: &'static str, text: &'static str, run: bool, ignored: bool }`. `files_contract(build)` builds from: run `a.yml`, `ci/b.yml`; repo `ci/c.yml`, `ci/d/e.yml`, `x.yml`; ignored `ci/ign.yml`. Asserts:
1. `run_files()` = run entries in order, each `in_run`, texts equal, ids distinct.
2. `get("ci/c.yml")` → text, `!in_run`; `get("a.yml")` → the run file (`in_run`).
3. `get` → `None` for `../x.yml`, `/a.yml`, `ci/../a.yml`, `missing.yml`.
4. two `get`s of one rel → `std::ptr::eq`.
5. `glob("ci/*.yml")` = `["ci/b.yml", "ci/c.yml"]` (sorted, `ign` skipped, `d/e` not matched); `glob("ci/**/*.yml")` includes `ci/d/e.yml`; `glob("**/x.yml")` = `["x.yml"]`; a refused pattern (`include_glob` → `None`) → empty.

#### F.5 `splice_end` (T5, T6)

```rust
impl<T> Use<T> {
    pub fn splice_end(&self, text: &str, with: &str) -> Result<(FileId, Splice), String> {
        let at = &self.at;
        if let Some(v) = &at.verbatim {
            return Ok((at.file, Splice::replace(v.end, v.end, with)));
        }
        let tok = text.get(at.span.clone()).ok_or_else(|| OUTSIDE.to_string())?;
        let end = match tok.as_bytes().first() {
            Some(b'"') | Some(b'\'') => quoted_end(tok)?,     // before the closing quote
            Some(b'|') | Some(b'>') => block_end(tok),          // end of last content line
            _ => tok.len(),                                     // plain (multi-line)
        };
        Ok((at.file, Splice::replace(at.span.start + end, at.span.start + end, with)))
    }
}
// quoted_end: inner = tok[1..len-1]; '"': Err(NOT_VERBATIM) if inner's last 10 bytes hold '\\';
//             '\'': Err(NOT_VERBATIM) if inner ends with "''"; else Ok(len - 1).
// block_end: offset of the end of the last line of tok whose trimmed text is non-empty
//            and that is not the header line.
```

#### F.6 `Overlay` (T8)

```rust
pub struct Overlay<'a> {
    base: &'a dyn ProjectFiles,
    run: Vec<ProjectFile>,
}
impl<'a> Overlay<'a> {
    pub fn new(base: &'a dyn ProjectFiles, edited: &[(FileId, Arc<str>)]) -> Self { /* clone
        base.run_files(), replace text where the id is edited */ }
}
impl ProjectFiles for Overlay<'_> {
    fn run_files(&self) -> &[ProjectFile] { &self.run }
    fn get(&self, rel: &str) -> Option<&ProjectFile> {
        self.run.iter().find(|f| f.rel == rel).or_else(|| self.base.get(rel))
    }
    fn glob(&self, pattern: &str) -> Vec<String> { self.base.glob(pattern) }
}
```

#### F.7 `share` (T9–T16)

```rust
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    /// Step 3 drop (VD9, VD10): `pinning off by <rule>` or `ignored`.
    pub dropped: Option<String>,
    /// The rule table's `off` in the group (VD35): the rule label.
    pub off: Option<String>,
    /// `Plugin::artifact` of the use's parse; `None`: composed text.
    pub artifact: Option<String>,
    /// The decided style's name, for VD35 (`None` when off).
    pub style: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub site: Site,
    pub def: Option<DefId>,
    pub class: Class,
    pub uses: Vec<usize>,
    pub mark: Option<Skip>,
}

pub struct Scene<'a, T> {
    pub project: &'a Project<T>,
    pub seen: &'a [Seen],
    pub in_run: &'a dyn Fn(FileId) -> bool,
    pub display: &'a dyn Fn(FileId) -> String,
}

/// Built once per project: O(Σ |defs(u)| + |occurrences|).
pub struct Reach {
    uses: BTreeMap<DefId, Vec<usize>>,     // Ok uses reading D
    failed: BTreeMap<DefId, Vec<usize>>,   // Err uses whose Failed.defs hold D
    occ: BTreeMap<DefId, Vec<usize>>,      // Project.occurrences of D
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Off(Skip),          // ReasonClass::Off
    Conflict(Skip),     // rule 1, rule 4 (status Unresolved; ReasonClass::Shared)
    Context(Skip),      // ReasonClass::Outside
    Marked(Skip),       // ReasonClass::Frozen or the frozen Skip as is
    Unresolvable(Skip), // ReasonClass::Shared
    AlsoUsed(Skip),     // ReasonClass::Shared
    Styles(Skip),       // ReasonClass::Shared
}

pub fn check<T>(s: &Scene<T>, r: &Reach, g: &Group) -> Vec<Outcome> {
    // all off → [Off] only
    // rule 1 (def) | rule 4 (use-site) → Conflict
    // def site not in run → Context
    // g.mark → Marked
    // 2b → Unresolvable;  2 (def groups only) → AlsoUsed;  styles → Styles
}
```
Order key everywhere: `(at.file, at.line, at.span.start)`. `f:l` = `format!("{}:{}", (s.display)(at.file), at.line + 1)`. List rendering: `fn listed(entries: &[String]) -> String` = first two joined by `, `, then `, … +{n}` when `n = len - 2 > 0`.

#### F.8 `FsFiles` (T17–T21)

```rust
const MAX_READ_FILES: usize = 1000;
const MAX_FILE_BYTES: u64 = 4 << 20;
const MAX_LISTED: usize = 200_000;
const CHUNK: usize = 64;

pub(crate) struct RunFile { pub rel: String, pub display: String, pub path: PathBuf }

pub(crate) struct FsFiles {
    root: PathBuf,                                        // canonical
    run: Vec<ProjectFile>,
    index: Mutex<HashMap<String, Option<usize>>>,          // rel → slot (None: refused)
    slots: Vec<OnceLock<Box<[OnceLock<ProjectFile>]>>>,    // ⌈MAX_READ_FILES / CHUNK⌉ chunks
    next: AtomicUsize,
    listing: OnceLock<Option<Vec<String>>>,                 // None: truncated
    caps: Caps,
}
// get(rel): run file by rel → Some; refused(rel) → None; index hit → slot; else
//   canonicalize(root.join(rel)) (Err → None), starts_with(root) else None,
//   metadata().is_file() else None, k = next.fetch_add(1); k ≥ files cap → slot with
//   Err("more than 1000 files read in one project"); read through File::take(cap + 1),
//   > cap → Err("<display> is larger than 4 MiB"); UTF-8 error → Err(text as read_text).
//   The slot is set once (OnceLock::get_or_init) and returned by reference.
```

#### F.9 Occurrences (T22–T26)

```rust
pub(super) enum Child { Read(String), Unread { path: String, cause: String }, Downstream(String) }

pub(super) struct Scan {
    occ: Vec<Occurrence>,                        // scalar + forwarding occurrences
    reads: BTreeMap<DefId, BTreeSet<DefId>>,     // F → defs its value reads (all scopes)
    defs_seen: BTreeSet<DefId>,                  // for the fail-safe
    cut: bool,
    steps: usize,
}

pub(super) fn close(uses: &[Use<Target>], scan: Scan, defs: &[Definition]) -> Vec<Occurrence> {
    // fail-safe: scan.cut → one occurrence per d in defs_seen (`the occurrence scan
    //   stopped at its limit`), plus scan.occ.
    // target = ⋃ defs(u) over uses (Ok: Composed::defs, Err: Failed.defs)
    // readby: D → {F | D ∈ reads(F)}
    // work = {F | scalar occ of F} ∪ {F | F ∉ target ∧ no scalar occ ∧ readby(F) = ∅}
    // while let Some(F) = work.pop(): if !done.insert(F) continue;
    //     for D in reads(F): emit(D, at F's site, what(F)); work.push(D)
    // what(F) = "$F" if F has a scalar occ or is reached from work, else
    //           "$F, read only through the environment"
}
```
Note: a definition pushed from the worklist is "other" (its reader is a definition read outside a pulled reference), so its own reads get `$D`.

#### F.10 `NoMatch` (T30)

```rust
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NoMatch { #[default] Strict, GitLab }
// merge.rs:101 / roots.rs:43: Err(Cause::NoMatch) with inputs.no_match == GitLab → Ok(vec![])
```

#### F.11 Facts and parse (T35, T36)

```rust
pub(crate) fn facts_of(env: &ProjectEnv) -> Facts {
    Facts { origin: env.origin.clone(), gitlab_primary: env.gitlab_primary.clone(),
            gitlab_explicit: env.gitlab_explicit, gitlab_hosts: env.gitlab_hosts.clone(),
            registry_image: env.registry_image.clone() }
}

pub enum Parsed {
    Image(ImageRef),
    Component(ComponentParts), // host, project, name, version               // parts, host
    Include { host: String, project: String, reference: String },
}
```

#### F.12 `project()` (T39)

```rust
pub(crate) fn project(files: &dyn ProjectFiles, env: &ProjectEnv, sel: &Selection)
    -> Project<PinTarget> {
    let ev = evaluate(files, &inputs_of(env, sel));
    // targets: BTreeMap<FileId, Vec<PinTarget>> = discover_with(text, &sel.image_paths)
    //   per file of a use (memo); then join(ev.project, &targets) (T39a); orphans.
}

// T39a
pub(crate) fn join(p: Project<Target>, targets: &BTreeMap<FileId, Vec<PinTarget>>)
    -> Project<PinTarget> {
    // key(t) = (file, t.start(), target_kind(t)); key(u) = (u.at.file, u.at.span.start, u.kind)
    // hit → claimed.insert((file, start)); use.target = t.clone()
    // miss → Unsupported { kind: u.kind, line: u.at.line, start, end: u.at.span.end,
    //         value: <composed or written text>, reason: NO_TARGET } and value = Err(Failed {..})
}
```

### G. Test data

#### G.1 share fixtures (T9–T16)

`fx()` builds a `Project<()>` from a compact description: definitions `(name, file, line, value-site)`, uses `(kind, site, context, parts)` with `Part::Var` chains, occurrences `(def, site, what)`; `display(FileId(0)) = ".gitlab-ci.yml"`, `FileId(1) = "ci/build.yml"`, `FileId(2) = "ctx.yml"` (not in run). Sites by line only (span from line × 100). Every expected text is written in full in the test.

#### G.2 model acceptance (T41, T42)

`MemFiles` fixtures inline per test (as `tests/pipeline.rs`, D310); `ProjectEnv { gitlab_primary: "gitlab.com", .. }`; `Selection::default()`; `outcomes()` renders `(f:l of the group's edit site, [reason text of each outcome])`; uses with `Err` are rendered as `(f:l of the use, [reason])` so the row-44 child side is visible.

### H. Type checking and testing strategy

- **Typechecker first.** T1 (signatures of `build`, module declarations) and T2 (trait, `ProjectEnv`) are typechecker-led: every impl and caller must compile before any behaviour test runs. Expected rejections: a missing `type Parsed` in any impl (T2 names them), a `Row` literal without `var` (T3 names the files), `FsFiles` not `Sync` (guard test).
- **Unit (pin-core).** `origin.rs`, `files.rs`, `share.rs`, `report.rs`, `plugin.rs` tests: pure, hand-built values; properties `splice_end_appends`, `prop_groups_partition`.
- **Unit (pin-toolkit).** `project_files.rs` on scratch directories under `.tmp/`; contract via `files_contract`.
- **Pipeline unit (pin-gitlab-ci).** `occur.rs` (inline), `tests/pipeline.rs` (rows), `project.rs` (inline), `tests/project_model.rs` (claim invariant over the fixture corpus, model acceptance).
- **Budget tests.** `steps::budget` (`pipeline/value.rs:121`) for B1–B4 and the wired evaluate (§K R7).
- **Drift.** ZERO per task; DRIFT per lane end, at Join 1 and T44.
- **Not applicable in V1d-1.** E2E rows, `config show`, README anchors (nothing is wired; V1d-2); NIX runs once at T44 (no packaging change).

### J. Coverage gap (manual, owner-run)

- `FsFiles` on a real large monorepo (listing time, the 200 000-entry cap): measured in V1d-2's e2e timing run (§K R5), not here.
- GitLab ground truth for the forwarding texts and for `extends` on keyword maps: CI Lint on a scratch project (owner, optional); the plan relies on the sources of §C.1.
- `fs_unreadable_is_err` is skipped when the tests run as root.

### K. Risks

- **R1 Existing expectations.** Changed: three `uses.rs` assertions (L9, T27). Every other existing test is untouched; a lane that needs another change stops and reports.
- **R2 Lane coupling.** Lane O and Lane M both touch `pipeline` internals; T1 fixes the shared signatures (`build`, `Child`). A rename in Lane M is a plan bug.
- **R3 Unverified shapes.** `PinTarget::start` = `Site.span.start` (both "token start incl. quotes", from the doc comments) is the claim join's key; T39's invariant property over the fixture corpus is the proof, and a mismatch stops T39 with a report.
- **R4 Spec texts not fixed by the spec.** Styles (D362), forwarding (D365), N5 (D370), N6 (D374), checkpoint N (D372), the fail-safe (D366): chosen here; the close-out records them; §L L2 asks main to confirm.
- **R5 Performance.** The occurrence scan adds work per job; bounded (D366); measured in V1d-2's e2e timing run.
- **R6 Disk.** One shared target directory, `CARGO_INCREMENTAL=0`, targeted tests per task.
- **R7 Walk bounds** (every new walk; budget test named):
  - B1 occurrence subtree lists: memo by `Rc::as_ptr`, dedupe `(name, site)` → `occ_alias_fanout_linear` (T22).
  - B2 per-job iteration + `MAX_OCC_STEPS` fail-safe → `occ_jobs_times_lists_linear`, `occ_cap_blocks_every_definition` (T26).
  - B3 definition reads per `(F, scope)` + `visited`, depth ≤ 64 → `vd36_closure_linear` (T24) (chain of 64).
  - B4 VD36 worklist, each definition once → `vd36_closure_linear` (T24) (fan of 1000).
  - wired evaluate → `evaluate_occurrence_budget` (T38).
  - `share`: no graph walk; `Reach` is one pass over uses and occurrences; `Composed` trees are bounded by `MAX_PARTS` (V1c) → no budget test, stated here.
  - `FsFiles`: listing capped (`MAX_LISTED`), reads capped (`MAX_READ_FILES`, `MAX_FILE_BYTES`) → `fs_glob_truncated_matches_nothing`, `fs_read_cap`, `fs_size_cap_never_loads` (T19, T20).
  - L9 pre-loop forwarded-name map: one pass per built pipeline (already built for L9) → covered by `evaluate_occurrence_budget`.

### L. Open for main

#### L.1 Decisions

- **L1** [open] D349's key shape: global `strict` + `plugins.<id>.strict`, the cross-key precedence (highest layer wins, plugin key on a tie), flags `--strict`/`--no-strict`, `Class::Guard`. Recommendation: accept; it is built in V1d-2 (outline §2). Alternative if main prefers per-behaviour keys: `plugins.gitlab-ci.include-no-match = "strict" | "gitlab"`.
- **L2** [open] Texts this plan fixes where the spec has none: D362 (styles), D365 (forwarding; row 44 aligned to §6.3's full sentence), D366 (fail-safe), D370 (N5), D372 (checkpoint N), D374 (N6), D373 (internal join failure). Recommendation: accept; the close-out writes them into V §5.6/§6.3/§6.7/§6.8.
- **L3** [open] D353 moves gitlab-ci's `resolve_use` and the `DynPlugin` pass entry from V1d-1 (backbrief) to V1d-2. Recommendation: accept (their inputs are pass outputs).
- **L4** [open] Shared `CARGO_TARGET_DIR` for `v1d` and the lane worktrees (Invariants). Recommendation: accept for disk; drop it if parallel lanes block each other too long (then per-lane targets with `cargo clean` at each lane end).

#### L.1a Orchestrator decisions (2026-11-26)

- L1 accepted: global `strict` + `plugins.<id>.strict` matches the owner's wording ("a global flag, overridable per module", notes.md round 9); built in V1d-2.
- L2 accepted; the close-out writes the texts into the spec.
- L3 accepted (D353).
- L4 accepted: one shared target dir `/home/pallon/projects/pin-ci-images/.worktrees/.target-v1d`. Cargo's build lock serialises builds across lanes; that is acceptable. Delete the directory after V1d-1 merges.

#### L.2 Plan review resolution

(filled at T0)

### M. Suggested batches (≤ 6 tasks each)

| Batch | Tasks | Notes |
|---|---|---|
| 1 | T0 | plan review; amendments before T1 |
| 2 | T1, T2, T3, T4 | Lane 0, serial; then Fork 1 (GATE, DRIFT) |
| 3 | T5, T9, T17, T22, T27, T35 | first task of each lane |
| 4 | T6, T10, T18, T23, T28, T36 | Lane P ends (V_GL, DRIFT) |
| 5 | T7, T11, T19, T24, T29 | |
| 6 | T8, T12, T20, T25, T30 | Lane C ends |
| 7 | T13, T21, T26, T31 | Lanes T, O end |
| 8 | T14, T32 | |
| 9 | T15, T33 | |
| 10 | T16, T34 | Lanes S, M end; then Join 1 (GATE, DRIFT) |
| 11 | T37 | checkpoint; fixes |
| 12 | T38, T39a, T39b, T40 | serial |
| 13 | T41, T42, T43 | serial; security review |
| 14 | T44, T45, T46 | acceptance, final review, close-out |
