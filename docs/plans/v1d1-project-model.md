# Plan: v1d1-project-model
<!-- task-router plan v1. Edit only checkboxes; change the plan with amend_plan. -->

Request: Plan milestone V1d of the approved variable-resolution design: V §15.1 row 10 (docs/superpowers/specs/2026-11-12-variable-resolution-design.md l.2655) plus every item earlier milestones moved to V1d (main spec §14.1 "V1a close-out", "V1b close-out", "V1c close-out"; `.superpowers/sdd/2026-11-26-v1c/handoff-notes.md`). Main split V1d in three parts (D347). **This file is V1d-1 in full**: the plugin contract, the project model of pin-gitlab-ci (claims, occurrences, forwarding, the carried-over model residuals), the filesystem `ProjectFiles`, and the pure share check, all with zero output drift. The binding outline of V1d-2 and V1d-3 is `docs/plans/v1d-outline.md`.

Main decided the following (backbrief and go-ahead, 2026-11-26):
- Q1: three parts. V1d-1 = contract and model, zero drift. V1d-2 = the pass, output changes, security review of the wiring. V1d-3 = resolve anyway, A3 notes, deletion of the legacy `run`.
- Q2: V1d-1 in full now; V1d-2 and V1d-3 as a binding outline (`docs/plans/v1d-outline.md`); their detailed plans follow after V1d-1 lands.
- Q3: file name `docs/plans/v1d1-project-model.md`.
- Assumptions accepted: (1) following external files, cases D and E of §5.9, `Failed.as_seen` and the followed branch of the leak guard are V1e-1; (2) no Cargo change (see §L L5 for the one pressure on it); (3) `B=e0fcb09`; (4) literal include entries stay per-file with G1 (D301); (5) D300 stays the default (see D348 for the owner's round-9 switch); (6) branches `v1d` (V1d-1), `v1d2`, `v1d3`.
- Risk (4) of the backbrief: every bound of the occurrence scan gets a `steps::budget` test in V1d-1 (§K R7).
- V1d-1's types carry what V1d-2/3 need (`Use::splice_end`, `Use::recorded_tag`, `Row` keys `variable`/`uses`/`resolved_anyway`, `Project.orphans`, `files::Overlay`); they exist unused until then (D354).
- Owner decisions round 9 (2026-11-26, `.superpowers/sdd/2026-11-12-variables/notes.md` l.76–79): no-match include glob stays strict by default and becomes configurable; general rule: a strict mode that is foreseeably useful gets a global switch, overridable per module, strict by default (D348, D349; the switch is named `strict-resolution`, orchestrator call on review M9, owner may veto).
- Plan review T0 (`plan-review.md`, approve-with-fixes, 3H/10M/16L): applied as amendments of this plan and the outline; resolution per finding in §L.2.

Branch and review status:
- Branch `v1d` in worktree `/home/pallon/projects/pin-ci-images/.worktrees/v1d`, from `main` at `e0fcb09` (V1b and V1c merged by the owner; `main` = `e0fcb09`).
- Review files go to `/home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-26-v1d/` (not committed).

Invariants:
- Environment for every cargo command: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/home/pallon/projects/pin-ci-images/.worktrees/.target-v1d` (§L.1a L4: one target directory for `v1d` and every lane worktree: disk is tight; cargo's lock serialises concurrent builds). Nix: `export XDG_CACHE_HOME=/home/pallon/projects/pin-ci-images/.tmp/nixcache`.
- Base commit: `B=e0fcb09` (V1c close-out, = `main` after the owner merged V1b and V1c), a named commit, not a `merge-base` (squash-safe, D343). No rebase is planned; if `main` moves before T44, the orchestrator decides. Gates run after `git add -N crates`, so new files appear in `git diff`.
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
- Build-up allowance (D337): an item unused outside tests until a later part carries `#[cfg_attr(not(test), allow(dead_code))] // build-up: V1d-2` (or `V1d-3`, or `V1d1.Tn` for a later task of this plan); a module may carry the inner form; an enum variant constructed only by tests (`NoMatch::GitLab`) carries it too. T44 checks that no `build-up: V1d1.` marker is left; `V1d-2`/`V1d-3` markers stay and are listed in the T44 log.
- Size: ≤ 50 production lines per task (tests not counted), measured after rustfmt; a task measured over 50 is split (letter suffix) before its commit.
- Hostile input (V1b/V1c lesson): every new walk over alias-shared trees or variable graphs is memoised or bounded, ticks `steps::tick()` per unit of work (`#[cfg(test)]`), and has a `steps::budget` test (§K R7). `steps` is `#[cfg(test)] pub(crate)` (`pipeline/value.rs:121`): budget tests are src unit tests, never in `tests/`. A memo keyed by `Rc::as_ptr` lives per pipeline or keeps its `Rc` alive (as `ListMemo`, `vars.rs:417-423`): `Built` is dropped per loop iteration and addresses are reused. V1d-1 writes no value into any file (D78 applies from V1d-2 on).
- Guards: a test green at RED is named `guard` in its task; T41/T42 are acceptance tests (no RED expected; their planted violation is the red).

### Plan review fixes (T0)

| Id | Where in this plan | Change |
|---|---|---|
| H1–H3, M1–M10, L1–L16, nits | tasks, §B.3, §C, §E, §F, §K, §L, outline | applied (one line per finding with the task it changed, or the reason it was kept: §L.2) |

## V1d-1: project model and contract (V §15.1 row 10, first part) (≈ 1320 production lines, ≈ 3100 test lines; 56 tasks: T0–T46 with the splits T18a/b, T22a/b, T23a/b, T29a/b, T32a/b, T33a/b, T36a/b, T38a/b, T39a/b). (branch: v1d; depends: V1c)

Acceptance:
- Unit (pin-core): `Use::splice_end`, `Use::recorded_tag`, `Overlay`, the share check (`share.rs`: grouping, class, rules 1, 2, 2b, 4, VD35–VD38 order, every reason text of §5.6 and S4, S5, S12, S18–S20, rows 35b, 65, 66), the `ProjectFiles` contract.
- Unit (pin-toolkit): `FsFiles` passes the contract, never reads a run file (D357: the pin-core file table is the only reader), and refuses `..`, absolute paths, symlinks out of the root, `.git` and nested repositories, and non-regular files (also when swapped between check and open); caps hold (count, size, total bytes, listing).
- Pipeline unit (pin-gitlab-ci): occurrences (§6.7) with VD36, `default:`/legacy keys/include inputs in the job scopes (review H1), conditional values and fallback definitions (D377), forwarding (row 44, L3, L4), orphan files (VD61), the model residuals (L9, T28 L3, N5, N6, checkpoint N, D348), the claim invariant over the fixture corpus.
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

- [x] V1d1.T1: Scaffold + `build(&Inputs)` refactor (§B.1, §F.1). Declares every new module with only its `//!` doc (§F.1) and its visibility: `pub mod share;` (pin-core `lib.rs`), `mod project_files;` (pin-toolkit `lib.rs`, inner `#![cfg_attr(not(test), allow(dead_code))] // build-up: V1d-2`), `mod occur;` (pin-gitlab-ci `pipeline/mod.rs`), `mod project;` (pin-gitlab-ci `lib.rs`); `occur.rs` also gets the cross-lane type `pub(super) enum Child` (§F.1, §B.3). Cross-lane field (D377, review H2): `vars.rs` `Scope` and `Globals` gain `pub fallback: BTreeMap<String, DefId>` (doc: "the definition a conditional binding shadows, D377"; build-up `V1d1.T32a`); the struct literals (`Globals` ×2 at `vars.rs:453/457`, `Scope` at `vars.rs:486` and the test literal at `vars.rs:1907`) gain `fallback: BTreeMap::new()`. Refactor: `pipeline::build(loader, files, computed, root)` becomes `build(loader, files, inputs: &Inputs, root)` (both call sites in `evaluate` pass `inputs`), so that Lane M (D348) and Lane O call one signature. No behaviour change.
  Evidence (refactor): before/after `TG pipeline` and `TG vars::` test counts equal; DRIFT and ZERO green.
  files: crates/pin-core/src/{lib.rs, share.rs}, crates/pin-toolkit/src/{lib.rs, project_files.rs}, crates/pin-gitlab-ci/src/{lib.rs, project.rs, vars.rs}, crates/pin-gitlab-ci/src/pipeline/{mod.rs, occur.rs} · verify: V_CORE && V_GL && TT walk && DRIFT && ZERO · check: `grep -q '^pub mod share;' crates/pin-core/src/lib.rs && grep -q '^mod project_files;' crates/pin-toolkit/src/lib.rs && grep -q '^mod occur;' crates/pin-gitlab-ci/src/pipeline/mod.rs && grep -q '^mod project;' crates/pin-gitlab-ci/src/lib.rs && grep -q 'build(&mut loader, files, inputs, &root)' crates/pin-gitlab-ci/src/pipeline/mod.rs && grep -q 'pub(super) enum Child' crates/pin-gitlab-ci/src/pipeline/occur.rs && grep -q 'pub fallback: BTreeMap<String, DefId>,' crates/pin-gitlab-ci/src/vars.rs` · depends: T0

- [x] V1d1.T2: Plugin contract (V §5.3; D350–D353, D375; §F.2). `ProjectEnv` (pin-core `plugin.rs`, `Default`); `Plugin` gains `type Parsed;`, `project`, `parse_use(u, text, env)`, `location`, `artifact`, `async fn resolve_use` with the default bodies of §F.2 and `pub const NO_POLICY: &str = "internal: no project policy"`; `Project` gains `orphans: BTreeSet<FileId>` (the files reached only from Orphan roots, VD61; review M4) and its hand-written `Default` (`origin.rs:167`) sets it empty. Every existing impl gains `type Parsed = ();` (production: pin-gitlab-ci `lib.rs`, pin-helm `lib.rs`, the `Fake` in `run.rs` tests; tests: `pin-core/tests/run_project.rs` ×2, `run_pin_file.rs` ×2, `run_routes.rs`); the one `Project {` literal (`origin.rs` test at l.683) gains `orphans: BTreeSet::new()` (D375, no expectation changes).
  RED (unit, `plugin.rs` tests):
  - `project_default_is_none`: a minimal plugin's `project(&MemFiles, &ProjectEnv::default(), &Selection::from(KindSet::defaults(<the test plugin's kinds>)))` is `None`. `Selection` has no `Default` on purpose (the doc of `Selection` in `plugin.rs`, review-1 N1): do not add one.
  - `parse_use_default_no_policy`: `parse_use` → `Err(skip)` with `skip.text == NO_POLICY`.
  - `location_and_artifact_default_none`.
  - `resolve_use_default_unresolved`: status `Unresolved`, reason `NO_POLICY`, no edits.
  Stub: `project` returns `Some(Project::default())`, `parse_use` an `Err` with an empty text, `resolve_use` status `Ok`. Planted: `project` default `Some(..)` → `project_default_is_none` red. Size ≈ 45.
  files: crates/pin-core/src/{plugin.rs, origin.rs, run.rs}, crates/pin-core/tests/{run_project.rs, run_pin_file.rs, run_routes.rs}, crates/pin-gitlab-ci/src/lib.rs, crates/pin-helm/src/lib.rs · verify: TC plugin && TC run_ && V_GL && V_HELM && ZERO · check: `grep -q 'pub struct ProjectEnv' crates/pin-core/src/plugin.rs && grep -q 'type Parsed;' crates/pin-core/src/plugin.rs && grep -q 'fn project_default_is_none' crates/pin-core/src/plugin.rs && grep -q 'pub orphans: BTreeSet<FileId>' crates/pin-core/src/origin.rs` · depends: T1

- [x] V1d1.T3: Row keys `variable`, `uses`, `resolved_anyway` (V §8; D354, D356; §F.3). `report.rs`: `pub struct VarKeys`, `pub struct UseAt`, `Row.var: Option<VarKeys>` with `#[serde(flatten, skip_serializing_if = "Option::is_none")]`. Every `Row {` struct literal gains `var: None,` (report.rs ×11, diag.rs ×2, run.rs, yaml.rs; pin-gitlab-ci tests `common/mod.rs` ×2, `e2e.rs` ×2, `fixture_properties.rs` ×2; patterns with `..` need nothing; the implementer confirms with `grep -rnE '\bRow \{' crates`). No expectation changes.
  RED (unit, `report.rs` tests):
  - `var_keys_serialize`: a group row with `var: Some(VarKeys { variable: Some("TAG"), uses: [a.yml:3, b.yml:7], resolved_anyway: [] })` serializes `"variable":"TAG"`, `"uses":[{"file":"a.yml","line":3},…]` at the row's top level, and no `resolved_anyway`.
  - `var_keys_resolved_anyway_only` (review M3; V §8: use-site rows have no `variable`; a resolve-anyway pin is a use-site row, V §5.9): `VarKeys { variable: None, uses: [], resolved_anyway: ["different-artifacts"] }` → `"resolved_anyway":["different-artifacts"]` and no `variable` key.
  - `var_keys_omit_empty`: `variable: None`, empty `uses` and `resolved_anyway` are absent.
  - guard `var_none_serializes_nothing`: `var: None` → the JSON equals the row without the field (key set unchanged).
  Stub: `var` not flattened. Planted: drop `flatten` → `var_keys_serialize` red; drop `skip_serializing_if` on `variable` → `var_keys_resolved_anyway_only` red (`"variable":null`). Size ≈ 25 (+ 22 one-line literals).
  files: crates/pin-core/src/{report.rs, diag.rs, run.rs, yaml.rs}, crates/pin-gitlab-ci/tests/{common/mod.rs, e2e.rs, fixture_properties.rs} · verify: TC report && V_GL && ZERO · check: `grep -q 'pub struct VarKeys' crates/pin-core/src/report.rs && grep -q 'fn var_keys_serialize' crates/pin-core/src/report.rs` · depends: T2

