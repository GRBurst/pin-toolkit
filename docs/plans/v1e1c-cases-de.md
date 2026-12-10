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
  split into a later part if large — decided here by size (§C D499, §L L1, L2).
- Process: lanes ≤ 6 tasks (Opus implementers stop at ~150 requests); private `CARGO_TARGET_DIR` per lane, disk tight
  (~70 GB free); GATE only at joins; `check:` grep-only; memo/budget tests for every walk over alias-shared trees;
  byte-exact splice; snapshots change only where listed; checkpoint review, Opus security review, acceptance sweep,
  README "Behaviour changes (V1e-1c)", spec close-out, final Opus review.

Branch and review status:
- Branch `v1e1c`, worktree `/home/pallon/projects/pin-ci-images/.worktrees/v1e1c`, from `mg` at `4728b9ed` (M-G complete,
  its merge pending the owner; the plan is rebased if `mg` moves). **BA = `4728b9ed`** (a named commit, never
  `merge-base`, D343).
- Review dir `$RD = /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-12-10-v1e1c/` (exists; not committed).
- Plan review: pending (fresh read-only subagent, Opus).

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
- SNAP0: no `.snap` modified or deleted vs BA, except the files T0 lists for T7, T13, T14 (expected none); added only with
  prefixes `anyway_de__`, `anyway_e__`, `anyway_d__`, `anyway_residuals__`; no `.snap.new`.
  GOLD1: `git diff --quiet "$BA" -- 'crates/pin-toolkit/tests/snapshots/follow_base__*' 'crates/pin-toolkit/tests/snapshots/variables_anyway__*'`
  (D/E off: the V1d-3 and V1e-1a goldens never change). DRIFT1
  `test -z "$(git diff "$BA" -- crates/pin-toolkit/tests/drift.rs | grep '^-[^-]')"`; CARGO0
  `git diff --quiet "$BA" -- Cargo.lock '*Cargo.toml'`; SPEC0 `git diff --quiet "$BA" -- docs/superpowers` (until T33);
  OPT0 = SNAP0 && GOLD1 && DRIFT1 && CARGO0.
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

## V1e-1c: resolve-anyway cases D and E (≈ 360 production lines, ≈ 1 600 test lines; 35 tasks, 13 with production code) (branch: v1e1c; depends: M-G at BA)

Acceptance:
- S59 (a), (b); S60 (unread include, `follow = false`, `template:`; the script-reader variant with and without
  `other-readers-match`; the different-artifacts variant); S61 (c); rows 79, 80; each by the check named in §E; every §E
  and §G.2 plant seen red (the outline's three plants: resolve anyway after the guard → S59 (b); E matching only the
  tail's name → S60 tail variant; a case-E use pinned without its group's other outcomes → S60 script-reader variant).
- `Failed.as_seen` property: only case E sets it (`as_seen_only_case_e`); `tail_check` sets `Failed.refused` (D486).
- Opt-in: with D and E off every V1d-3/V1e-1a/V1e-1b golden is unchanged (GOLD1); D and E keys are live (D410 ends).
- Residuals: N3 (D495), spot N2 (D496), X1 (D497), tab-retry charge (D498); `<local>` property (D500).
- SNAP0, GOLD1, DRIFT1, CARGO0 at every commit; GATE, NIX, DRIFT, LEGS, BUILDS green at T31; no build-up marker left.

### Lane 0 — base and scaffold (serial; worktree `v1e1c`; target `.target-v1e1c`)

- [ ] V1e1c.T0: Base and inventory. Record BA = `4728b9ed`; GATE and NIX at BA into `$RD/base.md` (counts per test
  binary; free disk). Run every §A.3 grep and correct §A.2 in place (line numbers at BA), ending §A.2 with a line that
  starts `A.2 verified at BA (<date>)`. Probes (worktree `.tmp/`, release binary, output in `$RD/probes.md`): P1 X1 —
  an include entry `ref: *v` with `&v` outside `include:`, and two entries aliasing one anchor: which line gets a row;
  P2 N3 — `f1x2` shape (security-review-3 l.77) with A on; P3 spot N2 — `["…\x61lpine:$T", docker.io/library/python:$T]`;
  P4 S60 with D/E keys on at BA (inert: rows = VD5); P5 the T46i hostile shape (150 files, `--api-includes`) wall time;
  P6 the unit of `yaml::tree_within`'s `left` (bytes or paths). List every existing test and `.snap` that asserts the old
  N3/N2/X1 rows or D503's "no case for a followed definition" (permitted changes of T7, T10, T13, T14), and every
  `Failed {` / `Seen {` literal (T1, T3). No production code.
  files: docs/plans/v1e1c-cases-de.md · verify: GATE · check: `grep -q '^A.2 verified at BA (' docs/plans/v1e1c-cases-de.md` · depends: —
- [ ] V1e1c.T1: `Failed.refused` vocabulary (D486; §F.1). `origin.rs` `Failed` (l.179) gains `refused: Option<Composed>`
  and `Failed::seen()` (`as_seen` else `refused`); every `Failed {` literal (27 at planning, T0's list, across
  `vars.rs`, `pipeline/mod.rs`, `project.rs`, `run/remote.rs`, `stale.rs`, `dissolve.rs`, `fake.rs`, `origin.rs`,
  `plugin.rs`, `gitlab/files_api.rs`, `share.rs`) gets `refused: None`. No behaviour change. RED (`origin.rs` tests):
  `failed_seen_prefers_as_seen` against a stub `seen()` returning `None`. Size ≈ 35 (literal lines mechanical).
  files: crates/pin-core/src/{origin.rs,plugin.rs,share.rs,run/remote.rs,run/pass/stale.rs,run/pass/dissolve.rs,run/pass/fake.rs}, crates/pin-gitlab-ci/src/{vars.rs,pipeline/mod.rs,project.rs,gitlab/files_api.rs} · verify: TC failed_ && TG '' && OPT0 · check: `grep -q 'pub refused: Option<Composed>' crates/pin-core/src/origin.rs` · depends: T0
- [ ] V1e1c.T2: `tail_check` sets `refused` (D486; V §5.2; outline l.92). `vars.rs` `tail_check` (l.1065–1083):
  `as_seen: None, refused: Some(c)`. Readers move: `stale.rs` `failed` (l.181–205, D438) lends `f.refused`;
  `project.rs` `with_target` (l.171) and `notes.rs` `read` (l.76–90) and `pipeline/mod.rs` `spend_last` (l.522–531)
  read `f.seen()`. Permitted test changes: `pipeline/mod.rs` `settle_applies_tail_check` (l.1295) asserts
  `f.refused.is_some() && f.as_seen.is_none()`; `stale.rs` test helper (l.427) builds `refused: Some(c)`. RED: the
  changed `settle_applies_tail_check`. Planted: `stale::failed` reads `as_seen` → D438's `stale` tests red. Size ≈ 15.
  files: crates/pin-gitlab-ci/src/{vars.rs,project.rs,pipeline/mod.rs}, crates/pin-core/src/run/pass/{stale.rs,notes.rs} · verify: TG settle_ && TG no_position && TC stale && TC notes && OPT0 · check: `grep -q 'refused: Some(c)' crates/pin-gitlab-ci/src/vars.rs` · depends: T1
