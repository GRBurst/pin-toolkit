# Plan: v1e1c-cases-de

<!-- task-router plan v1. Edit only checkboxes; change the plan with amend_plan. -->

Request: build V1e-1c of `docs/plans/v1e1-outline.md` (row V1e-1c l.19, §3 acceptance l.60ff, carry-over rows l.92, 93,
95, 98, §5 notes; decisions D486–D500): resolve-anyway cases D (`followed-definition`) and E (`unseen-include`), live.
Spec: V `docs/superpowers/specs/2026-11-12-variable-resolution-design.md` §5.2 (`Failed.as_seen`, l.711–722), §5.4 steps
3, 4, 4a (l.1008–1066, rev. 7 M2), §5.9 (l.1305–1428, cases table l.1388–1393, rev. 7 L1), §6.1 L2 (`<local>`,
l.1472–1479), S59, S60 (all variants), S61 (c) (l.482–484), rows 43b, 43c, 45b, 63, 79, 80, 81, 82 (l.1926–1976), planted
list l.2312–2319, §15 l.2636, §15.1 row 11 (l.2684); main spec `docs/superpowers/specs/2026-11-09-pin-toolkit-design.md`
§12 (D410, D413–D421, D426, D431, D438, D439, D503, D511, D565, D571, D574), §14.1 "V1d-3 close-out" (l.2320: X1, N3,
spot N2), "V1e-1a close-out" (l.2328: M-FOLLOW, tab-retry carry-over).

Main's brief (2026-12-10, `plan-v1e1c`):
- Cases D and E; `Failed.as_seen` reserved for case E, `tail_check`'s `as_seen` fixed (`vars.rs` l.1065–1083); E is one
  more outcome of the use's group; D410's inert keys become live; `<local>` reasons (L2); S59, S60 (all variants),
  S61 (c); rows 79, 80; residuals N3, spot N2, X1 (D426).
