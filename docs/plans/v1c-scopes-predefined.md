# Plan: v1c-scopes-predefined
<!-- task-router plan v1. Edit only checkboxes; change the plan with amend_plan. -->

Request: Plan milestone V1c of the approved variable-resolution design. Scope (authoritative): V §15.1 row 9 (docs/superpowers/specs/2026-11-12-variable-resolution-design.md l.2596): scopes, expansion, predefined values (no CI environment), `$CI_REGISTRY_IMAGE` through `Ctx::own_registry_path` (VD60, VD67), include entries with the computed component host (replacing G1's `skipped (templated host)` in both forms), `$CI_REGISTRY` (VD72, the pre-scan, L6). Acceptance is the pipeline unit for §6.8 rows 13–15, 21–25, 30–39, 48, 67, 85, 89 and 90. Also read: V §5.3 (`ProjectEnv`), §5.4 step 2b (pre-scan), §5.5 (edit sites), §6.3–§6.6, §6.8, §10 (unit rows), VD17, VD18, VD21–VD23, VD26–VD28, VD60, VD67, VD72; main spec D294 and §14.1 "V1b close-out" (carry-overs, N3, N4, residuals); the V1b final review (`.superpowers/sdd/2026-11-26-v1b/final-review.md`, N3, N4, L2) and checkpoint review (L5); P §11.2 (own registry path) and the as-built M-C code (`crates/pin-core/src/policy/own_path.rs`, `run.rs:952`).

Main decided the following (backbrief A1–A8 and Q1–Q2, 2026-11-26):
- L11 (V1b): V1c is accepted at pipeline-unit level and wires nothing into the binary (D295 holds); its S-scenarios (S6, S8, S9, S13, S26, S50, S65, S67 (a), (c), (d)) move to V1d. Zero drift holds again: DRIFT, SNAP0 and WIRE0 are gates.
- A1: zero drift is enforced by WIRE0 (run.rs, plugin.rs, pin-toolkit, pin-helm byte-identical to `$B`), CORE0 (pin-core changes only in `files.rs`), LIB0 (discover.rs, policy.rs, script.rs, shell.rs, helm_*.rs untouched; lib.rs gains only `pub mod predefined;` and `mod psych;`), SNAP0, DRIFT, DRIFT0, CARGO0. (This plan tightens the backbrief: discover.rs stays untouched, see L10.)
- A2 / Q1: no `ProjectEnv` in pin-core; §6.5's inputs are a pin-gitlab-ci struct `predefined::Facts` named after the V §5.3 fields; V1d maps `ProjectEnv` → `Facts` (D319, keeps WIRE0 strict).
- A3: the pre-scan is a pure pin-core function in `files.rs`, unit-tested and called by nobody until V1d; `Facts.registry_image` holds what `Ctx::own_registry_path()` returns; V1c never calls `Ctx` (D320).
- A4: `Computed` gains a `run_time` switch; `Computed::new()` keeps V1b's behaviour (D321).
- A5: G1's `skipped (templated host)` stays in the binary; V1c builds the include-entry uses (both forms) in the model only; they become visible in V1d.
- A6: final L2 is fixed by a refactor (one `outcome` path for both compose + finish sites; include paths use `unsupported_text`), with before/after evidence (D330).
- A7: include-entry uses (rows 37–39) are gated by nothing but `Computed`; they have their own reader (N3) and new `Target` variants; row 48 adds `Inputs.image_paths` (D332, D334).
- A8: rows 23 and 34 are frozen definitions (a `Defs::add` sibling, N3); rows 21, 33 and 35 are `Unreadable`; row 22 is `Binding::Raw` (D326).
- Q2: GitLab's real precedence: `workflow:rules:variables` sits below job `variables:`. Docs and source agree ([W4]); V §6.3 step 4 is amended in the close-out (D324).
- VD28: Ruby 3.4.11 (Psych 5.2.2) was available; the typing table in §G.3 was produced by it and is pinned case by case.
- `{project}@{ref}` needs no `origin.rs` change (the `@` is a `Part::Computed` leaf, V §5.5), so there is no pin-core origin task.

Branch and review status:
- Branch `v1c` in worktree `/home/pallon/projects/pin-ci-images/.worktrees/v1c`, from `v1b` at `6b87cf2` (V1b awaits the owner's merge; rebase `v1c` onto `main` after that merge, before T34).
- Review files go to `/home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-26-v1c/` (not committed).

Invariants:
- Cargo env for every cargo command: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH`. Nix: `export XDG_CACHE_HOME=/home/pallon/projects/pin-ci-images/.tmp/nixcache`.
- Base commit: `B=6b87cf2`, the V1b close-out that `v1c` forks from. It is a named commit, not a `--grep` or a `merge-base`: after a squash merge of V1b, `main` does not contain `6b87cf2` as an ancestor, so `merge-base HEAD main` would return a pre-V1b commit and the diff would include V1b. The gates compare trees at `$B`, which a squash does not change. At T34, after `git rebase --onto main 6b87cf2 v1c`, set `B=$(git rev-parse main)` (the tip the rebase landed on, recorded in the T34 log); until then `B=6b87cf2`. Gates run after `git add -N crates`, so new files appear in `git diff`.
- ALLOW (the only crate files V1c may change, §B.2): `crates/pin-core/src/files.rs crates/pin-gitlab-ci/src/lib.rs crates/pin-gitlab-ci/src/psych.rs crates/pin-gitlab-ci/src/predefined.rs crates/pin-gitlab-ci/src/vars.rs crates/pin-gitlab-ci/src/discover.rs crates/pin-gitlab-ci/src/pipeline/load.rs crates/pin-gitlab-ci/src/pipeline/mod.rs crates/pin-gitlab-ci/src/pipeline/uses.rs crates/pin-gitlab-ci/src/pipeline/include.rs crates/pin-gitlab-ci/src/pipeline/merge.rs crates/pin-gitlab-ci/src/pipeline/roots.rs crates/pin-gitlab-ci/src/pipeline/entries.rs crates/pin-gitlab-ci/tests/pipeline.rs`.
- Two commands per task. `check:` is grep-only (the router's check env has no cargo); every grep uses a prefix ≤ 100 columns that survives rustfmt (H1). `verify:` is what the implementer runs before the commit, and its output is quoted in the commit body. Abbreviations:
  - V_CORE, V_HELM, V_TK, LEGS, BUILDS, DRIFT, GATE (`bash scripts/gate.sh`), NIX (`bash scripts/nix-check.sh`): verbatim as in `docs/plans/v1b-pipeline-merge.md` §Invariants.
  - V_GL: `INSTA_UPDATE=no cargo test -p pin-gitlab-ci && cargo clippy -p pin-gitlab-ci --all-targets -- -D warnings`.
  - SNAP0: `test -z "$(git diff --no-renames --name-only --diff-filter=MD "$B" -- '*.snap')" && test -z "$(find crates -name '*.snap.new' -not -path '*/target/*')"`.
  - DRIFT0: `git diff --quiet "$B" -- crates/pin-toolkit/tests/drift.rs`.
  - CARGO0: `git diff --quiet "$B" -- Cargo.lock '*Cargo.toml'`.
  - WIRE0 (allowlist, D343): `test -z "$(git add -N crates && git diff --name-only "$B" -- crates | grep -vxF -f <(printf '%s\n' $ALLOW))"` (every changed crate file is on ALLOW, so run.rs, plugin.rs, pin-toolkit and pin-helm cannot change), and `git diff --quiet "$B" -- crates/pin-core/src/run.rs crates/pin-core/src/plugin.rs crates/pin-toolkit/src crates/pin-helm/src`.
  - CORE0: `test -z "$(git diff --name-only "$B" -- crates/pin-core | grep -vxF crates/pin-core/src/files.rs)"` (includes V1b's SCAN0: yaml.rs and yaml/tree.rs stay untouched).
  - LIB0: `git diff --quiet "$B" -- crates/pin-gitlab-ci/src/policy.rs crates/pin-gitlab-ci/src/script.rs crates/pin-gitlab-ci/src/shell.rs 'crates/pin-gitlab-ci/src/helm_*.rs' && test -z "$(git diff -U0 "$B" -- crates/pin-gitlab-ci/src/lib.rs | grep -E '^[-+]' | grep -vE '^(\+\+\+|---) ' | grep -vE '^\+(pub mod predefined|mod psych);$')"`.
  - DISC0 (replaces V1b's DISC0, D340): `test -z "$(git diff -U0 "$B" -- crates/pin-gitlab-ci/src/discover.rs | grep -E '^[-+][^-+]' | grep -vE '^[-+](pub\(crate\) )?fn (is_include_mapping|is_component_path)\(')"`: the only changed lines of discover.rs are the visibility of those two functions.
  - ZERO: `SNAP0 && CARGO0 && DRIFT0 && WIRE0 && CORE0 && LIB0 && DISC0` (DRIFT0 added, L5a; DISC0 added, D340).
- One commit per task: `git -c commit.gpgsign=false commit`, message `V1c.Tn: <summary>`.
- Lanes: Lane 0 runs serially first on `v1c`. Fork 1 opens five lane worktrees from `v1c` (`.worktrees/v1c-p`, `-q`, `-v`, `-i`, `-m`, branches of the same names); each lane owns its files exclusively (§B.3). **Join 1**: the orchestrator merges the five lanes into `v1c`, runs GATE and DRIFT, and removes the lane worktrees and branches. The rest is serial on `v1c`.
- RED first: every task writes its tests first and sees them fail against a `todo!()`-free stub (a stub returns a wrong but typed value), then implements. Guard tests (green at RED) are named as such. The commit body carries `red seen: <test>: <failure>` and, for every planted violation, `planted: <what> -> red seen`. A refactor task carries before/after evidence instead of a red.
- Existing tests are preserved. A task that must change one says which and why (spec row or decision); any other change to an existing expectation means: stop and report to the orchestrator.
- Zero drift: nothing is wired (D295, D336). The binary's output, snapshots and the drift harness are byte-identical to `$B`.
- Tests write only under `$CARGO_MANIFEST_DIR/.tmp/`; nothing writes to `/tmp`.
- Layering: pin-core knows no GitLab vocabulary beyond what it already has (`files.rs` gains one text scan); pin-gitlab-ci depends only on pin-core.
- Build-up allowance (D337): an item that is unused outside tests until a later task carries `#[cfg_attr(not(test), allow(dead_code))] // build-up: V1c.Tn` (Tn = the task that first uses it); a module may carry the inner form. T27 checks that none is left.
- Size: ≤ 50 production lines per task (tests not counted), measured after rustfmt; a task measured over 50 is split (letter suffix) before its commit. The sizes in each task are estimates.

### Plan review fixes (T0)

| Id | Where in this plan | Change |
|---|---|---|
| H1 | T14, T31, §F.6 `rule_bindings`, D341 | `rule_bindings` walks `rules:` through nested sequences at any depth (GitLab `Entry::Rules#value` is `[super].flatten`, `entry/rules.rb`); RED `rules_variables_nested_reference` (T14), `n4_rules_reference_flattened` (T31) |
| H2 | T12, T14, T15, T20, T21, T22, T24, §K R7, D342 | Walk bounds: name sets, `Rc::as_ptr` skip of seen rule/row/item maps; `add_with` looks up the index before `ctx.frozen` (T12); per-job `job_scope` memo (T21); `steps::budget` tests `rule_bindings_alias_fanout_linear`, `matrix_alias_fanout_linear`, `entry_uses_alias_fanout_linear`, `typed_and_frozen_once_per_definition`; §K R7 states each bound |
| M1 | T23a (new), T23, T33, §A.2, D340 | `is_include_mapping`, `is_component_path` (discover.rs) → `pub(crate)`, visibility only (DISC0 names them); `file_targets` follows discover's claim order (`image_kind`, component, include mapping, `script::helm_targets`, then image-paths); parity `claim_matches_image_paths` (T33) |
| M2 | T19, T32, §A.2, §F.7, D345 | `roots.rs` follows `IncTarget::Glob` with `glob_targets` (no expansion); RED `roots_map_glob_literal` (T19); `l5_map_local_glob_literal` asserts that `ci/proj/a.yml` stays its own root (T32) |
| M3 | T33, §E | `claim_covers_include_targets`: `Component` and `IncludeRef` targets with `$` have a use at the same line; planted: project/ref arm dropped → red |
| M4 | T29 | Planted in V1c code: `CI_REGISTRY_IMAGE` from server host + origin path → `row89_hosts_registry` red; `OwnPath::Ask` maps to `Err("own registry path needs the API")` (exhaustive match) |
| L1 | T6b, §F.4 `ruby_float`, §G.3 R | Ruby `flo_to_s` rule (fixed iff 0 < decpt ≤ 15, or decpt < digs, or −4 < decpt ≤ 0); `1000000000000000.5` → itself; `ruby_float` rewritten |
| L2 | T4a, T5a, §G.3 | rows `-010` → `-8`, `-0x1F` → `-31`, `+0b1` → `1`, `2024-00-00` ✗ date |
| L3 | T0, T17, T28 | T17 is a refactor with before/after evidence; the D294 rewrites are named: T2, T12, T16, T17, T19, T21, T25 |
| L4 | T7a, D339 | Server entry tie-break: explicit port beats bare host; then config order (`gitlab_hosts` is a `Vec`); RED `server_entry_tiebreak` |
| L5 | Invariants, T34, §L.1 L5, D343 | DRIFT0 in ZERO; ALLOW (the allowlist inside WIRE0; CORE0 allows only files.rs); `$B` as a named commit (squash-safe); `git add -N crates` before gates; §L.1 L5 rationale corrected |
| L6 | T3a/T3b, T4a/T4b, T5a/T5b, T6a/T6b, T7a/T7b, T23a | Tasks over 50 production lines split (letter suffixes; numbering kept) |
| L7 | T7a | Check and snippet both `pub fn computed(f: &Facts) -> Computed` |
| L8 | T10 | Planted case `$[x]` (expects `unsupported expansion $[x]`); `${[x}` could not go red |
| L9 | T20, T27, §F.9, §G.2 | Kind consts `IMAGE`, `COMPONENT`, `INCLUDE` (no invented names); mismatch of printed kinds recorded as V1d carry-over (§D.3) |
| L10 | T9, §D.3, §L.1 L5 | Pre-scan reads run files only; carry-over to V1d (scan run files and context files reached by includes, or re-scan after the merge) |
| L11 | T20, §F.8, §G.2 | Empty `ref: ""` is missing (no use); case in `entries_literal_skipped` |
| L12 | T36, D328 | Close-out records the D294 deviation (block/multi-line frozen in `uses_of`) in D328 and §14.1 |
| N1 | T3b, §F.4 `read`, D344 | Plain value with `\n` and ≤ 5 characters → `Reading::Unsure` (policy skip); RED `psych_newline_unsure` |
| N2 | §J | `Float()` ArgumentError makes GitLab reject the file (recorded) |
| N3 | §J, §D.3 | `include_var` checks the merged top-level `variables:` only (recorded) |
| N4 | §J | `CI_PROJECT_*` take the origin path's case (recorded) |
| N5 | §D.3 | Newer predefined names read as run-time (V1g carry-over) |
| N6 | T12, T26, §F.6 | `Defs.frozen_sites` indexed by `add_with`; `frozen_at` reads it |
| N7 | T27 | `pipeline/load.rs` comment `V1c/V1d` → `V1d`; T27 check greps it |
| N8 | §D.3 | V1d: computed component hosts get the same host and credential trust as literal ones |
| N9 | D325 | Position of a `!reference`d rule is the referenced file and line (recorded) |

## V1c: scopes, expansion, predefined values (V §15.1 row 9) (≈ 640 production lines, ≈ 1500 test lines; 43 tasks: T0–T36 with the letter splits T3a–T7b and T23a). (branch: v1c; depends: V1b)

Acceptance:
- Pipeline unit (`crates/pin-gitlab-ci/tests/pipeline.rs`): rows 13–15, 21–25, 30–39, 48, 67, 85, 89, 90, each with the exact text of V §6.8, plus the N4 precedence cases and checkpoint L5 (T29–T33).
- Unit: the §6.5 table and every unknown case (`predefined.rs`); the pre-scan (`files.rs`); the Psych table (`psych.rs`); the new `vars.rs` arms.
- Every §E check has been seen red by its planted violation (T34 re-plants all).
- Zero drift: DRIFT, DRIFT0, SNAP0, CARGO0, WIRE0, CORE0, LIB0 green at every task and at T34.
- GATE and NIX green at T34.

### Lane 0 — plan review, scaffold, run-time switch (serial, first, on `v1c`)

- [x] V1c.T0: PLAN REVIEW (review card, Opus read-only: `model: "anthropic/claude-opus-5-5"`). A fresh reviewer reads this plan against V §5.3–§5.5, §6.3–§6.6, §6.8 rows, §15.1 row 9, D294 and the V1b close-out (carry-overs, N3, N4, residuals), and the GitLab sources in §C.1. It checks:
  - every row of the scope maps to one check in §E with a planted violation;
  - D294 holds: V1c only adds (Computed entries and fallback, `Unreadable` bindings, `read_binding` arms, `Unsupported` texts, new `Target` variants and `Inputs` fields); the only rewrites are the named ones: T2, T12, T16 and T17 (hooks (a)–(d)), T19 (L5 residual), T21 and T25 (refactors);
  - lane disjointness (§B.3) and the dependency order; ≤ 50 production lines per task;
  - the decisions D319–D338 against the cited GitLab sources ([W1]–[W10]);
  - the zero-drift gates cover every file the plan touches.
  Output: `/home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-26-v1c/plan-review.md` (not committed). Findings become plan amendments (amend_plan) before T1; §L.2 maps each one.
  files: none · forbidden: any repository file · verify: — · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-26-v1c/plan-review.md` · depends: —

- [x] V1c.T1: Scaffold the three new modules (D337; §B.2). Create `crates/pin-gitlab-ci/src/psych.rs`, `crates/pin-gitlab-ci/src/predefined.rs` and `crates/pin-gitlab-ci/src/pipeline/entries.rs`, each with only its `//!` module doc (texts in §F.1); add `pub mod predefined;` and `mod psych;` to `lib.rs` (alphabetical, LIB0's only allowed lines) and `mod entries;` to `pipeline/mod.rs` next to the other `mod` lines (l.6-12). No code, so no red: the evidence is GATE and DRIFT green at `$B` and after, quoted in the body. Size ≈ 10.
  files: crates/pin-gitlab-ci/src/{lib.rs,psych.rs,predefined.rs}, crates/pin-gitlab-ci/src/pipeline/{mod.rs,entries.rs} · verify: GATE && DRIFT && DRIFT0 && ZERO · check: `grep -qx 'pub mod predefined;' crates/pin-gitlab-ci/src/lib.rs && grep -qx 'mod psych;' crates/pin-gitlab-ci/src/lib.rs && grep -qx 'mod entries;' crates/pin-gitlab-ci/src/pipeline/mod.rs` · depends: T0

- [x] V1c.T2: `Computed` run-time switch (V §6.5 last rule, VD60, VD72; D321; §F.2). In `vars.rs` (l.461-477): `Computed` becomes a named struct `{ values, run_time: bool }` (still `Clone, Debug, Default`); `new()` and `with(name, value)` keep their signatures and behaviour; new `pub fn with_run_time(mut self) -> Self`; `get` returns a listed entry first, else, when `run_time` is on and the name starts with `CI_` or `GITLAB_`, `Some(Err(Skip(unknown-value, "$X is set at run time")))`, else `None`.
  RED (unit, vars.rs):
  - `computed_run_time_fallback`: `Computed::new().with_run_time().get("CI_COMMIT_TAG")` → `Err` with text `$CI_COMMIT_TAG is set at run time`, class unknown-value; same for `GITLAB_USER_LOGIN`; `get("APP")` → `None`.
  - `computed_entry_beats_fallback`: `.with("CI_PROJECT_NAME", Ok("p")).with_run_time().get("CI_PROJECT_NAME")` → `Ok("p")`.
  - `computed_new_has_no_fallback` (guard): `Computed::new().get("CI_COMMIT_TAG")` → `None` (V1b's behaviour; the existing `computed_get` test l.929 stays unchanged).
  Stub: `with_run_time` returns `self` unchanged. Planted: prefix test `starts_with("CI")` (no underscore) → a new case `get("CIA")` in `computed_run_time_fallback` red. Size ≈ 15.
  files: crates/pin-gitlab-ci/src/vars.rs · verify: V_GL && ZERO · check: `grep -q 'pub fn with_run_time(mut self) -> Self' crates/pin-gitlab-ci/src/vars.rs && grep -q 'fn computed_run_time_fallback' crates/pin-gitlab-ci/src/vars.rs` · depends: T1

**Fork 1** (orchestrator): create the five lane worktrees from `v1c` at T2.

### Lane P — the Psych reading of plain scalars (`.worktrees/v1c-p`; ∥ Q, V, I, M)

All eight tasks (T3a–T6b, the L6 split) build `psych.rs` (§F.4) and test it with the table of §G.3, one test per group; every expectation is the Ruby 3.4.11 / Psych 5.2.2 output recorded there. The module carries `#![cfg_attr(not(test), allow(dead_code))] // build-up: V1c.T24` from T3a on.

- [x] V1c.T3a: Words and the Ruby branch order (VD28; D327; §F.4 `read`, `ruby`, `alpha_start`, `word`). `read(text) -> Reading` with `Reading { Same, As(String), Rejected(&'static str), Unsure }` (`Unsure` is added here, filled by T3b); `ruby` runs Psych's branch order (§F.4); the special, symbol, numeric, float and date/time branches return `Ruby::Str` until T3b–T6b wire them in.
  RED (unit, psych.rs):
  - `psych_words`: every §G.3 row of group W (`true` Same; `True`, `yes`, `on`, `ON` → As `true`; `no`, `off`, `False` → As `false`; `y`, `n`, `Y`, `N`, `abc`, `latest`, `v1.2`, `1.2-alpine`, `a1b2c3`, `yesno1` → Same; `nUlL` → Rejected `null`).
  Stub: `read` returns `Reading::Same`. Planted: `word` matches case-sensitively → `psych_words` (`Yes`) red; `word` without the `len > 5` cut-off and with a prefix match → `psych_words` (`yesno1`) red. Size ≈ 45.
  files: crates/pin-gitlab-ci/src/psych.rs · verify: V_GL && ZERO · check: `grep -q 'pub(crate) fn read(text: &str) -> Reading' crates/pin-gitlab-ci/src/psych.rs && grep -q 'fn psych_words' crates/pin-gitlab-ci/src/psych.rs` · depends: Fork 1

- [x] V1c.T3b: Specials, symbols and newline values (VD28; D327, D344; §F.4 `special`, `symbol`, `read`). `special` and `symbol` as in §F.4; `read` returns `Reading::Unsure` for a value containing `\n` with at most 5 characters before `ruby` runs (N1).
  RED (unit, psych.rs):
  - `psych_specials`: `.inf`, `+.inf`, `.Inf`, `.INF` → As `Infinity`; `-.inf` → As `-Infinity`; `.nan`, `.NaN`, `.NAN` → As `NaN`.
  - `psych_symbols`: `:sym` → As `sym`; `:1` → As `1`; `:a:b` → As `a:b`; `:"x y"` → As `x y`; `:` → Same.
  - `psych_newline_unsure`: `"on\non"` and `"1\n2"` → Unsure; `"a long line\nwith text"` and `"on\n\non"` (6 characters: it takes Psych's `/\n/` branch and reads as a String) → Same. (T36 fix of the first draft, which listed `"on\n\non"` as Unsure; lane P dev 1, final-review N-list.)
  Stub: `special` returns `None`, `symbol` returns the text. Planted: `special` without the `+` sign → `psych_specials` (`+.inf`) red; the newline rule dropped → `psych_newline_unsure` red. Size ≈ 30.
  files: crates/pin-gitlab-ci/src/psych.rs · verify: V_GL && ZERO · check: `grep -q 'fn psych_specials' crates/pin-gitlab-ci/src/psych.rs && grep -q 'fn psych_newline_unsure' crates/pin-gitlab-ci/src/psych.rs` · depends: T3a

- [x] V1c.T4a: Dates are rejected (VD28; D327; §F.4 `date`). Psych's date pattern is hand-matched (a byte cursor, no regex crate: CARGO0); a match gives `Rejected("date")` (safe_load raises `Psych::DisallowedClass`, so GitLab rejects the file, [W8]).
  RED (unit, psych.rs):
  - `psych_dates`: `2024-01-01`, `2024-1-1`, `2024-02-30`, `2024-00-00` (`0\d` matches `00`, L2) → Rejected `date`; `2024-13-01`, `2024-01-32`, `24-01-01` → Same.
  Stub: `date` returns `false`. Planted: month `0\d` replaced by `0[1-9]` → `psych_dates` (`2024-00-00`) red. Size ≈ 30.
  files: crates/pin-gitlab-ci/src/psych.rs · verify: V_GL && ZERO · check: `grep -q 'fn psych_dates' crates/pin-gitlab-ci/src/psych.rs && grep -q 'fn date(t: &str) -> bool' crates/pin-gitlab-ci/src/psych.rs` · depends: T3b

- [x] V1c.T4b: Times are rejected (VD28; D327; §F.4 `time`). The time pattern is hand-matched (a byte cursor with the time-zone retry); a match gives `Rejected("time")`.
  RED (unit, psych.rs):
  - `psych_times`: `2024-01-01T10:00:00Z`, `2024-01-01t10:00:00`, `-2024-01-01T10:00:00`, `2024-01-01 10:00:00.5 +05:30`, `2024-01-01 10:00:00 +530` → Rejected `time`; `2024-01-01T10:00` → Same.
  Stub: `time` returns `false`. Planted: the time-zone matcher without the 1-digit retry → `psych_times` (`+530`) red. Size ≈ 40.
  files: crates/pin-gitlab-ci/src/psych.rs · verify: V_GL && ZERO · check: `grep -q 'fn psych_times' crates/pin-gitlab-ci/src/psych.rs && grep -q 'fn time(t: &str) -> bool' crates/pin-gitlab-ci/src/psych.rs` · depends: T4a

- [x] V1c.T5a: Integers (VD28; D327; §F.4 `integer`). Psych's legacy integer pattern (binary, octal, decimal with `,`/`_`, hex, with an optional sign); decimal readings are rebuilt as text (any length), other bases through checked `u128` (overflow → As `a different integer`).
  RED (unit, psych.rs):
  - `psych_integers`: §G.3 group I, integer rows (`1`, `0`, `-1` Same; `+1` → `1`; `-0` → `0`; `01` → `1`; `007` → `7`; `010` → `8`; `0777` → `511`; `0b101` → `5`; `0b1_0` → `2`; `0x1F` → `31`; `-010` → `-8`; `-0x1F` → `-31`; `+0b1` → `1` (L2); `1_000`, `1,000` → `1000`; `123456789012345678901234567890` Same; `08`, `09`, `0b`, `0x`, `0xg`, `0o10`, `1__0`, `_1`, `1_` → Same).
  Stub: `integer` returns `None`. Planted: octal parsed as decimal → `psych_integers` (`010`) red; the sign dropped for non-decimal bases → `psych_integers` (`-010`) red. Size ≈ 40.
  files: crates/pin-gitlab-ci/src/psych.rs · verify: V_GL && ZERO · check: `grep -q 'fn psych_integers' crates/pin-gitlab-ci/src/psych.rs && grep -q 'fn integer(t: &str)' crates/pin-gitlab-ci/src/psych.rs` · depends: T4b

- [x] V1c.T5b: Base 60 (VD28; D327; §F.4 `sexagesimal_int`). The sexagesimal integer (sign, `:`-separated parts, first part is hours); the value is the sum of `to_i(part) * 60^k`.
  RED (unit, psych.rs):
  - `psych_base60`: `1:20` → `4800`; `1:20:30` → `4830`; `12:30` → `45000`; `-1:30` → `-1800`; `10:00:00` → `36000`; `1:60`, `1:2:3:4` → Same.
  Stub: returns `None`. Planted: the first part taken as minutes (`1:20` → `1200`) → `psych_base60` red. Size ≈ 25.
  files: crates/pin-gitlab-ci/src/psych.rs · verify: V_GL && ZERO · check: `grep -q 'fn psych_base60' crates/pin-gitlab-ci/src/psych.rs && grep -q 'fn sexagesimal_int(t: &str)' crates/pin-gitlab-ci/src/psych.rs` · depends: T5a

- [x] V1c.T6a: Float values (VD28; D327; §F.4 `float`, `sexagesimal_float`). Psych's float pattern (sign, digits with `,`/`_`, `.`, optional exponent with a mandatory sign) and the base-60 float; the cleaned text is parsed by `str::parse::<f64>`. The functions return `f64`; the Ruby text comes in T6b.
  RED (unit, psych.rs):
  - `psych_float_values`: `float` of `1.20` → `1.2`; `.5`, `+.5` → `0.5`; `-.5` → `-0.5`; `1.` → `1.0`; `1.0e+3` → `1000.0`; `1.0e-3` → `0.001`; `1_2.5`, `1,2.5` → `12.5`; `1.e5`, `1e5`, `1E5`, `1.0e3`, `0.1_0`, `.`, `+.`, `-.`, `1.2.0`, `3.20.3`, `1.2a`, `1e`, `12e` → None.
  - `psych_base60_float_value`: `sexagesimal_float("1:20.5")` → `4830.0`; `1:2.5.5` → None.
  Stub: both return `None`. Planted: the exponent sign made optional → `psych_float_values` (`1e5`) red. Size ≈ 35.
  files: crates/pin-gitlab-ci/src/psych.rs · verify: V_GL && ZERO · check: `grep -q 'fn psych_float_values' crates/pin-gitlab-ci/src/psych.rs && grep -q 'fn float(t: &str) -> Option<f64>' crates/pin-gitlab-ci/src/psych.rs` · depends: T5b

- [x] V1c.T6b: Floats as Ruby prints them (VD28; D327; §F.4 `ruby_float`, wiring in `ruby`). Ruby's `Float#to_s` (`numeric.c` `flo_to_s`, L1): with the shortest digits and `decpt` = decimal exponent + 1, the output is fixed iff `0 < decpt ≤ 15`, or `decpt < digs`, or `-4 < decpt ≤ 0`; otherwise `d.de±XX`. `ruby` wires `float` and `sexagesimal_float` through `ruby_float`.
  RED (unit, psych.rs):
  - `psych_floats`: §G.3 group F (`1.2`, `1.0`, `0.0`, `-0.0`, `1.26`, `20.04`, `0.0001`, `0.30000000000000004` Same; `1.20` → `1.2`; `0.10` → `0.1`; `3.20` → `3.2`; `.5` → `0.5`; `+.5` → `0.5`; `-.5` → `-0.5`; `1.` → `1.0`; `1.0e+3` → `1000.0`; `1.0e-3` → `0.001`; `1_2.5`, `1,2.5` → `12.5`; `0.00001` → `1.0e-05`; `1000000000000000.0` → `1.0e+15`; `1000000000000000.5` Same (L1); `10000000000000000.0` → `1.0e+16`; `123456789.123456789` → `123456789.12345679`; `1.5e+20` Same; `1.e5`, `1e5`, `1E5`, `1.0e3`, `0.1_0`, `.`, `+.`, `-.`, `1.2.0`, `0.1.2`, `3.20.3`, `1.2a`, `1e`, `12e` → Same).
  - `psych_base60_float`: `1:20.5` → `4830.0`.
  - `ruby_float_format` (property over values): ∀ x ∈ {1e14, 1234567890123456.0, 0.00012, 0.000099, 100.0, 1.5e20, 5e-324, 1000000000000000.5}: `ruby_float(x)` = the Ruby column of §G.3 group R (`1000000000000000.5` → `1000000000000000.5`).
  Stub: `ruby_float` returns `format!("{f:?}")`. Planted: fixed range up to `< 1e16` (decpt ≤ 16) → `ruby_float_format` (`1.0e+15`) red; the `decpt < digs` clause dropped → `ruby_float_format` (`1000000000000000.5`) red. Size ≈ 45.
  files: crates/pin-gitlab-ci/src/psych.rs · verify: V_GL && ZERO · check: `grep -q 'fn psych_floats' crates/pin-gitlab-ci/src/psych.rs && grep -q 'fn ruby_float(f: f64) -> String' crates/pin-gitlab-ci/src/psych.rs` · depends: T6a

### Lane Q — predefined values and the pre-scan (`.worktrees/v1c-q`; ∥ P, V, I, M)

- [x] V1c.T7a: Facts, server entry and server values (V §6.5, VD21–VD23; D319, D322, D339; §F.3). In `predefined.rs`: `pub struct Facts` (§F.3; `gitlab_hosts: Vec<String>` in config order), `struct Server`, `fn entry`, `fn server(&Facts) -> Result<Server, String>` (D339: for the origin host, an entry with an explicit port beats a bare host, then config order; else the primary only when explicit; else unknown), `pub fn computed(f: &Facts) -> Computed` with the server rows (`CI_SERVER_HOST`, `_PORT`, `_PROTOCOL`, `_URL`, `_FQDN`, `CI_API_V4_URL`, `CI_DEPENDENCY_PROXY_SERVER`); unknowns are `Err(Skip(unknown-value, "$X cannot be computed here (<why>)"))`; the result has `with_run_time()` on.
  RED (unit, predefined.rs):
  - `server_values_default_port`: `facts()` of §G.1 → every server value of §G.1 column "443".
  - `server_values_custom_port`: `gitlab_hosts = ["gitlab.example.com:8443"]` → column "8443".
  - `server_entry_tiebreak` (L4, D339): `[host, host:8443]` → port 8443; `[host:8443, host]` → 8443; `[host:8080, host:8443]` → 8080 (config order).
  - `unknown_server`: `gitlab_explicit = false`, no hosts → `$CI_SERVER_HOST cannot be computed here (GitLab host not configured)`; origin on another host with explicit primary → the server rows are known (§G.1).
  Stub: `computed` returns `Computed::new()`. Planted: `CI_SERVER_FQDN` always with `:port` → `server_values_default_port` red; primary used without `gitlab_explicit` → `unknown_server` red (VD23); first entry in set order instead of the explicit port → `server_entry_tiebreak` red. Size ≈ 45.
  files: crates/pin-gitlab-ci/src/predefined.rs · verify: V_GL && ZERO · check: `grep -q 'pub fn computed(f: &Facts) -> Computed' crates/pin-gitlab-ci/src/predefined.rs && grep -q 'fn server_entry_tiebreak' crates/pin-gitlab-ci/src/predefined.rs` · depends: Fork 1

- [x] V1c.T7b: Project values, slug and URLs (V §6.5, VD21–VD23; D322; §F.3). `fn project(&Facts, &Server) -> Result<&str, String>` (origin on the server host), `fn slug(path)` (§F.3, [W1]), and the rows of `computed`: `CI_PROJECT_PATH`, `_NAME`, `_NAMESPACE`, `_ROOT_NAMESPACE`, `_PATH_SLUG`, `CI_PROJECT_URL`, `CI_DEPENDENCY_PROXY_GROUP_IMAGE_PREFIX`, `CI_DEPENDENCY_PROXY_DIRECT_GROUP_IMAGE_PREFIX`.
  RED (unit, predefined.rs):
  - `project_values_nested`: origin path `Top/Sub/Proj` → `CI_PROJECT_NAMESPACE` `Top/Sub`, `CI_PROJECT_ROOT_NAMESPACE` `Top`, `CI_PROJECT_NAME` `Proj`, the two prefixes with `top` and `top/sub`.
  - `slug_property`: ∀ path ∈ {`Group/Proj`, `A.B/C_D`, `-x-/y-`, 70×`a` + `/b`}: slug ⊂ `[0-9a-z-]`, ≤ 63 bytes, no leading or trailing `-`, and `slug == lower(path)` with every non-`[0-9a-z]` byte → `-` before the cut (S1).
  - `url_consistency` (property): ∀ facts ∈ {443, 8443}: `CI_SERVER_URL == "https://" + CI_SERVER_FQDN`, `CI_API_V4_URL == CI_SERVER_URL + "/api/v4"`, `CI_PROJECT_URL == CI_SERVER_URL + "/" + CI_PROJECT_PATH`, `CI_PROJECT_PATH == CI_PROJECT_NAMESPACE + "/" + CI_PROJECT_NAME`.
  - `unknown_project`: no origin → `$CI_PROJECT_PATH cannot be computed here (no origin remote)`; origin on another host → `(origin is not on gitlab.example.com)`; `CI_PROJECT_URL` the same reasons.
  Stub: `slug` returns the path unchanged. Planted: `CI_PROJECT_PATH_SLUG` without the 63-byte cut → `slug_property` red; `CI_PROJECT_URL` with the primary instead of the server URL → `url_consistency` red. Size ≈ 45.
  files: crates/pin-gitlab-ci/src/predefined.rs · verify: V_GL && ZERO · check: `grep -q 'fn slug(path: &str)' crates/pin-gitlab-ci/src/predefined.rs && grep -q 'fn url_consistency' crates/pin-gitlab-ci/src/predefined.rs` · depends: T7a

- [x] V1c.T8: Registry, fixed and setting values (V §6.5, VD21, VD60, VD67, VD72; D323; §F.3). Add `CI_REGISTRY` (`registry.gitlab.com` iff the server host is `gitlab.com`; else the `host[:port]` part of `registry_image` when `Some(Ok)`; else `self-managed registry host`), `CI_REGISTRY_IMAGE` (`registry_image` verbatim; `Some(Err(r))` → `own registry path unknown (<r>)`; `None` → `own registry path unknown (not looked up)`), `CI_TEMPLATE_REGISTRY_HOST` (`registry.gitlab.com`, needs nothing), `CI_DEFAULT_BRANCH` (`a project setting`).
  RED (unit, predefined.rs):
  - `registry_known_self_managed`: `registry_image = Some(Ok("registry.example.com:5050/group/proj"))` → `CI_REGISTRY` `registry.example.com:5050`, `CI_REGISTRY_IMAGE` verbatim; without port → `registry.example.com`.
  - `registry_gitlab_com`: server `gitlab.com`, `registry_image = None` → `CI_REGISTRY` `registry.gitlab.com`.
  - `registry_unknown`: `Some(Err("own-path-api = false"))` → `$CI_REGISTRY_IMAGE cannot be computed here (own registry path unknown (own-path-api = false))` and `$CI_REGISTRY cannot be computed here (self-managed registry host)`; `None` → `… (own registry path unknown (not looked up))`.
  - `registry_prefix_property`: ∀ `Some(Ok(p))`: `CI_REGISTRY_IMAGE.starts_with(CI_REGISTRY + "/")`.
  - `fixed_and_setting`: `CI_TEMPLATE_REGISTRY_HOST` with `Facts::default()` → `registry.gitlab.com`; `CI_DEFAULT_BRANCH` → `… (a project setting)`.
  - `table_is_total` (property): ∀ name ∈ `TABLE` (the 19 names of §G.1), ∀ facts ∈ {`facts()`, `Facts::default()`}: `get(name).is_some()`; ∀ other `CI_*` name tried (`CI_COMMIT_SHA`, `CI_JOB_ID`, `CI_PIPELINE_SOURCE`): `$X is set at run time`.
  Stub: the four rows missing. Planted: `CI_REGISTRY` taken from the server host → `registry_known_self_managed` red (VD72); the `<r>` reason dropped → `registry_unknown` red. Size ≈ 35.
  files: crates/pin-gitlab-ci/src/predefined.rs · verify: V_GL && ZERO · check: `grep -q 'fn registry_known_self_managed' crates/pin-gitlab-ci/src/predefined.rs && grep -q 'fn table_is_total' crates/pin-gitlab-ci/src/predefined.rs` · depends: T7b

- [x] V1c.T9: The registry pre-scan (V §5.4 step 2b, VD72, L6; D320; §F.5). In pin-core `files.rs`: `pub fn names_registry_vars(files: &dyn ProjectFiles) -> bool`: whether any run file's text (unreadable files skipped) names `CI_REGISTRY_IMAGE` or `CI_REGISTRY` as a whole word (no `[A-Za-z0-9_]` byte before or after). Called by nobody until V1d. Scope (L10): run files only; a name used or defined only in a context file reached by includes is not scanned, so a V1d run can see `None` for it (the skip is safe; §D.3 carry-over).
  RED (unit, files.rs `tests`):
  - `prescan_whole_names`: `image: $CI_REGISTRY_IMAGE/app` → true; `x: ${CI_REGISTRY}/a` → true; `CI_REGISTRY` at offset 0 and at end of text → true.
  - `prescan_ignores_longer_names` (property): ∀ c ∈ {`A`, `z`, `0`, `_`}: `CI_REGISTRY{c}`, `{c}CI_REGISTRY`, `CI_REGISTRY_IMAGE{c}`, `$CI_REGISTRY_USER`, `$CI_REGISTRY_PASSWORD` → false.
  - `prescan_skips_unreadable_and_repo_files`: the name only in a `MemFiles::unreadable` file or only in a `repo` (non-run) file → false.
  Stub: returns `false`. Planted: bare substring match (L6, V §10 planted list l.2254) → `prescan_ignores_longer_names` red. Size ≈ 20.
  files: crates/pin-core/src/files.rs · verify: V_CORE && ZERO · check: `grep -q 'pub fn names_registry_vars(files: &dyn ProjectFiles) -> bool' crates/pin-core/src/files.rs && grep -q 'fn prescan_ignores_longer_names' crates/pin-core/src/files.rs` · depends: Fork 1

### Lane V — the `vars` core arms (`.worktrees/v1c-v`; ∥ P, Q, I, M)

Every task adds through a D294 extension point; the unit tests live in `vars.rs`'s `tests` module and reuse `ctx_none` (l.536) and `scope_of` (l.543). Before T10 the implementer greps the tests for `unsupported expansion \$\$` and `unsupported expansion \$\[\[`; a hit is an existing expectation that T10 changes (rows 31–32).

- [x] V1c.T10: `Unsupported` texts of rows 31–32 (hook (a); V §6.4; D329; §F.6). `unsupported_text(tok)` (l.455): `$$` → `$$ escape (not modelled)`; a token starting with `$[[` → `<tok> interpolation (step 2)`; any other → `unsupported expansion <tok>` (row 30, unchanged); class policy for all.
  RED (unit, vars.rs):
  - `unsupported_texts`: `$$` → `$$ escape (not modelled)`; `$[[ inputs.x ]]` → `$[[ inputs.x ]] interpolation (step 2)`; `${X:-y}` → `unsupported expansion ${X:-y}`; `$-` → `unsupported expansion $-`; `$[x]` → `unsupported expansion $[x]` (L8).
  - `compose_dollar_dollar`: a scope-less compose of `a:$$X` fails with the row-31 text (the lexer's `$$` token, l.66, reaches the hook).
  Stub: none (the old body is the red). Planted: `starts_with("$[")` → a case `$[x]` in `unsupported_texts` red (the planted code reads it as interpolation; `${[x}` starts with `${`, so it could not go red, L8). Size ≈ 8.
  files: crates/pin-gitlab-ci/src/vars.rs · verify: V_GL && ZERO · check: `grep -q 'escape (not modelled)' crates/pin-gitlab-ci/src/vars.rs && grep -q 'fn unsupported_texts' crates/pin-gitlab-ci/src/vars.rs` · depends: Fork 1

- [x] V1c.T11: `Binding::Raw` (hook (b); row 22, `expand: false`; D326; §F.6). Add `Raw(DefId)` to `Binding` (l.119-123) and its arm in `expand`'s scope lookup (l.392): the definition is read (`st.read`), counted like the `Def` arm, and becomes `Part::Var { def, parts: [one Part::Literal over the whole value] }` without lexing. Build-up marker `V1c.T13` on the variant.
  RED (unit, vars.rs):
  - `compose_raw_is_literal`: scope `{X: Raw(def "a%B%$C")}` (built in the test), `image: r/$X` → text `r/a%B%$C`, `X`'s value is one `Literal` leaf covering the whole scalar, `defs()` = {X}.
  - `compose_raw_counts_budget` (guard): the existing budget test (l.921) still fails at the same bound.
  Stub: `Raw` arm behaves like `Unreadable(no string value)`. Planted: the arm calls `expand` (lexes) → `compose_raw_is_literal` red (`$C` undefined). Size ≈ 15.
  files: crates/pin-gitlab-ci/src/vars.rs · verify: V_GL && ZERO · check: `grep -q 'Raw(DefId)' crates/pin-gitlab-ci/src/vars.rs && grep -q 'fn compose_raw_is_literal' crates/pin-gitlab-ci/src/vars.rs` · depends: T10

- [x] V1c.T12: `Defs::add_with` (N3; rows 23, 34; D326; §F.6). Sibling of `Defs::add` (l.173-193) with `own: Option<Skip>`: the index is looked up first (H2 (3)), so `ctx.frozen` runs only for a new definition; the frozen value is `own.or_else(|| (ctx.frozen)(s, name))`; a frozen definition is recorded in `Defs.frozen_sites: HashSet<(FileId, usize)>` (N6); `add` becomes `self.add_with(name, s, ctx, None)` (body moved, behaviour kept). Build-up marker `V1c.T13`.
  RED (unit, vars.rs):
  - `add_with_own_reason`: `add_with(…, Some(frozen "o"))` with `ctx_none` → the definition's `frozen` = `o`; a later `add` of the same site keeps `o`.
  - `add_with_own_beats_ctx`: a ctx whose `frozen` returns `c` → `add_with(…, Some(o))` keeps `o`; `add` gives `c` (guard for V1b's path).
  Stub: `add_with` ignores `own`. Planted: `(ctx.frozen)(…).or(own)` → `add_with_own_beats_ctx` red. Size ≈ 10.
  files: crates/pin-gitlab-ci/src/vars.rs · verify: V_GL && ZERO · check: `grep -q 'fn add_with(' crates/pin-gitlab-ci/src/vars.rs && grep -q 'fn add_with_own_beats_ctx' crates/pin-gitlab-ci/src/vars.rs` · depends: T11

- [x] V1c.T13: The hash form (rows 21–23, 35; V §6.3 note, [W7]; D326; §F.6 `read_hash`). New `read_binding` arm `Value::Map(m) => read_hash(name, m, defs, ctx)`; the old `_` arm's text moves into `fn no_string(name) -> Binding` (shared). `read_hash`: `value:` missing, null or not a scalar → `no_string`; `expand:` a false scalar (`Scalar::is_false`) and the value contains `$` → `Unreadable(policy, "$X has expand: false and contains $")`; `options:` present → own frozen reason `$X has options: (the value must stay one of them)`; the definition site is the `value:` scalar; `expand: false` → `Binding::Raw`, else `Binding::Def`. Removes the T11/T12 build-up markers.
  RED (unit, vars.rs):
  - `hash_expand_false_dollar`: `{value: "a$Y", expand: false}` → `Unreadable` with the row-21 text.
  - `hash_expand_false_literal`: `{value: "r/a:1", expand: false}` → `Raw`, definition at the `value:` scalar's site.
  - `hash_options_frozen`: `{value: "a", options: ["a", "b"]}` → `Def` whose definition has the row-23 frozen text.
  - `hash_plain_value`: `{value: "r/$Y", description: "d"}` → `Def` (expanded later); `{description: "d"}`, `{value: null}`, `{value: [a]}` → `$X has no string value`.
  - `hash_expand_true` (guard): `{value: "a$Y", expand: true}` → `Def`.
  Stub: the arm returns `no_string`. Planted: `expand` read with `== "false"` (case-sensitive) → a case `expand: False` in `hash_expand_false_dollar` red. Size ≈ 30.
  files: crates/pin-gitlab-ci/src/vars.rs · verify: V_GL && ZERO · check: `grep -q 'fn read_hash(' crates/pin-gitlab-ci/src/vars.rs && grep -q 'has expand: false and contains' crates/pin-gitlab-ci/src/vars.rs` · depends: T12

- [x] V1c.T14: `rules:variables` and `workflow:rules:variables` (row 25; VD17; N4 → D324, D325; §F.6 `rule_bindings`). `fn rule_bindings(rules: Option<&Value>, ctx) -> Vec<(String, Binding)>`: every name a `rules:` item sets through `variables:`, the items walked through nested sequences at any depth (H1, D341: GitLab flattens `rules:`, so a `!reference`d list is a rule list), a rule map already seen (same `Rc`) skipped and names deduplicated with a set (H2, D342); first rule first, one entry per name; for a `!reference`d rule the position is the referenced file and line (N9) → `Unreadable(unknown-value, "$X is set by rules:variables (<display>:<line+1>)")`, the position from the value scalar (omitted for a non-scalar value). `global_bindings` (l.226-239) extends `Globals.vars` with the `workflow:rules:` names after the top-level `variables:` (workflow wins over top-level); `job_scope` (l.243-280) extends the job scope with the job's `rules:` names last (they win over everything). `inherit:variables` filters workflow names together with the top-level ones, because both are in `Globals` ([W4] `build.rb`). `ScopeCtx.display` loses its `#[allow(dead_code)]` and the "L6: read by V1c" comment (hook (c)).
  RED (unit, vars.rs):
  - `rules_variables_conditional`: job `rules: [{if: x, variables: {T: "2"}}]` → `T` is `Unreadable` with `(c.yml:3)` (display from a test ctx).
  - `rules_variables_nested_reference` (H1): `rules: [[{if: x, variables: {T: "2"}}], {if: y}]`, built as a nested Seq, → `T` is `Unreadable` (the nested item is read).
  - `rule_bindings_alias_fanout_linear` (H2, `steps::budget` and `alias_dag` from value.rs): `rules:` with k aliases of one rule holding V variables stays within a budget of 20× the linear count (set in the test).
  - `precedence_order` (property, D324): ∀ (lower, higher) ∈ consecutive pairs of [top-level, workflow, job `variables:`, job `rules:`]: when both define `T`, the scope's binding for `T` comes from `higher` (Def vs Unreadable, and the `rules:variables` text names `higher`'s line).
  - `inherit_false_drops_workflow`: `inherit: {variables: false}` → no `T` in the job scope.
  - `rules_first_rule_wins`: two rules set `T` → the text names the first rule's line.
  Stub: `rule_bindings` returns `vec![]`. Planted: workflow names applied after the job's `variables:` (V §6.3 step 4 as written) → `precedence_order` red; `rules` items not walked through nested sequences → `rules_variables_nested_reference` red; no pointer skip → `rule_bindings_alias_fanout_linear` red. Size ≈ 30.
  files: crates/pin-gitlab-ci/src/vars.rs · verify: V_GL && ZERO · check: `grep -q 'fn rule_bindings(' crates/pin-gitlab-ci/src/vars.rs && grep -q 'fn precedence_order' crates/pin-gitlab-ci/src/vars.rs` · depends: T13

- [x] V1c.T15: `parallel:matrix` (row 24; VD18; [W5]; D325; §F.6 `matrix_bindings`). `fn matrix_bindings(parallel: Option<&Value>) -> Vec<(String, Binding)>`: every key of every map in `parallel: matrix:` (each row once per `Rc`, names deduplicated, H2) → `Unreadable(policy, "$X comes from parallel:matrix")`. `job_scope` applies them after the job's `variables:` and before its `rules:` names (matrix values override job variables; `rules:variables` stays on top).
  RED (unit, vars.rs):
  - `matrix_names`: `parallel: {matrix: [{GO: ["1.25", "1.26"]}, {GO: "1.24", OS: [a, b]}]}` → `GO` and `OS` `Unreadable` with the row-24 text.
  - `matrix_over_job_under_rules`: `GO` in job `variables:`, matrix and `rules:` → the `rules:variables` text; without the rule → the matrix text.
  - `parallel_number` (guard): `parallel: 3` → no binding.
  - `matrix_alias_fanout_linear` (H2): `matrix: [*m, …]` with k aliases of a row holding V keys stays within the 20× linear budget (`steps::budget`).
  Stub: returns `vec![]`. Planted: matrix applied before the job's `variables:` → `matrix_over_job_under_rules` red. Size ≈ 15.
  files: crates/pin-gitlab-ci/src/vars.rs · verify: V_GL && ZERO · check: `grep -q 'fn matrix_bindings(' crates/pin-gitlab-ci/src/vars.rs && grep -q 'comes from parallel:matrix' crates/pin-gitlab-ci/src/vars.rs` · depends: T14

- [x] V1c.T16: The include sink in `Env` (hook (d); rows 37–38; V §6.4, §6.6; D333; §F.6). `Env` gains `pub include: Option<&'a Map>` (the merged configuration; `Env::new` sets `None`). When it is `Some`: `compose` lexes the use scalar with `percent = true`, and a name missing from the scope and from `Computed` fails with `include_var(name, merged)`: `$X in include: (CI-file variables do not apply here; GitLab reads it as empty)` (policy) when the merged top-level `variables:` has `X`, else `$X in include: (a settings or trigger variable)` (unknown-value). `Scope` derives `Default` if it does not already (the include sink composes in the empty scope).
  RED (unit, vars.rs):
  - `include_sink_texts`: merged `variables: {V: "1"}`; compose `g/p/n@$V` → the CI-file text; `g/p/n@$W` → the settings text; `%V%@1` → the CI-file text (percent form).
  - `include_sink_computed`: `Computed` with `CI_SERVER_FQDN` → `$CI_SERVER_FQDN/g/p/n@1.0` composes to `Computed` + `Literal` parts; with `with_run_time()` `@$CI_COMMIT_TAG` → `$CI_COMMIT_TAG is set at run time`.
  - `image_sink_unchanged` (guard): `Env::new` → `%V%` stays literal text and an undefined name gives the row-15 text.
  Stub: the field exists, `compose` ignores it. Planted: percent lexing left off → `include_sink_texts` (`%V%`) red. Size ≈ 25.
  files: crates/pin-gitlab-ci/src/vars.rs · verify: V_GL && ZERO · check: `grep -q 'pub(crate) fn include_var(' crates/pin-gitlab-ci/src/vars.rs && grep -q 'fn include_sink_texts' crates/pin-gitlab-ci/src/vars.rs` · depends: T15

- [x] V1c.T17: `{project}@{ref}` over two scalars (row 39; V §5.5; D332; §F.6 `compose_pair`). `compose`'s body becomes `compose_all(&[at], …)` (behaviour kept; a refactor: before/after `cargo test -p pin-gitlab-ci` result lines in the body, as T21); `pub(crate) fn compose_pair(project, reference, scope, defs, env)` = `compose_all(&[project, reference], …)`, which puts one `Part::Computed { name: "@", value: "@" }` between consecutive scalars and shares one `State` (budget, first failure). Build-up marker `V1c.T27` on `compose_pair`.
  RED (unit, vars.rs):
  - `compose_pair_text_and_tail`: include sink with `CI_PROJECT_NAMESPACE = Group`; project `$CI_PROJECT_NAMESPACE/shared`, ref `v1.2.3` → text `Group/shared@v1.2.3`; tail = the `Literal` leaf in the ref scalar.
  - `compose_pair_text_property`: ∀ (p, r) ∈ {(literal, literal), (computed, literal), (literal, computed)}: `text == text(p) + "@" + text(r)`.
  - `compose_pair_first_failure`: both scalars fail → the project's reason.
  Stub: `compose_pair` composes the ref only. Planted: no `@` leaf → `compose_pair_text_property` red. Size ≈ 20.
  files: crates/pin-gitlab-ci/src/vars.rs · verify: V_GL && ZERO · check: `grep -q 'pub(crate) fn compose_pair(' crates/pin-gitlab-ci/src/vars.rs && grep -q 'fn compose_pair_text_property' crates/pin-gitlab-ci/src/vars.rs` · depends: T16

- [x] V1c.T18: The tail check (hook (e); rows 13, 36; V §5.4 step 3; D331; §F.6 `tail_check`). `pub(crate) fn tail_check(value, defs: &Defs) -> Result<Composed, Failed>`: on `Ok(c)`, a `Leaf::Computed { name }` tail → `Failed(policy, "the reference ends in $X (computed; nothing to edit)")`; a `Leaf::Literal { at }` tail with `at.verbatim == None` and no frozen definition at that site (`Defs::frozen_at`) → `Failed(policy, "edit site has escapes")`; `Failed` keeps `c.defs()` and `as_seen: Some(c)`; anything else passes. Build-up marker `V1c.T26`.
  RED (unit, vars.rs):
  - `tail_computed`: `$CI_REGISTRY_IMAGE` with the entry → row-13 text; `$CI_REGISTRY_IMAGE/app:1.2` → `Ok`.
  - `tail_escapes`: definition `X: "r/a\u0070p:1"`, use `$X` → `edit site has escapes`; the same def frozen (test ctx) → `Ok` (V1d applies the frozen reason).
  - `tail_passes_failures` (guard): an `Err` input is returned unchanged.
  Stub: returns `value`. Planted: the frozen exemption removed → `tail_escapes` red. Size ≈ 25.
  files: crates/pin-gitlab-ci/src/vars.rs · verify: V_GL && ZERO · check: `grep -q 'pub(crate) fn tail_check(' crates/pin-gitlab-ci/src/vars.rs && grep -q 'fn tail_escapes' crates/pin-gitlab-ci/src/vars.rs` · depends: T17

### Lane I — include entries (`.worktrees/v1c-i`; ∥ P, Q, V, M)

- [x] V1c.T19: Map-form `local:` globs before expanding (checkpoint L5, [W10]; D335; §F.7). In `include.rs`: new `IncTarget::Glob(String)` for a map-form `local:` whose path has both `*` and `$` (the string form keeps expanding first); `local_targets` becomes `glob_targets(&expand(path, computed)?, files, includer)` and `pub(crate) fn glob_targets(path, files, includer)` holds the old normalise-and-glob body. `merge.rs:89` follows `Glob` with `glob_targets` (no expansion); `roots.rs:40` follows `Glob` with `glob_targets` as well, in its own arm (M2, D345: roots and merge agree on the literal file set; `local_targets` is not called for `Glob`).
  RED (unit, include.rs):
  - `map_local_glob_is_literal`: entry `{local: 'ci/$CI_PROJECT_NAME/*.yml'}` → `IncTarget::Glob`; string entry `'ci/$CI_PROJECT_NAME/*.yml'` → `IncTarget::Local`; `{local: 'ci/*.yml'}` and `{local: 'ci/$X.yml'}` → `Local`.
  - `roots_map_glob_literal` (M2, unit, roots.rs): `ci/$X/*.yml` with X = p and a run file `ci/proj/a.yml` → `a.yml` stays a root (the literal glob matches nothing).
  - `glob_targets_no_expansion`: `glob_targets("ci/$X/*.yml", files with ci/p/a.yml, None)` → `Err(Cause::NoMatch)`; `local_targets` with `X = p` → `["ci/p/a.yml"]` (guard).
  Stub: the variant exists, `entry` never builds it. Planted: `Glob` built for the string form too → `map_local_glob_is_literal` red; `roots.rs` calling `local_targets` for `Glob` → `roots_map_glob_literal` red. Size ≈ 20.
  files: crates/pin-gitlab-ci/src/pipeline/{include.rs,merge.rs,roots.rs} · verify: V_GL && ZERO · check: `grep -q 'Glob(String)' crates/pin-gitlab-ci/src/pipeline/include.rs && grep -q 'pub(crate) fn glob_targets(' crates/pin-gitlab-ci/src/pipeline/include.rs` · depends: Fork 1

- [x] V1c.T20: The include-entry reader (N3; rows 37–39; V §6.6; D332; §F.8). In `entries.rs`: `pub(crate) enum EntryUse { Component { top, s }, Project { project, reference } }` and `pub(crate) fn entry_uses(config: &Value) -> Vec<EntryUse>`: the root `component:` scalar (C3) and, in `include:` (a map or a sequence), every `component:` scalar (C3b) and every `project:` + `ref:` pair, kept only when one of its strings contains `$` and `ref:` is a non-empty scalar (L11: `ref: ""` is missing, as L12); each `include:` item is read once per `Rc` (H2, D342: an alias of an item is skipped), so the walk is linear in the document's distinct nodes; scalars keep their `Site`. The module keeps its build-up marker `V1c.T27`.
  RED (unit, entries.rs, parsing with the `value.rs` test helpers):
  - `entries_both_component_forms`: root `component: $CI_SERVER_FQDN/g/p/n@1` → `Component { top: "component" }`; `include: [{component: $CI_SERVER_FQDN/g/p/n@1}]` and `include: {component: …}` → `Component { top: "include" }`, sites on the scalar's line.
  - `entries_project_pair`: `{project: $CI_PROJECT_NAMESPACE/x, ref: v1, file: a.yml}` → `Project` with both scalars; `{project: g/x, ref: $V}` → `Project`.
  - `entry_uses_alias_fanout_linear` (H2): an `include:` list of k aliases of one item with a large `component:` scalar yields one `Component` per distinct item, within the 20× linear budget (`steps::budget`).
  - `entries_literal_skipped` (property): ∀ entry without `$` (component, project+ref, local, remote, template): no `EntryUse`; `{project: $X/y}` without `ref:` → none (L12); `{project: $X/y, ref: ""}` → none (L11).
  Stub: returns `vec![]`. Planted: the `$` filter dropped → `entries_literal_skipped` red; the empty-`ref` check dropped → `entries_literal_skipped` red; no pointer skip → `entry_uses_alias_fanout_linear` red. Size ≈ 35.
  files: crates/pin-gitlab-ci/src/pipeline/entries.rs · verify: V_GL && ZERO · check: `grep -q 'pub(crate) fn entry_uses(config: &Value) -> Vec<EntryUse>' crates/pin-gitlab-ci/src/pipeline/entries.rs && grep -q 'fn entries_both_component_forms' crates/pin-gitlab-ci/src/pipeline/entries.rs` · depends: T19

### Lane M — one composition path, frozen forms, image-paths (`.worktrees/v1c-m`; ∥ P, Q, V, I)

- [x] V1c.T21: REFACTOR: one composition path (final L2; D330; §F.9). In `mod.rs`: `fn outcome(s, scope, built, defs, env) -> Result<Composed, Failed>` = `settle(compose(s, scope, defs, env), gates(built, scope), defs)` and `fn settle(value, gates, _defs: &Defs)` = `finish(value, gates)`; the job loop (l.259/264) and the own-scope loop (l.290-291) call `outcome`. No behaviour change. `job_scope` is computed once per job key and reused by that job's own-scope targets (H2 (2), D342: a `BTreeMap<&str, Scope>` filled lazily in `uses_of`; the same result, one run per job).
  Evidence (before/after, in the body): `cargo test -p pin-gitlab-ci 2>&1 | grep -E '^test result'` identical before and after; `grep -c 'finish(' crates/pin-gitlab-ci/src/pipeline/mod.rs` = 1 after (2 before); DRIFT green. Size ≈ 15.
  files: crates/pin-gitlab-ci/src/pipeline/mod.rs · verify: V_GL && DRIFT && ZERO · check: `grep -q 'fn outcome(' crates/pin-gitlab-ci/src/pipeline/mod.rs && grep -q 'fn settle(' crates/pin-gitlab-ci/src/pipeline/mod.rs` · depends: Fork 1

- [x] V1c.T22: Block and multi-line definitions are frozen (row 34; D328; §F.9). The `frozen` closure of `uses_of` (l.232-242) keeps the conditional-file reason first and adds: `s.style == Style::Block`, or the scalar's source span in its file (`built.models`, by `FileId`) contains `\n` → `Skip(frozen, "$X is defined by a block or multi-line scalar")`.
  RED (unit, mod.rs `tests`, through `evaluate` on `MemFiles`):
  - `block_definition_frozen`: `IMG: >-` / `IMG: |` / a plain scalar folded over two lines / a double-quoted one over two lines → `project.defs` holds `IMG` frozen with the row-34 text; the use is `Ok`.
  - `one_line_definition_not_frozen` (guard): `IMG: "r/a:1"` → not frozen.
  Stub: none (the closure is unchanged at RED). Planted: only `Style::Block` checked → `block_definition_frozen` (folded plain) red. Size ≈ 15.
  files: crates/pin-gitlab-ci/src/pipeline/mod.rs · verify: V_GL && ZERO · check: `grep -q 'is defined by a block or multi-line scalar' crates/pin-gitlab-ci/src/pipeline/mod.rs && grep -q 'fn block_definition_frozen' crates/pin-gitlab-ci/src/pipeline/mod.rs` · depends: T21

- [x] V1c.T23a: Claim-order predicates visible to uses.rs (M1, L10; D340). In `discover.rs` make `is_include_mapping` (l.444) and `is_component_path` (l.452) `pub(crate)`. Visibility only: no other change (DISC0 names exactly these two functions); discover's logic and tests stay as they are. T23's RED and T33's parity property guard the behaviour, so this task has no RED of its own; its evidence is `cargo test -p pin-gitlab-ci` result lines identical before and after (in the body). Size ≈ 2.
  files: crates/pin-gitlab-ci/src/discover.rs · verify: V_GL && DISC0 && ZERO · check: `grep -q 'pub(crate) fn is_include_mapping' crates/pin-gitlab-ci/src/discover.rs && grep -q 'pub(crate) fn is_component_path' crates/pin-gitlab-ci/src/discover.rs` · depends: T22

- [x] V1c.T23: Image-paths uses (row 48; V §6.4 image-paths, D65; D334; §F.9). `Inputs` gains `pub image_paths: ImagePaths` (`pin_core::plugin::ImagePaths`; `Inputs::new` keeps its signature, the field defaults). `uses.rs`: `file_targets(m, extra: &ImagePaths) -> Vec<(&'static str, bool, Rc<Scalar>)>` selects `image_kind` shapes (explicit = false) and, otherwise, `extra.matches(&s.path)` (explicit = true), both only with `$`, and only where discover's claim order (discover.rs l.292–309, M1, D340) leaves the scalar to image-paths: not `is_component_path(path)`, not `[m.., Key]` with `is_include_mapping(m)`, and `script::helm_targets(text, &lines, s)` empty (the `LineIndex` is built once per file). Kind `IMAGE`. The own-scope loop passes `&inputs.image_paths` and sets `explicit` from the triple; the D308 scope already gives `include:` the global scope.
  RED (unit, mod.rs `tests`):
  - `image_paths_use_global_scope`: `variables: {REG: r.example.com}`, `include: [{local: a.yml, inputs: {image: "$REG/app:1.2"}}]`, `a.yml` present, image-paths `include.*.inputs.image` → one use, context `key include`, text `r.example.com/app:1.2`, `explicit == true`.
  - `image_paths_in_job_scope`: a job-level image-paths match reads the job's variables.
  - `image_paths_claimed_by_discover_order` (M1): an image-paths pattern `include.*.*` matches a `$`-bearing `include[0].component` and a `$`-bearing `include[0].ref`, and a helm script line (the `helm_targets_table` fixture, discover.rs l.1581): none of them gets an image-paths use; the same pattern on `include[0].inputs.image` gives one.
  - `no_image_paths_no_extra_use` (guard): `Inputs::new(…)` → the V1b uses only.
  Stub: the field exists, `file_targets` ignores it. Planted: `explicit` left `false` → `image_paths_use_global_scope` red; claim order swapped (image-paths before the include mapping) → `image_paths_claimed_by_discover_order` red. If `ImagePaths` lacks a constructor reachable from pin-gitlab-ci, or lacks `Clone`/`Debug` (needed by `Inputs`' derives), stop and report (WIRE0 forbids plugin.rs edits; §K R3). Size ≈ 20.
  files: crates/pin-gitlab-ci/src/pipeline/{mod.rs,uses.rs} · verify: V_GL && ZERO · check: `grep -q 'pub image_paths: ImagePaths' crates/pin-gitlab-ci/src/pipeline/mod.rs && grep -q 'fn image_paths_use_global_scope' crates/pin-gitlab-ci/src/pipeline/mod.rs` · depends: T23a

**Join 1** (orchestrator): merge `v1c-p`, `v1c-q`, `v1c-v`, `v1c-i`, `v1c-m` into `v1c`, run GATE and DRIFT, then remove the five lane worktrees and branches.

### Serial — typed values, shared texts, wiring (on `v1c`)

- [x] V1c.T24: Typed plain scalars (row 33; VD28; D327; §F.6 `typed`). `read_binding`'s scalar arm and `read_hash`'s `value:` scalar first call `fn typed(name, s) -> Option<Skip>`: a plain-style scalar whose `psych::read` is `As(r)` → `Unreadable(policy, "unquoted <text> is read by GitLab as <r> (quote it)")`; `Rejected(what)` → `Unreadable(policy, "unquoted <text> is a YAML <what>, which GitLab rejects (quote it)")`; `Unsure` → `Unreadable(policy, "unquoted <text> has a line break; GitLab may read it differently (quote it)")` (N1, D344); quoted and block scalars are never typed. Removes psych.rs's build-up marker.
  RED (unit, vars.rs):
  - `typed_plain_skips`: `GO: 1.20` → `unquoted 1.20 is read by GitLab as 1.2 (quote it)`; `A: 010` → `… as 8 …`; `D: 2024-01-01` → `unquoted 2024-01-01 is a YAML date, which GitLab rejects (quote it)`; `{value: 1.20}` → the same skip as `GO`.
  - `typed_same_reads` (property): ∀ text ∈ §G.3 rows with Reading Same (`1`, `1.26`, `true`, `latest`, `v1.2`): plain → `Def`; ∀ text ∈ rows with As or Rejected: `'text'` and `"text"` → `Def`.
  - `typed_and_frozen_once_per_definition` (H2, `steps::budget`): one job with 1 000 own-scope targets and 1 000 plain definitions run within the 20× linear budget (set in the test); a per-target recomputation of `typed` or the frozen closure exceeds it.
  - `merge_numeric_fixture_unchanged` (guard): the existing `merge.rs` tests (l.256-257, `A: 1`) still pass.
  Stub: `typed` returns `None`. Planted: the style test dropped → `typed_same_reads` (`"1.20"`) red. Size ≈ 15.
  files: crates/pin-gitlab-ci/src/{vars.rs,psych.rs} · verify: V_GL && ZERO · check: `grep -q 'fn typed(' crates/pin-gitlab-ci/src/vars.rs && grep -q 'is read by GitLab as' crates/pin-gitlab-ci/src/vars.rs` · depends: Join 1

- [x] V1c.T25: REFACTOR: include paths take the shared texts (final L2, D313; D329, D333). `include.rs` `render` (l.218-251): `Cause::Unsupported(t) => unsupported_text(t).text` and `Cause::Var(x) => include_var(x, merged).text` (the `include <label> cannot be followed (…)` wrapper and its class follow stay). Afterwards the phrases `unsupported expansion` and `CI-file variables do not apply here` occur only in `vars.rs` (production code).
  Existing test that changes: `render_every_cause` (include.rs l.470), only if its `Unsupported` case is `$$` or `$[[…]]`: it now expects the row-31/32 text (spec rows 31–32, final L2). Evidence: test-result lines before/after; `grep -c` of both phrases in `include.rs` outside `mod tests` = 0. Size ≈ 10.
  files: crates/pin-gitlab-ci/src/pipeline/include.rs · verify: V_GL && DRIFT && ZERO · check: `grep -q 'unsupported_text(t).text' crates/pin-gitlab-ci/src/pipeline/include.rs && grep -q 'include_var(x, merged).text' crates/pin-gitlab-ci/src/pipeline/include.rs` · depends: T24

- [x] V1c.T26: The tail check goes live (hook (e) at every use; rows 13, 36; D331). `settle` calls `tail_check(finish(value, gates), defs)`; removes `tail_check`'s build-up marker.
  RED (unit, mod.rs `tests`):
  - `settle_applies_tail_check`: `evaluate` with `CI_REGISTRY_IMAGE` computed, `image: $CI_REGISTRY_IMAGE` → `Err` with the row-13 text and `as_seen` set; `image: $CI_REGISTRY_IMAGE/app:1.2` → `Ok`.
  - Every existing pipeline test passes unchanged (V1b fixtures have no computed tails and no escaped definitions; a change → stop, §K R1).
  - (same test) `IMG: >-` block definition, `image: $IMG` → `Ok` (the frozen exemption sees the real `defs`).
  Stub: `settle` unchanged. Planted: `tail_check(…, &Defs::default())` → the block case of `settle_applies_tail_check` red (`edit site has escapes`). Size ≈ 5.
  files: crates/pin-gitlab-ci/src/{pipeline/mod.rs,vars.rs} · verify: V_GL && DRIFT && ZERO · check: `grep -q 'tail_check(finish(value, gates), defs)' crates/pin-gitlab-ci/src/pipeline/mod.rs` · depends: T25

- [x] V1c.T27: Include-entry uses are built (rows 37–39; A5, A7; D332; §F.9 `entry_uses` loop). `Target` gains `Component` and `IncludeRef`. After the own-scope loop, `uses_of` walks `built.models`' config documents with `entry_uses`; a `Component` composes in the include sink (`Env { include: Some(&built.cfg), ..Env::new(&inputs.computed) }`, `Scope::default()`), a `Project` through `compose_pair`; `settle(value, [None; 3], defs)` (no gate: the external include that makes the pipeline incomplete is the use itself, D301); kind `COMPONENT` or `INCLUDE` (lib.rs consts, L9), context `key <top>`, `explicit: false`. Removes every remaining build-up marker. N7: the `pipeline/load.rs:21` comment `// V1c/V1d:` (`#[allow(dead_code)]` on `FileModel.in_run`) becomes `// V1d:`, since V1c does not read the field.
  RED (unit, mod.rs `tests`):
  - `entry_uses_built`: root and item `component: $CI_SERVER_FQDN/g/p/n@1.2.0` with `CI_SERVER_FQDN` computed → two `Target::Component` uses, text `gitlab.example.com/g/p/n@1.2.0`, `at` on each scalar; `{project: $CI_PROJECT_NAMESPACE/shared, ref: v1.2.3}` → one `Target::IncludeRef` use at the `ref` scalar, text `Group/shared@v1.2.3`.
  - `entry_uses_not_gated` (guard): the same pipeline's image uses are skipped by D301's `include … is not followed in this version`, the entry uses are `Ok`.
  Stub: the loop is absent. Planted: the D301 gate passed to `settle` → `entry_uses_not_gated` red. Size ≈ 35.
  files: crates/pin-gitlab-ci/src/pipeline/{mod.rs,entries.rs,load.rs}, crates/pin-gitlab-ci/src/vars.rs · verify: V_GL && DRIFT && ZERO · check: `grep -q 'entry_uses(' crates/pin-gitlab-ci/src/pipeline/mod.rs && ! grep -rqF 'build-up: V1c' crates/pin-gitlab-ci/src crates/pin-core/src && ! grep -qF 'V1c/V1d' crates/pin-gitlab-ci/src/pipeline/load.rs` · depends: T26

- [x] V1c.T28: CHECKPOINT (review card, Sonnet high or Opus, read-only). A fresh reviewer reads `git diff $B..HEAD` with this plan. Focus: (a) D294: every change is an addition through an extension point, except the named rewrites T2, T12, T16, T17, T19, T21 and T25 (whose before/after evidence it re-checks); (b) GitLab semantics of D322–D327 and D335 against [W1]–[W10]; (c) the Psych port against §G.3 and Psych's branch order; (d) zero drift (WIRE0, CORE0, LIB0, SNAP0, DRIFT); (e) every new walk meets its bound in §K R7 and its `steps::budget` test. Output: `/home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-26-v1c/checkpoint-review.md` (not committed). Findings are fixed (`V1c.T28 fix: <ids>`) or routed to §L before T29; commit `--allow-empty` with the verdict.
  files: none · verify: GATE && DRIFT · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-26-v1c/checkpoint-review.md` · depends: T27

### Serial — pipeline-unit acceptance (on `v1c`, `tests/pipeline.rs`)

Each task adds row tests with inline `MemFiles` (D310) and the `render`/`frozen`/`check_with` helpers (l.11-80); expected lines are those of §G.2. A helper `fn facts() -> Facts` and `fn with_facts(f: &Facts) -> Computed` (= `predefined::computed`) are added in T29. Production code is expected to need no change; a fix found here is ≤ 50 lines, in the same commit, named in the body. Every planted violation is a production edit reverted after the red.

- [x] V1c.T29: Rows 13, 14, 15, 67, 85, 89, 90 (V §6.5, VD60, VD67, VD72; §G.2 group A).
  RED (pipeline unit): `row13_computed_tail`, `row14_run_time`, `row15_undefined`, `row67_registry_image_known`, `row67_registry_image_unknown`, `row85_own_path_api_off`, `row89_hosts_registry`, `row90_ci_registry`, `row90_ci_registry_unknown`. Row 89 builds `registry_image` from `pin_core::policy::derive_own_path` with an `OwnPathInputs` whose global `[hosts]` entry has `registry` and `own_path_api = false` (mapping `Known { prefix }` → `prefix.to_string()`, `Unknown { reason }` → `Err(reason)`, `Ask { .. }` → `Err("own registry path needs the API")`, as `run.rs:952` does, with an exhaustive match, M4); row 85 the same with no `registry` (reason `own-path-api = false`). If `OwnPathInputs` cannot be built from the test crate, use the literal values and note it (§J).
  Planted: `CI_REGISTRY_IMAGE` built from the server host and the origin path (`gitlab.example.com/Group/Proj`) instead of `registry_image` → `row89_hosts_registry` red (expects `registry.example.com/group/proj`); the run-time switch off in `computed` → `row14_run_time` red (`$CI_COMMIT_TAG is set at run time`). Size ≈ 0.
  files: crates/pin-gitlab-ci/tests/pipeline.rs · verify: V_GL && ZERO · check: `for t in row13_ row14_ row15_ row67_ row85_ row89_ row90_; do grep -q "fn $t" crates/pin-gitlab-ci/tests/pipeline.rs || exit 1; done` · depends: T28

- [x] V1c.T30: Rows 21, 22, 23, 33, 34, 35, 36 (definition forms; §G.2 group B).
  RED (pipeline unit): `row21_expand_false_dollar`, `row22_expand_false_literal` (the `value:` scalar is the tail site), `row23_options_frozen` (render ok + frozen line), `row33_typed_scalar` (`GO_VERSION: 1.20` skip; `"1.20"` ok; `1.26` ok), `row34_block_frozen`, `row35_no_string_value`, `row36_escapes`.
  Planted: `typed` returns `None` → `row33_typed_scalar` red; the frozen exemption of `tail_check` removed → `row34_block_frozen` red (`edit site has escapes`) on its non-verbatim frozen case (T28 L2: a `>-` one-line block is verbatim, so the plant needs a multi-line double-quoted value with an escaped line break). Size ≈ 0.
  files: crates/pin-gitlab-ci/tests/pipeline.rs · verify: V_GL && ZERO · check: `for t in row21_ row22_ row23_ row33_ row34_ row35_ row36_; do grep -q "fn $t" crates/pin-gitlab-ci/tests/pipeline.rs || exit 1; done` · depends: T29

- [x] V1c.T31: Rows 24, 25 and GitLab's precedence (VD17, VD18, N4; D324; §G.2 group C).
  RED (pipeline unit): `row24_matrix`, `row25_rules_variables`, `row25_workflow_rules_variables`, `n4_job_variables_beat_workflow`, `n4_rules_beat_job`, `n4_inherit_false_drops_workflow`, `n4_matrix_beats_job`, `n4_rules_reference_flattened` (H1: a `!reference`d rules list carrying `variables:` in a pipeline fixture; `image:` with that name → `skip (unknown-value) $TAG is set by rules:variables (.gitlab-ci.yml:<l>)`).
  Planted: workflow names layered above job variables → `n4_job_variables_beat_workflow` red; `inherit:` filter skipped for workflow names → `n4_inherit_false_drops_workflow` red; rules not flattened through nested sequences → `n4_rules_reference_flattened` red. Size ≈ 0.
  files: crates/pin-gitlab-ci/tests/pipeline.rs · verify: V_GL && ZERO · check: `for t in row24_ row25_rules row25_workflow n4_job_ n4_rules_ n4_inherit_ n4_matrix_; do grep -q "fn $t" crates/pin-gitlab-ci/tests/pipeline.rs || exit 1; done` · depends: T30

- [x] V1c.T32: Rows 30, 31, 32, checkpoint L5 and run-time names in include paths (§G.2 group D).
  RED (pipeline unit): `row30_unsupported`, `row31_dollar_dollar`, `row32_interpolation`, `row31_include_path` (final L2: the include path gets the row-31 text inside the follow wrapper), `l5_map_local_glob_literal`, `l5_string_local_glob_expands` (guard), `include_path_run_time`.
  Planted: `render` back to `format!("unsupported expansion {t}")` → `row31_include_path` red; `Glob` expanded → `l5_map_local_glob_literal` red; `roots.rs` expanding `Glob` → `l5_map_local_glob_literal` red (its a.yml root check, M2). Size ≈ 0.
  files: crates/pin-gitlab-ci/tests/pipeline.rs · verify: V_GL && ZERO · check: `for t in row30_ row31_dollar row32_ row31_include l5_map l5_string include_path_run; do grep -q "fn $t" crates/pin-gitlab-ci/tests/pipeline.rs || exit 1; done` · depends: T31

- [x] V1c.T33: Rows 37, 38, 39, 48 and claim coverage of component targets (§G.2 group E).
  RED (pipeline unit): `row37_component_computed_host` (both forms; the 8443 port variant), `row37_component_host_unknown`, `row38_component_ci_file_variable`, `row38_component_settings_variable`, `row39_project_ref`, `row48_image_paths_inputs`, `claim_covers_include_targets` (M3, property: ∀ `PinTarget::Component` and `PinTarget::IncludeRef` from `discover` whose value (or project value) contains `$`, ∃ a use with the same file and line; mirrors `claim_covers_every_dollar_target`, l.702) and `claim_matches_image_paths` (M1, parity: ∀ explicit `PinTarget::Image` from `discover_with(extra)` whose value contains `$`, ∃ a use with `explicit == true` at its line; and no `explicit == true` use where discover gives another target).
  Planted: the root `component:` form dropped from `entry_uses` → `claim_covers_include_targets` red; the project/ref arm dropped → `claim_covers_include_targets` red; the image-paths claim order swapped → `claim_matches_image_paths` red; the include sink's CI-file test reads the job scope → `row38_component_ci_file_variable` red. Size ≈ 0.
  files: crates/pin-gitlab-ci/tests/pipeline.rs · verify: V_GL && ZERO · check: `for t in row37_component_computed row37_component_host row38_component_ci row38_component_set row39_ row48_ claim_covers_include claim_matches_image; do grep -q "fn $t" crates/pin-gitlab-ci/tests/pipeline.rs || exit 1; done` · depends: T32

### Join — acceptance, final review, close-out (on `v1c`)

- [x] V1c.T34: Acceptance sweep. Rebase `v1c` onto `main` if V1b has been merged (else note it): `git rebase --onto main 6b87cf2 v1c`, then `B` = `main`'s tip (Invariants; `6b87cf2` is not an ancestor of `main` after a squash, which is expected). Run GATE, NIX, BUILDS, LEGS, V_CORE, V_GL, V_HELM, V_TK, DRIFT (twice), DRIFT0, SNAP0, CARGO0, WIRE0, CORE0, LIB0, DISC0 (the ALLOW check runs inside WIRE0); re-plant every §E violation one at a time and record the red. Log: `/home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-26-v1c/acceptance.md` (not committed). Commit `--allow-empty`, body = the summary table (gate → result; §E row → red seen).
  files: none · verify: the gates above · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-26-v1c/acceptance.md` · depends: T33

- [x] V1c.T35: FINAL REVIEW (review card, Opus read-only: `model: "anthropic/claude-opus-5-5"`). The whole diff `$B..HEAD` against V §6.3–§6.6, §6.8 rows of the scope, D294, D319–D345, §C.1 and §E; re-derive two §G.2 rows (one of group A, one of group E) and five §G.3 rows by hand; check the carry-overs of §D.3 are complete. Output: `/home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-26-v1c/final-review.md` (not committed). Fixes are committed as `V1c.T35 fix: <ids>`; the rest goes to §L or the close-out's residuals.
  files: none · forbidden: any repository file (the reviewer) · verify: — · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-26-v1c/final-review.md` · depends: T34

- [x] V1c.T36: Spec close-out (docs only). Main spec (`docs/superpowers/specs/2026-11-09-pin-toolkit-design.md`): Status line; §12 rows D319–D346 (from §C, with the rationale and the rejected alternative; D346 is the T35 depth cap) and the `Dnnn amended` rows for review-driven changes (D294, D316, D323, D327, D332, D342, D344); §14.1 "V1c close-out" entry with §D.3's carry-overs and the residuals from T28/T35 (final review L4 complete). V spec (`docs/superpowers/specs/2026-11-12-variable-resolution-design.md`): §6.3 step 4 amended to GitLab's order (workflow:rules:variables between the top-level and the job's `variables:`; job `rules:variables` above the job's; matrix between; [W4], D324), §6.4/§6.6 texts as built (row 32 token text, L1), §6.8 rows 32 and 36 wording if main accepts L1/L2, an "As built (V1c)" note under §15.1 and §10 (the `predefined` unit, the Psych table frozen from Ruby 3.4.11 / Psych 5.2.2), §15.1 row 9 **Built** (pipeline unit; S-scenarios → V1d). The D328 deviation (block/multi-line frozen in `uses_of`, not in `read_binding`) is recorded in D328 and §14.1 (L12).
  files: the two spec files · verify: `git diff --stat HEAD~1` shows only the two spec files · check: `grep -q '^| D319 ' docs/superpowers/specs/2026-11-09-pin-toolkit-design.md && grep -q 'V1c close-out' docs/superpowers/specs/2026-11-09-pin-toolkit-design.md && grep -q '| 9 | V1c .*\*\*Built\*\*' docs/superpowers/specs/2026-11-12-variable-resolution-design.md && grep -q 'As built (V1c' docs/superpowers/specs/2026-11-12-variable-resolution-design.md` · depends: T35

## Design notes (not router tasks; read first)

### A. Motivation

#### A.1 Requirement

V §15.1 row 9: after V1b, a use whose value reads a predefined `CI_*` name, a definition in the hash form, a typed plain scalar, a `rules:variables` or `parallel:matrix` name, or an unmodelled `$` form fails with a generic text, and include entries with a computed component host are skipped by G1 (`skipped (templated host)`). V1c computes the §6.5 values offline from project facts (never the CI environment, VD22), with `$CI_REGISTRY_IMAGE` from the derived own registry path (VD60, VD67) and `$CI_REGISTRY` from its host part (VD72); it reads the remaining definition forms as GitLab reads them (§6.3, VD28); it skips what depends on run-time conditions (VD17, VD18) with the §6.8 texts; and it builds include-entry uses so that a component written as `$CI_SERVER_FQDN/g/p/name@1.2.0` can be resolved like a literal one (rows 37–39, S8). Everything is accepted at pipeline-unit level; nothing reaches the binary before V1d (L11).

#### A.2 Inventory at `$B` (6b87cf2)

| Piece | Where | Use in V1c |
|---|---|---|
| `Computed(BTreeMap<String, Result<String, Skip>>)`, `new`/`with`/`get` | `crates/pin-gitlab-ci/src/vars.rs:461-477` | gains `run_time` (T2) |
| `Binding { Def, Unreadable }` | `vars.rs:119-123` | `Raw` arm (T11) |
| `Defs::add` (frozen from `ScopeCtx` only, N3) | `vars.rs:173-193` | `add_with` sibling (T12) |
| `ScopeCtx { frozen, display }` (`display` dead, "L6" comment) | `vars.rs:136-141` | `display` read by row 25 (T14) |
| `read_binding` arms (non-null scalar, broken, else no string value) | `vars.rs:207-216` | hash arm (T13), typed check (T24) |
| `global_bindings` / `job_scope` (`inherit:variables`, job wins) | `vars.rs:226-239`, `:243-280` | workflow, rules, matrix names (T14, T15) |
| `Env { computed, orphan }`, `Env::new` | `vars.rs:284-296` | `include` sink (T16) |
| `compose`, `State`, budget `MAX_PARTS`/`MAX_BYTES` | `vars.rs:299-350` | `compose_all`/`compose_pair` (T17) |
| `expand` scope lookup (`Def`/`Unreadable`/computed/undefined) | `vars.rs:392-411` | `Raw` arm; include texts |
| `finish(value, gates)`; `unsupported_text(tok)` | `vars.rs:435-452`, `:455-457` | hook (e) after it (T18, T26); texts (T10) |
| lexer: `$$` → `Unsupported("$$")`, `$[[…]]`, `${…}` | `vars.rs:28`, `:66-101` | unchanged |
| `Inputs { computed }` (Default), `Inputs::new`; `Target { Image }` | `pipeline/mod.rs:56-73` | `image_paths` (T23); `Component`, `IncludeRef` (T27) |
| `uses_of`: frozen closure, ScopeCtx, job loop, own-scope loop, two `finish` sites | `pipeline/mod.rs:221-316` (sites l.259/264, l.290-291) | `outcome`/`settle` (T21); block frozen (T22); image-paths (T23); entry uses (T27) |
| `gates(built, scope)` | `pipeline/mod.rs:319-325` | unchanged; entry uses pass `[None; 3]` |
| `job_targets`, `file_targets(m)` | `pipeline/uses.rs:12-35` | `file_targets(m, extra)` (T23; claim order from discover, T23a, D340) |
| `IncTarget { Local, External(String), Invalid }` (label only, N3); `entry` | `pipeline/include.rs:13-20`, `:87-130` | `Glob` (T19); own reader (T20) |
| include `expand`, `local_targets`, `render` (own `unsupported expansion` text, final L2; D313 texts) | `include.rs:178-251` (l.231) | `glob_targets` (T19); shared texts (T25) |
| `IncTarget::Local` matches | `pipeline/merge.rs:89`, `pipeline/roots.rs:40` | `Glob` arm (T19; both call sites follow it with `glob_targets`, M2) |
| `Scalar { site, value, style, null, top, doc }`; `Scalar::is_false` | `pipeline/value.rs:36-44`, `:14-20` | read only |
| `Map` (no key sites), `Value` | `value.rs:24-75` | read only |
| `Site { file, line, span, verbatim, comment_ok }`; `Part`; `Leaf`; `Composed::tail`/`defs`; `Failed`; `NOT_VERBATIM` | `crates/pin-core/src/origin.rs:20-140`, `:196-197`, `:294` | read only (CORE0) |
| `git::Remote { host, port, path }` | `crates/pin-core/src/git.rs:33-38` | `Facts.origin` |
| `ProjectFiles::run_files`, `ProjectFile.text`, `MemFiles` | `crates/pin-core/src/files.rs:13-135` | pre-scan (T9) |
| `derive_own_path`, `OwnPathInputs`, `OwnPath` (reasons `own-path-api = false`, `<key> is not the primary GitLab host or bound in the global [hosts]`, step 2b `[hosts] registry`) | `crates/pin-core/src/policy/own_path.rs:18-97` | rows 85, 89 tests (T29) |
| `Ctx::own_registry_path() -> Result<String, String>` | `crates/pin-core/src/run.rs:952` | V1d fills `Facts.registry_image` from it |
| `ImagePaths` (`matches(&[PathSeg])`) | `crates/pin-core/src/plugin.rs:159-182` | `Inputs.image_paths` (T23) |
| G1: `is_component_path` (root `component`), C3b `include: - component:`, `parse_component_ref` (host with `$` → None) | `crates/pin-gitlab-ci/src/discover.rs:292-302`, `:452`, `:464` | visibility only for `is_component_path`, `is_include_mapping` (T23a, D340; DISC0); parity (T33) |
| G1: `resolve_component` → `skipped (templated host)` | `crates/pin-gitlab-ci/src/policy.rs:349-380` | untouched until V1d |
| pipeline tests: `render`, `frozen`, `check_with`, row tests, `claim_covers_every_dollar_target` | `crates/pin-gitlab-ci/tests/pipeline.rs:11-80`, `:702` | T29–T33 |

### B. Approach

#### B.1 Pieces

1. **Run-time switch** (T2): unlisted `CI_*`/`GITLAB_*` names read as `$X is set at run time` once `Computed` comes from facts.
2. **Psych reading** (T3a–T6b, T24): a hand-written port of Psych 5.2.2's plain-scalar typing, pinned by a table produced with Ruby; plain definitions whose reading differs from their text skip every use that reads them.
3. **Predefined values** (T7a–T8): `predefined::Facts` → `Computed`, the §6.5 table with every unknown text.
4. **Pre-scan** (T9): whole-word `CI_REGISTRY_IMAGE`/`CI_REGISTRY` in run files; V1d asks for the own path only then.
5. **Definition forms** (T10–T13): `Unsupported` texts, `Raw`, `add_with`, the hash form.
6. **Conditional names** (T14–T15): workflow, job rules and matrix names as `Unreadable`, layered in GitLab's order.
7. **Include sink and pair** (T16–T17): `Env.include`, `include_var`, `compose_pair`.
8. **Tail check** (T18, T26): hook (e) for rows 13 and 36.
9. **Include entries** (T19–T20, T25, T27): L5 literal globs, the entry reader, shared texts, the entry uses.
10. **One composition path, frozen forms, image-paths** (T21–T23).
11. **Acceptance** (T29–T33), sweep, review, close-out (T34–T36).

#### B.2 Shape of the diff

- New files: `crates/pin-gitlab-ci/src/psych.rs` (≈ 170), `crates/pin-gitlab-ci/src/predefined.rs` (≈ 85), `crates/pin-gitlab-ci/src/pipeline/entries.rs` (≈ 35).
- Changed files: `vars.rs` (≈ +200), `pipeline/mod.rs` (≈ +75), `pipeline/uses.rs` (≈ +8), `pipeline/include.rs` (≈ +15), `pipeline/merge.rs` and `pipeline/roots.rs` (≈ +5), `discover.rs` (two `pub(crate)`, T23a), `pipeline/load.rs` (a comment, T27), `lib.rs` (+2), `crates/pin-core/src/files.rs` (≈ +20); tests in the same files and in `tests/pipeline.rs`.
- No `Cargo.toml` or `Cargo.lock` change (CARGO0): no regex crate, so the Psych patterns are hand-matched.
- Untouched except the visibility of two functions (D340): policy.rs (G1's skip stays in the binary), run.rs, plugin.rs, origin.rs, pin-toolkit, pin-helm, snapshots, drift harness.

#### B.3 Lane disjointness

| Lane | Tasks | Files (exclusive) |
|---|---|---|
| 0 | T0–T2 | lib.rs, the three new files (empty), pipeline/mod.rs (one `mod` line), vars.rs (`Computed`) |
| P | T3a–T6b | psych.rs |
| Q | T7a–T9 | predefined.rs, crates/pin-core/src/files.rs |
| V | T10–T18 | vars.rs |
| I | T19–T20 | pipeline/include.rs, pipeline/merge.rs, pipeline/roots.rs, pipeline/entries.rs |
| M | T21–T23 (with T23a) | pipeline/mod.rs, pipeline/uses.rs, discover.rs (two `pub(crate)`, T23a) |
| serial | T24–T36 | as listed per task |

Cross-lane dependencies are all deferred to after Join 1: `typed` needs psych (T24), include.rs's shared texts need T10/T16 (T25), the live tail check needs T18 and T21 (T26), the entry uses need T16, T17, T20, T21 (T27). Lane M's `settle` takes `defs` from T21 on, so T26 is a one-line change.

#### B.4 Order inside a task

Read the files named in the task and in §A.2 first; write the RED tests; add the typed stub; see the red; implement; run the planted violations; run `verify:`; commit with the evidence. Lane implementers never edit a file outside their lane; a needed change elsewhere is reported to the orchestrator.

### C. Decisions (continue main spec at D319)

| # | Choice | Rationale | Rejected alternative, why |
|---|---|---|---|
| D319 | **`predefined::Facts` in pin-gitlab-ci (Q1).** `Facts { origin: Option<Remote>, gitlab_primary, gitlab_explicit, gitlab_hosts, registry_image }`, named and typed after V §5.3's `ProjectEnv` fields; `computed(&Facts) -> Computed`. V1d maps `ProjectEnv` → `Facts`. | Keeps WIRE0 strict (no run.rs/plugin.rs change) and the §6.5 table testable as a pure function (main Q1). | `ProjectEnv` in pin-core now: a run.rs/plugin.rs change in a milestone that wires nothing; a GitLab-shaped struct in pin-core before it has a caller. |
| D320 | **Pre-scan in pin-core `files.rs`, uncalled until V1d.** `names_registry_vars(&dyn ProjectFiles) -> bool`, whole words only (L6). | It runs over `ProjectFiles` before any plugin work, like V §5.4 step 2b; whole words keep `CI_REGISTRY_USER` from triggering an API read (S67 (d)). | A bare substring (V §10 planted list: L6); placing it in pin-gitlab-ci (pin-core's run would need the plugin to decide whether to ask for the own path). |
| D321 | **`Computed` run-time switch.** Listed entries first; then, with `run_time`, `CI_*`/`GITLAB_*` → `$X is set at run time`; `Computed::new()` unchanged. | §6.5's last rule; V1b's tests and `Computed::new()` users keep their meaning (D294 kept signature). | A fixed list of run-time names (incomplete by construction; GitLab adds names every release). |
| D322 | **§6.5 as written, offline.** The server entry is the `gitlab_hosts` entry whose host equals the origin host, else the primary only when explicit, else unknown (VD23); project values need the origin on that host; `CI_SERVER_FQDN`/`CI_SERVER_URL` carry the port when ≠ 443 and no relative root (D48); the dependency-proxy server always carries the port. | Matches [W1] (`gitlab.example.com:8080`, `$CI_SERVER_HOST:$CI_SERVER_PORT`) and [W2] (`host_port`, `full_path.downcase`). Disagreement recorded: [W3] adds `relative_url_root` to `CI_SERVER_FQDN` and `CI_SERVER_URL`; the docs omit it; offline pin cannot know it (D48) → §J. | Assuming gitlab.com (VD23); reading `CI_SERVER_*` from the environment (VD22). |
| D323 | **Registry values from `registry_image` only.** `CI_REGISTRY_IMAGE` = `registry_image`; `CI_REGISTRY` = `registry.gitlab.com` on gitlab.com, else the `host[:port]` part of a known `registry_image`, else `self-managed registry host`; `None` (not looked up) → `own registry path unknown (not looked up)`. Precondition (final N4): `CI_REGISTRY` is unknown whenever the server is unknown, even when `registry_image` is known (the safe side: `predefined.rs` asks the server first). | VD60/VD67/VD72; [W2]: `CI_REGISTRY = registry.host_port`, `CI_REGISTRY_IMAGE = "#{host_port}/#{full_path.downcase}"`, so the host part of the image path is `CI_REGISTRY`. | Reading `CI_REGISTRY` from the environment (VD22, D192); guessing `registry.<host>`. |
| D324 | **GitLab's precedence (Q2).** Low → high: computed, top-level `variables:`, `workflow:rules:variables`, job `variables:`, `parallel:matrix`, job `rules:variables`. `inherit:variables` filters top-level and workflow names together. V §6.3 step 4 is amended (T36). | [W4] docs: "1. rules:variables in the job. 2. variables in the job. 3. workflow:rules:variables. 4. Default variables at the top level"; source agrees (`chain/seed.rb` merges workflow over root; `seed/build.rb` `inherit_yaml_variables(from: root_variables, …)` then rules over yaml). [W5]: matrix values deep-merge over job variables. | V §6.3 step 4 as written (workflow above job variables): skips uses GitLab resolves from the job's own definition (N4). |
| D325 | **Conditional and matrix names are `Unreadable`.** `$X is set by rules:variables (f:l)` (unknown-value; first rule's value position; omitted for a non-scalar value) for job and workflow rules; for a `!reference`d rule the position is the referenced file and line (N9); `$X comes from parallel:matrix` (policy). | VD17 (value depends on run-time conditions → not known before run time), VD18 (one site, several values → the tool's rules leave it alone). | Treating the first rule's value as the definition (wrong whenever the rule does not match). |
| D326 | **Hash form.** The `value:` scalar is the definition site; `expand: false` (a false plain scalar) with `$` → `Unreadable(policy)` (row 21), without `$` → `Raw` (row 22); `options:` → frozen via `add_with` (own reason beats the conditional-file reason); missing/null/non-scalar `value:` → `$X has no string value`; the same reading at every level. | [W7]: `ComplexVariable` reads `value`, `expand`, `options` (value must be one of the options); `expand: false` keeps `$` literal, which pin's edit cannot honour. GitLab allows `options:`/`description:` only at top level and reads a missing `value:` as `""`; pin does not validate GitLab's schema (L6, L7). | Skipping every hash definition (loses row 22); validating the level (no use: GitLab rejects the file anyway). |
| D327 | **Typed plain scalars via a Psych port.** `psych.rs` reproduces Psych 5.2.2 `ScalarScanner#tokenize` (strict_integer false) and Ruby `to_s`; a plain definition value (also a hash `value:`) whose reading differs → `unquoted <t> is read by GitLab as <r> (quote it)`; date/time/null readings → `unquoted <t> is a YAML <what>, which GitLab rejects (quote it)`; class policy. | VD28; [W8]: GitLab loads with `YAML.safe_load(permitted_classes: [Symbol])`, so Date/Time raise and the file is rejected; `SimpleVariable` takes `to_s`. Verified with Ruby 3.4.11 (§G.3). | The YAML 1.2 core schema (GitLab uses Psych's 1.1 rules: `010` = 8, `1:20` = 4800); a regex crate (CARGO0). |
| D328 | **Block and multi-line definitions frozen in `uses_of`'s frozen closure.** Block style, or a source span with `\n`. | Row 34; the closure already has the file texts (`built.models`), so `Scalar` needs no new field (D294). Recorded deviation (T0 L12, T36): D294 lists block and multi-line values as `read_binding` arms; they are frozen in `uses_of` instead, because `read_binding` has no file text and `verbatim = None` does not tell a multi-line value from one with escapes. The effect is the same (a `frozen` skip at every use that reads the definition); accepted at T28 and T35. | A `Scalar.multiline` field (changes V1b's single construction site for one row). |
| D329 | **`unsupported_text` owns every `$`-form text** (rows 30–32), and include paths use it (final L2). Row 32 inserts the token: `$[[ inputs.x ]] interpolation (step 2)` (L1). | One wording for every sink; the row-30 text already shows its token. | Literal `$[[ … ]]` (the user cannot see which token). |
| D330 | **One composition path** (final L2). `outcome` = `settle(compose, gates)`, `settle` = `finish` then the tail check; entry uses call `settle` directly. | The tail check (hook (e)) runs at every use by construction. | Calling `tail_check` at each site (the V1b L2 smell again). |
| D331 | **Tail check** (hook (e)). Computed tail → `the reference ends in $X (computed; nothing to edit)` (row 13); literal tail not written verbatim and not frozen → `edit site has escapes` (row 36); both policy; a frozen tail is left to V1d (V §5.4 step 3). | Rows 13 and 36 are use-level skips; the frozen exemption keeps row 34's reason (a block scalar is not verbatim either). | Using `origin.rs`'s `NOT_VERBATIM` text (differs from the spec row; pin-core untouched, L2). |
| D332 | **Include-entry uses.** Own reader (N3) over every merged file's config document: root `component:` (C3) and `include:` items' `component:` (C3b), and `project:` + `ref:` pairs, only with `$`; component composes in the include sink, project/ref through `compose_pair` (`@` = `Part::Computed`, the edit lands in `ref`, V §5.5); no gate; context `key <top>`; `Target::Component`/`IncludeRef`. | A7, rows 37–39, VD26 (written prefix kept); [W9]: `$CI_SERVER_FQDN` in components is documented. Literal entries stay with G1 until V1d (L9). | Reusing `IncTarget::External` (label only, N3); gating by D301 (the use would skip itself). |
| D333 | **Include sink in `Env`** (hook (d)). `Env.include: Option<&Map>`: `%NAME%` lexed, the empty scope, missing names → `include_var` (CI-file → policy; else unknown-value); `render` wraps the same texts (T25). | §6.6 texts once (D313); [W9] docs list project predefined variables and exclude global/job variables; source (`builder.rb` `config_variables`) passes all project predefined values, docs narrower: pin follows the source (every §6.5 name works in includes). | A second expander in entries.rs (duplicates `expand`, D294 says extend `Env`). |
| D334 | **Image-paths uses** (row 48). `Inputs.image_paths`; `file_targets` adds image-paths matches with `$` (explicit); D308's scope gives `include:` the global scope. | V §6.4 (D65): "as image; job scope if inside a job; else global scope". | A separate loop (duplicates the D308 scope). |
| D335 | **Map-form `local:` with `*` and `$` is globbed literally** (checkpoint L5). `IncTarget::Glob`; the string form still expands first. | [W10] `mapper.rb` order: Normalizer expands string entries, LocationExpander globs, VariablesExpander expands hash entries after the glob. | Expanding first (pin follows files GitLab never includes). |
| D336 | **Pipeline-unit acceptance only; zero drift** (L11). S-scenarios move to V1d; discover.rs untouched except two visibilities (D340, which supersedes this row's discover.rs part). | D295; the claim property (T33) covers G1's component targets. | Making `parse_component_ref`/`is_component_path` `pub(crate)` (not needed: the reader reads the config value). |
| D337 | **Build-up markers.** Item-level `#[cfg_attr(not(test), allow(dead_code))] // build-up: V1c.Tn`, all gone at T27 (grep check). | Lanes deliver unused-yet code without warnings, and the check proves the allowance does not outlive the wiring (as D314). | A crate-wide allowance (hides real dead code). |
| D338 | **Skip classes.** unknown-value: run-time names, unknown §6.5 values, `rules:variables`, include settings variables, no string value (V1b); policy: typed scalars, `expand: false` with `$`, matrix, rows 13 and 36, `$`-forms, include CI-file variables; frozen: options, block/multi-line, conditional file (V1b). | P §10.6: unknown-value = not known before run time; policy = the tool's rules leave the form alone; frozen = a definition the tool must not edit. | One class for every new skip (loses the reason grouping of V1d's report). |
| D339 | **Server entry tie-break (L4; orchestrator decision).** `gitlab_hosts` is a `Vec` in config order. Among the entries whose host equals the origin host, an entry with an explicit port beats a bare host; then the first in config order. | A repo can widen the list (VD47), so the choice must not depend on set order; the operator's order decides, deterministically. | BTreeSet order (a repo entry silently changes `CI_SERVER_FQDN`'s port); "use the primary, else ambiguous" (a new error text, and it overrides the operator's order). |
| D340 | **Claim-order predicates shared (M1, L10; orchestrator decision).** `discover.rs`'s `is_include_mapping` and `is_component_path` become `pub(crate)` (visibility only, T23a). `uses.rs` `file_targets` follows discover's claim order with them, `image_kind` and `script::helm_targets`, so image-paths never claim what discover claims (parity T33). LIB0 and DISC0 name exactly these two functions. | One source of truth for the claim order; a copy in uses.rs could drift from discover.rs without a failing test. | Re-implementing the predicates in uses.rs (two copies); leaving discover.rs untouched (the parity would then rest on a convention). |
| D341 | **Entry rules flattened (H1).** `rule_bindings` walks `rules:` through nested sequences at any depth and reads the `variables:` of each map, because GitLab's `Entry::Rules#value` is `[super].flatten` (`entry/rules.rb`; `workflow:` uses it too). A `!reference`d rules list is therefore a rule list. `parallel:matrix` is not flattened (GitLab validates `array_of_hashes`). | VD17: a `variables:` inside a referenced rule still runs; reading only top-level maps is the unsafe direction. | Reading only `Value::Map` items (drops the referenced rules' `variables:`: the H1 case). |
| D342 | **Walk bounds (H2).** Every new walk over `Value` is bounded: names are deduplicated with a set; a map or row already seen (same `Rc`) is skipped, so an alias is read once; `Defs::add_with` looks up the index before it runs `ctx.frozen`; `job_scope` runs once per job (memo in `uses_of`) and the global scope once per pipeline for targets outside a job (T35 L2). T28 (H1, H2, M2): the `rules:` and `matrix:` bindings are memoised per pipeline by the list's `Rc` address (`ListMemo` holds the `Rc`, so no `Value` change), and a `variables:` map shared by rules is read once; include entries are deduplicated by their scalar sites (a component by its scalar, a pair by both) before the compose; every token of a composition is charged against D316's budget, including `$$` and failing names (see D316 amended). T35: an include-sink reason is built once per composition (L1), and a definition chain is capped at 64 levels (D346). **Restated bounds (T28 L4, final review):** the walks cost the distinct data of the pipeline plus one copy of the names per job, so H1 is **quadratic** in the input (jobs × names), not linear; the frozen closure and `typed` are not once per definition: both are bounded by the `bindings_of` reads (which are already per job), the closure reruns while a definition is still unfrozen (D294 kept `def_frozen_upgrade`: a later pipeline may freeze it), `typed` runs on every `read_binding`, and a frozen definition never reruns. §K R7 states each bound; `steps::budget` tests pin the cost. | V1b T27 H1: alias DAGs make the logical size N×M, and per-target recomputation multiplies it again. | A global visited set over the whole document (a walk of its own); caching by `Value` address (needs `Value` changes, D294); "once per definition" for the closure (breaks the cross-pipeline upgrade of row 42). |
| D343 | **Gates name every file and the base (L5; orchestrator decision).** `ZERO` includes DRIFT0 and DISC0. `ALLOW` is the crate allowlist; WIRE0 checks every changed crate file against it (after `git add -N crates`), and CORE0 allows only `files.rs` in pin-core. `$B` = `6b87cf2`, a named commit: a squash merge of V1b would make `--grep` or `merge-base` return a pre-V1b commit. After the rebase onto `main` at T34, `B` = `main`'s tip. | A zero-drift gate that does not see an edit outside its list proves nothing; a squash merge would otherwise turn the base into the wrong commit. | `merge-base HEAD main` (wrong after a squash); per-lane gates only (no check at the join). |
| D344 | **Plain values with line breaks (N1).** A plain value containing `\n` with at most 5 characters reads `Reading::Unsure`, a policy skip: `unquoted <t> has a line break; GitLab may read it differently (quote it)`. Psych's String branch also matches `/\n/` with line anchors, so the reading is not known without its regex. | Conservative: such a value is never edited silently; the common case (a longer folded or multi-line plain value) reads Same. | A Rejected text (wrong: it is a string); an exact emulation of Psych's line-anchored regex (more code than the risk). |
| D345 | **Roots follow the literal glob (M2).** `roots.rs` treats `IncTarget::Glob` as `merge.rs` does: `glob_targets`, no expansion. | D335 applied in one more module; roots and merge must agree on the file set (a file merged literally is not a root). | `local_targets` in roots.rs (roots and merge disagree: a file neither a root nor included). |
| D346 | **Expansion depth cap 64 (T35 M1).** `expand` fails a composition that nests more than 64 definitions: `variable expansion too deep: more than 64 nested definitions (at $NAME)` (class `unknown-value`; `$NAME` is the definition at which the cap was reached). Checked before the recursive call, so a chain never reaches the thread's stack limit. | A hostile-input cap like D316: with D316's per-token charge a chain `X0: "$X1"`, …, `X8999: …` is still 9 000 deep, and one recursion per link aborted the process (`thread has overflowed its stack`; debug at 5 000 links on 8 MB, release at 9 000 on a 2 MB thread). `composed` (`defs`, `tail`, `text`) and `Drop` recurse to the same depth. Real configurations nest a handful of levels. Test `compose_chain_depth_capped` (10 000 links on a 512 KiB thread). | A larger cap (stack-dependent, a margin V1d's threads could lose); an iterative `expand` (a rewrite of D294's kept `compose`); letting D316's part budget bound the depth (10 000 deep still overflows). |

#### C.1 GitLab sources (fetched 2026-11-26)

Fetched with `web_fetch`; pages over its 50 KB limit (`doc/ci/yaml/_index.md`, `app/models/project.rb`) were downloaded with curl into the worktree's `.tmp/` and read there (deleted after planning).

- [W1] Predefined variables, values and availability (all §6.5 names "Pre-pipeline"): https://docs.gitlab.com/ci/variables/predefined_variables/ (raw: https://gitlab.com/gitlab-org/gitlab/-/raw/master/doc/ci/variables/predefined_variables.md). `CI_SERVER_FQDN` "For example `gitlab.example.com:8080`"; `CI_REGISTRY` "`<host>[:<port>]` … Only available if the container registry is enabled"; `CI_REGISTRY_IMAGE` "`<host>[:<port>]/<project_full_path>`"; `CI_DEPENDENCY_PROXY_SERVER` "`$CI_SERVER_HOST:$CI_SERVER_PORT`"; `CI_PROJECT_PATH_SLUG` "lowercased, shortened to 63 bytes, and with everything except 0-9 and a-z replaced with -. No leading / trailing -".
- [W2] https://gitlab.com/gitlab-org/gitlab/-/raw/master/app/models/project.rb: `predefined_ci_server_variables`, `predefined_project_variables`, `container_registry_variables` (`CI_REGISTRY = registry.host_port`, `CI_REGISTRY_IMAGE = container_registry_url` = `"#{host_port}/#{full_path.downcase}"`), `dependency_proxy_variables` (`host_with_port`, `root_ancestor.path.downcase`, `namespace.full_path.downcase`), `CI_TEMPLATE_REGISTRY_HOST = 'registry.gitlab.com'`.
- [W3] https://gitlab.com/gitlab-org/gitlab/-/raw/master/config/settings.rb (`build_server_fqdn`: host + `:port` unless standard + `relative_url_root`; `build_gitlab_url`) and https://gitlab.com/gitlab-org/gitlab/-/raw/master/config/initializers/1_settings.rb (`relative_url_root`, registry `host_port`).
- [W4] Precedence: https://docs.gitlab.com/ci/variables/#cicd-variable-precedence; source https://gitlab.com/gitlab-org/gitlab/-/raw/master/lib/gitlab/ci/pipeline/chain/seed.rb, `lib/gitlab/ci/pipeline/seed/build.rb` (`calculate_yaml_variables!`, rules variables merged over yaml variables), `lib/gitlab/ci/variables/helpers.rb` (`merge_variables`: new wins). `workflow:rules:variables`: https://docs.gitlab.com/ci/yaml/#workflowrulesvariables ("the workflow variable takes precedence" over a top-level default).
- [W5] `parallel:matrix`: https://docs.gitlab.com/ci/yaml/#parallelmatrix; source `lib/gitlab/ci/config/normalizer.rb` (matrix variables deep-merged over the job's).
- [W6] `rules:variables`: https://docs.gitlab.com/ci/yaml/#rulesvariables.
- [W7] Hash form: https://gitlab.com/gitlab-org/gitlab/-/raw/master/lib/gitlab/ci/config/entry/variable.rb (`SimpleVariable` `to_s`; `ComplexVariable` value/description/expand/options), `entry/root.rb` (`%i[value description expand options]`), `entry/processable.rb` (`%i[value expand]`); docs https://docs.gitlab.com/ci/yaml/#variablesdescription, #variablesvalue, #variablesoptions, #variablesexpand.
- [W8] Typed values: https://gitlab.com/gitlab-org/gitlab/-/raw/master/lib/gitlab/config/loader/yaml.rb (`YAML.safe_load(…, permitted_classes: [Symbol], permitted_symbols: [], aliases: true)`); Psych v5.2.2 https://raw.githubusercontent.com/ruby/psych/v5.2.2/lib/psych/scalar_scanner.rb (`tokenize`, `INTEGER_LEGACY`, `FLOAT`, `TIME`); verified with Ruby 3.4.11 (§G.3).
- [W9] Include variables: https://docs.gitlab.com/ci/yaml/includes/#use-variables-with-include ("You cannot use variables defined in jobs, or in a global variables section"); source `lib/gitlab/ci/variables/builder.rb` `config_variables`; components: https://docs.gitlab.com/ci/components/ (`component: $CI_SERVER_FQDN/my-org/security-components/secret-detection@1.0.0`).
- [W10] `lib/gitlab/ci/config/external/mapper.rb` order (Normalizer, Filter, LocationExpander, VariablesExpander): cited from the V1b checkpoint review L5; not re-fetched for V1c (§J).

### D. Behaviour

#### D.1 Nothing user-visible changes

`evaluate` is not called by the binary (D295). New `pub` items (`predefined`, `Inputs.image_paths`, `Target` variants, `names_registry_vars`, `Computed::with_run_time`) are API additions with no caller outside tests.

#### D.2 Why output cannot drift

- WIRE0: run.rs, plugin.rs, pin-toolkit, pin-helm byte-identical; CORE0: pin-core changes only in files.rs (a new free function).
- LIB0: discover.rs and policy.rs (G1's `skipped (templated host)`) byte-identical.
- SNAP0, DRIFT0, DRIFT at every join and at T34.

#### D.3 Carry-overs

- **To V1d:** map `ProjectEnv` → `Facts` (D319); call `names_registry_vars` and, when true, `Ctx::own_registry_path()` into `Facts.registry_image` (D320); `Computed` from `predefined::computed`; replace G1's `skipped (templated host)` by the entry uses (both forms) and amend V §16 C3b; the S-scenarios S6, S8, S9, S13, S26, S50 (`--own-path-api`), S65 (one verbose note per run, PD50, no trust warning), S67 (a), (c), (d); frozen tails (V §5.4 step 3) including row 34; the row-36 text vs `origin.rs` `NOT_VERBATIM` (L2); literal include entries through the model (L9); **fill `Inputs.image_paths`** from the plugin's `image-paths` settings (D334; nothing outside tests sets it today, final L4 (a)).
- **To V1d (plan-review carry-overs):** the pre-scan scope (L10: run files plus the context files reached by includes, or a re-scan after the merge); computed component hosts get the same host and credential trust as literal ones (N8); newer predefined names stay run-time until V1g (N5); the claim and report join by kind: V1b prints `IMAGE`/`SERVICE` for job uses and `image`/`service` for own-scope uses, and since T35 L3 the image-paths uses print `image` (the `IMAGE` const of `lib.rs`), so V1d joins on one spelling (L9, final L4 (b)); `Facts.gitlab_hosts` keeps config order (D339).
- **To V1d (final review N5, N6, T28 residuals):** apply `typed` to the `ref:` scalar of an entry use, or skip it (a typed plain `ref: 1.20` beside a `$` project reads as Float `1.2` in GitLab; the use text says `…@1.20`; N5); entry uses and discover pair the first `project:`/`ref:` of a duplicated key, while the model takes the last (D299), so claim and use can sit on different lines for such a file (N6, with the claim join); `tail_check` depends on root order, because `Defs` is shared across pipelines and row 42 may freeze a definition in a later pipeline (T28 L3): settle after the loop in `evaluate`, or accept (both outcomes are non-edits, only the reason differs); `Defs` shared across pipelines is the same cause.
- **To V1e-1:** following `project`/`component` (D301 stays); downstream `X`'s `CI_REGISTRY_IMAGE` text (V §6.3); `project:` includes without `ref:` (L12; V §6.1 reads the default branch, `ref=HEAD`, only when V1e-1 follows the file over the API, V §15.1 row 11, and V1d reads no external file; V1d only groups the uses the model has).
- **To V1g:** README texts: rows 13, 14, 21, 23, 24, 25, 31–34, 36, 38 and the §6.5 unknown texts; the `$$` text of an `include:` path (final N1 of T28: GitLab's include expansion has no `$$` escape, so `$$ escape (not modelled)` names the wrong reason; the use is skipped either way; say `$$` in include: when the README texts are written).
- **Fixed in T35, no carry-over:** the stack-overflow chain (M1, D346), `include_var` per failing token (L1), the global scope per image-paths target (L2), the `IMAGE` kind (L3) and the H2 budget tests (the map pointer skip is an equivalent mutant, §E).

### E. Scenario coverage

| # | Scenario / property | Check (task) | Planted violation → red |
|---|---|---|---|
| row 13 | computed tail → nothing to edit | `tail_computed` (T18), `settle_applies_tail_check` (T26), `row13_computed_tail` (T29) | no frozen-safe `defs` / tail check off → red |
| row 14 | run-time `CI_*` | `computed_run_time_fallback` (T2), `row14_run_time` (T29) | `starts_with("CI")`; switch off → red |
| row 15 | undefined non-CI name | `image_sink_unchanged` (T16), `row15_undefined` (T29) | — (guard: V1b text) |
| row 21 | `expand: false` with `$` | `hash_expand_false_dollar` (T13), `row21_…` (T30) | case-sensitive `expand` → red |
| row 22 | `expand: false` literal | `compose_raw_is_literal` (T11), `hash_expand_false_literal` (T13), `row22_…` (T30) | `Raw` lexes → red |
| row 23 | `options:` frozen | `add_with_own_beats_ctx` (T12), `hash_options_frozen` (T13), `row23_…` (T30) | `ctx` reason first → red |
| row 24 | matrix | `matrix_names`, `matrix_over_job_under_rules` (T15), `row24_matrix` (T31) | matrix before job vars → red |
| row 25 | rules / workflow rules | `rules_variables_conditional`, `precedence_order`, `rules_variables_nested_reference` (T14), `row25_…`, `n4_rules_reference_flattened` (T31) | V's step-4 order; nested sequences not read → red |
| N4 | ∀ adjacent layers, higher wins (D324) | `precedence_order` (T14), `n4_*` (T31) | workflow above job; inherit skips workflow → red |
| row 30 | `${X:-y}` | `unsupported_texts` (T10), `row30_unsupported` (T32) | — (guard) |
| row 31 | `$$` (image and include path) | `unsupported_texts`, `compose_dollar_dollar` (T10), `row31_*` (T32) | `render` own text → red |
| row 32 | `$[[ … ]]` | `unsupported_texts` (T10), `row32_interpolation` (T32) | `starts_with("$[")` → red |
| row 33 | typed plain scalar; ∀ §G.3 row: Same ⇔ Ruby `to_s` = text | `psych_*` (T3a–T6b), `typed_plain_skips`, `typed_same_reads` (T24), `row33_…` (T30) | case-sensitive words; octal as decimal; fixed range < 1e16; style ignored → red |
| row 34 | block / multi-line frozen | `block_definition_frozen` (T22), `row34_block_frozen` (T30) | Block only; no frozen exemption → red |
| row 35 | no string value | `hash_plain_value` (T13), `row35_…` (T30) | — (guard: V1b text) |
| row 36 | escapes | `tail_escapes` (T18), `row36_escapes` (T30) | frozen exemption removed → red |
| row 37 | computed component host, both forms; unknown host | `entries_both_component_forms` (T20), `entry_uses_built` (T27), `row37_*` (T33) | gate passed → red |
| row 38 | CI-file / settings variable in include | `include_sink_texts` (T16), `row38_*` (T33) | no percent lexing; job scope read → red |
| row 39 | `{project}@{ref}`; ∀ (p, r): text = p + `@` + r | `compose_pair_text_property` (T17), `entries_project_pair` (T20), `row39_project_ref` (T33) | no `@` leaf → red |
| row 48 | image-paths under `include.*.inputs.*` | `image_paths_use_global_scope` (T23), `row48_…` (T33) | `explicit` false → red |
| row 67 | `$CI_REGISTRY_IMAGE/app:1.2` known / unknown | `registry_known_self_managed`, `registry_unknown` (T8), `row67_*` (T29) | `CI_REGISTRY` from server host; reason dropped → red |
| row 85 | own-path-api off (VD67) | `registry_unknown` (T8), `row85_…` (T29) | reason dropped → red |
| row 89 | `[hosts] registry`, offline (VD72) | `row89_hosts_registry` (T29) | wrong lower-casing → red |
| row 90 | `$CI_REGISTRY` known / unknown | `registry_known_self_managed`, `registry_prefix_property` (T8), `row90_*` (T29) | `CI_REGISTRY` from server host → red |
| §6.5 | table total; URLs consistent; slug shape | `table_is_total`, `url_consistency`, `slug_property`, `server_values_*`, `unknown_server`, `unknown_project` (T7a–T8) | FQDN always with port; primary without explicit → red |
| VD72/L6 | pre-scan whole names | `prescan_*` (T9) | bare substring → red |
| final L2 | one composition path; shared texts | T21 evidence (`finish(` once), T25 evidence, `row31_include_path` (T32) | `render` own text → red |
| ckpt L5 | map-form glob literal | `map_local_glob_is_literal`, `glob_targets_no_expansion` (T19), `l5_*` (T32) | `Glob` for the string form; `Glob` expanded → red |
| claim | ∀ `Component`/`IncludeRef` target with `$` ∃ use at its line (M3) | `claim_covers_include_targets` (T33) | root form or project/ref arm dropped → red |
| claim order | ∀ explicit image-paths target ∃ use; no conflicting target (M1, D340) | `claim_matches_image_paths` (T33), `image_paths_claimed_by_discover_order` (T23) | claim order swapped → red |
| H2 | alias fan-out linear, per job and per definition | `rule_bindings_alias_fanout_linear` (T14), `matrix_alias_fanout_linear` (T15), `entry_uses_alias_fanout_linear` (T20), `typed_and_frozen_once_per_definition` (T24), `rule_bindings_nested_alias_linear`, `shared_variables_budget_linear` (T35) | list pointer skip removed → `rule_bindings_nested_alias_linear` red; frozen closure before the index lookup → `shared_variables_budget_linear` red (budget 29 000; clean ≈ 24 500, plant ≈ 34 500); map pointer skip removed → **equivalent mutant**, no test red: the output is the same and the walk costs the same (the list skip still walks each list once, and `seen_vars` dedupes a repeated `variables:` map) |
| M1 | variable-definition chains bounded (D316) | `compose_chain_depth_capped` (T35): 10 000 links on a 512 KiB thread; reason `variable expansion too deep: more than 64 nested definitions (at $X64)` | cap removed → stack overflow (abort) |
| L1 | one include-sink reason per composition | `include_var_once_per_composition` (T35) | reason built per token → budget red |
| L2 | image-paths non-job targets share one global scope | `global_scope_once_per_pipeline` (T35) | scope rebuilt per target → budget red |
| L3 | image-paths kind is `IMAGE` | `image_paths_kind_is_image_const` (T35) | literal `"IMAGE"` (upper case) → red |
| M2 | roots map `Glob` literally (D345) | `roots_map_glob_literal` (T19), `l5_map_local_glob_literal` (T32) | roots expand → red |
| N1 | line-break plain value (D344) | `psych_newline_unsure` (T3b), `typed` arm (T24) | newline rule dropped → red |
| zero drift | binary unchanged | DRIFT, DRIFT0, SNAP0, WIRE0, CORE0, LIB0, DISC0 (every task, T34) | (gates of V1b; re-run at T34) |

### F. Snippets

#### F.1 Module docs (T1)

- `psych.rs`: `//! Psych 5.2.2's reading of a plain YAML scalar, as GitLab's YAML.safe_load sees it (VD28, D327).`
- `predefined.rs`: `//! The §6.5 predefined values, derived offline from project facts; never from the CI environment (VD21–VD23, VD60, VD72).`
- `pipeline/entries.rs`: `//! Include-entry uses: component and project/ref scalars that contain `$`, with their sites (rows 37–39, N3, D332).`

#### F.2 `Computed` (T2)

```rust
#[derive(Clone, Debug, Default)]
pub struct Computed {
    values: BTreeMap<String, Result<String, Skip>>,
    run_time: bool,
}

impl Computed {
    // new() and with(name, value) unchanged (with inserts into `values`).
    /// Unlisted `CI_*` and `GITLAB_*` names read as set at run time (§6.5, D321).
    pub fn with_run_time(mut self) -> Self {
        self.run_time = true;
        self
    }
    pub fn get(&self, name: &str) -> Option<Result<String, Skip>> {
        if let Some(v) = self.values.get(name) {
            return Some(v.clone());
        }
        let run_time = self.run_time && (name.starts_with("CI_") || name.starts_with("GITLAB_"));
        run_time.then(|| Err(Skip::new(ReasonClass::UnknownValue, format!("${name} is set at run time"))))
    }
}
```

#### F.3 `predefined.rs` (T7, T8)

```rust
/// §6.5's inputs, named after V §5.3 `ProjectEnv` (D319). V1d fills it.
#[derive(Clone, Debug, Default)] // drop Clone/Debug if `Remote` lacks them (§K R3)
pub struct Facts {
    pub origin: Option<Remote>,                      // pin_core::git::Remote
    pub gitlab_primary: String,                      // host[:port]; type as in V §5.3
    pub gitlab_explicit: bool,
    pub gitlab_hosts: Vec<String>, // config order (D339)              // host[:port]
    pub registry_image: Option<Result<String, String>>, // Ctx::own_registry_path(); None = not looked up
}

struct Server { host: String, port: Option<u16> } // None = 443

/// "h" | "h:443" → (h, None); "h:8443" → (h, Some(8443)).
fn entry(e: &str) -> Server;
fn server(f: &Facts) -> Result<Server, String> {
    let by_origin = f.origin.as_ref()
        .and_then(|o| {
            // D339: an explicit port beats a bare host; then config order (min_by_key keeps the first)
            f.gitlab_hosts.iter().map(|e| entry(e)).filter(|s| s.host == o.host).min_by_key(|s| s.port.is_none())
        });
    match by_origin {
        Some(s) => Ok(s),
        None if f.gitlab_explicit => Ok(entry(&f.gitlab_primary)),
        None => Err("GitLab host not configured".into()),
    }
}
fn project<'a>(f: &'a Facts, s: &Server) -> Result<&'a str, String> {
    match &f.origin {
        None => Err("no origin remote".into()),
        Some(o) if o.host == s.host => Ok(&o.path),
        Some(_) => Err(format!("origin is not on {}", s.host)),
    }
}
fn unknown(name: &str, why: &str) -> Skip {
    Skip::new(ReasonClass::UnknownValue, format!("${name} cannot be computed here ({why})"))
}
pub fn computed(f: &Facts) -> Computed {
    let s = server(f);
    let p = s.as_ref().map_err(Clone::clone).and_then(|s| project(f, s).map(str::to_owned));
    // url = "https://" + host + (":" + port if Some); fqdn = host + (":" + port if Some);
    // hp = host + ":" + port.unwrap_or(443).
    // Rows (value ← inputs): CI_SERVER_HOST host; CI_SERVER_PORT port|443; CI_SERVER_PROTOCOL https;
    // CI_SERVER_URL url; CI_SERVER_FQDN fqdn; CI_API_V4_URL url + "/api/v4";
    // CI_DEPENDENCY_PROXY_SERVER hp; CI_PROJECT_PATH p; CI_PROJECT_NAME last seg;
    // CI_PROJECT_NAMESPACE p without last seg; CI_PROJECT_ROOT_NAMESPACE first seg;
    // CI_PROJECT_PATH_SLUG slug(p); CI_PROJECT_URL url + "/" + p;
    // CI_DEPENDENCY_PROXY_GROUP_IMAGE_PREFIX hp + "/" + lower(root) + "/dependency_proxy/containers";
    // CI_DEPENDENCY_PROXY_DIRECT_GROUP_IMAGE_PREFIX hp + "/" + lower(namespace) + same suffix;
    // CI_TEMPLATE_REGISTRY_HOST "registry.gitlab.com"; CI_DEFAULT_BRANCH Err("a project setting");
    // CI_REGISTRY, CI_REGISTRY_IMAGE as below. Each Err(why) → unknown(name, why); server error first.
    // .with_run_time() last.
}
/// lowercase; every byte outside [0-9a-z] → '-'; first 63 bytes; trim '-' ([W1]).
fn slug(path: &str) -> String;

// T8
let registry = match (&s, &f.registry_image) {
    (Ok(s), _) if s.host == "gitlab.com" => Ok("registry.gitlab.com".to_owned()),
    (_, Some(Ok(p))) => Ok(p.split('/').next().unwrap_or(p).to_owned()),
    _ => Err("self-managed registry host".to_owned()),
};
let image = match &f.registry_image {
    Some(Ok(p)) => Ok(p.clone()),
    Some(Err(r)) => Err(format!("own registry path unknown ({r})")),
    None => Err("own registry path unknown (not looked up)".to_owned()),
};
```

#### F.4 `psych.rs` (T3a–T6b)

```rust
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Reading { Same, As(String), Rejected(&'static str), Unsure }

enum Ruby { Str, Text(String), Rejected(&'static str) } // Text = to_s of a non-String

pub(crate) fn read(text: &str) -> Reading {
    // Psych's `/\n/` branch: a text with `\n` is the String when it has > 5 characters
    // (T28 L1), else Unsure (its `^`/`$` match per line; N1, D344).
    if text.contains('\n') {
        return if text.chars().count() <= 5 { Reading::Unsure } else { Reading::Same };
    }
    match ruby(text) {
        Ruby::Str => Reading::Same,
        Ruby::Text(t) if t == text => Reading::Same,
        Ruby::Text(t) => Reading::As(t),
        Ruby::Rejected(w) => Reading::Rejected(w),
    }
}

/// Psych's branch order (tokenize, strict_integer false).
fn ruby(t: &str) -> Ruby {
    if t.is_empty() { return Ruby::Rejected("null"); } // unreachable: null scalars never get here
    if alpha_start(t) { return word(t); }
    if time(t) { return Ruby::Rejected("time"); }                    // T4
    if date(t) { return Ruby::Rejected("date"); }                    // T4
    if let Some(s) = special(t) { return Ruby::Text(s.into()); }     // Infinity, -Infinity, NaN
    if t.len() > 1 && t.starts_with(':') { return Ruby::Text(symbol(t)); }
    if let Some(i) = sexagesimal_int(t) { return Ruby::Text(i.to_string()); }  // T5, i128
    if let Some(f) = sexagesimal_float(t) { return Ruby::Text(ruby_float(f)); } // T6
    if let Some(f) = float(t) { return Ruby::Text(ruby_float(f)); }            // T6
    if let Some(i) = integer(t) { return Ruby::Text(i); }                      // T5
    Ruby::Str
}

/// /^[^\d.:-]?[[:alpha:]_\s!@#$%\^&*(){}<>|\/\\~;=]+/ (prefix match). \s is ASCII.
fn alpha_start(t: &str) -> bool {
    let class = |c: char| c.is_alphabetic() || " \t\r\n\x0b\x0c_!@#$%^&*(){}<>|/\\~;=".contains(c);
    let mut cs = t.chars();
    match (cs.next(), cs.next()) {
        (Some(a), _) if class(a) => true,
        (Some(a), Some(b)) => !(a.is_ascii_digit() || ".:-".contains(a)) && class(b),
        _ => false,
    }
}
/// > 5 chars or not [ytonf~]-initial → String; ~/null → nil (rejected); yes|true|on, no|false|off.
fn word(t: &str) -> Ruby {
    if t.chars().count() > 5 || !t.starts_with(['y', 'Y', 't', 'T', 'o', 'O', 'n', 'N', 'f', 'F', '~']) {
        return Ruby::Str;
    }
    match t.to_ascii_lowercase().as_str() {
        "~" | "null" => Ruby::Rejected("null"),
        "yes" | "true" | "on" => Ruby::Text("true".into()),
        "no" | "false" | "off" => Ruby::Text("false".into()),
        _ => Ruby::Str,
    }
}
/// /^\+?\.inf$/i, /^-\.inf$/i, /^\.nan$/i.
fn special(t: &str) -> Option<&'static str>;
/// `:"x"` / `:'x'` → inner up to the last matching quote; else drop the first ':' only (`:a:b` → `a:b`).
fn symbol(t: &str) -> String;
/// /^\d{4}-(?:1[012]|0\d|\d)-(?:[12]\d|3[01]|0\d|\d)$/: month 2 digits ≤ 12 or 1 digit (`00` matches `0\d`, L2); day 2 digits ≤ 31 or 1 digit.
fn date(t: &str) -> bool;
/// /^-?\d{4}-\d{1,2}-\d{1,2}(?:[Tt]|\s+)\d{1,2}:\d\d:\d\d(?:\.\d*)?(?:\s*(?:Z|[-+]\d{1,2}:?(?:\d\d)?))?$/;
/// the zone tries 2 then 1 hour digits (regex backtracking).
fn time(t: &str) -> bool;
/// /^[-+]?[0-9][0-9_]*(:[0-5]?[0-9]){1,2}$/; Σ to_i(part)·60^|e−2| (first part is hours: `1:20` = 4800).
/// Ruby to_i: optional sign, digits with single '_' separators, stops elsewhere.
fn sexagesimal_int(t: &str) -> Option<i128>;
/// Legacy integer: [-+]?0b[_,]*[01][01_,]* | [-+]?0[_,]*[0-7][0-7_,]* | [-+]?(0|[1-9]([0-9]|,[0-9]|_[0-9])*)
/// | [-+]?0x[_,]*[0-9a-fA-F][0-9a-fA-F_,]*; delete ',' '_'; decimal → text ('+' dropped, "-0" → "0");
/// other bases → checked u128 (overflow → "a different integer").
fn integer(t: &str) -> Option<String>;
/// Same pattern with a final \.[0-9_]* part; to_f sum.
fn sexagesimal_float(t: &str) -> Option<f64>;
/// /^(?:[-+]?([0-9][0-9_,]*)?\.[0-9]*([eE][-+][0-9]+)?)$/, not /^[-+]?\.$/;
/// delete ',' '_'; drop a '.' before e/E or at the end; parse::<f64>() (failure → None, §J).
fn float(t: &str) -> Option<f64>;

fn ruby_float(f: f64) -> String {
    if f.is_nan() { return "NaN".into(); }
    if f.is_infinite() { return if f > 0.0 { "Infinity" } else { "-Infinity" }.into(); }
    if f == 0.0 { return if f.is_sign_negative() { "-0.0" } else { "0.0" }.into(); }
    // Ruby's flo_to_s (numeric.c, L1): shortest digits and decpt = exponent + 1
    let s = format!("{:e}", f.abs());
    let (m, e) = s.split_once('e').expect("{:e} has an exponent");
    let digits: String = m.chars().filter(|c| *c != '.').collect();
    let decpt = e.parse::<i32>().expect("exponent") + 1;
    let digs = digits.len() as i32;
    let body = if (0 < decpt && (decpt <= 15 || decpt < digs)) || (-4 < decpt && decpt <= 0) {
        if decpt <= 0 {
            format!("0.{}{digits}", "0".repeat((-decpt) as usize))
        } else if decpt >= digs {
            format!("{digits}{}.0", "0".repeat((decpt - digs) as usize))
        } else {
            format!("{}.{}", &digits[..decpt as usize], &digits[decpt as usize..])
        }
    } else {
        let x = decpt - 1;
        let rest = if digits.len() > 1 { &digits[1..] } else { "0" };
        format!("{}.{rest}e{}{:02}", &digits[..1], if x < 0 { '-' } else { '+' }, x.abs())
    };
    if f < 0.0 { format!("-{body}") } else { body }
}
```

#### F.5 Pre-scan (T9)

```rust
/// Whether a run file names `CI_REGISTRY_IMAGE` or `CI_REGISTRY` as a whole word (V §5.4 step 2b,
/// VD72): only then does the run need the own registry path. `CI_REGISTRY_USER` does not count (L6).
pub fn names_registry_vars(files: &dyn ProjectFiles) -> bool {
    files.run_files().iter().filter_map(|f| f.text.as_deref().ok()).any(names_registry)
}
fn names_registry(text: &str) -> bool {
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let bytes = text.as_bytes();
    text.match_indices("CI_REGISTRY").any(|(i, m)| {
        let mut end = i + m.len();
        if text[end..].starts_with("_IMAGE") { end += "_IMAGE".len(); }
        (i == 0 || !word(bytes[i - 1])) && bytes.get(end).is_none_or(|&b| !word(b))
    })
}
```

#### F.6 `vars.rs` additions (T10–T18, T24)

```rust
pub(crate) fn unsupported_text(tok: &str) -> Skip {            // T10
    let text = match tok {
        "$$" => "$$ escape (not modelled)".to_owned(),
        t if t.starts_with("$[[") => format!("{t} interpolation (step 2)"),
        t => format!("unsupported expansion {t}"),
    };
    Skip::new(ReasonClass::Policy, text)
}

pub(crate) enum Binding { Def(DefId), Raw(DefId), Unreadable(Skip) }   // T11
// expand(), scope lookup:
Some(Binding::Raw(id)) => {
    st.read.insert(*id);
    let v = defs.value(*id);
    let lit = Part::Literal { at: v.site.clone(), range: 0..v.value.len(), text: v.value.clone() };
    /* push Part::Var { def: *id, parts: vec![lit] } with the Def arm's budget accounting */
}

fn add_with(&mut self, name: &str, s: &Rc<Scalar>, ctx: &ScopeCtx, own: Option<Skip>) -> DefId // T12
// index first (H2): for a new definition, frozen = own.or_else(|| (ctx.frozen)(s, name)), recorded in frozen_sites (N6); rest = old `add` body. add = add_with(…, None).

fn no_string(name: &str) -> Binding;                           // old `_` arm text
fn typed(name: &str, s: &Scalar) -> Option<Skip> {             // T24
    if s.style != Style::Plain { return None; }
    let text = match psych::read(&s.value) {
        Reading::Same => return None,
        Reading::As(r) => format!("unquoted {} is read by GitLab as {r} (quote it)", s.value),
        Reading::Rejected(w) => format!("unquoted {} is a YAML {w}, which GitLab rejects (quote it)", s.value),
        Reading::Unsure => format!("unquoted {} has a line break; GitLab may read it differently (quote it)", s.value),
    };
    Some(Skip::new(ReasonClass::Policy, text))
}
pub(crate) fn read_binding(name: &str, v: &Value, defs: &mut Defs, ctx: &ScopeCtx) -> Binding {
    match v {
        Value::Scalar(s) if !s.null => match typed(name, s) {      // typed: T24
            Some(k) => Binding::Unreadable(k),
            None => Binding::Def(defs.add(name, s, ctx)),
        },
        Value::Map(m) => read_hash(name, m, defs, ctx),            // T13
        Value::Broken(k) => Binding::Unreadable((**k).clone()),
        _ => no_string(name),
    }
}
fn read_hash(name: &str, m: &Map, defs: &mut Defs, ctx: &ScopeCtx) -> Binding {  // T13
    let Some(Value::Scalar(s)) = m.get("value") else { return no_string(name) };
    if s.null { return no_string(name); }
    if let Some(k) = typed(name, s) { return Binding::Unreadable(k); }          // T24
    let raw = matches!(m.get("expand"), Some(Value::Scalar(e)) if e.is_false());
    if raw && s.value.contains('$') {
        let text = format!("${name} has expand: false and contains $");
        return Binding::Unreadable(Skip::new(ReasonClass::Policy, text));
    }
    let own = m.get("options").map(|_| {
        let text = format!("${name} has options: (the value must stay one of them)");
        Skip::new(ReasonClass::Frozen, text)
    });
    let id = defs.add_with(name, s, ctx, own);
    if raw { Binding::Raw(id) } else { Binding::Def(id) }
}

fn rule_bindings(rules: Option<&Value>, ctx: &ScopeCtx) -> Vec<(String, Binding)> { // T14, D341, D342
    let mut out = Vec::new();
    let mut names = BTreeSet::new(); // H2: one entry per name
    // H1: every map of `rules:`, nested sequences flattened at any depth; each Rc once (H2).
    // Bound: the distinct nodes of one document.
    for rule in flat_rule_maps(rules) {
        let Some(Value::Map(vars)) = rule.get("variables") else { continue };
        for (name, v) in vars.iter() {
            if !names.insert(name) { continue; }
            let at = match v {
                Value::Scalar(s) => format!(" ({}:{})", (ctx.display)(s.site.file), s.site.line + 1),
                _ => String::new(),
            };
            let text = format!("${name} is set by rules:variables{at}");
            out.push((name.to_owned(), Binding::Unreadable(Skip::new(ReasonClass::UnknownValue, text))));
        }
    }
    out
}
// global_bindings: g.vars.extend(rule_bindings(<workflow>.get("rules"), ctx)) after `variables:`.
// job_scope: after the job's `variables:`: extend(matrix_bindings(job.get("parallel")));
//            then extend(rule_bindings(job.get("rules"), ctx)).

fn matrix_bindings(parallel: Option<&Value>) -> Vec<(String, Binding)> { // T15; rows once per Rc, names in a BTreeSet (H2, D342)
    let Some(Value::Map(p)) = parallel else { return Vec::new() };
    let Some(Value::Seq(rows)) = p.get("matrix") else { return Vec::new() };
    rows.iter()
        .filter_map(|r| match r { Value::Map(m) => Some(m), _ => None })
        .flat_map(|m| m.iter().map(|(k, _)| k.to_owned()).collect::<Vec<_>>())
        .map(|name| {
            let text = format!("${name} comes from parallel:matrix");
            (name, Binding::Unreadable(Skip::new(ReasonClass::Policy, text)))
        })
        .collect()
}

pub struct Env<'a> {                                                         // T16
    pub computed: &'a Computed,
    pub orphan: Option<&'a str>,
    /// §6.6 include sink (D333): the merged configuration. `%NAME%` is lexed and
    /// CI-file names read as empty.
    pub include: Option<&'a Map>,
}
// compose: expand(at, env.include.is_some(), …) at the top level;
// expand, missing name: None => st.fail(match env.include {
//     Some(m) => include_var(name, m), None => undefined(name, env.orphan) })
pub(crate) fn include_var(name: &str, merged: &Map) -> Skip {
    let ci_file = matches!(merged.get("variables"), Some(Value::Map(v)) if v.get(name).is_some());
    if ci_file {
        let text = format!("${name} in include: (CI-file variables do not apply here; GitLab reads it as empty)");
        Skip::new(ReasonClass::Policy, text)
    } else {
        Skip::new(ReasonClass::UnknownValue, format!("${name} in include: (a settings or trigger variable)"))
    }
}

/// `{project}@{ref}` (V §5.5): one computed `@` leaf between the scalars.   // T17
pub(crate) fn compose_pair(project: &Scalar, reference: &Scalar, scope: &Scope, defs: &Defs, env: &Env)
    -> Result<Composed, Failed> { compose_all(&[project, reference], scope, defs, env) }
// compose(at, …) = compose_all(&[at], …); compose_all pushes
// Part::Computed { name: "@".into(), value: "@".into() } between consecutive scalars; one State.
// (`defs` as `compose` takes it today.)

pub(crate) fn tail_check(value: Result<Composed, Failed>, defs: &Defs) -> Result<Composed, Failed> { // T18
    let Ok(c) = value else { return value };
    let text = match c.tail() {
        Some(Leaf::Computed { name, .. }) => format!("the reference ends in ${name} (computed; nothing to edit)"),
        Some(Leaf::Literal { at, .. }) if at.verbatim.is_none() && !defs.frozen_at(at) => {
            "edit site has escapes".to_owned()
        }
        _ => return Ok(c),
    };
    Err(Failed { reason: Skip::new(ReasonClass::Policy, text), defs: c.defs(), as_seen: Some(c) })
}
impl Defs {
    fn frozen_at(&self, at: &Site) -> bool {
        self.frozen_sites.contains(&(at.file, at.span.start)) // N6: indexed by add_with
    }
}
```

Shapes to confirm while implementing (unverified here, §K R3): `Composed::tail()`'s return type and `Leaf` field names (origin.rs:107, :294); `Failed.defs`' type vs `Composed::defs()`; `Map::iter` item type; whether `Scope` derives `Default`; `Computed::with`'s exact signature.

#### F.7 L5 (T19)

```rust
pub(crate) enum IncTarget {
    Local(String),
    /// A map-form `local:` with `*` and `$`: GitLab globs before it expands hash entries
    /// ([W10]), so the pattern is taken literally (checkpoint L5, D335).
    Glob(String),
    External(String),
    Invalid,
}
// entry(): (["local"], Some(p)) if p.contains('*') && p.contains('$') => Glob(p) (before the Local arm)
pub(crate) fn local_targets(path: &str, files: &dyn ProjectFiles, computed: &Computed, includer: Option<&str>)
    -> Result<Vec<String>, Cause> { glob_targets(&expand(path, computed)?, files, includer) }
pub(crate) fn glob_targets(path: &str, files: &dyn ProjectFiles, includer: Option<&str>)
    -> Result<Vec<String>, Cause> { /* old body from `normalize` on */ }
```

`roots.rs` (M2): in the same match, `IncTarget::Glob(path) => glob_targets(&path, files, includer)`; no `local_targets` call for `Glob`.

#### F.8 `entries.rs` (T20)

```rust
pub(crate) enum EntryUse {
    Component { top: &'static str, s: Rc<Scalar> },     // top: "component" (C3) or "include" (C3b)
    Project { project: Rc<Scalar>, reference: Rc<Scalar> },
}
impl EntryUse { pub(crate) fn top(&self) -> &'static str; }  // Project → "include"

pub(crate) fn entry_uses(config: &Value) -> Vec<EntryUse> {
    let Value::Map(root) = config else { return Vec::new() };
    let mut out = Vec::new();
    if let Some(Value::Scalar(s)) = root.get("component") {
        if s.value.contains('$') { out.push(EntryUse::Component { top: "component", s: s.clone() }); }
    }
    let items: Vec<&Value> = match root.get("include") {
        Some(Value::Seq(xs)) => xs.iter().collect(),
        Some(v @ Value::Map(_)) => vec![v],
        _ => Vec::new(),
    };
    for m in items.into_iter().filter_map(|i| match i { Value::Map(m) => Some(m), _ => None }) {
        match (m.get("component"), m.get("project"), m.get("ref")) {
            (Some(Value::Scalar(c)), _, _) if c.value.contains('$') => {
                out.push(EntryUse::Component { top: "include", s: c.clone() })
            }
            (None, Some(Value::Scalar(p)), Some(Value::Scalar(r)))
                if !r.null && !r.value.is_empty() && (p.value.contains('$') || r.value.contains('$')) =>
            {
                out.push(EntryUse::Project { project: p.clone(), reference: r.clone() })
            }
            _ => {}
        }
    }
    out
}
```

#### F.9 `pipeline/mod.rs` (T21–T23, T26, T27)

```rust
fn outcome(s: &Scalar, scope: &Scope, built: &Built, defs: &mut Defs, env: &Env) -> Result<Composed, Failed> {
    let value = compose(s, scope, defs, env);
    settle(value, gates(built, scope), defs)
}
fn settle(value: Result<Composed, Failed>, gates: [Option<&Skip>; 3], defs: &Defs) -> Result<Composed, Failed> {
    tail_check(finish(value, gates), defs) // T21: `finish(value, gates)` with `_defs`
}

// T22, inside the frozen closure, after the conditional-file reason:
.or_else(|| {
    let multi = s.style == Style::Block
        || built.models.iter().find(|m| m.id == s.site.file)
            .is_some_and(|m| m.text[s.site.span.clone()].contains('\n'));
    multi.then(|| Skip::new(ReasonClass::Frozen, format!("${name} is defined by a block or multi-line scalar")))
})

// T23
#[derive(Clone, Debug, Default)]
pub struct Inputs { pub computed: Computed, pub image_paths: ImagePaths }
// uses.rs
// claim order of discover_with (M1, D340): image_kind, component, include mapping, helm, image-paths
pub(crate) fn file_targets(m: &FileModel, extra: &ImagePaths) -> Vec<(&'static str, bool, Rc<Scalar>)> {
    let lines = LineIndex::new(&m.text); // once per file
    file_scalars(m.id, &m.text, &m.docs, |s| {
        if let Some(k) = image_kind(&s.path) {
            return Some((k, false)).filter(|_| s.value.contains('$'));
        }
        let claimed = is_component_path(&s.path)
            || matches!(&s.path[..], [pre @ .., PathSeg::Key(_)] if is_include_mapping(pre))
            || !script::helm_targets(&m.text, &lines, s).is_empty();
        (!claimed && extra.matches(&s.path)).then_some((IMAGE, true))
            .filter(|_| s.value.contains('$'))
    }) // sketch: the implementer adapts the types (ScalarRef vs Rc<Scalar>)
}

// T27
pub enum Target { Image, Component, IncludeRef }
// in uses_of, after the own-scope loop:
let ienv = Env { include: Some(&built.cfg), ..Env::new(&inputs.computed) };
let none = Scope::default();
for m in &built.models {
    let Some(cfg) = m.config.as_ref() else { continue };
    for e in entry_uses(cfg) {
        let (kind, at, value, target) = match &e {
            EntryUse::Component { s, .. } =>
                (COMPONENT, s.site.clone(), compose(s, &none, defs, &ienv), Target::Component),
            EntryUse::Project { project: p, reference: r } =>
                (INCLUDE, r.site.clone(), compose_pair(p, r, &none, defs, &ienv), Target::IncludeRef),
        };
        let value = settle(value, [None; 3], defs);
        project.uses.push(Use { kind, at, context: format!("key {}", e.top()), value, explicit: false, target });
    }
}
```

`COMPONENT` and `INCLUDE` are the lib.rs consts that discover gives component and include-ref targets (L9); image-paths uses take `IMAGE` (T23). Define none. V1b's job loop prints the literal kinds (`IMAGE`/`SERVICE`, `uses.rs:18,22`) while own-scope uses print `image`; the mismatch is a V1d carry-over (§D.3).

### G. Test data

#### G.1 Facts fixtures and expected values (T7, T8, T29)

`facts()`: `origin = Some(Remote { host: "gitlab.example.com", port: None, path: "Group/Proj" })`, `gitlab_primary = "gitlab.example.com"`, `gitlab_explicit = true`, `gitlab_hosts = {"gitlab.example.com"}`, `registry_image = Some(Ok("registry.example.com/group/proj"))`. Column "8443": `gitlab_hosts = {"gitlab.example.com:8443"}`.

| Name | "443" | "8443" |
|---|---|---|
| CI_SERVER_HOST | gitlab.example.com | gitlab.example.com |
| CI_SERVER_PORT | 443 | 8443 |
| CI_SERVER_PROTOCOL | https | https |
| CI_SERVER_URL | https://gitlab.example.com | https://gitlab.example.com:8443 |
| CI_SERVER_FQDN | gitlab.example.com | gitlab.example.com:8443 |
| CI_API_V4_URL | https://gitlab.example.com/api/v4 | https://gitlab.example.com:8443/api/v4 |
| CI_DEPENDENCY_PROXY_SERVER | gitlab.example.com:443 | gitlab.example.com:8443 |
| CI_TEMPLATE_REGISTRY_HOST | registry.gitlab.com | registry.gitlab.com |
| CI_PROJECT_PATH | Group/Proj | Group/Proj |
| CI_PROJECT_NAME | Proj | Proj |
| CI_PROJECT_NAMESPACE | Group | Group |
| CI_PROJECT_ROOT_NAMESPACE | Group | Group |
| CI_PROJECT_PATH_SLUG | group-proj | group-proj |
| CI_PROJECT_URL | https://gitlab.example.com/Group/Proj | https://gitlab.example.com:8443/Group/Proj |
| CI_DEPENDENCY_PROXY_GROUP_IMAGE_PREFIX | gitlab.example.com:443/group/dependency_proxy/containers | gitlab.example.com:8443/group/dependency_proxy/containers |
| CI_DEPENDENCY_PROXY_DIRECT_GROUP_IMAGE_PREFIX | gitlab.example.com:443/group/dependency_proxy/containers | gitlab.example.com:8443/group/dependency_proxy/containers |
| CI_REGISTRY | registry.example.com | registry.example.com |
| CI_REGISTRY_IMAGE | registry.example.com/group/proj | registry.example.com/group/proj |
| CI_DEFAULT_BRANCH | skip: `$CI_DEFAULT_BRANCH cannot be computed here (a project setting)` | same |

`TABLE` = exactly these 19 names (T8's `table_is_total`).

Unknown cases (exact texts):
- `origin = None` (explicit primary): `CI_SERVER_HOST` known; `$CI_PROJECT_PATH cannot be computed here (no origin remote)`; `CI_PROJECT_URL` same reason.
- origin `github.com/x/y` (explicit primary): `$CI_PROJECT_PATH cannot be computed here (origin is not on gitlab.example.com)`.
- `gitlab_explicit = false`, `gitlab_hosts = {}`: `$CI_SERVER_HOST cannot be computed here (GitLab host not configured)`; every project row: the same reason (server first).
- `gitlab_hosts = {"gitlab.com"}`, origin on gitlab.com, `registry_image = None`: `CI_REGISTRY` `registry.gitlab.com`; `$CI_REGISTRY_IMAGE cannot be computed here (own registry path unknown (not looked up))`.

#### G.2 Pipeline row cases (T29–T33)

Lines are `render`'s (`<rel>:<line> <context> <kind>: ok <text> @ <tail>` / `… skip (<class>) <reason>`); `KIND` stands for the kind string `render` prints for an `image:` use (as in the V1b rows), `CKIND`/`IKIND` for the component and include-ref kinds. Files are `.gitlab-ci.yml` unless named; `F` = `predefined::computed(&facts())`.

Group A (T29), `F` unless stated:
- row 13: `build:\n  image: $CI_REGISTRY_IMAGE` → `.gitlab-ci.yml:2 job build KIND: skip (policy) the reference ends in $CI_REGISTRY_IMAGE (computed; nothing to edit)`.
- row 14: `variables:\n  APP_VERSION: "1.0"\nbuild:\n  image: r.example.com/app:$APP_VERSION-$CI_COMMIT_TAG` → `.gitlab-ci.yml:4 job build KIND: skip (unknown-value) $CI_COMMIT_TAG is set at run time`.
- row 15: `build:\n  image: r.example.com/app:$NOPE` → `… skip (unknown-value) $NOPE is not defined in the CI files (a settings, group, instance or run-time variable)`.
- row 67: `build:\n  image: $CI_REGISTRY_IMAGE/app:1.2` → `.gitlab-ci.yml:2 job build KIND: ok registry.example.com/group/proj/app:1.2 @ .gitlab-ci.yml:2`; with `registry_image = Some(Err("gitlab.example.com is not the primary GitLab host or bound in the global [hosts]"))` → `skip (unknown-value) $CI_REGISTRY_IMAGE cannot be computed here (own registry path unknown (gitlab.example.com is not the primary GitLab host or bound in the global [hosts]))`.
- row 85: `registry_image = Some(Err("own-path-api = false"))` → `skip (unknown-value) $CI_REGISTRY_IMAGE cannot be computed here (own registry path unknown (own-path-api = false))`.
- row 89: `registry_image` from `derive_own_path` (origin `gitlab.example.com/Group/Proj`, global `[hosts]` entry for `gitlab.example.com` with `registry = "registry.example.com"`, `own_path_api = false`) → `ok registry.example.com/group/proj/app:1.2 @ .gitlab-ci.yml:2`.
- row 90: `registry_image = Some(Ok("registry.example.com:5050/group/proj"))`, `image: $CI_REGISTRY/group/proj/app:1.2` → `ok registry.example.com:5050/group/proj/app:1.2 @ .gitlab-ci.yml:2`; `registry_image = Some(Err("own-path-api = false"))` → `skip (unknown-value) $CI_REGISTRY cannot be computed here (self-managed registry host)`.

Group B (T30), `Computed::new()`:
- row 21: `variables:\n  X:\n    value: "r/a$Y"\n    expand: false\nbuild:\n  image: $X:1` → `skip (policy) $X has expand: false and contains $`.
- row 22: `X: {value: "r.example.com/app:1.2", expand: false}`, `image: $X` → `ok r.example.com/app:1.2 @ .gitlab-ci.yml:<line of the value: scalar>`.
- row 23: `X: {value: "r.example.com/app:1.2", options: ["r.example.com/app:1.2", "r.example.com/app:1.3"]}`, `image: $X` → ok, and `frozen()` = `X .gitlab-ci.yml:<l> (frozen) $X has options: (the value must stay one of them)`.
- row 33: `GO_VERSION: 1.20`, `image: golang:$GO_VERSION` → `skip (policy) unquoted 1.20 is read by GitLab as 1.2 (quote it)`; `GO_VERSION: "1.20"` → `ok golang:1.20`; `GO_VERSION: 1.26` → `ok golang:1.26`.
- row 34: `IMG: >-\n    r.example.com/app:1.2`, `image: $IMG` → ok; `frozen()` = `IMG .gitlab-ci.yml:<l> (frozen) $IMG is defined by a block or multi-line scalar`. T28 L2: also `IMG: "r.example.com/app:\\\n    1.2"` (escaped line break: frozen and not verbatim) → ok and the same frozen line; the planted check goes red on this case.
- row 35: `X: [a]`, `image: $X` → `skip (unknown-value) $X has no string value`.
- row 36: `X: "r.example.com/a\u0070p:1.2"`, `image: $X` → `skip (policy) edit site has escapes`.

Group C (T31), `Computed::new()`; base `variables:\n  TAG: "1"` and `build:\n  image: r.example.com/app:$TAG`:
- row 24: `build: {parallel: {matrix: [{GO: ["1.25", "1.26"]}]}, image: "golang:$GO"}` → `skip (policy) $GO comes from parallel:matrix`.
- row 25 rules: `build` adds `rules: [{if: '$CI_COMMIT_TAG', variables: {TAG: "2"}}]` → `skip (unknown-value) $TAG is set by rules:variables (.gitlab-ci.yml:<l>)`.
- row 25 workflow: `workflow:\n  rules:\n    - variables:\n        TAG: "w"` → the same text with the workflow line.
- N4 job beats workflow: workflow as above, `build: {variables: {TAG: "2"}, …}` → `ok r.example.com/app:2`.
- N4 rules beat job: job `variables: {TAG: "2"}` and job `rules:` sets `TAG` → the rules text.
- N4 inherit: workflow sets `TAG`, `build: {inherit: {variables: false}, …}` → `skip (unknown-value) $TAG is not defined in the CI files (…)`.
- N4 matrix beats job: job `variables: {GO: "1"}` and matrix `GO` → the matrix text.

Group D (T32):
- row 30: `image: r.example.com/app:${X:-y}` → `skip (policy) unsupported expansion ${X:-y}`.
- row 31: `image: r.example.com/app:$$X` → `skip (policy) $$ escape (not modelled)`; include path `include: 'ci/$$x.yml'` → every image use: `skip (follow) include ci/$$x.yml cannot be followed ($$ escape (not modelled))`.
- row 32: `image: r.example.com/app:$[[ inputs.v ]]` → `skip (policy) $[[ inputs.v ]] interpolation (step 2)`.
- L5: files `ci/proj/a.yml` (a job with an image use), `Computed::new().with("CI_PROJECT_NAME", Ok("proj"))`: `include: [{local: 'ci/$CI_PROJECT_NAME/*.yml'}]` → `skip (follow) include ci/$CI_PROJECT_NAME/*.yml cannot be followed (no file matches)`; `include: 'ci/$CI_PROJECT_NAME/*.yml'` → `a.yml`'s use is present (guard). M2: with `ci/proj/a.yml` also a run file, it stays its own root (`roots_map_glob_literal`, T19).
- run-time: `F`, `include: 'ci/$CI_COMMIT_REF_NAME.yml'` → `skip (follow) include ci/$CI_COMMIT_REF_NAME.yml cannot be followed ($CI_COMMIT_REF_NAME is set at run time)`.

Group E (T33), `F` unless stated:
- row 37 item: `include:\n  - component: $CI_SERVER_FQDN/g/p/name@1.2.0` → `.gitlab-ci.yml:2 key include CKIND: ok gitlab.example.com/g/p/name@1.2.0 @ .gitlab-ci.yml:2`; root: `component: $CI_SERVER_FQDN/g/p/name@1.2.0` → `.gitlab-ci.yml:1 key component CKIND: ok …`; "8443" facts → `ok gitlab.example.com:8443/g/p/name@1.2.0`; `gitlab_explicit = false`, no hosts → `skip (unknown-value) $CI_SERVER_FQDN cannot be computed here (GitLab host not configured)`.
- row 38: `variables:\n  V: "1.2.0"\ninclude:\n  - component: gitlab.example.com/g/p/name@$V` → `skip (policy) $V in include: (CI-file variables do not apply here; GitLab reads it as empty)`; `@$W` (undefined) → `skip (unknown-value) $W in include: (a settings or trigger variable)`.
- row 39: `include:\n  - project: $CI_PROJECT_NAMESPACE/shared\n    ref: v1.2.3\n    file: ci.yml` → `.gitlab-ci.yml:3 key include IKIND: ok Group/shared@v1.2.3 @ .gitlab-ci.yml:3`.
- row 48: `variables: {REG: r.example.com}`, `include: [{local: a.yml, inputs: {image: "$REG/app:1.2"}}]`, `a.yml` = `x:\n  script: [true]`, image-paths `include.*.inputs.image` → `.gitlab-ci.yml:<l> key include KIND: ok r.example.com/app:1.2 @ .gitlab-ci.yml:<l>`.

#### G.3 Psych 5.2.2 table (Ruby 3.4.11; `YAML.safe_load(permitted_classes: [Symbol])`)

`=` means Reading Same (Ruby's `to_s` equals the text, or a String); `→ x` means As(x); `✗ w` means Rejected(w).

- W: `true` =; `True`, `TRUE`, `tRuE`, `yes`, `Yes`, `YES`, `on`, `On`, `ON` → `true`; `false` =; `False`, `FALSE`, `no`, `No`, `off`, `Off` → `false`; `y`, `Y`, `n`, `N`, `abc`, `latest`, `v1.2`, `1.2-alpine`, `a1b2c3`, `yesno1`, `1 2` =; `nUlL` ✗ null (`~`, `null`, `Null`, `NULL`, empty are null scalars before Psych is asked).
- S: `.inf`, `+.inf`, `.Inf`, `.INF` → `Infinity`; `-.inf` → `-Infinity`; `.nan`, `.NaN`, `.NAN` → `NaN`; `:sym` → `sym`; `:1` → `1`; `:a:b` → `a:b`.
- D: `2024-01-01`, `2024-1-1`, `2024-02-30` ✗ date; `2024-01-01T10:00:00Z`, `2024-01-01t10:00:00`, `-2024-01-01T10:00:00` ✗ time; `2024-00-00` ✗ date (L2); `2024-13-01` =.
- I: `1`, `0`, `-1` =; `+1` → `1`; `-0` → `0`; `01` → `1`; `007` → `7`; `010` → `8`; `0777` → `511`; `08`, `09` =; `0b101` → `5`; `0b` =; `0b1_0` → `2`; `0x1F` → `31`; `-010` → `-8`; `-0x1F` → `-31`; `+0b1` → `1` (L2); `0x`, `0xg`, `0o10` =; `1_000`, `1,000` → `1000`; `1__0`, `_1`, `1_` =; `123456789012345678901234567890` =; `1:20` → `4800`; `1:20:30` → `4830`; `12:30` → `45000`; `-1:30` → `-1800`; `1:60`, `1:2:3:4` =; `10:00:00` → `36000`. T28 M1: `9…9:59` (40 nines) and `-9…9:59` → a bignum (Ruby `Integer`, text differs): As `a different integer`, no panic.
- F: `1.2`, `1.0`, `0.0`, `-0.0`, `1.26`, `20.04`, `22.04`, `0.0001`, `0.30000000000000004` =; `1.20` → `1.2`; `0.10` → `0.1`; `3.20` → `3.2`; `.5`, `+.5` → `0.5`; `-.5` → `-0.5`; `1.` → `1.0`; `1.0e+3` → `1000.0`; `1.0e-3` → `0.001`; `1.5e+20` =; `1000000000000000.5` = (L1); `1_2.5`, `1,2.5` → `12.5`; `0.00001` → `1.0e-05`; `1000000000000000.0` → `1.0e+15`; `10000000000000000.0` → `1.0e+16`; `123456789.123456789` → `123456789.12345679`; `1:20.5` → `4830.0`; `1.e5`, `1e5`, `1E5`, `1.0e3`, `0.1_0`, `.`, `+.`, `-.`, `1.2.0`, `0.1.2`, `3.20.3`, `1.2a`, `1e`, `12e` =.
- N (T28 L1; Ruby 3.4.11 `ScalarScanner#tokenize`, restricted loader): `2024-01-01\n10:00:00`, `:abc\ndef` = (a `\n` text with > 5 characters is the String); `on\non` → `true`, `1\n2` = (≤ 5 characters: Unsure, N1).
- R (`Float#to_s`): 1e14 → `100000000000000.0`; 1234567890123456.0 → `1.234567890123456e+15`; 0.00012 → `0.00012`; 0.000099 → `9.9e-05`; 100.0 → `100.0`; 1.5e20 → `1.5e+20`; 5e-324 → `5.0e-324`; 1000000000000000.5 → `1000000000000000.5`.

### H. Type checking and testing strategy

- **Typechecker first:** each task's stub compiles before its tests run; `cargo clippy -D warnings` (in V_GL/V_CORE) rejects unused items not carrying a build-up marker, a non-exhaustive match on `Binding`/`IncTarget`/`Target`, and the `_defs` parameter only until T26.
- **Unit:** `psych.rs` (the §G.3 table, one test per group, plus the formatting property); `predefined.rs` (§G.1, properties `table_is_total`, `url_consistency`, `slug_property`, `registry_prefix_property`); `files.rs` (pre-scan); `vars.rs` (each new arm, precedence property); `include.rs`, `entries.rs`, `mod.rs` (glob, reader, frozen, image-paths, wiring).
- **Pipeline unit:** `tests/pipeline.rs` rows of §G.2 through `evaluate`, inline `MemFiles` (D310), plus the claim property for component targets.
- **Drift:** DRIFT at Join 1, T21, T25–T27, T34; SNAP0/WIRE0/CORE0/LIB0/DISC0 at every task.
- **Parity:** the Psych table is frozen from a real Ruby run (§G.3); predefined values are compared with GitLab's documented examples ([W1]) and source ([W2], [W3]).
- **Not applicable:** CLI/scenario tests (S-scenarios move to V1d, L11); network tests (nothing calls `Ctx` or the API); snapshots (nothing user-visible).

### J. Coverage gap (manual, owner-run)

- **Relative URL root.** GitLab's source adds `relative_url_root` to `CI_SERVER_FQDN` and `CI_SERVER_URL` ([W3]); the docs do not, and pin cannot know it offline (D48). An owner with such an instance compares one pipeline's `echo $CI_SERVER_FQDN` with pin's value.
- **Slug and mapper order.** Verified by the plan review (2026-11-26) against gitlab-utils `slugify` (cut to 63 bytes, then trimmed) and `external/mapper.rb`; no owner check needed.
- **Psych version.** The table comes from Ruby 3.4.11 / Psych 5.2.2, not from a GitLab instance's bundled Ruby. Owner check, five rows: `ruby -ryaml -e 'p YAML.safe_load("v: 1.20\nw: 010\nx: 1:20\ny: yes\nz: 2024-01-01", permitted_classes: [Symbol])'` (expect the date to raise).
- **Unicode and tags.** `alpha_start` uses Rust's `is_alphabetic` for Onigmo's `[[:alpha:]]`; a tagged plain scalar (`!!str 1.20`) is read as plain if pin's YAML layer does not expose tags (safe side: a skip). Not tested.
- **Root `component:` form.** Modelled like G1's C3; its GitLab meaning was not re-verified (L4).
- **L5 source.** Verified by the plan review (2026-11-26) against `external/mapper.rb`.
- **`OwnPathInputs` in tests.** If row 89 cannot build `OwnPathInputs` from the test crate, the test uses literal `registry_image` values and the M-C derivation stays covered by pin-core's own tests only.
- **Float errors (N2).** `Float()` raising ArgumentError (e.g. `+.e+1`) makes GitLab reject the file (`loader/yaml.rb` `rescue ArgumentError` → "Invalid YAML syntax"); the plan maps a parse failure to Same. Harmless: GitLab rejects the file anyway.
- **Include variables (N3).** `include_var` checks only the merged top-level `variables:`. A name set only by `workflow:rules:variables` gets the settings text, and a CI-file name starting with `CI_`/`GITLAB_` gets the run-time text. Both are skips; only the text is inaccurate.
- **Case of project values (N4).** `CI_PROJECT_PATH`, `CI_PROJECT_NAME` and `CI_PROJECT_URL` take the origin path's case; GitLab uses `full_path` (canonical case). The slug and dependency-proxy prefixes are lower-cased anyway.
- **Newer names (N5).** `CI_PROJECT_NAMESPACE_SLUG`, `CI_DEFAULT_BRANCH_SLUG`, `CI_PROJECT_ID` and other names outside §6.5 read as run-time (V1g: README).
- **Base-60 floats with `_` (final N1).** `2:3._4`: pin reads 7404.0, Ruby's `String#to_f` 7380.0 (`_` right after the dot or `__`). 13 of 438 264 differential texts; both sides are `As` of a different number, so only the number in the message differs. Accepted.
- **Digit-first names (T28 N1).** `$1x` is literal for GitLab but lexed as a name (pre-existing lexer, safe side).
- **Through the binary.** Nothing in V1c is visible in pin's output; V1d's S-scenarios cover it.

### K. Risks

- **R1 Existing expectations move.** The tail check (T26), block frozen (T22), typed arm (T24) or new `unsupported_text` texts (T10, T25) could change a V1b fixture. Mitigation: V1b fixtures were checked at planning: numeric plain definitions only in merge.rs tests with no use; the implementer greps for `unsupported expansion \$\$`/`\$\[\[` before T10; any other change → stop and report.
- **R2 Lane V is the critical path** (nine tasks, one file). Mitigation: batches start lane V first (§M); the other lanes finish inside its span.
- **R3 Unverified shapes.** `Leaf`/`tail`/`Failed.defs` types, `Map::iter` items, `Scope: Default`, `ImagePaths` constructor and derives, `Remote` derives, `Computed::with`'s signature, the kinds of image-paths and include-ref targets. Mitigation: §F.6 lists them; adapt inside the lane's files; a needed change to pin-core (beyond files.rs) or plugin.rs → stop (WIRE0, CORE0).
- **R4 Psych fidelity.** A hand-written port of regex branches. Mitigation: the Ruby-produced table, branch order copied from the source, planted reds on each branch, the owner check in §J.
- **R5 Precedence details.** `inherit:variables` filtering of workflow names and matrix vs rules are read from source ([W4], [W5]). Mitigation: properties `precedence_order` and N4 rows; the checkpoint re-reads the sources.
- **R6 Duplicate entry uses.** A file merged into two pipelines yields its entry uses twice (as image uses do; V1d carry-over "no deduplication by `(at, context)`").
- **R7 Walk bounds (H2, D342).** Each new walk over `Value` and its bound: (1) `rule_bindings`: every `rules:` map through nested sequences, each `Rc` once, each `variables:` map once per `Rc` (T28 H1), names in a `BTreeSet`; run once per pipeline and `rules:` list (`ListMemo`, T28 H1); bound: the distinct rule maps and `variables:` maps of the pipeline and their names, plus one copy of the names per job (the job's scope), so quadratic in the input: jobs × names (T28 L4); (2) `matrix_bindings`: each row once per `Rc`; names in a set; run once per pipeline and `matrix:` list (`ListMemo`); bound: the distinct rows and their keys (`<<:` rows are distinct maps, already built by the parse), plus one copy of the names per job; (3) `entry_uses`: each `include:` item once per `Rc`; bound: the distinct items of one document; `entry_uses_of` composes each component site or project/ref site pair once (dedupe before the compose, T28 H2); (4) `job_scope`: once per job (memo in `uses_of`, T21); (5) `add_with`: the frozen closure runs for a new or still unfrozen definition (index first); calls ≤ `add` calls ≤ `bindings_of` reads, and a frozen definition never reruns (T28 L4); (6) `typed` / `psych::read`: on every `read_binding`, so ≤ the `bindings_of` reads (T28 L4); (7) `compose_pair`: shares `compose`'s `State` budget (`MAX_PARTS`, `MAX_BYTES`); every token is charged, also one that builds nothing (`$$`, a failing name; T28 M2); (8) `expand`: at most 64 nested definitions (D346, T35 M1); an include-sink reason is built once per composition (T35 L1); the global scope once per pipeline (T35 L2). Each walk has a `steps::budget` test (T14, T15, T20, T24) that fails when its pointer skip or index-first step is removed. No whole-tree walk is added.

### L. Open for main

#### L.1 Decisions (all taken by the orchestrator)

- **L1** [accepted (orchestrator)] Row 32's text: the spec writes `$[[ … ]] interpolation (step 2)`; the plan inserts the token (`$[[ inputs.x ]] interpolation (step 2)`), like row 30. Applied in T36: V §6.8 row 32 and §6.4 carry the token text.
- **L2** [accepted (orchestrator)] Row 36's text `edit site has escapes` (spec, used by the tail check) vs `origin.rs` `NOT_VERBATIM` = `the value is not written verbatim` (pin-core `splice`). The tail check makes the use skip before V1d ever splices, so users see the spec text; `NOT_VERBATIM` stays an internal guard. Applied in T36: V §6.8 row 36 keeps `edit site has escapes` and says it is the tail check's use-level skip; V1d may unify.
- **L3** [accepted (orchestrator)] Skip classes of D338 (rows 13/36, typed, matrix, CI-file include variables: policy; rules:variables, settings include variables: unknown-value; options/block: frozen). Decided as written.
- **L4** [accepted (orchestrator)] The root `component:` form (C3) is modelled like the `include:` item; GitLab's meaning of a root `component:` key was not re-verified. Decided as written (it mirrors G1, which the owner accepted); V1d may drop it if the owner prefers.
- **L5** [accepted (orchestrator), rationale corrected] `registry_image = None` (not looked up) reads as `own registry path unknown (not looked up)`. A name used only in a context (non-run) file is not scanned (L10), so a V1d run can reach this text. The skip is safe: the use is not edited. V1d carry-over (§D.3).
- **L6** [accepted (orchestrator)] The hash form is read the same at every level, though GitLab allows `options:`/`description:` only at top level (a job-level one makes GitLab reject the file). Decided as written: pin does not validate GitLab's schema.
- **L7** [accepted (orchestrator)] A hash without `value:` reads `$X has no string value`, while GitLab reads `""`. No edit site exists either way. Decided as written.
- **L8** [accepted (orchestrator)] Rejected typed scalars (date, time, null-like) read `unquoted <t> is a YAML <what>, which GitLab rejects (quote it)`; the spec has no text for them. Applied in T36: V §6.8 row 33 and §6.4 carry the text.
- **L9** [accepted (orchestrator)] Include-entry uses only for entries containing `$`; literal component/project entries stay with G1 until V1d decides whether the model replaces G1 for them. Decided as written (V1d carry-over, §D.3).
- **L10** [accepted (orchestrator), amended by D340] LIB0 keeps discover.rs untouched (the backbrief A1 allowed two `pub(crate)` changes; superseded by the orchestrator's decision: `is_include_mapping` and `is_component_path` become `pub(crate)` and `uses.rs` reuses them (D340, T23a, DISC0).
- **L11** [accepted (orchestrator)] Recorded docs/source disagreements, followed by source: `CI_SERVER_FQDN` with relative root ([W3], gap in §J); include variables (docs narrower than `config_variables`, [W9]). Precedence: docs and source agree (D324). Decided as written.
- **L12** [accepted (orchestrator)] `project:` includes without `ref:` give no use (GitLab takes the default branch's head); pinning them is V1e-1's business: the default branch is read only when V1e-1 follows the file over the API (V §15.1 row 11; V1d reads no external file). Decided as written; §D.3 lists it under V1e-1 (T36 made the two places agree).

#### L.2 Plan review resolution

Every finding of `plan-review.md` is applied (H1, H2, M1–M4, L1–L12, N1–N9); none is declined. Each id maps to its change in the table 'Plan review fixes (T0)' near the top (`Where` and `Change` columns). Orchestrator decisions taken: D339 (L4), D340 (M1/L10), D343 (L5); the L6 splits are T3a–T7b and T23a.

### M. Suggested batches (≤ 6 tasks each)

| Batch | Tasks | Notes |
|---|---|---|
| 0 | T0 | Opus plan review; amend the plan |
| 1 | T1, T2 | serial on `v1c` |
| fork 1 | — | orchestrator: create `.worktrees/v1c-{p,q,v,i,m}` |
| 2 | T10–T12 (V) ∥ T3a–T5b (P) | lane V starts first (critical path) |
| 3 | T13–T15 (V) ∥ T6a–T6b (P) ∥ T7a–T8 (Q) | |
| 4 | T16–T18 (V) ∥ T9 (Q) ∥ T19–T20 (I) | |
| 5 | T21–T23 (M, with T23a) | may start with batch 2 if a sixth slot is free |
| Join 1 | — | merge, GATE, DRIFT, remove worktrees |
| 6 | T24–T27 | serial wiring |
| 7 | T28 | checkpoint; fixes before T29 |
| 8 | T29–T33 | serial, one test file |
| 9 | T34–T36 | acceptance, final review, close-out |