- [ ] V1e1c.T3: Core scaffold (D488, D490; §F.3). `share.rs`: `Seen.unseen: BTreeMap<usize, Skip>` (every `Seen {`
  literal, T0), `Outcome::Unseen(Skip)` with its `skip()` arm (doc: "case E: a use whose include was not read"); new
  `run/pass/unseen.rs` (`mod unseen;` in `run/pass.rs`): `Lent`, `lend` (typed wrong stub: lends nothing), `settle`
  (stub: no-op), `names` (stub: empty); `over()` (l.280–311) calls `lend` after `rebuild`, before `decide::uses`, hands
  `lent.reasons()` to `decide::uses` for `Seen.unseen`, and calls `settle` right after `guard::check` (l.292).
  `fake.rs`: `Model::use_unseen(kind, at, ctx, reason, parts)` (an `Err` with `as_seen: Some`). Doc test none (all
  `pub(super)`). Build-up markers on unused items. Size ≈ 45.
  files: crates/pin-core/src/{share.rs,run/pass.rs,run/pass/unseen.rs,run/pass/decide.rs,run/pass/fake.rs} · verify: TC share && TC pass && OPT0 · check: `grep -q 'Unseen(Skip)' crates/pin-core/src/share.rs` · depends: T2

**Fork A** (orchestrator; disk rule: delete `.target-v1e1c`, then open P ∥ C from the T3 commit). Lane P needs T1/T2's
`Failed`; lane C T3's scaffold and `fake.rs` helper. The file sets are disjoint (§B.3).

### Lane P — the plugin sets `as_seen`; X1; tab retries (`.worktrees/v1e1c-p`; ∥ C; T4–T8; one leg)

- [ ] V1e1c.T4: `Built.unseen_only` (D487 part 1; V §5.2 "the sole reason is an external include that was not read").
  `pipeline/mod.rs` `Built` (l.138–161) gains `unseen_only: bool`, set in `build` (l.165–216): `p.broken` non-empty and
  every cause ∈ {`Cause::Phase(_)`, `Cause::FollowOff`, `Cause::NotFollowed`} (`include.rs` l.207–235; `merge.rs`
  `external_cause` l.108–122 and `external` l.205–231: `could not be read`, `is not read (…)`, `is not followed
  (follow = false)`, `is not followed in this version` — rows 43b, 43c, 63, 82). RED (`pipeline/mod.rs` tests):
  `unseen_only_for_unread_externals` (one unread project include; `follow = false`; a template; a too-large file),
  `unseen_only_false_for_local_or_parse_failures` (a missing local include; an external that `cannot be followed`
  (parse); one unread external plus one missing local). Stub: `false`. Planted: `Cause::Phase(_) | _` → the second red.
  Size ≈ 15.
  files: crates/pin-gitlab-ci/src/pipeline/mod.rs · verify: TG unseen_only && OPT0 · check: `grep -q 'unseen_only: bool' crates/pin-gitlab-ci/src/pipeline/mod.rs` · depends: Fork A
- [ ] V1e1c.T5: The plugin sets `as_seen` (D487; V §5.2, §5.4 step 4a "never joins" l.1060–1066, S61). `vars.rs`:
  `finish_seen(value, gates, unseen)` = `finish` (l.1021–1037), except when the only gate is `built.broken`,
  `unseen` holds and `value` is `Ok(c)`: `Err(Failed { reason: broken, as_seen: Some(c), .. })`. `outcome()` (l.852)
  calls it with `built.unseen_only`. The settle map (l.500–510) keeps `as_seen` only if `also_read(Ok(c))` and
  `tail_check(Ok(c))` stay `Ok` and no `Part::Var` def of `c` is frozen (`Defs` l.141–306, `Definition.frozen`);
  else `None`. Matrix and `rules:variables` names fail `compose` (policy skips in scope), so they never get one.
  RED (`tests/externals.rs`): `as_seen_set_for_unread_external_only` (table: unread project include, `follow = false`,
  template, too large → `Some` with the composition text from the read files; missing local include, pipeline error,
  matrix name, `rules:variables` name, frozen definition (conditional include), computed tail, escapes → `None`).
  Stub: `finish_seen` = `finish`. Planted: drop the frozen check → the frozen row red. Size ≈ 35.
  files: crates/pin-gitlab-ci/src/{vars.rs,pipeline/mod.rs}, crates/pin-gitlab-ci/tests/externals.rs · verify: TG as_seen_ && TG settle_ && OPT0 · check: `grep -q 'fn finish_seen' crates/pin-gitlab-ci/src/vars.rs` · depends: T4