- [x] V1d1.T4: `ProjectFiles` contract and `file(id)` (D358; §F.4; review M5). The trait gains `fn file(&self, id: FileId) -> Option<&ProjectFile>` (the file with that id: a run file, or a file an earlier `get` returned; `None` for any other id), documented in the trait doc; `MemFiles` implements it (by id over its entries; its inherent `rel(id)` stays). `test_support.rs`: `pub struct Entry`, `pub fn files_contract<F: ProjectFiles>(build: impl Fn(&[Entry]) -> F)` asserting the trait doc (`files.rs` l.24–28 plus `file`) case by case (§F.4). `files.rs` test `mem_files_contract` (gated `#[cfg(all(feature = "test-support", feature = "yaml"))]`) runs it on `MemFiles`. Existing MemFiles tests stay. The V1d-2 pass (reasons `$X is defined in <f>`) and `project()` (T39b: the text of a use's file) find files by id through `file`.
  RED: `mem_files_contract` against a contract stub that asserts `get("../x").is_some()` → red; then the real assertions, green on MemFiles. `MemFiles::file` stub returns `None` → contract case 6 red. Planted: MemFiles `get` without the `..` refusal → `mem_files_contract` red. Size ≈ 10 production (`file` in the trait and in `MemFiles`; ≈ 80 test lines).
  files: crates/pin-core/src/{test_support.rs, files.rs} · verify: TC files && V_CORE && DRIFT && ZERO · check: `grep -q 'pub fn files_contract<F: ProjectFiles>' crates/pin-core/src/test_support.rs && grep -q 'fn mem_files_contract' crates/pin-core/src/files.rs && grep -q 'fn file(&self, id: FileId) -> Option<&ProjectFile>' crates/pin-core/src/files.rs` · depends: T3

**Fork 1** (orchestrator): GATE and DRIFT on `v1d` (Lane 0's full gate), then six lane worktrees from `v1d`: `.worktrees/v1d-c` (Lane C), `v1d-s` (S), `v1d-t` (T), `v1d-o` (O), `v1d-m` (M), `v1d-p` (P). §M lists the batches.

### Lane C — `Use` edit helpers and the overlay (`.worktrees/v1d-c`; ∥ S, T, O, M, P)

- [x] V1d1.T5: `Use::splice_end`, one-line tokens (V §5.2 rev. 6, VD65; D355; §F.5). `pub fn splice_end(&self, text: &str, with: &str) -> Result<(FileId, Splice), String>`: `verbatim` = `Some(r)` → insertion at `r.end`; a one-line quoted token → insertion before the closing quote unless its end is an escape (§F.5 rule) → `Err(NOT_VERBATIM)`.
  RED (unit, `origin.rs`):
  - `splice_end_plain`: `image: app:$TAG` → insert at the end of `app:$TAG`.
  - `splice_end_double_quoted`: `"app:$TAG"` → before the closing `"`.
  - `splice_end_single_quoted_with_inner_escape`: `'it''s:$T'` (escape inside, not at the end) → before the closing `'`.
  - `splice_end_escape_at_end_refused`: `"app:\x41"`, `"a\"b:1\\"`, `'a:b'''` → `Err(NOT_VERBATIM)`.
  - property `splice_end_appends`: ∀ accepted cases, applying the splice to `text` and re-reading the token gives `decoded + with` (decode by `pin_core::yaml` scalar reading).
  Stub: always `Err(NOT_VERBATIM)`. Planted: no escape check → `splice_end_escape_at_end_refused` red. Size ≈ 30.
  files: crates/pin-core/src/origin.rs · verify: TC splice_end && ZERO · check: `grep -q 'pub fn splice_end(&self, text: &str, with: &str)' crates/pin-core/src/origin.rs && grep -q 'fn splice_end_escape_at_end_refused' crates/pin-core/src/origin.rs` · depends: T4

- [x] V1d1.T6: `Use::splice_end`, multi-line tokens (V §5.4 step 4a rev. 7 L5; D355; review M6). Plain multi-line → insertion at `span.end`; quoted multi-line → as T5 on its last line; block scalar (`|`, `>`, with any indicators) → `Err(NOT_VERBATIM)` (rev. 7 lists "a block scalar" as an `Err` case: the line that holds a block scalar's end is a content line, so the VD65 comment `# <tag>` would become part of the value; rev. 6's §15 freedom for block scalars is superseded).
  RED (unit, `origin.rs`): `splice_end_plain_multiline`, `splice_end_quoted_multiline`, `splice_end_block_refused` (`|`, `>`, `|-`, `>+` with trailing empty lines → `Err(NOT_VERBATIM)`); property `splice_end_appends` extended to the accepted multi-line cases.
  Stub: multi-line plain → `Err(NOT_VERBATIM)`. Planted: block scalars accepted with the insertion at `span.end` → `splice_end_block_refused` red. Size ≈ 20.
  files: crates/pin-core/src/origin.rs · verify: TC splice_end && ZERO · check: `grep -q 'fn splice_end_block_refused' crates/pin-core/src/origin.rs` · depends: T5

- [x] V1d1.T7: `Use::recorded_tag` (V §5.2 rev. 7 H1, S62; D355). `pub fn recorded_tag<'t>(&self, text: &'t str) -> Option<&'t str>`: the trailing comment of the line holding the end of the use-site token; `Some(word)` iff the comment is `#` + one or more blanks + exactly one word (no blank inside) + optional trailing blanks.
  RED (unit, `origin.rs`): `recorded_tag_one_word` (`image: a:$T@sha256:… # 2.4.1` → `2.4.1`), `recorded_tag_none_without_comment`, `recorded_tag_none_for_two_words`, `recorded_tag_hash_inside_quotes_ignored` (`"a#b" # 1.0` → `1.0`), `recorded_tag_multiline_token_uses_last_line`, `recorded_tag_none_for_block_scalar` (a block scalar's header comment is not a recorded tag: `splice_end` refuses block scalars, T6).
  Stub: `None`. Planted: take the first word of a two-word comment → `recorded_tag_none_for_two_words` red. Size ≈ 20.
  files: crates/pin-core/src/origin.rs · verify: TC recorded_tag && ZERO · check: `grep -q "pub fn recorded_tag<'t>(&self, text: &'t str)" crates/pin-core/src/origin.rs` · depends: T6

- [x] V1d1.T8: `files::Overlay` (V §5.4 step 7; D359; §F.6). `pub struct Overlay<'a>` over a base `&dyn ProjectFiles` and edited run-file texts (`Vec<(FileId, Arc<str>)>`): `run_files` = the base's with those texts replaced; `get` and `file` serve the replaced run file, else the base; `glob` delegates. Build-up marker `V1d-2`.
  RED (unit, `files.rs`): `overlay_replaces_run_text`, `overlay_get_serves_edited`, `overlay_file_serves_edited` (`file(id)` of an edited run file), `overlay_passes_others_through`, `overlay_ignores_non_run_ids` (an id of no run file is ignored: context files are never written), and `overlay_files_contract` (`files_contract` over an overlay with no edits, gated as T4; `Overlay<'a>` borrows its base, so the closure leaks the base for the test: `Overlay::new(Box::leak(Box::new(MemFiles…)), &[])`; review L16).
  Stub: `run_files` = base unchanged. Planted: `get` returns the base file for an edited rel → `overlay_get_serves_edited` red. Size ≈ 35. Lane end: V_CORE && DRIFT.
  files: crates/pin-core/src/files.rs · verify: TC overlay && V_CORE && DRIFT && ZERO · check: `grep -q "pub struct Overlay<'a>" crates/pin-core/src/files.rs && grep -q 'fn overlay_get_serves_edited' crates/pin-core/src/files.rs` · depends: T7

### Lane S — share check (`.worktrees/v1d-s`; ∥ C, T, O, M, P)

All Lane S tests are unit tests in `crates/pin-core/src/share.rs` over hand-built `Project<()>` values (helper `fx()` of §G.1); every reason text is the exact text of V §5.6 / §6.8 / the S row named.

- [x] V1d1.T9: Groups (V §5.4 step 3; D360; §F.7). `pub struct Seen`, `pub struct Group`, `pub fn groups<T>(p: &Project<T>, seen: &[Seen]) -> Vec<Group>`: each `Ok` use without `seen[i].dropped` goes to the group keyed by its tail leaf's site `(file, span.start)`; `def` = the innermost `via` definition of the tail (`None`: use-site literal); class = the strongest of the uses' `class()` (`Literal < Variable < VariablePart`); uses in `(file, line, span.start)` order; groups in the order of their first use.
  RED: `groups_by_tail_site` (S1: two uses of `GO_IMAGE` → one group at `GO_IMAGE`), `group_class_strongest` (`image: $TAG` + `image: app:$TAG` → one group, `VariablePart`), `err_uses_form_no_group`, `dropped_uses_form_no_group`, `use_site_literal_group_has_no_def` (row 35b shape: one site, two contexts → one group, `def == None`).
  Stub: one group per use. Planted: class of the first use → `group_class_strongest` red. Size ≈ 45.
  files: crates/pin-core/src/share.rs · verify: TC share && ZERO · check: `grep -q 'pub fn groups<T>(p: &Project<T>, seen: &\[Seen\]) -> Vec<Group>' crates/pin-core/src/share.rs` · depends: T4

- [x] V1d1.T10: Marks: computed and frozen tails (V §5.4 step 3; D360). `Group.mark: Option<Skip>`: tail `Leaf::Computed` → `the reference ends in $X (computed; nothing to edit)` (group keyed by the innermost `via` definition's site, else the use site); tail definition `frozen` → its frozen `Skip`.
  RED: `computed_tail_marked` (text exact), `computed_tail_via_def_keyed_at_def`, `frozen_tail_marked` (row 34 shape: the frozen reason unchanged).
  Stub: `mark: None`. Planted: computed tail grouped at the use site although read through a definition → `computed_tail_via_def_keyed_at_def` red. Size ≈ 25.
  files: crates/pin-core/src/share.rs · verify: TC share && ZERO · check: `grep -q 'fn computed_tail_via_def_keyed_at_def' crates/pin-core/src/share.rs` · depends: T9

- [x] V1d1.T11: Reach index + rule 1 (V §5.6 rule 1; D361; §F.7). `pub struct Scene<'a, T>`, `pub struct Reach` (built once: def → uses reading it, def → failed uses, def → occurrences), `pub enum Outcome`, `pub fn check<T>(s: &Scene<T>, r: &Reach, g: &Group) -> Vec<Outcome>` with rule 1 only: the non-dropped, non-`off` `Ok` uses of Reach(D) must share one key `(artifact, tail site)`; else `Outcome::Conflict` with `$NAME is used for different artifacts: <ref> (f:l), <ref> (f:l)[, … +n]`.
  RED: `rule1_same_artifact_no_outcome` (S1), `rule1_different_artifacts` (S4, exact text), `rule1_other_tail_conflicts` (`app:$TAG` + `app:$TAG-alpine` → conflict at `TAG`), `rule1_plus_n` (four artifacts → two listed + `, … +2`), `rule1_artifact_identity` (`alpine:3.20` vs `docker.io/library/alpine:3.20` with equal `artifact` → no conflict), `rule1_off_uses_not_compared`.
  Stub: `check` → `vec![]`. Planted: compare composed text instead of `Seen.artifact` → `rule1_artifact_identity` red. Size ≈ 50.
  files: crates/pin-core/src/share.rs · verify: TC share && ZERO · check: `grep -q 'pub fn check<T>(s: &Scene<T>, r: &Reach, g: &Group) -> Vec<Outcome>' crates/pin-core/src/share.rs && grep -q 'fn rule1_plus_n' crates/pin-core/src/share.rs` · depends: T10

- [x] V1d1.T12: All-off and mixed-off groups (V §5.4 step 3, VD35, rows 65, 66; D361). All uses `off` → `[Outcome::Off]` with `pinning off by <rule>` and nothing else; a mixed group: each `off` use is a rule-2 candidate with `<what>` = `pinning off by <rule>` (emitted by T13).
  RED: `all_off_only_outcome` (row 66 / S16: exactly one outcome even with a conflict present), `all_off_rule_of_first_use`.
  Stub: no Off outcome. Planted: Off appended after rule 1 → `all_off_only_outcome` red. Size ≈ 15.
  files: crates/pin-core/src/share.rs · verify: TC share && ZERO · check: `grep -q 'fn all_off_only_outcome' crates/pin-core/src/share.rs` · depends: T11

- [x] V1d1.T13: Rule 2 and VD11 (V §5.6 rule 2, VD9–VD11, rows 17, 18, 49, 65; D361). Candidates for D: `Project.occurrences` of D (waived when a use of G is `explicit`), dropped uses reading D (`<what>` = their `dropped` text), `off` uses reading D (`pinning off by <rule>`); the first by `(file, line, span.start)` → `Outcome::AlsoUsed` `$NAME is also used at f:l (<what>)`.
  RED: `rule2_first_in_file_order` (S5), `rule2_explicit_waives_occurrences` (row 49), `rule2_explicit_keeps_off_uses`, `rule2_dropped_use_is_reader` (row 18: `ignored`), `rule2_mixed_off` (row 65 / S35: `$TAG is also used at f:l (pinning off by pin.rules[0] in repo)`), `rule2_not_for_use_site_groups` (rule 4's site: no rule 2).
  Stub: occurrences ignored. Planted: first occurrence in vector order instead of file order → `rule2_first_in_file_order` red. Size ≈ 40.
  files: crates/pin-core/src/share.rs · verify: TC share && ZERO · check: `grep -q 'fn rule2_explicit_waives_occurrences' crates/pin-core/src/share.rs && grep -q 'fn rule2_mixed_off' crates/pin-core/src/share.rs` · depends: T12

- [x] V1d1.T14: Rule 2b (V §5.6 rule 2b, VD37, S20, row 55; D361). The first failed use whose `Failed.defs` holds D → `Outcome::Unresolvable` `$NAME is also used at f:l, which cannot be resolved (<reason>)`.
  RED: `rule2b_text` (S20: `$V is also used at f:l, which cannot be resolved ($CI_COMMIT_TAG is set at run time)`), `rule2b_not_compared_by_rule1`.
  Stub: none emitted. Planted: failed uses compared by rule 1 → `rule2b_not_compared_by_rule1` red. Size ≈ 15.
  files: crates/pin-core/src/share.rs · verify: TC share && ZERO · check: `grep -q 'fn rule2b_text' crates/pin-core/src/share.rs` · depends: T13

- [x] V1d1.T15: Rule 4 (V §5.6 rule 4, row 35b; D361). A use-site group whose uses (one site, several contexts) have more than one `artifact` → `Outcome::Conflict` `resolves to different artifacts per job: <ref> (<context>), <ref> (<context>)[, … +n]`.
  RED: `rule4_text` (two jobs `job a`, `job b`), `rule4_equal_artifacts_no_outcome`, `rule4_plus_n`.
  Stub: none emitted. Planted: compare text instead of artifact → `rule4_equal_artifacts_no_outcome` red (fixture: equal artifacts, different spellings). Size ≈ 20.
  files: crates/pin-core/src/share.rs · verify: TC share && ZERO · check: `grep -q 'fn rule4_text' crates/pin-core/src/share.rs` · depends: T14

- [x] V1d1.T16: Context, marks, styles and the VD38 order (V §5.6 rule 6, VD35, VD38, S12, S25; D361, D362). `check` records every outcome in VD38 order: Off (alone) → Conflict → Context (`$NAME is defined in <f>, which is not in this run's files`) → the mark → Unresolvable → AlsoUsed → Styles (`$NAME is pinned in different styles by its uses: <a> (f:l), <b> (f:l)`). Property `prop_groups_partition`: every `Ok`, non-dropped use is in exactly one group; group sites are distinct.
  RED: `outcomes_in_vd38_order` (one group with conflict, context, frozen mark, 2b, 2 → five outcomes in that order), `conflict_beats_context` (S25), `context_text` (S12), `styles_differ`, guard `prop_groups_partition` (T9's groups already partition).
  Stub: outcomes in rule order of implementation. Planted: Context before Conflict → `conflict_beats_context` red. Size ≈ 40. Lane end: V_CORE && DRIFT.
  files: crates/pin-core/src/share.rs · verify: TC share && V_CORE && DRIFT && ZERO · check: `grep -q 'fn outcomes_in_vd38_order' crates/pin-core/src/share.rs && grep -q 'fn prop_groups_partition' crates/pin-core/src/share.rs` · depends: T15

### Lane T — filesystem `ProjectFiles` (`.worktrees/v1d-t`; ∥ C, S, O, M, P)

All Lane T tests are unit tests in `crates/pin-toolkit/src/project_files.rs` on directories under `$CARGO_MANIFEST_DIR/.tmp/` (the `state.rs` `scratch` helper or its pattern). Every scratch root holds a `.git` directory (as `walk.rs`'s `repo()` helper, `walk.rs:446`): otherwise the ignore walk reads the host repository's `.gitignore` (`.tmp/`) and hides every file (review L11).

- [x] V1d1.T17: `FsFiles` over the given run files, and `get` (V §5.3; D357; §F.8; review H3, M5). `pub(crate) struct FsFiles`; `FsFiles::new(root: &Path, run: Vec<ProjectFile>) -> io::Result<FsFiles>` takes the run files exactly as the pin-core file table holds them (ids = table indices, one entry per physical file with aliases merged, D291; texts as read or as planned) and **never reads a run file** (VD43: the table is the only reader of run files; in `--dry-run`/`--check` it holds planned bytes that are not on disk). `run_files` returns them; `get(rel)` serves a run file by `rel`, else reads the file below the root once and caches it (`OnceLock` arena: stable `&ProjectFile` from `&self`, no `unsafe`), `in_run = false`, ids continue after the run files; `file(id)` (T4) serves both. `FsFiles: Sync`.
  RED: `fs_never_reads_run_files` (a run file whose disk bytes differ from the given text, and that changes on disk after construction, is served as given by `run_files`, `get` and `file`), `fs_get_reads_once` (the second `get` returns the same reference: `std::ptr::eq`; the file changed on disk between the calls is not re-read), `fs_get_missing_none`, `fs_unreadable_is_err` (a file with mode `000`; skipped when running as root, with a printed note), `fs_ids_unique`, `fs_file_by_id` (every id of `run_files` and of an earlier `get` → the same reference; an unknown id → `None`), guard `fs_files_is_sync` (compile-time `fn assert_sync<T: Sync>()`).
  Stub: `get` → `None`. Planted: cache keyed by full path but re-read on every call → `fs_get_reads_once` red; run files re-read from disk at construction → `fs_never_reads_run_files` red. Size ≈ 45.
  files: crates/pin-toolkit/src/project_files.rs · verify: TT project_files && ZERO · check: `grep -q 'pub(crate) struct FsFiles' crates/pin-toolkit/src/project_files.rs && grep -q 'fn fs_never_reads_run_files' crates/pin-toolkit/src/project_files.rs && grep -q 'fn fs_get_reads_once' crates/pin-toolkit/src/project_files.rs` · depends: T4

- [x] V1d1.T18a: Confinement and one id per physical file (V §5.3 "refuses `..`, absolute, symlink outside root"; D357; review H3, M1). `get` returns `None` for: an absolute `rel`; any `..`, `.` or empty component; a canonical path outside the canonical root (symlink out); a canonical path with a `.git` component, or below a directory other than the root that holds a `.git` entry (a nested repository: GitLab cannot include it, and a runner's `.git/config` may carry the job token in the remote URL). A `rel` whose canonical path equals a run file's canonical path (computed once at construction with `canonicalize`, no read; a run file whose path cannot be canonicalized is matched by `rel` only) returns that run file: one physical file has one `FileId` (D291). Every check runs before any open.
  RED: `fs_refuses_dotdot`, `fs_refuses_absolute`, `fs_refuses_symlink_out` (`ci/x.yml` → `../../outside.yml`), `fs_allows_symlink_in` (a link to a file inside the root is served), `fs_refuses_dot_git` (`.git/config`, and a symlink `ci/c.yml` → `.git/config`), `fs_refuses_nested_repo` (`sub/.git/` exists → `get("sub/ci.yml")` is `None`), `fs_symlink_to_run_file_is_run_file` (`alias.yml` → run file `a.yml`: `get("alias.yml")` is the run file by `std::ptr::eq`, `in_run`).
  Stub: join and read. Planted: skip the canonical-root check → `fs_refuses_symlink_out` red; test `.git` components only (no ancestor check) → `fs_refuses_nested_repo` red. Size ≈ 35.
  files: crates/pin-toolkit/src/project_files.rs · verify: TT project_files && ZERO · check: `grep -q 'fn fs_refuses_symlink_out' crates/pin-toolkit/src/project_files.rs && grep -q 'fn fs_refuses_nested_repo' crates/pin-toolkit/src/project_files.rs && grep -q 'fn fs_symlink_to_run_file_is_run_file' crates/pin-toolkit/src/project_files.rs` · depends: T17

- [x] V1d1.T18b: Open without a race (D357; review M2, L10). After T18a's checks, `metadata(canonical)` must be a regular file (directory, FIFO, socket, device → `None`) and gives `(dev, ino)`; the canonical path is then opened with `O_NOFOLLOW | O_NONBLOCK` (`std::os::unix::fs::OpenOptionsExt::custom_flags`; the per-target constants of §F.8, CARGO0: no `libc`/`rustix` feature) and `file.metadata()` (fstat) must again be a regular file with the same `(dev, ino)`, else `None`. A FIFO or a symlink swapped in between check and open is refused without blocking; the read goes through T19's `read_capped`.
  RED: `fs_refuses_fifo` (`mkfifo` via `std::process::Command`; `get` runs in a spawned thread and the test waits with `recv_timeout(1 s)`, so the RED fails instead of hanging), `fs_refuses_dir`, `fs_swap_refused` (seam `open_checked(path, expected: (u64, u64))` called with another file's `(dev, ino)` → `None`: a swap), `fs_open_flags_effective` (on the test host: a symlink opened with the flags fails; a FIFO opened with the flags returns at once: the constants are right for this target).
  Stub: T18a's plain open. Planted: no fstat comparison → `fs_swap_refused` red. Size ≈ 30.
  files: crates/pin-toolkit/src/project_files.rs · verify: TT project_files && ZERO · check: `grep -q 'fn fs_refuses_fifo' crates/pin-toolkit/src/project_files.rs && grep -q 'fn fs_swap_refused' crates/pin-toolkit/src/project_files.rs && grep -q 'fn fs_open_flags_effective' crates/pin-toolkit/src/project_files.rs` · depends: T18a

- [x] V1d1.T19: Caps (D357; §K R7; review M2, L10). Non-run files only (run files are never read, T17): at most `MAX_READ_FILES = 1000` reads per `FsFiles` (the 1001st distinct `get` → `Some` with `Err("more than 1000 files read in one project")`), each at most `MAX_FILE_BYTES = 4 MiB` (larger → `Err("<display> is larger than 4 MiB")`), and at most `MAX_TOTAL_BYTES = 64 MiB` of non-run text per `FsFiles` (a read that would pass it → `Err("more than 64 MiB read in one project")`). Every read goes through `fn read_capped(r: impl Read, cap: u64) -> Result<String, Capped>` (`r.take(cap + 1)`), so a huge file is never loaded.
  RED: `fs_read_cap` (seam `FsFiles::with_caps(.., Caps { files: 3, bytes: 16, total: 1 << 20, listed: MAX_LISTED })`), `fs_total_cap` (seam `Caps { total: 40, .. }`: three files of 16 bytes → the third is `Err` with the total text), `read_capped_never_reads_past_cap` (`read_capped(Counting(io::repeat(b'a')), 16)` → `Err`; the counting reader has returned ≤ 17 bytes; it panics past 17 + 8192 bytes, so the planted violation fails at once instead of looping).
  Stub: no caps. Planted: size check after an unbounded `read_to_string` → `read_capped_never_reads_past_cap` red (panic "read past cap"). Size ≈ 30.
  files: crates/pin-toolkit/src/project_files.rs · verify: TT project_files && ZERO · check: `grep -q 'const MAX_READ_FILES: usize = 1000;' crates/pin-toolkit/src/project_files.rs && grep -q 'const MAX_TOTAL_BYTES: u64' crates/pin-toolkit/src/project_files.rs && grep -q 'fn read_capped_never_reads_past_cap' crates/pin-toolkit/src/project_files.rs` · depends: T18b

- [x] V1d1.T20: `glob` (V §5.3, §6.1; D357; review M1, M2, L11). The first `glob` builds the listing once with `ignore::WalkBuilder` and walk.rs's options (`git_ignore`, `git_global`, `git_exclude`, `hidden(false)`, no symlink following) plus `.ignore(false)` (ripgrep `.ignore` files are not git semantics: GitLab sees committed files) and a `filter_entry` that skips `.git` and every directory other than the root that holds a `.git` entry (nested repositories, M1); files only, relative paths with `/`, sorted. Every walked entry, directories too, counts against `MAX_LISTED = 200_000`; at the cap the walk stops and the listing is marked truncated (every `glob` then returns nothing, so the include is a no-match). Each `glob(pattern)` filters the listing with `files::include_glob(pattern)` (`None` → nothing). FsFiles repeats walk.rs's options (a shared builder is a V1d-2 candidate: RUN0 fences `walk.rs` here; outline §5).
  RED: `fs_glob_sorted_skips_gitignored`, `fs_glob_star_stays_in_dir`, `fs_glob_double_star`, `fs_glob_lists_once` (a file created after the first glob is not listed), `fs_glob_skips_nested_repo` (`sub/.git/` + `sub/x.yml` → `glob("**/*.yml")` lacks `sub/x.yml`), `fs_glob_ignores_dot_ignore` (a `.ignore` file naming `x.yml` does not hide it), `fs_glob_truncated_matches_nothing` (seam `Caps { listed: 2, .. }` on a root whose top holds two directories and no file: the cap is reached through directories).
  Stub: `vec![]`. Planted: list without `.gitignore` → `fs_glob_sorted_skips_gitignored` red; count files only → `fs_glob_truncated_matches_nothing` red. Size ≈ 40.
  files: crates/pin-toolkit/src/project_files.rs · verify: TT project_files && ZERO · check: `grep -q 'const MAX_LISTED: usize = 200_000;' crates/pin-toolkit/src/project_files.rs && grep -q 'fn fs_glob_lists_once' crates/pin-toolkit/src/project_files.rs && grep -q 'fn fs_glob_skips_nested_repo' crates/pin-toolkit/src/project_files.rs` · depends: T19

- [x] V1d1.T21: `FsFiles` passes the contract (D358). `fs_files_contract`: `files_contract(|entries| …)` writes the entries under a scratch root (with a `.git` directory; `ignored` entries via a `.gitignore`), builds `FsFiles` with the `run` entries as `ProjectFile`s (texts from the entries, as the table would hold them), and returns it. No production change expected; a contract failure is fixed here (≤ 50 lines) or reported.
  RED: the contract run against `FsFiles` with T20's planted `.gitignore` bypass → red; then green. Lane end: V_TK && LEGS && DRIFT.
  files: crates/pin-toolkit/src/project_files.rs · verify: V_TK && LEGS && DRIFT && ZERO · check: `grep -q 'fn fs_files_contract' crates/pin-toolkit/src/project_files.rs` · depends: T20

### Lane O — occurrences (`.worktrees/v1d-o`; ∥ C, S, T, M, P)

All Lane O tests are unit tests in `crates/pin-gitlab-ci/src/pipeline/occur.rs` over `MemFiles` pipelines built with `super::build` (T1's signature). The scan is not yet called by `evaluate` (T38b). Budget tests set `steps::budget` after the scopes are built (`job_scope` ticks once per global name, `vars.rs:485`; review L2).

- [x] V1d1.T22a: Job scalars (V §6.7; D363, D366 B1/B2; §F.9; review L4). `pub(super) fn scan(built: &Built, scope: &mut dyn FnMut(Option<&str>) -> Rc<Scope>, defs: &Defs, out: &mut Scan)` (`scope(None)` = the global scope, `scope(Some(job))` = that job's; Lane O tests build them with `vars::global_bindings`/`job_scope`, T38b passes `uses_of`'s scopes): for every non-hidden job, every string scalar except the target positions (those `uses::job_targets` and `entries` read), `variables:` maps (the job's; `rules[].variables` and `parallel.matrix` values follow in T22b), and `extends`. B1: the `$NAME`/`${NAME}`/`%NAME%` names of a subtree (via `vars::lex`) are listed once per subtree (memo by `Rc::as_ptr`, living per pipeline with the `Rc` kept alive) and deduped by `(name, site)` **within that list**; each job then binds every listed name in its own scope, so occurrences are per `(def, site)` (a name bound to `Def`/`Raw` → `Occurrence { def, at: scalar site, what: <job key> }`, deduped by `(def, site, what)`). B2: one tick per (job, list entry).
  RED: `occ_script_reads_tag` (what `script`), `occ_rules_if` (what `rules`), guard `occ_target_not_occurrence` (`image: app:$TAG` gives none), guard `occ_variables_not_scanned`, guard `occ_hidden_job_not_scanned`, `occ_shared_script_binds_per_job` (an anchored `script:` shared by job `a`, which reads the global `TAG`, and job `b`, which overrides `TAG` → one occurrence of each `TAG` definition at the same site), `occ_alias_fanout_linear` (`steps::budget`: an anchor tree of depth 20 aliased twice per level under `script:` stays within `budget(2_000)`; second case: an anchor defined inside a list and aliased in the same list (separate `Rc`s, V1c handoff note l.1) gives one occurrence per `(def, site)`).
  Stub: no occurrences. Planted: memo removed → `occ_alias_fanout_linear` red ("step budget exhausted"); names bound once per pipeline instead of per job → `occ_shared_script_binds_per_job` red. Size ≈ 45.
  files: crates/pin-gitlab-ci/src/pipeline/occur.rs · verify: TG occ_ && ZERO · check: `grep -q 'pub(super) fn scan(' crates/pin-gitlab-ci/src/pipeline/occur.rs && grep -q 'fn occ_alias_fanout_linear' crates/pin-gitlab-ci/src/pipeline/occur.rs && grep -q 'fn occ_shared_script_binds_per_job' crates/pin-gitlab-ci/src/pipeline/occur.rs` · depends: T4

- [x] V1d1.T22b: Conditional values and fallback definitions (V §6.7; D363, D377; review H2). (a) The values of `rules[].variables` (what `rules`), `parallel.matrix` (what `parallel`) and `services[].variables` (what `services`) are scanned as scalars in the job scope: they are no definitions in `Defs`, so VD36 (T24) never sees them (`workflow.rules[].variables` falls under the top-level `workflow` scan, T23a). (b) A name bound `Unreadable` in a scope whose `fallback` holds it (D377; T1's field) binds to the fallback definition as well: one occurrence of the fallback at the scalar's site.
  RED: `occ_rules_variables_value` (`rules: [{if: …, variables: {IMG: "app:$TAG"}}]` + `script: docker push $IMG` → occurrence of `TAG`, what `rules`), `occ_matrix_value` (what `parallel`), `occ_services_variables` (what `services`), `occ_conditional_name_reads_fallback` (the job scope is built with `job_scope` and its `fallback` set by hand to the global `TAG`, since Lane M fills it in T32a (wired check in T38b): `script: echo $TAG` with `TAG` bound `Unreadable` → occurrence of the global `TAG`).
  Stub: T22a's exclusions kept. Planted: fallback ignored → `occ_conditional_name_reads_fallback` red; `rules[].variables` skipped → `occ_rules_variables_value` red. Size ≈ 25.
  files: crates/pin-gitlab-ci/src/pipeline/occur.rs · verify: TG occ_ && ZERO · check: `grep -q 'fn occ_rules_variables_value' crates/pin-gitlab-ci/src/pipeline/occur.rs && grep -q 'fn occ_conditional_name_reads_fallback' crates/pin-gitlab-ci/src/pipeline/occur.rs` · depends: T22a

- [x] V1d1.T23a: Top-level keys in the global scope (V §6.7; D363; review L9). Every top-level key except jobs, hidden keys (`.x`), `variables`, `default`, `stages`, the legacy default keys `before_script`, `after_script`, `cache`, `image`, `services` (T23b), and the include entries' target positions and `inputs` (T23b), scanned in the global scope, what = the key (`workflow`, `include`).
  RED: `occ_workflow_rules` (also `workflow.rules[].variables` values), `occ_include_rules` (an include entry's `rules: [{if: $X}]` → occurrence of `X`, what `include`), guard `occ_hidden_top_level_not_scanned` (`.tpl: {script: [echo $TAG]}` gives none, in agreement with `occ_hidden_job_not_scanned`).
  Stub: top level skipped. Planted: hidden keys scanned → `occ_hidden_top_level_not_scanned` red. Size ≈ 20.
  files: crates/pin-gitlab-ci/src/pipeline/occur.rs · verify: TG occ_ && ZERO · check: `grep -q 'fn occ_workflow_rules' crates/pin-gitlab-ci/src/pipeline/occur.rs && grep -q 'fn occ_hidden_top_level_not_scanned' crates/pin-gitlab-ci/src/pipeline/occur.rs` · depends: T22b

- [x] V1d1.T23b: `default:`, legacy keys and include inputs in the job scopes (V §6.7; D363, D366 B1; review H1). `apply_default` copies only `image` and `services` into jobs (`structure.rs:396-437`), so the rest of `default:` (`before_script`, `after_script`, `hooks`, `cache`, `tags`, `artifacts`, …) would be scanned nowhere. The `default:` subtree (minus the positions `uses::job_targets` reads when applied to it) and the top-level legacy keys (`before_script`, `after_script`, `cache`, and the non-target scalars of `image`, `services`) are listed **once** (B1 memo) and their names bound in the scope of every non-hidden job that inherits them: `default:` keys by `inherit:default` (`value::inherit`, as `apply_default` reads it: `All`, `Nothing`, `Only(keys)`), legacy keys in every job; what = `default` or the legacy key. `include: inputs:` values (unless an image-paths target) are bound in the global scope **and** every job scope (interpolated inputs land in jobs), what `include inputs`. A job that sets the key itself is still bound: a superset, and an occurrence only blocks.
  RED: `occ_default_before_script_job_scope` (job `a` overrides `TAG`, job `b` does not; `default: before_script: [echo $TAG]` → occurrences of both `TAG` definitions, what `default`), `occ_default_inherit_false` (`inherit: {default: false}` → no occurrence from `default:` for that job), `occ_legacy_before_script_every_job`, `occ_include_inputs` (S13 shape: an input `$TAG` and a job that overrides `TAG` → occurrences of both definitions), `occ_default_listed_once` (`steps::budget`: 200 jobs inheriting one `default:` of 50 names stay within `budget(200 * 50 + 1_000)`).
  Stub: none of these scanned. Planted: `default:` bound in the global scope → `occ_default_before_script_job_scope` red; inputs bound in the global scope only → `occ_include_inputs` red. Size ≈ 35.
  files: crates/pin-gitlab-ci/src/pipeline/occur.rs · verify: TG occ_ && ZERO · check: `grep -q 'fn occ_default_before_script_job_scope' crates/pin-gitlab-ci/src/pipeline/occur.rs && grep -q 'fn occ_include_inputs' crates/pin-gitlab-ci/src/pipeline/occur.rs` · depends: T23a

- [x] V1d1.T24: Definition reads and the VD36 closure (V §5.6 VD36, S10, S18, S19, rows 52–54; D364, D366 B3/B4; §F.9; review L3). `Scan.reads: BTreeMap<DefId, BTreeSet<DefId>>` = for every scope and every binding `F` in it, the definitions bound to the names of F's value in that scope, fallbacks included (D377) (memo per `(F, scope)`, keyed by the scope's `Rc` pointer with the `Rc` kept in the memo; every step counts against `MAX_OCC_STEPS`, T26); `pub(super) fn close(uses: &[Use<Target>], scan: Scan, defs: &[Definition]) -> Vec<Occurrence>`: worklist as §F.9; emits the scalar occurrences plus, for every `F` that is env-only or other-read, one occurrence of each `D ∈ reads(F)` at F's site with `$F` / `$F, read only through the environment`; each definition processed once.
  RED: `vd36_part_of_reference` (S10: `IMG: "$REG/app:$TAG"`, `image: $IMG` → no occurrence of `TAG`/`REG`), `vd36_push_args` (S18: occurrence of `TAG` at `PUSH_ARGS`'s site, what `$PUSH_ARGS`), `vd36_env_only` (S19: what `$TC_IMAGE, read only through the environment`), `vd36_transitive` (`A` reads `B` reads `C`, `A` read by `script` → occurrences of `B` (`$A`) and `C` (`$B`)), `vd36_job_override_reads` (a global `F` read in a job that overrides `TAG` reads that job's `TAG`), `vd36_closure_linear` (`steps::budget`: a chain of 64 definitions and a fan of 1000 readers stays within `budget(10_000)`).
  Stub: `close` returns the scalar occurrences only. Planted: worklist without the processed set → `vd36_closure_linear` red. Size ≈ 50.
  files: crates/pin-gitlab-ci/src/pipeline/occur.rs · verify: TG vd36_ && ZERO · check: `grep -q 'pub(super) fn close(' crates/pin-gitlab-ci/src/pipeline/occur.rs && grep -q 'fn vd36_closure_linear' crates/pin-gitlab-ci/src/pipeline/occur.rs` · depends: T23b

- [x] V1d1.T25: Forwarding occurrences (V §6.3 VD19, VD52, row 44; D365; review L3). `pub(super) fn forwarding(built, scope, defs, child: &dyn Fn(&Map, &Scope) -> Child, out: &mut Scan)`: every job with `trigger:` and forwarding on (`trigger:forward:yaml_variables` not `false`) → one occurrence per forwarded name (its global and job bindings after `inherit`), at the site of `trigger`'s first string scalar, what from an injected `child: &dyn Fn(&Map, &Scope) -> Child` (§F.9): `forwarded to child pipeline <rel>`, `forwarded to child pipeline <path>, which cannot be read (<cause>)`, or `forwarded to downstream <project> (not followed in this version)`. One tick per (trigger job, forwarded name), counted against `MAX_OCC_STEPS`.
  RED: `fwd_child_texts` (stub `child` closure: readable child), `fwd_unreadable_child_text`, `fwd_downstream_text`, guard `fwd_off_no_occurrence` (`forward: {yaml_variables: false}`), `fwd_inherit_false` (`inherit: {variables: false}` forwards job variables only).
  Stub: no forwarding. Planted: `forward:yaml_variables: false` ignored → `fwd_off_no_occurrence` red. Size ≈ 40.
  files: crates/pin-gitlab-ci/src/pipeline/occur.rs · verify: TG fwd_ && ZERO · check: `grep -q 'fn fwd_downstream_text' crates/pin-gitlab-ci/src/pipeline/occur.rs` · depends: T24

- [x] V1d1.T26: Scan cap and fail-safe (D366 B2; §K R7). `MAX_OCC_STEPS = 2_000_000` steps per project (scalar lists B1/B2, `reads` B3, forwarding); on reaching it the scan stops and `close` emits one occurrence of **every** definition of the pipelines scanned, what `the occurrence scan stopped at its limit`, so no definition is written (safe side).
  RED: `occ_cap_blocks_every_definition` (seam `scan_with_cap(.., 10)`), `occ_cap_counts_reads` (seam cap 10; a pipeline with no scalar reads but 20 definitions reading each other reaches the cap through B3), `occ_jobs_times_lists_linear` (`steps::budget`: 200 jobs sharing one anchored `script:` list of 50 names stay within `budget(200 * 50 + 1_000)`).
  Stub: cap ignored. Planted: fail-safe emits nothing → `occ_cap_blocks_every_definition` red; B3 not counted → `occ_cap_counts_reads` red. Size ≈ 20. Lane end: V_GL && DRIFT.
  files: crates/pin-gitlab-ci/src/pipeline/occur.rs · verify: V_GL && DRIFT && ZERO · check: `grep -q 'const MAX_OCC_STEPS: usize = 2_000_000;' crates/pin-gitlab-ci/src/pipeline/occur.rs && grep -q 'fn occ_cap_blocks_every_definition' crates/pin-gitlab-ci/src/pipeline/occur.rs` · depends: T25

### Lane M — model residuals (`.worktrees/v1d-m`; ∥ C, S, T, O, P)

Tests: pipeline unit in `crates/pin-gitlab-ci/tests/pipeline.rs` unless named otherwise.

- [x] V1d1.T27: One kind spelling (L9, final L4 (b); D369). `uses.rs` `job_targets` returns `IMAGE`/`SERVICE` (`use crate::{IMAGE, SERVICE};`, values `"image"`/`"service"`) instead of `"IMAGE"`/`"SERVICE"`. Changes the three `uses.rs` unit expectations at l.87, l.90, l.99–101 (`"IMAGE"` → `IMAGE`, `"SERVICE"` → `SERVICE`), named by L9.
  RED: `job_kinds_are_consts` (pipeline unit: every use's `kind` ∈ `KINDS` ids). Planted: `"IMAGE"` back → red. Size ≈ 2.
  files: crates/pin-gitlab-ci/src/pipeline/uses.rs, crates/pin-gitlab-ci/tests/pipeline.rs · verify: TG kinds && TG uses:: && ZERO · check: `grep -q 'out.push((IMAGE, s));' crates/pin-gitlab-ci/src/pipeline/uses.rs && grep -q 'fn job_kinds_are_consts' crates/pin-gitlab-ci/tests/pipeline.rs` · depends: T4

- [x] V1d1.T28: `tail_check` after the loop (T28 L3; D368; D330 amended). `uses_of` and `entry_uses_of` settle with `finish` only; `evaluate` applies `tail_check` to every `Ok` use once, after the loop, with the final `Defs`.
  RED: `tail_check_root_order_independent`: the row-42 shape with a definition that is **not verbatim** (review L5: with a verbatim definition `tail_check` returns `Ok` in both orders and the test is green at RED): `vars.yml` holds `X: "a\u0031"` (double-quoted with an escape); `a.yml` includes it plainly, `b.yml` under `rules:` (conditionally, which freezes `X`), both with `image: $X`; evaluated with both root orders (file names chosen so the order flips) → equal outcomes for every use (both `Ok`, the tail definition frozen; T10 marks it in the pass). Before the fix the order in which `a.yml` comes first gives `edit site has escapes` for its use. Planted: `tail_check` in `settle` again → red. Size ≈ 15.
  files: crates/pin-gitlab-ci/src/pipeline/mod.rs, crates/pin-gitlab-ci/tests/pipeline.rs · verify: TG tail_check && TG pipeline && ZERO · check: `grep -q 'fn tail_check_root_order_independent' crates/pin-gitlab-ci/tests/pipeline.rs` · depends: T27

- [x] V1d1.T29a: Pipelines without run files (D367). A pipeline none of whose files is a run file is still built (children, forwarded names, orphan files) but contributes no uses (and, from T38b, no occurrences). Changes `vd3_main_not_run` (`tests/pipeline.rs:648-659`; review M8): a non-run `.gitlab-ci.yml` gave its job a use, under D367 it gives none. Rewritten so that the context `.gitlab-ci.yml` (`variables: {X: a:1}`, `include: ci/build.yml`) includes a run file `ci/build.yml` holding `build: {image: $X}`: VD3's point (a non-run main file is still a root, and its variables reach the run file's job) survives; the expectation becomes `ci/build.yml:2 job build image: ok a:1 @ .gitlab-ci.yml:2` (line per the fixture).
  RED: `no_run_file_pipeline_has_no_uses` (two primary roots, run files = one of them), guard `run_file_in_include_counts` (a root that is not a run file but includes one keeps its uses). Planted: test on the root file only → `run_file_in_include_counts` red. Size ≈ 10.
  files: crates/pin-gitlab-ci/src/pipeline/mod.rs, crates/pin-gitlab-ci/tests/pipeline.rs · verify: TG run_file && TG vd3_ && ZERO · check: `grep -q 'fn no_run_file_pipeline_has_no_uses' crates/pin-gitlab-ci/tests/pipeline.rs` · depends: T28

- [x] V1d1.T29b: Orphan files (VD61, S51; D375; review M4). `evaluate` sets `out.project.orphans` = the files of Orphan pipelines (`Built.models` ids) minus the files of every Main, Child and Cycle pipeline: a file an orphan root includes is listed (`templates/vars.yml` included by orphan `templates/go.yml`), a file shared with another pipeline is not.
  RED: `orphans_include_their_includes`, `orphans_exclude_files_shared_with_main` (`.gitlab-ci.yml` and an orphan both include `common.yml` → `common.yml` not listed), guard `orphans_empty_without_orphan_roots`. Stub: the orphan root files only. Planted: the same stub → `orphans_include_their_includes` red. Size ≈ 12.
  files: crates/pin-gitlab-ci/src/pipeline/mod.rs, crates/pin-gitlab-ci/tests/pipeline.rs · verify: TG orphans_ && ZERO · check: `grep -q 'fn orphans_include_their_includes' crates/pin-gitlab-ci/tests/pipeline.rs` · depends: T29a

- [x] V1d1.T30: No-match include strictness, model half (owner round 9; D348; §F.10; review L6). `include.rs` `pub enum NoMatch { Strict, GitLab }` (`Default` = `Strict`; the variant `GitLab` carries `#[cfg_attr(not(test), allow(dead_code))] // build-up: V1d-2`, since only tests construct it until V1d-2's key); `Inputs.no_match` (`Inputs::new` sets `Strict`, D294); `merge_pipeline` takes `no_match` and handles `Err(Cause::NoMatch)` once, at `match found` (`merge.rs:105`): with `GitLab` the include adds nothing and no `Unfollowable`; with `Strict`, today's `no file matches` (D300). One place covers plain globs (`IncTarget::Local` → `local_targets`, `merge.rs:96`) and the D335 map-form `$` glob (`merge.rs:101`). `roots.rs` is not changed (`edges` already uses `unwrap_or_default`).
  RED: `no_match_gitlab_includes_nothing` (`include: 'ci/*.yml'` with no match: pipeline complete, its uses `Ok`), guard `no_match_strict_default` (row text unchanged), `no_match_gitlab_exact_local_still_fails` (a missing exact `local:` file stays an error in both modes). Planted: `GitLab` mode also drops a missing exact local file → `no_match_gitlab_exact_local_still_fails` red. Size ≈ 20.
  files: crates/pin-gitlab-ci/src/pipeline/{include.rs, merge.rs, mod.rs}, crates/pin-gitlab-ci/tests/pipeline.rs · verify: TG no_match && ZERO · check: `grep -q 'pub enum NoMatch' crates/pin-gitlab-ci/src/pipeline/include.rs && grep -q 'pub no_match: NoMatch,' crates/pin-gitlab-ci/src/pipeline/mod.rs` · depends: T29b

- [x] V1d1.T31: Typed plain `ref:` (final N5; D370). An entry use whose `ref:` is a plain scalar that Psych types (`vars::typed` → `pub(crate)`) to a text other than the written one → `Err(Failed)` with the policy reason `the ref <written> is read by GitLab as <typed>; quote it`.
  RED: `typed_ref_skipped` (`ref: 1.20` beside `project: $P` → the text with `1.2`), guard `quoted_ref_ok` (`ref: "1.20"`), guard `plain_ref_string_ok` (`ref: v1.2`). Planted: compare after trimming zeros → `typed_ref_skipped` red. Size ≈ 15.
  files: crates/pin-gitlab-ci/src/{vars.rs, pipeline/mod.rs, pipeline/entries.rs}, crates/pin-gitlab-ci/tests/pipeline.rs · verify: TG typed_ref && ZERO · check: `grep -q 'fn typed_ref_skipped' crates/pin-gitlab-ci/tests/pipeline.rs` · depends: T30

- [x] V1d1.T32a: Conditional bindings keep the shadowed definition (VD17 × VD37; D377; review H2). One overlay helper in `vars.rs` applies `rules:variables` and `parallel:matrix` (job scope, `vars.rs:506-511`) and `workflow:rules:variables` (globals): when an `Unreadable` binding replaces a `Def`/`Raw` one, the replaced `DefId` goes to `fallback` (`Unreadable` over `Unreadable` keeps the existing fallback; a `Def`/`Raw` binding of the name removes it); `job_scope` starts from the inherited part of `global.fallback` (as `inherit:variables` filters `vars`). `expand`'s `Unreadable` arm (`vars.rs:719`) also inserts the scope's fallback for the name into `st.read`, so `Failed.defs` holds it (VD37) and rule 2b (T14) blocks the shadowed definition.
  RED: `conditional_use_blocks_fallback_def` (job A `rules: [{if: $X, variables: {TAG: "2"}}]`, `image: worker:$TAG`; job B `image: app:$TAG`; global `TAG: "1"` → A's use is `Err` and its `Failed.defs` holds the global `TAG`), `matrix_use_blocks_fallback_def`, `workflow_rules_fallback` (a `workflow:rules:variables` name over a top-level definition), guard `rules_without_shadow_no_fallback` (a rules name with nothing below → `Failed.defs` without it, as today). Stub: fallback never filled. Planted: drop the fallback in `expand` → `conditional_use_blocks_fallback_def` red. Size ≈ 20.
  files: crates/pin-gitlab-ci/src/vars.rs, crates/pin-gitlab-ci/tests/pipeline.rs · verify: TG fallback && TG vars:: && ZERO · check: `grep -q 'fn conditional_use_blocks_fallback_def' crates/pin-gitlab-ci/tests/pipeline.rs` · depends: T31

- [x] V1d1.T32b: Forwarded names in child pipelines (VD19, row 44 child side, V1b M4; D365; review M8, L3). The L9 pre-loop also builds `forwarded: BTreeMap<String, BTreeSet<String>>` (child rel → union of names forwarded by every trigger job reaching it, with `forward`/`inherit` as T25); a `Child` pipeline binds each forwarded name to `Binding::Unreadable(policy("$X is forwarded from the parent pipeline (not modelled)"))` above its own variables in the global scope and every job scope, through T32a's overlay (the child's own definition becomes the fallback, D377). One tick per (job, forwarded name) (`#[cfg(test)] steps::tick()`). Changes `trigger_cycle_still_evaluated` (`tests/pipeline.rs:611-620`), case `own`: `a.yml` triggers itself and forwards its top-level `X`, so its `build: image: $X` becomes the skip `$X is forwarded from the parent pipeline (not modelled)` (D365); case `mutual` is unchanged (`b.yml` forwards nothing; the `X` that `a.yml` forwards is not read by `b.yml`).
  RED: `row44_child_use_forwarded` (child `image: app:$TAG`, child also defines `TAG` → `Err` with the text, `Failed.defs` holds the child's `TAG`), `row44_union_of_triggers` (two parents forward different names), guard `row44_not_forwarded_ok` (a child name the parent does not forward composes as before), `forwarded_off` (`forward: {yaml_variables: false}` → no forwarded names). Planted: bindings inserted below the job's variables → `row44_child_use_forwarded` red. Size ≈ 40.
  files: crates/pin-gitlab-ci/src/pipeline/mod.rs, crates/pin-gitlab-ci/src/vars.rs, crates/pin-gitlab-ci/tests/pipeline.rs · verify: TG row44 && TG forwarded && TG trigger_cycle && ZERO · check: `grep -q 'fn row44_child_use_forwarded' crates/pin-gitlab-ci/tests/pipeline.rs` · depends: T32a

- [x] V1d1.T33a: `trigger_child` (final L3, L4; D371; review L7). `fn trigger_child(job: &Map, scope: &Scope, defs: &Defs, computed: &Computed, files: &dyn ProjectFiles) -> Child` in `pipeline/mod.rs`, **private** (visible to `pipeline` and its child `occur`, exactly as `Child`; a `pub(super)` fn in `mod.rs` would be crate-wide and still trip `private_interfaces` under `-D warnings`): the path of `trigger: include:` composed in the trigger job's scope; `Ok` literal → normalized rel → `Child::Read(rel)` when the file exists, else `Child::Unread { path, cause }`; a failed composition → `Child::Unread { path, cause: <reason> }`; `project:` → `Child::Downstream(project)`. Build-up `V1d1.T33b`.
  RED (unit, `pipeline/mod.rs` tests): `trigger_child_composed` (`include: child-$ENV.yml`, `ENV: prod` → `Read("child-prod.yml")`), `trigger_child_runtime_unread` (`$CI_COMMIT_REF_NAME` → `Unread` with the run-time cause), `l4_trigger_path_missing_unread`, `l4_trigger_path_rejected_unread` (`../x.yml`), `trigger_child_downstream`. Stub: `Child::Read(<written path>)`. Planted: literal path kept → `trigger_child_composed` red. Size ≈ 30.
  files: crates/pin-gitlab-ci/src/pipeline/{mod.rs, structure.rs} · verify: TG trigger_child && TG l4_ && ZERO · check: `grep -q 'fn trigger_child(' crates/pin-gitlab-ci/src/pipeline/mod.rs && grep -q 'fn trigger_child_composed' crates/pin-gitlab-ci/src/pipeline/mod.rs` · depends: T32b

- [x] V1d1.T33b: Children from composed trigger paths (final L3; D371; review M7, L3). `child_rels` composes each trigger job's path with `trigger_child` in that job's scope, built with a **throwaway** `Defs` (D309's id order stays that of `uses_of`), and keeps the `Child::Read` rels; both call sites (the L9 pre-loop and the main loop) use it. `roots.rs` is not changed: trigger edges are not in G (V §6.1, D303), so a triggered run file stays a primary root until the L9 pre-loop marks it triggered. One tick per trigger job scope built.
  RED: `l3_trigger_path_composed` (`include: child-$ENV.yml`, `ENV: prod`; `child-prod.yml` is a run file that sorts before the parent → a Child), `l3_trigger_path_runtime_unread` (`$CI_COMMIT_REF_NAME` → no child; a run file `child-$ENV.yml` on disk stays an Orphan, row 47); guards `child_of_orphan_is_child`, `trigger_cycle_still_evaluated` (roots unchanged). Planted: composition in the main loop only → `l3_trigger_path_composed` red (the pre-loop misses the child, which is evaluated first as an Orphan). Size ≈ 25.
  files: crates/pin-gitlab-ci/src/pipeline/mod.rs, crates/pin-gitlab-ci/tests/pipeline.rs · verify: TG l3_ && TG pipeline && ZERO · check: `grep -q 'fn l3_trigger_path_composed' crates/pin-gitlab-ci/tests/pipeline.rs` · depends: T33a

- [x] V1d1.T34: `extends` on keyword maps and non-name entries (V1b checkpoint N; D372; review L15). Checked at plan time against GitLab `master` (§C.1): `extendable.rb` visits every top-level key; `extendable/entry.rb` `extend!` merges the bases and keeps the `extends` key (`@context[key] = merged.deep_merge!(value)`); `entry/variables.rb` accepts any key, while `entry/root.rb`, `default.rb`, `workflow.rb` (and the image/cache entries) validate `allowed_keys`, which reject `extends`. So `extend_all` extends `variables:` like a job (the merged map keeps `extends`, as GitLab's does: a variable named `extends`); any other keyword map with `extends` is the pipeline error `<key>: extends is not allowed in this keyword` (safe side); `bases` turns a list entry that is not a non-empty string scalar into the pipeline error `extends: entry <n> is not a job name` (n 1-based; GitLab: `''` is an unknown key). The implementer re-reads these four files and records the commit of `master` read in the commit body.
  RED: `n_variables_extends_merged` (`.vars: {A: "1"}`, `variables: {extends: .vars, B: "2"}` → `$A` composes), `n_default_extends_error` (`default: {extends: .d}` → pipeline error text), `n_extends_null_entry_error` (`extends: [.a, null]` → pipeline error text), guard `n_extends_string_ok`. Planted: KEYWORDS skip back → `n_variables_extends_merged` red. Size ≈ 20. Lane end: V_GL && DRIFT.
  files: crates/pin-gitlab-ci/src/pipeline/structure.rs, crates/pin-gitlab-ci/tests/pipeline.rs · verify: V_GL && DRIFT && ZERO · check: `grep -q 'fn n_extends_null_entry_error' crates/pin-gitlab-ci/tests/pipeline.rs && grep -q 'fn n_default_extends_error' crates/pin-gitlab-ci/tests/pipeline.rs` · depends: T33b

### Lane P — plugin glue: facts, parse (`.worktrees/v1d-p`; ∥ C, S, T, O, M)

- [x] V1d1.T35: `ProjectEnv` → `Facts`, `Inputs` (D319, D334, D339; D350; §F.11). `project.rs`: `pub(crate) fn facts_of(env: &ProjectEnv) -> Facts` (field by field; `gitlab_hosts` in config order), `pub(crate) fn inputs_of(env: &ProjectEnv, sel: &Selection) -> Inputs` (`Inputs::new(predefined::computed(&facts_of(env)))` with `image_paths = sel.image_paths.clone()`).
  RED (unit, `project.rs`): `facts_field_by_field`, `facts_hosts_keep_order` (D339), `inputs_take_image_paths` (D334), `inputs_registry_image` (`env.registry_image = Some(Ok(p))` → `computed` has `CI_REGISTRY_IMAGE = p`). Stub: `Facts::default()`-like values. Planted: hosts sorted → `facts_hosts_keep_order` red. Size ≈ 25.
  files: crates/pin-gitlab-ci/src/project.rs · verify: TG project:: && ZERO · check: `grep -q 'pub(crate) fn facts_of(env: &ProjectEnv) -> Facts' crates/pin-gitlab-ci/src/project.rs` · depends: T4

- [x] V1d1.T36a: `parse_use` (V §5.3, VD63; D351; §F.11; review L8). `pub enum Parsed { Image(ImageRef), Component(ComponentParts), Include { host, project, reference } }`; `GitlabCi`: `type Parsed = project::Parsed;` and `parse_use`: images `ImageRef::parse` with the per-file parse-failure text; components discover's `parse_component_ref` (`discover.rs:464`, made `pub(crate)`), host from the text; includes: the composed value split at the `Part::Computed { name: "@" }` that `compose_pair` inserts between project and ref (`vars.rs:572-580`), never at a textual `@` (a valid git ref may contain `@`), host = `env.gitlab_primary`.
  RED (unit, `project.rs`): `parse_image_ok`, `parse_image_err_text` (equals the per-file text for the same value), `parse_component_host_from_text`, `parse_include_host_is_primary` (VD63), `parse_include_ref_with_at` (`project: $P`, `ref: v1@x` → reference `v1@x`). Stub: `Err(NO_POLICY)`. Planted: include host from `env.gitlab_hosts[0]` → `parse_include_host_is_primary` red; split at the last textual `@` → `parse_include_ref_with_at` red. Size ≈ 35.
  files: crates/pin-gitlab-ci/src/{project.rs, lib.rs, discover.rs} · verify: TG project:: && ZERO · check: `grep -q 'pub enum Parsed' crates/pin-gitlab-ci/src/project.rs && grep -q 'type Parsed = project::Parsed;' crates/pin-gitlab-ci/src/lib.rs && grep -q 'fn parse_include_ref_with_at' crates/pin-gitlab-ci/src/project.rs` · depends: T35

- [x] V1d1.T36b: `location`, `artifact` (V §5.3, VD63; D352). `location` = `Location::image` / `Location::project(host, project)`; `artifact` = images `host/api_repo:tag@digest` (absent parts empty), components `host/project/name@version`, includes `host/project@ref`.
  RED (unit, `project.rs`): `artifact_docker_hub_equal` (`alpine:3.20` = `docker.io/library/alpine:3.20`), `artifact_include_text`, `location_host_equals_request_host` (property over a list of uses: `location(p).host` = the host `artifact` names). Stub: `None`. Planted: images' `artifact` from the written text → `artifact_docker_hub_equal` red. Size ≈ 20. Lane end: V_GL && DRIFT.
  files: crates/pin-gitlab-ci/src/{project.rs, lib.rs} · verify: V_GL && DRIFT && ZERO · check: `grep -q 'fn artifact_docker_hub_equal' crates/pin-gitlab-ci/src/project.rs` · depends: T36a

**Join 1** (orchestrator): merge lanes C, S, T, O, M, P into `v1d` (conflicts are a plan bug: §B.3), GATE and DRIFT on `v1d`, remove the six lane worktrees and branches.

### Serial — checkpoint, wiring of the model, acceptance at model level (on `v1d`)

- [x] V1d1.T37: CHECKPOINT (review card, Sonnet high or Opus, read-only). Reads `git diff e0fcb09..HEAD` after Join 1. Focus: (a) the share rules against V §5.6 text by text; (b) every walk bound of §K R7 and its budget test; (c) occurrences vs §6.7 (what is scanned, what is not, incl. `default:`, legacy keys, inputs and conditional values, review H1/H2); (d) zero drift (RUN0 fence intact, no snapshot change); (e) `FsFiles` against the contract and D357, with the security items of T43's FsFiles scope (single reader of run files, `.git`/nested repositories, the open race, the caps; review H3, M1, M2) — FsFiles does not change after Lane T, so T43 may take this part as read. Output `.superpowers/sdd/2026-11-26-v1d/checkpoint-review.md`; fixes as `V1d1.T37 fix: <ids>` commits (each ≤ 50 lines, RED first) or §L entries; then `git commit --allow-empty` with the verdict.
  files: none (review) · verify: — · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-26-v1d/checkpoint-review.md` · depends: Join 1

- [x] V1d1.T38a: `uses_of` keeps its scopes (refactor; review L14). `uses_of` returns `Scopes { global: Rc<Scope>, jobs: BTreeMap<String, Rc<Scope>> }`: its memo (`mod.rs:282`, today `BTreeMap<String, Scope>`) holds `Rc<Scope>`, and the global scope is built once as a `Scope` from `Globals` (vars, failed, fallback). `evaluate` keeps the value per pipeline (dropped with `Built`). No behaviour change.
  Evidence (refactor): before/after `TG pipeline` and `TG vars::` test counts and outputs equal; DRIFT and ZERO green. Size ≈ 20.
  files: crates/pin-gitlab-ci/src/pipeline/mod.rs · verify: TG pipeline && V_GL && DRIFT && ZERO · check: `grep -q 'struct Scopes' crates/pin-gitlab-ci/src/pipeline/mod.rs` · depends: T37

- [x] V1d1.T38b: Wire occurrences into `evaluate` (§6.7, D363–D367, D377, L4). `evaluate` runs `occur::scan` and `occur::forwarding` per pipeline with run files (T29a), with T38a's scopes and `child` = a closure over `trigger_child` (T33a, the real `Defs`), then `occur::close` once after the loop; `Evaluated.project.occurrences` is filled. The fail-safe (T26) covers the whole project. As built (Lane O dev. 1, 3; T37 N4): `scan` takes `explicit` = the sites of `project.uses` whose `explicit` is true (collected per pipeline after `uses_of`, kept for the project); the cap seam is `Scan::with_cap`; `occur::forwarding` takes no `Defs`. Two existing budgets grow by the new scan's work (D366 B2; intent kept): `entry_uses_merge_fanout_linear` `k + 100` → `3 * k + 100`, `jobs_share_rules_linear` `20 * (j + k + m) + j * m` → `22 * (j + k + m) + j * (m + k)`; both are linear in the fixture size.
  RED (pipeline unit, `tests/pipeline.rs`): `row17_occurrence_at_push` (Ex1), `row44_parent_occurrence` (what `forwarded to child pipeline child.yml`), `l4_parent_occurrence_names_cause`, `occurrences_only_from_run_pipelines`, `conditional_reads_fallback_wired` (D377 end to end: job A `rules:variables` sets `TAG`, `script: echo $TAG`; global `TAG` → an occurrence of the global `TAG`), `vd36_across_pipelines` (`F` in a shared include, read by a target use in pipeline A and by nothing in pipeline B → no env-only occurrence); budget (`pipeline/mod.rs` tests, since `steps` is test-only in src; review L2, L3): `evaluate_occurrence_budget` (`steps::budget` over a 30-level alias tree used by 100 jobs, plus 20 trigger jobs forwarding 50 names to one child pipeline of 20 jobs). Planted: `close` per pipeline instead of once → `vd36_across_pipelines` red. Size ≈ 35.
  files: crates/pin-gitlab-ci/src/pipeline/mod.rs, crates/pin-gitlab-ci/tests/pipeline.rs · verify: TG row17 && TG row44 && TG l4_ && TG occurrence && TG fallback && ZERO · check: `grep -q 'occur::close(' crates/pin-gitlab-ci/src/pipeline/mod.rs && grep -q 'fn row44_parent_occurrence' crates/pin-gitlab-ci/tests/pipeline.rs && grep -q 'fn evaluate_occurrence_budget' crates/pin-gitlab-ci/src/pipeline/mod.rs` · depends: T38a

- [x] V1d1.T39a: Claim join, pure (V §5.4 step 2, D308 P-claim; D373; §F.12). `project.rs` `pub(crate) fn join(p: Project<Target>, targets: &BTreeMap<FileId, Vec<PinTarget>>) -> Project<PinTarget>`: each use joins the per-file target with the same `(file, start)` and kind; `claimed` = the joined `(FileId, start)`; a use without a joined target carries `PinTarget::Unsupported { reason: "internal: no file target at the use site", .. }` and becomes `Err(Failed { reason: that text (class Error), defs: its defs, as_seen: None })`.
  RED (unit, `project.rs`): `join_by_site`, `join_two_targets_one_line` (flow sequence `services: [a:$X, b:$Y]`), `join_kind_must_match`, `join_without_target_fails_internal` (its `Failed.defs` keep the use's definitions, VD37), `join_in_list_anchor_claims_once` (V1c handoff: two uses at one site join one target; `claimed` has it once). Stub: every use unjoined. Planted: join by line only → `join_two_targets_one_line` red. Size ≈ 40.
  files: crates/pin-gitlab-ci/src/project.rs · verify: TG project:: && ZERO · check: `grep -q 'pub(crate) fn join(' crates/pin-gitlab-ci/src/project.rs && grep -q 'fn join_two_targets_one_line' crates/pin-gitlab-ci/src/project.rs` · depends: T38b

- [x] V1d1.T39b: `GitlabCi::project` (V §5.3, §5.4 step 2; D373, D375; §F.12; review M5, M10). `project.rs` `pub(crate) fn project(files, env, sel) -> Project<PinTarget>`: `evaluate(files, &inputs_of(env, sel))`; per file of a use, `discover_with(text, &sel.image_paths)` once (memo by `FileId`; the text through `files.file(id)`, T4); `join`; `orphans` as `evaluate` sets them (T29b). `Plugin::project` returns `Some(..)`; selection kinds are applied by the pass (V1d-2), not here.
  RED (`crates/pin-gitlab-ci/tests/project_model.rs`, new): `project_is_some`, `orphans_passed_through`, property `every_dollar_target_claimed`: inputs = every fixture **file** of `crates/pin-gitlab-ci/tests/fixtures` (21 files, no directories; each its own run file in `MemFiles`, as `claim_inputs` reads them, `tests/pipeline.rs:1452`) with `sel.image_paths` empty, plus the inline input of `claim_matches_image_paths` (`tests/pipeline.rs:1516`) with `sel.image_paths` = that test's `extra`; the targets are selected as the existing claim tests select them: `Image`, `Unsupported` and `Component` when `value(t)` holds `$`; `IncludeRef` when `value` or `project` holds `$`; `HelmOci` never (templated charts stay per-file, `helm_oci.rs:27-51`); `%NAME%`-only targets never (per-file); ∀ selected `t` in a file reached by an evaluated pipeline: `(file(t), start(t)) ∈ claimed`. Guard `no_claim_without_dollar`: every key of `claimed` is the key of a selected target (literal targets are never claimed, D376; an `IncludeRef` with `$` only in `project` is selected, so its claim is no violation). Planted: `discover` instead of `discover_with(.., image_paths)` → `every_dollar_target_claimed` red on the image-paths inline input. Size ≈ 30.
  files: crates/pin-gitlab-ci/src/{project.rs, lib.rs}, crates/pin-gitlab-ci/tests/project_model.rs · verify: TG project_model && TG project:: && ZERO · check: `grep -q 'fn every_dollar_target_claimed' crates/pin-gitlab-ci/tests/project_model.rs && grep -q 'fn project(' crates/pin-gitlab-ci/src/lib.rs` · depends: T39a

- [x] V1d1.T40: Duplicate keys in an include entry (final N6; D374). When an entry mapping holds a duplicate `project`, `ref` or `component` key, the model's use (last key, D299) and discover's target (first key) differ: `project()` claims every per-file target inside the entry's lines and fails the use with the policy text `the include entry has duplicate keys`.
  RED: `n6_duplicate_ref_claimed_and_skipped`, guard `n6_single_keys_join`. Planted: claim only the target at the use's line → `n6_duplicate_ref_claimed_and_skipped` red. Size ≈ 25.
  files: crates/pin-gitlab-ci/src/{project.rs, pipeline/entries.rs}, crates/pin-gitlab-ci/tests/project_model.rs · verify: TG n6_ && ZERO · check: `grep -q 'fn n6_duplicate_ref_claimed_and_skipped' crates/pin-gitlab-ci/tests/project_model.rs` · depends: T39b

- [x] V1d1.T41: Model acceptance, groups (S1, S3, S7, S10, S12, row 19). `project_model.rs` helper `outcomes(files, env) -> Vec<(String, Vec<String>)>` (§G.2): `project()` → `Seen` per use from `parse_use` + `artifact` (no policy: `off`/`dropped` `None`) → `share::groups` → `share::check` → `(edit site "f:l", reason texts)`.
  RED: `s1_one_group_two_sites`, `s3_variable_part_at_tag`, `s7_job_override_two_groups`, `s10_img_part_of_reference` (group at `TAG`, no outcome), `s12_context_definition` (exact text), `row19_five_uses_one_group`. No production change expected (a failure is a bug in T9–T39b: fixed here ≤ 50 lines, or reported). Planted: T24's VD36 rule inverted → `s10_img_part_of_reference` red.
  files: crates/pin-gitlab-ci/tests/project_model.rs · verify: TG project_model && ZERO · check: `grep -q 'fn s10_img_part_of_reference' crates/pin-gitlab-ci/tests/project_model.rs` · depends: T40

- [x] V1d1.T42: Model acceptance, sharing (S4, S5, S18, S19, S20, S25, rows 35b, 44, 65). Same helper; row 65 sets `off` on the service use (`pin.rules[0] in repo`).
  RED: `s4_conflict_text`, `s5_also_used_script`, `s18_push_args`, `s19_env_only`, `s20_cannot_be_resolved`, `s25_conflict_before_context`, `row35b_per_job`, `row44_both_sides` (parent `TAG`: `$TAG is also used at .gitlab-ci.yml:<l> (forwarded to child pipeline child.yml)`; child use: `$TAG is forwarded from the parent pipeline (not modelled)`), `row65_mixed_off`. Planted: forwarding occurrences removed → `row44_both_sides` red.
  files: crates/pin-gitlab-ci/tests/project_model.rs · verify: TG project_model && V_GL && DRIFT && ZERO · check: `grep -q 'fn row44_both_sides' crates/pin-gitlab-ci/tests/project_model.rs && grep -q 'fn s19_env_only' crates/pin-gitlab-ci/tests/project_model.rs` · depends: T41

- [x] V1d1.T43: SECURITY REVIEW (review card, Opus read-only: `model: "anthropic/claude-opus-5-5"`). Scope: `crates/pin-toolkit/src/project_files.rs` (read confinement: `..`, absolute, symlinks, `.git` and nested repositories (review M1), the open race: `O_NOFOLLOW | O_NONBLOCK` with the per-target constants and the `(dev, ino)` fstat check (M2), FIFO/device, size, count and total-bytes caps, the listing cap over every walked entry, `.gitignore`/`.ignore` handling, the single reader of run files: FsFiles never reads one, and one physical file has one `FileId` (H3); T37 (e) may already have covered this part), the fallback rule (D377: no conditional binding hides a definition a job may read), the occurrence scan and VD36 closure bounds (hostile YAML: alias bombs, merge-key fan-out, 10k jobs, deep definition chains; T37 N6: `vars::job_scope` clones every global binding per job, O(jobs × globals) memory with no cap), the claim invariant (no `$` per-file target left unclaimed in an evaluated pipeline → no double edit in V1d-2), and the parse texts (no value from a file reaches a reason unescaped beyond today's per-file texts). Output `.superpowers/sdd/2026-11-26-v1d/security-review.md`; high findings are fixed as `V1d1.T43 fix: <ids>` (RED first) before T44; others go to §L. Commit `--allow-empty` with the verdict.
  files: none (review) · verify: — · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-26-v1d/security-review.md` · depends: T42

### Join — acceptance, final review, close-out (on `v1d`)

- [x] V1d1.T44: ACCEPTANCE SWEEP. `B=e0fcb09` = `main` (no rebase; Invariants). Runs GATE, NIX, BUILDS, LEGS, ZERO, DRIFT twice (D289 multiset holds trivially: nothing wired); re-plants every §E violation one at a time and records the red; lists the `build-up:` markers (none `V1d1.`; the `V1d-2`/`V1d-3` ones with the item they guard). Output `.superpowers/sdd/2026-11-26-v1d/acceptance.md`; `git commit --allow-empty` with the gate table.
  files: none · verify: GATE && NIX && BUILDS && LEGS && ZERO && DRIFT · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-26-v1d/acceptance.md && ! grep -rq 'build-up: V1d1\.' crates` · depends: T43

- [x] V1d1.T45: FINAL REVIEW (review card, Opus read-only: `model: "anthropic/claude-opus-5-5"`). Reads the whole diff `e0fcb09..HEAD`, this plan, the outline, and the three review files. Output `.superpowers/sdd/2026-11-26-v1d/final-review.md`; fixes as `V1d1.T45 fix: <ids>` (RED first), the rest to §L and the outline.
  files: none (review) · verify: — · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-26-v1d/final-review.md` · depends: T44

- [x] V1d1.T46: Spec close-out (docs only). Main spec: Status line; §12 rows D347–D377 (as built; D349 with the `strict-resolution` name and its orchestrator/owner status); `D300 amended` (D348: the strict default stays, the model honours `NoMatch`; the switch comes with V1d-2), `D308 amended` (claim join by site, D373), `D309 amended` (occurrences and `claimed` filled), `D330 amended` (the tail check runs once after the loop, not in `settle`: D368, T28); §14.1 "V1d-1 close-out" entry (reviews, gates, carry-overs to V1d-2/V1d-3 as listed in the outline). V spec: as-built notes in §5.2 (`splice_end`/`recorded_tag` take the file text, D355), §5.3 (`parse_use` takes `env`, `artifact`, `ProjectEnv.gitlab_hosts` is a list in config order, D350–D352), §5.6 (texts of D361/D362), §6.3 (forwarding texts, D365), §6.7 (scan scope and bounds, D363, D366; the fallback rule D377 with VD17/VD37), §5.4 step 4a (`splice_end` refuses block scalars, D355), §15.1 row 10 "V1d-1 built". `docs/plans/v1d-outline.md`: carry-overs and decisions found during V1d-1 appended. README: none (no behaviour change; V1d-2 writes "Behaviour changes (V1d)").
  files: docs/superpowers/specs/2026-11-09-pin-toolkit-design.md, docs/superpowers/specs/2026-11-12-variable-resolution-design.md, docs/plans/v1d-outline.md · verify: `bash scripts/check-readme-anchors.sh` · check: `grep -q '^| D347 ' docs/superpowers/specs/2026-11-09-pin-toolkit-design.md && grep -q '^| D377 ' docs/superpowers/specs/2026-11-09-pin-toolkit-design.md && grep -q 'V1d-1 close-out' docs/superpowers/specs/2026-11-09-pin-toolkit-design.md` · depends: T45

## Design notes (not router tasks; read first)

### A. Motivation

#### A.1 Requirement

V §15.1 row 10 wires the V1b/V1c model into the binary: grouping, classes, per-group decisions, sharing, edits routed to definitions, one parse per group, post-check, rows with `variable`/`uses`, the orphan note, resolve anyway, A3 notes, the recorded tag. That is more than one mergeable step (backbrief: > 45 tasks), so V1d is split (D347). V1d-1 builds everything that can be proven **without changing output**: the plugin contract the pass will call, a project model complete enough for the reader rule (claims, occurrences, forwarding, the residuals of V1b/V1c), the filesystem `ProjectFiles` that the pass will read context files through, and the share check as a pure function. V1d-2 then only wires and renders; V1d-3 adds resolve anyway.

#### A.2 Inventory at `$B` (`e0fcb09`)

| Piece | Where | Use in V1d-1 |
|---|---|---|
| `ProjectFile`, `ProjectFiles` (run_files, get, glob), contract doc | `crates/pin-core/src/files.rs:12-35` | contract and `file(id)` (T4), `FsFiles` (T17–T21), `Overlay` (T8) |
| `names_registry_vars`, `include_glob` | `files.rs:40`, `files.rs:65` | `FsFiles::glob` filter (T20); pre-scan stays for V1d-2 |
| `MemFiles` (+ tests; inherent `rel(id)` l.112) | `files.rs:74-158`, tests `files.rs:160+` | contract run, `file(id)` (T4) |
| `test_support` (feature `test-support` + `yaml`) | `crates/pin-core/src/lib.rs:23-26`, `test_support.rs` | `files_contract` (T4) |
| `Site`, `Site::new` | `crates/pin-core/src/origin.rs:20-63` | `splice_end`, `recorded_tag` (T5–T7) |
| `Use<T>`, `Failed`, `Class`, `Occurrence`, `Project<T>` (+ Default), `Plan`, `TextEdit` | `origin.rs:124-192` | `Project.orphans` (T2), share (T9–T16) |
| `Composed::{text, defs, tail, splice, class}` | `origin.rs:273-360` | groups, rule 1 (T9–T11) |
| refusal consts `OUTSIDE`/`CROSSES`/`COMPUTED`/`NOT_VERBATIM` | `origin.rs:194-197` | `splice_end` errors (T5) |
| `Splice` | `crates/pin-core/src/edit.rs:9` | `splice_end` result |
| `ReasonClass`, `Skip::new` | `crates/pin-core/src/report.rs:352`, `report.rs:426` | reason texts (share, project) |
| `Row` (Serialize, no Default) | `report.rs:50-80` | `var` (T3) |
| `ImagePaths`, `Selection`, `Plugin` (Target, scan, scan_selected, ignore_key, resolve), `DynPlugin`, blanket impl | `crates/pin-core/src/plugin.rs:158-185, 224, 332-356, 361-422` | contract (T2) |
| `Plugin` impls | `crates/pin-gitlab-ci/src/lib.rs:76`, `crates/pin-helm/src/lib.rs:59`, `crates/pin-core/src/run.rs:1944`, `pin-core/tests/run_project.rs:34, 433`, `run_pin_file.rs:47, 92`, `run_routes.rs:33` | `type Parsed = ();` (T2) |
| `run::read_text` (no cap), `file_table` (each physical file read once; written bytes replace the entry, l.1663), `run_project`, `Route` | `crates/pin-core/src/run.rs:1709, 1586, 1617, 1476` | the only reader of run files: `FsFiles` takes them from the table (T17, D357); not changed (RUN0) |
| `Policy::kind_off`, `decide` | `crates/pin-core/src/policy/decide.rs:68, 50` | V1d-2 (fills `Seen.off`/`dropped`) |
| `Location::image`, `Location::project` | `crates/pin-core/src/policy/mod.rs:278, 294` | `location` (T36b) |
| `ImageRef::parse`, `api_repo` | `crates/pin-core/src/oci/image_ref.rs:33, 142` | `parse_use`, `artifact` (T36a, T36b) |
| keys registry (`Key`, layers, env/flag leaf rules) | `crates/pin-core/src/keys.rs:154, 80, 1142` | D349 key shape (V1d-2) |
| `walk` (ignore options), `scratch` helper | `crates/pin-toolkit/src/walk.rs:146`, `state.rs:707` | `FsFiles::glob` options (T20), tests |
| GitlabCi, kinds `IMAGE`/`SERVICE`/`COMPONENT`/`INCLUDE` | `crates/pin-gitlab-ci/src/lib.rs:22-36, 64-136` | L9 (T27), `project` (T39b) |
| `PinTarget` (Image, Component, IncludeRef, HelmOci, Unsupported; `start` = token start incl. quotes), `parse_component_ref` (private) | `crates/pin-gitlab-ci/src/discover.rs:37-140`, `discover_with` l.266, l.464 | claim join (T39a, T39b), `parse_use` (T36a) |
| existing claim tests (selectors of P-claim) | `crates/pin-gitlab-ci/tests/pipeline.rs:709` (`claim_covers_every_dollar_target`), `:1452` (`claim_inputs`), `:1469`, `:1516` (`claim_matches_image_paths`) | T39b's property |
| `Inputs`, `Inputs::new`, `Target`, `Evaluated`, `Built`, `build`, `child_rels`, `evaluate`, `uses_of` (job-scope memo l.282), `entry_uses_of`, `settle` | `crates/pin-gitlab-ci/src/pipeline/mod.rs:64-80, 83, 93, 100, 115, 147, 156-234, 236-369, 371-416, 451` | T1, T28–T33b, T38a/b |
| `job_targets` (`"IMAGE"`, `"SERVICE"`) | `crates/pin-gitlab-ci/src/pipeline/uses.rs:22-27` | L9 (T27) |
| `lex`, `Binding`, `Defs`, `ScopeCtx`, `Globals`, `Scope`, `rule_bindings`, `matrix_bindings`, `ListMemo`, `global_bindings`, `job_scope` (overlay l.506-511), `compose_pair` (the `@` part l.572-580), `expand` (`Unreadable` arm l.719), `typed` (private), `MAX_DEPTH`, `tail_check`, `Computed` | `crates/pin-gitlab-ci/src/vars.rs:33, 125, 134, 144, 152, 160, 341, 381, 417, 451, 474, 557, 640, 248, 637, 808, 830` | occur (T22a–T26), N5 (T31), fallback (T1, T32a), forwarding (T32b), include parse (T36a) |
| `steps::budget`/`tick` (test-only) | `crates/pin-gitlab-ci/src/pipeline/value.rs:121-139` | every budget test |
| `Facts`, `computed` | `crates/pin-gitlab-ci/src/predefined.rs:10-20, 137` | `facts_of`, `inputs_of` (T35) |
| `glob_targets` (no hit → `Cause::NoMatch`), `local_targets`, `render` | `crates/pin-gitlab-ci/src/pipeline/include.rs:215-231, 205, 234`; merge's `match found` `merge.rs:105` (callers `merge.rs:96` plain, `merge.rs:101` D335), `roots.rs:43` (`unwrap_or_default`) | D348 (T30) |
| `extend_all` (KEYWORDS skip l.171), `bases` (drops null), `apply_default` (only `image`/`services`), `inherit` | `crates/pin-gitlab-ci/src/pipeline/structure.rs:161-185, 51, 396-437` | checkpoint N (T34), `default:` scan (T23b) |
| `trigger_includes`, `children`, `jobs` | `structure.rs:440, 460, 469` | `trigger_child` (T33a), occur (T22a, T25) |
| `edges` (include edges only, V §6.1), `primary_roots` | `crates/pin-gitlab-ci/src/pipeline/roots.rs:16, 63` | not changed (T30, T33b) |

### B. Approach

#### B.1 Pieces

1. **Contract** (pin-core, Lane 0): `ProjectEnv`; `Plugin::{Parsed, project, parse_use, location, artifact, resolve_use}` with defaults; `Project.orphans`; `Row.var`; the `ProjectFiles` contract as a reusable test.
2. **Edit helpers** (pin-core `origin.rs`, `files.rs`): `Use::splice_end`, `Use::recorded_tag`, `Overlay`.
3. **Share check** (pin-core `share.rs`): pure groups and outcomes in VD38 order; inputs the pass computes (`Seen`) are plain data.
4. **FsFiles** (pin-toolkit `project_files.rs`): run files as the pin-core table gives them (never read here); confined, race-free, capped, cached reads of other files; ignore-aware glob.
5. **Occurrences** (pin-gitlab-ci `pipeline/occur.rs`): scalar reads (jobs, conditional values, `default:`, legacy keys, inputs, top level), definition reads, the VD36 closure, forwarding; bounded.
6. **Model residuals** (pin-gitlab-ci `pipeline/*`, `vars.rs`): L9, T28 L3, run-file pipelines, orphan files, D348, N5, fallback definitions (D377), row 44 child side, L3/L4, checkpoint N.
7. **Plugin glue** (pin-gitlab-ci `project.rs`): facts, inputs, parse/location/artifact, `project()` with the claim join, N6.
8. **Model acceptance** (`tests/project_model.rs`): the S rows through `project()` + `share`.

#### B.2 Shape of the diff

New files: `pin-core/src/share.rs` (≈ 330 prod), `pin-toolkit/src/project_files.rs` (≈ 260), `pin-gitlab-ci/src/pipeline/occur.rs` (≈ 290), `pin-gitlab-ci/src/project.rs` (≈ 170), `pin-gitlab-ci/tests/project_model.rs` (tests). Changed: `plugin.rs` (+45), `origin.rs` (+70), `files.rs` (+45), `report.rs` (+25) and 22 `Row` literals, `test_support.rs` (tests), `pipeline/{mod,uses,entries,include,merge,structure}.rs` and `vars.rs` (≈ +230), `discover.rs` (one visibility), `lib.rs` of three crates (a few lines). No change to `run.rs` beyond `type Parsed = ();` and `var: None,`; none to the toolkit outside `project_files.rs` and its `mod` line; no `Cargo.toml` change.

#### B.3 Lane disjointness

| Lane | Tasks | Files (exclusive) |
|---|---|---|
| 0 | T0–T4 | pin-core `lib.rs`, `plugin.rs`, `report.rs`, `diag.rs`, `run.rs`, `yaml.rs`, `test_support.rs`, `origin.rs` (T2 only), `files.rs` (T4 only); `tests/run_*.rs`; pin-helm `lib.rs`; pin-toolkit `lib.rs`; pin-gitlab-ci `lib.rs`, `pipeline/mod.rs` and `vars.rs` (T1 only), tests `common/mod.rs`, `e2e.rs`, `fixture_properties.rs`, `plugin.rs`; scaffold files |
| C | T5–T8 | pin-core `origin.rs`, `files.rs` |
| S | T9–T16 | pin-core `share.rs` |
| T | T17, T18a, T18b, T19–T21 | pin-toolkit `project_files.rs` |
| O | T22a, T22b, T23a, T23b, T24–T26 | pin-gitlab-ci `pipeline/occur.rs` |
| M | T27, T28, T29a, T29b, T30, T31, T32a, T32b, T33a, T33b, T34 | pin-gitlab-ci `pipeline/{mod,uses,entries,include,merge,structure}.rs`, `vars.rs`, `tests/pipeline.rs` (`roots.rs`: no lane changes it) |
| P | T35, T36a, T36b | pin-gitlab-ci `project.rs`, `lib.rs`, `discover.rs` |
| Serial | T37–T46 (T38a/b, T39a/b) | `pipeline/mod.rs`, `project.rs`, `lib.rs`, `pipeline/entries.rs`, `tests/pipeline.rs`, `tests/project_model.rs`, docs |

Cross-lane contracts fixed in Lane 0: `build(loader, files, &Inputs, root)` and `Scope.fallback`/`Globals.fallback` (T1); `Plugin`/`ProjectEnv`/`Project.orphans` (T2); `files_contract` and `ProjectFiles::file` (T4). Lane O uses `vars::{lex, job_scope, global_bindings}`, `value::inherit`, `uses::job_targets` and the `fallback` field read-only, and `Built` fields that Lane M does not rename (Lane M adds, never renames; a rename is a plan bug, reported). Lane O's tests set `fallback` by hand (Lane M fills it in T32a; T38b checks the wired path). Lane O's forwarding takes the child resolution as a parameter (`Child`, §F.9), defined in `occur.rs`; T33a (Lane M) implements `trigger_child` returning `occur::Child` (by name only: Lane M declares `use occur::Child;` — the type is introduced by T1's scaffold as `pub(super) enum Child { Read(String), Unread { path: String, cause: String }, Downstream(String) }` so both lanes compile independently; `trigger_child` is private in `pipeline/mod.rs`, the same visibility as `Child`).

#### B.4 Order inside a task

Tests (RED, the named failure seen) → minimum change (GREEN) → rustfmt, clippy, size count (CLEAN) → targeted `verify:` → commit with `red seen:` and `planted:` lines.

### C. Decisions (continue the main spec at D347; V1d-1 owns D347–D379, V1d-2 D380–D409, V1d-3 D410–D429)

| # | Choice | Rationale | Rejected alternative, why |
|---|---|---|---|
| D347 | V1d is three mergeable parts: V1d-1 (contract + model, zero drift, branch `v1d`), V1d-2 (pass, output, security, branch `v1d2` from `v1d`), V1d-3 (resolve anyway, A3 notes, legacy `run` deleted, branch `v1d3` from `v1d2`) | > 45 tasks in one plan (backbrief); each part has its own acceptance and review; zero drift in V1d-1 keeps its merge risk low (main Q1) | One V1d plan (unreviewable size); splitting by crate (no part mergeable alone) |
| D348 | No-match include glob (owner round 9): `pipeline::include::NoMatch { Strict, GitLab }` in `Inputs.no_match`, `Strict` by default (D300 unchanged). `GitLab`: a glob include with no match includes nothing and the pipeline stays complete. An exact `local:` path that does not exist stays an error in both modes (GitLab rejects it too). The setting that selects it comes with V1d-2 (D349) | the model half is testable now with zero drift; the key changes `config show` and the schema, which is output | Key in V1d-1 (drift in `config show`); a bool `lenient_includes` (a second lenient switch would need a second bool; the enum names the GitLab behaviour) |
| D349 | Owner's general strictness rule, named **`strict-resolution`** (orchestrator call 2026-11-26 on review M9; **the owner may veto** the name): P PN3 ("No `--strict`", warnings → exit code) stays as it is, so the switch does not reuse `strict`. One global key `strict-resolution` (Bool, default `true`) and a per-plugin override `plugins.<id>.strict-resolution`; every strict-vs-lenient resolution behaviour reads the plugin's effective value; the first consumer is D348. Shape for V1d-2 (§L L1): `strict-resolution` layers GREC, env by K's mechanical leaf rule (D103) `PIN_TOOLKIT_STRICT_RESOLUTION`, flags `--strict-resolution`/`--no-strict-resolution`, `Class::Guard` with `guard = true` (a weaker env/CLI value is named, D128); `plugins.gitlab-ci.strict-resolution` layers global + repository (group config folds into the repository layer, PG2), no env, no flag. Effective value: the value from the highest layer of the two keys; on the same layer the plugin key wins | owner: "a global flag (overridable per module) … strict default"; one switch per module instead of one per behaviour; the cross-key rule keeps `--no-strict-resolution` from being silently overridden by a repository file; the name says what is strict (how the model resolves, not the exit code) | `strict`/`--strict` (P PN3 rejects a `--strict` with another meaning, warnings → exit code; users would read one as the other, review M9); amending PN3 (reopens an accepted P decision for a name); a key per behaviour (`include-no-match = strict|gitlab`, grows with every case); plugin key always beating the CLI (a CLI flag that does nothing) |
| D350 | `ProjectEnv` lives in `pin_core::plugin` with pub fields and `Default` (V1e adds fields without changing callers, as D294): `git_root`, `gitlab_primary`, `gitlab_explicit`, `gitlab_hosts: Vec<String>` (config order, D339; amends V §5.3's `BTreeSet`), `origin: Option<Remote>`, `registry_image: Option<Result<String, String>>`. `Plugin` gains `type Parsed`, `project`, `parse_use`, `location`, `artifact`, `resolve_use` with defaults (`None`; `Err(NO_POLICY)`; `None`; `None`; `unresolved (internal: no project policy)`) | V §5.3; defaults keep pin-helm and test plugins one line each | A separate `ProjectPlugin` trait (two blanket impls, the pass would need both) |
| D351 | `parse_use(&self, u, text, env: &ProjectEnv)`: an include's host is `env.gitlab_primary` (VD63: one parse; the request host is the location host) | the host is a fact of the project, not of the text; amends V §5.3's two-argument form | Host inside `PinTarget` (churns discover and its tests); `Ctx` in `parse_use` (impure, async) |
| D352 | `Plugin::artifact(&Parsed) -> Option<String>`: rule 1's identity; `None` compares composed text. gitlab-ci: images `host/api_repo:tag@digest`, components `host/project/name@version`, includes `host/project@ref` | §5.6 rule 1 defines equality per plugin; a string keeps `share` generic | `Parsed: Eq` in pin-core (`share` would need the plugin type) |
| D353 | The `DynPlugin` pass entry and gitlab-ci's `resolve_use` come with V1d-2 | their inputs (the group decision, class, recorded tag) are pass outputs and their only caller is the pass; built now they would be tested through a pass stand-in and rewritten | Building them in V1d-1 as the backbrief listed (dead API with a second test harness) |
| D354 | Types for V1d-2/3 exist now, unused (main): `Row.var: Option<VarKeys>` (`variable`, `uses`, `resolved_anyway`), `Use::splice_end`, `Use::recorded_tag`, `Project.orphans`, `files::Overlay`; build-up markers name `V1d-2`/`V1d-3` | V1d-2/3 then add no type churn across crates | Adding them where first used (cross-crate churn in output-changing tasks) |
| D355 | `splice_end(&self, text, with)` and `recorded_tag(&self, text)` take the file text; the run-file check stays with the pass. The end is refused (`NOT_VERBATIM`) when a quoted token's last decoded character may come from an escape: double-quoted: any `\` within the last 10 bytes of the inner text (the longest escape, `\UXXXXXXXX`, is 10 bytes; this refuses more than needed, never less); single-quoted: the inner text ends with `''`. A block scalar (`|`, `>`, any indicators) is refused (`NOT_VERBATIM`), as V §5.4 step 4a rev. 7 L5 lists it: its end lies on a content line, so VD65's `# <tag>` comment would join the value (review M6; rev. 6's §15 freedom for block scalars is superseded). Plain and quoted multi-line tokens are accepted (end of the token; the comment follows its last line). `recorded_tag`: `#`, blanks, one word, optional blanks; `None` for block scalars | `Use` holds a `Site`, not the text; the simplified escape rule can only skip a site, never corrupt one; a skipped site is the spec's `skipped (<Err text>)` (VD69) | Storing the text in `Site` (a copy per use); exact escape parsing (a second YAML decoder); inserting at a block scalar's last content line (the comment would change the value; the property `decoded + with` fails for `|`, `>`, `>+`) |
| D356 | `Row.var` is `#[serde(flatten, skip_serializing_if = "Option::is_none")]`; `VarKeys.variable: Option<String>` and `uses`, `resolved_anyway` are omitted when absent or empty: a group row carries `variable` (and `uses`), a use-site row has no `variable` (V §8), and a resolve-anyway pin is a use-site row with only `resolved_anyway` (V §5.9; review M3) | V §8 keys at the row's top level; JSON schema 1 unchanged for rows without variables; V1d-3 needs no field change (D354) | Three separate optional fields on `Row` (three literals per constructor); a mandatory `variable` (cannot carry a resolve-anyway row) |
| D357 | `FsFiles` (pin-toolkit) takes the run files from the pin-core file table, `FsFiles::new(root, Vec<ProjectFile>, first_free)` (ids = table indices, aliases merged, texts as the table holds them, planned bytes included; `first_free` = the table's length, the first id of a file read here, so it never takes another project's run id, T37 M2), and **never reads a run file**: the table is the only reader (VD43, D291; review H3, orchestrator 2026-11-26). V1d-2 builds it through a seam passed into `run_project` (outline §2 item 5). A `rel` whose file has a run file's `(dev, ino)` (a hard link) returns that run file (one `FileId` per physical file; `(dev, ino)` taken at construction from metadata, T37 L4). **Amended T37 L3 (orchestrator: safe side):** `get` refuses any `rel` whose canonical path ≠ `root.join(rel)`, i.e. any symlink on the way (GitLab follows no symlink in includes; this reverses the served in-root alias); the listing keeps symlink entries and lossy non-UTF-8 names, so a glob that matches one leads to a refused `get` (the include is unfollowable, VD5). Other files: on first `get`, once, cached in a `OnceLock` arena (stable `&ProjectFile` from `&self`, `Sync`, no `unsafe`). `get` refuses absolute paths, `..`/`.`/empty components, canonical paths outside the canonical root, `.git` components and paths inside a nested repository (M1), and non-regular files; the open uses `O_NOFOLLOW | O_NONBLOCK` and an fstat `(dev, ino)` check against the pre-check, so a swap between check and open is refused without blocking (M2). Caps: 1000 non-run reads (`Err("more than 1000 files read in one project")`), 4 MiB per file (read through `take`), 64 MiB in total (`Err("more than 64 MiB read in one project")`), a listing of 200 000 walked entries, directories included (at the cap the walk stops and every `glob` matches nothing, so the include is a no-match). `glob` = the cached listing (git ignores only: `.ignore(false)`; `.git` and nested repositories skipped) filtered by `include_glob` | V1b carry-over and V §5.3 contract; one reader keeps the model's text and the per-file scan's text equal (claims and splices are computed on one text, also in `--dry-run`/`--check`); a hostile repository must not hang (FIFO), leak (`.git/config` may hold the job token) or exhaust memory (huge file, many files, huge tree) | `FsFiles` reading run files itself (a second read per run against VD43; aliases and written bytes would need a second dedupe); `Box::leak` for stable references (leaks per run); serving an in-root symlink (GitLab reads a symlink blob as its target path, T37 L3); ids after this project's run ids only (run ids are global table indices, T37 M2); `unsafe` arena; reading every file up front (cost); flag constants from `libc`/`rustix` `fs` (a Cargo change, CARGO0; §L L5) |
| D358 | `test_support::files_contract` is the one executable form of the `ProjectFiles` contract; `MemFiles`, `Overlay` and `FsFiles` run it. The trait gains `fn file(&self, id: FileId) -> Option<&ProjectFile>` (review M5): the pass (`$X is defined in <f>`) and `project()` (the text of a use's file) find a file by id; context-file ids are assigned inside each implementation | V1b carry-over "contract tests mirroring MemFiles'"; one source of truth; an id is only useful with a lookup | Copying MemFiles' tests per implementation (drift between copies); an id → rel map in `Evaluated` (gitlab-ci only; the pass is generic) |
| D359 | `Overlay`: run-file texts replaced by edited bytes; other files and `glob` delegate | post-check reads the result of this pass only for run files; context files are never written (§5.4 step 8) | Overlaying arbitrary rels (no writer exists for them) |
| D360 | `share` is two calls: `groups(project, seen)` (step 3, before decisions) and `check(scene, reach, group)` (step 4); `Seen { dropped, off, artifact, style }` per use is plain data from the pass. Group key = the tail leaf's site `(file, span.start)`; a computed tail is keyed by its innermost `via` definition's site, else its use site, and marked. Group class = the strongest of its uses' classes, `Literal < Variable < VariablePart` (D283's "disagreement") | the rule table needs the group's class before the uses are decided (§5.4 step 3, M4); `VariablePart` is the class whose switch protects env readers (R9), so a mixed group follows it | One call taking the `Policy` (pin-core share would know policy evaluation order); class of the first use (order-dependent) |
| D361 | Rule details. Rule 1 compares the non-dropped, non-`off` `Ok` uses of Reach(D) by `(artifact, tail site)`; one entry per distinct key (its first use, T37 L1), in first-use order, two shown, then `, … +n`. Rule 2's candidates: `Project.occurrences` of D (waived by an `explicit` use, VD11), dropped uses reading D (`<what>` = their drop text: `pinning off by <rule>` or `ignored`), `off` uses reading D (`pinning off by <rule>`); first by `(file, line, span.start)`. Rule 2b: first failed use by the same order. Rule 4: the group's non-`off` uses by `artifact`, one entry per distinct artifact (its first use), `<composed ref> (<context>)`, two shown, `, … +n` (T37 H2, L1); an `off` use at a use-site group's site blocks by D378 (T37 L7). `f:l` = file display and 1-based line | the spec texts; one ordering key for every "first" | Explicit waiving off uses too (an `off` use is an image read the user switched off, not a non-image reader) |
| D362 | Differing styles (VD35) text: `$NAME is pinned in different styles by its uses: <style> (f:l), <style> (f:l)`; with today's styles (`digest`, `off`) it cannot fire and is tested on hand-built `Seen` | VD35 names the outcome, not its text | Leaving it out until M-V (VD38's order would be incomplete) |
| D363 | Occurrence scan (§6.7) per evaluated pipeline with run files: in every non-hidden job, every string scalar except the target positions, the job's `variables:` map and `extends`; the values of `rules[].variables`, `parallel.matrix` and `services[].variables` are scanned as scalars in the job scope (they are no definitions in `Defs`, so VD36 cannot see them; review H2 (a)); the `default:` subtree (minus its target positions) and the legacy top-level keys `before_script`, `after_script`, `cache`, and the non-target scalars of `image`, `services` are listed once and bound in the scope of every non-hidden job that inherits them (`inherit:default`; legacy keys: every job; review H1); `include: inputs:` values in the global scope and every job scope; every other non-hidden top-level key except `variables`, `stages` and the include entries' target positions in the global scope; `<what>` = the job key (`script`, `rules`, `parallel`, `services`, …), `default`, the top-level key, or `include inputs`; `at` = the scalar's site. Definition values are not scanned as scalars: they are handled by VD36 (D364) | §6.7 lists what GitLab reads; `apply_default` copies only `image`/`services` into jobs, so the rest of `default:` must be bound where a job runs it; scanning definition values directly would make S10's `IMG` block `TAG` | `<what>` as a full key path (per-job paths defeat the subtree memo; the key is enough for the user to find it); `default:` in the global scope (misses a job that overrides the name, review H1); a job that sets the key itself left unbound (more precise, but an extra occurrence only blocks) |
| D364 | VD36 closure after all pipelines (`occur::close`): `reads(F)` = definitions bound to the names of F's value in each scope where F is bound; `target(F)` ⇔ some use's `defs` (`Ok` or `Failed`) holds F; `other(F)` ⇔ a scalar occurrence of F, or some `G` with `F ∈ reads(G)` is other or env-only; `envonly(F)` ⇔ ¬target(F) ∧ no scalar occurrence ∧ no definition reads F. For each F with other(F) ∨ envonly(F) and each D ∈ reads(F): occurrence of D at F's site, `<what>` = `$F` (other) or `$F, read only through the environment` (env-only) | VD36 text; definitions are shared across pipelines (`Defs`), so the closure must see every pipeline's uses | Per-pipeline closure (a child's target use of a parent definition would be missed) |
| D365 | Forwarding: every trigger job with `forward:yaml_variables` not `false` gives one occurrence per forwarded name at the site of `trigger`'s first string scalar: `forwarded to child pipeline <rel>`; `forwarded to child pipeline <path>, which cannot be read (<cause>)` (L4); `forwarded to downstream <project> (not followed in this version)` (V1e-1 follows; then VD52's texts). Child side: the union of forwarded names over all triggering jobs (L9 pre-loop) is bound `Unreadable` with `$X is forwarded from the parent pipeline (not modelled)` (§6.3 text) above the child's own variables in every scope | row 44 and §6.3: both sides blocked; the union makes the child's result independent of trigger order | Only the first trigger's names (order-dependent); §6.8 row 44's short text `forwarded from the parent pipeline` (§6.3 has the full sentence; the close-out aligns row 44) |
| D366 | Bounds of the scan (§K R7): B1 subtree name lists memoised by `Rc::as_ptr` (per pipeline, the `Rc` kept alive as in `ListMemo`), deduped by `(name, site)` within one list; each job binds the list in its own scope, so occurrences are per `(def, site)` (review L4; in-list anchors are separate `Rc`s, V1c handoff: the per-list dedupe covers them); B2 one tick per (job, list entry) and per (trigger job, forwarded name), cap `MAX_OCC_STEPS = 2_000_000` per project counting B1–B3 and forwarding (review L3), fail-safe on reaching it: one occurrence of every definition (`the occurrence scan stopped at its limit`), so nothing is written; B3 `reads` memoised per `(F, scope)` (the scope's `Rc` kept in the memo), one tick per variable name in F's value (each value lexed once; a value without a name costs none, T37 M3), nesting through `visited` (no recursion beyond `MAX_DEPTH` 64); B4 closure worklist, each definition once. The forwarded bindings into child scopes (T32b) and the trigger-path scopes (T33b) tick per (job, name) and per trigger job (`vars::overlay` ticks per binding, T37 L6) | hostile-input lesson; the fail-safe errs on "skip" | Linear-only bounds without a cap (jobs × lists is quadratic in file size); a cut-off that silently drops occurrences (would write blocked definitions) |
| D367 | A pipeline none of whose files is a run file contributes no uses and no occurrences; it is still built (children, forwarded names) | its definitions lie in non-run files, which are never written, and its uses cannot give rows; it saves work in large monorepos | Evaluating everything (cost, rows discarded later) |
| D368 | `tail_check` runs once after the loop over the final `Defs` (T28 L3) | root-order independence | Accepting the order dependence (two runs of one repository could differ by file names) |
| D369 | Job uses spell kinds with the `IMAGE`/`SERVICE` consts (L9) | one spelling for the claim join and the report | Mapping spellings in the join (two spellings live on) |
| D370 | Typed plain `ref:` (N5): an entry use whose plain `ref:` Psych types to another text is `Err` with `the ref <written> is read by GitLab as <typed>; quote it` | pinning `1.20` would pin a ref GitLab does not read | Applying `typed` and pinning the typed text (the edit site would not be the written bytes) |
| D371 | `$` in trigger include paths (L3) is composed in the trigger job's scope by `trigger_child` (private in `pipeline/mod.rs`); `Ok` literal → that child, taken where children are taken: `child_rels` in the L9 pre-loop and in the main loop, with scopes over a throwaway `Defs` (D309's id order unchanged); no edge in G (V §6.1, D303; review M7); otherwise unread with the cause (L4), shown through the forwarding occurrence | GitLab expands the path; an unread child must still block the parent's forwarded definitions | Keeping the literal path (a file named `child-$ENV.yml` is never what GitLab loads); an edge for root classification (contradicts D303 / V §6.1: a triggered file would stop being a primary root) |
| D372 | Checkpoint N, checked against GitLab `master` at plan time (review L15; §C.1): `extend_all` extends `variables:` with `extends` like a job (GitLab's `Extendable` visits every top-level key and merges; the merged map keeps the key `extends`, which `entry/variables.rb` accepts as a variable); any other keyword map with `extends` is the pipeline error `<key>: extends is not allowed in this keyword` (`entry/root.rb`, `default.rb`, `workflow.rb` validate `allowed_keys`); a list entry that is not a non-empty string scalar is the pipeline error `extends: entry <n> is not a job name` (GitLab: `''`, an unknown key) | pin must not work on a pipeline GitLab rejects or merges differently; the pipeline error is the safe side | Extending every keyword map silently (pin would pin a pipeline GitLab rejects); a pipeline error for `variables:` too (GitLab merges it; the V1b checkpoint's "pipeline error" holds for the other keywords only) |
| D373 | Claim join (P-claim): each use joins the per-file target with the same `(FileId, start)` (token start incl. quotes = `Site.span.start`) and kind; `claimed` = the joined keys; a use with no joined target becomes `Err` `internal: no file target at the use site` (it still blocks its definitions, VD37) and carries `PinTarget::Unsupported`; files cut off by `MAX_INCLUDES` have no uses and are not claimed (D308 L7) | the pass drops claimed per-file targets; the invariant property proves coverage over the fixture corpus | Joining by line (two flow-sequence targets share a line) |
| D374 | Duplicate keys in an include entry (N6): every per-file target inside the entry's lines is claimed and the use fails with `the include entry has duplicate keys` | GitLab reads the last key (Psych), discover the first: neither is safe to write | Writing the last key's site (discover would also write the first, a double edit) |
| D375 | `Project.orphans: BTreeSet<FileId>` = the files of Orphan pipelines minus the files of every Main, Child and Cycle pipeline, computed by `evaluate` (T29b; review M4): the producer of M-O's VD61 note feed (`Report.orphans: Vec<(String, usize)>`, `report.rs:118`; V1d-2 maps the files to its entries) | VD61/S51 list pinned definitions in files no pipeline here includes, which covers the files an orphan root includes; the plugin is the only one that knows roots | Orphan roots with at least one use (misses `templates/vars.yml` included by orphan `templates/go.yml`); a second plugin method (another default in every impl) |
| D376 | Literal include entries (no `$`) stay per-file with G1 (assumption 4; D301): only entries with `$` are model uses and claimed | V1d reads no external file; a literal entry gains nothing from the model | Routing literal entries through the model (no behaviour gain, more claims to prove) |
| D377 | Conditional bindings keep the shadowed definition (VD17 × VD37; review H2 (b); the spec is silent, the reader rule decides). When a `rules:variables`, `parallel:matrix`, `workflow:rules:variables` or forwarded binding (`Unreadable`) replaces a `Def`/`Raw` binding, the scope keeps the replaced `DefId` in `Scope.fallback`/`Globals.fallback` (a later `Def`/`Raw` of the name removes it; a job inherits the global fallbacks as it inherits `vars`); a composition that hits the `Unreadable` binding adds the fallback to `st.read`, so `Failed.defs` holds it (VD37, rule 2b blocks it), and the occurrence scan binds the name to its fallback as well; what the fallback's value reads is read too, transitively (as for a `Def` binding, T37 H1) | the job reads the shadowed definition whenever the rule does not match (or the matrix row does not set it): job A `rules: [{if: $X, variables: {TAG: "2"}}]` with `image: worker:$TAG` reads the global `TAG` when `$X` is unset, so pinning `TAG` with job B's digest would break job A | Ignoring the shadowed definition (V1d-2 would pin it with another job's digest); blocking every definition of that name (blocks unrelated jobs) |
| D378 | Use-site groups and the other uses of their site (V §5.6 rules 2/2b; VD35, VD37; T37 M1, **the orchestrator chose the safe side**). A use-site group (`def == None`) is not pinned when its site also has a failed (`Err`) use: `Unresolvable`, `the reference is also used in <context>, which cannot be resolved (<reason>)` (rule 2b's wording); nor when the site has a dropped or `off` use: `AlsoUsed`, `the reference is also used in <context> (<drop text>)`, i.e. `(ignored)` or `(pinning off by <rule>)` (rule 2's wording). Class `Shared`; the first such use in project order; failed before dropped/`off` | VD37: a use that cannot be resolved may read the site differently, so pinning it is blind; VD35: a policy-excluded use must not change as a side effect of pinning the site's other uses | Pinning from the `Ok` uses only (rewrites the failed, dropped or `off` use at the same site); blocking on failed uses only (an `off` use would still change) |
| D379 | A definition a **conditionally** included file overrides is frozen project-wide (T43 M1; the spec is silent, the reader rule decides, as D377). When `merge` replaces a definition by one from an include under `rules:` (the include is read only when its rule matches), it records the shadowed definition; the model then freezes it for every pipeline (`Class::Frozen`, text `$X is overridden by a conditionally included file (<rel>)`), and V1d-2's rule 2b blocks it | a job reads the base definition whenever the rule does not match: pinning it with another job's digest would break that job (same argument as D377, for includes instead of `rules:variables`) | Treating the override as unconditional (the base definition would be pinned and the conditional one never read); blocking every definition of the name (blocks unrelated jobs) |
| D366 (amended T43 M2) | Project work budget (the review's "no project-wide bound"): a thread-local meter (`pipeline/budget.rs`, RAII `Meter::start(cap)`; nothing is metered outside an evaluation), `MAX_UNITS = 2_500_000` per project, **byte-aware** units `units(b) = 1 + b/64`. It spends on: every `Map` key and entry, every binding, fallback and kept name (by name bytes), every use (by the text it copies, as it is added), the occurrence scan, each forwarded name, each parsed node (`NODE_UNITS = 4`), and `reserve(4 × len / 2)` before a file is parsed (the **per-file worst-case rule**: a node per two bytes, so past the budget no file is parsed or cached; GitLab reads at most 2 MB per file). Every include entry counts toward `MAX_INCLUDES`, `Map` lookups are indexed, `comment_ok` runs in one pass, job scopes share the global bindings through an `Rc` (N6). Past the cap: `Evaluated.over`, every use fails with `the project model exceeds its limit`, `Scan::halt()` blocks every definition (D373 amended). **Calibration** (release build, `.tmp/m2-calibration.log`): realistic projects stay under the cap: 2000 jobs × 200 globals × 50 includes (531 KB) 1.11 M units, 0.25 s, 60 MB; 4000 jobs (1.05 MB) 2.21 M units, 0.53 s, 112 MB; the guard test `realistic_project_fits_half_the_budget` keeps the 2000-job project within MAX/2. Hostile inputs stop at the cap in ≤ 0.84 s and ≤ 429 MB (800 roots × a shared include 0.37 s / 16 MB; merge-key fan-out K=M=2000 0.56 s / 429 MB; 40k jobs × 10k globals 0.58 s / 176 MB; 20 run files × 1 MB 0.29 s / 129 MB; four 1 MB flow-sequence files 0.84 s / 341 MB). Before the fix, at 4 M: fan-out 687 MB, long keys 1.7 GB, 20 × 1 MB files 2.09 GB / 6 s, 40k × 10k globals 12.6 s. Memory is ≈ 170–210 B per unit, hence 2.5 M, not 4 M. **A single file above ≈ 1.25 MB is refused at the cap** (its worst case exceeds it), under GitLab's 2 MB | one bound for the whole model, with time and memory in the seconds / few hundred MB range on hostile input and 2–3× headroom on a realistic project | A step count only (a long key or a 1 MB value costs as much as a short one); `MAX_UNITS = 4 M` (≈ 700 MB+); a per-file cap only (800 roots × one include) |
| D373 (amended T43 M2, M3) | **M3:** a use no per-file target matches (the value came from an anchor or `!reference`, so its scalar sits at no image path of its kind) is no internal error: `Err` with the policy skip `no editable position: the value comes from an anchor or !reference`, class `Policy` (it still blocks its definitions, VD37); the earlier `internal: no file target at the use site` is gone. **M2 (the cut-off):** past the budget (`ev.over`) every not-yet-claimed `$` target (a `$` in the value; an include's `project`; helm charts never) **in every run file** is claimed and gets a use `Err(the project model exceeds its limit)`; literal targets stay unclaimed and legacy (D376). This goes beyond "files cut off by `MAX_INCLUDES` are not claimed": it covers the files the model did reach as well, so nothing with a `$` is written once the budget is gone. Test `project::tests::over_budget_claims_every_dollar_target` | a skipped `$` target with a reason beats an unclaimed one that V1d-2 would resolve per file with no variables | Claiming only the targets of the pipelines the budget never reached (the reached ones may be half-modelled) |
| D361 (amended T43 M4) | File-derived text copied into a reason is clipped: names and contexts to `NAME_MAX = 64` chars, any other text (a reference, a path, a nested reason, a file display) to `TEXT_MAX = 200`, a cut one ends in `…` (`pin_core::share::clip`); the sink still escapes. Test `long_names_clipped`, `reason_bytes_bounded` | one hostile 1 MB scalar was copied into every reason (amplification, M4) | Clipping in the renderer only (JSON rows and the report keep the full text) |
| D357 (amended T43 M5, L1) | **M5, ignore files.** An ignore file (`.gitignore`; on the run path `.ignore` too) that is a symlink, not a regular file (FIFO, device) or larger than 1 MiB is **refused**: from the walked root up to the git root (the root's ancestors) and in every directory below. Above the git root (or above the root when there is no repository) links are followed (dotfile managers link `~/.gitignore`) and only a file that blocks or is oversized is refused. `FsFiles` treats the listing as truncated (every `glob` matches nothing, fail-safe). **Deferred to V1d-2 (decision 7; not on the V1d-1 run path):** the run walk (`walk.rs`) skips the directory, adds an error entry `ignore file not read: <a symbolic link|not a regular file|larger than 1 MiB>; its directory is skipped` and the run exits 2; an unsafe ignore file in the root chain yields no files and one error. V1d-2 replaces this with treat-as-absent plus a warning. Git ≥ 2.32 does not follow a linked `.gitignore` either. **L1:** the checked file is opened one path segment at a time with `openat(O_DIRECTORY | O_NOFOLLOW)`, then the last segment with `O_NOFOLLOW | O_NONBLOCK` and the `(dev, ino)` fstat check; ELOOP, ENOENT and ENOTDIR are "swapped" (`Ok(None)`), so a directory swapped for a link between the check and the open is not followed. **L3:** run files are looked up through maps (rel → index, id → index; the first of a repeat) | a FIFO `.gitignore` hung the run and `/dev/zero` exhausted memory; a linked one read any file as ignore rules | Following links everywhere (the original hole); refusing links above the git root (breaks dotfile-managed global ignores) |
| D363 (amended T45 H-1) | A scalar the occurrence scan meets at a definition's **value site** (an alias `*t` or `!reference` of the definition's scalar in `parallel:matrix`, `rules:variables`, `services[].variables`, `include:inputs`, `script`, …) is an occurrence of every definition written there (`Defs::at_site`, what = the job key), besides the `$NAME`s it holds. A definition's own `variables:` entry is never scanned, so it does not count itself; an alias between two definitions stays W1 (rule 1) | the copied scalar holds no `$NAME`: without the site lookup the group got no outcome and V1d-2 would pin a value another field reads verbatim (`python:$V-slim` with `V: [*py]` became `python:3.12@sha256:…-slim`) | Blocking every aliased scalar (blocks plain W1 aliases); scanning `variables:` too (a definition would read itself) |
| D379 (amended T45 H-2) | Besides the frozen sites, `merge` keeps **every value a conditional include replaces** (scalars, `NAME: {value: …}` maps and sequences, the former `_ => {}` arm included) with its top-level key and the overriding rel (`Shadowed.values`); the occurrence scan reads them in the job's scope (a job key) or the global scope, what `overridden by <rel>`, so a definition a replaced value reads gets rule 2 (`$VERSION is also used at base.yml:1 (overridden by over.yml)`). An including file's own keys win over its includes, so the case is an include under `rules:` overriding an earlier include (the review's probe with the override in `.gitlab-ci.yml` itself is pinned correctly) | the replaced value is read whenever the rule does not match; its `$NAME`s vanished from the model, so `VERSION` was pinned with app-arm's digest | Freezing every definition a shadowed scalar names (coarser, same safety) |
| D366 (amended T45 M-1, M-2) | **M-1:** `Loader::glob` memoises `ProjectFiles::glob` per pattern for one evaluation and spends `scanned / ENTRIES_PER_UNIT` (8) units for the listing each distinct pattern tests (the review's 1000 roots × 150 globs: 300,150 calls → ≤ 150). **Merge cap check:** `resolve_refs`' walk and `apply_default` stop at the cap (a K = M = 1560 `<<:` fan-out spent 7.34 M units / 747 MB / 1.19 s at the 2.5 M cap, now 2.50 M / 373 MB / 0.49 s; at a 12 M cap 27 M → 12.0 M). **M-2 calibration** (release, this machine): the extends-heavy shape (`extends_heavy`: 60 globals, `.rules-a` 35 rules, `.base` with 20 variables, jobs `extends: [.base, .rules-a]`) costs ≈ 2.7 units/byte and ≈ 51 B/unit: 1000 jobs 167 KB 0.44 M / 0.09 s / 29 MB; 2500 jobs 413 KB 1.11 M / 0.26 s / 62 MB; 4000 jobs 661 KB 1.77 M / 0.43 s / 95 MB; 9000 jobs 1.49 MB 3.98 M / 1.04 s / 205 MB; 12000 jobs 1.98 MB 5.31 M / 1.37 s / 271 MB. **So this shape reaches the 2.5 M cap at ≈ 0.93 MB** (fail-safe: everything skipped); the flat shape's 2–3× headroom claim above holds only for the flat shape. Hostile shapes cost 130–170 B/unit (merge fan-out at a 6 M cap 889 MB; long keys at 6 M 797 MB, at 12 M 1.58 GB; four 1 MB flow sequences at 12 M 1.07 GB), so one cap cannot fit 2 MB configs and keep hostile input ≲ 500 MB; a byte-proportional allowance is defeated by padding (a hostile fan-out plus comments earns the ceiling). **`MAX_UNITS` stays 2.5 M** (orchestrator, option d); V1d-2 makes units memory-honest (≤ ≈ 55 B/unit, ≤ 500 MB at the cap) and adds `[limits] project-units`; the default rises only after that. Guard: `extends_heavy_project_fits_half_the_budget` (2500 jobs ≤ MAX/2) | the review's M-1 (glob work outside the budget) and M-2 (false positives on extends-heavy configs); the merge overshoot found while measuring | A byte-proportional allowance with a ceiling (padding defeats it); `MAX_UNITS` 6–12 M (hostile input 0.9–2.8 GB) |
| D357, D348 (amended T45 M-4) | `ProjectFiles::glob` returns `Globbed { rels, scanned, incomplete }`. `FsFiles` marks the listing incomplete when an entry cannot be read (an unreadable directory), at the `caps.listed` cap and for an unsafe `.gitignore`. A glob over an incomplete listing is `Cause::Incomplete` (`include <x> cannot be followed (the repository listing is incomplete)`), unfollowed in **both** `NoMatch` modes, so its pipeline's variables are not resolved (D300's strict outcome). Not modelled (§L): tracked-but-ignored files (`git add -f`, which GitLab reads) and the host's `core.excludesFile`/`info/exclude` (the listing honours them) | a partial listing hid one of N matches, which may override a variable; under `NoMatch::GitLab` a truncated listing read as "includes nothing" | `Result<Vec<String>, Incomplete>` (no room for the M-1 count); listing through `git ls-files` (a new process and trust boundary, V1d-2 if wanted) |
| D373 (amended T45 M-3) | `Project.exceeded: bool` is set where the budget trips (`Evaluated.over`) and survives the claim join; V1d-2's post-check (outline §2 item 10) reads it: an exceeded post-check makes every group `unresolved (internal: …)` | the per-use `OVER` text was the only signal; string matching could not tell "the second run went over" from "the edits changed every reference" | A reason (`Option<Skip>`) instead of a flag (one cause today) |

#### C.1 GitLab sources

- `trigger:forward:yaml_variables` (default `true`) and the forwarding of top-level and job variables to child and downstream pipelines: GitLab docs "Pass CI/CD variables to a downstream pipeline" and `lib/gitlab/ci/config/entry/trigger.rb` (`forward`); `inherit:variables` limits the top-level part (`entry/inherit/variables.rb`).
- `Extendable` visits every top-level key and extends each hash with `extends`: `lib/gitlab/ci/config/extendable.rb` (`@hash.each_key { … Extendable::Entry.new(key, @hash) }`, `entry.extend! if entry.extensible?`), `extendable/entry.rb` (`extensible?` = `value.is_a?(Hash) && value.key?(:extends)`; `extend!` sets `@context[key] = merged.deep_merge!(value)`, so the key `extends` stays; `extends_keys` = `Array(value.fetch(:extends)).map(&:to_s)`, so a `nil` entry is `''`, an unknown key → `unknown keys in extends`). Keyword validation after the merge: `entry/variables.rb` (`ComposableHash`, any key), `entry/root.rb`, `entry/default.rb` and `entry/workflow.rb` (`validates :config, allowed_keys: ALLOWED_KEYS`, no `extends`). Read at plan time from `gitlab.com/gitlab-org/gitlab` `master` (2026-11-26); the V1b checkpoint's "`variables: {extends: x}` → pipeline error" (`.superpowers/sdd/2026-11-26-v1b/checkpoint-review.md:59`) does not hold for `variables:` (review L15). T34's implementer re-reads the files and records the commit read (pin keeps its own wording, D372).
- Trigger include paths are expanded with the pipeline's variables: GitLab docs "trigger:include" (`include:local` with variables) — the reason L3 composes them.

### D. Behaviour

#### D.1 What V1d-1 adds

Nothing a user sees. Every new item is either called only by tests (share, project, FsFiles, Overlay, splice_end, recorded_tag) or changes the model that only tests read (`evaluate`'s uses and occurrences). The `var` field of `Row` is `None` everywhere.

#### D.2 Why output cannot drift

RUN0 fences the driver (`run.rs`), the toolkit (except `project_files.rs` and its `mod` line) and pin-helm to three named one-line additions; `Plugin::project` is called by nobody outside tests; `Row.var` is `None` in every constructor and skipped in JSON; SNAP0, DRIFT0 and DRIFT prove it per lane and at the joins.

#### D.3 Carry-overs and where they go

Done in V1d-1: D283's group-class disagreement (D360); D308/D309 occurrences and `claimed` (D363–D366, D373); V1b: FS `ProjectFiles` + contract (D357, D358), `Plugin::project` (D350), claiming (D373), occurrences (D363), the run-file-pipeline question (D367), budget cut-off unclaimed (D373), row-44 child side and M4 queue names (D365), every whole-tree walk memoised + budget test (D366), final L3/L4 (D371), checkpoint N (D372); V1c: `ProjectEnv` → `Facts` (D319, T35), `Inputs.image_paths` (D334, T35), join by kind (L9, D369), D339 (T35), frozen tails incl. row 34 (T10), N5 typed ref (D370), N6 (D374), T28 L3 (D368), in-list anchors (D366 B1, T22a, T39a); review findings H1, H2, M4 (D363, D377, D375); owner round 9 model half (D348).
Everything else is placed in `docs/plans/v1d-outline.md` §2–§5 (V1d-2, V1d-3, later; the table of §5).

### E. Scenario coverage

| # | Scenario / property | Check (task) | Planted violation → red |
|---|---|---|---|
| E1 | Plugin defaults | `project_default_is_none` … (T2) | default `Some` |
| E2 | Row var keys (group row, resolve-anyway row) | `var_keys_serialize`, `var_keys_resolved_anyway_only`, `var_none_serializes_nothing` (T3) | no `flatten`; `variable` not skipped when `None` |
| E3 | ProjectFiles contract, `file(id)` | `mem_files_contract` (T4), `mem_get_refuses_stored_dotdot` (T44), `overlay_files_contract` (T8), `fs_files_contract` (T21) | `..` accepted; `.gitignore` bypass |
| E4 | splice_end (block scalars refused) | `splice_end_*`, property `splice_end_appends` (T5, T6) | no escape check; block scalars accepted |
| E5 | recorded_tag (S62 input) | `recorded_tag_*` (T7) | first of two words |
| E6 | Overlay | `overlay_*` (T8) | base served for edited rel |
| E7 | groups, class (D283) | `groups_by_tail_site`, `group_class_strongest` (T9) | class of first use |
| E8 | computed/frozen marks (row 34) | `computed_tail_*`, `frozen_tail_marked` (T10) | computed keyed at use site |
| E9 | rule 1 (S4, row 16) | `rule1_*` (T11) | text instead of artifact |
| E10 | all-off (S16, row 66) | `all_off_only_outcome` (T12), `mixed_off_group_is_not_all_off` (T44) | Off after rule 1 (`any` for `all`) |
| E11 | rule 2, VD11, mixed off (S5, S35, rows 17, 18, 49, 65) | `rule2_*` (T13) | vector order |
| E12 | rule 2b (S20, row 55) | `rule2b_*` (T14) | failed uses in rule 1 |
| E13 | rule 4 (row 35b) | `rule4_*` (T15) | text compare |
| E14 | VD38 order, S12, S25, VD35 styles | `outcomes_in_vd38_order`, `conflict_beats_context`, `context_text`, `styles_differ`, guard `prop_groups_partition` (T16) | Context before Conflict |
| E15 | FsFiles reads; single reader of run files (H3) | `fs_never_reads_run_files`, `fs_get_reads_once`, `fs_file_by_id`, … (T17) | re-read; run files read from disk |
| E16 | FsFiles confinement, `.git`, nested repos, one id per physical file | `fs_refuses_*`, `fs_symlink_to_run_file_is_run_file` (T18a) | no canonical-root check; no ancestor `.git` check |
| E17 | FsFiles open race, FIFO | `fs_refuses_fifo`, `fs_swap_refused`, `fs_open_flags_effective` (T18b) | no fstat comparison |
| E18 | FsFiles caps | `fs_read_cap`, `fs_total_cap`, `read_capped_never_reads_past_cap` (T19) | size check after an unbounded read |
| E19 | FsFiles glob | `fs_glob_*` (T20) | no `.gitignore`; files-only count |
| E20 | job scalar occurrences + B1, per-job binding | `occ_*`, `occ_shared_script_binds_per_job`, `occ_alias_fanout_linear` (T22a) | memo removed; names bound per pipeline |
| E21 | conditional values; fallback read (D377) | `occ_rules_variables_value`, `occ_conditional_name_reads_fallback`, … (T22b) | fallback ignored; `rules[].variables` skipped |
| E22 | top level (hidden keys excluded) | `occ_workflow_rules`, `occ_include_rules`, guard `occ_hidden_top_level_not_scanned` (T23a) | hidden keys scanned |
| E23 | `default:`, legacy keys, include inputs (S13) in job scopes (H1) | `occ_default_*`, `occ_legacy_before_script_every_job`, `occ_include_inputs`, `occ_default_listed_once` (T23b) | `default:` in the global scope; inputs global only |
| E24 | VD36 (S10, S18, S19, rows 52–54) + B3/B4 | `vd36_*` (T24) | no processed set |
| E25 | forwarding texts (row 44, L4) | `fwd_*` (T25) | `yaml_variables: false` ignored |
| E26 | scan cap fail-safe (B2, B3 counted) | `occ_cap_blocks_every_definition`, `occ_cap_counts_reads`, `occ_jobs_times_lists_linear` (T26) | fail-safe emits nothing; B3 not counted |
| E27 | L9 | `job_kinds_are_consts` (T27) | `"IMAGE"` back |
| E28 | T28 L3 (non-verbatim frozen definition) | `tail_check_root_order_independent` (T28) | tail_check in settle |
| E29 | run-file pipelines (`vd3_main_not_run` rewritten) | `no_run_file_pipeline_has_no_uses`, `run_file_in_include_counts` (T29a) | root file only |
| E30 | orphan files (VD61, S51 input) | `orphans_include_their_includes`, `orphans_exclude_files_shared_with_main` (T29b) | orphan root files only |
| E31 | D348 | `no_match_*` (T30) | exact local dropped |
| E32 | N5 | `typed_ref_skipped` (T31) | zero trimming |
| E33 | fallback definitions (D377) | `conditional_use_blocks_fallback_def`, `matrix_use_blocks_fallback_def`, `workflow_rules_fallback` (T32a) | fallback dropped in `expand` |
| E34 | row 44 child, M4 (`trigger_cycle_still_evaluated` `own` changed) | `row44_*`, `forwarded_off` (T32b), `forwarded_name_overlays_globals` (T44) | bindings below job vars; forwarded not overlaid on globals |
| E35 | L3/L4 | `trigger_child_*`, `l4_*` (T33a), `l3_*` (T33b) | literal path kept; composition in the main loop only |
| E36 | checkpoint N | `n_*` (T34) | KEYWORDS skip back |
| E37 | facts/inputs (D319, D334, D339) | `facts_*`, `inputs_*` (T35) | hosts sorted |
| E38 | parse (VD63, `@` in a ref) | `parse_*` (T36a), `parse_include_ref_splits_at_first_computed_at` (T44) | include host from `gitlab_hosts[0]`; split at a textual `@` (T44 plant: `rposition`, the last computed `@`) |
| E39 | location/artifact | `artifact_*`, `location_host_equals_request_host` (T36b) | artifact from the written text |
| E40 | uses_of scopes kept (refactor) | before/after evidence (T38a) | — (refactor) |
| E41 | occurrences wired, row 17, row 44 parent, D377 wired, VD36 across pipelines, budgets with triggers | `row17_*`, `row44_parent_occurrence`, `l4_parent_occurrence_names_cause`, `conditional_reads_fallback_wired`, `vd36_across_pipelines`, `evaluate_occurrence_budget` (T38b) | close per pipeline |
| E42 | claim join + invariant (P-claim) | `join_*` (T39a), `every_dollar_target_claimed`, guard `no_claim_without_dollar` (T39b), `over_budget_claims_configured_image_path` (T44) | join by line; `discover` without image-paths; claim scan with default image paths (E42b) |
| E43 | N6 | `n6_*` (T40) | claim at use line only |
| E44 | model acceptance S1, S3, S7, S10, S12, row 19 | `s1_*` … (T41) | VD36 inverted |
| E45 | model acceptance S4, S5, S18–S20, S25, rows 35b, 44, 65 | `s4_*` … (T42) | forwarding removed |
| E46 | zero drift | ZERO + DRIFT (every lane end, Join 1, T44) | — (a gate, not a test; T44 plants `var: Some` in one constructor → DRIFT red) |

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
T1 also declares in `occur.rs`: `pub(super) enum Child { Read(String), Unread { path: String, cause: String }, Downstream(String) }` with `#[cfg_attr(not(test), allow(dead_code))] // build-up: V1d1.T38b` (B.3). `vars.rs` `Scope` and `Globals` gain `pub fallback: BTreeMap<String, DefId>` (D377; doc and build-up marker `V1d1.T32a`).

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
    /// The group's variable; `None` on use-site rows (V §8), e.g. a
    /// resolve-anyway pin (V §5.9).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variable: Option<String>,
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
6. `file(id)`: for every run file and every file an earlier `get` returned, `file(f.id)` is that file (`std::ptr::eq`); an id no run file and no earlier `get` holds → `None`.

```rust
// in `pub trait ProjectFiles` (T4)
    /// The file with this id: a run file, or one an earlier `get` returned.
    fn file(&self, id: FileId) -> Option<&ProjectFile>;
```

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
            Some(b'|') | Some(b'>') => return Err(NOT_VERBATIM.to_string()), // block (D355)
            _ => tok.len(),                                     // plain (multi-line)
        };
        Ok((at.file, Splice::replace(at.span.start + end, at.span.start + end, with)))
    }
}
// quoted_end: inner = tok[1..len-1]; '"': Err(NOT_VERBATIM) if inner's last 10 bytes hold '\\';
//             '\'': Err(NOT_VERBATIM) if inner ends with "''"; else Ok(len - 1).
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
    fn file(&self, id: FileId) -> Option<&ProjectFile> {
        self.run.iter().find(|f| f.id == id).or_else(|| self.base.file(id))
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
const MAX_TOTAL_BYTES: u64 = 64 << 20;
const MAX_LISTED: usize = 200_000;
const CHUNK: usize = 64;

pub(crate) struct FsFiles {
    root: PathBuf,                                        // canonical
    run: Vec<ProjectFile>,                                // from the pin-core table, never read here
    run_canon: HashMap<PathBuf, usize>,                   // canonical path → run index (no read)
    index: Mutex<HashMap<String, Option<usize>>>,          // rel → slot (None: refused)
    slots: Vec<OnceLock<Box<[OnceLock<ProjectFile>]>>>,    // ⌈MAX_READ_FILES / CHUNK⌉ chunks
    next: AtomicUsize,
    total: AtomicU64,                                     // non-run bytes read
    listing: OnceLock<Option<Vec<String>>>,                // None: truncated
    caps: Caps,
}
impl FsFiles {
    pub(crate) fn new(root: &Path, run: Vec<ProjectFile>) -> io::Result<Self>;
}
// get(rel): run file by rel → Some; lexically refused (absolute, `..`, `.`, empty) → None;
//   index hit → slot; else c = canonicalize(root.join(rel)) (Err → None);
//   !c.starts_with(root) → None; run_canon[c] → that run file;
//   a `.git` component in c below root, or an ancestor dir of c below root holding `.git` → None;
//   m = metadata(c), !m.is_file() → None; k = next.fetch_add(1); k ≥ files cap → slot with
//   Err("more than 1000 files read in one project"); f = open c with O_NOFOLLOW | O_NONBLOCK,
//   fstat(f) not a regular file or (dev, ino) ≠ m's → None; read_capped(f, MAX_FILE_BYTES):
//   > cap → Err("<display> is larger than 4 MiB"); total + len > MAX_TOTAL_BYTES →
//   Err("more than 64 MiB read in one project"); UTF-8 error → Err(text as read_text).
//   The slot is set once (OnceLock::get_or_init) and returned by reference; id = run.len() + k.
// file(id): id < run.len() → run[id]; else the slot id - run.len() if set.
// Flags (custom_flags; no libc/rustix `fs` feature, CARGO0; §L L5):
//   linux, arch with the generic values (x86_64, riscv64, …): O_NOFOLLOW 0o400000, O_NONBLOCK 0o4000
//   linux aarch64/arm/powerpc*: O_NOFOLLOW 0o100000, O_NONBLOCK 0o4000
//   macos: O_NOFOLLOW 0x0100, O_NONBLOCK 0x0004
//   any other target: flags 0 (the (dev, ino) check still refuses a swapped symlink;
//   only a FIFO swapped in during the race could block), documented at the const.
//   `fs_open_flags_effective` proves the values on the test host.
```

#### F.9 Occurrences (T22a–T26)

```rust
pub(super) enum Child { Read(String), Unread { path: String, cause: String }, Downstream(String) }

pub(super) struct Scan {
    occ: Vec<Occurrence>,                        // scalar + forwarding occurrences
    reads: BTreeMap<DefId, BTreeSet<DefId>>,     // F → defs its value reads (all scopes, fallbacks too)
    defs_seen: BTreeSet<DefId>,                  // for the fail-safe
    cut: bool,
    steps: usize,                                // B1–B3 and forwarding, against MAX_OCC_STEPS
}
// Memos (per pipeline, `Rc` kept alive): names of a subtree by `Rc::as_ptr` (B1);
// reads per (F, scope `Rc` pointer) (B3).
// Binding of a listed name in a scope: Def(d) | Raw(d) → d; Unreadable → scope.fallback.get(name)
// (D377); both may emit.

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
pub enum NoMatch {
    #[default]
    Strict,
    #[cfg_attr(not(test), allow(dead_code))] // build-up: V1d-2
    GitLab,
}
// merge.rs:105, once for both arms (plain glob via local_targets l.96, D335 glob l.101):
//   match found {
//       Err(Cause::NoMatch) if no_match == NoMatch::GitLab => {}   // includes nothing
//       Err(cause) => self.broken(&path, cause),
//       Ok(rels) => …
//   }
// roots.rs: unchanged (`edges` already uses unwrap_or_default).
```

#### F.11 Facts and parse (T35, T36a, T36b)

```rust
pub(crate) fn facts_of(env: &ProjectEnv) -> Facts {
    Facts { origin: env.origin.clone(), gitlab_primary: env.gitlab_primary.clone(),
            gitlab_explicit: env.gitlab_explicit, gitlab_hosts: env.gitlab_hosts.clone(),
            registry_image: env.registry_image.clone() }
}

pub enum Parsed {
    Image(ImageRef),
    Component(ComponentParts), // host, project, name, version
    Include { host: String, project: String, reference: String },
}
// Include: the composed value's top-level parts split at the first
// `Part::Computed { name: "@", .. }` (inserted by compose_pair, vars.rs:572-580):
// project = text of the parts before it, reference = text of the parts after it.
```

#### F.12 `project()` (T39a, T39b)

```rust
pub(crate) fn project(files: &dyn ProjectFiles, env: &ProjectEnv, sel: &Selection)
    -> Project<PinTarget> {
    let ev = evaluate(files, &inputs_of(env, sel));
    // targets: BTreeMap<FileId, Vec<PinTarget>> = discover_with(text, &sel.image_paths)
    //   per file of a use (memo; text via files.file(id)); then join(ev.project, &targets)
    //   (T39a); orphans as evaluate set them (T29b).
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

`MemFiles` fixtures inline per test (as `tests/pipeline.rs`, D310); `ProjectEnv { gitlab_primary: "gitlab.com", .. }`; `Selection::from(KindSet::defaults(&KINDS))` (gitlab-ci's kinds; `Selection` has no `Default`, review L1); `outcomes()` renders `(f:l of the group's edit site, [reason text of each outcome])`; uses with `Err` are rendered as `(f:l of the use, [reason])` so the row-44 child side is visible.

### H. Type checking and testing strategy

- **Typechecker first.** T1 (signatures of `build`, module declarations, `Scope.fallback`), T2 (trait, `ProjectEnv`) and T4 (`ProjectFiles::file`) are typechecker-led: every impl and caller must compile before any behaviour test runs. Expected rejections: a missing `type Parsed` in any impl (T2 names them), a `Row` literal without `var` (T3 names the files), a `Scope`/`Globals` literal without `fallback` (T1 names them), a `ProjectFiles` impl without `file` (only `MemFiles` today), `FsFiles` not `Sync` (guard test), `private_interfaces` if `trigger_child` is wider than `Child` (T33a).
- **Unit (pin-core).** `origin.rs`, `files.rs`, `share.rs`, `report.rs`, `plugin.rs` tests: pure, hand-built values; properties `splice_end_appends`, `prop_groups_partition`.
- **Unit (pin-toolkit).** `project_files.rs` on scratch directories (with `.git`) under `.tmp/`; contract via `files_contract`; the per-target open flags proven on the test host (`fs_open_flags_effective`).
- **Pipeline unit (pin-gitlab-ci).** `occur.rs` (inline), `pipeline/mod.rs` (inline: `trigger_child`, the wired budget), `tests/pipeline.rs` (rows), `project.rs` (inline), `tests/project_model.rs` (claim invariant over the fixture corpus, model acceptance).
- **Budget tests.** `steps::budget` (`pipeline/value.rs:121`, `#[cfg(test)]`, so src unit tests only) for B1–B4, `default:` listing, forwarding and the wired evaluate (§K R7).
- **Drift.** ZERO per task; DRIFT per lane end, at Join 1 and T44.
- **Not applicable in V1d-1.** E2E rows, `config show`, README anchors (nothing is wired; V1d-2); NIX runs once at T44 (no packaging change).

### J. Coverage gap (manual, owner-run)

- `FsFiles` on a real large monorepo (listing time, the 200 000-entry cap): measured in V1d-2's e2e timing run (§K R5), not here.
- GitLab ground truth for the forwarding texts and for `extends` on keyword maps: CI Lint on a scratch project (owner, optional; an opt-in oracle would be V1g, outline §5); the plan relies on the sources of §C.1 (the `extends` part read at plan time).
- The open flags (D357) are proven only on the hosts that run the tests (`fs_open_flags_effective`); the values for the other listed targets come from the kernel/libc headers (§F.8).
- `fs_unreadable_is_err` is skipped when the tests run as root.

### K. Risks

- **R1 Existing expectations.** Changed: three `uses.rs` assertions (L9, T27); `vd3_main_not_run` rewritten (D367, T29a; review M8); `trigger_cycle_still_evaluated` case `own` (D365, T32b; review M8). An existing test that asserts `Failed.defs` of a `rules:`/matrix use may gain the fallback (D377, T32a): stop and report. Every other existing test is untouched; a lane that needs another change stops and reports.
- **R2 Lane coupling.** Lane O and Lane M both touch `pipeline` internals; T1 fixes the shared signatures and fields (`build`, `Child`, `Scope.fallback`). A rename in Lane M is a plan bug.
- **R3 Unverified shapes.** `PinTarget::start` = `Site.span.start` (both "token start incl. quotes", from the doc comments) is the claim join's key; T39b's invariant property over the fixture corpus is the proof, and a mismatch stops T39b with a report.
- **R4 Spec texts not fixed by the spec.** Styles (D362), forwarding (D365), N5 (D370), N6 (D374), checkpoint N (D372), the fail-safe (D366), the fallback rule (D377): chosen here; the close-out records them; §L L2 asks main to confirm.
- **R5 Performance.** The occurrence scan adds work per job (now also `default:`/legacy keys per job, bounded by the B1 list); bounded (D366); measured in V1d-2's e2e timing run.
- **R6 Disk.** One shared target directory (`/home/pallon/projects/pin-ci-images/.worktrees/.target-v1d`), `CARGO_INCREMENTAL=0`, targeted tests per task.
- **R7 Walk bounds** (every new walk; budget test named):
  - B1 occurrence subtree lists: memo by `Rc::as_ptr` (per pipeline, `Rc` kept), dedupe `(name, site)` within a list → `occ_alias_fanout_linear` (T22a, with an in-list anchor case).
  - `default:` and legacy keys listed once, bound per job → `occ_default_listed_once` (T23b).
  - B2 per-job iteration + `MAX_OCC_STEPS` fail-safe → `occ_jobs_times_lists_linear`, `occ_cap_blocks_every_definition` (T26).
  - B3 definition reads per `(F, scope)` + `visited`, depth ≤ 64, counted against the cap → `vd36_closure_linear` (T24) (chain of 64), `occ_cap_counts_reads` (T26).
  - B4 VD36 worklist, each definition once → `vd36_closure_linear` (T24) (fan of 1000).
  - forwarding occurrences (trigger jobs × names, T25), forwarded bindings into child scopes (jobs × names, T32b), trigger-path scopes (T33b): ticked → `evaluate_occurrence_budget` (T38b, with 20 trigger jobs forwarding 50 names to a child of 20 jobs).
  - wired evaluate → `evaluate_occurrence_budget` (T38b).
  - `share`: no graph walk; `Reach` is one pass over uses and occurrences; `Composed` trees are bounded by `MAX_PARTS` (V1c) → no budget test, stated here.
  - `FsFiles`: listing capped over every walked entry (`MAX_LISTED`), reads capped (`MAX_READ_FILES`, `MAX_FILE_BYTES`, `MAX_TOTAL_BYTES`) → `fs_glob_truncated_matches_nothing`, `fs_read_cap`, `fs_total_cap`, `read_capped_never_reads_past_cap` (T19, T20).
  - L9 pre-loop forwarded-name map: one pass per built pipeline (already built for L9) → covered by `evaluate_occurrence_budget`.
- **R8 Open flags per target** (D357, review M2). The `O_NOFOLLOW`/`O_NONBLOCK` values are hard-coded per `target_os`/`target_arch` because CARGO0 forbids `libc` or `rustix`'s `fs` feature; a wrong value on an untested target would weaken the check, not break reads (the `(dev, ino)` check stays). `fs_open_flags_effective` proves the values where tests run; §L L5 asks main whether to lift CARGO0 for `rustix/fs` instead.
- **R9 Wider blocking from D377.** A definition shadowed by a conditional binding is now blocked whenever that conditional use fails (rule 2b): more `skipped` rows in V1d-2, all on the safe side; S rows are not affected (none has a `rules:variables` shadow).

### L. Open for main

#### L.1 Decisions

- **L1** [decided, L.1a] D349's key shape: global `strict-resolution` + `plugins.<id>.strict-resolution` (renamed from `strict` on review M9), the cross-key precedence (highest layer wins, plugin key on a tie), flags `--strict-resolution`/`--no-strict-resolution`, env `PIN_TOOLKIT_STRICT_RESOLUTION`, `Class::Guard`. Built in V1d-2 (outline §2 item 3). Alternative if the owner vetoes the name or prefers per-behaviour keys: `plugins.gitlab-ci.include-no-match = "strict" | "gitlab"`.
- **L2** [decided, L.1a] Texts this plan fixes where the spec has none: D362 (styles), D365 (forwarding; row 44 aligned to §6.3's full sentence), D366 (fail-safe), D370 (N5), D372 (checkpoint N), D374 (N6), D373 (internal join failure); added by the T0 fixes: D372's `<key>: extends is not allowed in this keyword`, D377 (fallback rule, no new text). The close-out writes them into V §5.6/§6.3/§6.7/§6.8.
- **L3** [decided, L.1a] D353 moves gitlab-ci's `resolve_use` and the `DynPlugin` pass entry from V1d-1 (backbrief) to V1d-2.
- **L4** [decided, L.1a] Shared `CARGO_TARGET_DIR` for `v1d` and the lane worktrees.
- **L5** [open] Open flags for `FsFiles` (D357, review M2): pin-toolkit depends on `rustix` with features `std`, `process` only (`Cargo.toml:37`), and CARGO0 forbids a Cargo change, so T18b hard-codes `O_NOFOLLOW`/`O_NONBLOCK` per `target_os`/`target_arch` (§F.8) and proves them on the test host. Recommendation: keep the constants (no Cargo change in a zero-drift part). Alternative: allow one CARGO0 exception in T18b, `rustix` feature `fs` (`rustix::fs::openat` with `OFlags::NOFOLLOW | OFlags::NONBLOCK`; no new crate, `Cargo.toml` only), which removes the per-target table and R8.
- **L6** [open, owner veto] The name `strict-resolution` (orchestrator call on review M9). Owner may veto; a veto changes D349 and outline §2 item 3 only (nothing is built in V1d-1).

#### L.1a Orchestrator decisions (2026-11-26)

- L1 accepted, with the rename on review M9 (2026-11-26, after the plan review): the switch is `strict-resolution` (`strict-resolution = true` by default, `plugins.<id>.strict-resolution`, env by K's mechanical mapping, flags `--strict-resolution`/`--no-strict-resolution`); P PN3 ("No `--strict`", warnings → exit code) stays as it is. Orchestrator call; the owner may veto. Matches the owner's wording ("a global flag, overridable per module", notes.md round 9); built in V1d-2.
- L2 accepted; the close-out writes the texts into the spec.
- L3 accepted (D353).
- L4 REVISED (2026-11-27): a shared target dir across worktrees is unsafe (workspace package hashes are path-relative, so lanes overwrite each other's artifacts and tests run against another tree). Each lane uses `.worktrees/.target-v1d-<lane>`; delete it right after the lane is joined.
- Header: `main` = base = `e0fcb09` (V1b and V1c merged by the owner); no rebase at T44.
- H3: the pin-core file table is the only reader of run files (VD43, D291); `FsFiles` takes the run files from it (D357).

- L5 decided (orchestrator, after T0 fixes): enable `rustix` feature `fs` in crates/pin-toolkit/Cargo.toml (one CARGO0 exception in T18b, Cargo.toml only; Cargo.lock must stay unchanged, else stop and report). T18b opens with `rustix::fs` `OFlags::NOFOLLOW | OFlags::NONBLOCK` (via openat or `custom_flags(OFlags::…bits())`), no per-target constant table; R8 and §F.8's table are void. Reason: aarch64-darwin is a release target that tests do not cover, so a wrong hard-coded value would silently weaken the check there.
- L6: `strict-resolution` approved by the owner (2026-11-26).
- **M5 run walk (decision 7, orchestrator):** the run-walk half (ignore files that are links, FIFOs, devices or > 1 MiB: not read, treated as absent with a warning, matching git) is **deferred to V1d-2**. V1d-1 does not ship the interim behaviour on the run path (a symlinked in-repo `.gitignore` gave an error, skipped the directory and exited 2); `walk.rs` matches e0fcb09 byte for byte; the helpers `FsFiles` uses live in `project_files.rs`. `FsFiles`' M5 refusal stays.

#### L.2 Plan review resolution

Review `/home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-26-v1d/plan-review.md` (approve-with-fixes). Every finding applied; two applied with a correction (L7, M2), none kept unchanged.

| Finding | Resolution |
|---|---|
| H1 | applied: T23 → T23a (top level, hidden keys excluded) + T23b (`default:` subtree and legacy keys listed once, bound in every inheriting job scope; `include: inputs:` in the global scope and every job scope); `occ_default_not_scanned_twice` → `occ_default_before_script_job_scope`, planted: `default:` in the global scope; D363 amended. A job that sets the key itself is still bound (superset, only blocks). |
| H2 | applied: (a) T22b scans `rules[].variables`, `parallel.matrix` (and `services[].variables`) values; (b) `Scope.fallback`/`Globals.fallback` declared in T1, filled by new Lane M task T32a (`conditional_use_blocks_fallback_def`, planted: fallback dropped in `expand`), read by occur (T22b `occ_conditional_name_reads_fallback`), wired check in T38b; new D377. |
| H3 | applied (orchestrator: the table is the only reader): T17 `FsFiles::new(root, Vec<ProjectFile>)` never reads run files (`fs_never_reads_run_files` replaces `fs_run_files_in_order`/`fs_run_files_uncapped`); T18a `fs_symlink_to_run_file_is_run_file`; seam in outline §2 item 5; D357 amended; T37 (e), T43 scope. |
| M1 | applied: T18a `fs_refuses_dot_git`, `fs_refuses_nested_repo`; T20 `fs_glob_skips_nested_repo` (`filter_entry`); T43 scope. |
| M2 | applied with a correction: T18b opens with `O_NOFOLLOW \| O_NONBLOCK` and checks fstat `(dev, ino)`; T19 adds `MAX_TOTAL_BYTES` (64 MiB, `fs_total_cap`); T20 counts every walked entry and stops the walk. The flags are per-target constants (CARGO0: `rustix` lacks `fs`), proven by `fs_open_flags_effective`; §L L5, §K R8. |
| M3 | applied: `VarKeys.variable: Option<String>` (T3, §F.3, D356); `var_keys_resolved_anyway_only`; `var_keys_serialize` no longer combines `variable` with `resolved_anyway`. |
| M4 | applied: `orphans: BTreeSet<FileId>` (T2) computed by `evaluate` in new T29b (`orphans_include_their_includes`, `orphans_exclude_files_shared_with_main`); T39b passes it through (`orphans_passed_through`); D375 amended. |
| M5 | applied: `ProjectFiles::file(id)` in T4 (contract case 6), `Overlay` (T8), `FsFiles` (T17); T39b reads texts through it; D358 amended. |
| M6 | applied (first option): T6 refuses block scalars (`splice_end_block_refused`), T7 `recorded_tag_none_for_block_scalar`; D355 amended (V §5.4 step 4a rev. 7 L5 supersedes rev. 6's §15 freedom); T46 notes it in V §5.4. |
| M7 | applied: composition only in `child_rels` (pre-loop and main loop, throwaway `Defs`), T33b; `roots.rs` dropped from T33 and Lane M; D371 amended. |
| M8 | applied: T29a names and rewrites `vd3_main_not_run`; T32b names `trigger_cycle_still_evaluated` (case `own`); §K R1. |
| M9 | applied per orchestrator: `strict-resolution` (D349, §L L1/L6, L.1a, outline §2 items 3 and 20); PN3 unchanged; owner may veto. |
| M10 | applied: T39b selects targets as the existing claim tests do (HelmOci excluded, IncludeRef by `value \|\| project`), iterates fixture files, adds the inline image-paths input on which the planted violation goes red. |
| L1 | applied: T2 RED and §G.2 use `Selection::from(KindSet::defaults(..))`; "do not add `Default`". |
| L2 | applied: `evaluate_occurrence_budget` in `pipeline/mod.rs` tests (T38b); Invariants and the Lane O header state where budget tests live and when budgets start. |
| L3 | applied: ticks in T25, T32b, T33b; B3 counted (T24, T26 `occ_cap_counts_reads`); memo lifetime rule in Invariants and D366; `evaluate_occurrence_budget` covers trigger jobs and a child. |
| L4 | applied: B1 wording in T22a and D366; `occ_shared_script_binds_per_job`; in-list-anchor case in `occ_alias_fanout_linear`. |
| L5 | applied: T28 fixture `X: "a\u0031"` in a conditionally included file; expectation corrected (both orders `Ok`, frozen). |
| L6 | applied: T30 handles `Err(Cause::NoMatch)` once at `merge.rs:105`; `roots.rs` unchanged; `NoMatch::GitLab` carries the `build-up: V1d-2` marker; §F.10. |
| L7 | applied with a correction: T33 pre-split (T33a `trigger_child`, T33b `child_rels`); `trigger_child` is private, not `pub(super)`: in `pipeline/mod.rs`, `pub(super)` is crate-wide and would still trip `private_interfaces`. |
| L8 | applied: `discover.rs` added to T36a and Lane P; the include split uses `compose_pair`'s `@` part, never a textual `@` (`parse_include_ref_with_at`); T36 split into T36a/T36b to stay ≤ 50 lines. |
| L9 | applied: T23a excludes hidden keys (`occ_hidden_top_level_not_scanned`). |
| L10 | applied: T19 `read_capped` with a counting reader over `io::repeat` that panics past the cap; T18b runs `get` in a thread with `recv_timeout(1 s)`. |
| L11 | applied: scratch roots hold `.git` (Lane T header, T21); `.ignore(false)` (T20, `fs_glob_ignores_dot_ignore`); the third copy of the walk options is noted (T20, outline §5). |
| L12 | applied: header and Invariants (`main` = `e0fcb09`, no rebase; T44), target dir `/home/pallon/projects/pin-ci-images/.worktrees/.target-v1d` in the Invariants = §L.1a. |
| L13 | applied: outline §5 rows for `Walker::new` (V1g or the milestone that lifts SCAN0) and the GitLab ground truth (owner-run; an opt-in oracle is V1g); T46 records `D330 amended`. |
| L14 | applied: T38 → T38a (refactor: `uses_of` keeps `Rc<Scope>`s) + T38b (wiring). |
| L15 | applied and checked at plan time (§C.1): GitLab merges `variables:` with `extends` (the key stays); other keyword maps reject `extends` → pipeline error (T34 `n_default_extends_error`); D372 amended. |
| L16 | applied: T8's `overlay_files_contract` leaks the base (`Box::leak`). |
| Nit guards | applied: guards named in T16, T22a, T23a, T25, T39b; T41/T42 called acceptance tests (Invariants). |
| Nit §A offsets | applied in §A.2. |
| Nit `tail_check` `as_seen` | applied: outline §5 note for V1e-1. |
| Nit OL §3 rows 87, 88 | applied: outline §3 acceptance. |
| Nit `UseAt` `external` | applied: outline §5 (V1e-1 adds `"external": true`). |

New decisions: D377 (fallback definitions). Amended: D349, D355, D356, D357, D358, D363, D366, D371, D372, D375. Free: D378, D379 (D378 taken in T37, D379 in T43 M1; T43 amends D357, D361, D366, D373).

#### L.3 Checkpoint review resolution (T37)

Review `/home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-26-v1d/checkpoint-review.md` (fixes-first). Fix commits `V1d1.T37 fix: <ids>` (RED first, each ≤ 50 production lines); zero drift held (no snapshot change, RUN0 fence intact).

| Finding | Resolution |
|---|---|
| H1 fallback reads not transitive | Applied (`eb769d5`): a fallback is composed as a nested `Def` (`vars::nested`), so what its value reads lands in `st.read` / `Failed.defs`. D377 amended. |
| H2 rule-4 text repeats the written string | Applied (`30bd282`): entries are the composed ref, one per distinct artifact. D361 amended. |
| M1 use-site groups ignore failed, dropped, `off` uses of the site | Applied (`b533b38`), orchestrator's safe side: new **D378** (failed use → rule 2b's text, `Unresolvable`; dropped/`off` use → rule 2's text, `AlsoUsed`). |
| M2 context-file ids overlap global run ids | Applied (`3518b2d`): `FsFiles::new(root, run, first_free)`; ids of files read here start at `max(first_free, max run id + 1)`. D357 and outline §2 item 5 amended (V1d-2 passes the table length). |
| M3 `MAX_OCC_STEPS` cost | Applied (`ececc5b`): each value lexed once per definition, a binding without a name costs no step, one step per name; cap stays 2M. `occ_cap_blocks_every_definition` now reaches the cap through 20 list entries (it relied on binding ticks). D366 amended. |
| L1 one entry per artifact | Applied (`30bd282`, with H2): rules 1 and 4. D361 amended. |
| L2 use-site group in a context file | Applied (`22540c5`): `Context` outcome `the reference is in <f>, which is not in this run's files`. |
| L3 symlink / non-UTF-8 asymmetry | Applied (`304f2c4`), orchestrator decision: `get` refuses any rel whose canonical path ≠ `root.join(rel)`; listing keeps symlinks and lossy non-UTF-8 names. D357 amended (reverses the served in-root alias). |
| L4 hard-linked alias of a run file | Applied (`304f2c4`): run files matched by `(dev, ino)` (metadata at construction, no read), replacing the canonical-path map. D357 amended. |
| L5 `Overlay::get` alias returns unedited copy | Applied (`2d4baac`): a base hit with a run file's id maps to the overlay's copy; test with an aliasing base. |
| L6 overlay untick'd | Applied (`349bfc3`): `vars::overlay` ticks per binding (test-only). `jobs_share_rules_linear`'s budget gains `j × m` (each job's scope takes the m rule names; still catches the quadratic `j × k × m`). D366 amended. |
| L7 rule 4 drops `off` uses | Applied (`b533b38`, with M1): rule 4 keeps comparing non-`off` uses (D361 now says so); an `off` use at the site blocks by D378. |
| N1 `alpine` vs `alpine:latest` | Kept: no two uses with one tail leaf can spell them differently; normalising would be dead code. Close-out note. |
| N2 group mark from first use | Applied (`22540c5`): first `Some`. |
| N3 `def_of` linear scan | Applied (`22540c5`): O(1) by index (`DefId == index` checked), scan as fallback. |
| N4 occur.rs/mod.rs nits | Applied (`74aac28`): `_defs` removed from `occur::forwarding` (T38b calls it without `Defs`); `configs` is a `Vec<&Value>`; `forwards` replaced by `structure::forwards_variables`; `started_by` runs once per pipeline (kept from the pre-loop, recomputed only if missing). |
| N5 `#![cfg(unix)]` | Applied (docs): outline §2 item 5 says the seam is cfg-gated with a non-unix behaviour. |
| N6 `job_scope` clones globals per job | Kept (pre-existing V1c): added to T43's scope. |
| N7 dropped `Err` use blocks via rule 2b's text | Kept: blocks either way; rule 2b's text names the real cause. |
| N8 `Seen.artifact = None` spurious conflict | Kept (safe side): V1d-2's pass supplies `artifact` for every parsed use. |

#### L.4 Security review resolution (T43)

Review `.superpowers/sdd/2026-11-26-v1d/security-review.md`. Fix commits `V1d1.T43 fix: <id>` (RED first); zero drift held (no snapshot changed, RUN0 fence intact; the run path is unchanged: the M5 run-walk wiring is deferred to V1d-2, decision 7, see below).

| Finding | Resolution |
|---|---|
| H1 definition group compares only the readers of its first use | Applied (`dac0621`, `e34ed9c`): rule 1 over every definition at the edit site; rules 2b/2 and D378 over every reader of the site. |
| M1 a conditional include hides a definition a job may read | Applied (`364c789`, `582aa5f`): new **D379**. |
| M2 no project-wide work or memory bound | Applied (`a47b391` `6cfcdd0` `1e623c4` `2c292fa` `b4946ee` `66b2807` `282b7bb` `a98d75c` `b00f0b9` `dd9973a` `de54707` `b993231` `8c4bf9c` `cdce9ec` `af10719` `2f39b03`): D366 amended (budget, calibration), D373 amended (cut-off claims every `$` target). |
| M3 `internal: no file target` from ordinary YAML | Applied (`cbf1ea6`): policy skip `no editable position: the value comes from an anchor or !reference`; D373 amended. |
| M4 one file-derived text copied into many reasons | Applied (`4f28933`): clip 64 / 200 with `…`; D361 amended. |
| M5 ignore files read through symlinks and unbounded | Applied (`c0a5618`, `cc8e819`, `5504fe4`, `5f2655a`): `FsFiles` and the run walk; D357 amended. **Run walk deferred to V1d-2 (decision 7, T45 fix `V1d1.T45 fix: M5 run walk deferred to V1d-2 (decision 7)`):** the run walk (`walk.rs`) is e0fcb09 in V1d-1; the interim error-and-exit-2 wiring of `5504fe4`/`5f2655a` is removed from the run path. `FsFiles` keeps its M5 refusal (`unsafe_ignore`, `unsafe_ignore_up`, `IGNORE_MAX`, `refused`; moved to `project_files.rs`, which RUN0 excludes). Recorded in outline V1d-2 task 20 (README "Behaviour changes"). |
| L1 window between the confinement check and the open | Applied (`926bcf9`): per-segment `openat`; D357 amended. |
| L2 entries in a document GitLab does not read stay unclaimed | Applied (`57d0359`): `entry_uses_of` also reads the non-config documents; their entries are uses that fail with `document N of f is not read by GitLab`. Test: `every_dollar_target_claimed` gains `inline-doc2.yml`. |
| L3 linear run-file lookups | Applied (`7d9e6a0`): `HashMap` rel → index and id → index; test `run_file_lookup_is_not_quadratic`. |
| N1 claim invariant | Holds apart from L2 and the `MAX_INCLUDES` cut-offs. **V1d-2:** a literal per-file target that `image-paths` declares on a definition (`variables.TOOLS_IMAGE: reg/tools:1.0`, read by `image: $TOOLS_IMAGE`) stays unclaimed (D376) while the definition group edits the same scalar; the overlap rule (spec §5.6 item 5) must treat same-span **and touching** splices (an insertion at `end`) as overlapping. RED for V1d-2: `image_paths_literal_def_one_edit`. |
| N2 escaping | No V1d-1 sink is unescaped. V1d-2 must pass the VD30 suffix (`$NAME used at f:l…`) and `uses` through `term::escape`. |
| N3 T37 fixes | Verified. |
| N4 settings, CI/CD and dotenv variables outrank YAML definitions | Spec-level limit, outside V1d-1: the model treats a YAML definition as what a job reads. The close-out names it. |

Residuals (open, none blocks V1d-2):

- **M5 TOCTOU:** a window between the stat check of an ignore file and the `ignore` crate's open; it needs a live local writer.
- **M5 `.git` file:** a `.git` *file* whose `gitdir:` points to `info/exclude` is read by the `ignore` crate (non-git sources only; git refuses to commit `.git`).
- **M5 global excludes** belong to the host (`core.excludesFile`) and are read as git reads them.
- **T45 M-4 listing limits:** the `FsFiles` listing omits tracked-but-ignored files (`git add -f`), which GitLab reads, and honours the host's `core.excludesFile` and `.git/info/exclude`; a glob may then miss a file GitLab includes. Listing through the git index is a V1d-2 option (outline §5).
- **T45 H-1 residual PI:** an alias of a **use** site (`a: {image: &i "$REG/app:1.0"}`, `b: {parallel: {matrix: [{IMG: [*i]}]}}`) is no occurrence (occurrences belong to definitions); V1d-2's overlap/post-check must catch it (outline §5).
- **M2:** parsing one file (`pin_core::yaml::tree`) is outside the meter; `reserve` bounds it (a node per two bytes). `FsFiles::glob` is not memoised per pattern (a cached listing, one regex match per entry).
- **M2 limit:** a single file above ≈ 1.25 MB is refused at the cap (GitLab's own limit is 2 MB per file).
- **L2 kind:** a non-config document's include entry keeps its `include`/`component` use kind and a policy `Err`; no edit is ever made there.

### Final review resolution (T45)

Review `.superpowers/sdd/2026-11-26-v1d/final-review.md` (fixes-first). Fix commits `V1d1.T45 fix: <id>` (RED first); zero drift held (no snapshot changed; model-only changes, the run path untouched). Report `.tmp/v1d-final-fix-report.md`.

| Finding | Resolution |
|---|---|
| H-1 alias / `!reference` of a definition's scalar read outside `variables:` | Applied (`d88f942`): `Defs::at_site`; a scalar at a definition's value site is an occurrence (D363 amended T45). REDs `alias_read_by_matrix_blocks`, `alias_read_by_rules_variables_blocks`, `alias_read_by_services_variables_blocks`, `reference_read_by_script_blocks`, `alias_read_by_include_inputs_blocks`; control `alias_between_definitions_stays_pinned`. Residual PI (an alias of a **use** site, not a definition) → outline §5. |
| H-2 conditional override of a reader | Applied (`abc1e88`): `Shadowed.values` scanned as occurrences, sequences included (D379 amended T45). REDs `conditional_override_reader_blocks` (IMAGE/VERSION and PD), `conditional_override_script_reader_blocks` (PE). The probe shape was corrected: the including file's own keys win, so the override comes from a later include. |
| M-1 glob includes outside the budget | Applied (`976eb90`): `Loader::glob` memo per pattern, charged by `Globbed.scanned` (D366 amended T45). RED `glob_includes_are_metered` (1000 roots × 150 globs: 300,150 calls, 204 s debug → ≤ 150 calls, 2.9 s). The compiled-regex cache in `FsFiles` is moot with the memo. |
| M-2 budget false positive on extends-heavy configs | Option (d) (orchestrator): `MAX_UNITS` stays 2.5 M; calibration, the ≈ 0.93 MB limit and the corrected headroom claim in D366 amended T45; guard `extends_heavy_project_fits_half_the_budget`; memory-honest units and `[limits] project-units` are a binding V1d-2 row; the README limits note comes with V1d-2. Found while measuring and fixed (`4a30775`): `resolve_refs`/`apply_default` copied past the cap (7.34 M units / 747 MB at the 2.5 M cap → 2.50 M / 373 MB); RED `merge_fanout_stops_at_the_cap`. |
| M-3 no project-level cut-off signal | Applied (`3538f59`): `Project.exceeded` (D373 amended T45); RED `project_reports_over`; outline §2 item 10 amended. |
| M-4 `glob` cannot say incomplete | Applied (`bab5e80`): `Globbed.incomplete`, `Cause::Incomplete` in both modes (D357/D348 amended T45). REDs `fs_glob_reports_incomplete`, `incomplete_glob_is_broken`. Tracked-but-ignored files and host excludes: §L limit (listing via git is larger than 50 lines). |
| Review of T45 (`.tmp/review-t45.md`, fixes-first) R-1, R-2 | Applied (`27e1c8c`). R-1: a replaced value under a template, `default:` or a legacy key is read in the global scope **and** every job's; a replaced `extends` or `!reference` (whose reads the scan cannot list) gates the pipeline (`a conditionally included file (<rel>) replaces an extends or !reference`, every use fails with its definitions). REDs `conditional_template_override_blocks_job_var` (P1), `conditional_reference_override_blocks` (P3), guard `conditional_job_override_reads_job_scope`. R-2: `Cause::Incomplete(hits)`; `roots::edges` keeps the hits as edges, so they are no Orphan roots; RED `incomplete_glob_does_not_orphan` (P7). R-3 (pre-existing: a conditional include that **adds** a binding), R-4 (`at_site` order: definitions registered by a later pipeline), R-6 (unsafe-`.gitignore` → `incomplete` untested): binding V1d-2 rows (outline §5). |
| L-1 N6 guard vacuous | Applied (`e306660`): `job_scope_shares_globals` asserts `Rc::ptr_eq` of the base and one own binding; the J×G-copy plant turns it red. |
| L-2 M5 vs git on in-repo links | Orchestrator decision (warning, treated as absent, no exit 2, no directory skip; `walk.rs` and `FsFiles`) **not built in T45**: it needs our own per-directory ignore matching in place of the `ignore` crate's (> 50 lines, two walkers, request cap). Binding V1d-2 outline row; D357's M5 text stands until then. |
| L-3 outline carry-overs | Applied: N1, N2, M4-clip, N4, the M2/M5 residuals, the T45 rows; "D378, D379 free" fixed. |
| L-4 per-file limit below GitLab's | Folded into the V1d-2 limits row and README note. |
| N-1 doc comment on the wrong test | Applied (`e306660`). |
| N-2 stray `.snap.new` | Not in this worktree (`v1d-fix` is clean); remove it from `.worktrees/v1d` at the join. |


### M. Suggested batches (≤ 6 tasks each)

| Batch | Tasks | Notes |
|---|---|---|
| 1 | T0 | plan review; amendments before T1 (done: §L.2) |
| 2 | T1, T2, T3, T4 | Lane 0, serial; then Fork 1 (GATE, DRIFT) |
| 3 | T5, T9, T17, T22a, T27, T35 | first task of each lane |
| 4 | T6, T10, T18a, T22b, T28, T36a | |
| 5 | T7, T11, T18b, T23a, T29a, T36b | Lane P ends (V_GL, DRIFT) |
| 6 | T8, T12, T19, T23b, T29b | Lane C ends |
| 7 | T13, T20, T24, T30 | |
| 8 | T14, T21, T25, T31 | Lane T ends |
| 9 | T15, T26, T32a | Lane O ends |
| 10 | T16, T32b | Lane S ends |
| 11 | T33a | Lane M |
| 12 | T33b | Lane M |
| 13 | T34 | Lane M ends; then Join 1 (GATE, DRIFT) |
| 14 | T37 | checkpoint; fixes |
| 15 | T38a, T38b, T39a, T39b | serial |
| 16 | T40, T41, T42, T43 | serial; security review |
| 17 | T44, T45, T46 | acceptance, final review, close-out |

#### Orchestrator notes — Lane 0 (2026-11-26)

Lane 0 deviations 1–4 (.tmp/v1d-0-report.md) accepted: (1) `#[allow(dead_code)]` with build-up markers on `occur::Child`/`fallback`; (2) the skip_sites KNOWN_MENTIONS 14→15 placeholder for the `resolve_use` default (D238 test built for exactly this); (3) 13 `Row` literals; (4) the T4 planted violation is the `.gitignore` bypass; `get`/`file` return the run file itself (`ptr::eq`). Lanes C (Overlay) and T (FsFiles) must serve their own `run_files()` entries from `get` and `file`.
