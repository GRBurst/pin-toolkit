# Plan: v1b-pipeline-merge
<!-- task-router plan v1. Edit only checkboxes; change the plan with amend_plan. -->

Request: Implement milestone V1b of the approved variable-resolution design. Scope (authoritative): V §15.1 row 8 (docs/superpowers/specs/2026-11-12-variable-resolution-design.md l.2587): pipeline files, roots, local includes, merge, structure (V §6.1 local part, §6.2). Acceptance is the pipeline unit for §6.8 rows 1–12, 20, 26–29, 40–42, 46 and 47. Also read: V §5.1–§5.4 (vocabulary, origin types, `ProjectFiles`, the project pass), §5.8, §6.3–§6.7 (only as far as the rows need them), §7, §10 (pipeline unit), §15, §15.1 intro, VD3–VD6, VD12, VD25, VD27, VD29, VD42, VD51, VD56. Main spec docs/superpowers/specs/2026-11-09-pin-toolkit-design.md: §6.3 and §6.9 "As built (V1a)", §12 up to D293, §14.1 V1a close-out (follow-ups L5 and N2). The owner notes (.superpowers/sdd/2026-11-12-variables/notes.md) and the open-questions answers (docs/superpowers/specs/2026-11-19-pin-toolkit-open-questions-answered.md) add nothing V1b-specific beyond "one project pass per git repo" and "variables never cross repos".