- [ ] V1e1c.T6: `Failed.as_seen` property (outline §3; V §5.2). `tests/fixture_properties.rs`
  `as_seen_only_case_e`: ∀ fixture of the plugin's corpus (the file's existing fixture list) ∀ use `Err(f)`:
  `f.as_seen.is_some()` ⇒ `f.reason.class == Follow` ∧ the text matches `^include .+ (is not read|could not be
  read|is not followed)` ∧ `f.refused.is_none()`; and ∃ fixture with `as_seen.is_some()` (non-vacuous; add the S60
  shape if the corpus has none). Test-only; the red is the plant: `tail_check` sets `as_seen: Some(c)` again → red.
  files: crates/pin-gitlab-ci/tests/fixture_properties.rs, crates/pin-gitlab-ci/tests/fixtures/** · verify: TG as_seen_only && OPT0 · check: `grep -q 'fn as_seen_only_case_e' crates/pin-gitlab-ci/tests/fixture_properties.rs` · depends: T5
- [ ] V1e1c.T7: X1 — an aliased include `ref` gets its row (D497; D426 reversed; V1d-3 close-out). `value.rs` `Scalar`
  (l.36–60) gains `via: Option<Site>`: the outermost alias token's site (`yaml.rs` `Node::Alias` span, l.110,
  l.725–731), set by the builder (l.370–384) where it sets `aliased`; `pipeline/mod.rs` `entry_uses_of` (l.767–830)
  takes `at` and the dedup key (l.784–796) from `via` when the entry is borrowed, so each entry's row lands on its own
  alias line (text unchanged: `NO_TARGET`, `project.rs` l.686). RED (`tests/pipeline.rs`): `x1_aliased_ref_use_at_alias`
  (one entry; two entries sharing one anchor → two uses, each at its alias), `x1_alias_bomb_bounded` (a 2^16-wide
  alias tree under `include:`: uses ≤ entries, steps bounded by the builder's budget). Stub: `via: None`. Planted:
  dedup by the anchor site again → the two-entry case red. Memory: `pass_peak_memory_follow_heavy` (D565) stays green.
  Permitted changes: T0's list. Size ≈ 25.
  files: crates/pin-gitlab-ci/src/{value.rs,pipeline/mod.rs}, crates/pin-gitlab-ci/tests/pipeline.rs · verify: TG x1_ && TG pass_peak_memory && OPT0 · check: `grep -q 'pub via: Option<Site>' crates/pin-gitlab-ci/src/value.rs` · depends: T6
- [ ] V1e1c.T8: Tab retries charge the text they parse (D498; V1e-1a close-out carry-over, T46i F1). `yaml.rs`
  `parse()` (l.1070–1105): a failed walk adds `max(built, parsed)` to `spent` (`parsed` = the error marker's byte
  offset, in `left`'s unit per T0 P6), so `tree_within` (`yaml/tree.rs` l.159–207) draws every retry from the shared
  `left` (D571, D574) and the per-call `RETRY_BUDGET` (l.1024) stays a per-file cap. RED (`yaml/tree.rs` tests):
  `tree_within_failed_walk_charges_parsed_text` (1 MiB quoted scalar, then `k: \tx`: `left` drops ≥ 1 MiB per failed
  walk), `tree_within_retries_shared_across_files` (150 such texts on one `left`: Σ re-parsed bytes ≤ initial `left`
  + Σ `src.len()`). Stub: charge `built`. Existing `tree_within_tab_retries_draw_on_the_budget` (l.601) and
  `tree_within_invalid_file_pays_its_walks` (l.615) stay green unchanged. Size ≈ 15.
  files: crates/pin-core/src/{yaml.rs,yaml/tree.rs} · verify: TC tree_within && OPT0 · check: `grep -q 'fn tree_within_failed_walk_charges_parsed_text' crates/pin-core/src/yaml/tree.rs` · depends: T7

### Lane C — case E's lend and settle, case D, N3, N2 (`.worktrees/v1e1c-c`; ∥ P; T9–T14; one leg)

- [ ] V1e1c.T9: `unseen::lend` and `names` (D488, D489; §F.3; V §5.9 "names matched: every variable the use reads").
  `lend`: for each use `u` with `Err(f)`, `f.as_seen = Some(c)`, `project.exceeded` none, and every name of
  `names(project, c)` enabled for `AnywayCase::UnseenInclude` (`ctx.policy().anyway`, `policy/decide.rs` l.170):
  `value = Ok(c)`, `Lent.uses[u] = f`. `names`: the names of every `Part::Var` def at any depth and every
  `Part::Computed` name except the join's `@` (`vars.rs` `compose_pair`), memo by `DefId` (a def's parts are walked
  once). RED (`unseen.rs` tests, `fake.rs` models): `lend_needs_every_name` (`$REG/tool:$T2` with `REG|TAG` → kept
  `Err`; `$T2/lib:$TAG` with `TAG` → kept), `lend_off_lends_nothing`, `lend_skips_exceeded_model`,
  `lend_names_memo_bounded` (a 2^16-leaf composition of 17 doubling defs: `steps::tick` ≤ 17·k). Stub: T3's. Planted:
  names = tail def only → `lend_needs_every_name` red. Size ≈ 40.
  files: crates/pin-core/src/run/pass/unseen.rs · verify: TC lend_ && OPT0 · check: `grep -q 'fn lend_needs_every_name' crates/pin-core/src/run/pass/unseen.rs` · depends: Fork A
- [ ] V1e1c.T10: E as one more outcome; case D (D490, D491; V §5.4 step 4 l.1020, §5.9 cases table). `share.rs`
  `check_cases` (l.307–335): after the styles, `(Outcome::Unseen(first lent use's VD5 reason), Some(E))` when the
  group has a definition at its site (`name` is `Some`) and a use in `Seen.unseen`; the context case
  (l.321) is `D` when `g.site.file.is_external()`, else `C` (D503's `None` ends). `Seen.unseen` comes from T3's wiring.
  RED (`share.rs` tests): `case_e_is_last_outcome`, `case_e_none_without_definition` (tail literal at the use site),
  `case_d_tags_followed_context` (row text 45b unchanged). Permitted change: T0's D503 test (its expectation `None` →
  `Some(D)`). Planted: E pushed first → `case_e_is_last_outcome` red. Size ≈ 25.
  files: crates/pin-core/src/{share.rs,run/pass/decide.rs} · verify: TC case_ && TC share && OPT0 · check: `grep -q 'fn case_e_is_last_outcome' crates/pin-core/src/share.rs` · depends: T9
- [ ] V1e1c.T11: `unseen::settle` (D488, D492, D493; §F.3). After `guard::check`: a lent use stays `Ok` iff a site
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
- [ ] V1e1c.T12: Rows and notes of a restored use (D494; V §5.4 step 4a "its E-use keeps VD5's skip row at the use
  site and the group's row is that of its first outcome that is not enabled"). `rows.rs` `group` (l.138–216): members
  whose value is `Err` (only restored lent uses can be) are skipped for `first` and the run-file site; a group with no
  definition whose every member is `Err` emits no row (its uses' rows stand, `failed_uses` l.319). `notes.rs` `notes`
  (l.133–140): `row[u] = g.row` only for `Ok` members. RED (`rows.rs`, `notes.rs` tests): `restored_e_use_keeps_vd5_row`,
  `group_row_at_definition_not_at_restored_use`, `notes_keep_vd5_for_restored`. Planted: drop the `Err` filter in
  `rows::group` → `group_row_at_definition_not_at_restored_use` red. Size ≈ 20.
  files: crates/pin-core/src/run/pass/{rows.rs,notes.rs} · verify: TC rows && TC notes && OPT0 · check: `grep -q 'fn restored_e_use_keeps_vd5_row' crates/pin-core/src/run/pass/rows.rs` · depends: T11
- [ ] V1e1c.T13: N3 — a group cleared by the site fixpoint names the site (D495; security-review-3 l.77). `dissolve.rs`
  `sites` (l.143–186) also returns, per group whose flag it clears, the first failed site and whether a definition's
  value is there; `step4a` (l.24–74) sets that group's row (§F.5 texts, class `Policy`) instead of the step-4 row,
  which named an enabled case. RED (`dissolve.rs` tests): `n3_cleared_group_row_names_site` (f1x2: `$T` for two
  artifacts with A on, one site shared with a use outside the group), `n3_definition_at_site_row`. Permitted changes:
  T0's list. Planted: keep the step-4 row → `n3_cleared_group_row_names_site` red. Size ≈ 25.
  files: crates/pin-core/src/run/pass/dissolve.rs · verify: TC n3_ && TC dissolve && OPT0 · check: `grep -q 'fn n3_cleared_group_row_names_site' crates/pin-core/src/run/pass/dissolve.rs` · depends: T12
- [ ] V1e1c.T14: Spot N2 — a line unit's followers say why (D496; security-fix-spotcheck-3 l.82). `site_edit.rs`
  `line_units` (l.144–173): a member that writes gets the first refused one's status and the row
  `not written: another image on this line is refused (<first's reason text>)` (§F.6); a refused member keeps its own
  row and status. RED (`site_edit.rs` tests): `n2_follower_row_names_unit`, `n2_refused_member_keeps_own_row`.
  Permitted changes: T0's list. Planted: followers copy the first's row → `n2_follower_row_names_unit` red. Size ≈ 15.
  files: crates/pin-core/src/run/pass/site_edit.rs · verify: TC n2_ && TC site_edit && OPT0 · check: `grep -q 'fn n2_follower_row_names_unit' crates/pin-core/src/run/pass/site_edit.rs` · depends: T13

**Join A** (orchestrator): merge P, then C into `v1e1c`; GATE, DRIFT, NIX; remove `.worktrees/v1e1c-{p,c}`, their
branches and targets.

### Serial after Join A

- [ ] V1e1c.T15: S60 end to end (row 80; D487–D494). Fixture `anyway-unseen` (§G.1). New `tests/anyway_de.rs`:
  `s60_unseen_include_pinned_at_use_site` (default: no local copy, `api-includes = false`; `unseen-include-match =
  "REG|TAG"`: `image: $REG/app:$TAG@sha256:<d>  # <tag>` at the use site, row `pinned … (resolved anyway:
  unseen-include; $REG, $TAG)`, JSON `resolved_anyway: ["unseen-include"]`; `$REG/tool:$T2` stays `skipped (include
  <label> is not read (no local copy; api-includes = false))`; the run file differs only in the spliced range),
  `s60_follow_false`, `s60_template` (each its own VD5 reason for the tool image), `s60_off_rows_are_vd5` (keys off:
  rows as at BA). Test-only; the red is the plant: `lend` lends when any name is enabled → `$REG/tool:$T2` pinned → red.
  files: crates/pin-toolkit/tests/anyway_de.rs, crates/pin-toolkit/tests/fixtures/anyway-unseen/** · verify: `cargo test -p pin-toolkit --test anyway_de` && OPT0 · check: `grep -q 'fn s60_unseen_include_pinned_at_use_site' crates/pin-toolkit/tests/anyway_de.rs` · depends: Join A
- [ ] V1e1c.T16: S59 end to end (row 79; D491). Fixture `anyway-followed-d` (§G.1, a copy of `anyway-followed` with
  `followed-definition-match = "TAG"`; `anyway-followed` itself is unchanged, row 45b's test reads it). In
  `tests/anyway_de.rs`: `s59a_followed_definition_pinned_at_use_site` (`--api-includes`, wiremock; global
  `trusted-registries`: `…/app:$TAG@sha256:<d>  # 1.0` at the use site; the followed `tag.yml` is not written; one
  registry request), `guard_s59b_no_request` (no `trusted-registries`: row 61 `skipped (text from <label> would be sent
  to registry.example.com, which is not a trusted registry (leak guard; …))`; the registry stub receives no request).
  Test-only; the red is the plant: `step4a` after `guard::check` in `over()` → `guard_s59b_no_request` red (a request).
  files: crates/pin-toolkit/tests/anyway_de.rs, crates/pin-toolkit/tests/fixtures/anyway-followed-d/** · verify: `cargo test -p pin-toolkit --test anyway_de` && OPT0 · check: `grep -q 'fn guard_s59b_no_request' crates/pin-toolkit/tests/anyway_de.rs` · depends: T15
- [ ] V1e1c.T17: CHECKPOINT REVIEW (fresh read-only subagent, `review` card, not Opus): diff `BA..HEAD`, plan §C–§F,
  §E. Output `$RD/checkpoint-1.md`; fixes `T17a…` (RED first, spot check each); decisions from D610 on (§L L5).
  files: — · verify: review file exists, verdict line · check: — · depends: T16
- [ ] V1e1c.T18: SECURITY REVIEW (∥ T17; Opus, `model: "anthropic/claude-opus-5-5"`, read-only). Scope: §G.2 S1–S12, the
  lend/settle order around the leak guard, the restore rule, case D's writes, every new text (rows, notes, JSON,
  `--debug`), X1's row, the tab-retry bound. Output `$RD/security-review-1.md`; fixes `T18a…` (RED first, spot check
  each).
  files: — · verify: review file exists, verdict line · check: — · depends: T16

**Fork B** (orchestrator; disk rule: A1 ∥ A2, then A3): test-only lanes; the planted violation is each task's red.
Each lane owns one new test file and its fixtures (prefix = lane file stem).

### Lane A1 — case E variants (`.worktrees/v1e1c-a1`; `tests/anyway_e.rs`; T19–T22)

- [ ] V1e1c.T19: S60 script-reader variant (V rev. 7 M2). S5's shape (`APP_VERSION` read by `script: docker push
  …:$APP_VERSION-$CI_COMMIT_TAG`) plus an unread include: `unseen-include-match = "APP_VERSION"` only → definition row
  `skipped ($APP_VERSION is also used at <f>:<l> (script))`, the use keeps its VD5 row, nothing written; with
  `other-readers-match = "APP_VERSION"` too → pinned at the use site (`resolved anyway: other-readers, unseen-include`).
  Planted: `settle` keeps every lent use → the first half's use row red (no VD5 row). Second plant: `check_cases`
  omits `Outcome::Unseen` → the first half pins → red.
  files: crates/pin-toolkit/tests/anyway_e.rs, crates/pin-toolkit/tests/fixtures/anyway_e-*/** · verify: `cargo test -p pin-toolkit --test anyway_e` && OPT0 · check: `grep -q 'fn s60_script_reader_variant' crates/pin-toolkit/tests/anyway_e.rs` · depends: Fork B