- Owner 2026-12-09: performance carry-overs (drop the yaml tree after Value, compact Value, per-file tab-retry limit) and
  several images with different tags on one line (`# 3.12, 3.13` by position, replacing D439's refusal); either may be
  split into a later part if large — decided here by size (§C D499, §L L1, L2): both go to V1e-1d (main,
  2026-12-10; outline §1).
- Process: lanes ≤ 6 tasks (Opus implementers stop at ~150 requests); private `CARGO_TARGET_DIR` per lane, disk tight
  (~70 GB free); GATE only at joins; `check:` grep-only; memo/budget tests for every walk over alias-shared trees;
  byte-exact splice; snapshots change only where listed; checkpoint review, Opus security review, acceptance sweep,
  README "Behaviour changes (V1e-1c)", spec close-out, final Opus review.

Branch and review status:
- Branch `v1e1c`, worktree `/home/pallon/projects/pin-ci-images/.worktrees/v1e1c`, from `mg` at `4728b9ed` (M-G complete,
  its merge pending the owner; the plan is rebased if `mg` moves). **BA = `4728b9ed`** (a named commit, never
  `merge-base`, D343).
- Review dir `$RD = /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-12-10-v1e1c/` (exists; not committed).
- Plan review: approve-with-fixes (`$RD/plan-review.md`, Opus, at `89b39342`); every finding applied, see §P; main's
  §L answers in §L (2026-12-10).

Invariants (as V1e-1b §Invariants, with these values):
- GATE (main's command, verbatim): `cd <wt> && export CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/home/pallon/projects/pin-ci-images/.worktrees/.target-<name> CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && bash scripts/gate.sh`
  with `<name>` = `v1e1c` (serial) or `v1e1c-<lane>` (lanes). NIX (verbatim):
  `XDG_CACHE_HOME=/home/pallon/projects/pin-ci-images/.tmp/nixcache bash scripts/nix-check.sh --fallback`.
- Cargo env for every targeted command: the `export` of GATE with the same private target.
- **Disk** (~70 GB free at planning; a target is 20–40 GB): at most **two** targets exist at once. Before a Fork the
  orchestrator runs `df --output=avail -BG /home/pallon/projects/pin-ci-images | tail -1` and needs ≥ 35 GB per target it
  opens. Fork A deletes `.target-v1e1c` first, then opens P ∥ C; Join A deletes both lane targets, the serial target
  rebuilds. Fork B opens A1 ∥ A2, then A3 after their join. `.target-mg` belongs to M-G: never delete it (main decides).
- Gates after `git add -N crates docs nix`; every task has `check:` (grep-only, no cargo in the router env, a prefix
  ≤ 100 columns that survives rustfmt) and `verify:` (targeted), both quoted in the commit body. GATE only at joins and in
  T31. Abbreviations V_CORE, V_HELM, V_TK, LEGS, BUILDS, DRIFT verbatim as in `docs/plans/v1b-pipeline-merge.md`
  §Invariants.
- TC `<f>` = `cargo test -p pin-core --all-features -- <f> && cargo clippy -p pin-core --all-targets --all-features -- -D warnings`;
  TG `<f>` = `INSTA_UPDATE=no cargo test -p pin-gitlab-ci -- <f> && cargo clippy -p pin-gitlab-ci --all-targets -- -D warnings`;
  TT `<f>` = `INSTA_UPDATE=no cargo test -p pin-toolkit -- <f> && cargo clippy -p pin-toolkit --all-targets -- -D warnings`.
- SNAP0: no `.snap` modified or deleted vs BA, except the files T0 lists for T7 (X1 rows: discover snapshots of fixtures
  with an alias at an include entry), T13, T14 (expected none); added only with prefixes `anyway_keys_off__` (T0b),
  `anyway_de__`, `anyway_e__`, `anyway_d__`, `anyway_residuals__`; no `.snap.new`.
  GOLD1: `git diff --quiet "$BA" -- 'crates/pin-toolkit/tests/snapshots/follow_base__*' 'crates/pin-toolkit/tests/snapshots/variables_anyway__*'`
  (D/E off: the V1d-3 and V1e-1a goldens never change; T7's X1 exceptions as T0 lists them, expected none). GOLD2 (from
  T1 on) `git diff --quiet "$T0B" -- 'crates/pin-toolkit/tests/snapshots/anyway_keys_off__*'`, `$T0B` = T0b's commit (in
  `$RD/base.md`): the keys-off goldens recorded on BA's code never change. DRIFT1
  `test -z "$(git diff "$BA" -- crates/pin-toolkit/tests/drift.rs | grep '^-[^-]')"`; CARGO0
  `git diff --quiet "$BA" -- Cargo.lock '*Cargo.toml'`; SPEC0 `git diff --quiet "$BA" -- docs/superpowers` (until T33);
  OPT0 = SNAP0 && GOLD1 && GOLD2 && DRIFT1 && CARGO0 (GOLD2 from T1 on).
- **Keys off is byte-identical** (main, plan review M2; a hard invariant): with every `[pin.resolve-anyway]` key off,
  rows, JSON, notes, warnings, written files, exit codes and the model budget's spend equal BA's. Proof: GOLD1 and GOLD2
  (insta compares byte for byte), T5's `spend_counts_as_seen_only_with_e`, T22. With only A–C on, a row changes only
  where V demands it and §D lists it (D612).
- One commit per task, `git -c commit.gpgsign=false commit`, message `V1e1c.Tn: <summary>`; body
  `red seen: <test>: <failure>` and, per plant, `planted: <what> -> <test> red seen`.
- Lanes: Lane 0 serial; a Fork opens `.worktrees/v1e1c-<lane>` (branches of the same names) from a GATE-green commit;
  each lane owns its files exclusively (§B.3), runs targeted tests and ends with TC ''/TG ''/TT '' for its crates. A
  Join merges the lanes in the listed order; the orchestrator runs GATE, DRIFT, NIX and removes the lane worktrees,
  branches and targets. ≤ 6 tasks per lane = one implementer leg (the ~150-request cap).
- RED first against a typed wrong stub (no `todo!`); guard tests are named `guard_*`; existing tests are preserved — the
  only permitted changes are listed in the task that makes them.
- Hostile input: every new walk over compositions or alias-shared trees has a memo and a step-bound test
  (`steps::tick`, the `dissolve.rs` precedent l.155) or a shared budget; bounds are release `if`s, never `debug_assert`
  (D506).
- Splice: byte-exact; a pinned run file differs from its input only inside the spliced ranges (`site_edit::own_splice`,
  D419); a followed or unread file is never written.
- Network: wiremock and fakes only; live only under `PIN_CI_LIVE=1`. Tests write only under `$CARGO_MANIFEST_DIR/.tmp/`;
  probes and notes only under the worktree's `.tmp/`; never `/tmp`.
- Layering: pin-core stays generic (case E is "a use whose failure carries `as_seen`"; no GitLab word enters pin-core
  beyond `follow.rs`'s vocabulary); the plugin decides what "an external include not read" is.
- Build-up allowance (D337): `#[cfg_attr(not(test), allow(dead_code))] // build-up: V1e1c.Tn`; T31 checks none is left.
- Size ≤ 50 production lines per task (else split with a letter suffix). Every review-fix task gets a spot check by a
  fresh read-only subagent.

## V1e-1c: resolve-anyway cases D and E (≈ 385 production lines, ≈ 1 750 test lines; 37 tasks, 14 with production code) (branch: v1e1c; depends: M-G at BA)

Acceptance:
- S59 (a), (b); S60 (unread include, `follow = false`, `template:`; the script-reader variant with and without
  `other-readers-match`; the different-artifacts variant); S61 (c); rows 79, 80; each by the check named in §E; every §E
  and §G.2 plant seen red (the outline's three plants: resolve anyway after the guard → S59 (b); E matching only the
  tail's name → S60 tail variant; a case-E use pinned without its group's other outcomes → S60 script-reader variant).
- `Failed.as_seen` property: only case E sets it (`as_seen_only_case_e`); `tail_check` sets `Failed.refused` (D486).
- Opt-in: with every key off the run is byte-identical to BA (GOLD1, GOLD2); with D and E off only §D's D612 changes a
  row; D and E keys are live (D410 ends; their key texts too, T32).
- Residuals: N3 (D495), spot N2 (D496), X1 (D497), tab-retry charge (D498); `<local>` property (D500).
- SNAP0, GOLD1, DRIFT1, CARGO0 at every commit; GATE, NIX, DRIFT, LEGS, BUILDS green at T31; no build-up marker left.

### Lane 0 — base and scaffold (serial; worktree `v1e1c`; target `.target-v1e1c`)

- [x] V1e1c.T0: Base and inventory. Record BA = `4728b9ed`; GATE and NIX at BA into `$RD/base.md` (counts per test
  binary; free disk). Run every §A.3 grep and correct §A.2 in place (line numbers at BA), ending §A.2 with a line that
  starts `A.2 verified at BA (<date>)`. Probes (worktree `.tmp/`, release binary, output in `$RD/probes.md`): P1 X1 —
  the planning pre-probe again (§A.2 X1 note: `ref: *v` with `&v` in `variables:`, two entries aliasing one anchor,
  `- *e` twice: no row at all), plus the `$`-bearing variant (`&v $REF`: the Borrowed use's NO_TARGET row at the anchor,
  kept by D497) and `<<: *e` inside an entry (the alias node's path, for T7's match); P2 N3 — `f1x2` shape
  (security-review-3 l.77) with A on: row, status, exit code, `--check` exit code; P3 spot N2 —
  `["…\x61lpine:$T", docker.io/library/python:$T]`; P4 S60 with D/E keys on at BA (inert: rows = VD5); P5 the T46i
  hostile shape (150 files, `--api-includes`) wall time; P7 T29's file shape (§G.1) through `yaml::tree_within` on a
  fresh `left = MAX_PATH_BYTES`: the charge per file at BA, and the row a `PATHS_TOO_LARGE` followed file gets
  (`merge.rs` `external`). (P6 is answered by the plan review: `left` counts path bytes, `yaml.rs` l.30–37.) List every
  existing test and `.snap` that asserts the old N3/N2/X1 rows or D503's "no case for a followed definition" (permitted
  changes of T7, T10, T13, T14); every `origin::Failed {` literal (23 at planning) and `Seen {` literal (T1, T3); every
  `ProjectEnv {` literal without `..` (T3b); every fixture behind a `follow_base__`/`variables_anyway__` golden with an
  alias at an include entry (GOLD1 exceptions of T7, expected none). No production code.
  files: docs/plans/v1e1c-cases-de.md · verify: GATE · check: `grep -q '^A.2 verified at BA (' docs/plans/v1e1c-cases-de.md` · depends: —
- [x] V1e1c.T0b: Keys-off goldens on BA's code (plan review M2: a real byte-for-byte proof). Fixtures (§G.1):
  `anyway-unseen/` (S60 main plus `lit: image: $REG/lit:1.0`; variants by `files_with`: `follow = false`, `template:`,
  script-reader, artifacts), `anyway-followed-d/` (S59), `anyway-followed-conflict/` (a followed `TAG` read for two
  artifacts). New `tests/anyway_keys_off.rs` `keys_off_goldens`: each fixture and variant under `ANYWAY_OFF`, and under
  `ANYWAY_ALL` (A–C on, D/E off) except `anyway-followed-conflict` (its A-on row is D612's change, T23): human, JSON,
  stderr, exit code and every file as insta snapshots `anyway_keys_off__*`, recorded now — no production code has
  changed, so they are BA's output by construction; the registry stub gets no request. Test-only, no red (a capture);
  its plants run at T22 and T31 (E treated as on for every name → red). The commit is `$T0B` (into `$RD/base.md`).
  files: crates/pin-toolkit/tests/anyway_keys_off.rs, crates/pin-toolkit/tests/fixtures/{anyway-unseen,anyway-followed-d,anyway-followed-conflict}/**, crates/pin-toolkit/tests/snapshots/anyway_keys_off__* · verify: `INSTA_UPDATE=no cargo test -p pin-toolkit --test anyway_keys_off` && `git diff --quiet "$BA" -- 'crates/*/src'` && SNAP0 && GOLD1 · check: `grep -q 'fn keys_off_goldens' crates/pin-toolkit/tests/anyway_keys_off.rs` · depends: T0
- [x] V1e1c.T1: `Failed.refused` vocabulary (D486; §F.1). `origin.rs` `Failed` (l.179) gains `refused: Option<Composed>`
  and `Failed::seen()` (`as_seen` else `refused`); every `Failed {` literal (23 at planning, T0's list: `origin.rs` 3,
  `plugin.rs` 1, `share.rs` 1, `dissolve.rs` 1, `fake.rs` 2, `stale.rs` 1, `vars.rs` 5, `pipeline/mod.rs` 6, `project.rs` 3;
  `gitlab/files_api.rs` l.25 and `run/remote.rs` l.66 are `FileRead::Failed`, another type; plan review L2) gets `refused: None`. No behaviour change. RED (`origin.rs` tests):
  `failed_seen_prefers_as_seen` against a stub `seen()` returning `None`. Size ≈ 35 (literal lines mechanical).
  files: crates/pin-core/src/{origin.rs,plugin.rs,share.rs,run/pass/stale.rs,run/pass/dissolve.rs,run/pass/fake.rs}, crates/pin-gitlab-ci/src/{vars.rs,pipeline/mod.rs,project.rs} · verify: TC failed_ && TG '' && OPT0 · check: `grep -q 'pub refused: Option<Composed>' crates/pin-core/src/origin.rs` · depends: T0
- [x] V1e1c.T2: `tail_check` sets `refused` (D486; V §5.2; outline l.92). `vars.rs` `tail_check` (l.1065–1083):
  `as_seen: None, refused: Some(c)`. Readers move: `stale.rs` `failed` (l.181–205, D438) lends `f.refused`;
  `project.rs` `with_target` (l.171) reads `f.refused` (D611, plan review M2 b: a use with no target is never case E, and
  its `Unsupported.value` — its `ignore_key`, `lib.rs` l.100–107 — stays BA's); `notes.rs` `read` (l.76–90) and
  `pipeline/mod.rs` `spend_last` (l.522–531) read `f.seen()` (`as_seen` exists only with E on, D610, so with E off they
  read BA's value). Permitted test changes: `pipeline/mod.rs` `settle_applies_tail_check` (l.1295) asserts
  `f.refused.is_some() && f.as_seen.is_none()`; `stale.rs` test helper (l.427) builds `refused: Some(c)`, and its `repin`
  helper (l.321) reads `f.refused.clone().expect("a refused value")` (plan review L1: it panics otherwise). RED: the
  changed `settle_applies_tail_check`. Planted: `stale::failed` reads `as_seen` → D438's `stale` tests red. Size ≈ 15.
  files: crates/pin-gitlab-ci/src/{vars.rs,project.rs,pipeline/mod.rs}, crates/pin-core/src/run/pass/{stale.rs,notes.rs} · verify: TG settle_ && TG no_position && TC stale && TC notes && OPT0 · check: `grep -q 'refused: Some(c)' crates/pin-gitlab-ci/src/vars.rs` · depends: T1
- [x] V1e1c.T3: Core scaffold (D488, D490; §F.3). `share.rs`: `Seen.unseen: Option<Skip>` (per use: the VD5 reason of a lent
  use; plan review M3; every `Seen {` literal, T0), `Outcome::Unseen(Skip)` with its `skip()` arm (doc: "case E: a use whose include was not read"); new
  `run/pass/unseen.rs` (`mod unseen;` in `run/pass.rs`): `Lent`, `lend` (typed wrong stub: lends nothing), `settle`
  (stub: no-op), `names` (stub: empty); `over()` (l.280–311) calls `lend` after `rebuild`, before `decide::uses`; right
  after `decide::uses` it sets `states[u].seen.unseen = Some(skip.clone())` for each `(u, skip)` of `lent.reasons()`
  (`decide::uses`'s signature and its tests unchanged); it calls `settle` right after `guard::check` (l.292).
  `fake.rs`: `Model::use_unseen(kind, at, ctx, reason, parts)` (an `Err` with `as_seen: Some`). Doc test none (all
  `pub(super)`). Build-up markers on unused items. Size ≈ 45.
  files: crates/pin-core/src/{share.rs,run/pass.rs,run/pass/unseen.rs,run/pass/decide.rs,run/pass/fake.rs} · verify: TC share && TC pass && OPT0 · check: `grep -q 'Unseen(Skip)' crates/pin-core/src/share.rs` · depends: T2
- [x] V1e1c.T3b: `ProjectEnv.unseen_include` (D610; plan review M2 a). `plugin.rs` `ProjectEnv` (l.343–375) gains
  `unseen_include: bool` (doc: "case E can enable some name: the plugin computes `Failed.as_seen`"), `false` in
  `Default` (l.376); `policy/decide.rs` `Policy::anyway_any(case) -> bool` (`AnywaySettings::setting(case)`: the key
  `true` or a regex set); `run/pass/prescan.rs` `env` (l.12–18) sets `env.unseen_include =
  ctx.policy().anyway_any(AnywayCase::UnseenInclude)`. Every `ProjectEnv {` literal without `..` (T0's list:
  `pin-toolkit/src/project_env.rs` l.31, `run/remote.rs` l.111, `run/pass/follow.rs` l.426, l.511, …) gets
  `unseen_include: false`. RED (`prescan.rs` tests): `env_unseen_include_follows_policy` (E `true` or E regex `X` →
  `true`; every key off, or only A–D on → `false`). Stub: always `false`. Size ≈ 12.
  files: crates/pin-core/src/{plugin.rs,policy/decide.rs,run/pass/prescan.rs,run/remote.rs,run/pass/follow.rs}, crates/pin-toolkit/src/project_env.rs, T0's other literal files · verify: TC prescan && TG '' && cargo test -p pin-toolkit --no-run && OPT0 · check: `grep -q 'pub unseen_include: bool' crates/pin-core/src/plugin.rs` · depends: T3

**Fork A** (orchestrator; disk rule: delete `.target-v1e1c`, then open P ∥ C from the T3b commit). Lane P needs T1/T2's
`Failed` and T3b's `ProjectEnv.unseen_include`; lane C T3's scaffold and `fake.rs` helper. The file sets are disjoint (§B.3).

### Lane P — the plugin sets `as_seen`; X1; tab retries (`.worktrees/v1e1c-p`; ∥ C; T4–T8; one leg)

- [x] V1e1c.T4: `Built.unseen_only` (D487 part 1; V §5.2 "the sole reason is an external include that was not read").
  `pipeline/mod.rs` `Inputs` (l.73–89) gains `unseen_include: bool`, set by `project.rs` `inputs_of` (l.404) from
  `env.unseen_include` (D610); `Built` (l.138–161) gains `unseen_only: bool`, set in `build` (l.165–216):
  `inputs.unseen_include`, `p.broken` non-empty and
  every cause ∈ {`Cause::Phase(_)`, `Cause::FollowOff`, `Cause::NotFollowed`} (`include.rs` l.207–235; `merge.rs`
  `external_cause` l.108–122 and `external` l.205–231: `could not be read`, `is not read (…)`, `is not followed
  (follow = false)`, `is not followed in this version` — rows 43b, 43c, 63, 82). RED (`pipeline/mod.rs` tests):
  `unseen_only_for_unread_externals` (one unread project include; `follow = false`; a template; a too-large file),
  `unseen_only_false_for_local_or_parse_failures` (a missing local include; an external that `cannot be followed`
  (parse); one unread external plus one missing local), `unseen_only_false_with_e_off` (one unread project include,
  `unseen_include = false`). Stub: `false`. Planted: `Cause::Phase(_) | _` → the second red; the flag ignored → the
  third red. Size ≈ 18.
  files: crates/pin-gitlab-ci/src/{pipeline/mod.rs,project.rs} · verify: TG unseen_only && OPT0 · check: `grep -q 'unseen_only: bool' crates/pin-gitlab-ci/src/pipeline/mod.rs` · depends: Fork A
- [x] V1e1c.T5: The plugin sets `as_seen` (D487; V §5.2, §5.4 step 4a "never joins" l.1060–1066, S61). `vars.rs`:
  `finish_seen(value, gates, unseen)` = `finish` (l.1021–1037), except when the only gate is `built.broken`,
  `unseen` holds and `value` is `Ok(c)`: `Err(Failed { reason: broken, as_seen: Some(c), .. })`. `outcome()` (l.852)
  calls it with `built.unseen_only`. The settle map (l.500–510) keeps `as_seen` only if `also_read(Ok(c))` and
  `tail_check(Ok(c))` stay `Ok` and no `Part::Var` def of `c` is frozen (`Defs` l.141–306, `Definition.frozen`);
  else `None`. Matrix and `rules:variables` names fail `compose` (policy skips in scope), so they never get one.
  RED (`tests/externals.rs`; env `unseen_include = true` unless stated): `as_seen_set_for_unread_external_only` (table: unread project include, `follow = false`,
  template, too large → `Some` with the composition text from the read files; missing local include, pipeline error,
  matrix name, `rules:variables` name, frozen definition (conditional include), computed tail, escapes, and every row again with `unseen_include = false` → `None`),
  `spend_counts_as_seen_only_with_e` (plan review M2 a: with `unseen_include = false` every `as_seen` is `None`, so
  `spend_last` charges BA's parts; with `true`, `budget::spent()` grows by exactly Σ `part_units` of the `as_seen`
  parts).
  Stub: `finish_seen` = `finish`. Planted: drop the frozen check → the frozen row red. Size ≈ 35.
  files: crates/pin-gitlab-ci/src/{vars.rs,pipeline/mod.rs}, crates/pin-gitlab-ci/tests/externals.rs · verify: TG as_seen_ && TG settle_ && OPT0 · check: `grep -q 'fn finish_seen' crates/pin-gitlab-ci/src/vars.rs` · depends: T4
- [x] V1e1c.T6: `Failed.as_seen` property (outline §3; V §5.2). `tests/fixture_properties.rs`
  `as_seen_only_case_e`: ∀ fixture of the plugin's corpus (the file's existing fixture list) ∀ use `Err(f)`:
  `f.as_seen.is_some()` ⇒ `f.reason.class == Follow` ∧ the text matches `^include .+ (is not read|could not be
  read|is not followed)` ∧ `f.refused.is_none()`; and ∃ use with `as_seen.is_some()` (non-vacuous: the S60 shape built
  inline with `MemFiles`, not added to `common::fixtures()` (`tests/common/mod.rs` l.426), whose `.yml` glob also feeds
  `fixture_snapshots`; plan review L5); env `unseen_include = true`. Test-only; the red is the plant: `tail_check` sets `as_seen: Some(c)` again → red.
  files: crates/pin-gitlab-ci/tests/fixture_properties.rs · verify: TG as_seen_only && OPT0 · check: `grep -q 'fn as_seen_only_case_e' crates/pin-gitlab-ci/tests/fixture_properties.rs` · depends: T5
- [x] V1e1c.T7: X1 — each alias at an include entry gets its own row (D497, rewritten by plan review H1; D426 reversed;
  V1d-3 close-out). Per file, in `discover.rs` `discover_with` (l.272–396), before `out.sort_by_key` (l.365): every
  `Node::Alias { path, span, .. }` (`yaml.rs` l.110–115) whose path is an include entry (`is_include_mapping(path)`:
  `- *e`, `include: *e`), an entry's `project`/`ref`/`<<` key (`[m @ .., Key(k)]` with `is_include_mapping(m)`) or a
  component path (`is_component_path`) becomes `PinTarget::Unsupported { kind: INCLUDE | COMPONENT, line, start, end:
  the alias token's span, value: the token (`*v`), reason: NO_TARGET }` (`project.rs` l.123 made `pub(crate)`). A
  per-file target that no use claims gets its row from the per-file scan (`run/pass.rs` `scan` l.684–720, `lib.rs` l.305
  `policy::unsupported`): one row per alias, on its line, text constant, nothing written. No `Value`/`Scalar` change and
  no memory per scalar (D565 untouched); the scan never expands an alias, so the work is linear in the text. The
  Borrowed use of a `$`-bearing aliased entry keeps its BA row at the anchor (`project.rs` `join` l.144; tests l.734,
  l.747 unchanged). RED (`discover.rs` tests): `x1_alias_at_include_ref_is_unsupported` (`ref: *v` with `&v` in
  `variables:`; two entries aliasing one anchor → two targets, one per alias line; `- *e` twice; `<<: *e`;
  `component: *c`), `x1_alias_elsewhere_is_no_target` (an alias in `variables:`, in an anchored entry outside
  `include:`, under `inputs:`), `x1_alias_bomb_linear` (a 2^16-wide alias tree under `include:`: targets = the alias
  tokens at include positions, no expansion). Stub: the loop matches nothing. Planted: drop the whole-entry and `<<` arms
  → `x1_alias_at_include_ref_is_unsupported` red. Permitted changes: T0's list (discover snapshots of fixtures with an
  alias at an include entry). Size ≈ 20.
  files: crates/pin-gitlab-ci/src/{discover.rs,project.rs} · verify: TG x1_ && TG discover && OPT0 · check: `grep -q 'fn x1_alias_at_include_ref_is_unsupported' crates/pin-gitlab-ci/src/discover.rs` · depends: T6
- [x] V1e1c.T8: Tab retries charge the text they parse (D498; V1e-1a close-out carry-over, T46i F1). `yaml.rs`
  `parse()` (l.1068–1105): a failed walk adds `max(built, c2b[marker.index()])` to `spent` (the marker counts chars,
  `c2b` l.1077 maps them to bytes; `left` counts path bytes, `yaml.rs` l.30–37, and a parsed text byte is charged as
  one), clamped: `*s = (*s + charge).min(path_max)`, `max = path_max.saturating_sub(spent)` (l.1082), and
  `tree_within`'s `*left = left.saturating_sub(spent)` (`yaml/tree.rs` l.176), so `spent ≤ path_max` holds (plan review
  M4: unclamped, debug panics and release wraps — the workspace sets no `overflow-checks` — into an unbounded walk); so `tree_within` (`yaml/tree.rs` l.159–207) draws every retry from the shared
  `left` (D571, D574) and the per-call `RETRY_BUDGET` (l.1024) stays a per-file cap. RED (`yaml/tree.rs` tests):
  `tree_within_failed_walk_charges_parsed_text` (1 MiB quoted scalar, then `k: \tx`: `left` drops ≥ 1 MiB per failed
  walk), `tree_within_retries_shared_across_files` (150 such texts on one `left`: Σ re-parsed bytes ≤ initial `left`
  + Σ `src.len()`), `tree_within_charge_clamped_to_left` (`left` = 10, a failed walk at byte 1 000: `left == 0`, no
  panic in debug; the next `tree_within` on any text gets `PATHS_TOO_LARGE`). Stub: charge `built`. Existing `tree_within_tab_retries_draw_on_the_budget` (l.601) and
  `tree_within_invalid_file_pays_its_walks` (l.615) stay green unchanged. Size ≈ 15.
  files: crates/pin-core/src/{yaml.rs,yaml/tree.rs} · verify: TC tree_within && OPT0 · check: `grep -q 'fn tree_within_failed_walk_charges_parsed_text' crates/pin-core/src/yaml/tree.rs` · depends: T7

### Lane C — case E's lend and settle, case D, N3, N2 (`.worktrees/v1e1c-c`; ∥ P; T9–T14; one leg)

- [x] V1e1c.T9: `unseen::lend` and `names` (D488, D489; §F.3; V §5.9 "names matched: every variable the use reads").
  `lend`: for each use `u` with `Err(f)`, `f.as_seen = Some(c)`, `project.exceeded` none, and every name of
  `names(project, c)` enabled for `AnywayCase::UnseenInclude` (`ctx.policy().anyway`, `policy/decide.rs` l.170):
  `value = Ok(c)`, `Lent.uses[u] = f`. `names`: the names of every `Part::Var` def at any depth and every
  `Part::Computed` name except the join's `@` (`vars.rs` `compose_pair`), memo by `DefId` local to one call (one composition, one scope:
  a definition's nested definitions differ per job scope, so a memo shared across uses could report too few names and
  lend wrongly; plan review L3; a def's parts are walked once per call). RED (`unseen.rs` tests, `fake.rs` models): `lend_needs_every_name` (`$REG/tool:$T2` with `REG|TAG` → kept
  `Err`; `$T2/lib:$TAG` with `TAG` → kept), `lend_off_lends_nothing`, `lend_skips_exceeded_model`,
  `lend_names_memo_bounded` (a 2^16-leaf composition of 17 doubling defs: `steps::tick` ≤ 17·k). Stub: T3's. Planted:
  names = tail def only → `lend_needs_every_name` red. Size ≈ 40.
  files: crates/pin-core/src/run/pass/unseen.rs · verify: TC lend_ && OPT0 · check: `grep -q 'fn lend_needs_every_name' crates/pin-core/src/run/pass/unseen.rs` · depends: Fork A
- [x] V1e1c.T10: E as one more outcome; case D (D490, D491; V §5.4 step 4 l.1020, §5.9 cases table). `share.rs`
  `check_cases` (l.307–335): after the styles, `(Outcome::Unseen(first lent use's VD5 reason), Some(E))` when the
  group has a definition at its site (`name` is `Some`) and a use with `s.seen[u].unseen` set
  (`g.uses.iter().find_map(|&u| s.seen[u].unseen.clone())`, plan review M3); the context case (l.321) is `D` when `g.site.file.is_external()`, else `C` (D503's `None` ends). `Seen.unseen` comes from T3's wiring.
  RED (`share.rs` tests): `case_e_is_last_outcome`, `case_e_none_without_definition` (tail literal at the use site),
  `case_d_tags_followed_context` (row text 45b unchanged), `case_d_off_a_on_row_is_followed_skip` (`dissolve.rs` tests;
  D612: outcomes [Conflict(A), Context(D)], A on, D off → `first_not_enabled` = the context skip). Permitted change:
  T0's D503 test (its expectation `None` → `Some(D)`). Planted: E pushed first → `case_e_is_last_outcome` red.
  Size ≈ 25.
  files: crates/pin-core/src/{share.rs,run/pass/decide.rs,run/pass/dissolve.rs} · verify: TC case_ && TC share && OPT0 · check: `grep -q 'fn case_e_is_last_outcome' crates/pin-core/src/share.rs` · depends: T9
- [x] V1e1c.T11: `unseen::settle` (D488, D492, D493; §F.3). After `guard::check`: a lent use stays `Ok` iff a site
  group holds it (dissolved, pinned at its site, guard passed or row 61) or its group has no definition and a `rep`
  (an ordinary use-site group, R6-2: the held pin is maintained as a use-site literal); every other lent use gets its
  `Failed` back. A group with a definition, a lent use and a `rep` that is not dissolved cannot occur (E's outcome
  makes a row); if it does: `rep = None`, row `unresolved (internal: case E use without its group)` (release `if`).
  Tags: an ordinary use-site group with a kept lent use gets `anyway ∋ UnseenInclude`, `names ∪= names(c)`; a site
  group (`dissolve.rs` l.53–61) gets `names ∪= names(c)` of its lent uses. RED (`unseen.rs` tests):
  `settle_restores_undissolved`, `settle_keeps_site_group_uses`, `settle_keeps_use_site_group`,
  `site_group_names_include_e_names`, `guard_settle_no_rep_for_case_e_definition_group`. Stub: T3's. Planted: settle
  restores nothing → `settle_restores_undissolved` red. Size ≈ 45.
  files: crates/pin-core/src/run/pass/unseen.rs · verify: TC settle_ && TC guard_settle && OPT0 · check: `grep -q 'fn settle_restores_undissolved' crates/pin-core/src/run/pass/unseen.rs` · depends: T10
- [x] V1e1c.T12: Rows and notes of a restored use (D494; V §5.4 step 4a "its E-use keeps VD5's skip row at the use
  site and the group's row is that of its first outcome that is not enabled"). `rows.rs` `group` (l.138–216): members
  whose value is `Err` (only restored lent uses can be) are skipped for `first` and the run-file site; when every member
  is `Err`, `first` falls back to the first member and the reference to the token written at the group's site (plan
  review L4: S60's script-reader first half keeps its definition row). No row for a group with no definition whose
  every member is `Err` (its uses' rows stand, `failed_uses` l.319), nor for a group whose every member is `Err` and
  whose row is its `Outcome::Unseen` skip (D613: with E off no such group forms, so only the uses' VD5 rows show). `notes.rs` `notes`
  (l.133–140): `row[u] = g.row` only for `Ok` members. RED (`rows.rs`, `notes.rs` tests): `restored_e_use_keeps_vd5_row`,
  `group_row_at_definition_not_at_restored_use`, `notes_keep_vd5_for_restored`, `all_restored_definition_group_keeps_row`,
  `unseen_only_row_not_repeated_at_definition`. Planted: drop the `Err` filter in `rows::group` →
  `group_row_at_definition_not_at_restored_use` red; `first` over `Ok` members only →
  `all_restored_definition_group_keeps_row` red. Size ≈ 28.
  files: crates/pin-core/src/run/pass/{rows.rs,notes.rs} · verify: TC rows && TC notes && OPT0 · check: `grep -q 'fn restored_e_use_keeps_vd5_row' crates/pin-core/src/run/pass/rows.rs` · depends: T11
- [x] V1e1c.T13: N3 — a group cleared by the site fixpoint names the site (D495; security-review-3 l.77). `dissolve.rs`
  `sites` (l.143–186) also returns, per group whose flag it clears, the first failed site and whether a definition's
  value is there; `step4a` (l.24–74) gives that group §F.5's text with the step-4 row's class instead of the step-4
  text, which named an enabled case; `rows.rs` `fate` (l.100–108) keeps its status: a conflict first outcome stays
  `unresolved` (exit 1, `--check` 1) unless the row is a later outcome's (S58), §F.5. Plan review M6: V §5.4 step 4a
  says "each group keeps the row of its step-4 outcome" and N3 asked for the text only ("UX only"), so no exit code
  drops. RED (`dissolve.rs` tests): `n3_cleared_group_row_names_site` (f1x2: `$T` for two
  artifacts with A on, one site shared with a use outside the group), `n3_definition_at_site_row`; each asserts the status (`unresolved` for f1x2's conflict-first group, `skipped`
  for a rule-2-first group). Permitted changes: T0's list. Planted: keep the step-4 row →
  `n3_cleared_group_row_names_site` red; `fate` without the later-outcome rule (row ≠ first outcome ⇒ `skipped`) → its
  status red. Size ≈ 28.
  files: crates/pin-core/src/run/pass/{dissolve.rs,rows.rs} · verify: TC n3_ && TC dissolve && OPT0 · check: `grep -q 'fn n3_cleared_group_row_names_site' crates/pin-core/src/run/pass/dissolve.rs` · depends: T12
- [x] V1e1c.T14: Spot N2 — a line unit's followers say why (D496; security-fix-spotcheck-3 l.82). `site_edit.rs`
  `line_units` (l.144–173): a member that writes gets the first refused one's status and the row
  `not written: another image on this line is refused (<first's reason text>)` (§F.6); a refused member keeps its own
  row and status. RED (`site_edit.rs` tests): `n2_follower_row_names_unit`, `n2_refused_member_keeps_own_row`.
  Permitted changes: T0's list. Planted: followers copy the first's row → `n2_follower_row_names_unit` red. Size ≈ 15.
  files: crates/pin-core/src/run/pass/site_edit.rs · verify: TC n2_ && TC site_edit && OPT0 · check: `grep -q 'fn n2_follower_row_names_unit' crates/pin-core/src/run/pass/site_edit.rs` · depends: T13

**Join A** (orchestrator): merge P, then C into `v1e1c`; GATE, DRIFT, NIX; remove `.worktrees/v1e1c-{p,c}`, their
branches and targets.

### Serial after Join A

- [x] V1e1c.T15: S60 end to end (row 80; D487–D494). Fixture `anyway-unseen` (§G.1, T0b's). New `tests/anyway_de.rs`:
  `s60_unseen_include_pinned_at_use_site` (default: no local copy, `api-includes = false`; `unseen-include-match =
  "REG|TAG"`: `image: $REG/app:$TAG@sha256:<d>  # <tag>` at the use site, row `pinned … (resolved anyway:
  unseen-include; $REG, $TAG)`, JSON `resolved_anyway: ["unseen-include"]`; `$REG/tool:$T2` stays `skipped (include
  <label> is not read (no local copy; api-includes = false))`; the run file differs only in the spliced range),
  `s60_follow_false`, `s60_template` (each its own VD5 reason for the tool image). Each asserts the exact row set (plan
  review M1): app pinned; `lit` (`$REG/lit:1.0`, D492) pinned at its site `(resolved anyway: unseen-include; $REG)`;
  the tool's VD5 row; no row at a definition line (`REG`, `TAG`, `T2`). Keys off is T0b's golden (GOLD2). Test-only;
  the red is the plant (moved from T19, plan review M1): `check_cases` omits `Outcome::Unseen` → app's group has no
  outcome and a rep → settle's row `unresolved (internal: case E use without its group)` → red. (`lend` when any name is
  enabled leaves no trace here — the tool's group [E] is not enabled for `T2` and prints no row, D613 — so that plant
  is T9's and T20's.)
  files: crates/pin-toolkit/tests/anyway_de.rs · verify: `cargo test -p pin-toolkit --test anyway_de` && OPT0 · check: `grep -q 'fn s60_unseen_include_pinned_at_use_site' crates/pin-toolkit/tests/anyway_de.rs` · depends: Join A
- [x] V1e1c.T15a: Fix — step 7 blocks every case E pin (D614; found by T15's tests). The post-check's second model fails a
  lent use again (VD5: the include stays unread) while the first holds it `Ok`, so app and `lit` got `unresolved (internal:
  edit changes another reference)`. `unseen::settle` returns the uses it keeps lent; `post::check` takes them with
  `member` and `changed` compares them by the second use's `as_seen` (`seen`). RED: `anyway_de.rs` (3 tests, committed
  first); unit `lent_use_compares_as_seen` (planted: `seen` ignores `lent` → red), `unlent_use_failing_again_is_blocked`.
  Test fix: `lit`'s write is `$REG/lit:1.0@<d>` with no tag comment (BA's use-site pin of a literal tag; T15's draft
  said `  # 1.0`). Open: `post::updated` (D568) compares the same way without the loan (an include update in an E run
  would call a lent use stale); not covered here.
  files: crates/pin-core/src/run/{pass.rs,pass/post.rs,pass/unseen.rs}, crates/pin-toolkit/tests/anyway_de.rs · verify: TC lent_ && `cargo test -p pin-toolkit --test anyway_de` && OPT0 · check: `grep -q 'fn lent_use_compares_as_seen' crates/pin-core/src/run/pass/post.rs` · depends: T15
- [x] V1e1c.T16: S59 end to end (row 79; D491). Fixture `anyway-followed-d` (§G.1, T0b's; a copy of `anyway-followed` with
  `followed-definition-match = "TAG"`; `anyway-followed` itself is unchanged, row 45b's test reads it). In
  `tests/anyway_de.rs`: `s59a_followed_definition_pinned_at_use_site` (`--api-includes`, wiremock; global
  `trusted-registries`: `…/app:$TAG@sha256:<d>  # 1.0` at the use site; the followed `tag.yml` is not written; one
  registry request), `guard_s59b_no_request` (no `trusted-registries`: row 61 `skipped (text from <label> would be sent
  to registry.example.com, which is not a trusted registry (leak guard; …))`; the registry stub receives no request).
  Test-only; the red is the plant: `step4a` after `guard::check` in `over()` → `guard_s59b_no_request` red (a request).
  files: crates/pin-toolkit/tests/anyway_de.rs · verify: `cargo test -p pin-toolkit --test anyway_de` && OPT0 · check: `grep -q 'fn guard_s59b_no_request' crates/pin-toolkit/tests/anyway_de.rs` · depends: T15
- [ ] V1e1c.T17: CHECKPOINT REVIEW (fresh read-only subagent, `review` card, not Opus): diff `BA..HEAD`, plan §C–§F,
  §E. Output `$RD/checkpoint-1.md`; fixes `T17a…` (RED first, spot check each); decisions from D614 on (D610–D613 are the plan review's; §L L5).
  files: — · verify: review file exists, verdict line · check: — · depends: T16
- [ ] V1e1c.T18: SECURITY REVIEW (∥ T17; Opus, `model: "anthropic/claude-opus-5-5"`, read-only). Scope: §G.2 S1–S12, the
  lend/settle order around the leak guard, the restore rule, case D's writes, every new text (rows, notes, JSON,
  `--debug`), X1's row, the tab-retry bound. Output `$RD/security-review-1.md`; fixes `T18a…` (RED first, spot check
  each).
  files: — · verify: review file exists, verdict line · check: — · depends: T16
- [x] V1e1c.T17a (= T18a): Fix — `post::updated` (D568) honours the loan (checkpoint M1, security T18a). `lent` is
  hoisted above the call; the comparison moves to `stale_of(first, without, lent)` and compares a lent use by
  `seen(&without.uses[j], lent)` (D614's helper), so a kept E use that does not read the moved include is no longer
  stale. RED: unit `lent_use_unchanged_as_seen_is_not_stale` (red before the fix: `{0}`); e2e
  `e_pins_survive_unread_include_update` in `follow_gate.rs` (its tag-list stub; S60 with a `template:` include and a
  read `acme/go@v1.0`, `--update --api-includes`; plant `seen(.., false)` → `app`/`lit` `skipped (include acme/go@v1.0:… is
  updated to v1.1, which was not read in this run; run again)`). Guard: `unlent_or_changed_lent_use_stays_stale`.
  files: crates/pin-core/src/run/pass/post.rs, crates/pin-toolkit/tests/follow_gate.rs · verify: TC post:: && TT e_pins_survive && OPT0 · check: `grep -q 'fn lent_use_unchanged_as_seen_is_not_stale' crates/pin-core/src/run/pass/post.rs` · depends: T17, T18
- [x] V1e1c.T17b: Fix — `lend` lends a use that reads no name only under the blanket key (D615; checkpoint M2).
  `Policy::anyway_all(case)` (the key `true`) beside `anyway_any`; `lend` skips a name-less use unless it holds. RED:
  unit `lend_literal_only` (literal-only VD5 use with `as_seen`: lent under `unseen-include-match = ".*"` before the
  fix). E2e `e_literal_only_token_is_an_ordinary_pin` (`anyway_de.rs`): the M2 shape is not reachable through
  gitlab-ci (`pipeline/uses.rs` keeps only scalars holding `$`, so `image: <reg>/plain:1.0` behind the unread include is
  a per-file pin, never VD5, under the regex and the blanket key alike, no `resolved anyway` suffix); it locks that shape.
  files: crates/pin-core/src/{policy/decide.rs,run/pass/unseen.rs}, crates/pin-toolkit/tests/anyway_de.rs · verify: TC lend_ && `cargo test -p pin-toolkit --test anyway_de` && OPT0 · check: `grep -q 'fn lend_literal_only' crates/pin-core/src/run/pass/unseen.rs` · depends: T17a
- [x] V1e1c.T17c: Test — D614's mutation gap (checkpoint L1). `lent_use_changed_as_seen_is_blocked` (`post.rs`): a held
  lent use whose second-model `as_seen` is not the planned text blocks the pin (`lent_check_seen`). Test-only; the red
  is the plant: `changed` skips lent uses (`|| read.lent.contains(&k)`) → this test red, D614's two tests still green.
  files: crates/pin-core/src/run/pass/post.rs · verify: TC lent_ && OPT0 · check: `grep -q 'fn lent_use_changed_as_seen_is_blocked' crates/pin-core/src/run/pass/post.rs` · depends: T17b
- [x] V1e1c.T17d: Fix — "names set and no `anyway` = case E" made explicit (checkpoint L2). `GroupPlan.unseen: bool`,
  set by `settle` for an ordinary group holding a lent use; `rows::group` and `site_keys` read it instead of non-empty
  `names`; `GroupPlan.names` doc corrected; `unseen.rs` module doc's T3 scaffold note and `fake.rs`'s `build-up:
  V1e1c.T3` allow removed. RED: `ordinary_e_group_row_has_unseen_suffix` extended (a held lent use reading no name, D615's
  blanket loan: no keys before, `resolved anyway: unseen-include` after) and `settle_keeps_use_site_group` (`unseen` set
  for the ordinary group only; `site_group_names_include_e_names`: not for a site group).
  files: crates/pin-core/src/run/{pass.rs,pass/rows.rs,pass/unseen.rs,pass/fake.rs} · verify: TC rows && TC settle_ && OPT0 · check: `grep -q 'pub unseen: bool' crates/pin-core/src/run/pass.rs` · depends: T17c
- [x] V1e1c.T18b: Fix — restored lent uses never reach a stale-pin lookup (security review L). `stale::context_rows`
  takes only `Ok` uses; `guard::may_look_up` judges a failed use by `f.seen()` (fail closed on followed text). Both are
  behaviour-neutral today: `recorded_tag` already returns `None` for an `Err` value and `stale::failed` lends `Ok`.
  RED (unit models, no e2e reaches it): `may_look_up_failed_followed_text_refused` (`true` before the fix);
  `stale_restored_lent_use_no_lookup` (a use parsed and decided while lent, then VD5 with `as_seen` holding followed
  `$T`, untrusted host): green on the unfixed code because `recorded_tag` drops it; with the plant `recorded_tag` reads
  `f.seen()` for `Err` it is red (`(0, 1)`: one `resolve_use`), and the filter turns it green with the plant in place.
  files: crates/pin-core/src/run/pass/{stale.rs,guard.rs} · verify: TC stale && TC guard && OPT0 · check: `grep -q 'fn may_look_up_failed_followed_text_refused' crates/pin-core/src/run/pass/stale.rs` · depends: T17d
- [x] V1e1c.T18e: Fix — E's name list is bounded (security review N). `rows::site_keys` clips each name to `NAME_MAX`;
  `report::suffix` caps the list like `uses` (three, then `… +{n} more`). `VarKeys.names` is `#[serde(skip)]`, so the
  JSON never carried it (locked by `report_json_ignores_var_notes_and_names`).
  RED: `e_row_names_are_clipped` (74 chars, want 65), `suffix_resolved_anyway_caps_names` (`$D, $E` listed).
  files: crates/pin-core/src/{run/pass/rows.rs,report.rs} · verify: TC rows && TC report && OPT0 · check: `grep -q 'fn suffix_resolved_anyway_caps_names' crates/pin-core/src/report.rs` · depends: T18b
- [x] V1e1c.T18f: Fix — `unseen::lend` moves `as_seen` into the lent `Ok` instead of cloning it; `settle` moves it
  back into the failure it restores (security review N: no second copy while `Lent` lives). The `ignore` pattern that
  hides a lent use's VD5 row stays (D618, the user's choice). RED: `lend_gives_the_composition_and_keeps_the_failure`
  (the kept failure still had `as_seen`); `settle_restores_undissolved` locks the round trip.
  files: crates/pin-core/src/run/pass/unseen.rs, docs/plans/v1e1c-cases-de.md · verify: TC unseen && OPT0 · check: `grep -q '| D618 |' docs/plans/v1e1c-cases-de.md` · depends: T18e

**Fork B** (orchestrator; disk rule: A1 ∥ A2, then A3): test-only lanes; the planted violation is each task's red.
Each lane owns one new test file and its fixtures (prefix = lane file stem).

### Lane A1 — case E variants (`.worktrees/v1e1c-a1`; `tests/anyway_e.rs`; T19–T22)

- [x] V1e1c.T19: S60 script-reader variant (V rev. 7 M2). S5's shape (`APP_VERSION` read by `script: docker push
  …:$APP_VERSION-$CI_COMMIT_TAG`) plus an unread include: `unseen-include-match = "APP_VERSION"` only → definition row
  `skipped ($APP_VERSION is also used at <f>:<l> (script))`, the use keeps its VD5 row, nothing written; with
  `other-readers-match = "APP_VERSION"` too → pinned at the use site (`resolved anyway: other-readers, unseen-include`).
  The first half's definition row also checks L4's fallback (T12). Planted: `settle` keeps every lent use → the first
  half's use row red (no VD5 row). Second plant (the outline's plant 3; plan review M1): `check_cases` returns
  `[Unseen]` alone for a group with a lent use → the first half pins → red.
  files: crates/pin-toolkit/tests/anyway_e.rs, crates/pin-toolkit/tests/fixtures/anyway_e-*/** · verify: `cargo test -p pin-toolkit --test anyway_e` && OPT0 · check: `grep -q 'fn s60_script_reader_variant' crates/pin-toolkit/tests/anyway_e.rs` · depends: Fork B
- [x] V1e1c.T20: S60 artifacts and tail variants. `TAG` for two artifacts + unread include, E on: `unresolved ($TAG is
  used for different artifacts: …)`; with A on too: both pinned at their sites. Digest variant
  (`TAG: "1.0@sha256:…"`, A and E on: every outcome enabled, not dissolvable, `pin_tag` `None`) → the step-4 row
  `unresolved ($TAG is used for different artifacts: …)`, exit 1. Tail variant (§O O2): `image: $T2/lib:$TAG` with `T2`
  = the registry stub's host and path (plan review L7: S60's `T2: "2.0"` would send a planted request to host `2.0`),
  `unseen-include-match = "TAG"` → stays VD5, no request. Tests `s60_artifacts_variant`, `s60_tail_variant`. Planted:
  `names` = tail def only → `s60_tail_variant` red (pinned); `lend` lends when any name is enabled → the same red; E
  pushed before the conflict → the digest variant red (E's skip or no row, exit 0; plan review M1: `first_not_enabled`
  hides E's position whenever an outcome is not enabled).
  files: crates/pin-toolkit/tests/anyway_e.rs, crates/pin-toolkit/tests/fixtures/anyway_e-*/** · verify: `cargo test -p pin-toolkit --test anyway_e` && OPT0 · check: `grep -q 'fn s60_tail_variant' crates/pin-toolkit/tests/anyway_e.rs` · depends: T19
- [x] V1e1c.T21: E rerun (S62's shape for E; R6-2, rev. 7 H1, L1). On T15's output: a second run writes nothing,
  rows `ok (resolved anyway: unseen-include; $REG, $TAG)`, exit 0; `TAG` bumped → `--check` exits 1, a run re-pins
  digest and comment, no moved-tag reason; E off again → VD5 row, no registry request, the digest stays (rev. 7 L1
  exception). Planted: `check_cases` adds `Outcome::Unseen` to groups without a definition (D492 reverted) → second
  run's rows red.
  files: crates/pin-toolkit/tests/anyway_e.rs · verify: `cargo test -p pin-toolkit --test anyway_e` && OPT0 · check: `grep -q 'fn e_rerun_maintains_pin' crates/pin-toolkit/tests/anyway_e.rs` · depends: T20
- [x] V1e1c.T22: E is opt-in and bounded (VD66; §G.2 S5, S7). `e_off_changes_nothing` (plan review M1, split):
  (i) ∀ corpus in `variables_anyway.rs` `CORPORA` (no unread include), `ANYWAY_ALL` vs `ANYWAY_ALL` + E for `.*`:
  identical rows, JSON and files; (ii) the S60 fixture with `unseen-include-match = "TAG"` only: `lit` (`$REG/lit:1.0`,
  reads `REG` only) keeps its VD5 row, nothing written, no registry request. With every key off GOLD2 (T0b) is the
  proof. `e_alias_bomb_bounded`: a run file with 2^16-wide alias-shared
  definitions and an unread include, E on for `.*`: the run ends within the model budget (rows `exceeded`-class), no
  lend. Planted: `lend` ignores `enabled` → (ii) red (`lit` pinned, D492); E treated as on for every name (`unseen_include`
  forced `true` and `lend` ignoring `enabled`) → `keys_off_goldens` (GOLD2) red.
  files: crates/pin-toolkit/tests/anyway_e.rs, crates/pin-toolkit/tests/support/mod.rs (A1 owns it, §B.3) · verify: `cargo test -p pin-toolkit --test anyway_e` && OPT0 · check: `grep -q 'fn e_off_changes_nothing' crates/pin-toolkit/tests/anyway_e.rs` · depends: T21

### Lane A2 — case D, not-cases, guard (`.worktrees/v1e1c-a2`; `tests/anyway_d.rs`; T23–T26)

- [x] V1e1c.T23: Case D shapes (row 79 vs 45b). Two run-file uses of the followed `TAG` → both pinned at their sites,
  JSON `resolved_anyway: ["followed-definition"]`, suffix names `$TAG` only; `outside-run-match = "TAG"` with D off →
  row 45b unchanged (D503 kept for C). D612 (plan review M2 c): T0b's `anyway-followed-conflict` with
  `different-artifacts-match = "TAG"`, D off → `skipped ($TAG is defined in <label>, an external include (read only))`,
  exit 0 (BA: `unresolved (… different artifacts …)`, exit 1; its `ANYWAY_OFF` golden keeps BA's):
  `d_off_a_on_names_followed_definition`. Planted: the context case is `C` for a followed site again → red.
  files: crates/pin-toolkit/tests/anyway_d.rs, crates/pin-toolkit/tests/fixtures/anyway_d-*/** · verify: `cargo test -p pin-toolkit --test anyway_d` && OPT0 · check: `grep -q 'fn d_two_uses_pinned' crates/pin-toolkit/tests/anyway_d.rs` · depends: Fork B
- [x] V1e1c.T24: Case D upstream change (V §5.9 case D: "re-pinned by the next run that reads it (--check fails until
  then)"). After T16's pin, the served `tag.yml` says `TAG: "1.1"`: `--check` exits 1; a run re-pins digest and
  comment `# 1.1`; served `1.0` again with the comment kept and the digest unchanged → `ok`. Planted: `record_differs`
  returns `false` → red.
  files: crates/pin-toolkit/tests/anyway_d.rs · verify: `cargo test -p pin-toolkit --test anyway_d` && OPT0 · check: `grep -q 'fn d_upstream_change_repins' crates/pin-toolkit/tests/anyway_d.rs` · depends: T23
- [x] V1e1c.T25: S61 (c) and the not-cases for D and E (S61; V §5.9 "Not cases"). S44's shape with its file read,
  `other-readers = true` (the only use in a followed file) → nothing written, rows as without the setting
  (`s61c_followed_use_only`). E never joins for a frozen definition (conditional include), a `parallel:matrix` name, a
  `rules:variables` name, a run-time name: rows as with E off (`s61_e_never_joins`). Planted: `dissolvable` drops its run-file check →
  `s61c_followed_use_only` red; T5's frozen check dropped → the frozen row red.
  files: crates/pin-toolkit/tests/anyway_d.rs, crates/pin-toolkit/tests/fixtures/anyway_d-*/** · verify: `cargo test -p pin-toolkit --test anyway_d` && OPT0 · check: `grep -q 'fn s61c_followed_use_only' crates/pin-toolkit/tests/anyway_d.rs` · depends: T24
- [x] V1e1c.T26: Guard and markers for D and E (§G.2 S1–S4). Every sink (rows, `-v` notes, warnings, JSON, `--debug`,
  error texts) of the S59 and S60 fixtures, both modes: `assert_no_marker` (the followed file's `UNUSED` marker);
  suffix names ⊆ the names the use reads; `guard_s59b_text_not_sent` (a variant `TAG: "never-sent-tag"`: the string is
  in no request and no output); `guard_e_no_request` (plan review M5, §G.2 S1 for E: `--api-includes`; `REG` from a
  served include; a second include answers 404, `could not be read`; `TAG` in the run file; `unseen-include-match =
  "REG|TAG"`; no `trusted-registries` → row 61 for the site group, no registry request; D492 variant
  `image: $REG/lit:1.0` → its VD5 row only, row 61 dropped (N2), no request). Planted: site-group names take every def
  of the followed file → the suffix check red; `guard::check` skips groups holding lent uses → a request →
  `guard_e_no_request` red. A2 never edits `tests/support/mod.rs` (§B.3).
  files: crates/pin-toolkit/tests/anyway_d.rs · verify: `cargo test -p pin-toolkit --test anyway_d` && OPT0 · check: `grep -q 'fn guard_s59b_text_not_sent' crates/pin-toolkit/tests/anyway_d.rs` · depends: T25

**Join A1/A2** (orchestrator): merge A1, then A2; GATE, DRIFT, NIX; remove their worktrees, branches and targets; then
open A3.

### Lane A3 — residuals end to end (`.worktrees/v1e1c-a3`; `tests/anyway_residuals.rs`; T27–T30)

- [x] V1e1c.T27: N3 and N2 end to end. `n3_row_names_site` (P2's shape: the row names `<file>:<line>`, not `$T is used
  for different artifacts`; status `unresolved`, exit 1, `--check` exit 1, as P2 at BA; plan review M6); `n2_follower_row` (P3's line: python's row `not written: another image on this line is
  refused (edit site has escapes)`; the line byte-identical). Planted: T13 and T14 reverted one at a time → red.
  files: crates/pin-toolkit/tests/anyway_residuals.rs, crates/pin-toolkit/tests/fixtures/anyway_residuals-*/** · verify: `cargo test -p pin-toolkit --test anyway_residuals` && OPT0 · check: `grep -q 'fn n3_row_names_site' crates/pin-toolkit/tests/anyway_residuals.rs` · depends: Join A1/A2
- [x] V1e1c.T28: X1 end to end. P1's shapes: each aliased include `ref` has a row at its alias line (`skipped (no
  editable position: the value comes from an anchor or !reference)`), nothing written, no text of the anchored value in
  the row. The `$` variant (`&v $REF`): the alias row and BA's anchor row. Planted: T7's loop matches nothing → red (no row).
  files: crates/pin-toolkit/tests/anyway_residuals.rs, crates/pin-toolkit/tests/fixtures/anyway_residuals-*/** · verify: `cargo test -p pin-toolkit --test anyway_residuals` && OPT0 · check: `grep -q 'fn x1_aliased_ref_has_row' crates/pin-toolkit/tests/anyway_residuals.rs` · depends: T27
- [x] V1e1c.T29: Tab retries across followed files (D498). 40 followed files (wiremock, `--api-includes`), each under
  the 1 MiB followed-file cap (`merge.rs` l.378 `TooLarge` refuses a larger file before any walk; plan review M1): a
  960 KiB quoted scalar plus K = 20 `kN:\tx` lines (K × file size < `RETRY_BUDGET` 64 MiB, so each file alone parses).
  The files past the shared budget get P7's `PATHS_TOO_LARGE` row; the count is derived (n = ⌊(`left` after the run
  file) / c⌋, c = the per-file charge measured in the test with `yaml::tree_within`), not a literal; the pass reads each file once. Wall time is §J's (P5). Planted: T8's
  charge reverted → every file parsed (rows differ) → red.
  files: crates/pin-toolkit/tests/anyway_residuals.rs, crates/pin-toolkit/tests/support/mod.rs (served files, after Join A1/A2) · verify: `cargo test -p pin-toolkit --test anyway_residuals` && OPT0 · check: `grep -q 'fn tab_retries_share_the_budget' crates/pin-toolkit/tests/anyway_residuals.rs` · depends: T28
- [x] V1e1c.T30: `<local>` (L2's first branch; D500). ∀ fixture and variant of `follow_api.rs` `CORPORA` and the S60
  fixture: every row, note and JSON reason matching `is not read \((.+)\)` has `<local>` = `no local copy` followed by
  `; ` and its remote part (no local source is read in this version, D511); every `sources` local entry adds the note
  `local paths are not read in this version`. Planted: `follow.rs` `not_allowed` (l.412) drops `no local copy; ` → red.
  files: crates/pin-toolkit/tests/anyway_residuals.rs · verify: `cargo test -p pin-toolkit --test anyway_residuals` && OPT0 · check: `grep -q 'fn local_reason_is_no_local_copy' crates/pin-toolkit/tests/anyway_residuals.rs` · depends: T29

**Join A3** (orchestrator): merge A3; GATE, DRIFT, NIX; remove its worktree, branch and target.

### Serial close

- [x] V1e1c.T31: ACCEPTANCE SWEEP. Re-plant every §E and §G.2 plant (one at a time, on a scratch branch), each red
  seen, reverted; GATE NIX DRIFT LEGS BUILDS OPT0 SPEC0; no `build-up: V1e1c` marker; `as_seen: Some` only in
  `vars.rs` `finish_seen` and tests (grep); `assert_no_marker` call counts per new test file ≥ §G.1b; every §E/§G.2 box
  ticked; log `$RD/acceptance-1.md`.
  files: docs/plans/v1e1c-cases-de.md (boxes) · verify: GATE && NIX && OPT0 && SPEC0 · check: `! grep -q '^|.*\[ \]' docs/plans/v1e1c-cases-de.md && grep -q '^|.*\[x\]' docs/plans/v1e1c-cases-de.md` · depends: Join A3, T17*, T18*
- [x] V1e1c.T32: README. "Behaviour changes (V1e-1c)" (§D); the `[pin.resolve-anyway]` example (l.3060–3075) and key
  table (l.1833–1836) lose "parsed and shown, no effect yet" for D and E; case D and E paragraphs (what is pinned,
  where, the names matched, the guard); Security: E trusts that the unread include does not redefine the matched
  names — nor set them through job-level `variables:`, a later include or `workflow:rules:variables` there (plan review
  L8); turning E off again leaves the pins unchecked (rev. 7 L1: remove them by hand); X1, N2, N3 rows (N3 keeps the
  step-4 status); D612's row change; an E rerun row carries the resolved-anyway suffix, a D rerun row none (plan review
  N1, §O O5); the tab-retry limit is shared by a pass. Key texts (plan review M7): `crates/pin-core/src/keys.rs` l.901,
  908, 915, 922 lose "(parsed and shown; inert until V1e-1)"; regenerate `cargo run -q -p pin-toolkit -- config schema
  --repo > crates/pin-toolkit/schemas/repo.schema.json` (4 hits; `cli.rs` `committed_schemas_match` l.1362); a `config`
  snapshot holding those texts is a SNAP0 exception (none at planning). RED: `tests/readme_keys.rs`
  `readme_behaviour_changes_v1e1c`; `bash scripts/check-readme-anchors.sh`.
  files: README.md, crates/pin-toolkit/tests/readme_keys.rs, crates/pin-core/src/keys.rs, crates/pin-toolkit/schemas/repo.schema.json · verify: TT readme_ && TT committed_schemas_match && bash scripts/check-readme-anchors.sh · check: `grep -q 'Behaviour changes (V1e-1c)' README.md` · depends: T31
- [x] V1e1c.T33: CLOSE-OUT. Main spec §12 rows D486–D500, D610–D613 (+ any from D614 on); D426 and D439 annotated (D426
  reversed by D497; D439 stays until V1e-1d); §14.1 "V1e-1c close-out" (built; deviations; carry-overs: the yaml tree
  drop, a compact Value and the multi-tag comment to V1e-1d (D499); X1 for `!reference` per §L L6; `<local>` failure texts to V1e-2
  with local reads (D500); V1e-1b's N1 widening to V1e-2 (§L L4)); V §5.9 "As built" names D612. V spec: §5.9 "As built (V1e-1c)", §5.4
  step 4a the N3 sentence (D495), the planted list (l.2312–2319) names S60's tail variant (§O O2), §15 l.2636 answered
  (D487: `finish_seen`, no second pass), §15.1 row 11 "V1e-1c built"; outline §1 row ticked. SPEC0 ends here.
  files: docs/superpowers/specs/2026-11-09-pin-toolkit-design.md, docs/superpowers/specs/2026-11-12-variable-resolution-design.md, docs/plans/v1e1-outline.md · verify: TT readme_keys · check: `grep -q 'V1e-1c close-out' docs/superpowers/specs/2026-11-09-pin-toolkit-design.md` · depends: T32
- [x] V1e1c.T34: FINAL REVIEW (Opus, `model: "anthropic/claude-opus-5-5"`, read-only, scratch under `.tmp/`): `BA..HEAD`
  against this plan, the spec rows of §E and main's brief. Output `$RD/final-review-1.md`; fixes `T34a…` (RED first,
  spot check each).
  files: — · verify: verdict approve · check: — · depends: T33
- [x] V1e1c.T34a: X1 alias rows after the `shared_line` count (D619; final review #1). RED: `discover` test
  `x1_alias_does_not_clear_shared_line` (both shapes keep `shared_line == false`). `discover.rs` collects the alias rows
  in `alias_rows`, runs the count, then extends and sorts.
  files: crates/pin-gitlab-ci/src/discover.rs, docs/plans/v1e1c-cases-de.md · verify: TG x1_alias && OPT0 · check: `grep -q 'alias_rows' crates/pin-gitlab-ci/src/discover.rs` · depends: T34
- [x] V1e1c.T34e: tab retries share the path budget, ms-level (D498; final review #1). `pipeline/load.rs`
  `tab_retries_share_the_path_budget` (two followed files fit, the third is `TooLarge`); e2e `tab_retries_share_the_budget`
  marked `#[ignore = "release"]` (precedent `budget_memory.rs`).
  files: crates/pin-gitlab-ci/src/pipeline/load.rs, crates/pin-toolkit/tests/anyway_residuals.rs, docs/plans/v1e1c-cases-de.md · verify: TG tab_retries_share && TT anyway_residuals && OPT0 · check: `grep -q 'fn tab_retries_share_the_path_budget' crates/pin-gitlab-ci/src/pipeline/load.rs` · depends: T34
- [x] V1e1c.T34b: README keys-off sentence names the right items (README.md:1110; final review #1).
  files: README.md, docs/plans/v1e1c-cases-de.md · verify: TT readme_keys && bash scripts/check-readme-anchors.sh · check: `grep -q 'rows of \*Aliases at include entries\* and the tab-retry' README.md` · depends: T34
- [x] V1e1c.T34c: D498 wording: the tab-retry budget is 64 MiB per file; the charge is to the shared 256 MiB key-path budget (README :1153 and :2745; final review #1).
  files: README.md, docs/plans/v1e1c-cases-de.md · verify: TT readme_keys && bash scripts/check-readme-anchors.sh · check: `grep -q 'budget is 64 MiB per file' README.md` · depends: T34
- [x] V1e1c.T34d: site-group item covers every refused site group without a representative, not only the leak guard (T18d; final review #1).
  files: README.md, docs/plans/v1e1c-cases-de.md · verify: TT readme_keys && bash scripts/check-readme-anchors.sh · check: `grep -q 'for instance the' README.md` · depends: T34
- [x] V1e1c.T34f: the 3-name suffix cap is its own item for every resolved-anyway row, A–C included (README.md; final review #1).
  files: README.md, docs/plans/v1e1c-cases-de.md · verify: TT readme_keys && bash scripts/check-readme-anchors.sh · check: `grep -q 'Resolved-anyway suffix' README.md` · depends: T34

## Design notes (not router tasks; read first)

### §A Motivation

**A.1 Requirement.** V1d-3 built resolve anyway for cases A–C and parsed D and E inert (D410). Case D pins a run-file
use of a definition that lives in a followed (read-only) external file — today row 45b (D503) skips it. Case E pins a
use that VD5 skips because an external include was not read — today rows 43b, 43c, 63, 82 skip every variable use of
the pipeline. Both are opt-in per name (`followed-definition-match`, `unseen-include-match`), pin at the run-file use
site only, run before the leak guard and never bypass it (S59). For E the plugin must say what the use would compose to
from the files that were read: `Failed.as_seen` (V §5.2), today wrongly set by `tail_check` for policy refusals. E
joins the group of its tail definition and is one more outcome there (rev. 7 M2), so rules 1, 2, 2b, 4 and the
context/followed skips still decide. Residuals: N3, spot N2, X1 (V1d-3 close-out), the tab-retry charge (V1e-1a
close-out), `<local>` L2.

**A.2 Touch points at BA** (T0 verifies; numbers at planning):
- `crates/pin-core/src/origin.rs`: `Part` l.124 (`Literal`, `Var{def,parts}`, `Computed{name,value}`), `Composed`
  l.143, `Use<T>` l.164, `Failed` l.179 {reason, defs, as_seen}; `FileId::is_external` l.24.
- `crates/pin-gitlab-ci/src/vars.rs`: `compose` l.763, `compose_all` l.786–811 (`compose_pair` joins with
  `Part::Computed{name:"@"}`), `undefined` l.1002, `finish` l.1021–1037, `tail_check` l.1065–1083 (`as_seen: Some(c)`
  for computed tail and `edit site has escapes`, class `Policy`); `Defs.frozen_sites` l.141, `frozen_at` l.271.
- `crates/pin-gitlab-ci/src/pipeline/mod.rs`: `Built` l.138–161 (`broken: Option<Skip>` = first `p.broken`, l.168),
  `build` l.165–216, settle map l.500–510 (`clipped(tail_check(also_read(..)))`), `spend_last` l.522–531, `over` l.545,
  `also_read` l.556, `entry_uses_of` l.767–830 (borrowed l.810–811, dedup l.784–796), `gates` l.843, `outcome` l.852;
  test `settle_applies_tail_check` l.1281 (asserts `as_seen.is_some()` l.1295).
- `crates/pin-gitlab-ci/src/pipeline/merge.rs` `external_cause` l.108–122, `external` l.205–231, `TooLarge` l.378;
  `pipeline/include.rs` `enum Cause` l.207–235, `render` l.399–436.
- `crates/pin-gitlab-ci/src/project.rs` `with_target` l.163– (l.171 reads `f.as_seen`), `NO_TARGET` test l.686;
  `inputs_of` l.404; `pipeline/value.rs` `Scalar` l.36–60, `aliased` l.380–383, `Ctx::anchor` memo l.474–491 (one
  `Rc<Scalar>` per anchor, VD25); `discover.rs` `discover_with` l.272–396 (aliases l.302–311, include pairs l.340–364,
  sort l.365); `pipeline/entries.rs` `entry_uses` l.38–83 (only `$`-bearing entries); `crates/pin-core/src/yaml.rs`
  `MAX_PATH_BYTES` l.30–37 (path bytes), `Node::Alias {path, id, span, parent}` l.110–115, `Node::Tagged` (no span)
  l.116–121, l.725–731, `RETRY_BUDGET` l.1024, `parse` l.1068–1105 (`c2b` l.1077, `max` l.1082); `yaml/tree.rs` `tree_within` l.159–207, tests l.601, l.615.
- `crates/pin-core/src/share.rs`: `Seen` l.29–40, `Group` l.67, `groups` l.78–110, `Outcome` l.264–293,
  `check_cases` l.307–335 (D503 l.320–321), `context` l.398–414 (row 45b text).
- `crates/pin-core/src/run/pass.rs` `over` l.280–311 (decide → check → step4a l.291 → guard l.292 → notes l.293 …),
  `one_line_tag` l.429–467, `shared_comment` l.471–481, `recorded_tag` l.501–515.
- `crates/pin-core/src/run/pass/`: `decide.rs` `uses` l.25–66, `plans` l.159–199; `dissolve.rs` `step4a` l.24–74,
  `first_not_enabled` l.81–87, `dissolvable` l.95–117, `sites` l.143–186 (`steps::tick` l.155); `guard.rs` `check`
  l.81–111; `rows.rs` `group` l.138–216, `failed_uses` l.319; `notes.rs` `read` l.70–95, `notes` l.123–140;
  `stale.rs` `held` l.44, `failed` l.181–205 (D438), test helper l.427; `site_edit.rs` `guard` l.117–134,
  `line_units` l.144–173; `fake.rs` `use_err` (l.651, l.713).
- `crates/pin-core/src/policy/anyway.rs` (`AnywayCase::{…, FollowedDefinition, UnseenInclude}`, `ALL`, `key()`),
  `policy/decide.rs` l.170 (`anyway(case, name)`); `crates/pin-core/src/follow.rs` texts l.371–452 (`NOT_READ_OFF`
  l.380, `not_allowed` l.412, `LOCAL_LATER` l.448).
- `crates/pin-gitlab-ci/src/lib.rs` `pin_tag` l.196, `reads_record` l.215, `record_differs` l.225, `anyway_pin` l.321.
- Toolkit: keys only (`config/mod.rs`, `show.rs`, `schemas/repo.schema.json`); tests `follow_api.rs`
  (`row45b_followed_definition_skipped` l.1201, fixture `anyway-followed/`), `variables_anyway.rs` (`S61C` l.178,
  `CORPORA` l.238, `anyway_off_goldens` l.308), `support/mod.rs` (`run_pass_repo` l.440, `ANYWAY_ALL` l.563 A–C,
  `ANYWAY_OFF` l.568), `readme_keys.rs` l.661, `cli.rs` `committed_schemas_match` l.1362; README l.1833–1836 (no
  description column), l.3070, l.3072; `crates/pin-core/src/keys.rs` l.901, 908, 915, 922 ("inert until V1e-1").
- pin-core env and policy: `plugin.rs` `ProjectEnv` l.343–375, `Default` l.376; `run/pass/prescan.rs` `env` l.12–18;
  `policy/decide.rs` `anyway` l.54; `policy/anyway.rs` `setting` l.88, `any` l.100; `rows.rs` `fate` l.100–108;
  `run/pass.rs` `scan` l.684–720 (unclaimed per-file targets); pin-gitlab-ci `lib.rs` `ignore_key` l.100–107,
  `Unsupported` l.305; the model budget's `spent()` (`budget` module).
- X1 pre-probe (planning, the `mg` debug binary at BA, `.tmp/x1{a,b,c,d}`): `ref: *v` (`&v main` in `variables:`), two
  entries aliasing one anchor, `- *e` twice: `pinned: 0, …, skipped: 0` — no row at all; `ref: main` gets its row.
  Cause: `entry_uses` takes only `$`-bearing entries and `discover` takes scalars only.

A.2 corrections (T0, line numbers at BA): `merge.rs` `external` l.216 (not 205); `run/pass.rs` `over` l.266, `scan` l.680; `yaml.rs`
`MAX_PATH_BYTES` l.37 (`RETRY_BUDGET` l.1024 as written); `follow_api.rs` `CORPORA` l.92 and `row45b_…` l.1203; `Failed {` literals are 20
(not 23, base.md); `ProjectEnv {` without `..`: only `project_env.rs` l.31 (`remote.rs`/`follow.rs` use `..`); X1 pre-probe: (a) alone gives
no row, (b)(c)(e) already have a row at the anchor (probes.md P1).
A.2 verified at BA (2026-12-10); inventory in `$RD/base.md`, probes P1–P7 in `$RD/probes.md`.

**A.3 Greps T0 runs** (from the worktree root):
- `grep -rn 'Failed {' crates/ | grep -v 'FileRead::Failed\|^.*://'` (23 `origin::Failed` literals at planning;
  `gitlab/files_api.rs` l.25 is the `FileRead` variant) and `grep -rn 'Seen {' crates/pin-core/src`.
- `grep -rn -A14 'ProjectEnv {' crates/` read by hand: the literals without `..` (T3b).
- `grep -rln '\*[A-Za-z_]' crates/pin-toolkit/tests/fixtures crates/pin-gitlab-ci/tests/fixtures`, read by hand: the
  fixtures with an alias at an include entry (T7's snapshot and GOLD1 exceptions).
- `grep -rn 'as_seen' crates/` (readers: `stale.rs`, `notes.rs`, `project.rs`, `pipeline/mod.rs`, `share.rs`, `plugin.rs`,
  `dissolve.rs`, `fake.rs`, `origin.rs`).
- `grep -rn 'is_external()' crates/pin-core/src/share.rs` (D503's line) and its tests.
- `grep -rln 'edit site has escapes\|is used for different artifacts' crates/pin-*/tests/snapshots crates/pin-core/src`
  (N2/N3 expectations); `grep -rn 'NO_TARGET\|Borrowed' crates/pin-gitlab-ci/src` (X1).
- `grep -rn 'no effect yet\|inert until V1e-1' README.md crates/` (D410's texts; `keys.rs` and the schema, M7).
- `grep -n 'RETRY_BUDGET\|spent\|left -=' crates/pin-core/src/yaml.rs crates/pin-core/src/yaml/tree.rs` (D498's clamp
  sites).

**A.4 Consumers.** `Failed.as_seen`: core `notes::read` (reads), `stale::failed` (D438, moves to `refused`),
`project.rs` (text), `spend_last` (budget). `Outcome`: every `match` on it (`skip()`; T3 compiles them). Case keys:
`rows.rs` `var_keys`/`site_keys` (JSON `resolved_anyway`, suffix), `config show`. X1's targets: only the
per-file scan (`scan`, `lib.rs` l.305). `ProjectEnv.unseen_include`: `inputs_of` → `Inputs` → `Built.unseen_only`.

### §B Approach

**B.1 Data flow** (one pass, `run/pass.rs` `over`):

```
plugin.project ── uses: Err(Failed{reason: VD5, as_seen: Some(c)})  (D487: only case E; D610: only with E on)
   │
unseen::lend ── E enabled for every name of c? → value = Ok(c), Lent[u] = Failed   (D488, D489)
   │
decide::uses; over() sets Seen.unseen per lent use → share::check_cases: … , Outcome::Unseen (E, last)  (D490)
   │                                         context on an external site → case D             (D491)
dissolve::step4a ── dissolvable (every outcome enabled) → site groups at run-file use sites
   │
guard::check ── leak guard on every group with a rep (site groups included) → row 61
   │
unseen::settle ── lent use kept Ok iff a site group holds it or its group is an ordinary use-site group with a rep;
   │              else Err restored (VD5 row at the use site)                                (D488, D492–D494)
notes, resolve, stale, route, merge, site_edit::guard (N2: D496), rows (D494)
```

Case D needs no lend: its uses are `Ok` already; only the case tag (D491) changes, and `dissolvable`/`sites`/route
write at run-file use sites (D414, D418) as for case C.

**B.2 Why here.** The plugin alone knows which failures are "an external include not read" and what the read files
compose to; pin-core alone knows groups, cases and the guard. Lending the composition as `Ok` for the grouping steps
reuses steps 3–4b unchanged (V §5.4: E "joins … like an `Ok` use"), the precedent being D438's lend in
`stale::failed`. Restoring after the guard keeps every default-run row (lend is a no-op with E off) and the guard
position (S59).

**B.3 Lane file ownership.**

| Lane | Owns |
|---|---|
| 0 | T0b's `tests/anyway_keys_off.rs`, its fixtures and snapshots; T1–T3b files (`origin.rs`, every `Failed {` file, `share.rs`, `run/pass.rs`, `unseen.rs`, `decide.rs`, `fake.rs`, `stale.rs`, `notes.rs`, `plugin.rs`, `prescan.rs`, `policy/decide.rs`, every `ProjectEnv {` literal file incl. `pin-toolkit/src/project_env.rs`) |
| P | `pin-gitlab-ci/src/{vars.rs,pipeline/mod.rs,discover.rs,project.rs}`, `pin-gitlab-ci/tests/{externals.rs,fixture_properties.rs}`, `pin-core/src/{yaml.rs,yaml/tree.rs}` |
| C | `pin-core/src/run/pass/{unseen.rs,rows.rs,notes.rs,dissolve.rs,site_edit.rs}`, `pin-core/src/{share.rs}`, `run/pass/decide.rs` |
| serial (T15, T16) | `pin-toolkit/tests/anyway_de.rs` (T0b's fixtures, read only) |
| A1 / A2 / A3 | `tests/anyway_e.rs` / `tests/anyway_d.rs` / `tests/anyway_residuals.rs`, each with fixtures of its prefix; `tests/support/mod.rs` is A1's (an `ANYWAY_ALL` + E constant), A2 never edits it, A3 may after Join A1/A2 (served files for T29) (plan review L6) |

P and C share no file (`share.rs`, `decide.rs`, `rows.rs`, `dissolve.rs` are C's after Lane 0; `vars.rs`,
`pipeline/mod.rs`, `discover.rs`, `project.rs` P's).

### §C Decisions (D486–D500; D610–D613 from the plan review; review fixes D614–D619, §L L5)

| # | Choice | Rationale | Rejected alternative, why |
|---|---|---|---|
| D486 | `Failed.refused: Option<Composed>` holds `tail_check`'s refused composition; `Failed::seen()` = `as_seen` else `refused`; D438 lends `refused`; `with_target` reads `refused` (D611) | V §5.2 reserves `as_seen` for case E; D438 still needs the composition | an enum in `as_seen` (violates V §5.2's wording); drop the composition (breaks D438's stale-pin rows) |
| D487 | The plugin sets `as_seen` iff every broken include is an external one not read (`Phase`, `FollowOff`, `NotFollowed`), no pipeline error, no scope failure, `compose` is `Ok`, the composition passes `also_read` and `tail_check`, and no def read is frozen; computed in `finish_seen` (no second composition pass, V §15 l.2636) | V §5.2, §5.4 4a "never joins" (VD6, VD17, VD18) | a second compose without gates (double cost on hostile input); as_seen for `cannot be followed` (not in V's case E list) |
| D488 | pin-core lends `as_seen` as `Ok` before `decide::uses` (`run/pass/unseen.rs`) and settles right after `guard::check` | steps 3–4b run unchanged; the guard runs on site groups before any lookup (S59) | a parallel E-path in `share` (duplicates rules 1–4); settling before the guard (E-uses would bypass it) |
| D489 | E's names = every `Part::Var` def name at any depth + every `Computed` name except `@`; memo by `DefId` | V §5.9 "names matched: every variable the use reads" | the tail's name only (the outline's plant); top-level only (misses nested reads) |
| D490 | `Outcome::Unseen(first E-use's VD5 reason)`, class `Follow`, case E, last in VD38 order, only for groups with a definition; read from `Seen.unseen: Option<Skip>` per use, set in `over()` after `decide::uses` (plan review M3) | rev. 7 M2 "one more outcome"; the row stays the first not-enabled outcome | E first (would hide rules 1–4 in rows) |
| D491 | The context outcome on an external site is case D (`followed-definition`); D503's "no case" ends | V §5.9 cases table; row 79 | a separate outcome (row 45b's text already is this outcome) |
| D492 | A group without a definition (tail literal at the use site, e.g. a held pin) gets no E outcome; it is resolved and maintained as an ordinary use-site literal, tagged `anyway ∋ unseen-include` | R6-2 "a later run maintains the pin as an ordinary use-site literal"; S62 for E | an E outcome there (never dissolvable once a digest is held: `pin_tag` is `None`, so reruns would skip) |
| D493 | Site-group and use-site-group `names` ∪= the E-uses' names; keys in `AnywayCase::ALL` order | V §5.9 rows: "every name matched (E several)" | the definition's name only (hides what E matched) |
| D494 | A restored use keeps its VD5 row at its site; groups skip `Err` members for their row site and notes; a definition-less group of only restored uses has no row; an all-restored group with a definition keeps its row, `first` = its first member (plan review L4); D613 | V §5.4 4a "its E-use keeps VD5's skip row" | dropping restored uses from groups (changes the group's representative and row) |
| D495 | N3: a group cleared by `sites` gets `resolved anyway needs every use at <file>:<line> to be resolved anyway` or `resolved anyway needs <file>:<line> to hold no definition's value` (the step-4 row's class and status: a conflict stays `unresolved`; §F.5; plan review M6) | the row names the real cause; UX only (security-review-3 N3); V §5.4 step 4a keeps the step-4 outcome's row, so no exit code drops | keep the enabled case's text (misleading) |
| D496 | N2: a writing member of a refused line unit gets `not written: another image on this line is refused (<reason>)` with the first's status; a refused member keeps its own row | each row says why for its own token | the first's text on every token (spot N2) |
| D497 | X1 (plan review H1): per file, `discover` gives every alias at an include entry (`- *e`, `project`/`ref`/`<<`) or at a component path an `Unsupported` target at the alias's own span, NO_TARGET text; the per-file scan prints its row; a `$` entry's Borrowed use keeps BA's anchor row | one row per alias on its own line, text constant; ≈ 20 lines, no `Value` change, no memory per scalar (D565) | `Scalar.via` (the memoised `Rc<Scalar>`, VD25, gives every alias the first alias's site, and an inline `Option<Site>` costs 64 B per scalar against D565's bound); D426's "no row" |
| D498 | A failed YAML walk charges `max(built, parsed bytes)` to the shared path-byte budget, clamped to `path_max` (`saturating_sub`; plan review M4) | T46i: 150 files × 1 MiB ≈ 150 s; the charge bounds the pass | one pass-wide retry counter (new state through every caller) |
| D499 | Split: the yaml-tree drop, the compact Value and the multi-tag comment (`# 3.12, 3.13`) go to V1e-1d (main, §L L1, L2); D439 stays strict | size: tree drop ≈ 150–250 lines across `occur.rs`, `uses.rs`, `mod.rs` readers (D565: a design change); compact Value ≈ 150; multi-tag ≈ 100 plus step-7 reading per position (`reads_record`, `recorded_tag`, `record_differs`) in the security-sensitive stale path; 1c is ≈ 360 already | build all in 1c (≈ 800 lines, > 3 lanes, two review surfaces) |
| D500 | `<local>` in 1c: L2's first branch only (`no local copy`), proven by a property; the failure texts (`local copy <dir> has no <ref>` …) come with local reads in V1e-2 | no local source is read in this version (D511), so no candidate can fail | an unused `LocalMiss` enum now (dead variants, untested) |
| D610 | `ProjectEnv.unseen_include` (E's key `true` or its regex set; `prescan::env`): the plugin computes `as_seen` only then, and `spend_last` charges `f.seen()` | keys off is byte-identical, budget spend and memory included (plan review M2 a; main: a hard invariant); nothing reads `as_seen` with E off | `as_seen` always (V §5.2 says "only when", not "always"; a default-run spend and memory change); charging in pin-core (the budget is the plugin's) |
| D611 | `with_target` reads `f.refused`, not `f.seen()` | a use with no target is never case E; its `Unsupported.value` is its `ignore_key`, which stays BA's (plan review M2 b) | `seen()` (an `ignore` pattern could then drop a VD5 row with E on) |
| D612 | With D off and A or B enabled for a name defined in a followed file, the row is row 45b's skip (the first outcome not enabled, now a case) instead of the A/B outcome; a conflict's `unresolved` (exit 1) becomes `skipped` (exit 0) | V §5.9 demands it: "the row names the first outcome that is not enabled" (VD64, S58) and D is a case (cases table); a §D and README behaviour change (plan review M2 c); keys off unchanged | keep `None` for D off (contradicts VD64 once D is a case; S58's C analogue already behaves so) |
| D613 | No group row when every member is a restored lent use and the row is the group's `Outcome::Unseen` skip | with E off no such group forms (VD5 uses are `Err`), so only the uses' VD5 rows show; no second VD5 text at the definition (plan review L4) | the row at the definition (duplicate, misleading) |
| D614 | Step 7 (`post::check`) compares a use that `settle` keeps lent (`unseen::settle` returns them; `Reads.lent`) by the second model's `as_seen` composition (`post.rs` `seen`) | the second model is the plugin's: the include is still unread, so it fails the use again (VD5) and every case E pin was blocked `internal: edit changes another reference` (S60 red, T15a) | lend the second model (`unseen::lend` needs `ctx`, and lending a use `settle` gave its failure back would fail it the other way); compare only failures (would accept a pin whose composition changed) |
| D615 | `unseen::lend` lends a use that reads no name (a literal-only composition) only when E's key is `true` (`Policy::anyway_all`); a regex key never lends it | D489 says "every name … enabled": for an empty name set that is vacuous, and no name of the use was matched (checkpoint M2) | lend it under any E setting (`all` over no names; the row would say `resolved anyway: unseen-include` with no name matched) |
| D616 | N3's text (D495) names the first blocking site in file order (`dissolve.rs` `cleared`), which may be a propagated site and not the root cause; the README says so | the site fixpoint clears a group and keeps only the first site that stopped it, so the original reason is lost; the row's class and status stay the step-4 row's, so no exit code drops (checkpoint L3) | name the blocking group's name too (a nice-to-have, not built); keep the enabled case's text (D495's rejected alternative) |
| D617 | With every `[pin.resolve-anyway]` key off a run differs from BA in two ways only: the X1 rows (an alias at an include entry, `component: *c`, D497) and D498's charge at the shared key-path budget's edge; everything else is byte-identical (GOLD1, GOLD2) | X1 is a `skipped` row a default run did not print, and D498 changes a run only when followed files exhaust the shared budget (checkpoint L4); GOLD2 has no alias-at-include fixture, X1 has its own tests; after D619 the final review found the carve-out complete | "nothing changes" (false for a file with such an alias); a key for X1 (a hidden row in a default run is D426's gap) |
| D618 | An `ignore` pattern that matches a lent use's `as_seen` composition drops the use (`decide::dropped` reads the lent `Ok`), so its VD5 `include … is not read` row is not shown (security review T18f) | the user's choice: an ignore states the user's intent for that image, and the composition E shows is the one the plugin saw; nothing is pinned or looked up for it | match only `ignore_key` for lent uses, or keep the VD5 row for an ignored lent use (as D611 does for `with_target`) |
| D619 | X1 alias rows (D497) join `discover`'s targets after the `shared_line` count, so an alias on a pinned include or component line is not a sibling target: its version comment stays checked and bumped (T34a) | an alias row has no position to pin, so it must not switch off the M4b-2 comment rule of its line; keys off, BA's rule holds (final review, T34a) | count the alias rows too (the default run then skips the comment checks of such lines) or filter them by `NO_TARGET` (`project.rs` uses it too) |

### §D Behaviour (README "Behaviour changes (V1e-1c)")

- `followed-definition-match` is live: a run-file use of a definition in a followed file is pinned at its use site
  (`…:$TAG@sha256:<d>  # <tag>`) when the destination is trusted; otherwise row 61 and no request. Row 45b stays when
  D is off.
- `unseen-include-match` is live: when the only failure is an unread external include and every variable the use reads
  matches, the use joins its group and, when every outcome is enabled, is pinned at its site from the files that were
  read; otherwise it keeps its `include … is not read (…)` row.
- Turning E off again leaves E's pins unchecked (VD5 skips first); remove them by hand.
- With every `[pin.resolve-anyway]` key off a run changes in two ways only (D617): the X1 rows below (aliases at include
  entries and `component: *c`) and D498's tab-retry charge at the shared budget's edge; the rest is byte-identical
  (GOLD1, GOLD2).
- (D612) With `followed-definition` off and `different-artifacts` or `other-readers` on for a name defined in a followed
  file, the row is `skipped ($X is defined in <label>, an external include (read only))` (VD64, as S58 for case C): a
  conflict that printed `unresolved` (exit 1) now prints `skipped` (exit 0).
- Every alias at an include entry gets its own `skipped (no editable position: the value comes from an anchor or
  !reference)` row, also in a default run (X1; before: no row). A cleared resolve-anyway group names the site that
  stopped it and keeps its status (N3). A token not written because another image on its line was refused says so (N2).
- An E rerun row carries the resolved-anyway suffix (`ok (resolved anyway: unseen-include; …)`); a D rerun row has
  none (N1).
- Tab-retry re-parsing is charged against the pass's shared budget: a pipeline of many slow-to-parse followed files
  ends sooner with `could not be read (…)` rows.

### §E Scenario coverage

| Scenario/row | Check (task) | Planted violation → red | Seen |
|---|---|---|---|
| S59 (a), row 79 | `s59a_followed_definition_pinned_at_use_site` (T16) | D's tag dropped (context case `None` again) → row 45b | [x] |
| S59 (b) | `guard_s59b_no_request` (T16) | `step4a` after `guard::check` → a registry request | [x] |
| S60 main, row 80 | `s60_unseen_include_pinned_at_use_site` (T15) | `check_cases` omits `Outcome::Unseen` → settle's internal row | [x] |
| S60 `follow = false`, template | `s60_follow_false`, `s60_template` (T15) | `unseen_only` false for `FollowOff`/`NotFollowed` → not pinned | [x] |
| S60 script-reader variant | `s60_script_reader_variant` (T19) | `settle` keeps every lent use; `check_cases` → `[Unseen]` alone → pins | [x] |
| S60 artifacts variant | `s60_artifacts_variant` (T20) | E pushed before the conflict → the digest variant's row and exit code | [x] |
| S60 tail (outline plant 2) | `s60_tail_variant` (T20), `lend_needs_every_name` (T9) | `names` = tail def, or `lend` on any name → pinned | [x] |
| S61 (c) | `s61c_followed_use_only` (T25) | `dissolvable` without its run-file check → a write | [x] |
| S61 not-cases for E | `s61_e_never_joins` (T25), `as_seen_set_for_unread_external_only` (T5) | frozen check dropped → pinned | [x] |
| `Failed.as_seen` only case E | `as_seen_only_case_e` (T6) | `tail_check` sets `as_seen` | [x] |
| D438 after D486 | `stale` tests (T2) | `stale::failed` reads `as_seen` | [x] |
| E opt-in; keys off byte-identical | `e_off_changes_nothing` (T22), `keys_off_goldens` (T0b, GOLD2), GOLD1, `spend_counts_as_seen_only_with_e` (T5) | `lend` ignores `enabled` → (ii) pins; E on for every name → GOLD2 red | [x] |
| E env flag (D610) | `env_unseen_include_follows_policy` (T3b), `unseen_only_false_with_e_off` (T4) | flag always `true` / ignored → red | [x] |
| D612 (D off, A on, followed conflict) | `d_off_a_on_names_followed_definition` (T23), `case_d_off_a_on_row_is_followed_skip` (T10) | context case `None` again → `unresolved` | [x] |
| E rerun (S62 shape) | `e_rerun_maintains_pin` (T21) | D492 reverted → rerun skips | [x] |
| D upstream change | `d_upstream_change_repins` (T24) | `record_differs` → `false` | [ ] |
| D two uses, D vs C | `d_two_uses_pinned` (T23) | context case `C` for followed sites | [x] |
| Rows/notes of restored uses | `restored_e_use_keeps_vd5_row`, `notes_keep_vd5_for_restored` (T12) | no `Err` filter | [x] |
| All-restored groups (L4, D613) | `all_restored_definition_group_keeps_row`, `unseen_only_row_not_repeated_at_definition` (T12) | `first` over `Ok` members only → no row | [x] |
| N3 (status kept) | `n3_cleared_group_row_names_site` (T13), `n3_row_names_site` (T27) | step-4 row kept; `fate` without the later-outcome rule → `skipped`, exit 0 | [x] |
| spot N2 | `n2_follower_row_names_unit` (T14), `n2_follower_row` (T27) | followers copy the first's row | [x] |
| X1 | `x1_alias_at_include_ref_is_unsupported` (T7), `x1_aliased_ref_has_row` (T28) | whole-entry/`<<` arms dropped; the loop matches nothing | [x] |
| Tab retries | `tree_within_failed_walk_charges_parsed_text`, `tree_within_charge_clamped_to_left` (T8), `tab_retries_share_the_budget` (T29) | charge `built` only; no clamp → panic | [ ] |
| E and the leak guard | `guard_e_no_request` (T26) | `guard::check` skips groups holding lent uses → a request | [x] |
| `<local>` L2 | `local_reason_is_no_local_copy` (T30) | `not_allowed` drops `no local copy; ` | [x] |
| Memo: E names | `lend_names_memo_bounded` (T9) | memo removed → steps > bound | [x] |
| Budget: E on a bomb | `e_alias_bomb_bounded` (T22), `x1_alias_bomb_linear` (T7) | lend in an exceeded model | [ ] |

### §F Snippets

**F.1 `Failed`** (`origin.rs`):

```rust
pub struct Failed {
    pub reason: Skip,
    pub defs: BTreeSet<DefId>,
    /// V §5.2 (case E only): the composition from the files that were read.
    pub as_seen: Option<Composed>,
    /// D486: a composition a policy check refused (computed tail, escapes); D438 lends it.
    pub refused: Option<Composed>,
}
impl Failed {
    pub fn seen(&self) -> Option<&Composed> { self.as_seen.as_ref().or(self.refused.as_ref()) }
}
```

**F.2 Plugin** (`pipeline/mod.rs`, `vars.rs`):

```rust
// Built: D487. `p.broken` non-empty and every cause an external include not read.
unseen_only: inputs.unseen_include                                            // D610
    && !p.broken.is_empty()
    && p.broken.iter().all(|b| matches!(b.cause, Cause::Phase(_) | Cause::FollowOff | Cause::NotFollowed)),

pub(crate) fn finish_seen(value: Result<Composed, Failed>, gates: [Option<&Skip>; 3], unseen: bool)
    -> Result<Composed, Failed>
{
    match (gates, value) {
        ([Some(b), None, None], Ok(c)) if unseen => Err(Failed {
            reason: b.clone(), defs: c.defs(), as_seen: Some(c), refused: None,
        }),
        (gates, value) => finish(value, gates),
    }
}
// settle map (l.500–510): Err(f) with as_seen Some(c) keeps it iff
//   also_read(Ok(c.clone()), at, also).is_ok() && tail_check(Ok(c.clone()), defs).is_ok()
//   && c.vars().all(|d| defs.get(d).frozen.is_none())
```

(`c.defs()` / `c.vars()`: whatever `finish` uses for `defs` at BA; T5 reads it.)

**F.3 Core** (`run/pass/unseen.rs`):

```rust
pub(super) struct Lent { uses: BTreeMap<usize, Failed> }
impl Lent { pub(super) fn reasons(&self) -> impl Iterator<Item = (usize, &Skip)> }
// over(), after decide::uses (M3): ∀(u, skip) ∈ lent.reasons(): states[u].seen.unseen = Some(skip.clone())

pub(super) fn lend<T>(ctx: &Ctx, project: &mut Project<T>) -> Lent;
// ∀u: Err(f) ∧ f.as_seen = Some(c) ∧ project.exceeded = None ∧ ∀n ∈ names(c): anyway(E, n)
//     ⇒ value_u := Ok(c), Lent[u] := f

pub(super) fn names<T>(project: &Project<T>, c: &Composed) -> BTreeSet<String>;
// worklist over parts; Var{def, parts}: insert def name; descend only if def ∉ seen (memo local to this call: one
// composition, one scope; L3); Computed{name}: insert
// unless name == "@"; #[cfg(test)] steps::tick() per part visited

pub(super) fn settle<T>(project: &mut Project<T>, groups: &mut [GroupPlan], lent: Lent);
// held = ⋃ uses of site groups;  ordinary(g) = g.group.def.is_none() && g.rep.is_some()
// ∀ definition group g with a lent use, g.rep.is_some() && !g.dissolved ⇒ g.rep = None, row INTERNAL (release if)
// ∀ ordinary g with a lent use: g.anyway ∪= {E}, g.names ∪= names of its lent uses
// ∀ site group s: s.names ∪= names of its lent uses
// ∀u ∈ lent: u ∉ held ∧ ¬ordinary(group(u)) ⇒ value_u := Err(lent[u])
```

Properties (T11 tests): ∀ u lent: value_u is `Ok` after settle ⇒ (u ∈ held ∨ ordinary(group(u))); ∀ g with a
definition and a lent use: `g.rep = None ∨ g.dissolved`; settle with `Lent` empty is the identity.

**F.4 `check_cases`** (`share.rs`):

```rust
use AnywayCase::{FollowedDefinition as D, UnseenInclude as E};
let outside = name.map(|_| if g.site.file.is_external() { D } else { C });   // D491
…
let unseen = g.uses.iter().find_map(|&u| s.seen[u].unseen.clone());         // D490, last (M3)
out.extend(unseen.filter(|_| name.is_some()).map(|skip| (Outcome::Unseen(skip), Some(E))));
```

**F.5 N3 texts** (`dissolve.rs`): `format!("resolved anyway needs every use at {label}:{line} to be resolved anyway")`;
`format!("resolved anyway needs {label}:{line} to hold no definition's value")`; `sites` returns
`(Vec<SiteDraft>, BTreeMap<usize, (Site, bool)>)` (group → first failed site, a definition there). Row:
`Skip::new(step4_row.class, text)`. `rows.rs` `fate` (l.100–108; plan review M6):

```rust
// a conflict first outcome is `unresolved` unless the row is a later outcome's (S58, VD64)
let conflict = matches!(gp.outcomes.first(), Some(Outcome::Conflict(_)))
    && !gp.outcomes.iter().skip(1).any(|o| o.skip() == why);
```

Keys off: the row is the first outcome → as BA. S58/D612: the row is a later outcome's → `skipped`. N3: a new text
after a conflict → `unresolved`. A parse-error or guard row has no conflict outcome (a group with a rep has none).

**F.6 N2 text** (`site_edit.rs`): `const UNIT: &str = "not written: another image on this line is refused";` row
`format!("{UNIT} ({})", why.text)`, class of `why`, status of the first refused.

**F.7 X1** (`discover.rs` `discover_with`, before `out.sort_by_key` so `per_line` counts it; plan review H1):

```rust
for n in &nodes {
    let Node::Alias { path, span, .. } = n else { continue };
    let kind = match &path[..] {
        p if is_component_path(p) => COMPONENT,
        p if is_include_mapping(p) => INCLUDE,                                   // `- *e`, `include: *e`
        [m @ .., PathSeg::Key(k)]
            if is_include_mapping(m) && matches!(k.as_str(), "project" | "ref" | "<<") => INCLUDE,
        _ => continue,
    };
    out.push(PinTarget::Unsupported {
        kind, line: lines.line_of(span.start), start: span.start, end: span.end,
        value: text[span.clone()].to_string(), reason: crate::project::NO_TARGET,
    });
}
```

T0's P1 confirms the `<<` alias's path; a `!reference` there (`Node::Tagged`) has no span and stays without a row (§L
L6).

**F.8 Tab retries** (`yaml.rs` `parse`; plan review M4):

```rust
let max = path_max.saturating_sub(spent.as_deref().map_or(0, |s| *s));
…
Err((err, marker, built)) => {
    let parsed = marker.map_or(0, |m| c2b[m.index().min(c2b.len() - 1)]);      // chars → bytes
    if let Some(s) = spent.as_deref_mut().filter(|_| err.msg != PATHS_TOO_LARGE) {
        *s = (*s + built.max(parsed)).min(path_max);                            // spent ≤ path_max
    }
    (err, marker)
}
// yaml/tree.rs tree_within: *left = left.saturating_sub(spent);
```

`left` counts path bytes (`yaml.rs` l.30–37); a parsed text byte is charged as one path byte (no new budget).

### §G Test data

**G.1 Fixtures.**
- `anyway-unseen/` (T0b; read by T15, T19–T22): `.gitlab-ci.yml` with `include: - project: teama/ci-lib  file: lib.yml` (unread: no local
  copy, `api-includes = false`), `variables: REG: registry.example.com/teama-docker-dev-local`, `TAG: "1.0"`,
  `T2: "2.0"`; `app: image: $REG/app:$TAG`; `tool: image: $REG/tool:$T2`; `lit: image: $REG/lit:1.0` (D492); `.pin-toolkit.toml`
  `[pin.resolve-anyway] unseen-include-match = "REG|TAG"`; global `trusted-registries = ["registry.example.com/teama-docker-dev-local"]`;
  variants by `files_with`: `follow = false`, a `template:` include.
- `anyway-followed-conflict/` (T0b; T23's D612): `anyway-followed/`'s followed `TAG` read by `image: $REG/app:$TAG` and
  `image: $REG/tool:$TAG` (two artifacts).
- T29 (A3): 40 served files, each a 960 KiB quoted scalar plus 20 `kN:\tx` lines (< 1 MiB cap, merge.rs l.378).
- `anyway-followed-d/` (T0b; read by T16, T23–T26): `anyway-followed/` with `followed-definition-match = "TAG"` instead of
  `outside-run-match`; variants without `trusted-registries` (S59 b) and with `TAG: "never-sent-tag"` (T26).
- Lane prefixes `anyway_e-*`, `anyway_d-*`, `anyway_residuals-*`.

**G.1b Marker rule.** Every followed file in a new fixture carries `UNUSED: "glpat-secret::never-sent"`;
`assert_no_marker` on every sink of every run: ≥ 2 calls in `anyway_de.rs`, ≥ 4 in `anyway_d.rs`, ≥ 2 in
`anyway_e.rs`, ≥ 1 in `anyway_residuals.rs`.

**G.2 Security checklist.**

| Invariant | Check | Plant | Seen |
|---|---|---|---|
| S1 the leak guard runs on D/E site groups before any lookup | `guard_s59b_no_request` (T16), `guard_e_no_request` (T26, M5) | step4a after the guard; `guard::check` skips groups holding lent uses | [x] |
| S2 a lent use of a definition group is looked up only via a dissolved site group | `guard_settle_no_rep_for_case_e_definition_group` (T11) | remove settle's `rep = None` | [x] |
| S3 no write outside the run file; the followed file byte-identical | T16 a, T23 | route writes at the definition | [x] |
| S4 suffix names ⊆ names read; no followed value in rows/notes/JSON/`--debug` | T26 | names = every def of the file | [x] |
| S5 keys off byte-identical; D/E off changes only D612 | GOLD1, GOLD2 (T0b), `e_off_changes_nothing` (T22), T5's spend test | `lend` ignores `enabled`; E on for every name | [x] |
| S6 frozen, matrix, `rules:variables`, run-time never join | T5, T25 | frozen check dropped | [x] |
| S7 bounded walks (names memo, alias bombs) | T7, T9, T22 | memo removed | [x] |
| S8 X1 row text constant | T28 | the anchored value in the row | [x] |
| S9 tab retries bounded per pass; `spent ≤ path_max` | T8 (incl. `tree_within_charge_clamped_to_left`), T29 | charge `built`; no clamp | [ ] |
| S10 `as_seen` only for case E | T6 | `tail_check` sets it | [x] |
| S11 E off again: VD5 row, no request | T21 | lend ignores `enabled` | [x] |
| S12 every restored use has exactly one row (no duplicate at a definition-less group site, none at an Unseen-only definition, D613); a D492 group refused by the guard keeps only its VD5 row (row 61 dropped: every member restored; plan review N2, accepted) | T12, T26 | drop the no-row rule | [x] |
| S13 N3 never lowers an exit code | T13, T27 | `fate` without the later-outcome rule | [x] |

**G.3 Lane controls.** Each lane ends with TC ''/TG ''/TT '' for its crates and OPT0; test-only lanes change no
`src/` (`git diff --quiet <fork> -- 'crates/*/src'`).

### §H Type checking and testing strategy

- rustc + clippy `-D warnings`: T1 makes every `Failed {` literal fail to compile until `refused` is added; T3's
  `Outcome::Unseen` makes every exhaustive `match` fail until handled (the type checker lists the consumers).
- Unit (pin-core, fake model): lend, names, settle, check_cases, rows/notes, N3, N2, tab retries — fast, exact.
- Unit/integration (pin-gitlab-ci): `unseen_only`, `finish_seen`, X1, the `as_seen` property over fixtures.
- End to end (pin-toolkit): S59, S60 (all variants), S61 (c), reruns, guard, markers, residuals; wiremock only.
- Snapshot: T0b's keys-off goldens, recorded on BA's code (GOLD2); existing goldens fixed by GOLD1.
- Property: `as_seen_only_case_e`, `e_off_changes_nothing`, `local_reason_is_no_local_copy`, settle's F.3 properties.
- Performance: X1 adds no memory per scalar (D497); `as_seen` exists only with E on (D610) and is charged to the model
  budget; wall time and E-on memory are §J. No task's `verify:` runs an `#[ignore]`d test (plan review H1).

### §J Coverage gap (human runs)

- Wall time of T46i's hostile shape (150 files, release, `--api-includes`) after D498: expected ≪ 150 s (P5 before,
  same probe after; record in `$RD/acceptance-1.md`).
- A real GitLab project with an unread include and E on, against a real registry (live, `PIN_CI_LIVE=1`): the pin
  runs on a Runner (`os.Expand` ends the name at `@`, R6-2).
- README wording of the E trust note (owner reads it).
- Memory with E on: each VD5 use keeps its `Composed` (`as_seen`), charged to `limits.project-units` (D610) but not
  measured against D565. By hand at T31: `cargo test --release -p pin-gitlab-ci --test budget_memory -- --ignored
  --exact pass_peak_memory_follow_heavy` (E off, the D565 bound) and the same shape with E `.*` (record the peak in
  `$RD/acceptance-1.md`).

### §K Risks

- R1 Lent uses reach a step that assumes `Ok` means "no failure" (`stale::context_rows`, `per_file`, `foreign`):
  settle runs before them, so only kept uses (site group, ordinary group) are `Ok` there — by design they are pinned.
  T11's properties and T21 (rerun) cover it.
- R2 Ordinary use-site groups (D492) with a lent use resolve via the normal path: the guard covers them (rep), but
  their row suffix depends on T11's tagging; T21 asserts the rerun row.
- R3 T5's `finish_seen` must keep `defs` as `finish` does (notes `read`, rule 2b reach use `f.defs`); T5 compares.
- R4 (closed by H1) X1 is per file (D497): no `Scalar` change, so D565 is untouched. Residual: a `!reference` at an
  include position still has no row (`Node::Tagged` has no span): §L L6.
- R5 D498's charge may turn a legitimate slow file into `could not be read`: the cap is the shared budget, same as
  key paths (D571); README says so.
- R6 Rebase on `mg`: if M-G moves, T0 re-verifies §A.2.
- R7 The S60 planted claim in V's list (tail-only → `$REG/tool:$T2` pinned) cannot be red with `REG|TAG`; §O O2's
  variant is the real check; T33 corrects the spec list.
- R8 D612 lowers an exit code (A on, D off, a followed conflict: 1 → 0) because V's VD64 says so; §D, README and T23
  say and assert it.
- R9 T0b's goldens are BA's output only if T0b changes no production code: its diff is test files only (T0b's
  verify: `git diff --quiet "$BA" -- 'crates/*/src'`).

### §L Open for main (recommended defaults)

- L1 Performance carry-overs: build only the tab-retry charge (D498, ≈ 15 lines) in 1c; the yaml-tree drop and the
  compact Value (≈ 300 lines, a model-API change across `occur.rs`, `uses.rs`, `pipeline/mod.rs`; D565 "design
  change") go to a later part "V1e-1d performance". **Recommended: yes.** **Answered by main (2026-12-10): only the
  tab-retry charge in 1c; dropping the tree and the compact Value → V1e-1d** (outline §1 row V1e-1d).
- L2 Several images with different tags on one line (`# 3.12, 3.13`): a later part (V1e-1d), D439 strict until then;
  ≈ 100 lines plus per-position reading in step 7 (`reads_record`, `recorded_tag`, `record_differs`), a
  security-sensitive path that deserves its own review. **Recommended: later part.** **Answered by main: the multi-tag
  comment → V1e-1d; D439 stays strict.**
- L3 `<local>` (L2): property only now, failure texts with local reads in V1e-2 (D500). **Recommended: yes.**
  **Answered by main: `<local>` is property-only in 1c.**
- L4 V1e-1b's N1 widening (a global `sources` entry host bound via global `[hosts]`; amends VD44/D40; owner decision)
  is not in 1c's brief. **Recommended: out of 1c; owner decides with V1e-2.** **Answered by main: decided with V1e-2.**
- L5 Overflow decision numbers for review fixes: D610–D619. **Recommended: yes** (D486–D500 are all used by §C).
  **Answered by main: D610–D619 for overflow** (D610–D613 taken by the plan review's fixes, §C; D614–D619 left).
- L6 (new, plan review H1) X1 for `!reference` at an include position (`ref: !reference [.x, ref]`): the scan's
  `Node::Tagged` (`yaml.rs` l.116–121) has no span, so a per-file row needs a pin-core scan change; and GitLab drops
  `include` before `Tags::Resolver` runs (V1d-3 S-L1), so such an entry is likely a GitLab config error, not a silent
  unpinned ref. **Recommended: no change in 1c; record the gap in the V1e-1c close-out (T33).**

### §M Suggested batches

| Batch | Tasks | Agent |
|---|---|---|
| 0 | T0, T0b, T1–T3b | Opus implementer (serial) |
| P ∥ C | T4–T8 ∥ T9–T14 | two Opus implementers |
| S | T15–T16 | Sonnet high (test-only) |
| Reviews | T17 ∥ T18 | review card ∥ Opus |
| A1 ∥ A2, then A3 | T19–T22 ∥ T23–T26, T27–T30 | Sonnet high (test-only) |
| Close | T31–T34 | Opus (T31, T34), Sonnet (T32, T33) |

### §N Interactions

- M-G (D514–D543, D590–D609): no shared file; group-config tests stay green (GATE at joins).
- V1e-2 (local reads): D500's property becomes L2's second branch; `follow.rs` texts unchanged here.
- V1e-1d (outline §1; L1, L2 answered): the yaml-tree drop, the compact Value, the multi-tag comment; D498 is its
  precedent for budget accounting; D439's refusal text stays until then.

### §O Decisions taken alone (planner, not asked; main may overrule by number)

- O1 Toolkit sources: one field line in `project_env.rs` (T3b, D610) and the regenerated `repo.schema.json` texts (T32,
  M7; the texts live in pin-core `keys.rs`); the D and E keys exist (D410) and the policy already answers
  `anyway(case, name)`.
- O2 S60's tail plant needs the variant `$T2/lib:$TAG` with `unseen-include-match = "TAG"` (R7).
- O3 `anyway-followed/` stays unchanged (row 45b's test); case D gets `anyway-followed-d/`.
- O4 D498's unit: `left` counts path bytes (`yaml.rs` l.30–37); a parsed text byte is charged as one (no new budget,
  no constant).
- O5 The E rerun row carries the suffix (`ok (resolved anyway: unseen-include; …)`): the row is read only because E is
  on; T32 documents it, and that a D rerun row has none (N1).
- O6 X1 per file (H1; main's condition met: ≈ 20 production lines, no memory per scalar); the `$` variant's anchor row
  stays (BA tests `project.rs` l.734, l.747).
- O7 D613 (L4's "consider"): no row for an all-restored group whose row is its `Outcome::Unseen` skip.
- O8 The E guard test (M5) is A2's T26 (the guard and marker file), not A1's.
- O9 T15's old plant (`lend` on any name) moves to T9/T20, where it goes red; T15 gets T19's old second plant.

### §P Plan-review resolution (`$RD/plan-review.md`; finding → change)

| Finding | Change |
|---|---|
| H1 X1 via `Scalar.via` | Per file in `discover.rs` (≈ 20 lines, no `Value` change, no memory per scalar): T7 rewritten (paths `discover.rs`, `project.rs`; no `value.rs`, which is `pipeline/value.rs` and untouched), D497, F.7, A.2 (pre-probe), A.4, B.3, R4, §H (no `#[ignore]`d verify), T28 plant, O6; `!reference` gap → §L L6 |
| M1 plants that cannot go red | T15: plant → `check_cases` omits `Outcome::Unseen` (internal row), exact row set; T19: plant 2 → `[Unseen]` alone; T20: digest variant for E's position; T22: split (i)/(ii), `lit` red; T29: < 1 MiB files (960 KiB + 20 tab lines), derived count; §E rows; O9 |
| M2 a `as_seen` charged with E off | D610: `ProjectEnv.unseen_include` (T3b), `Inputs`/`Built.unseen_only` (T4), `spend_counts_as_seen_only_with_e` (T5); keys-off invariant in §Invariants |
| M2 b ignore key via `seen()` | D611: `with_target` reads `refused` (T2) |
| M2 c D491 with A/B on | V §5.9 (VD64, S58) demands it: D612, §D, README (T32), T10 unit, T23 `d_off_a_on_names_followed_definition`, R8 |
| M2 GOLD1/T22 not a proof | T0b: keys-off goldens recorded on BA's code; GOLD2; OPT0; S5; R9 |
| M3 `Seen.unseen` type | `Option<Skip>` per use, set in `over()` after `decide::uses` (T3, D490, F.3, F.4, T10) |
| M4 D498 breaks `spent ≤ path_max` | Clamp + `saturating_sub`, bytes via `c2b` (T8, F.8, D498, O4); `tree_within_charge_clamped_to_left`; P6 dropped |
| M5 no E guard test | T26 `guard_e_no_request` (+ D492 variant); §G.2 S1; §E row |
| M6 N3 exit 1 → 0 | V keeps the step-4 row; N3 asked for text only → status kept: T13 (`fate` rule, rows.rs), D495, F.5, T27 exit codes, S13 |
| M7 inert key texts | T32: `keys.rs` l.901–922, regenerate `repo.schema.json`, `committed_schemas_match`; O1 |
| L1 `stale.rs:321` | T2's permitted change |
| L2 T1 file list | T1: 23 literals, 9 files; A.3 grep |
| L3 names memo scope | T9, F.3: memo per call |
| L4 all-restored definition group | T12 fallback + D613 no-row rule; T19 asserts it; O7 |
| L5 `common::fixtures()` | T6: inline `MemFiles`; fixtures dir dropped from T6 |
| L6 `support/mod.rs` owner | B.3: A1 owns, A2 never, A3 after Join A1/A2; T22, T29 files |
| L7 `T2` in the tail variant | T20: `T2` = the stub registry's host and path |
| L8 trust note | T32: job-level `variables:`, a later include, `workflow:rules:variables` |
| N1 E vs D rerun suffix | §D, T32, O5 |
| N2 D492 group refused by the guard | §G.2 S12 (accepted), T26 expectation |