Main decided the following (backbrief A1–A7, 2026-11-26):
- A1: V1b builds a `vars` core, because rows 1, 3, 11, 12, 20, 26 and 27 need compositions. The exact boundary with V1c is D294. V1c only adds to the core, and the close-out edits V §15.1 rows 8 and 9 to match.
- A2: nothing is wired (D295). V1b is not user-visible: zero drift, DRIFT and SNAP0 stay gates, and there is no README task.
- A3: external includes are "not followed in this version" until V1e-1 (D301).
- A4: T1 first re-records the drift harness at BASE `159097a` in a temporary worktree, more compactly and with zero coverage loss (D311). If the test code does not compile there, T1 stops and reports.
- A5: the N2 tree_parity refactor is in scope (D312).
- A6: the row fixtures are inline `MemFiles` (D310; a recorded deviation from V §10's wording).
- A7: every GitLab semantic cites its source (§C.1 [G1]–[G7]).

Branch and review status:
- V1b starts from V1a's tip `972e002` (`V1a.T23:`).
- Worktree: /home/pallon/projects/pin-ci-images/.worktrees/v1b (branch `v1b`).
- A fresh Opus plan review (T0) comes before T1.
Invariants:
  - Cargo env for every verify: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH`. Nix env: `export XDG_CACHE_HOME=/home/pallon/projects/pin-ci-images/.tmp/nixcache`. Commits:
    - `B=$(git rev-list -1 --grep='^V1a.T23:' HEAD)`: V1b's start.
    - `B0=$(git rev-list -1 --grep='^M-R.T37 fix:' HEAD)`: BASE, `159097a`, the zero-drift baseline of V §15.1.
    - `B1=$(git rev-list -1 --grep='^V1b.T1:' HEAD)`: the compact drift harness commit, D311.
  - Two commands per task. `check:` is **grep-only** (the router's check env has no cargo); it proves that the named tests and symbols exist. `verify:` is what the implementer runs before the commit, and its output is quoted in the commit body. Abbreviations:
    - V_CORE = `cargo test -p pin-core --all-features && cargo test -p pin-core --no-default-features && cargo clippy -p pin-core --all-targets --all-features -- -D warnings && cargo clippy -p pin-core --no-default-features --all-targets -- -D warnings`.
    - V_GL = `INSTA_UPDATE=no cargo test -p pin-gitlab-ci && cargo clippy -p pin-gitlab-ci --all-targets -- -D warnings`. V_HELM = the same for `pin-helm`.
    - V_TK = `INSTA_UPDATE=no cargo test -p pin-toolkit && cargo test -p pin-toolkit --no-default-features && cargo clippy -p pin-toolkit --all-targets -- -D warnings`. LEGS = V_TK plus `cargo test -p pin-toolkit --no-default-features --features gitlab-ci` and the same with `--features helm`.
    - BUILDS = `cargo build -p pin-toolkit && cargo build -p pin-toolkit --no-default-features && cargo build -p pin-toolkit --no-default-features --features gitlab-ci && cargo build -p pin-toolkit --no-default-features --features helm`.
    - DRIFT = `INSTA_UPDATE=no cargo test -p pin-toolkit --test drift`.
    - SNAP0 = `test -z "$(git diff --no-renames --name-only --diff-filter=MD "$B1" -- '*.snap')" && test -z "$(find crates -name '*.snap.new' -not -path '*/target/*')"`. New snapshot files are allowed, but V1b adds none outside T1.
    - DRIFT0 = `git diff --quiet "$B1" -- crates/pin-toolkit/tests/drift.rs`. The compact harness is frozen after T1.
    - CARGO0 = `git diff --quiet "$B" -- Cargo.lock '*Cargo.toml'`. No new crate dependency and no feature change.
    - SCAN0 = `git diff --quiet "$B" -- crates/pin-core/src/yaml.rs crates/pin-core/src/yaml/tree.rs`. scan and tree are untouched.
    - DISC0 = `test -z "$(git diff -U0 "$B" -- crates/pin-gitlab-ci/src/discover.rs | grep -E '^[-+]' | grep -vE '^(\+\+\+|---) ' | grep -vE '^[-+](pub\(crate\) )?fn image_kind\(p: &\[PathSeg\]\) -> Option<&.static str> \{$')"`. The only change is `image_kind` becoming `pub(crate)` (T25).
    - WIRE0 = `git diff --quiet "$B" -- crates/pin-core/src/run.rs crates/pin-toolkit/src crates/pin-helm/src && test -z "$(git diff -U0 "$B" -- crates/pin-core/src/plugin.rs | grep -E '^[-+]' | grep -vE '^(\+\+\+|---) ' | grep -vE '^\+pub use crate::files::\{ProjectFile, ProjectFiles\};$')"`. Nothing is wired (D295): run_project, the toolkit and helm are untouched, and plugin.rs gains only the re-export.
    - LIB0 = `git diff --quiet "$B" -- crates/pin-gitlab-ci/src/policy.rs crates/pin-gitlab-ci/src/script.rs crates/pin-gitlab-ci/src/shell.rs 'crates/pin-gitlab-ci/src/helm_*.rs' && test -z "$(git diff -U0 "$B" -- crates/pin-gitlab-ci/src/lib.rs | grep -E '^[-+]' | grep -vE '^(\+\+\+|---) ' | grep -vE '^\+pub mod (pipeline|vars);$')"`. Only the two `pub mod` lines may change in pin-gitlab-ci's lib.rs (L12).
    - Greps (H1): a `check:` greps a prefix that survives rustfmt (≤ 100 columns with indentation), never a whole multi-parameter signature.
    - GATE = `bash scripts/gate.sh`. NIX = `bash scripts/nix-check.sh`.
  - One commit per task, `git -c commit.gpgsign=false commit`, message `V1b.Tn: <summary>`.
  - Lanes (§B.3). Lane 0 (T0–T2) is serial and first, on `v1b`. Fork 1 runs two lanes in parallel, each in its own worktree with a branch off `v1b` after T2:
    - Lane A (T3–T5, pin-core `files`, `MemFiles`, parity helper): `.worktrees/v1b-a`.
    - Lane B (T6–T9, `pipeline/value.rs`, the `vars` lexer and `Computed`): `.worktrees/v1b-b`.

    Join 1: the orchestrator merges both, runs GATE and DRIFT, and removes the lane worktrees and branches. Fork 2 then runs three lanes off `v1b`:
    - Lane D (T10–T14, `pipeline/{include,load,merge,roots}.rs`): `.worktrees/v1b-d`.
    - Lane E (T15–T17, `pipeline/structure.rs`): `.worktrees/v1b-e`.
    - Lane F (T18–T20, `vars.rs`): `.worktrees/v1b-f`.

    Join 2 is the same as Join 1. Then come T21 (checkpoint) and the serial wiring T22–T25 on `v1b`, then T26–T28.
  - RED first. Add each new symbol as a stub that is free of `todo!()` (`Value::Opaque`, `Vec::new()`, `None`, `Map::default()`, `Err(Cause::NotFound)`, `Evaluated::default()`) so that the new tests compile and fail on an assertion. A test marked "guard (green at RED)" pins behaviour that already exists, and its planted violation is its red. The commit body carries "red seen: <test>: <failure>" and "planted: <what> -> red seen". A refactor task carries before/after evidence instead: the same test names and counts pass before and after, plus SNAP0.
  - **Zero drift (A2, D295).** V1b changes no existing insta snapshot and no existing test. The exceptions are T1 (the drift harness, D311) and T5 (the two `tree_parity.rs` files shrink to calls of the shared helper, D312), and each names its reason. Every task from T2 on runs SNAP0, CARGO0, WIRE0 and LIB0 (L12). Every pin-core task, both Joins and T26 run DRIFT and DRIFT0. Nothing reaches the binary: run_project, the toolkit and helm are byte-identical to `$B` (WIRE0).
  - **Re-baselining** (D311). A drift snapshot is never re-accepted at a V1b code state. If a T1 snapshot or drift.rs needs a fix, the lane stops and the orchestrator decides. The fix is recorded at BASE in a temporary worktree by the §B.4 procedure and committed as `V1b.T1: re-record <reason>`, which moves B1. The fix is cherry-picked into every live lane before its next task.
  - Tests write only under `$CARGO_MANIFEST_DIR/.tmp/` (T1's corpus, via `support::group`), never /tmp. The T1 base worktree lives under `.worktrees/`. The pipeline unit is pure (in-memory `MemFiles`): no I/O, no network, no sleeps.
  - Layering: `origin` and `files` are pure and ungated. `MemFiles` and `test_support` build only under `test-support` (`test_support` also needs `yaml`). `pipeline` and `vars` are pure (no I/O; reads go through `ProjectFiles`). pin-core never prints. No `unsafe`. No new crate dependency (CARGO0; `regex` is already a pin-core dependency).
  - Build-up allowance (D314). From T2 to T24, `pipeline/mod.rs` and `vars.rs` carry `#![cfg_attr(not(test), allow(dead_code))]`, because the lane pieces are `pub(crate)` and stay unused until `evaluate` calls them. T25 removes both lines.
  - Size: each task estimates its production code lines (doc comments not counted), and no task exceeds 50.

### Plan review fixes (T0)

Applied from the review `.superpowers/sdd/2026-11-26-v1b/plan-review.md` (not committed; path as in T0). Every finding has an edit or a decision. §6-L2 is the whole-pipeline rule (D315, owner-approved 2026-11-26). Section names below refer to the review.

| Id | Where in this plan | Change |
|---|---|---|
| H1 | Invariants; T2, T19, T24 checks | rustfmt-stable greps (`pub fn new($`, `pub(crate) fn compose($`, `) -> Result<Composed, Failed> {`); T24 greps `include.rs`; a `check:` greps a prefix ≤ 100 columns |
| M1 | D294; T9, T18, T19, T23; F.6, F.8; D.3 | `Computed::get` returns an owned `Option<Result<String, Skip>>`; named hooks (a) `unsupported_text`, (b) `Binding::Raw` (V1c), (c) `ScopeCtx { frozen, display }` in `read_binding`/`global_bindings`/`job_scope`, (d) `Env::new`, (e) the row-13 check after `finish` |
| M2 | T15, T16; F.7; G.2 row28; §E | memo `(value, hops)`; checks `ancestors + hops > 11` (references: `chain + hops > 10`) on every visit; bases-first and job-first planted cases |
| M3 | T12, T13, T14; D300; §C.1 [G8] | a glob drops its local includer (`location_expander.rb`); `local_targets(…, includer)`; tests `glob_skips_its_includer`, `explicit_self_include_is_cycle` |
| M4 | G.2 `child_pipeline_is_root`; T24; D.3 | the parent defines no name the child reads (VD19: the forwarded value wins); V1d owns the forwarding rule |
| M5 | T17, T22; D306 | trigger jobs take no `default:` and have no uses; `trigger_job_takes_no_default`, `trigger_job_has_no_uses` |
| M6 | T20; D316; §K R4 | expansion budget, 10 000 parts or 64 KiB, class unknown-value; `compose_budget` (2^16 and 2^40 chains) |
| M7 | T12; T24; §E | `render` (every §F.4 text) owned by T12 with `render_every_cause`; T24 greps `include.rs` |
| L1 | T10; D317; V §6.1 (T28) | header = document 0 is a map with `spec` and ≥ 2 documents; config = last piece; tests for sibling keys, single spec-only doc, `ci-multidoc.yml` |
| L2 | T12 | include paths lex `%NAME%` (`lex(path, true)`); `local_targets_percent_name` |
| L3 | T17 | `image:` null takes the default; `default_null_image_takes_default` |
| L4 | T8, T16; D305 | `!reference` form check (flow or block sequence); `false` is not found; item types are a §J residual; `reference_tag_forms` |
| L5 | T18; §C.1 [G2]; T3 | a `Broken` or non-map global `variables:`; `repository_spec.rb` l.1689 cited; `glob_double_star_root_level` |
| L6 | T25 | blanket `allow(dead_code)` replaced by targeted allows with reasons; the grep checks the blanket line only |
| L7 | D308; D.3 | a walked file that no pipeline merges has no uses; V1d must not assume coverage there |
| L8 | T6; B.3 | `#[cfg(test)] parse_map` in value.rs; lanes D–F never edit value.rs |
| L9 | T24; D303 | pre-pass of trigger children before classifying; `child_of_orphan_is_child` |
| L10 | §L L7, L10; D305; D306; §J | wording and citations (§L L7 budget rule; D306 `InheritError`; D305 no GitLab resolver limit) |
| L11 | §L L11; T28 | a new item for main or the owner; T28's row-9 wording waits for it |
| L12 | Invariants (LIB0) | LIB0 runs in every task from T2 on |
| §6-L2 | §L L2; D304, D305, D307, D315; F.8; T15, T23; V §6.2 | `extends` and `!reference` errors skip the whole pipeline (owner-approved 2026-11-26) |
| N1 | T1; B.4 R3 | five corpus fixtures and `Cargo.lock` in the equality list; "R6" → "R3" |
| N2 | T1 | line counts compared first; messages name the failing record |
| N3 | T5 | the moved test lines are accepted explicitly (the budget counts new lines) |
| N4 | D299 | merge-key edge cases documented as residuals (§J) |
| N5 | D300 | `.`/empty segments followed (lenient); residual |
| N6 | D307; T20; G.2 row20 | `variable cycle` is class `policy`, as `extends` circularity |
| N7 | B.4 | weighed and rejected (A4 stays) |
| N8 | T25 | the inline case `hidden_template_own_scope` is the required RED |
| extra | D308; D.3; D300 | no dedup of uses by `(at, context)`; `two location keys` → Invalid; `inherit:` other values → All |
| §8 | T24 | `vd3_main_not_run` pipeline case (VD3) |

## V1b: pipeline files, roots, local includes, merge, structure (V §15.1 row 8) (≈ 800 production lines, ≈ 1600 test lines; 29 tasks T0–T28). (branch: v1b; depends: V1a)
Acceptance:
- Every §6.8 row of V1b (1–12, 20, 26–29, 40–42, 46, 47) has a named pipeline-unit test in `crates/pin-gitlab-ci/tests/pipeline.rs` that asserts each use's outcome, `Ok(text @ tail site)` or `skip (<class>) <reason>` (§E, §G.2).
- The merge follows GitLab, as cited in §C.1:
  - nested includes are merged first, later includes win, and the root is merged last;
  - mappings deep-merge and sequences and scalars are replaced;
  - Psych merge keys are positional;
  - `extends` merges its bases in order, then the job; `!reference` is resolved after `extends`; `default:` and `inherit:` apply after both.
- Roots follow V §6.1, VD3 and VD4: `.gitlab-ci.yml`, trigger children, orphans, and the lowest path of an unreached cycle.
- Every per-file `image`/`service` target whose value contains `$` has a use in the model (P-claim, the invariant V1d's claiming relies on), over every gitlab-ci fixture (T25).
- The `vars` core is exactly D294's list, with V1c's extension points in place (T21 checks this).
- Zero drift:
  - DRIFT is green at every gate. The compact harness of T1 was recorded at BASE, passes unchanged at `$B`, and loses no information (apply self-checks, check ≡ dry-run).
  - SNAP0, WIRE0, SCAN0, DISC0 and CARGO0 hold.
  - BUILDS and LEGS are green.
- N2 is closed: one shared tree-parity helper, and both plugin parity tests keep their names and counts (T5).
- Every §E planted violation was seen red.
- The plan review (T0), the checkpoint (T21) and the final review (T27) have no open finding.
- The main spec records D294–D314 and the V1b close-out in §14.1, where L5 and N2 are closed. V §6.1, §6.2 and §10 carry "As built (V1b)" notes. V §15.1 row 8 is marked built, and rows 8 and 9 state the D294 boundary.

### Lane 0 — plan review, compact drift baseline, skeleton (serial, first, on `v1b`)

- [x] V1b.T0: PLAN REVIEW (review card, Opus read-only: `model: "anthropic/claude-opus-5-5"`). A fresh reviewer reads this plan against the V spec (§5.2–§5.4, §5.8, §6.1–§6.4, §6.8 rows of V1b, §7, §10, §15, §15.1 rows 8–9, VD3–VD6, VD12, VD25, VD27, VD29, VD42, VD51, VD56), the cited GitLab sources §C.1 and the inventory §A.2. It checks:
  - D294: the boundary with V1c is exact, and V1c can only add;
  - the zero-drift gates are sound, including T1's lossless proof and its procedure at BASE;
  - every §E row has a check that can fail;
  - the lanes touch disjoint files;
  - the D294–D314 rationale and every GitLab semantic against its source;
  - nothing from V1c+ creeps in: predefined values, `rules:variables`, matrix, hash form, occurrences, claiming, `Plugin::project`, `ProjectEnv`, the FS `ProjectFiles`, `external`, rows.

  Output: `/home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-26-v1b/plan-review.md` (not committed). Findings become plan amendments (amend_plan) before T1; §L.2 maps each one.
  files: none · forbidden: any repository file · verify: — · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-26-v1b/plan-review.md` · depends: —
- [x] V1b.T1: compact drift harness recorded at BASE (§14.1 V1a follow-up L5; VG4; D311; §B.4). Before any production change, rewrite the recording part of `crates/pin-toolkit/tests/drift.rs`. The corpus, the modes, the fakes, the redaction and the other four tests stay as they are.
  - `line_diff(a, b) -> String` (Myers, §F.9): one line per edit, `-<i>:<sp><line of a>` or `+<j>:<sp><line of b>` (1-based; `<sp>` is a space, omitted for an empty line), in edit order; `""` when `a == b`. `apply_diff(a, d) -> String` is its inverse.
  - `record`: a changed file prints `<rel>: changed` followed by `line_diff(visible(before), visible(now))`, where `before` is the corpus input. The record asserts `apply_diff(visible(before), &d) == visible(now)` (the per-file lossless self-check).
  - `drift_over_composite_corpus`: modes run in the order pin, update, dry-run, check. The v0 text of each (pin|update|dry-run, format) is snapshotted as `{mode}__{format}__v0`, with both variants as today. The v1 text is snapshotted as `{mode}__{format}__v1_diff = line_diff(v0, v1)`, with `assert_eq!(apply_diff(&v0, &d), v1)`. For check, `assert_eq!(text(check, f, v), text(dry-run, f, v))` for both formats and both verbosities replaces its 4 snapshots. That equality held byte for byte in all 4 V1a snapshots (measured).
  - Snapshot set after T1: the 6 `__v0`, the 6 `__v1_diff` and `drift__debug_policy`, 13 files. The 4 `drift__check__*` and the 6 old `__v1` files are `git rm`ed.

  - N2: the test compares the old and new line counts before it computes any diff, and every assertion message names the record that failed.

  RED (unit, in drift.rs):
  - `line_diff_roundtrip`: for each pair (a, b) of `("","")`, `("a\nb","a\nb")`, `("a\nb\nc","a\nc")`, `("a","a\nb")`, `("x\ny","y\nz")`, `("a\n","a")`, `("","x")`, `apply_diff(a, &line_diff(a, b)) == b`, and the diff of equal texts is `""`.
  - `line_diff_format`: `line_diff("a\nb\nc", "a\nB\nc") == "-2: b\n+2: B\n"`.

  Then follow §B.4 steps R1–R7. The planted violations, each reverted after its red:
  - change one `+` line in a recorded `__v0` snapshot → DRIFT red at HEAD;
  - append `x` to check's stdout record → the check ≡ dry-run assertion red;
  - off-by-one in `apply_diff` → `line_diff_roundtrip` red, and so is a record self-check.

  The commit body carries the BASE run output (always once, then no twice), DRIFT at HEAD twice, the old and new snapshot line counts (`wc -l`), and the R3 equality of the support files, the five corpus fixtures and `Cargo.lock` (N1). Size: 0 production lines, ≈ 110 test lines.
  files: crates/pin-toolkit/tests/drift.rs, crates/pin-toolkit/tests/snapshots/drift__*.snap · forbidden: any `src/`, every other test and snapshot · verify: DRIFT (at HEAD) && `test -z "$(git diff --no-renames --name-only --diff-filter=MD "$B" -- '*.snap' | grep -v '^crates/pin-toolkit/tests/snapshots/drift__')"` && CARGO0 · check: `grep -q 'fn line_diff' crates/pin-toolkit/tests/drift.rs && grep -q 'fn apply_diff' crates/pin-toolkit/tests/drift.rs && grep -q 'fn line_diff_roundtrip' crates/pin-toolkit/tests/drift.rs && test ! -e crates/pin-toolkit/tests/snapshots/drift__check__human__v0.snap && test -e crates/pin-toolkit/tests/snapshots/drift__pin__json__v1_diff.snap && test "$(ls crates/pin-toolkit/tests/snapshots/drift__*.snap | wc -l)" -eq 13` · depends: T0
- [x] V1b.T2: `Site::new` and the module skeleton (V §5.2; D297, D314; §F.1). It adds `impl Site { pub fn new(file: FileId, text: &str, line: usize, span: Range<usize>, value: &str, comment_ok: bool) -> Site }` to origin.rs:
  - `verbatim` = the inner range (without the quotes of a `'…'`/`"…"` token) when the token is one line (no `\n` or `\r`), non-empty, and `text[inner] == value`; else `None`.

  Skeleton for the lanes (D314):
  - `crates/pin-gitlab-ci/src/pipeline/mod.rs` holds the module doc, `#![cfg_attr(not(test), allow(dead_code))]`, `mod include; mod load; mod merge; mod roots; mod structure; mod uses; mod value;`, and `pub enum RootKind { Main, Child, Orphan, Cycle }` and `pub struct Root { pub file: FileId, pub rel: String, pub kind: RootKind }` (§F.8);
  - the seven submodule files hold one doc line each;
  - `crates/pin-gitlab-ci/src/vars.rs` holds its doc and the same allow line;
  - `lib.rs` gains `pub mod pipeline;` and `pub mod vars;`.

  RED (unit, origin.rs `mod tests`):
  - `site_new_plain`: `a: alpine:3` at the value span → `verbatim == span`.
  - `site_new_quoted`: `"x:1"` → the inner range; `'it''s'` → `None`; `"a\u0041"` → `None`.
  - `site_new_multiline`: a folded plain scalar over two lines → `None`.
  - `site_new_implicit_null`: empty span → `None`.

  Stub: `verbatim: None`. Planted: keep the quotes in `verbatim` → `site_new_quoted` red. Size ≈ 25 (12 `Site::new` + 13 skeleton).
  files: crates/pin-core/src/origin.rs, crates/pin-gitlab-ci/src/{lib.rs, vars.rs}, crates/pin-gitlab-ci/src/pipeline/{mod,include,load,merge,roots,structure,uses,value}.rs · verify: V_CORE && V_GL && DRIFT && DRIFT0 && SNAP0 && CARGO0 && WIRE0 && SCAN0 · check: `grep -q 'pub fn new($' crates/pin-core/src/origin.rs && grep -q 'fn site_new_quoted' crates/pin-core/src/origin.rs && grep -q 'pub mod pipeline;' crates/pin-gitlab-ci/src/lib.rs && grep -q 'pub enum RootKind' crates/pin-gitlab-ci/src/pipeline/mod.rs` · depends: T1

### Lane A — pin-core `files`, `MemFiles`, parity helper (`.worktrees/v1b-a`; ∥ B)

- [x] V1b.T3: `ProjectFile`, `ProjectFiles`, `include_glob` (V §5.3, §6.1 globs, VD29; [G2]; D296; §F.2). New `crates/pin-core/src/files.rs`, `pub mod files;` in lib.rs, and `pub use crate::files::{ProjectFile, ProjectFiles};` in plugin.rs (the one WIRE0-allowed line).
  - `ProjectFile { id, rel, display, in_run, text: Result<Arc<str>, String> }` (§5.3 without `external`; V1e-1 adds it).
  - `trait ProjectFiles { run_files; get; glob }`, with the contract in docs: `get` refuses `..` and absolute paths; `glob` returns the sorted, non-ignored repository files matching `include_glob`.
  - `pub fn include_glob(pattern: &str) -> Regex`: `regex::escape`, then `\*\*/` → `(?:.*/)?`, then `\*\*` → `.*`, then `\*` → `[^/]*`, anchored `^…$` ([G2]).

  RED (unit, files.rs):
  - `glob_star_stays_in_dir`: `configs/*.yml` matches `configs/a.yml`, not `configs/s/b.yml`.
  - `glob_double_star`: `configs/**.yml` matches both. `configs/**/*.yml` matches `configs/s/b.yml` and also `configs/a.yml`, by GitLab's source, against its docs (D300, §L L5). `glob_double_star_root_level`: `**/*.yml` matches `a.yml` (L5: `repository_spec.rb` l.1689).
  - `glob_escapes`: `a.b+c/*.yml` does not match `aXb+c/x.yml`.

  Stub: `Regex::new("$^")`. Planted: `\*` → `.*` → `glob_star_stays_in_dir` red. Size ≈ 30.
  files: crates/pin-core/src/{files.rs, lib.rs, plugin.rs} · verify: V_CORE && DRIFT && DRIFT0 && SNAP0 && CARGO0 && WIRE0 · check: `grep -q 'pub trait ProjectFiles' crates/pin-core/src/files.rs && grep -q 'pub fn include_glob(pattern: &str) -> Regex' crates/pin-core/src/files.rs && grep -q 'fn glob_star_stays_in_dir' crates/pin-core/src/files.rs && grep -q 'pub use crate::files::{ProjectFile, ProjectFiles};' crates/pin-core/src/plugin.rs` · depends: T2
- [x] V1b.T4: `MemFiles`, the in-memory `ProjectFiles` (test-support; D296, D310; §F.2): `#[cfg(any(test, feature = "test-support"))] pub struct MemFiles`.
  - Builder: `new()`, `run(rel, text)` (walked, `in_run`), `repo(rel, text)` (a repository file that is not walked), `ignored(rel, text)` (in `.gitignore`: `get` serves it, `glob` skips it, VD29 and V §7), `unreadable(rel, msg)` (`text: Err(msg)`).
  - Ids are assigned in insertion order; `display == rel`; `rel(id) -> Option<&str>` is inherent.
  - `get` normalises nothing: it refuses `rel` containing a `..` segment or starting with `/`.

  RED (unit, files.rs):
  - `mem_get_serves_run_and_repo`;
  - `mem_glob_sorted_and_skips_ignored`;
  - `mem_get_refuses_dotdot_and_absolute`;
  - `mem_run_files_only_walked`.

  Stub: empty vectors. Planted: `glob` includes ignored files → `mem_glob_sorted_and_skips_ignored` red. Size ≈ 40.
  files: crates/pin-core/src/files.rs · verify: V_CORE && DRIFT && DRIFT0 && SNAP0 && CARGO0 && WIRE0 · check: `grep -q 'pub struct MemFiles' crates/pin-core/src/files.rs && grep -q 'fn mem_glob_sorted_and_skips_ignored' crates/pin-core/src/files.rs` · depends: T3
- [x] V1b.T5: REFACTOR: one tree-parity helper (§14.1 V1a N2; D312). Move `collection_ids`, `plain_keys_match_tokens`, `fixture_files` and the body of `tree_matches_scan_over_fixtures` from `crates/pin-gitlab-ci/tests/tree_parity.rs` into a new `crates/pin-core/src/test_support.rs` as `pub fn tree_matches_scan(dir: &Path, min_files: usize, min_ok: usize)`. lib.rs gains `#[cfg(all(feature = "test-support", feature = "yaml"))] #[doc(hidden)] pub mod test_support;`. Both `tree_parity.rs` files keep their test name `tree_matches_scan_over_fixtures` and become one call each: (fixtures dir, 20, 21) for gitlab-ci and (8, 3) for helm (their l.53–54 constants). Existing tests are changed (the two files) for N2 only; the assertions move unchanged. Before/after evidence: `cargo test -p pin-gitlab-ci --test tree_parity` and `-p pin-helm --test tree_parity` list the same test and pass. Planted: `min_ok + 1` in the gitlab call → red, then reverted. Size: 0 production lines; ≈ 75 moved test lines, accepted explicitly as moved test code (N3: the 50-line budget counts new lines); 0 new behaviour.
  files: crates/pin-core/src/{test_support.rs, lib.rs}, crates/pin-gitlab-ci/tests/tree_parity.rs, crates/pin-helm/tests/tree_parity.rs · verify: V_CORE && V_GL && V_HELM && DRIFT && DRIFT0 && SNAP0 && CARGO0 && WIRE0 · check: `grep -q 'pub fn tree_matches_scan(dir: &Path, min_files: usize, min_ok: usize)' crates/pin-core/src/test_support.rs && grep -q 'tree_matches_scan(' crates/pin-gitlab-ci/tests/tree_parity.rs && grep -q 'tree_matches_scan(' crates/pin-helm/tests/tree_parity.rs && ! grep -q 'fn collection_ids' crates/pin-helm/tests/tree_parity.rs` · depends: T4

### Lane B — the merged-tree value, the lexer (`.worktrees/v1b-b`; ∥ A)

- [x] V1b.T6: `Value` from `yaml::tree`: scalars, maps, sequences (V §6.1 "keeps the Site of every scalar", §15; D297, D298; §F.3). In `pipeline/value.rs`:
  - `Value::{Scalar(Rc<Scalar>), Map(Rc<Map>), Seq(Rc<Vec<Value>>), Reference(Rc<Vec<String>>), Broken(Rc<Skip>), Opaque}`, `Scalar { site, value, style, null, top, doc }`, and `Map` (ordered, unique keys) with `get`, `insert` (a duplicate key keeps its first position and takes the last value, [G6]), `remove`, `iter`.
  - `pub(crate) fn file_value(file: FileId, text: &str, docs: &[Doc], index: usize) -> Option<Value>` converts `docs[index].root`.
  - `pub(crate) fn scalar(file: FileId, text: &str, s: &ScalarRef, comment_ok: bool) -> Rc<Scalar>`. `comment_ok(line)` = `LineIndex::line_end(line)` is `None` or lies in no scalar or alias span of any document (discover's rule, discover.rs l.274, via `Tree::scalars`/`Tree::aliases`). `null` = `Style::Plain` and the value is one of `""`, `~`, `null`, `Null`, `NULL`. `top` = the first `PathSeg::Key` of `s.path`.
  - A complex key (`Key.text == None`) is dropped.
  - `#[cfg(test)] pub(crate) fn parse_map(text: &str) -> Map` (L8): the one YAML→`Map` test helper; lanes D–F use it and never edit value.rs.

  RED (unit, value.rs):
  - `scalar_keeps_site`: `a:\n  b: "x"\n` → the `b` scalar has `line 1`, the span of `"x"`, verbatim inner, `top == Some("a")`.
  - `duplicate_key_last_value_first_position`: `a: 1\nb: 2\na: 3` → keys `[a, b]`, `a = "3"`.
  - `null_forms`: `a:`, `b: ~`, `c: null` are null; `d: ""` is not.
  - `comment_ok_false_inside_multiline_token`: a line whose end lies inside a two-line quoted scalar → `false`; other lines → `true`.

  Stub: `None`. Planted: `insert` appends duplicates → `duplicate_key_last_value_first_position` red. Size ≈ 45.
  files: crates/pin-gitlab-ci/src/pipeline/value.rs · verify: V_GL && SNAP0 && CARGO0 && WIRE0 && SCAN0 · check: `grep -q 'pub(crate) enum Value' crates/pin-gitlab-ci/src/pipeline/value.rs && grep -q 'pub(crate) fn file_value(' crates/pin-gitlab-ci/src/pipeline/value.rs && grep -q 'fn duplicate_key_last_value_first_position' crates/pin-gitlab-ci/src/pipeline/value.rs` · depends: T2
- [x] V1b.T7: aliases and Psych merge keys (V §6.2 bullet 1, VD25; [G6]; D298, D299; §F.3).
  - `Tree::Alias { anchor }` → the value of `doc.anchored(anchor)`, built once per anchor (memo `HashMap<usize, Value>`, `Rc`-shared). The scalars keep the anchor's sites (VD25). An alias that is still being built → `Value::Opaque`.
  - `Entry::is_merge` with value Alias→Map or Map: each (k, v) is `insert`ed and overwrites earlier keys (positional, `hash.merge!`). A sequence: `h = Map::new()`; items in reverse, each Map `insert`ed into `h`; then `h` merged as above. Any other value: a literal key `<<`.

  RED (unit, value.rs):
  - `alias_keeps_anchor_site`: `.d: &d\n  IMG: a:1\nj:\n  <<: *d\n` → `j.IMG` site line 1.
  - `merge_key_positional`: `j:\n  IMG: x\n  <<: *d` → `IMG` from `*d` (Psych `merge!` overwrites). `<<: *d` followed by `IMG: x` → `x`.
  - `merge_key_sequence_first_wins`: `<<: [*a, *b]` with `K` in both → `a`'s.
  - `alias_shares_rc`: two aliases of one anchor → `Rc::ptr_eq`.

  Stub: aliases → `Opaque`. Planted: explicit keys always win (the YAML-spec rule) → `merge_key_positional` red. Size ≈ 30.
  files: crates/pin-gitlab-ci/src/pipeline/value.rs · verify: V_GL && SNAP0 && CARGO0 && WIRE0 && SCAN0 · check: `grep -q 'fn merge_key_positional' crates/pin-gitlab-ci/src/pipeline/value.rs && grep -q 'fn alias_keeps_anchor_site' crates/pin-gitlab-ci/src/pipeline/value.rs` · depends: T6
- [x] V1b.T8: tags, `deep_merge`, `inherit` ([G1] deep merge, [G3], [G5]; D298, D306; §F.3).
  - `Tree::Tagged` with tag `!reference` → `Value::Reference(args' values)` when the text after the tag starts with `[` or is a block sequence (L4). Any other form (`!reference .a`, `!reference {a: b}`) → `Broken` with `!reference: <value text> is not valid`. The item types of a flow sequence are not recoverable from `args` (`[.a, [b]]` reads as its depth-1 scalars; §J residual). Any other tagged node → `Opaque`.
  - `pub(crate) fn deep_merge(a: &Value, b: &Value) -> Value`: both maps → key by key (a's order, b's new keys appended, recursive on shared keys); otherwise `b` ([G1]: "one of the values is not a hash map, use the value from B").
  - `pub(crate) fn inherit(job: &Map, key: &str) -> Inherit { All, Nothing, Only(BTreeSet<String>) }` reads `inherit.<key>`: `false` → Nothing, `true` or absent → All, a list → Only, any other value → All.

  RED (unit, value.rs):
  - `reference_tag_kept`: `IMG: !reference [.v, variables, IMG]` → `Reference([".v","variables","IMG"])`.
  - `deep_merge_maps_recursive`: `{a: {x: 1, y: 1}}` ⊕ `{a: {y: 2, z: 2}, b: 3}` → `{a: {x: 1, y: 2, z: 2}, b: 3}` in that key order.
  - `deep_merge_replaces_seq_and_scalar`.
  - `deep_merge_null_replaces_map` (row 7's mechanism).
  - `inherit_forms`.
  - `reference_tag_forms` (L4): `IMG: !reference .a` and `!reference {a: b}` → `Broken` (not valid); `!reference [.a]` → `Reference`.

  Stub: `b.clone()`. Planted: `deep_merge` replaces maps → `deep_merge_maps_recursive` red. Size ≈ 30.
  files: crates/pin-gitlab-ci/src/pipeline/value.rs · verify: V_GL && SNAP0 && CARGO0 && WIRE0 && SCAN0 · check: `grep -q 'pub(crate) fn deep_merge(a: &Value, b: &Value) -> Value' crates/pin-gitlab-ci/src/pipeline/value.rs && grep -q 'pub(crate) fn inherit(job: &Map, key: &str) -> Inherit' crates/pin-gitlab-ci/src/pipeline/value.rs && grep -q 'fn deep_merge_maps_recursive' crates/pin-gitlab-ci/src/pipeline/value.rs` · depends: T7
- [x] V1b.T9: the lexer and `Computed` (V §6.4; D294; §F.6). In `vars.rs`:
  - `pub(crate) enum Tok { Lit(Range<usize>), Var { name: Range<usize>, all: Range<usize> }, Unsupported(Range<usize>) }` and `pub(crate) fn lex(s: &str, percent: bool) -> Vec<Tok>`. NAME = `[A-Za-z0-9_]+`.
    - `$NAME` and `${NAME}` are vars.
    - `%NAME%` is a var only with `percent` (definition values).
    - `${` that does not close as `${NAME}` → `Unsupported` up to and including the first `}` (or the end).
    - `$[[` → `Unsupported` up to and including the first `]]` (or the end).
    - Any other `$` → `Unsupported` of `$` plus the next char (or just `$` at the end).
  - `pub struct Computed(BTreeMap<String, Result<String, Skip>>)` with `new`, `with(name, value) -> Self` and `get(name) -> Option<Result<String, Skip>>` (owned, M1; D294: V1c fills it and adds a `run_time` switch).

  RED (unit, vars.rs):
  - `lex_dollar_forms`: `a$X-${Y}b` → `[Lit 0..1, Var X, Lit "-", Var Y, Lit "b"]`.
  - `lex_percent_only_in_definitions`: `%X%` is a Var with `percent` and a Lit without.
  - `lex_unsupported`: `${X:-y}`, `$$`, `$[[ inputs.a ]]` and a trailing `$` are each one `Unsupported` with the ranges above.
  - `computed_get`.

  Stub: `vec![Tok::Lit(0..s.len())]`. Planted: NAME without digits → `lex_dollar_forms` red on `$X1`. Size ≈ 40.
  files: crates/pin-gitlab-ci/src/vars.rs · verify: V_GL && SNAP0 && CARGO0 && WIRE0 && SCAN0 · check: `grep -q 'pub(crate) fn lex(s: &str, percent: bool) -> Vec<Tok>' crates/pin-gitlab-ci/src/vars.rs && grep -q 'pub struct Computed' crates/pin-gitlab-ci/src/vars.rs && grep -q 'fn lex_unsupported' crates/pin-gitlab-ci/src/vars.rs` · depends: T2

**Join 1** (orchestrator): merge `v1b-a` and `v1b-b` into `v1b`, run GATE and DRIFT, then remove both lane worktrees and branches.

### Lane D — includes, loading, merge, roots (`.worktrees/v1b-d`; ∥ E, F)

- [x] V1b.T10: header and include entries (V §6.1 Header, Local includes, Conditional include, VD42, VD51; [G1]; D300, D301; §F.4). In `pipeline/include.rs`:
  - `pub(crate) fn config_doc(docs: &[Doc]) -> Option<usize>`: over the non-empty documents (D317): when doc 0 is a map with the key `spec` (other keys may sit beside it) and there are ≥ 2 documents, the config is the last document (`docs.len() - 1`, at most 3 pieces); otherwise doc 0. `None` without documents.
  - `pub(crate) fn includes(config: &Map) -> Vec<Include>`. `include:` may be a scalar, a sequence or one map. Each entry becomes `Include { target, conditional, written }` with `target ∈ { Local(path), External(label), Invalid }`:
    - a string is `Local`, unless it starts with `http://` or `https://` (then `remote:<url>`);
    - `{local}` is `Local`;
    - `{remote}` → `remote:<url>`; `{template}` → `template:<name>`;
    - `{project, ref?, file}` gives one External per file, `<project>[@<ref>]:<file>`;
    - `{component}` → the address as written;
    - anything else is `Invalid`; a map with two location keys (`local` + `project`) is `Invalid` (N, §5);
    - `conditional` = the entry is a map with `rules`.

  RED (unit, include.rs):
  - `header_spec_selects_second_doc`, `header_spec_with_siblings` (`spec` + `stages` is a header), `spec_only_single_doc_no_header` (one document: `Some(0)`), `header_then_two_docs_reads_last` (`ci-multidoc.yml`: the config is the third piece; L1);
  - `include_forms`: the string, the list of strings, a single map and a list of maps, each giving the expected `Local`/`External` labels;
  - `include_project_file_list_labels`: `{project: g/p, ref: v1, file: [a.yml, b.yml]}` → `g/p@v1:a.yml`, `g/p@v1:b.yml`;
  - `include_rules_conditional`.

  Stub: `vec![]`, `Some(0)`. Planted: `conditional` always `false` → `include_rules_conditional` red. Size ≈ 45.
  files: crates/pin-gitlab-ci/src/pipeline/include.rs · verify: V_GL && SNAP0 && CARGO0 && WIRE0 && SCAN0 · check: `grep -q 'pub(crate) fn config_doc(docs: &\[Doc\]) -> Option<usize>' crates/pin-gitlab-ci/src/pipeline/include.rs && grep -q 'pub(crate) fn includes(config: &Map) -> Vec<Include>' crates/pin-gitlab-ci/src/pipeline/include.rs && grep -q 'fn include_rules_conditional' crates/pin-gitlab-ci/src/pipeline/include.rs` · depends: Join 1
- [x] V1b.T11: `Loader` (V §5.3 "read once, cached", VD43; D300; §F.4). In `pipeline/load.rs`:
  - `pub(crate) struct FileModel { id, rel, display, in_run, text: Arc<str>, docs: Vec<Doc>, config_index: Option<usize>, config: Option<Value> }`.
  - `pub(crate) struct Loader<'f>` with `load(&mut self, rel) -> Result<Rc<FileModel>, LoadError>`, memoised per rel. `LoadError::{NotFound, Read(String), Parse(String)}`: `get` → `None` is NotFound, `text: Err(m)` is Read(m), and a `yaml::tree` error is Parse(its `msg`, `ScanError` at plugin.rs l.288). `config` = `file_value(…, config_doc)`.

  RED (unit, load.rs):
  - `load_memoises`: two loads give `Rc::ptr_eq`;
  - `load_errors`: a missing file, `unreadable` and `a: [` give the three variants;
  - `load_header_config`: a spec-header file has `config_index == Some(1)`.

  Stub: `Err(LoadError::NotFound)`. Planted: no memo → `load_memoises` red. Size ≈ 30.
  files: crates/pin-gitlab-ci/src/pipeline/load.rs · verify: V_GL && SNAP0 && CARGO0 && WIRE0 && SCAN0 · check: `grep -q 'pub(crate) struct Loader' crates/pin-gitlab-ci/src/pipeline/load.rs && grep -q 'fn load_memoises' crates/pin-gitlab-ci/src/pipeline/load.rs` · depends: T10
- [x] V1b.T12: local include targets (V §6.1 Local includes, §6.6, §7 "leaves the git root → unfollowable", VD29; [G1], [G2]; D300, D313; §F.4). In include.rs:
  - `pub(crate) fn normalize(path: &str) -> Result<String, Cause>`: strip one leading `/`, drop empty and `.` segments; `..` → `Cause::Outside`; an empty result → `Cause::NotFound`.
  - `pub(crate) fn local_targets(path: &str, files: &dyn ProjectFiles, computed: &Computed, includer: Option<&str>) -> Result<Vec<String>, Cause>`. It expands `$NAME`/`${NAME}` through `lex(path, true)` (L2: GitLab's `VARIABLES_REGEXP` also reads `%NAME%` in include strings) against `computed` only (§6.6): a missing name → `Cause::Var(name)`, `Err(skip)` → `Cause::Unknown(skip)`, and `Unsupported` → `Cause::Unsupported(tok)`. It then normalises. A path with `*` → `files.glob` (empty → `Cause::NoMatch`); the matches drop `includer` when it is a local file (M3, [G8]: "Prevent self-inclusion"; every local file, the root `.gitlab-ci.yml` too, passes its own rel: M1, [G8]); an explicit self-include stays a cycle. Otherwise `[rel]`.
  - `Cause` is the enum of §F.4.

  - `render(u: &Unfollowable, merged: &Map) -> Skip` (M7; class `follow`; the §F.4 texts; the `Var` branch by D313). No other module renders include texts.

  RED (unit, include.rs, with `MemFiles`):
  - `normalize_forms`: `/a/b.yml`, `a/./b.yml`, `a//b.yml` → `a/b.yml`; `../x.yml` → `Outside`;
  - `local_targets_computed`: `$P.yml` with `P=proj` → `["proj.yml"]`, and without it → `Var("P")`;
  - `local_targets_glob_sorted_and_ignored`: `ci/*.yml` over `ci/b.yml`, `ci/a.yml` and an ignored `ci/c.yml` → `["ci/a.yml","ci/b.yml"]`;
  - `local_targets_no_match`;
  - `glob_skips_its_includer` (M3: `ci/all.yml` with `include: 'ci/*.yml'` drops itself and keeps `ci/build.yml`); `explicit_self_include_is_cycle` (M3);
  - `local_targets_percent_name` (L2: `%P%.yml` with `P=proj` → `proj.yml`);
  - `render_every_cause` (M7): every text of §F.4 is asserted, both D313 branches of `Var` included.

  Stub: `Err(Cause::NotFound)`. Planted: an unknown name expands to `""` (GitLab's run-time reading) instead of failing → `local_targets_computed` red. CI-file variables cannot reach the expansion: the signature passes no scope (§6.6). Size ≈ 50 (render ≈ 12, includer ≈ 4).
  files: crates/pin-gitlab-ci/src/pipeline/include.rs · verify: V_GL && SNAP0 && CARGO0 && WIRE0 && SCAN0 · check: `grep -q 'pub(crate) fn normalize(path: &str) -> Result<String, Cause>' crates/pin-gitlab-ci/src/pipeline/include.rs && grep -q 'pub(crate) fn local_targets(' crates/pin-gitlab-ci/src/pipeline/include.rs && grep -q 'fn local_targets_glob_sorted_and_ignored' crates/pin-gitlab-ci/src/pipeline/include.rs && grep -q 'fn render_every_cause' crates/pin-gitlab-ci/src/pipeline/include.rs` · depends: T11
- [x] V1b.T13: `merge_pipeline` (V §6.1 Merge order, Unreadable include, Conditional include, VD5, VD6; [G1]; D300, D301, D302; §F.5). In `pipeline/merge.rs`: `pub(crate) fn merge_pipeline(loader: &mut Loader, files: &dyn ProjectFiles, root: &Rc<FileModel>, computed: &Computed) -> Pipeline`, a DFS (§F.5):
  - each include's file is merged after its own includes; includes merge in order; the root's own config is merged last;
  - every occurrence of a twice-included file is merged (the last wins, [G1]);
  - `local_targets` receives `includer` = the including file's rel (M3);
  - a file already on the DFS stack → `Cause::Cycle`;
  - more than 150 include occurrences → `Cause::Budget`, and the DFS stops expanding;
  - a load error, an empty config or a non-map config → its cause;
  - External/Invalid → recorded;
  - `include` keys are removed from the merged map;
  - `Pipeline { config, files (distinct, root first, then first-seen DFS order), broken: Vec<Unfollowable> (DFS order), conditional: BTreeSet<FileId> }`;
  - `conditional` holds every file reached through a conditional entry, transitively (D302).

  RED (unit, merge.rs, with `MemFiles`):
  - `nested_first_then_later_wins_then_root`: `root: include [a, b]`, `a: include [c]`. `X` is defined in c, a and b → b wins; `Y` in c and a → a wins; `Z` in b and root → root.
  - `include_order_permutations`: for every permutation of `[a, b, c]` defining `X`, the last listed wins (P-order).
  - `duplicate_include_last_occurrence_wins`.
  - `cycle_is_unfollowable`: a→b→a → `Cycle` at the second `a`.
  - `budget_150`: 150 includes are fine; 151 → `Budget`.
  - `missing_and_unparseable_and_external_recorded`.
  - `conditional_is_transitive`: a conditional `a` including `b` → `{a, b}`.

  Stub: root config only. Planted: the root merged first (V §10 planted violation) → `nested_first_then_later_wins_then_root` red. Size ≈ 45.
  files: crates/pin-gitlab-ci/src/pipeline/merge.rs · verify: V_GL && SNAP0 && CARGO0 && WIRE0 && SCAN0 · check: `grep -q 'pub(crate) fn merge_pipeline(' crates/pin-gitlab-ci/src/pipeline/merge.rs && grep -q 'fn nested_first_then_later_wins_then_root' crates/pin-gitlab-ci/src/pipeline/merge.rs && grep -q 'fn budget_150' crates/pin-gitlab-ci/src/pipeline/merge.rs && grep -q 'fn conditional_is_transitive' crates/pin-gitlab-ci/src/pipeline/merge.rs` · depends: T12
- [x] V1b.T14: roots graph (V §6.1 Roots, VD3, VD4, §7; D303; §F.7). In `pipeline/roots.rs`:
  - `pub(crate) fn edges(loader, files, walked: &[String], main: Option<&str>, computed) -> BTreeMap<String, Vec<String>>`: the G of V §6.1. BFS from walked ∪ main over the `Local` includes whose `local_targets` (with `includer` = the including file, M3) are `Ok`.
  - `pub(crate) fn primary_roots(walked: &[String], main: Option<&str>, g: &BTreeMap<String, Vec<String>>) -> Vec<(String, RootKind)>`, in this order:
    - `main` → Main;
    - the walked files with in-degree 0 in G, sorted, not main → Orphan;
    - then, while some walked file is unreached from the roots so far, its lowest rel → Cycle (closure extended each time).

  RED (unit, roots.rs, pure graphs):
  - `main_and_orphans`;
  - `included_file_is_not_orphan`;
  - `main_not_walked_still_root` (VD3);
  - `unreached_cycle_lowest_path` (a↔b walked, no root reaches them → `a` Cycle; b reached);
  - `self_include_is_cycle_root`.

  Stub: `vec![]`. Planted: the highest path picked for a cycle → `unreached_cycle_lowest_path` red. Size ≈ 35.
  files: crates/pin-gitlab-ci/src/pipeline/roots.rs · verify: V_GL && SNAP0 && CARGO0 && WIRE0 && SCAN0 · check: `grep -q 'pub(crate) fn primary_roots(' crates/pin-gitlab-ci/src/pipeline/roots.rs && grep -q 'pub(crate) fn edges(' crates/pin-gitlab-ci/src/pipeline/roots.rs && grep -q 'fn unreached_cycle_lowest_path' crates/pin-gitlab-ci/src/pipeline/roots.rs` · depends: T13

### Lane E — structure: jobs, `extends`, `!reference`, `default:` (`.worktrees/v1b-e`; ∥ D, F)

- [x] V1b.T15: jobs and `extends` (V §6.2 extends, Jobs; [G3], [G4]; D304; §F.7). In `pipeline/structure.rs`:
  - `pub(crate) const KEYWORDS` (§F.7); `pub(crate) fn jobs(config: &Map) -> Vec<(&str, &Map)>`: keys not in KEYWORDS, not starting with `.`, with a map value, in config order.
  - `pub(crate) fn extend_all(config: &Map) -> Extended { config: Map, errors: Vec<(String, Skip)> }` (in top-level key order, D315)`: every non-keyword top-level map with `extends` (a string or a list) gets `bases deep-merged in order, then itself` ([G4] `merged.deep_merge!(value)`). Memo `(value, hops)` per key on success, where `hops(k)` is the number of `extends` hops on k's longest chain (M2). On every visit, memo hit or not, the nesting check is `ancestors.len() + hops(k) > 11` for an entry with `extends`; this equals [G4]'s per-entry `ancestors.count > 10` for every entry of the chain, so the outcome does not depend on key order. The check order of [G4], with the D304 texts, class `policy`:
    - an unknown base → `extends: <b> is not defined`;
    - a base that is not a map → `extends: <b> is not a mapping`;
    - an entry with its own `extends` and more than 10 ancestors → `extends: nesting too deep (more than 11 levels)`;
    - a key already among the ancestors → `extends: circular dependency (<k> -> … -> <k>)`.

    A failing key keeps its unextended value and records the error. A job that extends a failing base records the base's error.

  RED (unit, structure.rs):
  - `jobs_skip_keywords_and_hidden`;
  - `extends_bases_in_order_job_wins`: `extends: [.a, .b]` with `K` in both and in the job → job; without it in the job → `.b`;
  - `extends_recursive`;
  - `extends_unknown_and_not_mapping`;
  - `extends_circular`;
  - `extends_eleven_levels_ok_twelve_not`: a chain of 11 `extends` hops is fine, 12 → nesting too deep;
  - `extends_nesting_order_independent` (M2): the 12-hop chain (`j` → `.l1` … `.l12`) written bases-first and job-first gives `nesting too deep` for `j`; the 11-hop chain gives ok in both orders. Planted: no `hops` in the memo → red (a memo hit skips the check).

  Stub: `Extended { config: config.clone(), errors: empty }`. Planted: the job merged first (bases win) → `extends_bases_in_order_job_wins` red; `> 11` instead of `> 10` ancestors → `extends_eleven_levels_ok_twelve_not` red. Size ≈ 45.
  files: crates/pin-gitlab-ci/src/pipeline/structure.rs · verify: V_GL && SNAP0 && CARGO0 && WIRE0 && SCAN0 · check: `grep -q 'pub(crate) fn extend_all(config: &Map) -> Extended' crates/pin-gitlab-ci/src/pipeline/structure.rs && grep -q 'pub(crate) fn jobs(config: &Map)' crates/pin-gitlab-ci/src/pipeline/structure.rs && grep -q 'fn extends_eleven_levels_ok_twelve_not' crates/pin-gitlab-ci/src/pipeline/structure.rs` · depends: Join 1
- [x] V1b.T16: `!reference` after `extends` (V §6.2 !reference; [G3], [G5]; D305; §F.7). `pub(crate) fn resolve_refs(config: &Map) -> Map`:
  - every `Value::Reference(path)` is replaced by `config.dig(path)` of the **extended** config, resolved recursively;
  - an invalid path (empty, or not a flow or block sequence, L4; the item types are not checked, §J) → `Broken(!reference: [<p>] is not valid)`;
  - a dig that misses, meets a non-map or ends at null or `false` → `Broken(!reference: [<p>] not found)`;
  - a path already on the chain → `Broken(… is part of a circular chain)`;
  - more than 10 nested → `Broken(… nests more than 10 levels)`;
  - the walk is memoised by `Rc` pointer, so shared subtrees are resolved once and stay shared (§K R4); the memo holds `(value, hops)` (M2): a hit re-checks `chain.len() + hops > 10` with the same text;
  - the path prints as `[.vars, variables, IMG]`; class `policy`.

  RED (unit, structure.rs):
  - `reference_resolves_to_site`: the referenced scalar's `Rc` (and so its site) arrives in the job;
  - `reference_after_extends`: a reference to `.b.variables` where `.b` extends `.a` sees `.a`'s merged vars;
  - `reference_not_found_and_null`;
  - `reference_circular`;
  - `reference_nesting_ten_ok_eleven_broken`;
  - `reference_memo_keeps_sharing`: two aliases of one anchored map holding a reference → `Rc::ptr_eq` after resolution;
  - `reference_nesting_order_independent` (M2): a chain one longer than the limit, written bases-first and job-first, gives the same `nests more than 10 levels` for the job.

  Stub: `config.clone()`. Planted: resolve against the unextended config → `reference_after_extends` red. Size ≈ 40.
  files: crates/pin-gitlab-ci/src/pipeline/structure.rs · verify: V_GL && SNAP0 && CARGO0 && WIRE0 && SCAN0 · check: `grep -q 'pub(crate) fn resolve_refs(config: &Map) -> Map' crates/pin-gitlab-ci/src/pipeline/structure.rs && grep -q 'fn reference_after_extends' crates/pin-gitlab-ci/src/pipeline/structure.rs && grep -q 'fn reference_memo_keeps_sharing' crates/pin-gitlab-ci/src/pipeline/structure.rs` · depends: T15
- [x] V1b.T17: `default:`, deprecated globals, trigger children (V §6.2 default, §6.1 Roots trigger children; [G7]; D303, D306; §F.7).
  - `pub(crate) fn apply_default(config: &mut Map)`: for each job that is not a trigger job (a map with `trigger`, M5; GitLab's bridges take no `image`/`services`) and each key of `image` and `services`, when the job has no such key or its value is null (L3: GitLab reads a null as unspecified) and `inherit(job, "default")` allows it, the job takes `default.<key>` if present, else the top-level `<key>` (`default:` wins per key, §L L10). It runs after `extend_all` and `resolve_refs`, so a key a job got through `extends` is kept.
  - `pub(crate) fn children(config: &Map) -> Vec<String>`: for each job, `trigger.include` given as a string, a list of strings or `{local}`, or a map `{local}`, as written.

  RED (unit, structure.rs):
  - `default_fills_missing_image`;
  - `trigger_job_takes_no_default` (M5: a `deploy: {trigger: {include: x.yml}}` job with a top-level default image gets none; Planted: apply to trigger jobs → red);
  - `default_null_image_takes_default` (L3: `image:` null takes the default);
  - `default_not_over_job_or_extends_key`;
  - `inherit_default_false_and_list`;
  - `top_level_image_is_default`;
  - `default_wins_over_top_level`;
  - `children_forms`.

  Stub: no-op, `vec![]`. Planted: `default` overwrites the job key → `default_not_over_job_or_extends_key` red. Size ≈ 30.
  files: crates/pin-gitlab-ci/src/pipeline/structure.rs · verify: V_GL && SNAP0 && CARGO0 && WIRE0 && SCAN0 · check: `grep -q 'pub(crate) fn apply_default(config: &mut Map)' crates/pin-gitlab-ci/src/pipeline/structure.rs && grep -q 'pub(crate) fn children(config: &Map) -> Vec<String>' crates/pin-gitlab-ci/src/pipeline/structure.rs && grep -q 'fn inherit_default_false_and_list' crates/pin-gitlab-ci/src/pipeline/structure.rs` · depends: T16

### Lane F — scopes and composition (`.worktrees/v1b-f`; ∥ D, E)

- [x] V1b.T18: definitions and job scopes (V §6.3 steps 2–3, VD27; D294, D307, D309; §F.6). In `vars.rs`:
  - `Binding::{Def(DefId), Unreadable(Skip)}`.
  - `Defs` (one `DefId` per (file, span.start, name); `Definition.scope` from `top` by D309; `frozen` upgraded to `Some` if any pipeline freezes it; the value `Rc<Scalar>` is kept).
  - `pub(crate) fn read_binding(name: &str, v: &Value, defs: &mut Defs, ctx: &ScopeCtx) -> Binding` (D294 extension point): a non-null scalar → Def; `Broken(s)` → Unreadable(s); anything else → `Unreadable($X has no string value)` (unknown-value).
  - `pub(crate) fn global_bindings(config: &Map, defs: &mut Defs, ctx: &ScopeCtx) -> Globals`, with `pub(crate) struct Globals { vars: BTreeMap<String, Binding>, failed: Option<Skip> }`. L5: a `Broken` top-level `variables:` sets `failed` (every job scope then fails with it); a non-map one gives no bindings and no failure.
- `pub(crate) struct ScopeCtx<'a> { pub frozen: &'a dyn Fn(&Scalar, &str) -> Option<Skip>, pub display: &'a dyn Fn(FileId) -> String }` (M1c, D294 (c)): the one argument that carries the conditional freeze (row 42) and the `f:l` display of row 25 (`$X is set by rules:variables (f:l)`), so V1c adds fields, not parameters.
  - `pub(crate) fn job_scope(name: &str, written: Option<&Map>, job: &Map, global: &Globals, defs: &mut Defs, ctx: &ScopeCtx) -> Scope { vars, failed }` (`failed` starts as `global.failed`):
    - `inherit(job, "variables")` filters `global`;
    - a `job.variables` map overrides by key;
    - null or absent → nothing;
    - `Broken(s)` → `failed = s`;
    - `written`'s `variables` is an empty map → `failed = job <j> has variables: {} (GitLab's docs and source disagree)` (unknown-value; VD27; it wins over Broken).

  RED (unit, vars.rs):
  - `job_overrides_global`;
  - `inherit_variables_false_and_list`;
  - `variables_null_after_extends_keeps_only_global`;
  - `empty_job_variables_fails_scope`;
  - `non_string_value_unreadable`;
  - `def_ids_per_site_and_name`;
  - `def_scope_strings` (D309);
  - `global_variables_broken_fails_every_scope` and `global_variables_non_map_no_bindings` (L5).

  Stub: empty scope. Planted: global wins over job → `job_overrides_global` red (V §10 planted "top-level wins over job"). Size ≈ 45.
  files: crates/pin-gitlab-ci/src/vars.rs · verify: V_GL && SNAP0 && CARGO0 && WIRE0 && SCAN0 · check: `grep -q 'pub(crate) fn job_scope(' crates/pin-gitlab-ci/src/vars.rs && grep -q 'pub(crate) fn read_binding(' crates/pin-gitlab-ci/src/vars.rs && grep -q 'fn empty_job_variables_fails_scope' crates/pin-gitlab-ci/src/vars.rs` · depends: Join 1
- [x] V1b.T19: `compose` (V §5.1 parts, §6.4 recursion, row 15/47 texts; D294, D313; §F.6). `pub struct Env<'a> { pub computed: &'a Computed, pub orphan: Option<&'a str> }` with `Env::new(computed)` (M1d; tests never use a struct literal), and `pub(crate) fn compose(at: &Scalar, scope: &Scope, defs: &Defs, env: &Env) -> Result<Composed, Failed>`, with the use site lexed with `percent = false` and definitions with `true`:
  - Lit → `Part::Literal { at: site, range, text }` (the range indexes the decoded value);
  - Var → a `Def` gives `Part::Var { def, parts }` (recursive);
  - `Unreadable(s)` → fail with `s`;
  - not in the scope → `computed`: `Ok(v)` gives `Part::Computed`, `Err(s)` fails;
  - otherwise undefined: with `env.orphan == Some(f)` → `$X is not defined in <f> or its includes (no file in this repository includes <f>)`, else `$X is not defined in the CI files (a settings, group, instance or run-time variable)` (unknown-value);
  - `Unsupported(r)` → `unsupported_text(tok)` (policy; M1a: one `fn unsupported_text(tok: &str) -> Skip` holds the texts, and rows 30–32 extend it);
  - composition continues after the first failure, so `Failed.defs` holds every definition read before and after it (VD37); the first reason wins; `as_seen: None`.

  RED (unit, vars.rs):
  - `compose_chain_tail`: `IMG: "$REG/app:$TAG"` → text `r/app:1`, tail = TAG's site, via `[IMG, TAG]`;
  - `compose_use_site_literal_tail`;
  - `compose_computed`;
  - `compose_undefined_texts` (both texts);
  - `compose_failed_collects_all_defs`: `$A-$NOPE-$B` → `defs == {A, B}`;
  - `compose_unsupported`.

  Stub: `Ok(Composed::default())`. Planted: stop at the first failure → `compose_failed_collects_all_defs` red. Size ≈ 40.
  files: crates/pin-gitlab-ci/src/vars.rs · verify: V_GL && SNAP0 && CARGO0 && WIRE0 && SCAN0 · check: `grep -q 'pub(crate) fn compose(at: &Scalar, scope: &Scope, defs: &Defs, env: &Env) -> Result<Composed, Failed>' crates/pin-gitlab-ci/src/vars.rs && grep -q 'fn compose_failed_collects_all_defs' crates/pin-gitlab-ci/src/vars.rs` · depends: T18
- [x] V1b.T20: cycles and gate precedence (row 20; VD5, VD37; D307; §F.6).
  - `compose` keeps a name stack: a name already on it → `variable cycle: $A -> $B -> $A` (the path from the name's first position; policy, N6), and no recursion.
  - M6 (D316): `expand` counts the parts and text bytes it builds in its state; past 10 000 parts or 64 KiB it fails with `variable expansion too large` (unknown-value) and stops recursing.
  - `pub(crate) fn finish(value: Result<Composed, Failed>, gates: [Option<&Skip>; 3]) -> Result<Composed, Failed>`: the first `Some` gate (pipeline incomplete, then `extends`, then scope) replaces the outcome with `Failed { reason: gate, defs: composed.defs() or failed.defs, as_seen: None }`.

  RED (unit, vars.rs):
  - `cycle_two`: `A: $B`, `B: $A`, `$A` → `variable cycle: $A -> $B -> $A` (class `policy`, N6);
  - `cycle_self`;
  - `cycle_deep_path`: `$X` with `X: $A`, A→B→A → `$A -> $B -> $A`;
  - `finish_precedence_keeps_defs`;
  - `compose_budget` (M6): a 16-level doubling chain (65 536 leaves) → `variable expansion too large`; a 40-level chain returns at once. Planted: no budget → the 16-level case composes `Ok` (red, no hang).

  Stub: T19's `compose` already keeps the name stack and stops on a repeated name with an empty-text skip, so a cycle never overflows; T20's RED fails on the text and the path. Planted: a reversed cycle path → `cycle_two` red. Size ≈ 35.
  files: crates/pin-gitlab-ci/src/vars.rs · verify: V_GL && SNAP0 && CARGO0 && WIRE0 && SCAN0 · check: `grep -q 'variable cycle: ' crates/pin-gitlab-ci/src/vars.rs && grep -q 'pub(crate) fn finish(' crates/pin-gitlab-ci/src/vars.rs && grep -q 'fn cycle_deep_path' crates/pin-gitlab-ci/src/vars.rs && grep -q 'fn compose_budget' crates/pin-gitlab-ci/src/vars.rs` · depends: T19

**Join 2** (orchestrator): merge `v1b-d`, `v1b-e` and `v1b-f` into `v1b`, run GATE and DRIFT, then remove the lane worktrees and branches.

### Serial — checkpoint and wiring of `evaluate` (on `v1b`)

- [x] V1b.T21: CHECKPOINT (review card, Sonnet high or Opus, read-only). Read the diff `$B..HEAD` against this plan, §C.1's sources and V §6.1, §6.2, §6.4. The focus:
  - (a) D294: every V1c item has its extension point, and nothing of V1c is built;
  - (b) the merge, `extends`, `!reference` and merge-key semantics match [G1]–[G6];
  - (c) the lanes respected their files;
  - (d) the gates (SNAP0, WIRE0, SCAN0, DRIFT0) are green on the merged branch.

  Output: `/home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-26-v1b/checkpoint-review.md` (not committed). Findings are fixed or routed to T22–T28 before T22, and the commit is `--allow-empty` with the verdict.
  files: none · verify: GATE && DRIFT · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-26-v1b/checkpoint-review.md` · depends: Join 2
- [x] V1b.T22: job targets (V §5.1 Use, §6.2; D298; §F.8). In `pipeline/uses.rs`: `pub(crate) fn job_targets(job: &Map) -> Vec<(&'static str, Rc<Scalar>)>` returns the job's scalars whose value contains `$` (none for a map with a `trigger` key, M5):
  - `image` as a scalar, or `image.name` → `IMAGE`;
  - `services[i]` as a scalar, or `services[i].name` → `SERVICE`;
  - in that order.

  RED (unit, uses.rs):
  - `image_forms`;
  - `services_forms`;
  - `literal_images_are_not_uses` (no `$` → none, VD14);
  - `trigger_job_has_no_uses` (M5: `deploy: {trigger: {include: x.yml}, image: $X}` → none).

  Stub: `vec![]`. Planted: skip `services[i].name` → `services_forms` red. Size ≈ 25.
  files: crates/pin-gitlab-ci/src/pipeline/uses.rs · verify: V_GL && SNAP0 && CARGO0 && WIRE0 && SCAN0 · check: `grep -q 'pub(crate) fn job_targets(job: &Map)' crates/pin-gitlab-ci/src/pipeline/uses.rs && grep -q 'fn services_forms' crates/pin-gitlab-ci/src/pipeline/uses.rs` · depends: T21
- [x] V1b.T23: `evaluate` for `.gitlab-ci.yml` and its includes: §6.8 rows 1–12, 20, 26–29 (D295, D307, D309; §F.8; §G.2). In `pipeline/mod.rs`:
  - `pub struct Inputs { pub computed: Computed }` (Default) and `pub enum Target { Image }`;
  - `pub struct Evaluated { pub roots: Vec<Root>, pub project: Project<Target> }` (Default);
  - `pub fn evaluate(files: &dyn ProjectFiles, inputs: &Inputs) -> Evaluated` runs §F.8 steps 1–6 for the Main root only: merge, `extend_all`, `resolve_refs`, `apply_default`, global bindings, then per job its scope and `job_targets` → `Use { kind, at, context: "job <name>", value: finish(compose, [broken, pipeline error (D315), scope.failed]), explicit: false, target: Target::Image }`;
  - `project.defs` = `Defs` in id order; `occurrences` and `claimed` stay empty (V1d).

  New test file `crates/pin-gitlab-ci/tests/pipeline.rs` with `render`/`frozen` (§F.10). RED (pipeline unit): `row01_top_level_definition_job_use`, `row02_already_pinned_variable`, `row03_job_shadows_top_level`, `row04_definition_in_local_include` (both directions), `row05_later_include_and_root_win`, `row06_extends_chain`, `row07_variables_null_drops_base`, `row08_reference_variable`, `row09_anchor_merge_key`, `row10_default_image`, `row11_chain_tail`, `row12_use_site_literal`, `row20_cycle`, `row26_inherit_variables`, `row27_empty_job_variables`, `row28_extends_errors`, `row29_unknown_reference`, each with exactly §G.2's input and expected lines.

  Stub: `Evaluated::default()`. Planted:
  - the root merged first → `row05_later_include_and_root_win` red;
  - drop `apply_default` → `row10_default_image` red;
  - drop the extends gate in `finish` → `row28_extends_errors` red.

  Size ≈ 45.
  files: crates/pin-gitlab-ci/src/pipeline/mod.rs, crates/pin-gitlab-ci/tests/pipeline.rs · verify: V_GL && SNAP0 && CARGO0 && WIRE0 && SCAN0 · check: `grep -q 'pub fn evaluate(files: &dyn ProjectFiles, inputs: &Inputs) -> Evaluated' crates/pin-gitlab-ci/src/pipeline/mod.rs && for t in row01_ row02_ row03_ row04_ row05_ row06_ row07_ row08_ row09_ row10_ row11_ row12_ row20_ row26_ row27_ row28_ row29_; do grep -q "fn $t" crates/pin-gitlab-ci/tests/pipeline.rs || exit 1; done` · depends: T22
- [x] V1b.T24: all roots, unreadable includes, conditional freezing: rows 40, 41, 42, 46, 47 (V §6.1, §6.6, §7, VD3–VD6, VD42, VD51; D300–D303, D313; §F.8).
  - `evaluate` runs every root: `edges` and `primary_roots` (T14), then the children queue before the primary queue (D303). Pre-pass (L9, D303): before classifying, the trigger children of every primary root are computed transitively (uses discarded); a walked file so triggered is a Child, never an Orphan, whatever the sort order. A root's `children` are normalised and queued as Child, and each rel is evaluated once (first kind wins).
  - `broken` = `render` (T12) of the first `Unfollowable`: local `include <label> cannot be followed (<msg>)`, external `include <label> is not followed in this version` (follow). `Cause::Var(x)` takes the §6.6 text by D313, chosen after the merge.
  - `frozen` = `$X is defined in a conditionally included file (<f>)` (frozen) when the def's file is in `Pipeline::conditional`.
  - `Env::orphan` = the display of an Orphan root.

  RED (pipeline unit):
  - `row40_include_path_variable` (followed with `computed`; else unfollowable);
  - `row41_unfollowable_include` (missing, unparseable, outside, cycle);
  - `row42_conditional_include_frozen` (the use stays `ok`, the def is frozen);
  - `row46_orphan_defined`;
  - `row47_orphan_undefined`;
  - `external_include_not_followed` (`template:` and `component`);
  - `child_pipeline_is_root` (`trigger: include: child.yml` → a Child root, its own scope; the fixture per G.2: the parent defines no name the child reads, M4);
  - `roots_order_and_kinds`, `child_of_orphan_is_child` (L9: `a-child.yml` triggered by the Orphan `z-parent.yml` is a Child), `vd3_main_not_run` (§8: `.gitlab-ci.yml` as a `repo` file still gives its job a use).

  Stub: Main only (as T23). Planted:
  - orphan text replaced by the row 15 text → `row47_orphan_undefined` red;
  - conditional not transitive → `row42_conditional_include_frozen` red (its nested variant).

  Size ≈ 45.
  files: crates/pin-gitlab-ci/src/pipeline/mod.rs, crates/pin-gitlab-ci/tests/pipeline.rs · verify: V_GL && SNAP0 && CARGO0 && WIRE0 && SCAN0 · check: `for t in row40_ row41_ row42_ row46_ row47_ external_include_not_followed child_pipeline_is_root roots_order_and_kinds; do grep -q "fn $t" crates/pin-gitlab-ci/tests/pipeline.rs || exit 1; done && grep -q 'is not followed in this version' crates/pin-gitlab-ci/src/pipeline/include.rs` · depends: T23
- [x] V1b.T25: uses in their own scope (VD12) and the claim property (V §6.2 last bullet, §5.4 claim invariant; D308, D314; §E P-claim, P-site). The per-file target shapes count once per pipeline:
  - `discover::image_kind` becomes `pub(crate)` (DISC0's one line).
  - `pub(crate) fn file_targets(m: &FileModel) -> Vec<(&'static str, Rc<Scalar>)>`: every scalar of every document with a non-empty span, `image_kind(&s.path)` set and `$` in the value.
  - Each target that no job use of the pipeline has at the same (file, span.start) becomes one use:
    - in the config document: context = the written scope of `top` (D309); scope = `job_scope` of the top-level key when it is a job-like key of the extended config (gated like the job uses, D315), else the global bindings;
    - in another document: `Err(document <n> of <f> is not read by GitLab)` (policy), context `document <n>`.
  - Remove both build-up `allow(dead_code)` lines (D314). L6: fields kept for V1c/V1d that no V1b code reads (for example `Scalar.style`, `FileModel.in_run`) get a targeted `#[allow(dead_code)] // V1c/V1d: <reason>` in value.rs, load.rs, include.rs or vars.rs, each listed in the commit body.

  RED:
  - `hidden_template_own_scope` (pipeline unit: `.tpl: image: $IMG` with a top-level IMG → `hidden job .tpl image: ok`; with its own `variables` → its own);
  - `shadowed_include_site_own_scope`;
  - `other_document_not_read`;
  - `claim_covers_every_dollar_target` (P-claim, over every `crates/pin-gitlab-ci/tests/fixtures/*.yml` as its own walked file: ∀ `PinTarget::Image` from `discover` with `$` in the value ∃ a use with the same file, line and `span.start`);
  - `literal_leaves_are_verbatim` (P-site: ∀ uses, ∀ `Part::Literal` leaves with `verbatim = Some(v)`, `&text[v][range] == text`).

  Stub: no own-scope uses. Planted: skip hidden keys → `hidden_template_own_scope` red. N8: measured, no fixture has a `$` target under a hidden key, so the inline case `hidden_template_own_scope` is the required RED here, not a fallback; `claim_covers_every_dollar_target` stays the fixture-wide property. Size ≈ 40.
  files: crates/pin-gitlab-ci/src/pipeline/{mod.rs, uses.rs}, crates/pin-gitlab-ci/src/vars.rs (the allow line only), crates/pin-gitlab-ci/src/{value.rs, load.rs, include.rs} (targeted allows only, L6), crates/pin-gitlab-ci/src/discover.rs (one line), crates/pin-gitlab-ci/tests/pipeline.rs · verify: V_GL && SNAP0 && CARGO0 && WIRE0 && SCAN0 && DISC0 · check: `grep -q 'pub(crate) fn file_targets(' crates/pin-gitlab-ci/src/pipeline/uses.rs && grep -q 'fn claim_covers_every_dollar_target' crates/pin-gitlab-ci/tests/pipeline.rs && grep -q 'fn literal_leaves_are_verbatim' crates/pin-gitlab-ci/tests/pipeline.rs && ! grep -q 'cfg_attr(not(test), allow(dead_code))' crates/pin-gitlab-ci/src/pipeline/mod.rs crates/pin-gitlab-ci/src/vars.rs` · depends: T24

### Join — acceptance, final review, close-out (on `v1b`)

- [x] V1b.T26: acceptance sweep (§E). Run GATE, NIX, BUILDS, LEGS, V_CORE, V_GL, V_HELM, DRIFT twice, DRIFT0, SNAP0, CARGO0, WIRE0, SCAN0 and DISC0. Re-plant every §E violation once, see it red, and revert it. Log each command with its last lines in `/home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-26-v1b/acceptance.md` (not committed). The commit is `--allow-empty` and its body is the summary table.
  files: none · verify: all of the above · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-26-v1b/acceptance.md` · depends: T25
- [ ] V1b.T27: FINAL REVIEW (review card, Opus read-only: `model: "anthropic/claude-opus-5-5"`). The whole diff `$B..HEAD` is read against the V spec rows of V1b, D294–D314, §C.1 and §E. The reviewer also re-derives two §G.2 rows by hand from GitLab's docs. Output: `/home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-26-v1b/final-review.md` (not committed). Fixes go into `V1b.T27 fix: <ids>` commits.
  files: none · verify: — · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-26-v1b/final-review.md` · depends: T26
- [x] V1b.T28: spec close-out. Main spec `docs/superpowers/specs/2026-11-09-pin-toolkit-design.md`:
  - the Status line gets "V1b built (branch `v1b`, D294–D314; plan `docs/plans/v1b-pipeline-merge.md`)";
  - §12 gets rows D294–D314 (columns as D293's), with review amendments as `Dnnn amended:` rows;
  - §14.1 gets a **V1b close-out** entry with the carry-overs of §D.3: V1c's extension points, V1d's FS `ProjectFiles`/wiring/claiming/occurrences, V1e-1's `external` and the D301 replacement, and the accepted residuals of §J and §K;
  - the V1a close-out's L5 and N2 bullets get "(closed by V1b.T1 / V1b.T5)".

  V spec `docs/superpowers/specs/2026-11-12-variable-resolution-design.md`:
  - §6.1 and §6.2 get "As built (V1b, D29x…)" paragraphs (Psych merge keys, include cycle and budget, glob per [G2], extends and `!reference` texts, unread documents, external includes until V1e-1, the header rule of D317, the whole-pipeline gate of D315 and the expansion budget of D316);
  - §10's pipeline-unit row gets "(as built: inline `MemFiles`, D310)";
  - §15.1 row 8 gets **Built** (branch `v1b`, D294–D314) and the core list of D294; row 9 gets "extends V1b's `vars` core (D294): …" (its S-scenario wording waits for L11: main or owner decides).

  Docs only.
  files: the two spec files · verify: `git diff --stat` shows only the two spec files · check: `grep -q '^| D294 ' docs/superpowers/specs/2026-11-09-pin-toolkit-design.md && grep -q '^| D314 ' docs/superpowers/specs/2026-11-09-pin-toolkit-design.md && grep -q 'V1b close-out' docs/superpowers/specs/2026-11-09-pin-toolkit-design.md && grep -q '| 8 | V1b .*\*\*Built\*\*' docs/superpowers/specs/2026-11-12-variable-resolution-design.md && grep -q 'As built (V1b' docs/superpowers/specs/2026-11-12-variable-resolution-design.md` · depends: T27

## Design notes (not router tasks; read first)

### A. Motivation

#### A.1 Requirement

V1b builds the pure GitLab model that every later variable milestone reads: which files form which pipeline (roots, header, local includes), how they merge into one configuration, and how `extends`, `!reference`, `default:` and anchors shape each job (V §6.1 local part, §6.2). From that model it composes each `$`-bearing `image`/`services` value into a `Composed` with a tail site, or a `Failed` with its reason (V §5.2). Acceptance is the pipeline unit for §6.8 rows 1–12, 20, 26–29, 40–42, 46 and 47 (V §15.1 row 8). Those rows need a small core of scopes and expansion (rows 1, 3, 11, 12, 20, 26, 27), so V1b builds it, with the exact boundary to V1c in D294. Nothing is wired into a run (D295): V1d's grouping, routing and rows are the first consumers. The V1a close-out asks V1b to start with a compact re-record of the drift harness (L5) and to share the duplicated tree-parity test (N2).

#### A.2 Inventory at `$B` (972e002)

| Piece | Where | Use in V1b |
|---|---|---|
| `origin` types `FileId`, `Site`, `DefId`, `Definition`, `Part`, `Composed`, `Leaf`, `Use`, `Failed`, `Occurrence`, `Project` (+`Default`), consts | crates/pin-core/src/origin.rs l.16–164; `impl Composed` l.240 (`text` l.242, `defs` l.253, `tail` l.261) | built by `vars::compose` and `evaluate`; T2 adds `Site::new` (there is no production `Site` constructor yet) |
| `ReasonClass`, `Skip` | report.rs l.352 (`as_str` l.381); re-exported in origin.rs l.10 | every skip, class at creation (VD56) |
| `yaml::tree`: `Doc` l.12, `Tree` l.24 (`Alias { anchor: usize, span }` l.37, `Tagged { tag, args, span, anchor }`), `Entry` l.53, `Key` l.61, `Word` l.68, `Doc::anchored` l.77, `Entry::is_merge` l.84, `Tree::aliases` l.91, `Tree::scalars` l.130, `tree()` l.147 | crates/pin-core/src/yaml/tree.rs | input of `value::file_value` (aliases are not expanded by `tree`) |
| `ScalarRef { path, doc, line, span, style, value, anchor, … }`, `Style::{Plain, Single, Double, Block}`, `inside_token` | crates/pin-core/src/yaml.rs l.48, l.38, l.701 | `Site`, `null`, `top`; the comment rule |
| `LineIndex::{new, line_end}` | crates/pin-core/src/text.rs l.10, l.42 | `comment_ok` |
| `discover`, the comment rule, `image_tail`, `image_kind` | crates/pin-gitlab-ci/src/discover.rs l.259, l.274, l.417, l.435 | the per-file target shapes (T25, P-claim); `image_kind` becomes `pub(crate)` |
| `IMAGE`, `SERVICE` | crates/pin-gitlab-ci/src/lib.rs l.20, l.22 | `Use.kind` |
| `NOT_A_JOB` | crates/pin-gitlab-ci/src/script.rs l.102 | not reused (script semantics); `structure::KEYWORDS` is new |
| `Plugin`, `DynPlugin`, `Selection` | crates/pin-core/src/plugin.rs l.331, l.357, l.224 | untouched (WIRE0); `ProjectFiles` is re-exported there |
| `run_project`, `run` (oracle) | crates/pin-core/src/run.rs l.1617, l.1492 | untouched (WIRE0) |
| drift harness: `Corpus::record` l.122, `drift_over_composite_corpus` l.166, 4 more tests; 17 snapshots, 50 329 lines | crates/pin-toolkit/tests/drift.rs; tests/snapshots/drift__*.snap | T1 re-records compactly |
| `tree_parity.rs` ×2 (106 lines each, differing in l.53–54) | crates/pin-gitlab-ci/tests/, crates/pin-helm/tests/ | T5 |
| `regex` (unconditional), `test-support` feature | crates/pin-core/Cargo.toml l.21, l.15; lib.rs l.6 (cfg pattern) | `include_glob`; `MemFiles`, `test_support` |
| gitlab-ci fixtures (21 files) | crates/pin-gitlab-ci/tests/fixtures/*.yml | P-claim, P-site corpus |

### B. Approach

#### B.1 Pieces

1. **pin-core** (T2–T5):
   - `Site::new` (origin);
   - `files`: `ProjectFile`, `ProjectFiles`, `include_glob`, test-support `MemFiles`;
   - `test_support::tree_matches_scan`.
2. **`pipeline::value`** (T6–T8): the merged-tree value. It is built per file from `yaml::tree`, with aliases resolved (`Rc`-shared, VD25), Psych merge keys and `!reference` kept, plus `deep_merge` and `inherit`.
3. **`pipeline::{include, load, merge, roots}`** (T10–T14): the header, include entries, a memoised loader, local targets with globs, the include DFS, and roots.
4. **`pipeline::structure`** (T15–T17): jobs, `extends`, `!reference`, `default:`, trigger children.
5. **`vars`** (T9, T18–T20): the lexer, `Computed`, bindings, definitions, job scopes, `compose`, cycles, `finish`.
6. **`pipeline::{uses, mod}`** (T22–T25): job targets, `evaluate` over all roots, uses in their own scope, the corpus properties.

#### B.2 Shape of the diff

New files:
- `crates/pin-core/src/files.rs` (≈ 70) and `test_support.rs` (≈ 75, moved);
- `crates/pin-gitlab-ci/src/pipeline/{mod.rs ≈ 120, value.rs ≈ 105, include.rs ≈ 80, load.rs ≈ 30, merge.rs ≈ 45, roots.rs ≈ 35, structure.rs ≈ 115, uses.rs ≈ 50}` and `src/vars.rs` (≈ 145);
- `crates/pin-gitlab-ci/tests/pipeline.rs` (≈ 450 test lines).

Changed files:
- origin.rs (+12);
- pin-core lib.rs (+3) and plugin.rs (+1);
- pin-gitlab-ci lib.rs (+2) and discover.rs (1 line);
- drift.rs (≈ +110/−20) and its snapshots (−38 000 lines);
- the two `tree_parity.rs` (−100 each).

No `Cargo.toml` changes.

#### B.3 Lane disjointness

| Lane | Tasks | Files (exclusive) |
|---|---|---|
| 0 | T0–T2 | drift.rs + snapshots; origin.rs; pin-gitlab-ci lib.rs; the skeleton files (created empty) |
| A | T3–T5 | pin-core files.rs, lib.rs, plugin.rs, test_support.rs; both tree_parity.rs |
| B | T6–T9 | pipeline/value.rs; vars.rs |
| D | T10–T14 | pipeline/include.rs, load.rs, merge.rs, roots.rs |
| E | T15–T17 | pipeline/structure.rs |
| F | T18–T20 | vars.rs |
| serial | T22–T25 | pipeline/uses.rs, mod.rs; tests/pipeline.rs; discover.rs (1 line); vars.rs (the allow line) |

Lanes B and F both write vars.rs, but in different forks (B is merged at Join 1, before F starts). The skeleton of T2 declares every submodule, so no lane touches `mod.rs` or `lib.rs`. Lanes D–F never edit value.rs (L8; the test helper `parse_map` is T6's).

#### B.4 T1: compact drift re-record at BASE (procedure; D311)

- **R1.** On `v1b`, write the new drift.rs (§F.9; `line_diff_roundtrip` and `line_diff_format` red first, then green).
- **R2.** `git worktree add --detach .worktrees/v1b-base "$B0"` (B0 = `159097a`).
- **R3.** Copy `crates/pin-toolkit/tests/drift.rs` into the BASE worktree. The helpers it uses (`crates/pin-toolkit/tests/support/mod.rs`, `crates/pin-gitlab-ci/tests/common/`) are unchanged since BASE. Prove it with `git diff --quiet "$B0" HEAD -- crates/pin-toolkit/tests/support crates/pin-gitlab-ci/tests/common crates/pin-gitlab-ci/tests/fixtures/ci-e2e.yml crates/pin-gitlab-ci/tests/fixtures/ci-anchors.yml crates/pin-gitlab-ci/tests/fixtures/ci-update.yml crates/pin-helm/tests/fixtures/maps.yaml crates/pin-helm/tests/fixtures/strings.yaml Cargo.lock` (measured: only new test files were added since BASE). If that fails, stop and report.
- **R4.** In the BASE worktree (its own `target/`, Cargo env as above): `INSTA_UPDATE=always cargo test -p pin-toolkit --test drift` once, then `INSTA_UPDATE=no` twice, green, with no `.snap.new`. **If it does not compile at BASE, stop and report to the orchestrator** (main's condition). Do not adapt the BASE code.
- **R5.** Copy the 13 recorded `crates/pin-toolkit/tests/snapshots/drift__*.snap` into `v1b`. `git rm` the 4 `drift__check__*` and the 6 `drift__*__v1.snap`.
- **R6.** `git worktree remove --force .worktrees/v1b-base`.
- **R7.** At `v1b` HEAD (V1a's code), DRIFT is green twice with no `.snap.new`. That proves V1a's tip ≡ BASE under the compact harness. Commit drift.rs and the snapshots only, as `V1b.T1: compact drift harness recorded at BASE`. N7: recording at `$B` in the same commit was weighed and rejected; A4 keeps BASE.

**Zero coverage loss.** The old record held, per (mode, format, verbosity): `exit`, the redacted stdout, the redacted stderr, and per file `unchanged`, or `changed` with the full new text. The new record holds the same `exit`, stdout and stderr verbatim. Per changed file it holds `line_diff(visible(before), visible(now))`, and the test asserts that `apply_diff` reconstructs `visible(now)` from the corpus input. So the old files section is a function of the new record. check is not snapshotted, but the test asserts it byte-equal to dry-run, which is snapshotted. The v1 record is snapshotted as a diff over v0, and the test asserts that it reconstructs v1. `drift__debug_policy` is unchanged. Every byte the old snapshots constrained is still constrained, and a regression in any of them still fails DRIFT. Expected size: ≈ 12 000 lines instead of 50 329 (pin/update json ≈ 2 900 each, dry-run json ≈ 4 259, human ≤ 700, v1 diffs ≤ 40 each).

### C. Decisions (continue main spec at D294)

| # | Choice | Rationale | Rejected alternative, why |
|---|---|---|---|
| D294 | **V1b/V1c boundary (`vars` core).** V1b builds: (1) §6.3 step 2 (top-level `variables:` after the include merge; `inherit:variables` false or list) and step 3 (job `variables:` after `extends` and `!reference`, job wins by key; `variables: null` drops; `variables: {}` → the VD27 scope skip); (2) a binding reader `read_binding` that turns a non-null scalar into a `Definition` and anything else into `Unreadable($X has no string value)`; (3) the lexer: `$NAME` and `${NAME}` in every sink, `%NAME%` in definition values, NAME = `[A-Za-z0-9_]+`, every other `$` form one `Unsupported` token reported as `unsupported expansion <tok>`; (4) `compose`: recursive `Part::Var`, cycles, a name missing from the scope looked up in `Computed`, then the undefined texts of rows 15 and 47; (5) include-path expansion against `Computed` only (§6.6 texts). **V1c only adds:** entries in `Computed` and its fallback for run-time `CI_*`/`GITLAB_*` names (§6.5, VD60, VD72), built from `ProjectEnv`; `Unreadable` bindings for §6.3 steps 4–5 (rules:variables, matrix); `read_binding` arms for the hash form (`value:`, `expand: false`, `options:`), typed plain scalars (VD28) and block or multi-line values (frozen); `Unsupported` texts of rows 31–32 (row 30's text is already the generic one); include-entry uses (rows 37–39) and image-paths uses (row 48) as new `Target` variants and `Inputs` fields. Signatures that V1c keeps: `Computed::get(&self, name) -> Option<Result<String, Skip>>` (owned, M1; V1c adds a `run_time` switch), `Inputs` (a struct with `Default`), `Target` (an enum), `read_binding(…, ctx: &ScopeCtx)`, `compose(…, env: &Env)`, `Env::new`. Named hooks, none built here: (a) `unsupported_text(tok) -> Skip` (rows 30–32); (b) a `Binding::Raw(DefId)` arm, or a flag on `Def`, that `compose` honours without lexing (row 22, `expand: false`); (c) `ScopeCtx { frozen, display }` (rows 25, 42); (d) `Env::new(&Computed)` with the fields V1c extends (the include sink for rows 37–38: `percent` and the §6.6 texts); (e) the row-13 tail check runs after `finish`, in `evaluate` | rows 1, 3, 11, 12, 20, 26 and 27 are V1b's (V §15.1 row 8) and need compositions. Extension points with the final shapes mean V1c adds arms and fields and rewrites nothing (main A1) | Building all of §6.3–§6.6 now (pulls V1c's rows and `ProjectEnv` into V1b); stubbing compositions (rows 1–12 could not be tested) |
| D295 | **Nothing is wired.** No `Plugin::project`, no `ProjectEnv`, no FS-backed `ProjectFiles`. `run_project`, the toolkit and helm are untouched (WIRE0). V1b is not user-visible: zero drift, DRIFT and SNAP0 stay gates, no README task | D290 leaves the pass hooks and `DynPlugin` to V1d. The model has no consumer before V1d's grouping and rows (main A2) | Calling `evaluate` from `run_project` and discarding the result (cost and risk for no output) |
| D296 | `pin_core::files`: `ProjectFile { id, rel, display, in_run, text }` (§5.3 without `external`) and `ProjectFiles { run_files, get, glob }`, re-exported from `plugin`. `include_glob(pattern) -> Regex` implements GitLab's conversion ([G2]) once for every implementation (amended T27 M1: `-> Option<Regex>`; a pattern the regex crate refuses, such as one past its size limit, is `None` and matches nothing, so the include is `no file matches`). `MemFiles` (test-support) is the in-memory implementation, with ignored and unreadable files. V1e-1 adds `external` (a field and a trait method with a default); V1d builds the FS implementation (§L L1) | the model needs on-demand reads and globs, and the trait is §5.3's. One glob function keeps the test double and the future FS implementation equal | Defining the trait in pin-gitlab-ci (§5.3 puts it in pin-core, and helm will need it); globset (other `*` semantics, and a new dependency for pin-core) |
| D297 | `Site::new(file, text, line, span, value, comment_ok)` in origin: `verbatim` = the inner range (without quotes) when the token is one line, non-empty and `text[inner] == value`. `comment_ok` = discover's line rule (discover.rs l.274), computed from the tree's scalar and alias spans | §5.2's definition of `verbatim`, applied once in a pure place. The same comment rule as today's per-file targets | A constructor taking `&ScalarRef` (would make the ungated origin depend on `yaml`) |
| D298 | Merged-tree representation (V §15 leaves it to the builder): `Value::{Scalar(Rc<Scalar>), Map(Rc<Map>), Seq(Rc<Vec<Value>>), Reference(Rc<Vec<String>>), Broken(Rc<Skip>), Opaque}`. `Scalar { site, value, style, null, top, doc }`. `Map` is ordered, with unique keys (first position, last value). Aliases share `Rc`s, so every scalar keeps its `Site` | V §6.1's requirement that the merged tree keep every scalar's `Site`. `Rc` sharing keeps aliases linear (§K R4). `Broken` carries a `!reference` failure to exactly the uses that read it | Re-using `yaml::Tree` with an overlay (merge and extends need owned, re-combinable values); `IndexMap` (a new dependency) |
| D299 | YAML merge keys and duplicate keys follow Psych ([G6]): `<<` with a map or alias overwrites earlier keys and is overwritten by later ones (positional); `<<` with a sequence lets earlier items win; any other `<<` value is a literal key; a duplicate key keeps its first position and takes the last value | GitLab loads CI YAML with Psych, so GitLab's semantics are Psych's, not the YAML spec's "explicit keys win" | The YAML 1.1 merge-key spec (differs from what GitLab does) |
| D300 | **Includes** ([G1], [G2]): the forms of §F.4. Nested includes are merged first and later includes win; the root is merged last; maps deep-merge and the rest is replaced. Every occurrence of a twice-included file is merged (the last wins). A file already on the DFS stack is `include cycle`, because GitLab rejects loops ([G1]). More than 150 include occurrences is `more than 150 includes`. A local path is stripped of one leading `/`, `.` and empty segments are dropped, and `..` is `outside the repository`. A glob's matches drop the including local file (M3, [G8]). `.` and empty segments are followed (N5: lenient; GitLab looks them up verbatim and fails, so the pipeline is rejected either way). A glob uses `include_glob`, results sorted, and no match is `no file matches`. A load failure gives `not found`, the read message or the parse message. An empty config is `empty file`, a non-map config is `not a mapping`, and an unknown entry is `not a valid include entry`. All of these render as `include <label> cannot be followed (<msg>)` with class `follow`; `<label>` is the path as written (a glob's matched rel) | V §6.1's merge order and unreadable-include rule (VD5), with GitLab's documented behaviour for duplicates and loops. The budget bounds diamond-shaped include graphs | Deduplicating includes (same values but different positions); following a cycle once (GitLab rejects the pipeline) |
| D301 | External includes (`project`, `component`, `remote`, `template`, a URL string) make the pipeline incomplete with `include <label> is not followed in this version` (class `follow`; VD42 labels). V1e-1 replaces this for `project` and `component` with following | an unseen file may define or read any name (VD5). The skip is the safe outcome until V1e-1 (main A3) | Ignoring them until V1e-1 (unsafe compositions in the model V1d will consume) |
| D302 | A file reached through a conditional entry (`rules:`) is conditional, and so is everything it includes, transitively. A file that is conditional in any pipeline freezes its definitions: `$X is defined in a conditionally included file (<f>)` (class `frozen`) | VD6: presence depends on run-time rules, and a nested include is present only if its includer is | Freezing only direct entries (a nested definition would look certain) |
| D303 | **Roots** (V §6.1, VD3, VD4). G = include edges from walked ∪ `.gitlab-ci.yml` ∪ files reached from them. Primary roots, in order: `.gitlab-ci.yml` (Main, also when not walked); walked files with in-degree 0, sorted (Orphan); then, repeatedly, the lowest unreached walked file (Cycle). Trigger children (`trigger: include:` local targets of the extended jobs) are queued as Child and processed before the next primary root; each rel is evaluated once and the first kind wins (L9: the kind is fixed by the pre-pass in T24, before the Orphan pass). Amended T27 (final review L1): a triggered primary root that no evaluated pipeline reaches (it triggers itself, or a trigger cycle among such roots) is evaluated after the other roots, as a Child (`trigger_cycle_still_evaluated`) | the spec's definition, made deterministic. Children first, so a walked child pipeline is a Child, not an Orphan | Children as separate graph nodes (the spec keeps `trigger` edges out of G) |
| D304 | **`extends`** ([G3], [G4]): after the include merge; bases deep-merged in order, then the job. The checks, in [G4]'s order: `extends: <b> is not defined`, `extends: <b> is not a mapping`, `extends: nesting too deep (more than 11 levels)` (an entry with its own `extends` and more than 10 ancestors, so at most 11 hops), `extends: circular dependency (<k> -> … -> <k>)`. The error skips every use of the pipeline with that text (class `policy`; D315, owner-approved 2026-11-26; the first draft skipped per job) | GitLab's own algorithm and limits, scoped per job as V §6.2 says (§L L2) | GitLab's whole-pipeline rejection (V §6.2 scopes it per job) |
| D305 | **`!reference`** ([G3], [G5]): after `extends`, `dig` on the extended config, resolved recursively. `!reference: <p> not found` (a miss, a non-map step, a null or `false` value), `… is not valid`, `… is part of a circular chain`, `… nests more than 10 levels` (V §6.2's bound; GitLab's resolver has no nesting limit: the docs' ten levels are for `script` arrays, [G5]). The failure becomes `Value::Broken` in place, and since D315 the first failure gates every use of the pipeline. Validity is the T8 form check (flow or block sequence); the item types are not checked (L4 residual, §J). The walk is memoised by `Rc` pointer (class `policy`; `<p>` printed `[.a, b, C]`) | GitLab's resolver order and miss rules; V §6.2's "for uses that need it" | Resolving before `extends` (GitLab resolves after) |
| D306 | **`default:`** ([G7]): after `extends` and `!reference`, a job without `image`/`services` takes `default.<key>`, else the deprecated top-level `<key>`, unless `inherit:default` is `false` or a list without the key. `default:` wins per key when both exist (§L L10); GitLab rejects such a config (`InheritError`, `default.rb` `overwrite_entry`: "<key> is defined in top-level and `default:` entry"), so the choice is harmless. Trigger jobs take no default (M5: GitLab's `bridge.rb` has no `image`/`services` entry). A null `image:` counts as unspecified (L3). `inherit(job, key)` is shared with `inherit:variables` | V §6.2. GitLab applies defaults when composing job entries, after the config is expanded | Applying defaults before `extends` (a key from a base must win over the default) |
| D307 | **Uses and reasons.** Job uses come from `image`, `image.name`, `services[i]` and `services[i].name` whose value contains `$` (literal-only references stay per-file, VD14). Each use is composed in its job's scope. `finish` then applies the gates in order: pipeline incomplete (D300/D301), the pipeline's first `extends` or `!reference` error (D315, whole pipeline), the scope failure (VD27, a broken `variables`). A gated use keeps the definitions its composition read (VD37). Classes: `follow` (includes), `policy` (`extends`, `!reference`, unsupported expansion, unread document, variable cycle; N6), `unknown-value` (undefined, `variables: {}`, no string value, `Computed` errors, the expansion budget of D316), `frozen` (conditional) | VD56 wants classes set at creation from P §10.6's closed set; the precedence reports the broadest cause first | Classing `extends`/`!reference` as `error` (P §10.6 reserves it for failed lookups and internal steps) |
| D308 | **Own scope (VD12).** Each per-file target shape (discover's `image_kind`: `image`/`services` at the root or one key down) with `$` that no job use of the pipeline covers becomes one use. In the config document, its scope is that of its top-level key when that key is a job-like key of the extended config (else the global bindings), and its context is the written scope. In any other document, it is `document <n> of <f> is not read by GitLab` (policy) | VD12 for library templates and shadowed sites. Matching discover's shapes gives V1d's claim invariant by construction (P-claim). L7: a walked file that no evaluated pipeline merges (budget cut-off) has no uses, so V1d must not assume claim coverage there (D.3) | No use for unread documents (would break V1d's "every `$` target is claimed" invariant) |
| D309 | Context and scope strings from the top-level key: `job <k>`; `hidden job <k>` (`.k`); `top-level` (`variables`, `image`, `services`, root-level scalars); `default`; `key <k>` (other keywords). Job uses: `job <name>`. One `DefId` per (file, `span.start`, name); `Project.defs` is in id order. `occurrences` and `claimed` stay empty (V1d) | V §5.2's examples ("job build", "top-level", "hidden job .tpl"); a stable identity across jobs and pipelines | Per-job definitions (one site would get many ids) |
| D310 | **Test layer:** the pipeline unit uses inline `MemFiles` cases in `tests/pipeline.rs`, rendered to lines (§F.10), with exact expected vectors. It deviates from V §10's `tests/fixtures/vars/<case>/` wording (main A6) | each case is a few lines of YAML; input and expectation side by side; no insta, so SNAP0 stays clean and nothing is accepted blindly | Fixture directories (inputs far from their expectations); insta snapshots (blind acceptance) |
| D311 | **Compact drift harness (T1):** per-file Myers line diffs with an apply self-check; check asserted byte-equal to dry-run (4 snapshots dropped); `-v` stored as a diff over v0 with an apply self-check. 17 files → 13, ≈ 50 k → ≈ 12 k lines. Recorded at BASE in a temporary worktree (§B.4) | V1a follow-up L5. Zero coverage loss is proven in the test itself (main A4) | sha256 plus changed lines (a hash hides what changed); a diff crate (CARGO0) |
| D312 | N2: `pin_core::test_support::tree_matches_scan(dir, min_files, min_ok)` (test-support and yaml); both `tree_parity.rs` files call it with their constants | one implementation of the parity check (V1a N2) | Leaving both copies (they drift) |
| D313 | **Texts.** An undefined name gives row 15's text, except in an Orphan root's pipeline, which gives row 47's (with the root's display). V1c splits off the computed and run-time names. For an include path with `$X` that `Computed` cannot answer, the §6.6 text is chosen after the merge: `X` is a key of the merged top-level `variables:` → `(CI-file variables do not apply here; GitLab reads it as empty)`, else `(a settings or trigger variable)` | V §6.8's fixed texts (§15: verbatim). §6.6 distinguishes the two cases, and only the merged view knows whether `X` is a CI-file variable | Choosing before the merge (an include could define `X` later in merge order) |
| D314 | A build-up allowance: `#![cfg_attr(not(test), allow(dead_code))]` in pipeline/mod.rs and vars.rs from T2 to T25, removed in T25 (grep-checked) | the lane pieces are `pub(crate)` and unused until `evaluate` calls them, and clippy runs with `-D warnings` | Making the internals `pub` (an accidental public API) |
| D315 | **Whole-pipeline gate for `extends` and `!reference` errors** (owner-approved 2026-11-26; orchestrator's proposal, L2). Any `extends` error (unknown base, not a mapping, nesting, circular) or `!reference` error anywhere in the merged configuration, in any top-level entry (hidden or unused included), gives every variable use of the pipeline the first such error: top-level key order, and per key the `extends` error before its references. Class `policy`. It is a gate like VD5's for includes, applied after the include gate and before the scope failures (D307). Amends V §6.2 (done in the T0 fix commit) and D304, D305, D307; supersedes the per-job rule of the first draft | (a) GitLab rejects the whole pipeline for any such error, even in an unused hidden template (`Extendable` walks every key; `RESCUE_ERRORS` ⊇ `ExtensionError`, `TagError`, [G3]); (b) a job whose configuration cannot be built hides what it would read: a typo base (`extends: .bse`) next to `image: $IMG-alpine` would let V1d pin the base's `IMG` for another job, which the user's fix then contradicts (VD5's "an unseen file may read any name", applied to an unseen base); (c) it is simpler: no per-job error map decides which uses fail (M2's memo fix still makes the error set independent of key order); (d) the cost is nil: such a pipeline does not run, so the user must fix it before any pin matters | Per-job skipping (V §6.2's first draft): reads of an unseen base can be wrong |
| D316 | **Expansion budget (M6).** `compose`'s `expand` counts the parts it builds and the text bytes it produces; past 10 000 parts or 64 KiB of text the composition fails with `variable expansion too large` (class `unknown-value`) and stops recursing. The reason is a hostile-input cap: a 42-line file with doubling definitions makes 2^40 leaves, so one use could hang or exhaust memory. GitLab bounds its own expansion the same way (`Collection.check_expanded_size!`, which falls back to the unexpanded value; [G9]). Both numbers are far above any honest image reference | Hostile-input bound (the blow-up of §K R4). An unbounded expansion; an error without a reason class |
| D317 | **Header and config document (L1), as GitLab reads them.** Document 0 is a header when it is a map with the key `spec` (other keys may sit beside it) and the file has at least two non-empty documents (`multi_doc_yaml.rb` splits into at most three pieces; `result.rb` `has_header?`). Then GitLab's config is the last piece (`content`), which the plan returns as `docs.len() - 1`. A single spec-only document is no header, it is the config. Without a header the config is document 0, as before; a non-header file with several documents is not re-verified here (§J residual). Amends V §6.1 (done at T28) | L1: the T0 reviewer read GitLab's `result.rb` and `multi_doc_yaml.rb`; the fixture `ci-multidoc.yml` is a header with two more documents, whose config is the third piece | V §6.1's "document 1 is the config": a single spec-only document would index a missing document, and a header with siblings or a third piece reads differently in GitLab |
| D318 | **`!reference` resolution budget** (T27; orchestrator-approved 2026-11-26). `resolve_refs` counts its resolution steps per pipeline: every reference it resolves and every map or sequence it visits below a reference (the chain is not empty), memo hits included. The top-level walk is not counted: the memos keep it linear in the file size, so a large honest configuration cannot reach the cap without references. Past 100 000 steps every further step returns a `Broken` `!reference resolution too large` (class `policy`) at once, without walking, so the work after the cap stays bounded whatever follows it. That failure is a `!reference` error like any other: D315 skips the whole pipeline with the first error in GitLab's order, which in practice is the genuine one (an explosion needs failing subtrees, and the first of them is walked, failure included, before it repeats), so the overflow text sits in the tree but is in practice not the reported reason; it is reported only when the cap is hit before any failure (a reference target of more than 100 000 nodes). The reason is a hostile-input cap like D316: references that fan out over distinct paths (b per node over 10 levels) make b^10 chains, all failing, and a failure is memoised only per (node, chain); b = 4 (200 lines) took 7 s in a debug build, and 6^10 in 420 lines extrapolates to hours. 200 jobs with 3 references each take 1 000 steps (`reference_steps_realistic`). Tests: `reference_fan_out_is_bounded` (the overflow in the tree, the genuine first error reported, a test-only step budget), `hostile_reference_fan_out_is_bounded` (through `evaluate`) | A hostile-input bound (§K R4) that keeps D305's texts and D315's order | A coarser memo key: the result depends on the chain through the circular check and the depth, so a sound key must keep the chain paths the subtree can reach, which is costly and has no clear bound. The overflow taking precedence over earlier errors: it hides the genuine error the user must fix. Counting the top-level walk: a large honest configuration could reach the cap |

#### C.1 GitLab sources (A7)

- **[G1]** https://docs.gitlab.com/ci/yaml/includes/ — "Merge method for `include`" (nested includes first, the last included file wins, the main file is merged last, deep merge of hash maps, everything else replaced); "Use nested includes with duplicate `include` entries" (the last time a file is included overrides the earlier ones); "Use `include:local` with wildcard file paths"; "`Maximum of 150 nested includes are allowed!`" (a loop such as include1 → include2 → include1 is an error); "Use variables with `include`" (global and job variables cannot be used).
- **[G2]** https://gitlab.com/gitlab-org/gitlab/-/raw/master/app/models/repository.rb `search_files_by_wildcard_path`: `RE2::Regexp.escape(path)`, then `\*\*\/` → `(.*?\/)?`, `\*\*` → `.*?`, `\*` → `([^\/])*?`, matched as `^…$`. It differs from [G1]'s text for `configs/**/*.yml`, which the docs say matches subfolders only; the source matches `configs/a.yml` too (§L L5). GitLab's own `spec/models/repository_spec.rb` (l.1689, "when specifying a wildcard path with `**/` that should match root level files") pins `**/*.md` → `README.md`, so the source is the tested behaviour.
- **[G3]** https://gitlab.com/gitlab-org/gitlab/-/raw/master/lib/gitlab/ci/config.rb `build_config`: YAML load, then `External::Processor` (includes), then `Extendable` (extends), then `Yaml::Tags::Resolver` (`!reference`). Errors of each step are a `ConfigError` for the whole pipeline (`RESCUE_ERRORS`).
- **[G4]** https://gitlab.com/gitlab-org/gitlab/-/raw/master/lib/gitlab/ci/config/extendable/entry.rb: `MAX_NESTING_LEVELS = 10`. `extend!` returns the value when it has no `extends`; it checks unknown keys, then invalid base hashes, then nesting too deep (`ancestors.count > 10`), then circular (`ancestors.include?(key)`); then `merged = {}; base_hashes!.each { |h| merged.deep_merge!(h) }; merged.deep_merge!(value)`.
- **[G5]** https://gitlab.com/gitlab-org/gitlab/-/raw/master/lib/gitlab/ci/config/yaml/tags/reference.rb and `…/tags/base.rb`: `resolver.config.dig(*location)` (the config after `extends`, [G3]); `nil` or `TypeError` → "could not be found"; valid = a non-empty sequence of strings; "is part of a circular chain".
- **[G6]** https://raw.githubusercontent.com/ruby/psych/master/lib/psych/visitors/to_ruby.rb `revive_hash`: `<<` with an alias or mapping → `hash.merge! val`; with a sequence → `h = {}; val.reverse_each { |v| h.merge! v }; hash.merge! h`; otherwise a literal key; other keys `hash[key] = val`.
- **[G7]** https://docs.gitlab.com/ci/yaml/#default, https://docs.gitlab.com/ci/yaml/#inherit, https://docs.gitlab.com/ci/yaml/#extends, https://docs.gitlab.com/ci/yaml/yaml_optimization/. Their content (default keywords, `inherit:default`/`inherit:variables`, 11 levels of `extends`, anchors per file, `!reference` nesting) comes as summarised in V research `.superpowers/sdd/2026-11-12-variables/research-gitlab-variables.md` §1. These pages were not re-fetched for this plan; T0 checks them.
- **[G8]** https://gitlab.com/gitlab-org/gitlab/-/raw/master/lib/gitlab/ci/config/external/mapper/location_expander.rb `expand_wildcard_paths`: leading slashes are stripped before the glob and the read (`remove_leading_slashes`, also in `file/local.rb`); a glob match equal to the parent file of a `File::Local` parent is skipped ("Prevent self-inclusion"). The repository config is itself a `File::Local` parent (`lib/gitlab/ci/project_config/project_setting.rb` `content` → `ci_yaml_include` in `source.rb`, `internal_include_prepended?`), so `.gitlab-ci.yml` is skipped too (M1; the earlier "not covered" was wrong). Read by the T0 reviewer; M3 and §J.
- **[G9]** https://gitlab.com/gitlab-org/gitlab/-/raw/master/lib/expand_variables.rb `VARIABLES_REGEXP` (also used for include strings) and `Collection.check_expanded_size!` (the size bound, D316); read by the T0 reviewer.

### D. Behaviour

#### D.1 Nothing user-visible changes

No binary path reaches `pipeline` or `vars` (WIRE0). Output, exit codes, written bytes and diagnostics are those of `$B`, which equals BASE under the compact harness (T1 R7).

#### D.2 Why output cannot drift

- `run.rs`, the toolkit and helm are byte-identical to `$B`, and plugin.rs gains one re-export (WIRE0).
- pin-gitlab-ci's `Plugin` impl (lib.rs) gains only two `pub mod` lines.
- `discover.rs` gains only a visibility change (DISC0).
- scan and tree are untouched (SCAN0).

DRIFT still runs at every pin-core task, at both Joins and at T26.

#### D.3 Carry-overs

For the T28 §14.1 entry:
- **V1c**: D294's extension list, plus the `Computed` built from `ProjectEnv` (the named hooks (a)–(e) and the owned `Computed::get`, M1).
- **V1d**:
  - the FS `ProjectFiles` (stable `&ProjectFile` from `&self`, for example `std::cell::OnceCell` per listed repository path; `glob` = an ignore-aware listing filtered by `include_glob`; symlinks leaving the root refused), with its contract tests mirroring `MemFiles`' tests;
  - `Plugin::project` and `DynPlugin`;
  - claiming (P-claim gives the invariant), occurrences (§6.7), rows;
  - the decision whether to skip pipelines without run files;
  - no deduplication of uses by `(at, context)`: one site can have different values in two pipelines (N);
  - a walked file that no evaluated pipeline merges (budget cut-off) has no uses, so its `$` targets are unclaimed (L7, D308);
  - a Child root's uses that read a name its trigger forwards are skipped (VD19, row 44); the Child queue entry carries the forwarding parent's names (M4).
- **V1e-1**: `ProjectFile.external` and `ProjectFiles::external`; following `project`/`component` replaces D301; the VD54 budget for followed files.
- **V2**: helm readers must mask templates before `yaml::tree` (V1a carry-over, unchanged).

### E. Scenario coverage

| # | Scenario / property | Check (task) | Planted violation → red |
|---|---|---|---|
| row 1 | top-level definition, job use | `row01_top_level_definition_job_use` (T23) | tail at the use site instead of the definition → red |
| row 2 | already pinned in a variable | `row02_already_pinned_variable` (T23) | lexer stops at `@` → red |
| row 3 | job shadows top-level | `row03_job_shadows_top_level` (T23); `job_overrides_global` (T18) | global wins (V §10 plant) → both red |
| row 4 | definition in an include, use in root, and the reverse | `row04_definition_in_local_include` (T23) | drop include merge → red |
| row 5 | later include and root win | `row05_later_include_and_root_win` (T23); `nested_first_then_later_wins_then_root`, `include_order_permutations` (T13) | root merged first (V §10 plant) → red |
| row 6 | `extends` chain | `row06_extends_chain` (T23); `extends_bases_in_order_job_wins` (T15) | bases win over the job → red |
| row 7 | `variables: null` | `row07_variables_null_drops_base` (T23); `deep_merge_null_replaces_map` (T8) | null keeps base vars → red |
| row 8 | `!reference` variable | `row08_reference_variable` (T23); `reference_after_extends` (T16); `row08_reference_after_extends` (T27: the target exists only after `extends`) | resolve before extends → red |
| row 9 | anchor, merge key | `row09_anchor_merge_key` (T23); `merge_key_positional` (T7) | YAML-spec precedence → red |
| row 10 | `default: image` | `row10_default_image` (T23); `default_not_over_job_or_extends_key` (T17) | drop `apply_default` / overwrite job key → red |
| row 11 | chain, tail at TAG | `row11_chain_tail` (T23); `compose_chain_tail` (T19) | `via` dropped or no recursion → red |
| row 12 | use-site literal tail | `row12_use_site_literal` (T23) | literal parts dropped → red |
| row 20 | cycle | `row20_cycle` (T23); `cycle_two`, `cycle_deep_path` (T20) | reversed path → red |
| row 26 | `inherit:variables` | `row26_inherit_variables` (T23); `inherit_variables_false_and_list` (T18) | list ignored → red |
| row 27 | job `variables: {}` | `row27_empty_job_variables` (T23); `empty_job_variables_fails_scope` (T18) | not flagged → red |
| row 28 | unknown `extends` / cycle / not a mapping / > 11 | `row28_extends_errors` (T23); `extends_eleven_levels_ok_twelve_not` (T15) | `> 11` ancestors → red |
| row 29 | unknown `!reference` | `row29_unknown_reference` (T23); `reference_not_found_and_null` (T16) | a miss as `Opaque` (no reason) → red |
| row 40 | include path with a variable | `row40_include_path_variable` (T24); `local_targets_computed` (T12) | unknown name expands to `""` → red |
| row 41 | unfollowable local include | `row41_unfollowable_include` (T24); `missing_and_unparseable_and_external_recorded`, `cycle_is_unfollowable` (T13) | broken not gating (`finish` without gate 1) → red |
| row 42 | conditional include | `row42_conditional_include_frozen` (T24); `conditional_is_transitive` (T13) | not transitive → red |
| row 46 | orphan, defined there | `row46_orphan_defined` (T24) | orphans not rooted → red |
| row 47 | orphan, undefined | `row47_orphan_undefined` (T24) | row 15 text → red |
| VD3/VD4 | roots: main unwalked, orphans, cycle lowest, children | `roots_order_and_kinds`, `child_pipeline_is_root` (T24); T14 unit tests | highest path → red |
| VD12 | own scope | `hidden_template_own_scope`, `shadowed_include_site_own_scope` (T25) | no own-scope uses → red |
| VD51 / D301 | external includes | `external_include_not_followed` (T24) | externals ignored → red |
| P-claim | ∀ fixture f, ∀ `PinTarget::Image` t ∈ discover(f) with `'$' ∈ t.value`: ∃ u ∈ uses: (u.at.file, u.at.line, u.at.span.start) = (f, t.line, t.start) | `claim_covers_every_dollar_target` (T25; T27 adds an inline input with a hidden key that no job extends) | skip hidden keys → red |
| P-site | ∀ u ∈ uses with `Ok(c)`, ∀ `Part::Literal { at, range, text }` in c with `at.verbatim = Some(v)`: `src(at.file)[v][range] = text` | `literal_leaves_are_verbatim` (T25) | `Site::new` keeps quotes → red (also `site_new_quoted`, T2) |
| P-order | ∀ permutation π of [a, b, c] each defining X: binding(X).file = last(π) | `include_order_permutations` (T13) | first wins → red |
| P-glob | `include_glob` ≡ [G2] on the doc examples | `glob_star_stays_in_dir`, `glob_double_star` (T3) | `*` crosses `/` → red |
| P-lossless | ∀ changed corpus file: apply(visible(before), diff) = visible(now); ∀ (mode, format): apply(v0, v1_diff) = v1 | self-checks in drift.rs (T1); `line_diff_roundtrip` | off-by-one in `apply_diff` → red |
| P-check | ∀ format, verbosity: record(check) = record(dry-run) | `drift_over_composite_corpus` (T1) | append to check stdout → red |
| P-zero | output of `$B` ≡ BASE (compact harness) and V1b changes no binary path | DRIFT (T1 R7, every pin-core task, Joins, T26); WIRE0, SNAP0 | edit a `__v0` snapshot line → DRIFT red |
| P-parity | both parity tests keep name and count | T5 before/after | `min_ok + 1` → red |
| P-share | aliased subtrees stay `Rc`-shared through `!reference` resolution | `alias_shares_rc` (T7), `reference_memo_keeps_sharing` (T16) | no memo → red |
| M2 | the memo keeps the hops | `extends_nesting_order_independent` (T15), `reference_nesting_order_independent` (T16), `reference_memo_hit_rechecks_depth`, row28 bases-first (T23) | no `hops` in the memo → red (references; the `extends` part is an equivalent mutant, see below) |
| M3 | glob drops its includer | `glob_skips_its_includer`, `explicit_self_include_is_cycle` (T12) | no drop → red |
| M4 | forwarded names | `child_pipeline_is_root` (T24; the fixture reads no forwarded name) | VD19 precedence is V1d's test (D.3) |
| M5 | trigger jobs | `trigger_job_takes_no_default` (T17), `trigger_job_has_no_uses` (T22) | apply to triggers → red |
| M6 | expansion budget | `compose_budget` (T20) | no budget → the 16-level case composes (red, no hang) |
| M7 | `render` texts | `render_every_cause` (T12) | a text changed → red |
| L1 | header | `header_spec_with_siblings`, `spec_only_single_doc_no_header`, `header_then_two_docs_reads_last` (T10) | doc 0 always → red |
| L2 | `%NAME%` in includes | `local_targets_percent_name` (T12) | `lex(path, false)` → red |
| L3 | null image | `default_null_image_takes_default` (T17) | null as set → red |
| L4 | `!reference` form | `reference_tag_forms` (T8) | no form check → red |
| L5 | global `variables` | `global_variables_broken_fails_every_scope` (T18) | Broken ignored → red |
| L9 | Child before Orphan | `child_of_orphan_is_child` (T24) | no pre-pass → red |
| §8 | VD3 pipeline case | `vd3_main_not_run` (T24) | main not rooted → red |
| L12 | pin-gitlab-ci lib.rs | LIB0 (Invariants) | an extra `pub mod` → red |

- [x] every planted violation above seen red (T26 re-plants all of them). Note (T27): T26 saw 49 of 55 runs red. row01 and row02 went red through their alternative plants (T26). row08 and P-claim went red after T27 added `row08_reference_after_extends` and the hidden-key input of `claim_covers_every_dollar_target`; M2's reference part went red through `reference_memo_hit_rechecks_depth`, which T26's check did not name. M2's `extends` part (hops 0 in the `extends` memo) is an equivalent mutant: `hops` are computed fresh before the memo is read, so the caller's own check (`ancestors + hops(caller) > 11`, with `hops(caller) > hops(base)`) fails before a deeper memo hit could; a base with hops above the limit is never memoised. M4 has no plant (VD19 is V1d's). Log: `acceptance.md` §4.

### F. Snippets

#### F.1 `Site::new` (origin.rs)

```rust
impl Site {
    /// The site of one scalar token (`span`, quotes included). `verbatim` = the bytes
    /// inside the quotes when they equal `value` and the token is one non-empty line.
    pub fn new(file: FileId, text: &str, line: usize, span: Range<usize>, value: &str, comment_ok: bool) -> Site {
        let tok = &text[span.clone()];
        let quoted = tok.len() >= 2 && (tok.starts_with('"') && tok.ends_with('"') || tok.starts_with('\'') && tok.ends_with('\''));
        let inner = if quoted { span.start + 1..span.end - 1 } else { span.clone() };
        let verbatim = (!tok.is_empty() && !tok.contains(['\n', '\r']) && &text[inner.clone()] == value).then_some(inner);
        Site { file, line, span, verbatim, comment_ok }
    }
}
```

#### F.2 `files.rs`

```rust
pub struct ProjectFile { pub id: FileId, pub rel: String, pub display: String, pub in_run: bool, pub text: Result<Arc<str>, String> }

/// The run's files plus on-demand reads of other repository files (V §5.3).
pub trait ProjectFiles {
    fn run_files(&self) -> &[ProjectFile];
    /// A repository file by `rel` (`/`-joined, relative to the git root). `None` = no such file or
    /// refused (`..`, absolute; an FS implementation also refuses symlinks leaving the root).
    fn get(&self, rel: &str) -> Option<&ProjectFile>;
    /// Sorted rels of the non-ignored repository files matching `include_glob(pattern)`;
    /// a pattern `include_glob` refuses matches nothing (T27 M1).
    fn glob(&self, pattern: &str) -> Vec<String>;
}

pub fn include_glob(pattern: &str) -> Option<Regex> {
    let s = regex::escape(pattern).replace(r"\*\*/", "(?:.*/)?").replace(r"\*\*", ".*").replace(r"\*", "[^/]*");
    Regex::new(&format!("^{s}$")).ok() // T27 M1: past the regex size limit → None, no panic
}

#[cfg(any(test, feature = "test-support"))]
pub struct MemFiles { files: Vec<ProjectFile>, run: Vec<ProjectFile>, ignored: BTreeSet<String> }
// new(); run(rel, text); repo(rel, text); ignored(rel, text); unreadable(rel, msg); rel(id) -> Option<&str>
// ids in insertion order; run files are also kept in `run` (run_files); display = rel
```

#### F.3 `pipeline/value.rs`

```rust
#[derive(Clone, Debug)]
pub(crate) enum Value { Scalar(Rc<Scalar>), Map(Rc<Map>), Seq(Rc<Vec<Value>>), Reference(Rc<Vec<String>>), Broken(Rc<Skip>), Opaque }
#[derive(Debug)]
pub(crate) struct Scalar { pub site: Site, pub value: String, pub style: Style, pub null: bool, pub top: Option<String>, pub doc: usize }
#[derive(Clone, Debug, Default)]
pub(crate) struct Map { entries: Vec<(String, Value)> }
impl Map { get, insert /* overwrite in place or append */, remove, iter, is_empty }
impl Value { as_map(&self) -> Option<&Map>; as_scalar(&self) -> Option<&Rc<Scalar>> /* non-null */; dig(&self, path: &[String]) -> Option<&Value> }
pub(crate) enum Inherit { All, Nothing, Only(BTreeSet<String>) }

// build(tree, doc, memo):
//   Scalar(s)                    → Value::Scalar(scalar(file, text, s, comment_ok(s.line)))
//   Map{entries}                 → fold: is_merge ? merge_into(&mut m, build(v)) : m.insert(key.text?, build(v))
//   Seq{items}                   → Seq(items.map(build))
//   Alias{anchor}                → memo[anchor] or build(doc.anchored(anchor)) (in-progress → Opaque)
//   Tagged{tag: "!reference", args} → Reference(args.value)
//   Tagged{..}                   → Opaque
// merge_into(m, v): Map(x) → ∀(k, w) ∈ x: m.insert(k, w)
//                   Seq(xs) → h = Map::default(); ∀ x ∈ xs.rev() if Map: ∀(k, w): h.insert; ∀(k, w) ∈ h: m.insert
//                   other   → m.insert("<<", v)
// deep_merge(a, b) = match (a, b) { (Map(x), Map(y)) => Map(x ⊕ y), _ => b.clone() }
//   x ⊕ y: x's entries; ∀(k, w) ∈ y: k ∈ x ? x[k] = deep_merge(x[k], w) : append(k, w)
```

#### F.4 `pipeline/include.rs`, `load.rs`

```rust
pub(crate) enum IncTarget { Local(String), External(String), Invalid }
pub(crate) struct Include { pub target: IncTarget, pub conditional: bool, pub written: String }
pub(crate) enum Cause { NotFound, Read(String), Parse(String), Empty, NotMapping, Outside, Var(String), Unknown(Skip), Unsupported(String), Cycle, Budget, NoMatch, Invalid, External }
pub(crate) struct Unfollowable { pub label: String, pub cause: Cause }

// render(u, merged_vars) -> Skip (class Follow):
//   External → "include {label} is not followed in this version"
//   else     → "include {label} cannot be followed ({msg})" with msg:
//     NotFound "not found" | Read(m) m | Parse(m) m | Empty "empty file" | NotMapping "not a mapping"
//     Outside "outside the repository" | Unknown(s) s.text | Unsupported(t) "unsupported expansion {t}"
//     Cycle "include cycle" | Budget "more than 150 includes" | NoMatch "no file matches"
//     Invalid "not a valid include entry"
//     Var(x) → x ∈ merged_vars ? "${x} in include: (CI-file variables do not apply here; GitLab reads it as empty)"
//                              : "${x} in include: (a settings or trigger variable)"

pub(crate) struct FileModel { pub id: FileId, pub rel: String, pub display: String, pub in_run: bool, pub text: Arc<str>, pub docs: Vec<Doc>, pub config_index: Option<usize>, pub config: Option<Value> }
pub(crate) enum LoadError { NotFound, Read(String), Parse(String) }   // → Cause::{NotFound, Read, Parse}
```

#### F.5 `pipeline/merge.rs`

```rust
pub(crate) struct Pipeline { pub config: Map, pub files: Vec<FileId>, pub broken: Vec<Unfollowable>, pub conditional: BTreeSet<FileId> }

// expand(m, cond) -> Map:
//   own = m.config as Map (or empty); acc = {}; stack.push(m.id)
//   for inc in includes(own):
//     External(l) → broken(l, External); Invalid → broken(written, Invalid)
//     Local(p) → match local_targets(p, files, computed):
//       Err(c) → broken(p, c)
//       Ok(rels) → for rel: if exhausted → stop; count += 1; if count > 150 { broken(rel, Budget); exhausted = true; stop }
//         load(rel): Err(e) → broken(label, e); Ok(s) if s.id ∈ stack → broken(label, Cycle)
//         s.config None → Empty; not Map → NotMapping
//         else c = cond || inc.conditional; if c { conditional ∪= {s.id} }; files.push_unique(s.id)
//              acc = deep_merge(acc, expand(s, c))
//   stack.pop(); own.remove("include"); return deep_merge(acc, own)
// label = p, or rel when p contains '*'
```

#### F.6 `vars.rs`

```rust
pub(crate) enum Tok { Lit(Range<usize>), Var { name: Range<usize>, all: Range<usize> }, Unsupported(Range<usize>) }
#[derive(Clone, Debug, Default)]
pub struct Computed(BTreeMap<String, Result<String, Skip>>);   // new, with(name, v) -> Self, get(name)
pub(crate) enum Binding { Def(DefId), Unreadable(Skip) }
#[derive(Default)]
pub(crate) struct Defs { list: Vec<Definition>, values: Vec<Rc<Scalar>>, index: HashMap<(FileId, usize, String), DefId> }
pub(crate) struct Scope { pub vars: BTreeMap<String, Binding>, pub failed: Option<Skip> }
pub struct Env<'a> { pub computed: &'a Computed, pub orphan: Option<&'a str> }

// compose(at, scope, defs, env):
//   st = { read: BTreeSet<DefId>, first: Option<Skip>, stack: Vec<String> }
//   parts = expand(at, percent = false, &mut st)
//   st.first.map_or(Ok(Composed { parts }), |r| Err(Failed { reason: r, defs: st.read, as_seen: None }))
// expand(s, percent, st) -> Vec<Part>: for tok in lex(&s.value, percent):
//   Lit(r)          → Part::Literal { at: s.site.clone(), range: r.clone(), text: s.value[r].into() }
//   Unsupported(r)  → fail(unsupported_text(&s.value[r])) (M1a)
//   Var{name}       → if let Some(i) = st.stack.iter().position(|n| n == name) {
//                        fail(Policy, "variable cycle: " + (stack[i..] + [name]).map("${}").join(" -> ")); continue }
//                     match scope.vars.get(name) {
//                       Some(Def(id)) → st.read.insert(id); stack.push(name); inner = expand(defs.value(id), true, st); stack.pop();
//                                       Part::Var { def: id, parts: inner }
//                       Some(Unreadable(k)) → fail(k)
//                       None → match env.computed.get(name) { Some(Ok(v)) → Part::Computed { name, value: v },
//                                                            Some(Err(k)) → fail(k), None → fail(undefined(name, env.orphan)) } }
//   fail(k): st.first.get_or_insert(k)  (composition continues: VD37)
// finish(v, gates) = match gates.into_iter().flatten().next() { None → v,
//   Some(g) → Err(Failed { reason: g.clone(), defs: v.map_or_else(|f| f.defs, |c| c.defs()), as_seen: None }) }
```

#### F.7 `pipeline/structure.rs`, `roots.rs`

```rust
pub(crate) const KEYWORDS: [&str; 11] = ["default", "include", "stages", "variables", "workflow", "image", "services", "cache", "before_script", "after_script", "spec"];
pub(crate) struct Extended { pub config: Map, pub errors: Vec<(String, Skip)> }

// extend(key, ancestors) -> Result<Value, Skip>   ([G4])
//   v = config[key]; bases = v.extends (string | list) else return Ok(v)
//   ∃ b ∉ config → "extends: {b} is not defined"; ∃ config[b] not Map → "extends: {b} is not a mapping"
//   ancestors.len() + hops(key) > 11 → "extends: nesting too deep (more than 11 levels)"
//   key ∈ ancestors → "extends: circular dependency ({ancestors[i..] + key joined ' -> '})"
//   merged = fold(bases, {}, |m, b| deep_merge(m, extend(b, ancestors + [key])?)); Ok(deep_merge(merged, v))
// resolve_refs: walk with memo HashMap<*const (), (Value, hops)> (M2), chain: Vec<Vec<String>>; returns Map; `first_broken(&Map) -> Option<Skip>` (M3, D315) walks that output in preorder, before `apply_default`; Reference(p):
//   invalid → Broken("!reference: {p} is not valid"); p ∈ chain → Broken("… is part of a circular chain")
//   chain.len() == 10 → Broken("… nests more than 10 levels")
//   ext.dig(p) ∈ {None, null scalar} → Broken("!reference: {p} not found"); else resolve(target, chain + [p])

// primary_roots(walked, main, g):
//   indeg[f] = |{(s, f) ∈ g}|; roots = [main→Main] ++ sorted({w ∈ walked : indeg[w] = 0} \ {main}) → Orphan
//   reached = closure(roots, g); while ∃ w ∈ walked \ reached: r = min; roots += (r, Cycle); reached ∪= closure([r], g)
```

#### F.8 `pipeline/mod.rs`, `uses.rs`

```rust
#[derive(Clone, Debug, Default)] pub struct Inputs { pub computed: Computed }
#[derive(Clone, Debug, PartialEq, Eq)] pub enum Target { Image }
#[derive(Debug, Default)] pub struct Evaluated { pub roots: Vec<Root>, pub project: Project<Target> }

// evaluate(files, inputs):
// 1  loader; defs; walked = run_files rels; main = get(".gitlab-ci.yml").map(..)
// 2  g = edges(..); primary = VecDeque(primary_roots(..)); children = VecDeque::new(); seen = {}
// 3  while let Some((rel, kind)) = children.pop_front().or_else(|| primary.pop_front()):
//      skip if seen; root = loader.load(rel) else continue; out.roots.push(Root { .. })
// 4    p = merge_pipeline(..); pre = p.config; ext = extend_all(&pre); cfg = resolve_refs(&ext.config); ref_err = first_broken(&cfg) (M3); pipeline_error = ext.errors.first().map(|e| e.1.clone()).or(ref_err) (D315); apply_default(&mut cfg)
//      children.extend(children(&cfg).filter_map(normalize).map(|r| (r, Child)))
// 5    broken = p.broken.first().map(|u| render(u, cfg.variables)); frozen = |s, x| p.conditional ∋ s.site.file → Skip(Frozen, ..)
//      global = global_bindings(&cfg, &mut defs, &frozen); env = Env { computed, orphan: (kind == Orphan).then(root.display) }
// 6    for (name, job) in jobs(&cfg): scope = job_scope(name, pre.get(name).as_map(), job, &global, ..)
//        for (kind, s) in job_targets(job): push Use { kind, at: s.site.clone(), context: "job {name}",
//          value: finish(compose(&s, &scope, &defs, &env), [broken, pipeline_error, scope.failed]), explicit: false, target: Target::Image }
// 7    (T25) covered = {(u.at.file, u.at.span.start)} of step 6; ∀ f ∈ p.files, ∀ (kind, s) ∈ file_targets(f) ∖ covered:
//        s.doc == f.config_index → scope of s.top (job-like key of cfg → job_scope (its uses gated by pipeline_error, D315); else global), context = written scope (D309)
//        else → Err(document {s.doc + 1} of {f.display} is not read by GitLab), context "document {s.doc + 1}"
// 8  out.project.defs = defs.into_list()
```

#### F.9 Myers line diff (drift.rs, test code)

```rust
fn line_diff(a: &str, b: &str) -> String {
    let (a, b): (Vec<&str>, Vec<&str>) = (a.split('\n').collect(), b.split('\n').collect());
    let (n, m) = (a.len() as isize, b.len() as isize);
    let off = n + m;
    let mut v = vec![0isize; 2 * off as usize + 2];
    let mut trace = Vec::new();
    'search: for d in 0..=off {
        trace.push(v.clone());
        for k in (-d..=d).step_by(2) {
            let i = (k + off) as usize;
            let mut x = if k == -d || (k != d && v[i - 1] < v[i + 1]) { v[i + 1] } else { v[i - 1] + 1 };
            let mut y = x - k;
            while x < n && y < m && a[x as usize] == b[y as usize] { x += 1; y += 1; }
            v[i] = x;
            if x >= n && y >= m { break 'search; }
        }
    }
    let (mut x, mut y, mut ops) = (n, m, Vec::new());
    for (d, v) in trace.iter().enumerate().rev() {
        let (d, k) = (d as isize, x - y);
        let i = (k + off) as usize;
        let pk = if k == -d || (k != d && v[i - 1] < v[i + 1]) { k + 1 } else { k - 1 };
        let px = v[(pk + off) as usize];
        let py = px - pk;
        while x > px && y > py { x -= 1; y -= 1; }
        if d > 0 { if x == px { y -= 1; ops.push(format!("+{}:{}", y + 1, sp(b[y as usize]))); } else { x -= 1; ops.push(format!("-{}:{}", x + 1, sp(a[x as usize]))); } }
    }
    ops.reverse();
    ops.iter().map(|o| format!("{o}\n")).collect()
}
// sp(l) = if l.is_empty() { "" } else { " " + l }
// apply_diff(a, d): out = []; ai = 0; for op in d.lines(): (sign, n, text) = parse;
//   '-': copy a[ai..n-1] to out; ai = n      '+': copy a lines until out.len() == n-1; push text
//   finally copy a[ai..]; out.join("\n")
```

The implementer adjusts the backtrack until `line_diff_roundtrip` and both self-checks pass. Correctness is defined by `apply_diff`, not by minimality.

#### F.10 Test helpers (tests/pipeline.rs)

```rust
fn render(files: &MemFiles, e: &Evaluated) -> Vec<String> // per use, in Project order:
//   "{rel(at)}:{at.line+1} {context} {kind}: ok {c.text()} @ {tail}"   tail = "{rel}:{line+1}" of Leaf::Literal.at | "computed {name}"
//   "{rel(at)}:{at.line+1} {context} {kind}: skip ({class.as_str()}) {reason.text}"
fn frozen(files: &MemFiles, e: &Evaluated) -> Vec<String> // "{name} {rel}:{line+1} ({class}) {text}" per frozen def
fn eval(files: &MemFiles) -> Evaluated { evaluate(files, &Inputs::default()) }
```

### G. Test data

#### G.1 Drift corpus

Unchanged from V1a §G.1 (D280): p1/p2 with gitlab-ci and helm files interleaved, a parse-error file, an invalid-UTF-8 file, a hard link, and the `clean` variant.

#### G.2 Row cases (inline `MemFiles`; `.gitlab-ci.yml` is `run` unless noted; expected = `render`)

Lines are 1-based, and `R15(X)` = `$X is not defined in the CI files (a settings, group, instance or run-time variable)`.

- **row01**: `variables:\n  GO_IMAGE: golang:1.22\nbuild:\n  image: $GO_IMAGE\n` → `.gitlab-ci.yml:4 job build image: ok golang:1.22 @ .gitlab-ci.yml:2`.
- **row02**: `variables:\n  E2E_IMAGE: "reg.example.com/e2e:1.0@sha256:{a×64}"\ne2e:\n  image: ${E2E_IMAGE}\n` → `.gitlab-ci.yml:4 job e2e image: ok reg.example.com/e2e:1.0@sha256:{a×64} @ .gitlab-ci.yml:2`.
- **row03**: `variables:\n  TAG: "1"\na:\n  image: app:$TAG\nb:\n  variables:\n    TAG: "2"\n  image: app:$TAG\n` → `.gitlab-ci.yml:4 job a image: ok app:1 @ .gitlab-ci.yml:2`, `.gitlab-ci.yml:8 job b image: ok app:2 @ .gitlab-ci.yml:7`.
- **row04**:
  - (a) `.gitlab-ci.yml` = `include: .gitlab/ci/vars.yml\nbuild:\n  image: $IMG\n`, run `.gitlab/ci/vars.yml` = `variables:\n  IMG: alpine:3.20\n` → `.gitlab-ci.yml:3 job build image: ok alpine:3.20 @ .gitlab/ci/vars.yml:2`.
  - (b) `.gitlab-ci.yml` = `include:\n  - local: /.gitlab/ci/jobs.yml\nvariables:\n  IMG: alpine:3.20\n`, run `.gitlab/ci/jobs.yml` = `build:\n  image: $IMG\n` → `.gitlab/ci/jobs.yml:2 job build image: ok alpine:3.20 @ .gitlab-ci.yml:4`.
- **row05**: repo `a.yml` = `variables:\n  X: a:1\n`, repo `b.yml` = `variables:\n  X: b:1\n`.
  - (a) `include: [a.yml, b.yml]\nj:\n  image: $X\n` → `.gitlab-ci.yml:3 job j image: ok b:1 @ b.yml:2`.
  - (b) the same plus `variables:\n  X: root:1\n` → `… ok root:1 @ .gitlab-ci.yml:5`.
- **row06**: `.base:\n  variables:\n    IMG: alpine:3\nbuild:\n  extends: .base\n  image: $IMG\n` → `.gitlab-ci.yml:6 job build image: ok alpine:3 @ .gitlab-ci.yml:3`.
- **row07**:
  - (a) `variables:\n  IMG: global:1\n.base:\n  variables:\n    IMG: base:1\nbuild:\n  extends: .base\n  variables: null\n  image: $IMG\n` → `.gitlab-ci.yml:9 job build image: ok global:1 @ .gitlab-ci.yml:2`.
  - (b) without the first two lines → `.gitlab-ci.yml:7 job build image: skip (unknown-value) R15(IMG)`.
- **row08**: `.vars:\n  variables:\n    IMG: alpine:3\nbuild:\n  variables:\n    IMG: !reference [.vars, variables, IMG]\n  image: $IMG\n` → `.gitlab-ci.yml:7 job build image: ok alpine:3 @ .gitlab-ci.yml:3`.
- **row09**: `.defaults: &d\n  variables:\n    IMG: alpine:3\nbuild:\n  <<: *d\n  image: $IMG\n` → `.gitlab-ci.yml:6 job build image: ok alpine:3 @ .gitlab-ci.yml:3`.
- **row10**: `default:\n  image: $IMG\nvariables:\n  IMG: base:1\na:\n  script: [x]\nb:\n  variables:\n    IMG: other:2\n  script: [x]\nc:\n  image: own:1\n  script: [x]\nd:\n  inherit:\n    default: false\n  script: [x]\n` → `.gitlab-ci.yml:2 job a image: ok base:1 @ .gitlab-ci.yml:4`, `.gitlab-ci.yml:2 job b image: ok other:2 @ .gitlab-ci.yml:9`.
- **row11**: `variables:\n  REG: reg.example.com\n  TAG: "1.2"\n  IMG: "$REG/app:$TAG"\nbuild:\n  image: $IMG\n` → `.gitlab-ci.yml:6 job build image: ok reg.example.com/app:1.2 @ .gitlab-ci.yml:3`.
- **row12**: `variables:\n  REG: reg.example.com\nbuild:\n  image: $REG/app:1.2\n` → `.gitlab-ci.yml:4 job build image: ok reg.example.com/app:1.2 @ .gitlab-ci.yml:4`.
- **row20**: `variables:\n  A: $B\n  B: $A\nbuild:\n  image: $A\n` → `.gitlab-ci.yml:5 job build image: skip (policy) variable cycle: $A -> $B -> $A` (N6).
- **row26**: `variables:\n  IMG: g:1\na:\n  inherit:\n    variables: false\n  image: $IMG\nb:\n  inherit:\n    variables: [TAG]\n  image: $IMG\nc:\n  inherit:\n    variables: [IMG]\n  image: $IMG\n` → `…:6 job a image: skip (unknown-value) R15(IMG)`, `…:10 job b image: skip (unknown-value) R15(IMG)`, `.gitlab-ci.yml:14 job c image: ok g:1 @ .gitlab-ci.yml:2`.
- **row27**: `variables:\n  IMG: g:1\nbuild:\n  variables: {}\n  image: $IMG\n` → `.gitlab-ci.yml:5 job build image: skip (unknown-value) job build has variables: {} (GitLab's docs and source disagree)`.
- **row28** (one error per fixture; every use of the pipeline gets that error, D315, the first error in top-level key order): (a) `variables:\n  X: x:1\nj1:\n  extends: .nope\n  image: $X\n` → `.gitlab-ci.yml:5 job j1 image: skip (policy) extends: .nope is not defined`. (b) `variables:\n  X: x:1\n.a:\n  extends: .b\n.b:\n  extends: .a\nj2:\n  extends: .a\n  image: $X\n` → `.gitlab-ci.yml:9 job j2 image: skip (policy) extends: circular dependency (.a -> .b -> .a)`. (c) `variables:\n  X: x:1\n.s: plain\nj3:\n  extends: .s\n  image: $X\n` → `.gitlab-ci.yml:6 job j3 image: skip (policy) extends: .s is not a mapping`. (d) M2, bases-first: `variables:\n  X: x:1\n` then `.l12: {variables: {Y: y:1}}`, then `.l11` … `.l1` (each `extends` the next), then `j: {extends: .l1, image: $X}`, in that order, 12 hops → `skip (policy) extends: nesting too deep (more than 11 levels)` for `j`; the same chain with `.l11` as the leaf (11 hops) → `ok x:1`. (e) whole pipeline (D315): `variables:\n  X: x:1\n.bad:\n  extends: .none\nbuild:\n  image: $X\n` → `.gitlab-ci.yml:6 job build image: skip (policy) extends: .none is not defined`.
- **row29**: `variables:\n  X: x:1\nbuild:\n  variables:\n    IMG: !reference [.nope, variables, IMG]\n  image: $IMG\nother:\n  image: $X\n` → `.gitlab-ci.yml:6 job build image: skip (policy) !reference: [.nope, variables, IMG] not found`, and `.gitlab-ci.yml:8 job other image:` the same skip (D315: the first error gates every use of the pipeline).
- **row40**: `include:\n  - local: $CI_PROJECT_NAME.yml\nbuild:\n  image: $X\n`, repo `proj.yml` = `variables:\n  X: x:1\n`.
  - With `Computed::new().with("CI_PROJECT_NAME", Ok("proj"))` → `.gitlab-ci.yml:4 job build image: ok x:1 @ proj.yml:2`.
  - Without it → `… skip (follow) include $CI_PROJECT_NAME.yml cannot be followed ($CI_PROJECT_NAME in include: (a settings or trigger variable))`.
  - With a root `variables:\n  CI_PROJECT_NAME: proj\n` → `… ($CI_PROJECT_NAME in include: (CI-file variables do not apply here; GitLab reads it as empty))`.
- **row41**: `include: missing.yml\nvariables:\n  X: a:1\nbuild:\n  image: $X\n` → `.gitlab-ci.yml:5 job build image: skip (follow) include missing.yml cannot be followed (not found)`. Variants:
  - `include: ../x.yml` → `(outside the repository)`;
  - repo `bad.yml` = `a: [` → a reason starting `include bad.yml cannot be followed (`;
  - `include: a.yml` with repo `a.yml` = `include: .gitlab-ci.yml\n` → `include .gitlab-ci.yml cannot be followed (include cycle)`.
- **row42**: `include:\n  - local: c.yml\n    rules:\n      - if: $CI_COMMIT_BRANCH == "main"\nbuild:\n  image: $X\n`, repo `c.yml` = `variables:\n  X: a:1\n` → uses `.gitlab-ci.yml:6 job build image: ok a:1 @ c.yml:2`; frozen `X c.yml:2 (frozen) $X is defined in a conditionally included file (c.yml)`. Nested variant: `c.yml` = `include: d.yml\n`, `d.yml` defines X → frozen at `d.yml:2` with `(d.yml)`.
- **row46**: `.gitlab-ci.yml` = `build:\n  script: [x]\n`, run `templates/t.yml` = `variables:\n  IMG: alpine:3\nlint:\n  image: $IMG\n` → roots `[(.gitlab-ci.yml, Main), (templates/t.yml, Orphan)]`; `templates/t.yml:4 job lint image: ok alpine:3 @ templates/t.yml:2`.
- **row47**: run `templates/u.yml` = `lint:\n  image: $NOPE\n` (no `.gitlab-ci.yml`) → `templates/u.yml:2 job lint image: skip (unknown-value) $NOPE is not defined in templates/u.yml or its includes (no file in this repository includes templates/u.yml)`.
- **external_include_not_followed**: `include:\n  - template: Auto-DevOps.gitlab-ci.yml\nvariables:\n  X: a:1\nbuild:\n  image: $X\n` → `… skip (follow) include template:Auto-DevOps.gitlab-ci.yml is not followed in this version`; the `- component: gitlab.com/g/p/c@1.0` variant → `include gitlab.com/g/p/c@1.0 is not followed in this version`.
- **child_pipeline_is_root** (M4: the parent defines no name the child reads, since a forwarded `IMG` would win by VD19): `variables:\n  OTHER: x:1\ntrigger-child:\n  trigger:\n    include: child.yml\n`, run `child.yml` = `variables:\n  IMG: child:1\nbuild:\n  image: $IMG\n` → roots `[(.gitlab-ci.yml, Main), (child.yml, Child)]`; `child.yml:4 job build image: ok child:1 @ child.yml:2`.
- **roots_order_and_kinds**: run `.gitlab-ci.yml` (no includes), run `b.yml`, run `a.yml`, run `c.yml` = `include: d.yml`, run `d.yml` = `include: c.yml` → `[Main .gitlab-ci.yml, Orphan a.yml, Orphan b.yml, Cycle c.yml]`.
- **hidden_template_own_scope** (T25): `variables:\n  IMG: g:1\n.tpl:\n  image: $IMG\n.own:\n  variables:\n    IMG: own:1\n  image: $IMG\n` → `.gitlab-ci.yml:4 hidden job .tpl image: ok g:1 @ .gitlab-ci.yml:2`, `.gitlab-ci.yml:8 hidden job .own image: ok own:1 @ .gitlab-ci.yml:7`.
- **shadowed_include_site_own_scope** (T25): `include: a.yml\nvariables:\n  IMG: g:1\nbuild:\n  image: other:1\n`, run `a.yml` = `build:\n  image: $IMG\n` → `a.yml:2 job build image: ok g:1 @ .gitlab-ci.yml:3`.
- **other_document_not_read** (T25): `build:\n  script: [x]\n---\nother:\n  image: $IMG\n` → `.gitlab-ci.yml:5 document 2 image: skip (policy) document 2 of .gitlab-ci.yml is not read by GitLab`.

T25 re-runs every earlier row test unchanged: none of their fixtures has an uncovered `$` target, so own-scope uses add no lines.

### H. Type checking and testing strategy

- **Typechecker first.** Every task starts with its stubbed signatures (§F), so the RED tests compile; `cargo clippy -D warnings` rejects unused code (hence D314) and lossy casts. `Project<Target>`, `Result<Composed, Failed>` and `Skip { class, text }` make a classless skip or an untyped outcome unrepresentable.
- **Unit (in-file `mod tests`)**: value, include, load, merge, roots, structure, vars, uses, `Site::new`, files. They cover GitLab semantics piece by piece with tiny inputs and need only `MemFiles`.
- **Pipeline unit (`crates/pin-gitlab-ci/tests/pipeline.rs`)**: every V1b row through `evaluate` (public API only), plus roots, externals, own scope and two corpus properties over the 21 gitlab-ci fixtures.
- **Drift (`crates/pin-toolkit/tests/drift.rs`)**: the zero-drift gate. It is not affected by V1b code (WIRE0), but it runs anyway.
- **Parity (T5)**: tree ≡ scan over both plugin corpora, unchanged.
- **Not applicable**:
  - toolkit e2e and CLI tests: no user-visible change (D295);
  - wiremock/network: the model is pure;
  - the live CI Lint oracle (V §10, opt-in, not gating): there is no merged-view output to compare until V1d. §J lists it as a manual check.

### J. Coverage gap (manual, owner-run)

- **GitLab ground truth.** The model encodes [G1]–[G7], but no automated check asks a real GitLab. The owner (or V1d's opt-in oracle) compares the merged view of 2–3 real pipelines with CI Lint's `merged_yaml`: anchors with `<<` after explicit keys, `configs/**/*.yml` with a top-level match (D300, §L L5), a duplicate include, and `extends` at 11 and 12 hops.
- **Leading `/` in a glob.** Answered by [G8]: GitLab strips leading slashes before the glob and the read, as V1b does. The manual oracle check remains for the owner's repos.
- **Residuals from the T0 review** (documented, not built): N4 merge-key edge cases (Psych treats `<<: *alias_to_seq` and a `<<` sequence with a non-map item as literal keys, V1b merges them); L4 item types of `!reference` lists (`[.a, [b]]` reads as its depth-1 scalars); non-header multi-document files (D317, not re-verified). Each differs only for files GitLab reads with a literal key or an unverified document rule.
- **The FS `ProjectFiles`** (symlinks leaving the root, `.gitignore` honouring, read failures) is V1d's and untested here (D296). `MemFiles` models its contract only.
- **Performance** on very large configs (Vec-based `Map`, O(n²) inserts) is unmeasured. The owner's real repos are small. V1d's e2e timing run covers it.

### K. Risks

- **R1 V1c rework.** The core is shaped wrongly for V1c. Mitigations: D294 lists the extension points with their final signatures; T0, T21 and T27 check them; V1c's plan must cite D294.
- **R2 T1 cannot compile at BASE.** The test helpers are unchanged since BASE (measured), and V1a.T1 recorded the same way. If it still fails, T1 stops and reports (main A4).
- **R3 GitLab semantics misread.** Merge keys, globs, the `extends` depth and the `!reference` order are each cited (§C.1) and pinned by a planted test. The [G2]/[G1] glob disagreement follows the source (§L L5). §J has the manual oracle.
- **R4 Blow-ups.** Billion-laughs aliases, diamond include graphs and deep `extends`. Mitigations: `Rc`-shared aliases (T7), a pointer memo in `resolve_refs` (T16, `reference_memo_keeps_sharing`), the 150-include budget (T13), the expansion budget (T20, D316), the `extends` and `!reference` depth limits, and per-file targets taken from written scalars (no expansion). T27 (final review H1): the three whole-tree walks of the merged model visited every path of an alias DAG (2^depth) and now memoise by `Rc` pointer: `first_broken` keeps a visited set (a first visit that found nothing finds nothing later, so GitLab's order holds), `deep_merge` memoises by the pair of map addresses (its output stays shared, also across two included files), and `resolve_refs` memoises a failing value by address and chain. Tests: `first_broken_alias_dag_is_linear`, `deep_merge_alias_dag_is_linear`, `failing_reference_in_alias_dag_is_linear` (40 levels, a test-only step budget `value::steps` that panics when a walk is not linear) and `hostile_alias_dag_is_linear` (the same shapes through `evaluate`). **Rule:** every whole-tree walk of the merged model memoises by `Rc` pointer and gets a step-budget test; V1d's §6.7 occurrence scan is the next such walk. Residual: `deep_merge` of two huge independent maps is linear in their size (acceptable); `!reference` chains that fan out over distinct paths (b references per node over 10 levels, b^10 failing chains, found in T27) are not bounded by the memos; they are mitigated by D318's resolution step cap (100 000 steps per pipeline, `reference_fan_out_is_bounded`).
- **R5 Scope creep into V1d/V1e.** The WIRE0 gate, `forbidden:` lists, T0 and T21.
- **R6 Lane conflicts.** The skeleton in T2 declares every module. Lanes own disjoint files (§B.3), and vars.rs is touched by B and F in different forks.
- **R7 `MemFiles` and the future FS implementation diverge.** The trait docs carry the contract, `include_glob` is shared, and V1d mirrors `MemFiles`' tests for the FS implementation (§D.3).

### L. Open for main

#### L.1 Recommendations

- **L1** The FS-backed `ProjectFiles` and the wiring are V1d's (D295, D296). V1d's plan must budget `RepoFiles` (§D.3). *Recommend accept.*
- **L2** (owner-approved 2026-11-26) `extends` and `!reference` errors skip the WHOLE pipeline, like VD5 for includes: D315, and V §6.2 is amended to match. Reasons (the reviewer's): GitLab rejects the whole pipeline; a job whose configuration cannot be built hides what it would read; the rule is simpler. M2's memo fix stays either way.
- **L3** An include cycle is unfollowable, because GitLab errors ([G1]). Cycle roots therefore always skip their variable uses. *Recommend accept.*
- **L4** These texts are new, not in V §6.8, and are the builder's texts under V §15: `document <n> of <f> is not read by GitLab`, `not a valid include entry`, `include cycle`, `more than 150 includes`, `no file matches`, `empty file`, `not a mapping`, `outside the repository`, the `extends:` and `!reference:` messages (D300, D304, D305, D308). V1g's README lists them. *Recommend accept.*
- **L5** For `configs/**/*.yml`, GitLab's docs and source disagree. We follow the source, which also matches top-level files ([G2]; GitLab's `repository_spec.rb` l.1689 pins `**/*.md` → `README.md`); §J has a manual oracle check. *Recommend accept.*
- **L6** The drift harness goes from 17 files to 13, and the check snapshots are replaced by an equality assertion (D311). *Recommend accept.*
- **L7** GitLab counts duplicate occurrences too (`verifier.rb`, `expandset` is an Array); it also counts external entries, does not count rules-filtered ones, and `ci_max_includes` is instance-configurable. Both differences are in the safe direction (D300). *Recommend accept.*
- **L8** Reason classes per D307 (`policy` for `extends`/`!reference`). *Recommend accept.*
- **L9** Until V1e-1, any `component:` or `project:` include skips every variable use of its pipeline (D301, VD5). This follows the spec's order, but V1d's first user-visible release would then skip most of the owner's pipelines, which use components. *Recommend: schedule V1e-1 directly after V1d, before a release that advertises variable pinning; no V1b change.*
- **L10** When both `default:` and a deprecated top-level `image`/`services` exist, `default:` wins per key (D306); GitLab rejects such a config (`InheritError`, `default.rb`), so the choice is harmless. *Recommend accept.*
- **L11** V §15.1 row 9 accepts V1c by S6, S8, S9, S13, S26, S50, S65, S67 (E2E scenarios through the binary), which V1c cannot run under D295. Choose: (a) accept V1c at pipeline-unit level and move those scenarios to V1d, or (b) V1c wires. T28's row-9 wording waits for this. *Main or owner decides.* **Decided (orchestrator, 2026-11-26): (a)**, matching D295/D290; V §15.1 row 9 updated.

#### L.2 Plan review resolution

Filled by the T0 fix commit: the "Plan review fixes (T0)" table at the top maps every finding (H1, M1–M7, L1–L12, N1–N8, the §8 gap, and the §6 L2 decision) to its edit or decision (D294 amended; D315–D317; V §6.2 amended).

### M. Suggested batches (≤ 6 tasks each)

| Batch | Tasks | Notes |
|---|---|---|
| 1 | T0 | plan review; amend before T1 |
| 2 | T1, T2 | serial on `v1b`; T1 needs the BASE worktree (a long build) |
| fork 1 | — | orchestrator: create `.worktrees/v1b-a`, `.worktrees/v1b-b` off `v1b` |
| 3a | T3, T4, T5 | Lane A (∥ 3b) |
| 3b | T6, T7, T8, T9 | Lane B (∥ 3a) |
| Join 1 | — | merge, GATE, DRIFT, remove worktrees |
| fork 2 | — | `.worktrees/v1b-d`, `-e`, `-f` |
| 4a | T10, T11, T12, T13, T14 | Lane D (∥ 4b, 4c) |
| 4b | T15, T16, T17 | Lane E |
| 4c | T18, T19, T20 | Lane F |
| Join 2 | — | merge, GATE, DRIFT, remove worktrees |
| 5 | T21 | checkpoint review; route findings |
| 6 | T22, T23, T24, T25 | serial wiring on `v1b` |
| 7 | T26, T27, T28 | acceptance, final Opus review (+ fix commits), close-out |