- [ ] V1e1c.T20: S60 artifacts and tail variants. `TAG` for two artifacts + unread include, E on: `unresolved ($TAG is
  used for different artifacts: …)`; with A on too: both pinned at their sites. Tail variant (§O O2):
  `image: $T2/lib:$TAG`, `unseen-include-match = "TAG"` → stays VD5. Tests `s60_artifacts_variant`,
  `s60_tail_variant`. Planted: `names` = tail def only → `s60_tail_variant` red (pinned); E pushed before the
  conflict → `s60_artifacts_variant` red (row text).
  files: crates/pin-toolkit/tests/anyway_e.rs, crates/pin-toolkit/tests/fixtures/anyway_e-*/** · verify: `cargo test -p pin-toolkit --test anyway_e` && OPT0 · check: `grep -q 'fn s60_tail_variant' crates/pin-toolkit/tests/anyway_e.rs` · depends: T19
- [ ] V1e1c.T21: E rerun (S62's shape for E; R6-2, rev. 7 H1, L1). On T15's output: a second run writes nothing,
  rows `ok (resolved anyway: unseen-include; $REG, $TAG)`, exit 0; `TAG` bumped → `--check` exits 1, a run re-pins
  digest and comment, no moved-tag reason; E off again → VD5 row, no registry request, the digest stays (rev. 7 L1
  exception). Planted: `check_cases` adds `Outcome::Unseen` to groups without a definition (D492 reverted) → second
  run's rows red.
  files: crates/pin-toolkit/tests/anyway_e.rs · verify: `cargo test -p pin-toolkit --test anyway_e` && OPT0 · check: `grep -q 'fn e_rerun_maintains_pin' crates/pin-toolkit/tests/anyway_e.rs` · depends: T20
- [ ] V1e1c.T22: E is opt-in and bounded (VD66; §G.2 S5, S7). `e_off_changes_nothing`: ∀ corpus in
  `variables_anyway.rs` `CORPORA` and the S60 fixture, `ANYWAY_ALL` (A–C) vs `ANYWAY_ALL` + E for `.*` on a pipeline
  without an unread include: identical rows and files. `e_alias_bomb_bounded`: a run file with 2^16-wide alias-shared
  definitions and an unread include, E on for `.*`: the run ends within the model budget (rows `exceeded`-class), no
  lend. Planted: `lend` ignores `enabled` → `e_off_changes_nothing` red (keys off variant pins).
  files: crates/pin-toolkit/tests/anyway_e.rs · verify: `cargo test -p pin-toolkit --test anyway_e` && OPT0 · check: `grep -q 'fn e_off_changes_nothing' crates/pin-toolkit/tests/anyway_e.rs` · depends: T21

### Lane A2 — case D, not-cases, guard (`.worktrees/v1e1c-a2`; `tests/anyway_d.rs`; T23–T26)

- [ ] V1e1c.T23: Case D shapes (row 79 vs 45b). Two run-file uses of the followed `TAG` → both pinned at their sites,
  JSON `resolved_anyway: ["followed-definition"]`, suffix names `$TAG` only; `outside-run-match = "TAG"` with D off →
  row 45b unchanged (D503 kept for C). Planted: the context case is `C` for a followed site again → red.
  files: crates/pin-toolkit/tests/anyway_d.rs, crates/pin-toolkit/tests/fixtures/anyway_d-*/** · verify: `cargo test -p pin-toolkit --test anyway_d` && OPT0 · check: `grep -q 'fn d_two_uses_pinned' crates/pin-toolkit/tests/anyway_d.rs` · depends: Fork B
- [ ] V1e1c.T24: Case D upstream change (V §5.9 case D: "re-pinned by the next run that reads it (--check fails until
  then)"). After T16's pin, the served `tag.yml` says `TAG: "1.1"`: `--check` exits 1; a run re-pins digest and
  comment `# 1.1`; served `1.0` again with the comment kept and the digest unchanged → `ok`. Planted: `record_differs`
  returns `false` → red.
  files: crates/pin-toolkit/tests/anyway_d.rs · verify: `cargo test -p pin-toolkit --test anyway_d` && OPT0 · check: `grep -q 'fn d_upstream_change_repins' crates/pin-toolkit/tests/anyway_d.rs` · depends: T23
- [ ] V1e1c.T25: S61 (c) and the not-cases for D and E (S61; V §5.9 "Not cases"). S44's shape with its file read,
  `other-readers = true` (the only use in a followed file) → nothing written, rows as without the setting
  (`s61c_followed_use_only`). E never joins for a frozen definition (conditional include), a `parallel:matrix` name, a
  `rules:variables` name, a run-time name: rows as with E off (`s61_e_never_joins`). Planted: `dissolvable` drops its run-file check →
  `s61c_followed_use_only` red; T5's frozen check dropped → the frozen row red.
  files: crates/pin-toolkit/tests/anyway_d.rs, crates/pin-toolkit/tests/fixtures/anyway_d-*/** · verify: `cargo test -p pin-toolkit --test anyway_d` && OPT0 · check: `grep -q 'fn s61c_followed_use_only' crates/pin-toolkit/tests/anyway_d.rs` · depends: T24
- [ ] V1e1c.T26: Guard and markers for D and E (§G.2 S1–S4). Every sink (rows, `-v` notes, warnings, JSON, `--debug`,
  error texts) of the S59 and S60 fixtures, both modes: `assert_no_marker` (the followed file's `UNUSED` marker);
  suffix names ⊆ the names the use reads; `guard_s59b_text_not_sent` (a variant `TAG: "never-sent-tag"`: the string is
  in no request and no output). Planted: site-group names take every def of the followed file → the suffix check red.
  files: crates/pin-toolkit/tests/anyway_d.rs · verify: `cargo test -p pin-toolkit --test anyway_d` && OPT0 · check: `grep -q 'fn guard_s59b_text_not_sent' crates/pin-toolkit/tests/anyway_d.rs` · depends: T25

**Join A1/A2** (orchestrator): merge A1, then A2; GATE, DRIFT, NIX; remove their worktrees, branches and targets; then
open A3.

### Lane A3 — residuals end to end (`.worktrees/v1e1c-a3`; `tests/anyway_residuals.rs`; T27–T30)

- [ ] V1e1c.T27: N3 and N2 end to end. `n3_row_names_site` (P2's shape: the row names `<file>:<line>`, not `$T is used
  for different artifacts`); `n2_follower_row` (P3's line: python's row `not written: another image on this line is
  refused (edit site has escapes)`; the line byte-identical). Planted: T13 and T14 reverted one at a time → red.
  files: crates/pin-toolkit/tests/anyway_residuals.rs, crates/pin-toolkit/tests/fixtures/anyway_residuals-*/** · verify: `cargo test -p pin-toolkit --test anyway_residuals` && OPT0 · check: `grep -q 'fn n3_row_names_site' crates/pin-toolkit/tests/anyway_residuals.rs` · depends: Join A1/A2
- [ ] V1e1c.T28: X1 end to end. P1's shapes: each aliased include `ref` has a row at its alias line (`skipped (no
  editable position: the value comes from an anchor or !reference)`), nothing written, no text of the anchored value in
  the row. Planted: T7's `via` ignored → red (no row).
  files: crates/pin-toolkit/tests/anyway_residuals.rs, crates/pin-toolkit/tests/fixtures/anyway_residuals-*/** · verify: `cargo test -p pin-toolkit --test anyway_residuals` && OPT0 · check: `grep -q 'fn x1_aliased_ref_has_row' crates/pin-toolkit/tests/anyway_residuals.rs` · depends: T27
- [ ] V1e1c.T29: Tab retries across followed files (D498). 40 followed files (wiremock, `--api-includes`) each a
  1 MiB quoted scalar plus 200 `kN:\tx` lines: the files past the shared budget get `could not be read (…)` rows
  (derived from the budget, not a literal count); the pass reads each file once. Wall time is §J's (P5). Planted: T8's
  charge reverted → every file parsed (rows differ) → red.
  files: crates/pin-toolkit/tests/anyway_residuals.rs · verify: `cargo test -p pin-toolkit --test anyway_residuals` && OPT0 · check: `grep -q 'fn tab_retries_share_the_budget' crates/pin-toolkit/tests/anyway_residuals.rs` · depends: T28
- [ ] V1e1c.T30: `<local>` (L2's first branch; D500). ∀ fixture and variant of `follow_api.rs` `CORPORA` and the S60
  fixture: every row, note and JSON reason matching `is not read \((.+)\)` has `<local>` = `no local copy` followed by
  `; ` and its remote part (no local source is read in this version, D511); every `sources` local entry adds the note
  `local paths are not read in this version`. Planted: `follow.rs` `not_allowed` (l.412) drops `no local copy; ` → red.
  files: crates/pin-toolkit/tests/anyway_residuals.rs · verify: `cargo test -p pin-toolkit --test anyway_residuals` && OPT0 · check: `grep -q 'fn local_reason_is_no_local_copy' crates/pin-toolkit/tests/anyway_residuals.rs` · depends: T29

**Join A3** (orchestrator): merge A3; GATE, DRIFT, NIX; remove its worktree, branch and target.

### Serial close

- [ ] V1e1c.T31: ACCEPTANCE SWEEP. Re-plant every §E and §G.2 plant (one at a time, on a scratch branch), each red
  seen, reverted; GATE NIX DRIFT LEGS BUILDS OPT0 SPEC0; no `build-up: V1e1c` marker; `as_seen: Some` only in
  `vars.rs` `finish_seen` and tests (grep); `assert_no_marker` call counts per new test file ≥ §G.1b; every §E/§G.2 box
  ticked; log `$RD/acceptance-1.md`.
  files: docs/plans/v1e1c-cases-de.md (boxes) · verify: GATE && NIX && OPT0 && SPEC0 · check: `! grep -q '^|.*\[ \]' docs/plans/v1e1c-cases-de.md && grep -q '^|.*\[x\]' docs/plans/v1e1c-cases-de.md` · depends: Join A3, T17*, T18*
- [ ] V1e1c.T32: README. "Behaviour changes (V1e-1c)" (§D); the `[pin.resolve-anyway]` example (l.3060–3075) and key
  table (l.1833–1836) lose "parsed and shown, no effect yet" for D and E; case D and E paragraphs (what is pinned,
  where, the names matched, the guard); Security: E trusts that the unread include does not redefine the matched
  names; turning E off again leaves the pins unchecked (rev. 7 L1: remove them by hand); X1, N2, N3 rows; the
  tab-retry limit is shared by a pass. RED: `tests/readme_keys.rs` `readme_behaviour_changes_v1e1c`;
  `bash scripts/check-readme-anchors.sh`.
  files: README.md, crates/pin-toolkit/tests/readme_keys.rs · verify: TT readme_ && bash scripts/check-readme-anchors.sh · check: `grep -q 'Behaviour changes (V1e-1c)' README.md` · depends: T31
- [ ] V1e1c.T33: CLOSE-OUT. Main spec §12 rows D486–D500 (+ any from D610 on); D426 and D439 annotated (D426 reversed
  by D497; D439 stays until the multi-tag part); §14.1 "V1e-1c close-out" (built; deviations; carry-overs: the yaml
  tree drop, a compact Value and the multi-tag comment to the later part of D499; `<local>` failure texts to V1e-2
  with local reads (D500); V1e-1b's N1 widening if main keeps it out (§L L4)). V spec: §5.9 "As built (V1e-1c)", §5.4
  step 4a the N3 sentence (D495), the planted list (l.2312–2319) names S60's tail variant (§O O2), §15 l.2636 answered
  (D487: `finish_seen`, no second pass), §15.1 row 11 "V1e-1c built"; outline §1 row ticked. SPEC0 ends here.
  files: docs/superpowers/specs/2026-11-09-pin-toolkit-design.md, docs/superpowers/specs/2026-11-12-variable-resolution-design.md, docs/plans/v1e1-outline.md · verify: TT readme_keys · check: `grep -q 'V1e-1c close-out' docs/superpowers/specs/2026-11-09-pin-toolkit-design.md` · depends: T32
- [ ] V1e1c.T34: FINAL REVIEW (Opus, `model: "anthropic/claude-opus-5-5"`, read-only, scratch under `.tmp/`): `BA..HEAD`
  against this plan, the spec rows of §E and main's brief. Output `$RD/final-review-1.md`; fixes `T34a…` (RED first,
  spot check each).
  files: — · verify: verdict approve · check: — · depends: T33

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
  `value.rs` `Scalar` l.36–60, builder l.370–384 (`aliased`); `crates/pin-core/src/yaml.rs` `Node::Alias` l.110,
  l.725–731, `RETRY_BUDGET` l.1024, `parse` l.1070–1105; `yaml/tree.rs` `tree_within` l.159–207, tests l.601, l.615.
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
  `ANYWAY_OFF` l.568), `readme_keys.rs` l.661; README l.1833–1836, l.3060–3075.

**A.3 Greps T0 runs** (from the worktree root):
- `grep -rn 'Failed {' crates/ | grep -v '^.*://'` (27 at planning) and `grep -rn 'Seen {' crates/pin-core/src`.
- `grep -rn 'as_seen' crates/` (readers: `stale.rs`, `notes.rs`, `project.rs`, `pipeline/mod.rs`, `share.rs`, `plugin.rs`,
  `dissolve.rs`, `fake.rs`, `origin.rs`).
- `grep -rn 'is_external()' crates/pin-core/src/share.rs` (D503's line) and its tests.
- `grep -rln 'edit site has escapes\|is used for different artifacts' crates/pin-*/tests/snapshots crates/pin-core/src`
  (N2/N3 expectations); `grep -rn 'NO_TARGET\|Borrowed' crates/pin-gitlab-ci/src` (X1).
- `grep -rn 'no effect yet' README.md crates/` (D410's texts).
- `grep -n 'RETRY_BUDGET\|spent' crates/pin-core/src/yaml.rs crates/pin-core/src/yaml/tree.rs` (P6).

**A.4 Consumers.** `Failed.as_seen`: core `notes::read` (reads), `stale::failed` (D438, moves to `refused`),
`project.rs` (text), `spend_last` (budget). `Outcome`: every `match` on it (`skip()`; T3 compiles them). Case keys:
`rows.rs` `var_keys`/`site_keys` (JSON `resolved_anyway`, suffix), `config show`. `Scalar.via`: only
`entry_uses_of`.

### §B Approach

**B.1 Data flow** (one pass, `run/pass.rs` `over`):

```
plugin.project ── uses: Err(Failed{reason: VD5, as_seen: Some(c)})  (D487: only case E)
   │
unseen::lend ── E enabled for every name of c? → value = Ok(c), Lent[u] = Failed   (D488, D489)
   │
decide::uses (Seen.unseen = Lent reasons) → share::check_cases: … , Outcome::Unseen (E, last)  (D490)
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
| 0 | T1–T3 files (`origin.rs`, every `Failed {` file, `share.rs`, `run/pass.rs`, `unseen.rs`, `decide.rs`, `fake.rs`, `stale.rs`, `notes.rs`) |
| P | `pin-gitlab-ci/src/{vars.rs,pipeline/mod.rs,value.rs}`, `pin-gitlab-ci/tests/{externals.rs,fixture_properties.rs,pipeline.rs,fixtures/**}`, `pin-core/src/{yaml.rs,yaml/tree.rs}` |
| C | `pin-core/src/run/pass/{unseen.rs,rows.rs,notes.rs,dissolve.rs,site_edit.rs}`, `pin-core/src/{share.rs}`, `run/pass/decide.rs` |
| serial (T15, T16) | `pin-toolkit/tests/anyway_de.rs`, fixtures `anyway-unseen/`, `anyway-followed-d/` |
| A1 / A2 / A3 | `tests/anyway_e.rs` / `tests/anyway_d.rs` / `tests/anyway_residuals.rs`, each with fixtures of its prefix |

P and C share no file (`share.rs`, `decide.rs` are C's after Lane 0; `vars.rs`, `pipeline/mod.rs` P's).

### §C Decisions (D486–D500; overflow from D610, §L L5)

| # | Choice | Rationale | Rejected alternative, why |
|---|---|---|---|
| D486 | `Failed.refused: Option<Composed>` holds `tail_check`'s refused composition; `Failed::seen()` = `as_seen` else `refused`; D438 lends `refused` | V §5.2 reserves `as_seen` for case E; D438 still needs the composition | an enum in `as_seen` (violates V §5.2's wording); drop the composition (breaks D438's stale-pin rows) |
| D487 | The plugin sets `as_seen` iff every broken include is an external one not read (`Phase`, `FollowOff`, `NotFollowed`), no pipeline error, no scope failure, `compose` is `Ok`, the composition passes `also_read` and `tail_check`, and no def read is frozen; computed in `finish_seen` (no second composition pass, V §15 l.2636) | V §5.2, §5.4 4a "never joins" (VD6, VD17, VD18) | a second compose without gates (double cost on hostile input); as_seen for `cannot be followed` (not in V's case E list) |
| D488 | pin-core lends `as_seen` as `Ok` before `decide::uses` (`run/pass/unseen.rs`) and settles right after `guard::check` | steps 3–4b run unchanged; the guard runs on site groups before any lookup (S59) | a parallel E-path in `share` (duplicates rules 1–4); settling before the guard (E-uses would bypass it) |
| D489 | E's names = every `Part::Var` def name at any depth + every `Computed` name except `@`; memo by `DefId` | V §5.9 "names matched: every variable the use reads" | the tail's name only (the outline's plant); top-level only (misses nested reads) |
| D490 | `Outcome::Unseen(first E-use's VD5 reason)`, class `Follow`, case E, last in VD38 order, only for groups with a definition | rev. 7 M2 "one more outcome"; the row stays the first not-enabled outcome | E first (would hide rules 1–4 in rows) |
| D491 | The context outcome on an external site is case D (`followed-definition`); D503's "no case" ends | V §5.9 cases table; row 79 | a separate outcome (row 45b's text already is this outcome) |
| D492 | A group without a definition (tail literal at the use site, e.g. a held pin) gets no E outcome; it is resolved and maintained as an ordinary use-site literal, tagged `anyway ∋ unseen-include` | R6-2 "a later run maintains the pin as an ordinary use-site literal"; S62 for E | an E outcome there (never dissolvable once a digest is held: `pin_tag` is `None`, so reruns would skip) |
| D493 | Site-group and use-site-group `names` ∪= the E-uses' names; keys in `AnywayCase::ALL` order | V §5.9 rows: "every name matched (E several)" | the definition's name only (hides what E matched) |
| D494 | A restored use keeps its VD5 row at its site; groups skip `Err` members for their row site and notes; a definition-less group of only restored uses has no row | V §5.4 4a "its E-use keeps VD5's skip row" | dropping restored uses from groups (changes the group's representative and row) |
| D495 | N3: a group cleared by `sites` gets `resolved anyway needs every use at <file>:<line> to be resolved anyway` or `resolved anyway needs <file>:<line> to hold no definition's value` (class `Policy`; §F.5) | the row names the real cause; UX only (security-review-3 N3) | keep the enabled case's text (misleading) |
| D496 | N2: a writing member of a refused line unit gets `not written: another image on this line is refused (<reason>)` with the first's status; a refused member keeps its own row | each row says why for its own token | the first's text on every token (spot N2) |
| D497 | X1: `Scalar.via` (outermost alias site); a borrowed include entry's use sits at its alias, deduplicated by it | every entry gets its row on its own line; text constant | D426's "no row" (now in scope); a row at the anchor (wrong line, deduplicated) |
| D498 | A failed YAML walk charges `max(built, parsed bytes)` to the shared budget | T46i: 150 files × 1 MiB ≈ 150 s; the charge bounds the pass | one pass-wide retry counter (new state through every caller) |
| D499 | Split: the yaml-tree drop, the compact Value and the multi-tag comment (`# 3.12, 3.13`) go to a later part; D439 stays strict | size: tree drop ≈ 150–250 lines across `occur.rs`, `uses.rs`, `mod.rs` readers (D565: a design change); compact Value ≈ 150; multi-tag ≈ 100 plus step-7 reading per position (`reads_record`, `recorded_tag`, `record_differs`) in the security-sensitive stale path; 1c is ≈ 360 already | build all in 1c (≈ 800 lines, > 3 lanes, two review surfaces) |
| D500 | `<local>` in 1c: L2's first branch only (`no local copy`), proven by a property; the failure texts (`local copy <dir> has no <ref>` …) come with local reads in V1e-2 | no local source is read in this version (D511), so no candidate can fail | an unused `LocalMiss` enum now (dead variants, untested) |

### §D Behaviour (README "Behaviour changes (V1e-1c)")

- `followed-definition-match` is live: a run-file use of a definition in a followed file is pinned at its use site
  (`…:$TAG@sha256:<d>  # <tag>`) when the destination is trusted; otherwise row 61 and no request. Row 45b stays when
  D is off.
- `unseen-include-match` is live: when the only failure is an unread external include and every variable the use reads
  matches, the use joins its group and, when every outcome is enabled, is pinned at its site from the files that were
  read; otherwise it keeps its `include … is not read (…)` row.
- Turning E off again leaves E's pins unchecked (VD5 skips first); remove them by hand.
- An aliased include `ref` gets its own row (X1). A cleared resolve-anyway group names the site that stopped it (N3).
  A token not written because another image on its line was refused says so (N2).
- Tab-retry re-parsing is charged against the pass's shared budget: a pipeline of many slow-to-parse followed files
  ends sooner with `could not be read (…)` rows.

### §E Scenario coverage

| Scenario/row | Check (task) | Planted violation → red | Seen |
|---|---|---|---|
| S59 (a), row 79 | `s59a_followed_definition_pinned_at_use_site` (T16) | D's tag dropped (context case `None` again) → row 45b | [ ] |
| S59 (b) | `guard_s59b_no_request` (T16) | `step4a` after `guard::check` → a registry request | [ ] |
| S60 main, row 80 | `s60_unseen_include_pinned_at_use_site` (T15) | `lend` when any name is enabled → `$REG/tool:$T2` pinned | [ ] |
| S60 `follow = false`, template | `s60_follow_false`, `s60_template` (T15) | `unseen_only` false for `FollowOff`/`NotFollowed` → not pinned | [ ] |
| S60 script-reader variant | `s60_script_reader_variant` (T19) | `settle` keeps every lent use; `Outcome::Unseen` omitted → pins | [ ] |
| S60 artifacts variant | `s60_artifacts_variant` (T20) | E pushed before the conflict → row text | [ ] |
| S60 tail (outline plant 2) | `s60_tail_variant` (T20), `lend_needs_every_name` (T9) | `names` = tail def → pinned | [ ] |
| S61 (c) | `s61c_followed_use_only` (T25) | `dissolvable` without its run-file check → a write | [ ] |
| S61 not-cases for E | `s61_e_never_joins` (T25), `as_seen_set_for_unread_external_only` (T5) | frozen check dropped → pinned | [ ] |
| `Failed.as_seen` only case E | `as_seen_only_case_e` (T6) | `tail_check` sets `as_seen` | [ ] |
| D438 after D486 | `stale` tests (T2) | `stale::failed` reads `as_seen` | [ ] |
| E opt-in | `e_off_changes_nothing` (T22), GOLD1 | `lend` ignores `enabled` | [ ] |
| E rerun (S62 shape) | `e_rerun_maintains_pin` (T21) | D492 reverted → rerun skips | [ ] |
| D upstream change | `d_upstream_change_repins` (T24) | `record_differs` → `false` | [ ] |
| D two uses, D vs C | `d_two_uses_pinned` (T23) | context case `C` for followed sites | [ ] |
| Rows/notes of restored uses | `restored_e_use_keeps_vd5_row`, `notes_keep_vd5_for_restored` (T12) | no `Err` filter | [ ] |
| N3 | `n3_cleared_group_row_names_site` (T13), `n3_row_names_site` (T27) | step-4 row kept | [ ] |
| spot N2 | `n2_follower_row_names_unit` (T14), `n2_follower_row` (T27) | followers copy the first's row | [ ] |
| X1 | `x1_aliased_ref_use_at_alias` (T7), `x1_aliased_ref_has_row` (T28) | dedup by anchor / `via` ignored | [ ] |
| Tab retries | `tree_within_failed_walk_charges_parsed_text` (T8), `tab_retries_share_the_budget` (T29) | charge `built` only | [ ] |
| `<local>` L2 | `local_reason_is_no_local_copy` (T30) | `not_allowed` drops `no local copy; ` | [ ] |
| Memo: E names | `lend_names_memo_bounded` (T9) | memo removed → steps > bound | [ ] |
| Budget: E on a bomb | `e_alias_bomb_bounded` (T22), `x1_alias_bomb_bounded` (T7) | lend in an exceeded model | [ ] |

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
unseen_only: p.broken.iter().all(|b| matches!(b.cause, Cause::Phase(_) | Cause::FollowOff | Cause::NotFollowed))
    && !p.broken.is_empty(),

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
impl Lent { pub(super) fn reasons(&self) -> BTreeMap<usize, Skip> }

pub(super) fn lend<T>(ctx: &Ctx, project: &mut Project<T>) -> Lent;
// ∀u: Err(f) ∧ f.as_seen = Some(c) ∧ project.exceeded = None ∧ ∀n ∈ names(c): anyway(E, n)
//     ⇒ value_u := Ok(c), Lent[u] := f

pub(super) fn names<T>(project: &Project<T>, c: &Composed) -> BTreeSet<String>;
// worklist over parts; Var{def, parts}: insert def name; descend only if def ∉ seen (memo); Computed{name}: insert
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
let unseen = g.uses.iter().find_map(|u| s.seen.unseen.get(u));               // D490, last
out.extend(unseen.filter(|_| name.is_some()).map(|skip| (Outcome::Unseen(skip.clone()), Some(E))));
```

**F.5 N3 texts** (`dissolve.rs`): `format!("resolved anyway needs every use at {label}:{line} to be resolved anyway")`;
`format!("resolved anyway needs {label}:{line} to hold no definition's value")`; `sites` returns
`(Vec<SiteDraft>, BTreeMap<usize, (Site, bool)>)` (group → first failed site, a definition there).

**F.6 N2 text** (`site_edit.rs`): `const UNIT: &str = "not written: another image on this line is refused";` row
`format!("{UNIT} ({})", why.text)`, class of `why`, status of the first refused.

**F.7 X1** (`value.rs`): `pub via: Option<Site>` — `None` unless reached through an alias; the outermost alias wins
(set once when `busy` becomes non-empty).

**F.8 Tab retries** (`yaml.rs` `parse`): `Err((err, marker, built)) => spent += built.max(marker.index())` (unless
`PATHS_TOO_LARGE`, as now), in `left`'s unit (T0 P6; if `left` counts paths, charge `marker.index() / AVG_PATH` with
the constant named in §O O4).

### §G Test data

**G.1 Fixtures.**
- `anyway-unseen/` (T15): `.gitlab-ci.yml` with `include: - project: teama/ci-lib  file: lib.yml` (unread: no local
  copy, `api-includes = false`), `variables: REG: registry.example.com/teama-docker-dev-local`, `TAG: "1.0"`,
  `T2: "2.0"`; `app: image: $REG/app:$TAG`; `tool: image: $REG/tool:$T2`; `.pin-toolkit.toml`
  `[pin.resolve-anyway] unseen-include-match = "REG|TAG"`; global `trusted-registries = ["registry.example.com/teama-docker-dev-local"]`;
  variants by `files_with`: `follow = false`, a `template:` include.
- `anyway-followed-d/` (T16): `anyway-followed/` with `followed-definition-match = "TAG"` instead of
  `outside-run-match`; variants without `trusted-registries` (S59 b) and with `TAG: "never-sent-tag"` (T26).
- Lane prefixes `anyway_e-*`, `anyway_d-*`, `anyway_residuals-*`.

**G.1b Marker rule.** Every followed file in a new fixture carries `UNUSED: "glpat-secret::never-sent"`;
`assert_no_marker` on every sink of every run: ≥ 2 calls in `anyway_de.rs`, ≥ 4 in `anyway_d.rs`, ≥ 2 in
`anyway_e.rs`, ≥ 1 in `anyway_residuals.rs`.

**G.2 Security checklist.**

| Invariant | Check | Plant | Seen |
|---|---|---|---|
| S1 the leak guard runs on D/E site groups before any lookup | `guard_s59b_no_request` (T16) | step4a after the guard | [ ] |
| S2 a lent use of a definition group is looked up only via a dissolved site group | `guard_settle_no_rep_for_case_e_definition_group` (T11) | remove settle's `rep = None` | [ ] |
| S3 no write outside the run file; the followed file byte-identical | T16 a, T23 | route writes at the definition | [ ] |
| S4 suffix names ⊆ names read; no followed value in rows/notes/JSON/`--debug` | T26 | names = every def of the file | [ ] |
| S5 D/E off changes nothing | GOLD1, `e_off_changes_nothing` (T22) | `lend` ignores `enabled` | [ ] |
| S6 frozen, matrix, `rules:variables`, run-time never join | T5, T25 | frozen check dropped | [ ] |
| S7 bounded walks (names memo, alias bombs) | T7, T9, T22 | memo removed | [ ] |
| S8 X1 row text constant | T28 | the anchored value in the row | [ ] |
| S9 tab retries bounded per pass | T8, T29 | charge `built` | [ ] |
| S10 `as_seen` only for case E | T6 | `tail_check` sets it | [ ] |
| S11 E off again: VD5 row, no request | T21 | lend ignores `enabled` | [ ] |
| S12 every restored use has exactly one row (no duplicate at a definition-less group site) | T12 | drop the no-row rule | [ ] |

**G.3 Lane controls.** Each lane ends with TC ''/TG ''/TT '' for its crates and OPT0; test-only lanes change no
`src/` (`git diff --quiet <fork> -- 'crates/*/src'`).

### §H Type checking and testing strategy

- rustc + clippy `-D warnings`: T1 makes every `Failed {` literal fail to compile until `refused` is added; T3's
  `Outcome::Unseen` makes every exhaustive `match` fail until handled (the type checker lists the consumers).
- Unit (pin-core, fake model): lend, names, settle, check_cases, rows/notes, N3, N2, tab retries — fast, exact.
- Unit/integration (pin-gitlab-ci): `unseen_only`, `finish_seen`, X1, the `as_seen` property over fixtures.
- End to end (pin-toolkit): S59, S60 (all variants), S61 (c), reruns, guard, markers, residuals; wiremock only.
- Snapshot: none new required; existing goldens fixed by GOLD1.
- Property: `as_seen_only_case_e`, `e_off_changes_nothing`, `local_reason_is_no_local_copy`, settle's F.3 properties.
- Performance: `pass_peak_memory_follow_heavy` stays green (T7); wall time is §J.

### §J Coverage gap (human runs)

- Wall time of T46i's hostile shape (150 files, release, `--api-includes`) after D498: expected ≪ 150 s (P5 before,
  same probe after; record in `$RD/acceptance-1.md`).
- A real GitLab project with an unread include and E on, against a real registry (live, `PIN_CI_LIVE=1`): the pin
  runs on a Runner (`os.Expand` ends the name at `@`, R6-2).
- README wording of the E trust note (owner reads it).

### §K Risks

- R1 Lent uses reach a step that assumes `Ok` means "no failure" (`stale::context_rows`, `per_file`, `foreign`):
  settle runs before them, so only kept uses (site group, ordinary group) are `Ok` there — by design they are pinned.
  T11's properties and T21 (rerun) cover it.
- R2 Ordinary use-site groups (D492) with a lent use resolve via the normal path: the guard covers them (rep), but
  their row suffix depends on T11's tagging; T21 asserts the rerun row.
- R3 T5's `finish_seen` must keep `defs` as `finish` does (notes `read`, rule 2b reach use `f.defs`); T5 compares.
- R4 `Scalar.via` grows every scalar (D565's memory bound): T7 runs `pass_peak_memory_follow_heavy`; if red, store
  `via` only for aliased scalars (a side table in the builder).
- R5 D498's charge may turn a legitimate slow file into `could not be read`: the cap is the shared budget, same as
  key paths (D571); README says so.
- R6 Rebase on `mg`: if M-G moves, T0 re-verifies §A.2.
- R7 The S60 planted claim in V's list (tail-only → `$REG/tool:$T2` pinned) cannot be red with `REG|TAG`; §O O2's
  variant is the real check; T33 corrects the spec list.

### §L Open for main (recommended defaults)

- L1 Performance carry-overs: build only the tab-retry charge (D498, ≈ 15 lines) in 1c; the yaml-tree drop and the
  compact Value (≈ 300 lines, a model-API change across `occur.rs`, `uses.rs`, `pipeline/mod.rs`; D565 "design
  change") go to a later part "V1e-1d performance". **Recommended: yes.**
- L2 Several images with different tags on one line (`# 3.12, 3.13`): a later part (V1e-1d), D439 strict until then;
  ≈ 100 lines plus per-position reading in step 7 (`reads_record`, `recorded_tag`, `record_differs`), a
  security-sensitive path that deserves its own review. **Recommended: later part.**
- L3 `<local>` (L2): property only now, failure texts with local reads in V1e-2 (D500). **Recommended: yes.**
- L4 V1e-1b's N1 widening (a global `sources` entry host bound via global `[hosts]`; amends VD44/D40; owner decision)
  is not in 1c's brief. **Recommended: out of 1c; owner decides with V1e-2.**
- L5 Overflow decision numbers for review fixes: D610–D619. **Recommended: yes** (D486–D500 are all used by §C).

### §M Suggested batches

| Batch | Tasks | Agent |
|---|---|---|
| 0 | T0–T3 | Opus implementer (serial) |
| P ∥ C | T4–T8 ∥ T9–T14 | two Opus implementers |
| S | T15–T16 | Sonnet high (test-only) |
| Reviews | T17 ∥ T18 | review card ∥ Opus |
| A1 ∥ A2, then A3 | T19–T22 ∥ T23–T26, T27–T30 | Sonnet high (test-only) |
| Close | T31–T34 | Opus (T31, T34), Sonnet (T32, T33) |

### §N Interactions

- M-G (D514–D543, D590–D609): no shared file; group-config tests stay green (GATE at joins).
- V1e-2 (local reads): D500's property becomes L2's second branch; `follow.rs` texts unchanged here.
- The later V1e-1d part (L1, L2): D498 is its precedent for budget accounting; D439's refusal text stays.

### §O Decisions taken alone (planner, not asked; main may overrule by number)

- O1 No toolkit source change: D and E keys exist (D410); the policy already answers `anyway(case, name)`.
- O2 S60's tail plant needs the variant `$T2/lib:$TAG` with `unseen-include-match = "TAG"` (R7).
- O3 `anyway-followed/` stays unchanged (row 45b's test); case D gets `anyway-followed-d/`.
- O4 T0 P6 decides D498's unit; a path-count budget charges bytes / a named constant (no new budget).
- O5 The E rerun row carries the suffix (`ok (resolved anyway: unseen-include; …)`): the row is read only because E is
  on; T32 documents it.
