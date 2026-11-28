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
- Part B: branch `v1d2b` in `/home/pallon/projects/pin-ci-images/.worktrees/v1d2b`, from `v1d2` at Part A's last commit `B2 = e76b3ff` (V1d2a.T28's README test, after the T29 close-out and the T30 fixes; recorded by V1d2b.T0 on 2026-11-28). The owner's merge of `v1d2` is pending; if it is squashed into `main`, `B2` becomes that `main` commit and `v1d2b` is re-created from it (§L L8): the orchestrator re-runs §A.3's grep list there before T1a.
- Review files: `/home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-27-v1d2/` (not committed); Part A files end in `-2a.md`, Part B files in `-2b.md`.

Invariants (both parts):
- Environment for every cargo command: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=<T>`. `<T>` is **private per worktree**: `/home/pallon/projects/pin-ci-images/.worktrees/.target-v1d2` (serial work on `v1d2`), `.worktrees/.target-v1d2-<lane>` (Part A lane `<lane>`), `.worktrees/.target-v1d2b` and `.worktrees/.target-v1d2b-<lane>` (Part B). A target directory shared across worktrees is UNSAFE (V1d-1 §L.1a L4 revised: stale artefacts of another tree passed a gate). The orchestrator deletes a lane's target directory after its join. Nix: `export XDG_CACHE_HOME=/home/pallon/projects/pin-ci-images/.tmp/nixcache`.
- Base commits, named, never a `merge-base` (D343): Part A `B=b0084fd`; Part B `B2=e76b3ff` (`v1d2` head after V1d2a.T30's fixes and the T28/T29 close-out; written by V1d2b.T0). If `main` moves, the orchestrator decides; no rebase is planned. Gates run after `git add -N crates docs`, so new files appear in `git diff`.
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
- Lanes: Lane 0 of each part runs serially first. A **Fork** opens ≤ 6 lane worktrees (`.worktrees/v1d2-<lane>` / `.worktrees/v1d2b-<lane>`, branches of the same names) from the part's branch; each lane owns its files exclusively (§B.3) and ends with its full gate. A **Join** merges the lanes, runs GATE and DRIFT, removes the lane worktrees, branches and target directories. Lane sizes respect the request cap: ≤ 7 tasks per lane and ≤ 6 tasks per implementer (V1d-1 lesson: the 150-request cap hits after about 6 tasks); a lane of 7 runs as two implementer legs, serial in its worktree (Part A: G = G1 T2a–T3b, G2 T3c–T5; I = I1 T8–T10b, I2 T10c–T12).
- RED first: every task writes its tests first and sees them fail against a `todo!()`-free stub (a stub returns a wrong but typed value), then implements. Guard tests (green at RED) are named as such. The commit body carries `red seen: <test>: <failure>` and, for every planted violation, `planted: <what> -> red seen`. A refactor task carries before/after evidence instead.
- Existing tests are preserved. A task that changes one names it and the reason (spec row or decision); any other change to an existing expectation means: stop and report to the orchestrator.
- Tests write only under `$CARGO_MANIFEST_DIR/.tmp/`; nothing writes to `/tmp`.
- Layering: pin-core gains generic vocabulary only (the pass, `RepoReader`, `plan_image`); GitLab words stay in pin-gitlab-ci; pin-toolkit's `FsFiles` and `ignore_files` know no plugin.
- Build-up allowance (D337): an item unused outside tests until a later task carries `#[cfg_attr(not(test), allow(dead_code))] // build-up: <task or part>` (`V1d2a.Tn`, `V1d2b.Tn`, `V1d-2b`, `V1d-3`). V1d2a.T27 checks no `build-up: V1d2a.` marker is left; V1d2b.T36 checks no `build-up: V1d2b.` and no `build-up: V1d-2b` marker is left (`V1d-3` markers stay, listed).
- Size: ≤ 50 production lines per task (tests not counted), measured after rustfmt; a task measured over 50 is split (letter suffix) before its commit.
- Hostile input (V1d-1 lesson): every new walk over alias-shared trees, variable graphs, uses, occurrences or directories is memoised or bounded and has a budget test: in pin-gitlab-ci it ticks `steps::tick()` (`#[cfg(test)] pub(crate)`, `pipeline/value.rs:175`, module l.148 at `B2`; budget tests are src unit tests); the pin-core pass has its own `#[cfg(test)] mod steps` in `run/pass.rs` (V1d2b.T1) with the same `tick`/`budget` API. Every bound is named in §K R3.
- D78: every value written into a file comes from a validated source: digests from the registry (`decide_image`), commit SHAs from the GitLab API (`policy::decide`). No text from a CI file is ever written except bytes copied from the same scalar.
- Guards: a test green at RED is named `guard` in its task; acceptance and adversarial tests (V1d2b.T22–T34) expect no RED of their own: their planted violation is the red.

### Plan review fixes (T0)

| Id | Where in this plan | Change |
|---|---|---|
| H1–H3, M1–M9, L1–L8, N1 | every task and note named in §L.2 | applied 2026-11-27 (plan review `…/2026-11-27-v1d2/plan-review.md`, approve-with-fixes; orchestrator decisions on H1–H3, M3, M4); one line per finding in §L.2 |

### Part A carry-overs into Part B (V1d2b.T0, 2026-11-28)

Sources: §L.1a, §L.1b, the T22/T26/T30 tables below, §J, `docs/plans/v1d-outline.md` §8, main spec §14.1 "V1d-2a close-out", `…/2026-11-27-v1d2/orchestrator-notes.md`. Code at `B2 = e76b3ff` (§A.3).

| Id (source) | Carry | Part B home |
|---|---|---|
| T22 H1 | binary twins for X2: shapes A, B, J2 through a conditional include (B.T24c is full at 6) | new B.T24d; the model tests in B.T21's gate |
| T22 H2 | `!reference` in an aliased anchor (G3); nested aliases of a use site | B.T21 gate; binary twins in new B.T23c |
| T22 M1 | the pass passes the recorded tag; `Plan.comment` is written in place of it with the per-file rule (`policy.rs` `written` l.308; `trailing_comment` would refuse every update of a recorded tag) | B.T6, B.T8; B.T21 gate; binary B.T23c |
| T22 M1 divergence | a flow include `{project: p, ref: <sha>}  # v1`: the comment follows `}` and is not read as the recorded tag (conservative: `ok`, no request, no edit) | B.T6 guard `flow_include_comment_is_not_the_recorded_tag`; §J; B.T37 |
| T22 L4, Lane I residual 3 | `FsFiles::not_read()` reported, deduped with the walk's warning (D405) | new B.T32b (moved out of B.T21) |
| T26 H1 | `!reference` bindings in conditional files (F1 two files, F2 outer, probe forms) | B.T21 gate; binary twins in new B.T24e |
| T26 H2, F5, T30 M2 | a cut scan sets `exceeded`; `Project.exceeded: Option<Exceeded>` (`Budget` \| `ScanCut`, `origin.rs:160`); every user text for it names the cause | `exceeded_reason` (B.T1a, §F.10, one source); first model B.T5b; post-check model B.T10; binary B.T24e (scan cut, release) and B.T26 (budget); B.T21 gate |
| T26 M1 | occurrences metered | B.T21 gate (`hostile_shapes_cost_at_most_55_bytes_per_unit`, `occurrences_spend_units`, `two_models_fit_the_target_at_default`) |
| T26 L2 | the recorded tag is read at the version part's site, not at the use | B.T6 (`recorded_tag_read_at_sha_site`; `Site::recorded_tag` in `origin.rs`), B.T8 (comment at that site); binary B.T23c |
| T26 N2 | `dir_readable` canonicalise-then-open TOCTOU, accepted | §J (unchanged), B.T35 |
| T26 N3 | `server()` computes `CI_SERVER_*` from an explicit primary that differs from the origin's host | kept (planner decision, §L.1c Q3); B.T37 documents the gitlab.com half; B.T35 |
| T26 N4 | memory past the cap grows with the run files' bytes | B.T34 `pass_peak_memory_dense_services_file` |
| T26 N5 | a repository-chosen lenient `strict-resolution` is silent | new serial B.T21b (one warning; text §L.1c Q2), asserted in B.T32a |
| T26 F4 | H1 over-blocks unconditional readers of a referenced template (fail-safe) | accepted; no Part B change; B.T35 notes it |
| T30 M1 | one 2 MiB file fits (reserve 9 units per byte) | B.T21 gate (`extends_heavy_2mb_single_file_fits`); B.T37 |
| T30 M2 | the step cap follows the units | B.T21 gate (`step_cap_follows_the_units`, `exceeded_names_its_budget`, `project_units_raise_lifts_flat`, `shapes_reach_the_unit_cap`) |
| T30 L3 | B.T21's gate covers the Part A route closures | B.T21 `GATE21`: every Part A fix test, plus the A.T2c, T3d, T3f, T4b route tests |
| T30 residuals (1)–(3) | the 2 MiB file of 2-byte flow items keeps 560 MB for one model; RSS not re-measured; `step_cap()` margin 6 % (`ScanCut`) | B.T34 (that file ≤ 600 MB heap; RSS ≤ 700 MB on every row; heap ≤ 500 MB otherwise); (3) is named by B.T5b's text |
| §L.1a L2 | heap ≤ 500 MB and RSS ≤ 700 MB for the whole pass | B.T34 |
| X lane rule (main, 2026-11-28) | a binary test for every wrong-digest route found in V1d-1 and V1d-2a | new B.T23c, B.T24d, B.T24e; B.T25 `adv_r6_unsafe_gitignore_glob`; §E |
| §14.1 markers | `build-up: V1d-2b` (`project_env.rs:6`), `build-up: V1d-2` (`project_files.rs:5`; `files.rs:198, 204, 222`) | B.T21 removes them; B.T36's grep now catches `V1d-2` |
| §14.1 stale lines | head `d2c6f62` (is `e76b3ff`); "Open for the owner: `readme_behaviour_v1d_mentions_ignore_warning` is not in `readme_keys.rs`" (it is, since `e76b3ff`) | B.T38 corrects them (SPEC0 forbids it earlier) |
| orchestrator notes: T22 residual "a `MAX_OCC_STEPS` cut skips H1 (b)" | closed by T26 H2 (`occ_cut_fails_every_use`) | B.T21 gate |

Scope beyond file:line (the T0 rule → the orchestrator asks for a delta plan review before T1a, §L.1c Q5): new tasks B.T5b, B.T21b, B.T23c, B.T24d, B.T24e, B.T32a/b; changed scope in B.T1a, T6, T8, T10, T20, T21, T25, T26, T34, T35, T36, T37, T38. Lane sizes after the carry: P 5, T 6, W 4, F 4, X1 5, X2 6, A 3, S 4, D 2 (≤ 6 each); files stay disjoint (§B.3).

### Checkpoint review resolution (T22)

Review `…/2026-11-27-v1d2/checkpoint-review-2a.md` (fixes-first, HEAD `b1a8108`). Commits `V1d2a.T22 fix: <id>`. No snapshot changed. WIRE0 holds: nothing new is called in the run, except the non-blocking open (L2) and the `.git` link trust check (L3) on the walk/origin paths.

| Id | Finding | Resolution | Commit | Tests (RED → green) |
|---|---|---|---|---|
| H1 (a) | a use-site tail reads a definition in a conditionally included file (shapes A, P5-suffix, B, F, K) → an open group, wrong digest | `occur.rs` `Unmatched::defined_in` and `conditional_read`: the use fails through the `also` map (`Scan::take_failed` → `evaluate_within`) with `$NAME is defined in a conditionally included file (<rel>)`, unless the use's tail lies in that file; `Failed.defs = c.defs()`, so rule 2b blocks the definition groups | 58c4f14 | `conditional_read_at_use_tail_blocks` (`H1_SHAPES`), guard `conditional_file_own_tail_resolves`; `nested_conditional_override_blocks` and `tests/project_model.rs` `conditional_override_reader_blocks` gained a second reader, because the reading use now fails itself |
| H1 (b) | the same through a binding that `Unmatched` treats as conditional: an added `extends:` (J2, J3) or an added `inherit:` (I) | `Unmatched::job`: `via(name)` / `inherit_rel` → `conditional_read` with `$NAME is not overridden when <rel> does not match`, recorded per (job, name) even with no outer definition (J3) | bf8946b | the same test, shapes J2, J3 and I (planted: drop (b) → J2 and J3 red) |
| H2 | PI through an anchored node: `!reference` (G3) and nested aliases (plain, `<<`, matrix) were seen only at the anchor's own path | `occur.rs` `Deep` (`visit` that follows `Tree::Alias` into `anchor_nodes`, memoised per `(anchor, open(path))`, `steps::tick` per walk entered), used by `alias_reads` (aliases sorted by offset) and `reference_reads` | 5a5be93, bf6cf25 | `reference_in_aliased_anchor_blocks`, `nested_alias_of_use_site_blocks` (3 twins), guard `nested_alias_at_use_position_marks_nothing`, budget `nested_alias_scan_budget` (planted: memo off → red); `recorded_reads_budget` raised from 14× to 16× (measured 1 520 400 steps; the `!reference` scan enters each alias once per build) |
| M1 | a commit-pinned component or include → `ok` with no request: M4b-2, M4b-3 and `--update` lost | `Plugin::resolve_use(…, d, recorded: Option<&str>)` (pin-core default + gitlab-ci; pin-helm does not implement it); `policy.rs` `use_current` builds `Current` as `current()` does (shared `usable_comment`); `component_plan(ctx, parts, d, recorded)`, `include_plan(ctx, (host, project, reference), d, recorded)`; `ref_outcome` mirrors `written`: a re-pin with a recorded tag has `comment: None`, an update gives the new tag; `Plan.comment` doc: written in place of the recorded tag | 759c5af | `tests/resolve_use.rs` parity with the per-file path (status, reason, notice, commit, comment edit, request count): `component_commit_with_recorded_tag_matches_per_file` and `include_commit_with_recorded_tag_matches_per_file` (matching tag → `ok` after 1 request; branch now elsewhere → re-pinned; exact tag moved → blocked), `component_commit_update_bumps` |
| L1 | the D210 nested-project guard ignored `[plugins.<id>] strict-resolution` | `config/mod.rs` `strict_weaker`: weaker by the global key or by any plugin's `strict_resolution_of` (one `GuardCheck`, named `strict-resolution`: the plugin key has no env/CLI, `guard_checks_cover_the_guard_keys`) | 486638e | `nested_plugin_strict_weaker_named` |
| L2 | `git.rs` `read_capped` could block on a FIFO swapped in after the check | `open_git_file`: `O_RDONLY\|O_NONBLOCK\|O_CLOEXEC` (rustix), then the `fstat` regular-file and cap checks. Links are still followed, as git does in `$GIT_DIR`; the T38 assertion is unchanged and there is no `O_NOFOLLOW` (orchestrator). **Dependency:** pin-core gains a unix-only `rustix` (`fs`); `Cargo.lock` gains one line (`"rustix"` in pin-core's list), with no new crate, version or feature. This is the same decision as V1d-1 L5: no hard-coded per-target flags | 4a5e377 | `git_file_open_does_not_block_on_fifo` (RED: a 5 s timeout with `File::open`) |
| L3 | a `.git` symlink to a directory skipped the D182 owner check | `ignore_files.rs` `dir_readable`: a `.git` link is read only when its canonical target is `trusted`, else `ignore file not read (gitdir not trusted)`; a real `.git` directory is unchanged (plan decision 1) | 5b2c436 | `linked_dot_git_dir_needs_trust` |
| L4 | `FsFiles::not_read()` is filled but read nowhere | deferred to Part B: B.T0 carries it, and B.T32 checks it at the binary (one warning, D405) | — | — |

Part B carry (B.T0 adds these to its "Plan review fixes" table):
- **H1:** binary twins for X2 (shapes A, B and J2 through a conditional include). B.T24c is full at 6 tests, so B.T0 adds them as a new X2 task.
- **M1:**
  - B.T6 passes `uses[rep].recorded_tag(<text of uses[rep].at.file>)`, and the driver writes `Plan.comment` in place of the recorded tag.
  - Known divergence: `Use::recorded_tag` (D355) needs the comment right after the token. A flow include `{ project: p, ref: <sha> }  # v1` therefore gets no recorded tag and stays `ok` with no request. The per-file path reads that comment. The outcome is conservative: no edit.
- **L4:** the run reports `FsFiles::not_read()` (deduped with the walk's warning, D405); B.T32 asserts it.

### Security review resolution (T26)

Review `…/2026-11-27-v1d2/security-review-2a.md` (fixes-first, HEAD `c9dd2e1`, 2H/2M/2L/5N). Commits `V1d2a.T26 fix: <ids>`. No snapshot changed; the oracle tests stay green (normal trees list exactly as before). The T22 carry "H1 residual" (a cut scan) is closed by H2.

| Id | Finding | Resolution | Commit | Tests (RED → green) |
|---|---|---|---|---|
| H1 | a `!reference` that a conditionally included file adds binds unconditional definitions: the use stays `Ok` | `occur.rs` `reference_bindings(cfg, models, conditional)`: every `!reference` tag in a conditional file maps to that file, or to none when several conditional files reach the site (no tail exemption then, F1; one walk per file, metered: one unit per node) (conservative: every tag, target scalars walked under `[variables]`); `Unmatched::outer` passes a `!reference` binding when the read definition is bound (F2); `Built.bound`, `Unmatched.bound` + `bound_by`; `defined_in` blocks with `$NAME is not overridden when <rel> does not match`; `Unmatched::job` takes the outer occurrence's file from `rel.or_else(bound_by)` | 1d7c2cd, f4b99a6 | `conditional_reference_binding_two_files` (F1, both include orders; RED: `Ok("reg.example.com/app:2.0-x")`, open group `a.yml:2`), `conditional_reference_binding_blocks_outer` (F2: P2, P2b, template; RED: global group open for P2b and the template; the P2 row plants the `bound_by` line in `Unmatched::job`), `conditional_reference_binding_blocks` (the six probe forms P2, P2b, P2c, P2e, P2g, P2h; RED: all `Ok`, groups open); guards `conditional_reference_binding_guards` (P2i unconditional stays `Ok`, the use's own tail in the conditional file stays `Ok`, P8 keeps its reason) |
| H2 | a scan cut by `MAX_OCC_STEPS` leaves the uses open; `Project` has no signal | `evaluate_within`: `out.over = budget::over() \|\| scan.cut()`, so `exceeded` is set and every use fails (Part B's post-check sees it); test seam `#[cfg(test)] occur::set_cap` | a78c276 | `occ_cut_fails_every_use` (J2 shape with 1700 filler jobs, cap 1; RED: the use `Ok`, not exceeded) |
| M1 | occurrences unmetered (`occ_units() = 0`, ≈ 250 B each) | `budget.rs` `occ_units(b) = 14 + 2 · (1 + b/16)` for a `what` of `b` bytes (16 units for `script`; F3: per byte, not per 64); `budget_memory.rs` shapes `occdense` and `occlong` (63-byte job key); default 19.5 M unchanged; D387 numbers updated | 572803d, d1c90b6 | `hostile_shapes_cost_at_most_55_bytes_per_unit` gains `occdense` (RED: 85.3 B/unit at 400 k → 20.0); `two_models_fit_the_target_at_default` gains `occlong` (F3 RED: 567.3 MB two-model heap at the default → 464.9 MB) |
| M2 | `IgnoreSet` keeps every directory's matcher for the whole walk (regression from `$B`) | `ignore_files.rs` `evict(path)` at the start of `ignored()`: keeps the matchers of directories outside the root and of `path`'s ancestor chain (the walks are sequential and depth-first: `walk.rs:155`, `FsFiles::list`); a revisit recomputes | 92ceebe | `ignore_memo_bounded_by_depth` (50 sibling directories each with a `.gitignore`: 50 matchers alive at RED, ≤ 4 after) |
| L1 | a committed `.jj` moves the follow boundary; invalid lines of followed files echoed | follow boundary = nearest ancestor holding `.git`, else the nearest repository level (a jj-only repository); `.jj` stays a repository level for `require_git` and precedence; files read with `follow` (outside the repository) report no invalid lines. Deviation (F6): a jj-only repository inside a git work tree now takes the outer `.git` as its boundary, so an in-tree link between them is refused (before: followed); §J | 92ceebe | `jj_marker_does_not_enable_follow` (RED: the in-repo link was followed and its line 2 echoed) |
| L2 | Part B: the recorded tag is read at the use, not at the scalar holding the SHA | Part B carry (below); B.T6 amended | — | — |
| N1 | no `O_NOCTTY` on the bounded opens | `OFlags::NOCTTY` in `ignore_files::open`, `git::open_git_file`, `project_files.rs` | 4a983ed | none (needs a session leader with a tty) |
| N2 | `dir_readable` canonicalise-then-open TOCTOU | accepted, recorded in §J | — | — |
| N3–N5 | Lane E approximation, budget past the cap, repository-chosen lenient resolution | recorded in §L.1b (Part B carry) | — | — |
| F4 (fix review) | H1 over-blocks unconditional readers of a referenced template | accepted as a conservative over-block (fail-safe), §L.1b | — | — |
| F5 (fix review) | `exceeded` now also means the occurrence step cap, which no setting raises | doc comments of `Evaluated::over` and `Project::exceeded`; Part B carry (below) | d7d2325 | — |
| F6, nits (fix review) | jj under git moves the boundary; `dig` before the tag test; the DFS invariant of `evict` | F6 recorded (L1 row, §J); the tag is tested first (f4b99a6); a comment at both `WalkBuilder` sites (d7d2325) | — | — |

Fix review: `…/2026-11-27-v1d2/security-fix-review-2a.md` (approve-with-fixes, 2H/1M/3L; F1–F3 fixed with REDs, F4–F6 recorded).

Part B carry (T26; B.T0 adds these to its "Plan review fixes" table):
- **L2:** B.T6 reads the recorded tag at the edit site of the version part, or passes `None` when the use's site is not that edit site (`component: $C  # v2` with `C: "h/g/p/c@<sha>"  # v1`: the per-file path reads `# v1`). RED (B.T6): `recorded_tag_read_at_sha_site`.
- **N3, N4, N5:** as §L.1b.
- **F5:** resolved in Part A (T30 M2): the occurrence step cap follows the units (`step_cap()`: 2 M at the default, in proportion above it), and `Project.exceeded` is `Option<Exceeded>` (`Budget` or `ScanCut`). the Part B message for `exceeded` (rows, D397, D409) names the cause: `Budget` → "raise `limits.project-units`", `ScanCut` → the occurrence scan limit (it scales with the same setting).

### Final review resolution (T30)

Review `…/2026-11-27-v1d2/final-review-2a.md` (approve-with-fixes, no H) and the acceptance sweep's gap `…/acceptance-2a.md`. Commits `V1d2a.T30 fix: <ids>` on `v1d2-fix` (from `dc79b5f`). No snapshot changed; every fix is a test, a harness change, a doc line or a limit that no existing test reaches.

| Id | Finding | Resolution | Commit | Tests (RED → green) |
|---|---|---|---|---|
| M1 | a single `.gitlab-ci.yml` ≥ 1.95 MB is refused at the default (reserve 10 units per byte) | reserve 9 units per byte (`budget::file_units`): 2 MiB = 18.9 M of 19.5 M; the per-file limit is ≈ cap / 9 bytes and scales with the setting; D387 amended, B.T37, §5 and outline items 20/§5 say so. Decision 1 preferred a node cap: `161311b` built it (`pin_core::yaml::tree_within`) and the harness rejected it (two-model heap aliasbomb 866 MB, matrix 716, occscan 640, occdense 588, deepchain 580 at the default: the reserve had hidden the per-byte cost of single-file shapes), so `6b751d8` reverts it and lowers the reserve instead | 161311b, 6b751d8 | `extends_heavy_2mb_single_file_fits` (RED: refused at the default); release rows back at D387's (see D387) |
| M2 | raising `limits.project-units` above ≈ 20 M buys a realistic project ≈ 6 %: the fixed occurrence step cap binds | `occur::step_cap()` = 2 M at the default, proportional above (one step per 9.75 units). The orchestrator's `units / 8` was measured and refused: it lifts the cap 22 % at the default and `occdense` to 587.8 MB two-model heap (> 500). `Project.exceeded: Option<Exceeded>` (`Budget` \| `ScanCut`); F5 carry rewritten | 6b751d8 | `project_units_raise_lifts_flat` (release; RED: flat n=316 exceeded at 2 × default), `step_cap_follows_the_units`, `exceeded_names_its_budget`, `shapes_reach_the_unit_cap` (a scan cut is reported apart; `occscan`, `occdense` are the step-cap shapes) |
| L1 | D388, T17, §L L2 carry the bound 20 000 000 | amended to 100 000 000; §L L2 resolved | docs | `grep -n "20 000 000\|20_000_000" docs/plans/v1d2-pass.md`: the L2 history line only |
| L2 | README:306 and §D.1a: "changes no output" / "complete list" omit the strict-resolution warnings | README:306 and :1404, T28 text, Part A acceptance and §D.1a (6) say it changes no pin, row or exit code but the guard warning (stderr, JSON `warnings[]`, summary count) and the D177 nested-project warning already appear; behaviour unchanged | docs, tests | `no_strict_resolution_warns_only` (`config_layers.rs`: rows, exit code and file identical; one warning added) |
| L3 | B.T21's gate omits the Part A route closures | T22 H2, T22 M1, T26 H1, T26 H2 tests added to B.T21's gate list (and its `verify:`) | docs | — |
| N1 | `guard_weakened` names `flags.last()` | registry test | 95e902b | `guard_pairs_list_the_weakening_flag_last` |
| N2 | the `is_repo` memo is never evicted | `IgnoreSet::evict` drops it with the matchers | 95e902b | `ignore_memo_bounded_by_depth` (RED: 51 levels remembered for 50 sibling directories) |
| N3 | global `[plugins]` changes the error text of invalid `[plugins.*]` keys | §D.1a (7) | docs | — |
| N4 | `timing_at_cap` depends on machine load | skips with a message above half the cores of loadavg | 6b751d8 | — |
| T27 gap | acceptance sweep: planting `occ_units = 0` turned no test red | `occurrences_spend_units`: 600 reads must spend ≥ 14 units per recorded occurrence | d90051f | red under the plant (1202 units for 600 occurrences), green without |

Residuals recorded here for B.T34 and the owner: (1) one 2 MiB file of 2-byte flow items (the densest text) keeps 560 MB of heap for its one model before it exceeds the budget (≈ 520 MB under the old reserve): above the 500 MB target that D387 measures on the §G.4 shapes (four files there); `hostile_2mb_file_stays_bounded` pins ≤ 600 MB. (2) RSS (VmHWM) was not re-measured; the heap rows are D387's again, so D387's RSS figures stand. (3) `step_cap()`'s margin over `flat` (0.097 steps per unit) is 6 %: a shape denser in steps ends as `ScanCut` (fail-safe, now named).

# Part A — V1d-2a: foundations (branch `v1d2`)

## V1d-2a: decision 7, entry gates, budget units, settings, plugin plans (≈ 900 production lines, ≈ 2300 test lines; 38 tasks T0–T30 with the splits T1a/b, T2a/b, T3a–c, T10a–c, T23a/b). (branch: v1d2; depends: V1d-1)

Acceptance:
- Decision 7: an in-repo `.gitignore`/`.ignore`/`info/exclude` that is a symlink, FIFO/device, unreadable or larger than 1 MiB is not read, treated as absent, and the run prints `pin-toolkit: warning: <path>: ignore file not read (<reason>)`; no error, no exit 2, no directory skipped. `info/exclude` behind a `.git` *file* (worktree) is still read, through the owner-checked gitdir seam (D182; untrusted → warning `ignore file not read (gitdir not trusted)`); git's global excludes are read bounded, links followed (Home Manager). Precedence and git conditions follow the `ignore` crate at `$B` (per kind across levels). On trees without such files the walk lists exactly what it listed at `$B` (oracle property on the 26 trees of §G.2, at `IgnoreSet` V1d2a.T10a/b and at `walk()` V1d2a.T11). `FsFiles` follows the same rule (V1d2a.T12).
- Entry gates green (R-3 incl. the `extends` route, plan review H2): `conditional_added_binding_blocks_outer`, `conditional_added_template_binding_blocks`, `conditional_added_binding_outer_from_extends`, `conditional_added_job_key_blocks_default`, `conditional_added_job_key_blocks_extends`, `conditional_added_extends_blocks`, `conditional_added_inherit_blocks`; R-4 `alias_read_in_earlier_pipeline_blocks`; R-6 `fs_glob_reads_around_unsafe_gitignore` (guards `fs_glob_listing_cap_marks_incomplete`, `fs_glob_unreadable_dir_marks_incomplete`); the T45 PI residual `alias_of_use_site_blocks` and `reference_of_use_site_blocks`.
- Budget units are memory-honest: ≤ 55 B/unit on every §G.4 shape at the 400 000 cap, at the default and at 1.5 × the default; the default is chosen so that **two live models** (post-check, pre-scan re-evaluation) peak ≤ 500 MB; weights and default land in one green commit (V1d2a.T24, after the harness T23a and the charge-point refactor T23b); `[limits] project-units` reaches the model through `ProjectEnv.units`.
- Settings: `--variables`/`--no-variables` and `PIN_TOOLKIT_VARIABLES` (PT-C14), `strict-resolution` and `plugins.gitlab-ci.strict-resolution` (D349 → `Selection.strict` → `Inputs.no_match`), `limits.project-units`: in `config show`, the schemas and the README keys table; no pin, row or exit code changes (guard `no_variables_changes_no_literal_row`); only warnings name them (T30 L2, §D.1a (6)).
- `GitlabCi::resolve_use` plans images (`oci::plan_image`), components (computed host trusted as a literal one, N8) and includes; unwired until Part B (WIRE0).
- ZERO_A green at every lane end and join; GATE and NIX green at V1d2a.T27; security review (T26) without open high finding; final review (T30, Opus) approves.

### Lane 0 — plan review and scaffold (serial, first, on `v1d2`)

- [x] V1d2a.T0: PLAN REVIEW (review card, Opus read-only: `model: "anthropic/claude-opus-5-5"`). A fresh reviewer reads this whole file (Parts A and B) and `docs/plans/v1d-outline.md` against V §5.3–§5.7, §6.8, §7–§10, §16 C3b, main spec §14.1 "V1d-1 close-out", D283–D379 and the V1d-1 reviews. It checks:
  - every outline §2 item, §5 row and §7 note has one home (task or §D.3), nothing is dropped, and the split leaves Part A mergeable alone (ZERO_A by construction);
  - every scenario and row assigned to V1d-2 maps to one §E check with a planted violation;
  - the adversarial lane (V1d2b.T22–T26) has a test per high finding of V1d-1 (W1–W5, T45 H-1, H-2, R-1, R-2) and per route class (aliases, `!reference`, `extends`, conditional includes, matrix, forwarding);
  - lane disjointness (§B.3), dependency order, ≤ 50 production lines per task, ≤ 6 tasks per lane;
  - every walk in §K R3 has a bound and a budget test; every written value has a validated source (D78);
  - decisions D380–D409 against the spec (deviations named) and §L.
  Output `/home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-27-v1d2/plan-review.md`. Findings become amendments ("Plan review fixes (T0)" table) before T1.
  files: none · forbidden: any repository file · verify: — · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-27-v1d2/plan-review.md` · depends: —

- [x] V1d2a.T1a: Scaffold and cross-lane fields (D380, D388, D389, D391; §F.1). New modules with only their `//!` doc and an inner build-up marker: `mod ignore_files;` (pin-toolkit `lib.rs`, portable, marker `V1d2a.T11`) and `mod project_env;` (pin-toolkit `lib.rs`, marker `V1d-2b`). Cross-lane fields in pin-core `plugin.rs`: `Selection.strict: bool` (`From<KindSet>` sets `true`; doc of §F.1); `ProjectEnv.units: Option<usize>`; `Plugin::resolve_use` gains `d: &Decision` (D389; default body unchanged). Every struct literal gains the field: `enable.rs` `selection()` gets `strict: true` (V1d2a.T16 replaces it); full `ProjectEnv {` literals (the implementer lists them with `grep -rnE 'ProjectEnv \{|Selection \{' crates`) get `units: None`. No behaviour change.
  Evidence (refactor): `TC plugin`, `TG project`, `TT enable` counts before = after; ZERO_A green.
  files: crates/pin-core/src/plugin.rs, crates/pin-toolkit/src/{lib.rs, ignore_files.rs, project_env.rs, enable.rs}, the literal sites the grep lists (tests included) · verify: V_CORE && V_GL && V_HELM && TT enable && DRIFT && ZERO_A · check: `grep -q '^mod ignore_files;' crates/pin-toolkit/src/lib.rs && grep -q '^mod project_env;' crates/pin-toolkit/src/lib.rs && grep -q 'pub strict: bool,' crates/pin-core/src/plugin.rs && grep -q 'pub units: Option<usize>,' crates/pin-core/src/plugin.rs && grep -q 'd: &Decision' crates/pin-core/src/plugin.rs` · depends: T0

- [x] V1d2a.T1b: Decision-7 trust seams (refactor + one helper; D381, D182; plan review H1; §F.5). pin-core `git.rs`: extract the `.git`-*file* branch of `config_path` (l.~135–175) into `pub fn linked_git_dirs(root: &Path, trusted: impl Fn(&Path) -> bool) -> Result<Option<Linked>, Refused>` with `pub struct Linked { pub gitdir: PathBuf, pub common: Option<PathBuf> }` (`common` = the gitdir's `commondir` resolved against the gitdir, `None` without one); every directory accepted by `trusted` before its files are read, exactly as today; `config_path` = `.git` directory branch unchanged, else `linked_git_dirs(..)?.map(|l| l.common.unwrap_or(l.gitdir).join("config"))`. pin-toolkit `config/mod.rs`: `pub(crate) fn git_dir_trusted(dir: &Path) -> bool { entry_owner(dir).trusted() }` (the owner check of `git_trusted` without the `Process` seam; walk.rs has no `Process`); `git_trusted(p, dir)` (l.1252) becomes `p.owner_check.map_or_else(|| git_dir_trusted(dir), |seam| seam(dir).trusted())` (same result; the helper is used at once, no build-up marker). Here, not in Lane I, because `config/mod.rs` is Lane K's file.
  Evidence (refactor): `TC git` and `TT config` counts and results before = after; the git.rs trust tests (`read_until_refused`, untrusted gitdir, l.~450–600) unchanged and green; ZERO_A green. Size ≈ 15 (moved lines not counted twice).
  files: crates/pin-core/src/git.rs, crates/pin-toolkit/src/config/mod.rs · verify: TC git && TT config && ZERO_A · check: `grep -q 'pub fn linked_git_dirs' crates/pin-core/src/git.rs && grep -q 'pub(crate) fn git_dir_trusted' crates/pin-toolkit/src/config/mod.rs` · depends: T1a

**Fork A1** (orchestrator): GATE and DRIFT on `v1d2`, then five lane worktrees from `v1d2`: `.worktrees/v1d2-g` (Lane G), `-c` (C), `-i` (I), `-k` (K), `-r` (R). Lane G runs as two implementer legs in its worktree (G1: T2a–T3b, then G2: T3c–T5; request cap). §M lists the batches.

### Lane G — entry gates in the model (`.worktrees/v1d2-g`; ∥ C, I, K, R; legs G1 T2a–T3b, G2 T3c–T5)

All tests of this lane are pipeline unit tests (`crates/pin-gitlab-ci/src/pipeline/mod.rs` tests, or `project.rs` tests where named) built on `MemFiles` and `GitlabCi::project` + `share` as in V1d-1's `project_model.rs`; shapes in §G.1. The model expectation is the share outcome of the definition's group (the pass in Part B turns it into a row).

- [x] V1d2a.T2a: R-3a: a conditional include that ADDS a `variables:` key to a job (D383; review-t45 R-3; §F.2). `merge.rs` `overridden` (l.218) walks only common keys; it also records each key a conditional include's job map adds under `variables:` (`Shadowed.added: Vec<Added { job, key: AddedKey::Variable(name), rel }>`). At close, for each `Added`, the **outer definition** — the job scope's definition without the addition (§F.2 `outer_def`: the job's `extends` chain nearest first, then global `variables:`; this task implements the global step, T2b the chain) — gains an `Occurrence { at: <each use in that job reading name>, what: "not overridden when <rel> does not match" }`.
  RED (pipeline unit):
  - `conditional_added_binding_blocks_outer` (P5 shape, §G.1): the group of `.gitlab-ci.yml`'s `TAG` is not resolvable: `share::check` yields `AlsoUsed` with what `not overridden when over.yml does not match`; no `Ok` group holds `TAG`.
  - guard `unconditional_added_binding_overrides`: the same shape with `over.yml` included without `rules:` → `job` reads `over.yml`'s `TAG` only; the global `TAG` group has only `other`'s use (V1d-1 behaviour unchanged).
  - `added_bindings_budget` (steps::budget): 2000 jobs × 50 added keys → ticks ≤ 4 × (jobs × keys + uses).
  Stub: `added` always empty. Planted: drop the occurrence push → `conditional_added_binding_blocks_outer` red. Size ≈ 40.
  files: crates/pin-gitlab-ci/src/pipeline/{merge.rs, occur.rs, mod.rs} · verify: TG conditional_added && TG added_bindings_budget && TG pipeline && ZERO_A · check: `grep -q 'fn conditional_added_binding_blocks_outer' crates/pin-gitlab-ci/src/pipeline/mod.rs && grep -q 'not overridden when' crates/pin-gitlab-ci/src/pipeline/occur.rs` · depends: T1b

- [x] V1d2a.T2b: R-3a through templates and the `extends` chain (D383; plan review H2; §F.2). An `Added` whose job map is a hidden template (`.tpl`) applies to every job whose `extends` chain contains that template (the readers are those jobs' uses of `name`); `outer_def` looks the name up through the job's chain **without** the added binding before global (`.base: {variables: {TAG}}` wins over global `TAG`).
  RED (pipeline unit):
  - `conditional_added_template_binding_blocks` (§G.1 R-3t): global `TAG`'s group is not resolvable (`AlsoUsed`, what `not overridden when over.yml does not match`).
  - `conditional_added_binding_outer_from_extends` (§G.1 R-3e): `.base`'s `TAG` group is blocked; global `TAG` is not blamed.
  Stub: template maps skipped; `outer_def` = global only. Planted: `outer_def` = global only → `conditional_added_binding_outer_from_extends` red. Size ≈ 30.
  files: crates/pin-gitlab-ci/src/pipeline/{merge.rs, occur.rs, mod.rs} · verify: TG conditional_added && TG pipeline && ZERO_A · check: `grep -q 'fn conditional_added_template_binding_blocks' crates/pin-gitlab-ci/src/pipeline/mod.rs && grep -q 'fn conditional_added_binding_outer_from_extends' crates/pin-gitlab-ci/src/pipeline/mod.rs` · depends: T2a

- [x] V1d2a.T2c: R-3a precision and order (D383, D368; split from T2b by size, leg G1). A conditional value that replaces one (`Shadowed.replaced`) stops the outer lookup (H-2 already reads the replaced value); the outer definition is found by `Scan::settle` after every pipeline (`Scan.later`, D368 pattern).
  RED (pipeline unit): `conditional_override_does_not_blame_outer` (global `TAG` not blamed when `over.yml` replaces `job`'s own `TAG`), `conditional_added_outer_in_later_pipeline` (the outer definition is bound only by a later orphan pipeline).
  Planted: replaced stop off → the first red; resolve at scan time → the second red. Size 28.
  files: crates/pin-gitlab-ci/src/pipeline/{occur.rs, mod.rs} · verify: TG conditional_ && TG pipeline && ZERO_A · check: `grep -q 'fn conditional_override_does_not_blame_outer' crates/pin-gitlab-ci/src/pipeline/mod.rs && grep -q 'fn conditional_added_outer_in_later_pipeline' crates/pin-gitlab-ci/src/pipeline/mod.rs` · depends: T2b

- [x] V1d2a.T3a: R-3b: a conditional include that ADDS a job key hiding a `default:` value (D383; §F.2). `Added` also records non-`variables` keys a conditional job map adds (`AddedKey::Job(k)`); `inherited_value(job, k)` (§F.2) returns the value the job would get for `k` without the conditional map — here from `default:` (honouring `inherit: default:`), T3b adds the chain; every variable that value reads in that job's scope becomes an occurrence `not overridden when <rel> does not match` of the definition it resolves to.
  RED (pipeline unit):
  - `conditional_added_job_key_blocks_default` (§G.1 R-3b shape): `TAG`'s group is not resolvable (`AlsoUsed`, same what).
  - guard `default_value_used_by_jobs_without_key`: no conditional include → the `default:` image's uses per job as in V1d-1.
  Stub: non-variables keys ignored. Planted: skip the `default:` expansion for added keys → red. Size ≈ 35.
  files: crates/pin-gitlab-ci/src/pipeline/{merge.rs, occur.rs, mod.rs} · verify: TG conditional_added && TG pipeline && ZERO_A · check: `grep -q 'fn conditional_added_job_key_blocks_default' crates/pin-gitlab-ci/src/pipeline/mod.rs` · depends: T2b

- [x] V1d2a.T3b: R-3c: an added job key hiding an `extends`-chain value (D383; plan review H2; §F.2). `inherited_value(job, k)` looks in the job's `extends` chain (nearest first) before `default:`; an `AddedKey::Job(k)` whose without-value comes from the chain makes the variables it reads occur like T3a.
  RED (pipeline unit): `conditional_added_job_key_blocks_extends` (§G.1 R-3c: base `job: {extends: .tpl, script: …}`, `.tpl: {image: reg/lib:$TAG}`, over adds `job: {image: reg/app:$TAG}` → `TAG`'s group is not resolvable); guard `extends_value_used_without_conditional` (no conditional include → V1d-1 outcome).
  Stub: chain not consulted. Planted: `inherited_value` reads `default:` only → red. Size ≈ 30.
  files: crates/pin-gitlab-ci/src/pipeline/{merge.rs, occur.rs, mod.rs} · verify: TG conditional_added && TG pipeline && ZERO_A · check: `grep -q 'fn conditional_added_job_key_blocks_extends' crates/pin-gitlab-ci/src/pipeline/mod.rs` · depends: T3a

- [x] V1d2a.T3c: R-3d: an ADDED `extends:` (D383; plan review H2; review-t45 P4 with an added key; §F.2; `inherit:` split to T3e by size, 40 lines). `AddedKey::Extends` (the conditional map adds `extends:` where the unconditional merge has none): for every key the added chain supplies, the without-value (`inherited_value` without the added chain, or the job's own unconditional value) has its variables occur as in T3a; a `variables:` binding the added chain supplies blocks the outer definition as in T2a. As built (leg G2): `Unmatched::chain` marks each link reached through an added `extends:` with its rel; `keys` takes every key of such a link as added, `job`/`outer` take its bindings as conditional.
  RED (pipeline unit): `conditional_added_extends_blocks` (§G.1 R-3x, with `job`'s own `TAG`; and R-3xv: the added chain binds `TAG`); `added_keys_budget` (steps::budget: 2000 jobs × 20 keys with 5-deep chains → ticks ≤ 4 × (jobs × keys × depth + uses); measured 390 786).
  Stub: `Extends` ignored. Planted: keys of an added chain not added → R-3x red; its bindings not conditional → R-3xv red.
  files: crates/pin-gitlab-ci/src/pipeline/{occur.rs, mod.rs} · verify: TG conditional_added && TG added_keys_budget && TG pipeline && ZERO_A · check: `grep -q 'fn conditional_added_extends_blocks' crates/pin-gitlab-ci/src/pipeline/mod.rs && grep -q 'fn added_keys_budget' crates/pin-gitlab-ci/src/pipeline/mod.rs` · depends: T3b

- [x] V1d2a.T3e: R-3d: an ADDED `inherit:` (D383; split from T3c by size). `AddedKey::Inherit` (`inherit: {variables: false | […]}` or `{default: false | […]}` added): every global definition / `default:` value it cuts off that the job reads in the unmatched case occurs at the job's readers (same what). As built (leg G2): a job whose merged `inherit:` holds a scalar of a conditionally included file (added or replacing one) is taken as inheriting everything unmatched (`Unmatched::inherit`): the names it reads and neither binds nor keeps are bound in the global scope, the `default:` keys it lacks and does not take in its own scope, and `inherited` takes the `default:` image/services for an added key.
  RED (pipeline unit): `conditional_added_inherit_blocks` (§G.1 R-3i; R-3id: `inherit: {default: false}` with an added image hides the `default:` image, read with `job`'s own `TAG`; R-3ib: a cut-off `default: before_script` reads `job`'s own `TAG`).
  Stub: `Inherit` ignored. Planted: skip `AddedKey::Inherit` → `conditional_added_inherit_blocks` red (R-3i); `inherited` ignores the cut → R-3id red; no `default:` keys → R-3ib red. Size 47.
  files: crates/pin-gitlab-ci/src/pipeline/{occur.rs, mod.rs} · verify: TG conditional_added && TG pipeline && ZERO_A · check: `grep -q 'fn conditional_added_inherit_blocks' crates/pin-gitlab-ci/src/pipeline/mod.rs` · depends: T3c

- [x] V1d2a.T3d: H-2 through a nested conditional include (D379; orchestrator, found in leg G1). `overridden` ran only against the includer's accumulator: a conditional include nested in an unconditional one, replacing a value merged at an enclosing level, was not in `Shadowed`, so the replaced value's reads were lost. The merge walk keeps each enclosing level's accumulator (`Walk.outer`); a conditional include under an unconditional includer is compared with all of them merged, then its own level's (`Walk::context`); under a conditional includer that includer's own call covers it.
  RED (pipeline unit): `nested_conditional_override_blocks` (§G.1 H-2n: `.gitlab-ci.yml` `include: [base.yml, mid.yml]`, `build: {image: $IMAGE}`; `base.yml` H-2's `VERSION`/`IMAGE`; `mid.yml` includes `over.yml` with `rules:`, directly and through `mid2.yml`; `over.yml` replaces `IMAGE`) → `VERSION`'s group `AlsoUsed` `(overridden by over.yml)`.
  Planted: compare with the own level only → red. Size 18.
  files: crates/pin-gitlab-ci/src/pipeline/{merge.rs, mod.rs} · verify: TG nested_conditional && TG pipeline && project_model && ZERO_A · check: `grep -q 'fn nested_conditional_override_blocks' crates/pin-gitlab-ci/src/pipeline/mod.rs && grep -q 'fn context' crates/pin-gitlab-ci/src/pipeline/merge.rs` · depends: T3b

- [x] V1d2a.T3f: R-3d: an added `inherit:` cuts off a legacy top-level default (D383; orchestrator, the gap leg G2 found in T3e). GitLab still applies the top-level `image`, `services`, `cache`, `before_script` and `after_script` as defaults: `lib/gitlab/ci/config/entry/default.rb` declares them `inherit: true` and `overwrite_entry` takes the root's value (`"#{key} is defined in top-level and \`default:\` entry"` when both are set), and `docs.gitlab.com/ci/yaml/deprecated_keywords` lists them as deprecated, not removed. So `inherit: default:` cuts them off as well. `Unmatched::inherit` bound only `default:`'s keys: a job that lacks the top-level `image`/`services` when `over.yml` adds `inherit: {default: false}` pulls it unmatched, with its own variables. As built (leg G3): the cut-off loop takes the top-level `image`/`services` where `default:` lacks the key (as `inherited`); the other legacy keys need nothing, because `Shared::bind` binds them in every job's scope whatever its `inherit:`.
  RED (pipeline unit): `conditional_added_inherit_cuts_legacy_default` (top-level `image: reg.example.com/lib:$TAG`, `job: {variables: {TAG: "2.0"}, services: [reg.example.com/app:$TAG]}`, `over.yml` `job: {inherit: {default: false}}` → `job`'s `TAG` `AlsoUsed` `(not overridden when over.yml does not match)`; the same with a top-level `services:` and `job`'s own image; guard: a top-level `before_script:` already blocks). Seen red: `("base.yml:2", ["job job"], [])`. Planted: `image` only → services shape red; `services` only → image shape red. Size 12.
  files: crates/pin-gitlab-ci/src/pipeline/{occur.rs, mod.rs} · verify: TG conditional_added && TG pipeline && project_model && ZERO_A · check: `grep -q 'fn conditional_added_inherit_cuts_legacy_default' crates/pin-gitlab-ci/src/pipeline/mod.rs` · depends: T3e

- [x] V1d2a.T4: R-4: an alias read in an earlier pipeline (D384; review-t45 R-4; §F.3; the `!reference` route split to T4b by size). The occurrence scan records each site read through an alias or `!reference` during the per-pipeline scan (`mod.rs:404`) instead of resolving it with `Defs::at_site` (`vars.rs:334`) in that pipeline only; `occur::close` (l.570) resolves the recorded reads against every pipeline's definitions after `freeze_shadowed` (`mod.rs:409`), as D368 does for conditional values.
  RED (pipeline unit):
  - `alias_read_in_earlier_pipeline_blocks` (P6 shape, §G.1): `f.yml`'s `TAG` group is blocked (`AlsoUsed` naming the matrix read in `f.yml`), in both root orders (`.gitlab-ci.yml` first; `other.yml` first).
  - guard: T45 H-1 shapes PA, PB, PG, PH still block (the existing tests of `at_site`).
  - `recorded_reads_budget` (steps::budget): 1000 pipelines × 100 aliases → ticks ≤ 4 × (reads + defs).
  Stub: recorded reads dropped. Planted: resolve the reads before the loop → `alias_read_in_earlier_pipeline_blocks` red (one order). Size ≈ 45.
  As built (leg G2): a scalar an alias built is marked (`Scalar.aliased`, set in `value.rs` `Ctx::value` while an anchor is being built: the alias's copy, not the anchor's own); `Lists::names` records it once per site (`Scan::reach`, so a list shared by J jobs costs no step per job, H1); `Scan::settle` gives each recorded site an occurrence (what `read through an alias`) of every definition whose value it is, except one already occurring at that site; the in-pipeline `at_site` read stays. `recorded_reads_budget` bound 14 × (reads + defs) instead of 4 ×: measured 1 320 200 steps, 1 320 100 of them without the records (building 1000 pipelines).
  files: crates/pin-gitlab-ci/src/pipeline/{occur.rs, mod.rs}, crates/pin-gitlab-ci/src/vars.rs · verify: TG alias_read && TG recorded_reads_budget && TG pipeline && ZERO_A · check: `grep -q 'fn alias_read_in_earlier_pipeline_blocks' crates/pin-gitlab-ci/src/pipeline/mod.rs` · depends: T3c
- [x] V1d2a.T4b: R-4 through `!reference` (D384; split from T4 by size). `structure.rs` `Refs::mark` collects the sites of the scalars of every resolved target (`resolve_reached`, `Built.reached`); `Lists::names` records such a scalar like an aliased one (what `read through !reference`).
  RED (pipeline unit): `reference_read_in_earlier_pipeline_blocks` (`f.yml`: `.vars: {variables: {TAG: "1.0"}}`, `b: {script: [!reference [.vars, variables, TAG]]}`; main `include: f.yml`; `o.yml`: `include: f.yml`, `a: {extends: .vars, image: reg.example.com/app:$TAG}`, `b: {script: [x]}`) → `f.yml`'s `TAG` group blocked. Planted: skip `Built.reached` → red. check: `grep -q 'fn reference_read_in_earlier_pipeline_blocks' crates/pin-gitlab-ci/src/pipeline/mod.rs`.
  files: crates/pin-gitlab-ci/src/pipeline/{structure.rs, occur.rs, mod.rs} · verify: TG reference_read && TG pipeline && ZERO_A · depends: T4

- [x] V1d2a.T5: PI: an alias or `!reference` of a use site (D385; final-review T45 H-1 residual PI; plan review M6; §F.3; the `!reference` route split to T5b by size). A use whose scalar carries an anchor that an alias reads anywhere else becomes `Err(Failed { reason: "the reference is also read through an alias at <f>:<l>", defs: <its composed defs>, .. })`; a use whose scalar a `!reference` reads anywhere else (a non-use reader: script, matrix, another file) becomes the same `Err` with `the reference is also read through !reference at <f>:<l>` (first other read by (file, line); the text through `share::clip`). The edit would change the other reader's bytes too (VD16 cannot see a non-use reader).
  RED (pipeline unit):
  - `alias_of_use_site_blocks` (§G.1 PI shape): the use at `a`'s image is `Err` with that reason; its defs (`REG`) keep `Failed.defs`, so `REG`'s group is not `Ok`.
  - `reference_of_use_site_blocks` (§G.1 PI-r shape: `b: {variables: {REG: r2.example.com}, script: [!reference [a, image]]}`): `a`'s use is `Err` with the `!reference` reason; `REG`'s group is not `Ok`.
  - guard `w4_services_alias_still_conflicts`: W3b/W4 (`services: [*img]`) keeps its V1d-1 outcome (both uses, same anchored scalar, rule 1/4 as before).
  - guard `anchor_without_alias_resolves`: `image: &i reg.example.com/app:$TAG` with no `*i` → the use is `Ok`.
  - `use_alias_scan_budget` (steps::budget): 5000 anchors × 5000 aliases → ticks ≤ 4 × (anchors + aliases).
  Stub: no use marked. Planted: skip the mark → `alias_of_use_site_blocks` red; skip `!reference` reads → `reference_of_use_site_blocks` red. Size ≈ 45 (split T5b `!reference` if measured over 50).
  files: crates/pin-gitlab-ci/src/pipeline/{occur.rs, mod.rs} · verify: TG alias_of_use && TG w4_ && TG anchor_without_alias && TG use_alias_scan_budget && V_GL && ZERO_A · check: `grep -q 'fn alias_of_use_site_blocks' crates/pin-gitlab-ci/src/pipeline/mod.rs && grep -q 'is also read through an alias at' crates/pin-gitlab-ci/src/pipeline/occur.rs` · depends: T4
  As built (leg G2): `occur::alias_reads` walks each loaded file's documents once (memo per file in `evaluate`): every alias with its path, grouped by (anchor, the alias's path while it may still reach a use position, job key blanked), so each anchor's node is walked once per kind of position (≤ 7), not once per alias. An anchored scalar whose full read path is not a use position (`at_use`: `image`, `image.name`, `services[i]`, `services[i].name` under a top-level key but `variables`; an `include` entry's `component`/`project`/`ref`, as `Lists::entry`; a merge key `<<` adds no step) gets the reason, first alias by offset; `also_read` turns an `Ok` use at that site into the `Err` before `tail_check`. An alias at a use position is itself a use (W3b/W4, H2 T28's shared `ref:`), which the share check compares, so it marks nothing. Guard `w4_services_alias_still_conflicts` asserts both W4 uses stay `Ok` (V1d-1's site block is `h1_failed_use_at_def_site_blocks`); `alias_of_use_site_blocks` asserts `Failed.defs` = {REG} and no REG group pinned (REG has no group of its own: the tail is the use's literal). `use_alias_scan_budget`: one anchored map of 5000 scalars read by 5000 aliases → ticks ≤ 4 × (5000 + 5000); ticks only in the per-group walks (the plain document walk is linear and unticked, so the tight H1/H2 budgets keep their bounds). Size 113 (the use-position classification was not priced in ≈ 45). Over-blocks (safe): an alias at a hidden key's non-use path, a `trigger: include:` entry.
- [x] V1d2a.T5b: PI through `!reference` (D385, plan review M6; split from T5 by size). A use whose scalar a `!reference` at a non-use position reads becomes `Err` with `the reference is also read through !reference at <f>:<l>`.
  RED: `reference_of_use_site_blocks` (§G.1 PI-r). Planted: skip `!reference` reads → red.
  As built (leg G3): `occur::reference_reads`, called in `build` on the resolved configuration before `apply_default` (what the resolver read), finds every `Tree::Tagged "!reference"` of the pipeline's files with T5's `visit` and its kind of position (`open`, shared with `alias_reads`: the path while `at_use` may still reach a use, job key blanked), in `(file, offset)` order; `dig`s its target and walks it (`read_value`) with that path, each map or sequence once per (node, kind), so a scalar at a use position (`image: !reference […]`, `services: !reference […]`: a use the share check compares) marks nothing. Each site keeps its first reader by `(file, offset)` (`Built.references`, the minimum across pipelines in `evaluate`); `also_read` takes these sites after the alias reasons (an alias reason wins on a site both read). Guards: `reference_at_use_position_marks_nothing` (both `b` uses through `!reference` at `image`/`services` stay `Ok`); budget `reference_read_scan_budget` (one map of 5000 scalars read by 5000 `!reference`s → ticks ≤ 4 × (5000 + 5000)). Planted: references not merged into `also` → RED red; `seen` memo off → budget red; use-position filter off → guard red. Size 95 added / 8 removed lines in occur.rs (the value walk and the tag scan were not priced in). OPEN gap (unsafe: the use stays `Ok`): a `!reference` inside an anchored node is seen at the anchor's path only, so a use-position `!reference` (`.x: &x {image: !reference [a, image]}`) that an alias copies to a non-use position (`b: {variables: *x}`) marks nothing.
  files: crates/pin-gitlab-ci/src/pipeline/{occur.rs, mod.rs} · verify: TG reference_of_use && TG pipeline && ZERO_A (lane end: also GATE) · check: `grep -q 'fn reference_of_use_site_blocks' crates/pin-gitlab-ci/src/pipeline/mod.rs && grep -q 'is also read through !reference at' crates/pin-gitlab-ci/src/pipeline/occur.rs` · depends: T5

### Lane C — claims, strict and units in `project()` (`.worktrees/v1d2-c`; ∥ G, I, K, R)

Tests are `project.rs` unit tests on `MemFiles` as in V1d-1's `project_model.rs`.

- [x] V1d2a.T6: `project()` reads `Selection.strict` and `ProjectEnv.units`; the run-time claim invariant (D348, D386, D387; §F.4). `inputs_of` (`project.rs:339`) sets `no_match: if sel.strict { NoMatch::Strict } else { NoMatch::GitLab }`; `project` uses `project_within(…, env.units.unwrap_or(budget::MAX_UNITS))`; after `block_duplicates`, `enforce_claims` claims every per-file target that `templated()` (`project.rs:272`, D376) accepts — a `$` in the value or an include's project, never `PinTarget::HelmOci` (templated helm charts stay per-file: plan review M4), `%NAME%` not a `$` — and whose `(FileId, start)` is not claimed, adding a use `Err(Failed { reason: "internal: reference not modelled" })` at its site (the `MAX_INCLUDES` cut-off exception of D308 L7 stays: those targets are claimed by `claim_over` already). `NoMatch::GitLab` loses its build-up marker.
  RED (`project.rs` tests):
  - `lenient_selection_includes_nothing_for_no_match` (`sel.strict = false`, `include: 'ci/*.yml'` with no match, `job: {image: reg.example.com/app:$TAG}`, `TAG` global) → the use is `Ok`; `sel.strict = true` → as today (`Err`, no-match).
  - `units_from_env_cap_the_model` (`env.units = Some(1)`) → `exceeded`.
  - `unclaimed_dollar_target_becomes_internal_use` (unit on `enforce_claims` with a hand-built `Project` and one synthetic target) → claimed, one `Err` use with that reason.
  - guard `claim_invariant_over_corpus` (V1d-1's property) still green.
  - guard `helm_templated_target_stays_per_file` (`oci://ghcr.io/$ORG/charts/app` as in fixture `ci-update-helm-oci`): not claimed, no use added (today's `skipped (templated reference)` row stays; VAR0 in Part B).
  Stub: `no_match` stays `Strict`. Planted: ignore `env.units` → `units_from_env_cap_the_model` red; claim by `t.value().contains('$')` instead of `templated()` → `helm_templated_target_stays_per_file` red. Size ≈ 35.
  files: crates/pin-gitlab-ci/src/project.rs, crates/pin-gitlab-ci/src/pipeline/include.rs (marker only) · verify: TG project && ZERO_A · check: `grep -q 'fn units_from_env_cap_the_model' crates/pin-gitlab-ci/src/project.rs && grep -q 'fn enforce_claims' crates/pin-gitlab-ci/src/project.rs && grep -q 'fn helm_templated_target_stays_per_file' crates/pin-gitlab-ci/src/project.rs` · depends: T1b

- [x] V1d2a.T7: G1 replacement in the model: component entries with a computed host are uses in both forms (D409 part; V §16 C3b; §F.4). `include: [{component: $CI_SERVER_FQDN/g/p/name@1.2.0}]` (list form) and `include: {component: ${CI_SERVER_FQDN}/g/p/name@1.2.0}` (single-map form), and `$CI_SERVER_HOST`, are `Ok` uses with a `Computed` host part and claimed, so Part B's pass drops the per-file `templated host` target.
  RED (`project.rs` tests): `component_entries_claimed_in_both_forms` (three spellings × two forms). If the model covers every case at RED, the task is test-only and the commit says `guard: all six green at RED` (then no production change).
  Stub: —. Planted: skip the single-map form in the entry walk → red. Size ≤ 20.
  files: crates/pin-gitlab-ci/src/{project.rs, discover.rs} · verify: TG component_entries && TG project && V_GL && ZERO_A (lane end: also GATE) · check: `grep -q 'fn component_entries_claimed_in_both_forms' crates/pin-gitlab-ci/src/project.rs` · depends: T6

### Lane I — decision 7: ignore files (`.worktrees/v1d2-i`; ∥ G, C, K, R; legs I1 T8–T10b, I2 T10c–T12)

Tests are unit tests in the named file on scratch roots under `$CARGO_MANIFEST_DIR/.tmp/` that hold a `.git` directory (V1d-1 review L11: otherwise the host repository's `.gitignore` hides every file). FIFOs come from `rustix::fs::mknodat` (unix tests only). The oracle (§G.2) lives in `ignore_files.rs` as `#[cfg(test)] pub(crate) mod oracle` (`trees()`, `build(tree) -> PathBuf`, `crate_listing(root, gitignore) -> BTreeSet<PathBuf>` = a `WalkBuilder` with `$B`'s `walk.rs` options) so `walk.rs` (T11) and `project_files.rs` (T12) reuse it. Every `IgnoreSet` in a test passes `global: GlobalExcludes::Off` unless the test is about global excludes (the host's file must not decide a test), except the oracle property, where both sides read the host's file.

- [x] V1d2a.T8: `ignore_files::read_ignore`: the safe read (D381; §F.5). `pub(crate) fn read_ignore(path: &Path, follow: bool) -> Result<Option<String>, &'static str>`: unix: `open(path, RDONLY | NONBLOCK | CLOEXEC | (NOFOLLOW unless follow))`, `fstat` regular, size ≤ `IGNORE_MAX` (moved here from `project_files.rs:23`), read capped at `IGNORE_MAX + 1`; non-unix: `symlink_metadata` pre-check, then `File::open` + capped read (TOCTOU residual named in §J). `Ok(None)` = absent; reasons `a symbolic link`, `not a regular file`, `larger than 1 MiB`, `not readable` (any other open/read error). The bytes are decoded with `String::from_utf8_lossy` (no `not UTF-8` refusal: git matches bytes, every valid line applies; the crate at `$B` stopped at the first invalid line with an error, D381 deviation, plan review M2).
  RED (unit, `ignore_files.rs`):
  - `reads_regular`, `absent_is_none`;
  - `non_utf8_decoded_lossily` (`a.yml\n\xff.yml\nb.yml\n` → `Some`, lines 1 and 3 intact);
  - `link_refused_unless_followed` (`follow = true` reads the target);
  - `fifo_refused_without_blocking` (returns within the test; no reader on the FIFO);
  - `huge_refused` (1 MiB + 1 byte); `exactly_one_mib_read`.
  Stub: `Ok(None)` always. Planted: open without `NONBLOCK` → `fifo_refused_without_blocking` hangs (timeout under `cargo test -- --test-threads=1` with the test's own 5 s watchdog thread) → red. Size ≈ 40.
  files: crates/pin-toolkit/src/ignore_files.rs · verify: TT ignore_files && ZERO_A · check: `grep -q 'pub(crate) fn read_ignore' crates/pin-toolkit/src/ignore_files.rs && grep -q 'fn fifo_refused_without_blocking' crates/pin-toolkit/src/ignore_files.rs` · depends: T1b

- [x] V1d2a.T9: `IgnoreSet`: per-directory matchers (D381; §F.5). `pub(crate) struct IgnoreSet` with `new(root: &Path, o: IgnoreOpts) -> Self` (§F.5; `IgnoreOpts { names, git, trusted, global, ceiling }`); per directory and name (memoised in a `Mutex<HashMap<(PathBuf, &'static str), Option<Arc<Gitignore>>>>`) it reads the file with `read_ignore(…, follow = above the git root)` and builds a `Gitignore` with `GitignoreBuilder::new(dir)` + `add_line(Some(path), line)` per line of `str::lines()` (CRLF stripped like the crate's `BufRead::lines`), a UTF-8 BOM stripped from line 1 (as `gitignore.rs:427`); an invalid line becomes `ignore::Error::WithPath { path, err: WithLineNumber { line, err } }` in `errors()` (so `walk.rs`'s `issues` renders it as today, D236); a refused file becomes a `NotRead { path, reason }` in `not_read()` and is treated as absent.
  RED (unit, `ignore_files.rs`):
  - `dir_matcher_reads_lines`, `invalid_line_reported_with_number`, `refused_file_is_absent_and_listed`, `matcher_memoised_per_dir` (two lookups, one read: a read counter), `bom_and_crlf_stripped` (`\u{feff}*.yml\r\n!keep.yml\r\n`: both rules apply).
  Stub: no matcher. Planted: drop the memo → `matcher_memoised_per_dir` red. Size ≈ 45.
  files: crates/pin-toolkit/src/ignore_files.rs · verify: TT ignore_files && ZERO_A · check: `grep -q 'pub(crate) struct IgnoreSet' crates/pin-toolkit/src/ignore_files.rs && grep -q 'fn matcher_memoised_per_dir' crates/pin-toolkit/src/ignore_files.rs` · depends: T8

- [x] V1d2a.T10a: `IgnoreSet::ignored`: precedence per kind and `parents` (D381; plan review M2; §F.5). `pub(crate) fn ignored(&self, path: &Path, is_dir: bool) -> bool` follows `ignore`'s `matched_ignore` (`ignore-0.4.34/src/dir.rs:585–720`): the **levels** are the entry's directory, its ancestors up to the walk root, then the walk root's ancestors (`parents`, up to `/` or `o.ceiling`); a **repository level** holds `.git` (directory or file; T10b adds `.jj`). Per kind across all levels, deepest first: (1) the first `.ignore` match at any level; else (2) the first `.gitignore` match at the levels up to and including the first repository level (`saw_git`), only when `o.git` and some level is a repository level (`any_git`, the crate's `require_git`); else (3) `info/exclude` and (4) global excludes (T10b, T10c); else not ignored. A whitelist match (`!x`) of a kind stops the search (not ignored).
  RED (unit, `ignore_files.rs`):
  - `oracle_equals_walkbuilder_on_safe_trees` (property over §G.2 trees (1)–(6), (8), (11), (12) and their `gitignore = false` twins; T10b/T10c add the rest): the set of files `oracle::crate_listing` lists = the set `IgnoreSet` keeps.
  - `ignore_overrides_gitignore_across_levels` (tree (6): root `.ignore` `x.yml` + `a/.gitignore` `!x.yml` → `a/x.yml` ignored), `deeper_negation_wins`.
  - `outside_repo_reads_only_dot_ignore` (`ceiling` = a scratch root without `.git`: `.gitignore` not applied, `.ignore` applied; hand-derived from the crate's `require_git`: under `.tmp` the crate always sees the host worktree's `.git`, so this case has no oracle).
  Stub: `ignored` = `false`. Planted: per-directory precedence (`.ignore` then `.gitignore` at each level) → tree (6) red. Size ≈ 45.
  files: crates/pin-toolkit/src/ignore_files.rs · verify: TT ignore_files && ZERO_A · check: `grep -q 'fn oracle_equals_walkbuilder_on_safe_trees' crates/pin-toolkit/src/ignore_files.rs && grep -q 'fn ignore_overrides_gitignore_across_levels' crates/pin-toolkit/src/ignore_files.rs` · depends: T9

- [x] V1d2a.T10b: `info/exclude` through the gitdir seam; `.jj` levels (D381, D182; plan review H1, §L.1a L7; §F.5). A directory holding a `.jj` directory is a repository level too (crate `dir.rs:386`). (3) The `info/exclude` of the first repository level (same `saw_git` stop): `.git` directory → `<level>/.git/info/exclude`; `.git` file → `pin_core::git::linked_git_dirs(level, o.trusted)` (V1d2a.T1b; `o.trusted` = `config::git_dir_trusted` in the run): `Ok(Some(Linked { common: Some(c), .. }))` → `c/info/exclude`; `common: None` (gitdir without `commondir`, the submodule layout) or `Ok(None)` → not read, silent (the crate at `$B` reads it only through `commondir`, `dir.rs` `resolve_git_commondir`; git reads `<gitdir>/info/exclude`: §J); `Err(Refused::Untrusted)` → `NotRead { path: <level>/.git, reason: "gitdir not trusted" }`; `Err(NotRegular | TooLarge)` → `NotRead` `not a regular file` / `larger than 1 MiB`. Every exclude file through `read_ignore(follow = false)`. A relative `gitdir:` resolves against the `.git` file's directory (git's rule, pin-core; the crate resolved it against the process cwd: D381 deviation).
  RED (unit, `ignore_files.rs`):
  - oracle trees (7), (9), (10), (13) and twins join `oracle_equals_walkbuilder_on_safe_trees`.
  - `info_exclude_through_git_file` (tree (9), worktree layout: `wt/.git` file `gitdir: <abs>/main/.git/worktrees/wt`, `commondir` `../..`, `main/.git/info/exclude` `secret.yml`; walk root `wt` → `wt/secret.yml` ignored).
  - `untrusted_gitdir_exclude_not_read` (tree (9) with `trusted = |_| false` → `secret.yml` kept, one `NotRead` `gitdir not trusted` naming `wt/.git`).
  - `linked_info_exclude_not_read` (`.git/info/exclude` a symlink → absent, `NotRead` `a symbolic link`).
  Stub: no exclude. Planted: read `info/exclude` only behind a `.git` directory → `info_exclude_through_git_file` red; `common.unwrap_or(gitdir)` → tree (10) red. Size ≈ 40.
  files: crates/pin-toolkit/src/ignore_files.rs · verify: TT ignore_files && ZERO_A · check: `grep -q 'fn info_exclude_through_git_file' crates/pin-toolkit/src/ignore_files.rs && grep -q 'gitdir not trusted' crates/pin-toolkit/src/ignore_files.rs` · depends: T10a

- [x] V1d2a.T10c: Global excludes, bounded and followed (D381; plan review M3, §L.1a L6; §F.5). (4) Git's global excludes, only when `o.git` and `any_git`: the path from `o.global` (`GlobalExcludes::FromGitConfig` = `ignore::gitignore::gitconfig_excludes_path()`, public, `gitignore.rs:586`; `At(path)` test seam; `Off`), read with `read_ignore(path, follow = true)` (a Home Manager link `~/.config/git/ignore` → `/nix/store/…` is followed; FIFO/device and > 1 MiB refused) once per `IgnoreSet`, matcher rooted at the process cwd (as the crate's `build_with_cwd`, `dir.rs:847`); a refused file → `NotRead { path, reason }` (before: a FIFO was skipped silently by the crate's `is_file`, a huge file was read, read errors only logged at debug level: §D.1a). `Gitignore::global()` is not used.
  RED (unit, `ignore_files.rs`):
  - `global_excludes_symlink_followed` (`At(<scratch>/link)` → a file outside the root with `*.yml`: `.yml` files ignored, no `NotRead`).
  - `global_excludes_fifo_warns` (`At(<fifo>)` → absent, `NotRead` `not a regular file`, returns within the test's 5 s watchdog).
  - `global_excludes_only_in_a_repository` (`ceiling` without `.git` → global rules not applied).
  Stub: global ignored. Planted: `follow = false` for the global file → `global_excludes_symlink_followed` red. Size ≈ 20.
  files: crates/pin-toolkit/src/ignore_files.rs · verify: TT ignore_files && ZERO_A · check: `grep -q 'fn global_excludes_symlink_followed' crates/pin-toolkit/src/ignore_files.rs && grep -q 'gitconfig_excludes_path' crates/pin-toolkit/src/ignore_files.rs` · depends: T10b

- [x] V1d2a.T11: `walk.rs` reads ignore files through `IgnoreSet` (D381; outline item 20; §F.5). `walk(dir, gitignore)` (l.146) builds `WalkBuilder` with `.ignore(false).git_ignore(false).git_global(false).git_exclude(false).parents(false).hidden(false)` and a `filter_entry` that skips `.git` and every entry `IgnoreSet::ignored` (an `Arc<IgnoreSet>` with `IgnoreOpts { names: &[".ignore", ".gitignore"], git: gitignore, trusted: config::git_dir_trusted, global: GlobalExcludes::FromGitConfig, ceiling: None }`); `errors()` go through `issues` as before; every `NotRead` becomes a `WalkWarning { file: shown(path), line: None, message: "ignore file not read (<reason>)" }`, once per path. The marker of `ignore_files.rs` goes.
  RED (unit, `walk.rs`):
  - `linked_gitignore_is_absent_with_warning` (in-repo `.gitignore` → symlink to a file ignoring `*.yml`): the `.yml` files are listed, one warning `ignore file not read (a symbolic link)`, no error.
  - `fifo_ignore_does_not_hang` (`.ignore` FIFO) → walk returns, warning `not a regular file`.
  - `huge_gitignore_is_absent_with_warning`.
  - guard `linked_global_ignore_above_root_followed` (a linked `.gitignore` above the git root, outside the repo: still read; T43 M5's dotfile-manager case).
  - `walk_equals_oracle_on_safe_trees` (plan review M2: every §G.2 tree through `walk()` and `oracle::crate_listing`: equal file sets, no warning; red at the stub only where the stub's walk differs, else a guard — the commit says which).
  - guard `worktree_info_exclude_still_applies` (plan review H1 at the walk: tree (9) through `walk()`: `secret.yml` not listed, before and after the switch).
  - guards: `root_walk_respects_gitignore_and_hidden` (l.509), `git_exclude_follows_the_flag` (l.573), `no_gitignore_lists_ignored_files` (l.600), `dot_ignore_still_hides_without_gitignore` (l.631) and every other walk test unchanged.
  Stub: warnings dropped. Planted: keep `.git_ignore(gitignore)` (crate reads the link) → `linked_gitignore_is_absent_with_warning` red. Size ≈ 35. **Behaviour change** (listed in §D.1a and README, V1d2a.T28): before, a linked in-repo ignore file (and a linked `info/exclude`) was followed, a FIFO hung the walk, a huge file was read, an unreadable ignore file or a non-UTF-8 line was an error (exit 2; earlier lines kept); `info/exclude` behind a `.git` file was read without an owner check.
  files: crates/pin-toolkit/src/{walk.rs, ignore_files.rs} · verify: TT walk && TT walk_scope && V_TK && ZERO_A · check: `grep -q 'fn linked_gitignore_is_absent_with_warning' crates/pin-toolkit/src/walk.rs && grep -q 'fn walk_equals_oracle_on_safe_trees' crates/pin-toolkit/src/walk.rs` · depends: T10c

- [x] V1d2a.T12: `FsFiles` lists through `IgnoreSet`; R-6 (D381, D382; review-t45 R-6; §F.5). `list()` (`project_files.rs:184`) uses `IgnoreSet` (names `[".gitignore"]`, `git = true`; `.ignore(false)` stays, review L11) in its `filter_entry`; `unsafe_ignore`, `refused`, `unsafe_ignore_up` and their "refuse the listing" branches go (their reasons live in `read_ignore`); a refused file is absent and recorded: `pub(crate) fn not_read(&self) -> Vec<NotRead>`. The listing is incomplete only for an unreadable entry or the `caps.listed` cap.
  `FsFiles` uses `IgnoreOpts { names: &[".gitignore"], git: true, trusted: config::git_dir_trusted, global: FromGitConfig, ceiling: None }` (today it reads `info/exclude` through a `.git` file and the global file too: `git_exclude(true)`, `git_global(true)`); nested repositories stay skipped (`nested_repo`).
  RED (unit, `project_files.rs`):
  - `fs_glob_reads_around_unsafe_gitignore` replaces `fs_glob_refuses_unsafe_gitignore` (l.1001; **existing test changed**, decision 7 / D382: the unsafe file is now absent, not a refusal): the files it would hide are listed, `incomplete == false`, `not_read()` names the file and reason. This is R-6's real RED (plan review M1).
  - guard `fs_glob_listing_cap_marks_incomplete` (R-6: `caps.listed = 3`, 5 files) → `rels` empty **and** `incomplete == true` (green at `$B`: `list()` l.184 already returns `(Vec::new(), false)`; `fs_glob_reports_incomplete` l.968 asserts it too).
  - guard `fs_glob_unreadable_dir_marks_incomplete` (a `0o000` directory) → `incomplete == true`, the other files listed.
  - guard `fs_glob_oracle_trees` (the §G.2 trees with `gitignore = true` and no `.ignore` file, through `list()`: the listed rels = `oracle::crate_listing` restricted to FsFiles's options, `.ignore(false)`).
  - guard: every other `fs_*` test and `files_contract` on `FsFiles` unchanged.
  Stub: `not_read()` empty. Planted: return `(Vec::new(), true)` at the cap → `fs_glob_listing_cap_marks_incomplete` red (review-t45 R-6's own plant). Size ≈ 30 (net negative: the refusal branches go).
  files: crates/pin-toolkit/src/project_files.rs · verify: TT project_files && V_TK && ZERO_A (lane end: also GATE) · check: `grep -q 'fn fs_glob_reads_around_unsafe_gitignore' crates/pin-toolkit/src/project_files.rs && grep -q 'fn fs_glob_listing_cap_marks_incomplete' crates/pin-toolkit/src/project_files.rs && grep -q 'pub(crate) fn not_read' crates/pin-toolkit/src/project_files.rs` · depends: T11

### Lane K — settings (`.worktrees/v1d2-k`; ∥ G, C, I, R)

Each key task updates, as the existing tests demand: the `KEYS` row (pin-core `keys.rs`), the toolkit config parsers (`config/{env,global,repo,mod}.rs`), `cli.rs`, `show.rs`, the committed schemas (`crates/pin-toolkit/schemas/{global,repo}.schema.json`, regenerated by the schema test's documented command), and the README keys table between `<!-- keys:begin -->`/`<!-- keys:end -->` plus the settings reference and environment sections (`readme_keys.rs`). Existing tests that enumerate keys or env names (`env_names_are_the_known_set` `keys.rs:1077`, `flags_follow_leaf_rule` l.1171, `key_names.rs`, `readme_keys.rs`) change by the new names only; each commit names them (reason: D288/D349/D387).

- [x] V1d2a.T13: `variables` pair: key row, env, flags (D288, D388; P §9.5; §F.6). `name::VARIABLES = "variables"`, `Kind::Bool`, `Dflt::Bool(true)`, layers `E.or(C)`, `Show::Hidden` (no file key, VD31), `.env("PIN_TOOLKIT_VARIABLES")` (parsed like `PIN_TOOLKIT_GITIGNORE`, D63), `.flags(&["--variables", "--no-variables"])` (a pair, P l.2464); `cli.rs` pair as `--gitignore` (l.179–182, l.433).
  RED (unit): `variables_env_parses_like_gitignore` (`false`, `0`, `true`, junk → config error naming the variable), `variables_flag_pair` (`--no-variables` → `false`; last wins as for other pairs), the leaf rule test.
  Stub: env ignored. Planted: parse the env as presence-only → `variables_env_parses_like_gitignore` red. Size ≈ 25.
  files: crates/pin-core/src/keys.rs, crates/pin-toolkit/src/{cli.rs, config/env.rs, config/mod.rs}, crates/pin-toolkit/tests/key_names.rs, README.md · verify: TC keys && TT key_names && TT readme_keys && TT config && ZERO_A · check: `grep -q 'PIN_TOOLKIT_VARIABLES' crates/pin-core/src/keys.rs && grep -q '"--no-variables"' crates/pin-core/src/keys.rs` · depends: T1b

- [x] V1d2a.T14: `--no-variables` adds two rules at its layer (PT-C14; P §9.5; §F.6). The rules follow the **effective** `variables` value (CLI over env, plan review L2): effective `false` from env (cli) adds `where = "variable", style = "off"` and `where = "variable-part", style = "off"` to the effective rules at the env (cli) layer, labels `PIN_TOOLKIT_VARIABLES` (`--no-variables`); `true` adds nothing. `config show` lists them as `pin.rules[i]` with origin `env`/`cli` (`show.rs:207`).
  RED: `config_show_no_variables` (PT-C14; `tests/config_layers.rs`): `--no-variables` → two rules, origin `cli`, label `--no-variables`; `PIN_TOOLKIT_VARIABLES=false` → origin `env`; `PIN_TOOLKIT_VARIABLES=true` → none; `cli_variables_overrides_env_false` (`PIN_TOOLKIT_VARIABLES=false` + `--variables` → none; `PIN_TOOLKIT_VARIABLES=true` + `--no-variables` → two rules, origin `cli`). `no_variables_rule_labels` (unit: `Decision.rule` = `--no-variables` for a variable subject). Guard `no_variables_changes_no_literal_row` (binary: the drift corpus with and without `--no-variables`: stdout, exit code, files byte-identical; Part A has no variable pass).
  Stub: rules not added. Planted: add them at the repo layer → origin red. Size ≈ 30. `config show` change: listed in §D.1a.
  files: crates/pin-toolkit/src/{config/mod.rs, show.rs}, crates/pin-toolkit/tests/config_layers.rs · verify: TT config_show && TT no_variables && ZERO_A · check: `grep -q 'fn config_show_no_variables' crates/pin-toolkit/tests/config_layers.rs && grep -q 'fn no_variables_changes_no_literal_row' crates/pin-toolkit/tests/config_layers.rs` · depends: T13

- [x] V1d2a.T15: `strict-resolution` global key (D349, D388; §F.6). `name::STRICT_RESOLUTION = "strict-resolution"`, `Kind::Bool`, `Dflt::Bool(true)`, layers GREC, env `PIN_TOOLKIT_STRICT_RESOLUTION`, flags `--strict-resolution`/`--no-strict-resolution`, `Class::Guard`, `guard = true` (a weaker env/CLI value is named, D128). Global and repo file keys; schema; `config show` line `strict-resolution = true`.
  RED: `strict_resolution_layers` (unit: G false, R true → true; C false beats R true), `strict_resolution_weaker_value_named` (the D128 guard message names the env/CLI layer), schema and README tests.
  Stub: key parsed, value ignored. Planted: drop `guard = true` → `strict_resolution_weaker_value_named` red. Size ≈ 25.
  files: crates/pin-core/src/keys.rs, crates/pin-toolkit/src/{cli.rs, show.rs, config/{env,global,repo,mod,schema}.rs}, crates/pin-toolkit/schemas/{global,repo}.schema.json, crates/pin-toolkit/tests/config_layers.rs, README.md · verify: TC keys && TT config && TT readme_keys && TT schema && ZERO_A · check: `grep -q 'PIN_TOOLKIT_STRICT_RESOLUTION' crates/pin-core/src/keys.rs && grep -q 'strict-resolution' crates/pin-toolkit/schemas/global.schema.json` · depends: T14

- [x] V1d2a.T16: `plugins.gitlab-ci.strict-resolution` and the effective value → `Selection.strict` (D349, D388; §F.6). Plugin key: global and repository layers (group config folds into the repository layer, PG2), no env, no flag. Effective value per plugin: the value from the highest layer of the two keys; on the same layer the plugin key wins (D349). `enable.rs` `selection()` fills `strict` with it.
  RED (unit, `enable.rs` tests): `strict_effective_value_table` (§G.3: 8 rows of layer combinations → expected), `selection_carries_strict`.
  Stub: global key only. Planted: plugin key always wins → the "CLI `--no-strict-resolution` vs repo plugin `true`" row red. Size ≈ 30. `config show` change: `[plugins.gitlab-ci] strict-resolution` line when set (§D.1a).
  files: crates/pin-core/src/keys.rs, crates/pin-toolkit/src/{enable.rs, show.rs, config/{global,repo,mod,schema}.rs}, crates/pin-toolkit/schemas/{global,repo}.schema.json, README.md · verify: TT enable && TT config && TT readme_keys && ZERO_A · check: `grep -q 'fn strict_effective_value_table' crates/pin-toolkit/src/enable.rs` · depends: T15

- [x] V1d2a.T17: `limits.project-units` (D387, D388; outline §5 T45; §F.6). `name::LIMITS_PROJECT_UNITS`, `int(MIN_PROJECT_UNITS, MAX_PROJECT_UNITS)` = `[100_000, 100_000_000]` (§L L2; was 20 M until A.T24 fix `0e20308`, T30 L1), `Dflt::Int(DEFAULT_PROJECT_UNITS)` with `pub const DEFAULT_PROJECT_UNITS: usize = 2_500_000` in `keys.rs` (V1d2a.T24 raises it), layers GEC (global only, `[limits]` `global.rs:230`), env `PIN_TOOLKIT_PROJECT_UNITS`, flag `--project-units`, `Class::Resource`. `config show` `[limits]` gains `project-units = 2500000` (`show.rs:417`).
  RED (`tests/limits.rs`): `project_units_bounds_checked` (0, 99 999 and 20 000 001 → config error, exit 2; the bounds accepted), `project_units_global_only` (repo file → the existing global-only error text), `config_show_project_units`.
  Stub: no bounds. Planted: drop the lower bound → red. Size ≈ 25.
  files: crates/pin-core/src/keys.rs, crates/pin-toolkit/src/{cli.rs, show.rs, config/{env,global,schema}.rs}, crates/pin-toolkit/schemas/global.schema.json, crates/pin-toolkit/tests/limits.rs, README.md · verify: TC keys && TT limits && TT readme_keys && V_TK && ZERO_A (lane end: also GATE) · check: `grep -q 'pub const DEFAULT_PROJECT_UNITS: usize' crates/pin-core/src/keys.rs && grep -q 'PIN_TOOLKIT_PROJECT_UNITS' crates/pin-core/src/keys.rs` · depends: T16

### Lane R — plugin plans (`.worktrees/v1d2-r`; ∥ G, C, I, K)

- [x] V1d2a.T18: `oci::plan_image` (D389; outline item 1; §F.7). `pub async fn plan_image(ctx: &Ctx, r: &ImageRef, d: &Decision, composed: &str) -> Plan` in `oci/decide.rs` next to `pin_inline_image` (l.195, untouched): `d.style == Off` → skipped `pinning off by {rule}`; else `decide_image(ctx, r, d)`: `Current` → `Ok`, no edit; `Pin` → `TextEdit { range: end..end, with: "@sha256:<d>" }`; `Repin` → replace the digest range, reason and notice kept; `Update` → replace the tag range (and digest) as `splice_update` does; an error → unresolved with its reason. Ranges are in `composed` coordinates; the pass routes them (Part B).
  RED (unit, `oci/decide.rs`):
  - `plan_image_matches_inline` (property over the cases of the existing `pin_inline_image` tests: applying the plan's edits to the unquoted value = `pin_inline_image`'s new token unquoted; same status, reason, notice);
  - `plan_image_off_is_skipped`, `plan_image_update_edits_tag_range`.
  Stub: status `Ok`, no edits. Planted: insert the digest at `0` → property red. Size ≈ 45.
  files: crates/pin-core/src/oci/decide.rs · verify: TC plan_image && TC decide && ZERO_A · check: `grep -q 'pub async fn plan_image' crates/pin-core/src/oci/decide.rs && grep -q 'fn plan_image_matches_inline' crates/pin-core/src/oci/decide.rs` · depends: T1b

- [x] V1d2a.T19: `GitlabCi::resolve_use`, images (D389; §F.7). `resolve_use(ctx, u, p, d)` overrides the default: `Parsed::Image(r)` → `plan_image(ctx, r, d, &composed)` with `composed = u.value.as_ref().map(Composed::text)`; any other arm keeps `unresolved (internal: no project policy)` until T20/T21.
  RED (`crates/pin-gitlab-ci/tests/resolve_use.rs`, fakes from `tests/common`): `resolve_use_pins_image` (`TAG` use `reg.example.com/app:$TAG` → one insertion at the composed end with the fake's digest), `resolve_use_update_moves_tag`, `resolve_use_off_skips_without_request` (fake registry sees no request).
  Stub: default plan. Planted: pass `Decision` with `style = Off` ignored → `resolve_use_off_skips_without_request` red. Size ≈ 20.
  files: crates/pin-gitlab-ci/src/lib.rs, crates/pin-gitlab-ci/tests/resolve_use.rs · verify: TG resolve_use && ZERO_A · check: `grep -q 'async fn resolve_use' crates/pin-gitlab-ci/src/lib.rs && grep -q 'fn resolve_use_pins_image' crates/pin-gitlab-ci/tests/resolve_use.rs` · depends: T18

- [x] V1d2a.T20: components with a computed host (N8, D390; §F.7). `policy.rs` `resolve_component` (l.349) splits into `component_plan(ctx, at: (&str, usize), parts: &ComponentParts, d: &Decision) -> Plan` (the decide + API lookup, the edit `@<sha40>` at the version range, `Plan.comment = Some(" # <version>")`) and the per-file wrapper (output unchanged: snapshots, SNAP0). `resolve_use`'s `Parsed::Component(parts)` → `component_plan`. A computed host (`$CI_SERVER_FQDN` → `parts.host` from `parse_use` with `env`) takes the same `decide(…, COMPONENT, Some(&parts.host), …)` path, hence the same host gate (`gitlab-hosts`) and the same credential lookup by host as a literal host (N8).
  RED (`tests/resolve_use.rs`): `computed_host_component_uses_host_credentials` (the GitLab fake requires the token configured for `gitlab.example.com`; a computed-host use resolves with it), `computed_host_not_in_gitlab_hosts_skipped_like_literal` (same reason text as the literal spelling), guard: per-file component snapshots unchanged.
  Stub: `component_plan` unresolved. Planted: look credentials up by the literal text of the host part → red. Size ≈ 40.
  files: crates/pin-gitlab-ci/src/{policy.rs, lib.rs}, crates/pin-gitlab-ci/tests/resolve_use.rs · verify: TG resolve_use && TG policy && V_GL && ZERO_A · check: `grep -q 'fn component_plan' crates/pin-gitlab-ci/src/policy.rs && grep -q 'fn computed_host_component_uses_host_credentials' crates/pin-gitlab-ci/tests/resolve_use.rs` · depends: T19

- [x] V1d2a.T21: includes (D390; V §5.5 table; §F.7). `resolve_include` (l.423) splits likewise into `include_plan(ctx, at, host, project, reference, d) -> Plan` (edit of the `ref:` range to `<sha40>`, `Plan.comment = Some(" # <ref>")`); `resolve_use`'s `Parsed::Include { .. }` → `include_plan`.
  RED (`tests/resolve_use.rs`): `resolve_use_pins_include_ref` (`{project: $CI_PROJECT_NAMESPACE/shared, ref: v1.2.3}` → edit `<sha40>` on the ref range, comment ` # v1.2.3`), `include_off_skipped`.
  Stub: unresolved. Planted: comment omitted → red. Size ≈ 30.
  files: crates/pin-gitlab-ci/src/{policy.rs, lib.rs}, crates/pin-gitlab-ci/tests/resolve_use.rs · verify: TG resolve_use && V_GL && ZERO_A (lane end: also GATE) · check: `grep -q 'fn include_plan' crates/pin-gitlab-ci/src/policy.rs && grep -q 'fn resolve_use_pins_include_ref' crates/pin-gitlab-ci/tests/resolve_use.rs` · depends: T20

**Join A1** (orchestrator): merge Lanes G, C, I, K, R into `v1d2`; GATE, DRIFT, ZERO_A; remove the five worktrees, branches and target directories.

- [x] V1d2a.T22: CHECKPOINT REVIEW (review card, Sonnet high, read-only). Diff `$B..v1d2` after Join A1 against Lanes G/C/I/K/R's tasks, §C D381–D390 and §F: entry gates (P5, R-3t, R-3e, R-3b, R-3c, R-3x, R-3i, P6, PI, PI-r shapes reproduce the red when the fix is reverted in a scratch copy under `.tmp/`), decision 7 oracle coverage (26 trees, the named deviations, the worktree `info/exclude` through D182), M4's helm guard, keys vs P §9.5 and D349, `plan_image` property. Output `…/2026-11-27-v1d2/checkpoint-review-2a.md`; high findings become fix tasks before Fork A2.
  files: none · verify: — · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-27-v1d2/checkpoint-review-2a.md` · depends: Join A1

**Fork A2** (orchestrator): two lane worktrees from `v1d2`: `.worktrees/v1d2-u` (Lane U), `-e` (E).

### Lane U — memory-honest budget units (`.worktrees/v1d2-u`; ∥ E)

Order (plan review H3a): harness first (no production change), then the charge points as a pure refactor, then weights **and** the default in one green commit — raising weights at the old `MAX_UNITS = 2_500_000` would turn the two `…_fits_half_the_budget` guards (≈ 89 % of `MAX_UNITS / 2` today) red.

- [x] V1d2a.T23a: The memory harness (test-only; D387; final-review M-2; D366 amended T45; plan review H3b/c, M9; §F.8). New integration test `crates/pin-gitlab-ci/tests/budget_memory.rs` with a counting `#[global_allocator]` (live and peak bytes, one test thread). `measure(shape, cap) -> Row { units, one, two }` (§F.8) runs `GitlabCi::project` with `ProjectEnv { units: Some(cap), .. }` on a §G.4 shape: `one` = peak − baseline of one `project()` on the shape sized to exceed `cap` (baseline: the loaded texts); `two` = peak − baseline of two `project()`s, the first alive while the second runs (the post-check, H3c), on the shape sized to fit (90–100 % of `cap`, not exceeded: only a model that fits gets a post-check). Tests: guard `allocator_counts_a_known_allocation` (a 1 MiB `Vec` → peak ≥ 1 MiB); `#[ignore] measure_bytes_per_unit` (release; prints `one/cap`, `two/cap` per shape at caps 400 000, the current default and 1.5 × the current default; asserts nothing about weights or the default). The commit body carries the table ("before").
  RED: none (test-only; the guard is green at once). Planted: count `dealloc` as an allocation → `allocator_counts_a_known_allocation` red. Production lines: 0.
  files: crates/pin-gitlab-ci/tests/budget_memory.rs · verify: `INSTA_UPDATE=no cargo test -p pin-gitlab-ci --test budget_memory -- --test-threads=1` && `cargo test --release -p pin-gitlab-ci --test budget_memory -- --ignored measure_bytes_per_unit --test-threads=1 --nocapture` && ZERO_A · check: `grep -q 'fn measure_bytes_per_unit' crates/pin-gitlab-ci/tests/budget_memory.rs && grep -q 'global_allocator' crates/pin-gitlab-ci/tests/budget_memory.rs` · depends: Join A1, T22

- [x] V1d2a.T23b: Charge points (refactor; D387; §F.8). Every unit charge goes through `budget::{node_units, key_units, copy_units, occ_units}` (call sites in `load.rs` l.93, `value.rs` l.264, the copy sites in `merge.rs`/`vars.rs`/`mod.rs`, and one `occ_units` per recorded occurrence in `occur.rs`), each returning today's value (`occ_units` = 0: the occurrence scan is bounded by `MAX_OCC_STEPS` (`occur.rs:30`), not by units, today; M9).
  Evidence (refactor): a `#[cfg(test)]` spent-units readout of the two guards and of T23a's `measure_bytes_per_unit` table identical before/after (quoted in the commit body); `TG pipeline` counts before = after. Size ≈ 40.
  files: crates/pin-gitlab-ci/src/pipeline/{budget.rs, load.rs, value.rs, merge.rs, mod.rs, occur.rs}, crates/pin-gitlab-ci/src/vars.rs · verify: TG budget && TG pipeline && `INSTA_UPDATE=no cargo test -p pin-gitlab-ci --test budget_memory -- --test-threads=1` && ZERO_A · check: `grep -q 'fn copy_units' crates/pin-gitlab-ci/src/pipeline/budget.rs && grep -q 'fn occ_units' crates/pin-gitlab-ci/src/pipeline/budget.rs` · depends: T23a

- [x] V1d2a.T24: Weights and the default in one green commit; one source (D387; plan review H3a/b/c; §F.8). Weights (`NODE_UNITS`, `key_units`, `copy_units`, `occ_units` in `budget.rs` only) from T23a's table so that every §G.4 shape has `one ≤ 55 × cap` at cap 400 000, at the new default and at 1.5 × the new default (H3b: peak heap is not linear in units). `DEFAULT_PROJECT_UNITS` (pin-core `keys.rs`) = ⌊500 MB / max_shape(`two / cap` at the candidate default) / 0.5 M⌋ × 0.5 M (H3c: two live models fit 500 MB); measured again at the chosen value, at most two iterations. `budget::MAX_UNITS = pin_core::keys::DEFAULT_PROJECT_UNITS`. The guards `realistic_project_fits_half_the_budget` (`mod.rs:982`) and `extends_heavy_project_fits_half_the_budget` (`mod.rs:1092`) are not edited (they read `MAX_UNITS / 2`: re-derived by construction, not loosened). **Stop and report** (orchestrator decision) if a guard goes red at the new default, or if the 2 MB extends-heavy config needs more than 0.8 × the default (H3c's default and the T45 row conflict).
  RED (debug, no `#[ignore]`): `hostile_shapes_cost_at_most_55_bytes_per_unit` (`one ≤ 55 × 400 000` per shape; red at T23b: 130–170 B/unit for fan-out, long keys, flow sequences, D366 amended), `extends_heavy_2mb_fits_with_headroom` (12 000-job extends-heavy ≈ 2 MB ≤ 0.8 × `MAX_UNITS`; red at 2.5 M). Release (`#[ignore]`, run in verify, output in the commit body): `units_linear_across_caps` (`one ≤ 55 × cap` at the default and 1.5 × it), `two_models_fit_the_target_at_default` (`two ≤ 500 MB` per shape at the default), `timing_at_cap` (≲ 5 s per shape). Guards: the two `…_fits_half_the_budget`; `config_show_project_units` (derives the default from the constant, a property, not a literal).
  Stub: weights and default unchanged. Planted: `NODE_UNITS` back to 4 → `hostile_shapes_cost_at_most_55_bytes_per_unit` red; `MAX_UNITS` back to 2.5 M → `extends_heavy_2mb_fits_with_headroom` red. Size ≈ 20 (constants). Behaviour: none in Part A (no project model in the run); Part B's limit text in README.
  files: crates/pin-core/src/keys.rs, crates/pin-gitlab-ci/src/pipeline/budget.rs, crates/pin-gitlab-ci/tests/budget_memory.rs, README.md (keys table default) · verify: TG budget && TG pipeline && `INSTA_UPDATE=no cargo test -p pin-gitlab-ci --test budget_memory -- --test-threads=1` && `cargo test --release -p pin-gitlab-ci --test budget_memory -- --ignored --test-threads=1 --nocapture` && TT readme_keys && TT limits && ZERO_A (lane end: also GATE) · check: `grep -q 'fn extends_heavy_2mb_fits_with_headroom' crates/pin-gitlab-ci/tests/budget_memory.rs && grep -q 'fn two_models_fit_the_target_at_default' crates/pin-gitlab-ci/tests/budget_memory.rs && grep -q 'MAX_UNITS: usize = pin_core::keys::DEFAULT_PROJECT_UNITS' crates/pin-gitlab-ci/src/pipeline/budget.rs` · depends: T23b

### Lane E — the `ProjectEnv` builder (`.worktrees/v1d2-e`; ∥ U)

- [x] V1d2a.T25: `project_env::build` (D391; outline item 2; plan review L1; §F.9). `pub(crate) fn build(root: &Path, gitlab: &GitlabEnv, eff: &Effective, origin: Option<Remote>) -> ProjectEnv`: `git_root = root`; `gitlab_primary`/`gitlab_explicit` from the run's GitLab env (the source `Ctx::gitlab_primary`, `run.rs:1372`, reads); `gitlab_hosts` = `eff`'s `plugins.gitlab-ci.gitlab-hosts` (`config/mod.rs:184`, `Option<Vec<String>>`) **in config order**, read here (D339; not `crate::gitlab_hosts(eff)` (`lib.rs:848`) nor `ProjectSettings.hosts`, both `BTreeSet`s: the caller cannot hand over a sorted list); `origin` = the project's remote (as `own_path` uses); `units = Some(<eff's limits.project-units>)`; `registry_image = None` (the pass's pre-scan fills it).
  RED (unit, `project_env.rs`): `hosts_in_config_order` (an `Effective` with `["b.example", "a.example"]` → that order), `units_from_limits`, `primary_and_explicit_from_env`, `origin_from_remote`.
  Stub: `ProjectEnv::default()`. Planted: take the hosts from `crate::gitlab_hosts(eff)` → `hosts_in_config_order` red. Size ≈ 35.
  files: crates/pin-toolkit/src/project_env.rs · verify: TT project_env && V_TK && ZERO_A (lane end: also GATE) · check: `grep -q 'pub(crate) fn build' crates/pin-toolkit/src/project_env.rs && grep -q 'fn hosts_in_config_order' crates/pin-toolkit/src/project_env.rs` · depends: Join A1, T22 (the pre-scan that fills `registry_image` is V1d2b.T16)

**Join A2** (orchestrator): merge Lanes U and E; GATE, DRIFT, ZERO_A; remove the worktrees, branches and target directories.

### Serial close (on `v1d2`)

- [x] V1d2a.T26: SECURITY REVIEW (review card, Opus read-only: `model: "anthropic/claude-opus-5-5"`). Scope: decision 7 (`read_ignore` open flags, FIFO/device/huge/link, `follow` only above the git root and for the global file, the non-unix TOCTOU fallback, `.git` file → `info/exclude` through `linked_git_dirs` + `git_dir_trusted` (D182: every dir accepted before its files are read), host global excludes via `gitconfig_excludes_path` (bounded read; the crate's gitconfig reads stay unbounded, §J), lossy decoding, the oracle's coverage and its deviations), `FsFiles` after D382 (what a now-absent unsafe ignore file exposes to globs), the entry gates against the V1d-1 shapes (W1–W5, T45 H-1 PA–PH, PI, H-2, R-1–R-4), the units property (can a shape beat 55 B/unit: fan-out × long keys, deep flow nesting, occurrences near `MAX_OCC_STEPS`, alias bombs; two live models within 500 MB at the default), `component_plan` credentials (N8: no token sent to a host the literal spelling would not get one for), `plan_image` (D78: digest only from `decide_image`). Output `…/2026-11-27-v1d2/security-review-2a.md`; high findings become fix tasks (T26a…) before T27.
  files: none · verify: — · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-27-v1d2/security-review-2a.md` · depends: Join A2

- [x] V1d2a.T27: ACCEPTANCE SWEEP 2a. Re-plant every planted violation of Part A (T2–T25; list in the log) in a scratch commit, confirm red, revert. Run GATE, NIX, DRIFT, ZERO_A, LEGS, BUILDS. `grep -rn 'build-up: V1d2a\.' crates` is empty; `build-up: V1d-2b` markers listed. Log `…/2026-11-27-v1d2/acceptance-2a.md` (commands, counts per crate vs the V1d-1 close-out counts, each plant → red).
  files: none · verify: GATE && NIX && DRIFT && ZERO_A · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-27-v1d2/acceptance-2a.md` · depends: T26

- [x] V1d2a.T28: README "Behaviour changes (V1d)", Part A entry (outline item 20, decision 7 half; §D.1a). After the `(M-R)` paragraph (README l.704–864): **Behaviour changes (V1d).** Ignore files: an in-repo `.gitignore`/`.ignore` (and `.git/info/exclude`) that is a symlink, a FIFO/device, unreadable or larger than 1 MiB is not read; it is treated as absent (as git ≥ 2.32 does for links) and the run prints `pin-toolkit: warning: <path>: ignore file not read (<reason>)` with the reasons `a symbolic link`, `not a regular file`, `larger than 1 MiB`, `not readable` (verbatim from V1d2a.T8/T11); no error, no exit 2, no directory is skipped. Before: a FIFO hung the walk, a huge or linked file was read, an unreadable ignore file was an error (exit 2), a line that is not UTF-8 was an error (exit 2, earlier lines kept; now every line applies, decoded leniently). In a worktree (a `.git` file) `info/exclude` is still read, through the same owner check as the origin (D182); a git directory owned by another user gives `ignore file not read (gitdir not trusted)`. Git's global excludes file is still followed when it is a link (e.g. Home Manager), and now refused with the warning when it is a FIFO/device or larger than 1 MiB. Normal trees are unchanged; a linked ignore file above the git root is still followed. New settings: `--variables`/`--no-variables` (`PIN_TOOLKIT_VARIABLES`), `strict-resolution` (+ `plugins.gitlab-ci.strict-resolution`; not P's rejected `--strict`, PN3) and `limits.project-units`, which the variable pass (V1d-2b) reads; until then they are shown and validated and change no pin, row or exit code (T30 L2: `--no-strict-resolution` and `PIN_TOOLKIT_STRICT_RESOLUTION=false` already print the guard warning `… weakens strict-resolution …` on stderr, counted in the summary and in JSON `warnings[]`, and a nested project whose config weakens it gets the D177 warning). Settings reference entries say the same.
  RED: `readme_behaviour_v1d_mentions_ignore_warning` (`tests/readme_keys.rs`: the entry contains the warning format and every reason text verbatim, each taken from the source constants of `ignore_files.rs`, not retyped). Planted: a different reason wording → red. Size: docs.
  files: README.md, crates/pin-toolkit/tests/readme_keys.rs · verify: TT readme && ZERO_A · check: `grep -q 'Behaviour changes (V1d)' README.md && grep -q 'ignore file not read' README.md` · depends: T27

- [x] V1d2a.T29: CLOSE-OUT 2a. Main spec §12: rows D380–D391 (from §C, rationale and rejected alternatives verbatim); amend D357 (M5: decision 7, D382), D366 (memory-honest units, the new default, the table of T23a/T24), D348 (the key exists: D349 shape built). §14.1: bullet "V1d-2a close-out" (gate counts, what Part B inherits: build-up markers, `resolve_use`, `project_env::build`, `not_read()`). V spec §9: `--variables` pair (P §9.5 l.2464). `docs/plans/v1d-outline.md`: Part A items marked done with pointers. SPEC0 ends here.
  files: docs/superpowers/specs/{2026-11-09-pin-toolkit-design.md, 2026-11-12-variable-resolution-design.md}, docs/plans/v1d-outline.md · verify: GATE · check: `grep -q '| D391 |' docs/superpowers/specs/2026-11-09-pin-toolkit-design.md && grep -q 'V1d-2a close-out' docs/superpowers/specs/2026-11-09-pin-toolkit-design.md` · depends: T28

- [x] V1d2a.T30: FINAL REVIEW 2a (review card, Opus read-only: `model: "anthropic/claude-opus-5-5"`). Diff `$B..v1d2` against this plan's Part A, §C, §D.1a, the outline, the V1d-1 reviews' open items (R-3, R-4, R-6, PI, M-2, L-2, L-4) and the principles (zero drift outside §D.1a; mergeable alone). Output `…/2026-11-27-v1d2/final-review-2a.md`; verdict approve / approve-with-fixes / reject. High findings block the owner's merge of `v1d2`.
  files: none · verify: — · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-27-v1d2/final-review-2a.md` · depends: T29

# Part B — V1d-2b: the pass (branch `v1d2b`)

## V1d-2b: the project pass, its rows and its acceptance (V §5.4 steps 3–10 without 4a) (≈ 800 production lines, ≈ 4300 test lines; 52 tasks T0–T39 with the splits T1a/b, T5b, T9a/b, T18a/b, T21b, T23a–c, T24a–e, T32a/b; T5b, T21b, T23c, T24d, T24e and T32b added by V1d2b.T0). (branch: v1d2b; depends: V1d-2a)

Acceptance:
- Pass unit (pin-core `run/pass.rs` + `run/pass/*.rs`): every step of §5.4 3–10 (without 4a) on a fake plugin over `MemFiles`; VD15 (one semaphore per plugin pass); post-check (VD16) with its second round and the exceeded case (D397); touching splices (N1); rows (placement, order, `variable`/`uses`, VD30 suffix escaped, clip); orphans; pre-scan (D320, L10). Every walk has a budget test (§K R3).
- Library flow (`crates/pin-gitlab-ci/tests/pass_flow.rs`): `run_project_in` with the real plugin reproduces S1, S3, S4, S7 and the VD16 property over the fixture corpus.
- Binary: every S-scenario and §6.8 row assigned to V1d-2 (§E) at `crates/pin-toolkit/tests/variables_{groups,sources}.rs`; the adversarial lanes (`variables_adversarial.rs`, `variables_adversarial_merge.rs`) write files and checks bytes for every route class and every V1d-1 high finding; S14 (variables-free corpus byte-identical), S15 (fixpoint, D293).
- Output changes only as inventoried: VAR0 green from V1d2b.T21 on; drift corpus 1 byte-identical; corpus 2 recorded once in V1d2b.T33.
- Timing and memory: the 2 MB extends-heavy config with variables runs within the D408 budget, and every hostile §G.4 shape at ≥ 90 % of the default cap stays ≤ 500 MB heap and ≤ 700 MB RSS through the whole pass with the post-check; the known residual, one 2 MiB file of 2-byte flow items (it exceeds; one model), stays ≤ 600 MB heap (V1d2b.T34).
- Part A carry-overs (V1d2b.T0 table): every row of an exceeded model names its cause (`Budget` / `ScanCut`; B.T5b, B.T10); the recorded tag is read at the version part's site (B.T6) and the comment written in its place by the per-file rule (B.T8); `FsFiles::not_read()` is reported once with the walk's warnings (B.T32b); a repository-chosen lenient `strict-resolution` prints one warning (B.T21b); the X lanes hold a binary test for every wrong-digest route of V1d-1 and V1d-2a (§E); B.T21 commits only with every Part A fix test green.
- Security review (T35) without open high finding; GATE and NIX green at T36; final review (T39, Opus) approves.

### Lane 0 — inventory refresh, scaffold, snapshot inventory (serial, first, on `v1d2b`)

- [x] V1d2b.T0: INVENTORY REFRESH (orchestrator with a planner card, docs only). Record `B2` (the hash of `v1d2` after V1d2a.T30, or after the owner's merge if it is squashed: then `B2` = that `main` commit and `v1d2b` starts there) in the Invariants. Regenerate §A.3 (the touch points of Part B, file:line at `B2`) with the grep list of §A.3; amend every Part B task whose file, function or line moved; carry Part A's review findings that target Part B (T22/T26/T30 reviews) into the "Plan review fixes" table. If a task's scope changes beyond file:line, the orchestrator asks for a delta plan review (Opus) before T1.
  Done 2026-11-28: `B2 = e76b3ff` in the Invariants; §A.3 regenerated; the table "Part A carry-overs into Part B" added; new tasks T5b, T21b, T23c, T24d, T24e, T32b (T32 → T32a); §B.3, §C (D397, D405, D409), §D, §E, §F.10, §J, §K, §L.1b/§L.1c, §M amended. Scope changed beyond file:line → delta plan review requested (§L.1c Q5).
  files: docs/plans/v1d2-pass.md · verify: — · check: `grep -qE '^- Base commits.*B2=[0-9a-f]{7}' docs/plans/v1d2-pass.md && ! grep -q 'B2=<v1d2 hea[d]' docs/plans/v1d2-pass.md` (T0 fix: the old pattern matched its own text here, so the check could never pass) · depends: V1d2a.T30

- [ ] V1d2b.T1a: Scaffold B, types and entry (D392; §F.10). pin-core: `run.rs` declares `mod pass;`; `run/pass.rs` (inner build-up marker `V1d2b.T21`) declares `mod decide; mod route; mod post; mod rows; mod prescan;` (files `run/pass/*.rs`, each with its `//!` doc) and holds the cross-lane types `PassIn`, `PassOut`, `Planned` (+ `Planned::plain`), `UseState`, `GroupPlan`, `Routed`, plus `#[cfg(test)] pub(crate) mod steps` (`tick`, `budget`, as `pipeline/value.rs:175`), and the one source of the exceeded texts `pub(crate) fn exceeded_reason(c: Exceeded) -> &'static str` (§F.10; `Exceeded` `origin.rs:160`; marker `build-up: V1d2b.T5b`; T26 F5, T30 M2) with guard `exceeded_reason_names_the_cause` (the two texts differ; each names `limits.project-units`). `plugin.rs` (`DynPlugin` l.434, blanket impl l.463 at `B2`): `DynPlugin::plan_project` and the blanket impl calling `pass::plan` (stub: `None`). No behaviour change. Size ≈ 45.
  Evidence (refactor): test counts before = after; ZERO_B green.
  files: crates/pin-core/src/{run.rs, plugin.rs, run/pass.rs, run/pass/{decide,route,post,rows,prescan}.rs} · verify: V_CORE && V_GL && DRIFT && ZERO_B · check: `grep -q '^mod pass;' crates/pin-core/src/run.rs && grep -q 'fn plan_project' crates/pin-core/src/plugin.rs && grep -q 'pub struct Planned' crates/pin-core/src/run/pass.rs && grep -q 'fn exceeded_reason' crates/pin-core/src/run/pass.rs` · depends: T0

- [ ] V1d2b.T1b: Scaffold B, step stubs and test files (D392, D393; §F.10, §F.14). The typed, `todo!()`-free stubs of every step function of §F.10 in `run/pass/*.rs` and the driver body of `pass::plan` returning `None` (signatures binding for Lanes P, T, W, F). `run/pass/fake.rs` (`#[cfg(test)] pub(crate) mod fake;` in `run/pass.rs`; plan review M7): `FakeTarget` and `FakeModel` (a builder for a hand-built `Project<FakeTarget>`; a `Plugin` impl counting `project`/`parse_use`/`resolve_use`/`resolve` calls and requests in flight; a `live` counter of models alive, incremented when `project()` returns one and decremented on drop, recorded at each `project()` entry) — the one fake for Lanes P, T, W, F. Toolkit test files with doc and `mod support;`: `tests/variables_adversarial.rs`, `tests/variables_adversarial_merge.rs`, `tests/variables_groups.rs`, `tests/variables_sources.rs`, `tests/variables_timing.rs`; `tests/support/mod.rs` gains the shared helpers of §F.14 (`digest_of`, `assert_no_wrong_digest`, `run_pass_repo`) with their own unit tests (`assert_no_wrong_digest_rejects_foreign_digest`, `…_rejects_unlisted_change`, `…_accepts_listed_pin`). No behaviour change. Size ≈ 35 production (+ ≈ 120 test-support lines).
  RED: the helper tests against a stub `assert_no_wrong_digest` that accepts everything → `assert_no_wrong_digest_rejects_foreign_digest` red. Planted: compare digests by prefix only → red.
  files: crates/pin-core/src/run/{pass.rs, pass/{decide,route,post,rows,prescan,fake}.rs}, crates/pin-toolkit/tests/{variables_adversarial.rs, variables_adversarial_merge.rs, variables_groups.rs, variables_sources.rs, variables_timing.rs, support/mod.rs} · verify: V_CORE && V_TK && DRIFT && ZERO_B · check: `grep -q 'pub fn assert_no_wrong_digest' crates/pin-toolkit/tests/support/mod.rs && grep -q 'fn edits' crates/pin-core/src/run/pass/route.rs && grep -q 'pub(crate) struct FakeModel' crates/pin-core/src/run/pass/fake.rs` · depends: T1a

- [ ] V1d2b.T2: Snapshot inventory (outline items 15, 16; D406; §D.2b). `docs/plans/v1d2-snapshots.txt`: one path per line, the snapshots V1d2b.T21 may change. Start list: every `*.snap` containing `$[A-Z{]` (`grep -rlE '\$[A-Z{]' crates/*/tests/snapshots`); keep the ones the binary routes through the pass: `crates/pin-toolkit/tests/snapshots/fixture_snapshots__{ci-components,ci-images-edge,ci-include-components,ci-pipeline}__pin__{human,json}.snap` (8). Excluded with the reason in §D.2b: the 6 pin-gitlab-ci `…__file.snap` (the test driver is per-file `pin_file`, `tests/common/driver.rs:131`), `ci-update-helm-oci` ×4 (helm-oci script targets stay per-file). Additions (new snapshots, `--diff-filter=A`) are not fenced.
  files: docs/plans/v1d2-snapshots.txt · verify: VAR0 (trivially green) · check: `test "$(grep -c 'fixture_snapshots__' docs/plans/v1d2-snapshots.txt)" = 8` · depends: T1b

**Fork B1** (orchestrator): GATE and DRIFT on `v1d2b`, then four lane worktrees: `.worktrees/v1d2b-p` (Lane P), `-t` (T), `-w` (W), `-f` (F).

### Lane P — driver, decide, check, resolve (`.worktrees/v1d2b-p`; ∥ T, W, F)

Unit tests in the named file with `run/pass/fake.rs`'s `FakeModel` (V1d2b.T1b; no lane defines its own fake) over `MemFiles`; signatures are §F.10–§F.13's, which are the single source (plan review M7: task texts cite them, never restate them); `Ctx` from `Ctx::new(UpdatePolicy::for_tests(), 0, env())` as in `run.rs` tests.

- [ ] V1d2b.T3: Driver skeleton, per-file targets, VD15 (D392, D395; V §5.4 steps 2, 5; §F.10). `pass::plan<P: Plugin>`: `p.project(files, &env, sel)?`; per run file `scan_selected`, drop `sel.ignore` matches and every target whose `(FileId, start)` is in `claimed` (D373 join), resolve the rest with **one** `Semaphore(concurrency.max(1))` shared by every file and (T6) every group; per-file findings become `Planned { col: target start column }`; a scan error is that file's `Err(ScanError)`.
  The L10 re-evaluation goes through `fn rebuild<P: Plugin>(p: &P, files, env, sel, first: Project<P::Target>) -> Option<Project<P::Target>>`, which takes the first model **by value** and drops it before `p.project` (plan review H3c: one model alive during the pre-scan rebuild; §F.10).
  RED (`run/pass.rs`): `project_none_is_none`, `claimed_targets_not_resolved` (resolve counter), `unclaimed_targets_resolved_per_file`, `one_semaphore_per_plugin_pass` (3 files × 4 targets, concurrency 2 → max in flight 2), `scan_error_is_file_error`, `rebuild_drops_first_model` (`FakeModel.live` at the second `project()` entry = 0).
  Stub: no per-file planning. Planted: a semaphore per file → `one_semaphore_per_plugin_pass` red. Size ≈ 45.
  files: crates/pin-core/src/run/pass.rs · verify: TC pass && ZERO_B · check: `grep -q 'fn one_semaphore_per_plugin_pass' crates/pin-core/src/run/pass.rs` · depends: Fork B1

- [ ] V1d2b.T4: Step 3: drop, parse, decide (D396; V §5.4 step 3, VD9, VD10, M4, T37 N8; §F.11). `decide::uses(p, ctx, project, env, sel) -> Vec<UseState>`: a use of a kind `Policy::kind_off` disables, or whose `ignore_key` (composed or written text, VD10) matches `sel.ignore`, is dropped (`Seen.dropped = Some(<rule or pattern>)`; becomes an occurrence `pinning off by <rule>` for the share check, VD9); every other `Ok` use: `parse_use` once, `location`, `artifact` (every parsed use, T37 N8), then `ctx.decide_at(site, plugin, kind, where_ = the group's class (M4: `share::groups` class, not the use's), location)` → `Seen.off`/`Seen.style`; the decision is kept for T6.
  RED (`run/pass/decide.rs`): `kind_off_use_dropped`, `ignore_matches_composed_or_written`, `parse_use_once_per_use` (counter = number of `Ok` uses), `decide_with_group_class` (a `variable-part` use in a `variable` group decides as `variable`), `artifact_for_every_parsed_use`, `decide_budget` (steps: ticks ≤ 2 × uses).
  Stub: nothing dropped, style `None`. Planted: decide with the use's own class → `decide_with_group_class` red. Size ≈ 45.
  files: crates/pin-core/src/run/pass/decide.rs · verify: TC decide && ZERO_B · check: `grep -q 'fn decide_with_group_class' crates/pin-core/src/run/pass/decide.rs` · depends: T3

- [ ] V1d2b.T5: Step 4: share check and leak guard (D396; V §5.4 steps 3–4b, VD38, VD47; §F.11). `decide::check` (signature §F.11; parse errors come in `UseState.parse_err`): `share::groups`; an all-off group → one outcome `skipped (pinning off by <rule>)` at its edit site, not looked up; computed tail → `the reference ends in $X (computed; nothing to edit)`; frozen tail → the frozen reason; then `share::check(Scene { in_run, display: from files.file(id) }, &Reach::new(project), g)` in VD38 order (first outcome wins the group's row; all outcomes kept for T13's per-use rows); the leak guard last: representative = first use by (file, line) (V1d-2 has no followed text, VD47's followed half is V1e-1); its `parse_use` error skips the group with that reason.
  RED (`decide.rs`): `all_off_group_one_outcome_at_edit_site` (row 66), `conflict_beats_context` (row 57), `computed_tail_text`, `representative_is_first_use`, `parse_error_skips_group`, `check_budget` (steps: ticks ≤ 4 × (uses + occurrences)).
  Stub: every group `Ok`. Planted: context before conflict → `conflict_beats_context` red. Size ≈ 45.
  files: crates/pin-core/src/run/pass/decide.rs · verify: TC decide && ZERO_B · check: `grep -q 'fn conflict_beats_context' crates/pin-core/src/run/pass/decide.rs` · depends: T4

- [ ] V1d2b.T5b: Exceeded rows name the cause (D397, D409; T26 F5, T30 M2; added by V1d2b.T0, split from T5 by size). With `project.exceeded = Some(c)` (`origin.rs:180`, `Option<Exceeded>`) every use is `Err` with pin-gitlab-ci's `OVER` (`pipeline/budget.rs:93`, `the project model exceeds its limit`: no cause; set in `pipeline/mod.rs` l.444–447 and `over()` ~l.503). `decide::check` then resolves no group (`rep = None` everywhere) and every skip it reports for such a use — `GroupPlan.row` and the per-use outcomes T13 renders — carries `exceeded_reason(c)` (§F.10, the one source) instead of `OVER`. The implementer reads `share::groups` (`share.rs:49`) first and names in the commit body where a failed use goes (a group or none); both paths get the text.
  RED (`decide.rs`): `exceeded_groups_name_the_cause` (FakeModel with `exceeded = Some(Exceeded::Budget)`, then `Some(Exceeded::ScanCut)`, two groups each: no `rep`, every row = `exceeded_reason(c)`); guard `not_exceeded_keeps_reasons` (`exceeded = None`: rows unchanged).
  Stub: rows keep `OVER`. Planted: one text for both causes → red. Size ≈ 15.
  files: crates/pin-core/src/run/pass/decide.rs · verify: TC decide && ZERO_B · check: `grep -q 'fn exceeded_groups_name_the_cause' crates/pin-core/src/run/pass/decide.rs` · depends: T5

- [ ] V1d2b.T6: Step 5: one `resolve_use` per surviving group (D389, D395; VD15, VD63; T22 M1, T26 L2; §F.10). In `pass::plan`, groups whose `GroupPlan.rep` is `Some(rep)` call `p.resolve_use(ctx, &uses[rep], &parsed[rep], &decision[rep], recorded)` (`plugin.rs:413`; gitlab-ci `lib.rs:151`) under the shared semaphore, concurrently with the per-file targets (`join` of both sets). `recorded` = the recorded tag at the site of the **version part**, not at the use (T26 L2): the composed tail leaf (`Composed::tail`, `origin.rs:347`; for an `IncludeRef` use the tail is the `ref`, gitlab-ci `project.rs` `parse_use` l.40) when it is `Leaf::Literal { at, .. }` → `at.recorded_tag(<text of at.file>)`; `Leaf::Computed` or no tail → `None`. `origin.rs`: the body of `Use::recorded_tag` (l.453) moves to `impl Site { pub fn recorded_tag<'t>(&self, text: &'t str) -> Option<&'t str> }` and `Use::recorded_tag` delegates to `self.at.recorded_tag(text)` (its tests l.1065–1106 unchanged and green). A flow-style include comment (`include: [{project: g/p, ref: <sha40>}]  # v1`: the comment follows `}`, not the token) is **not** the recorded tag (D355 shape; conservative: the plugin plans `ok` with no request, nothing is edited; §J).
  RED (`run/pass.rs`): `one_resolve_per_group` (5 uses, 1 group → 1 call, row 19), `resolve_gets_representative_decision`, `groups_and_targets_share_the_bound` (max in flight across both = concurrency), `vd63_request_host_is_location` (the fake records the host it was asked for = `location(parsed).host`), `recorded_tag_read_at_sha_site` (`component: $C  # v2` with `C: "h.example.com/g/p/c@<sha40>"  # v1`, and `component: h.example.com/g/p/c@$V  # v2` with `V: <sha40>  # v1` → the fake receives `Some("v1")` both times); guards `recorded_tag_at_use_site` (one literal leaf `component: h.example.com/g/p/c@<sha40>  # v1` → `Some("v1")`), `computed_tail_passes_no_recorded_tag`, `flow_include_comment_is_not_the_recorded_tag` (→ `None`).
  Stub: no group resolved. Planted: resolve every use → `one_resolve_per_group` red; read the tag at the use (`uses[rep].recorded_tag`) → `recorded_tag_read_at_sha_site` red. Size ≈ 40. Lane end: GATE.
  files: crates/pin-core/src/run/pass.rs, crates/pin-core/src/origin.rs · verify: TC pass && TC recorded_tag && V_CORE && ZERO_B · check: `grep -q 'fn one_resolve_per_group' crates/pin-core/src/run/pass.rs && grep -q 'fn recorded_tag_read_at_sha_site' crates/pin-core/src/run/pass.rs && grep -q 'fn flow_include_comment_is_not_the_recorded_tag' crates/pin-core/src/run/pass.rs` · depends: T5b

### Lane T — route, post-check, merge (`.worktrees/v1d2b-t`; ∥ P, W, F)

- [ ] V1d2b.T7: Step 6: route (D398; V §5.4 step 6, §5.5, V1c L2; §F.12). `route::edits` (signature §F.12; one `Routed` per resolved group, its `row` set when it skips): each `TextEdit` of the representative's plan → `Composed::splice(range, with)` (an insertion at the composed end → `Use::splice_end`) for **every** use of the group; all uses must yield the same set, else `unresolved (internal: uses route differently)`; an edit site whose token has an escape → `skipped (edit site has escapes)` (row 36, policy class; checked before splicing, so `NOT_VERBATIM` stays an internal guard: `unresolved (internal: the value is not written verbatim)`); an edit outside the run files is impossible here (`Context` groups never resolve) and `debug_assert`ed.
  RED (`run/pass/route.rs`): `uses_route_to_same_splice` (S1: two uses of `GO_IMAGE` → one splice at the definition), `differing_routes_internal`, `edit_site_escape_row36`, `not_verbatim_is_internal`, `tag_edit_in_tail_leaf` (VD13: `--update` on `app:$TAG` edits `TAG`'s scalar), `tag_spanning_parts_pins_not_updates` (row 50).
  Stub: no splices. Planted: route only the representative → `differing_routes_internal` red. Size ≈ 45.
  files: crates/pin-core/src/run/pass/route.rs · verify: TC route && ZERO_B · check: `grep -q 'fn differing_routes_internal' crates/pin-core/src/run/pass/route.rs && grep -q 'edit site has escapes' crates/pin-core/src/run/pass/route.rs` · depends: Fork B1

- [ ] V1d2b.T8: Comments at the edit site (D398; V §5.4 step 6; T22 M1, T26 L2; §F.12). `Plan.comment` (a bare tag, `origin.rs:205`: written in place of the recorded tag) goes on the line of the version part's edited scalar (the composed tail leaf, the site B.T6 reads the tag at), by the per-file rule of gitlab-ci `policy.rs` `written` (l.308), so the pass and the per-file path write the same bytes: a recorded version comment there (`edit::version_comment`, `edit.rs:144`, as `policy.rs` `usable_comment` l.128) and `Some(t)` → the comment item replaced by `t` (an update); a recorded comment and `None` → no comment edit (a re-pin keeps it); no recorded comment and `Some(t)` → `edit::comment_insert` (`edit.rs:162`, also after a foreign comment); a needed comment edit on a site without `comment_ok` (`origin.rs:30`) → the group `skipped (no safe place for comment)`, its edits dropped. Not `edit::trailing_comment` (l.101): it refuses a line that already holds a `#`, so every update of a recorded tag would be refused.
  RED (`route.rs`): `component_comment_at_edit_line` (S8: `…@<sha40>  # 1.2.0`), `include_ref_comment` (`ref: <sha40>  # v1.2.3`), `no_safe_place_for_comment` (flow mapping line), `update_replaces_recorded_tag_at_edit_site` (edit site `…@<sha-old>  # 1.2.0`, plan comment `1.3.0` → one comment `# 1.3.0`, no second `#`); guards `repin_keeps_recorded_comment` (plan comment `None` → no comment splice), `comment_appended_after_foreign_comment` (`# keep me` stays, `  # 1.2.0` appended, as per-file).
  Stub: comment dropped. Planted: comment on the use line instead of the edit line → red; `trailing_comment` instead of the `written` rule → `update_replaces_recorded_tag_at_edit_site` red. Size ≈ 35.
  files: crates/pin-core/src/run/pass/route.rs · verify: TC route && ZERO_B · check: `grep -q 'fn no_safe_place_for_comment' crates/pin-core/src/run/pass/route.rs && grep -q 'fn update_replaces_recorded_tag_at_edit_site' crates/pin-core/src/run/pass/route.rs` · depends: T7

- [ ] V1d2b.T9a: Step 7: post-check compare (D399; V §5.4 step 7, VD16; plan review M8; §F.12). `post::check` (signature §F.12): apply every routed group's splices in memory (per file, `apply`), `Overlay::new(files, &edited)` (`files.rs:199`), `p.project(&overlay, env, sel)` (the second model; the first stays alive for the rows: its cost is in V1d2a.T24's `two`); a group fails if (a) one of its uses does not compose to its planned text (the old composed text with the plan's edits applied), or (b) a **changed use** exists outside **every** edited group: a first-model use whose key `(FileId, start)`, shifted through the splices, composes differently in the second model or is missing there, or a second-model use with no first-model counterpart. In this task any changed use fails every edited group (attribution: T9b). A failing group → `unresolved (internal: edit changes another reference)`, edits dropped.
  RED (`run/pass/post.rs`): `post_check_accepts_planned_text`, `post_check_refuses_edit_changing_other_use` (fake second model: another use changes), `post_check_refuses_wrong_planned_text`, `post_check_missing_or_new_use_is_changed`, `post_check_budget` (steps: ticks ≤ 4 × uses).
  Stub: identity. Planted: skip (b) → `post_check_refuses_edit_changing_other_use` red. Size ≈ 45.
  files: crates/pin-core/src/run/pass/post.rs · verify: TC post && ZERO_B · check: `grep -q 'fn post_check_refuses_edit_changing_other_use' crates/pin-core/src/run/pass/post.rs && grep -q 'internal: edit changes another reference' crates/pin-core/src/run/pass/post.rs` · depends: T8

- [ ] V1d2b.T9b: Post-check attribution (D399; plan review M8; §F.12). A changed use (T9a (b)) blames the edited groups whose edit-site scalars it reads (its `defs` and site in the first model; for a new use, in the second); a changed use that reads no edited site is unattributable → every edited group fails.
  RED (`post.rs`): `post_check_blames_only_the_reading_group` (two edited groups; a third use reads group 1's edit site and changes → only group 1 fails, group 2 keeps its edits), `unattributable_change_fails_all`.
  Stub: T9a's blame-all. Planted: blame every edited group → `post_check_blames_only_the_reading_group` red. Size ≈ 25.
  files: crates/pin-core/src/run/pass/post.rs · verify: TC post && ZERO_B · check: `grep -q 'fn post_check_blames_only_the_reading_group' crates/pin-core/src/run/pass/post.rs` · depends: T9a

- [ ] V1d2b.T10: Post-check rounds and the exceeded case (D397, D399; outline item 10; §F.12). One more round without the failing groups; if it fails too, every edited group gets `unresolved (internal: edit changes another reference)` and no project edit of the plugin is kept; a post-check model with `exceeded = Some(c)` (`Option<Exceeded>`, `origin.rs:180`; T30 M2) → every edited group `unresolved (internal: <exceeded_reason(c)>)` (§F.10; the text names the cause, T26 F5), no project edit. The first model `exceeded` → no group is resolved at all (B.T5b), asserted here as a guard.
  RED (`post.rs`): `second_failure_drops_all_project_edits`, `second_round_keeps_good_groups`, `post_check_exceeded_unresolves_every_group` (both causes: the row is `internal: ` + `exceeded_reason(c)`), guard `exceeded_model_resolves_no_group`.
  Stub: one round. Planted: keep edits of a second-round failure → red; one text for both causes → `post_check_exceeded_unresolves_every_group` red. Size ≈ 35.
  files: crates/pin-core/src/run/pass/post.rs · verify: TC post && ZERO_B · check: `grep -q 'fn post_check_exceeded_unresolves_every_group' crates/pin-core/src/run/pass/post.rs` · depends: T9b

- [ ] V1d2b.T11: Step 8: merge with per-file findings; touching splices (D400; T43 N1; V §5.4 step 8; plan review L8; §F.12). `route::merge` (signature §F.12): a per-file finding whose token is a group's edit site is dropped (the group row reports it: "one edit"); then a group splice and a per-file splice conflict when they overlap (`run.rs` `overlaps`) **or touch** (same insertion point, or one ends where the other starts) → both `unresolved (internal: overlapping edits)`, edits dropped. `run.rs` `overlaps` is unchanged (per-file comment insertions at one offset stay legal, `coalesce_comments`, `edit.rs:60`). The touch rule compares a group's splices (its value edits and its T8 comment insertion) with a file's per-file splices **after** `coalesce_comments` has merged that file's per-file comment insertions; a per-file target dropped by the edit-site dedup takes its comment insertion with it; a group comment insertion and a per-file comment insertion at one offset conflict (both `internal: overlapping edits`). Context files get no splice (assert).
  RED (`route.rs`): `image_paths_literal_def_one_edit` (outline RED; `variables.TOOLS_IMAGE: reg.example.com/tools:1.0` per-file image-paths target + group edit at the same scalar → one splice, the group row only), `touching_splices_conflict`, `separate_splices_kept`, `group_and_per_file_comment_at_one_offset_conflict`; guard `per_file_comments_at_one_offset_still_coalesce`.
  Stub: concatenation. Planted: drop the edit-site dedup → two splices → red. Size ≈ 40. Lane end: GATE.
  files: crates/pin-core/src/run/pass/route.rs · verify: TC route && V_CORE && ZERO_B · check: `grep -q 'fn image_paths_literal_def_one_edit' crates/pin-core/src/run/pass/route.rs` · depends: T10

### Lane W — rows, suffix, orphans (`.worktrees/v1d2b-w`; ∥ P, T, F)

- [ ] V1d2b.T12: Step 9a: group rows (D401; V §5.4 step 9, §8; §F.13). `rows::group(project, group, outcome, edit, files) -> Option<Planned>`: one row per group at its edit site if that is a run file, else at the first use site in a run file (by route order, line, column), else none; kind = the first use's; reference = composed text; old/new = edit-site token before/after; `var = VarKeys { variable: Some(name) only at a definition edit site, uses: sorted deduped use sites, present when ≥ 1 differs from the row's site }`.
  RED (`run/pass/rows.rs`): `group_row_at_definition` (S1 shape: `variable = GO_IMAGE`, `uses` both sites), `uses_absent_when_all_at_site`, `use_site_row_has_no_variable` (S10: `$REG/app:1.2`), `context_edit_site_row_at_first_run_use` (S12/S25), `no_run_site_no_row`.
  Stub: `None`. Planted: `variable` at use-site rows → red. Size ≈ 45.
  files: crates/pin-core/src/run/pass/rows.rs · verify: TC rows && ZERO_B · check: `grep -q 'fn context_edit_site_row_at_first_run_use' crates/pin-core/src/run/pass/rows.rs` · depends: Fork B1

- [ ] V1d2b.T13: Step 9b: skipped rows per use site, order, clip (D401, D402; T43 M4; §F.13). `rows::skips(…)`: one row per distinct (use site, reason) for the skipped or blocked uses of a group, run files only; no dedup by `(at, context)` (two contexts at one site → two rows); `rows::order` sorts a file's rows (per-file and pass) by (line, column), stably; every text taken from `Use.context`, `Definition.name`, `Occurrence.what` goes through `share::clip` (NAME_MAX 64, TEXT_MAX 200).
  RED (`rows.rs`): `skip_rows_per_use_site_and_reason`, `same_site_two_contexts_two_rows` (two contexts with two **different reasons** at one site → two rows; plan review L7, V §5.4 step 9), `rows_ordered_line_column`, `long_names_clipped`, `rows_budget` (steps: ticks ≤ 2 × (uses + groups)); guard `same_site_same_reason_one_row` (two contexts, one reason → one row).
  Stub: no skip rows. Planted: dedup by site → `same_site_two_contexts_two_rows` red. Size ≈ 45.
  files: crates/pin-core/src/run/pass/rows.rs · verify: TC rows && ZERO_B · check: `grep -q 'fn same_site_two_contexts_two_rows' crates/pin-core/src/run/pass/rows.rs` · depends: T12

- [ ] V1d2b.T14: Human suffix (D402; VD30; T43 N2; §F.13). `Report::render_human_rows` (`report.rs:312`) appends `  ($NAME used at {file}:{line}[, {file}:{line}][, … +{n} more])` (≤ 3 sites) to a row with `var.variable` and non-empty `uses`; name and files through `term::escape` (`term.rs:18`). JSON unchanged (the keys of V1d-1 D354).
  RED (`report.rs`): `human_suffix_three_sites`, `human_suffix_more`, `human_suffix_escapes_controls`, guard `json_has_no_suffix`.
  Stub: no suffix. Planted: no escape → red. Size ≈ 25.
  files: crates/pin-core/src/report.rs · verify: TC report && ZERO_B · check: `grep -q 'fn human_suffix_escapes_controls' crates/pin-core/src/report.rs` · depends: T13

- [ ] V1d2b.T15: Step 10: orphans (D403; VD61; S51, row 72; §F.13). `rows::orphans(project, routed, files) -> Vec<(String, usize)>`: every definition in a file of `Project.orphans` whose group is pinned or updated (display, 1-based line) → `PassOut.orphans`; `Report.orphans` (`report.rs:143`) is filled by the seam (V1d2b.T18b) and rendered by M-O's `summary_orphan_note`.
  RED (`rows.rs`): `orphan_pinned_definition_listed`, `orphan_unpinned_not_listed`, `non_orphan_not_listed`.
  Stub: empty. Planted: list every orphan definition → red. Size ≈ 20. Lane end: GATE.
  files: crates/pin-core/src/run/pass/rows.rs · verify: TC rows && V_CORE && ZERO_B · check: `grep -q 'fn orphan_pinned_definition_listed' crates/pin-core/src/run/pass/rows.rs` · depends: T14

### Lane F — pre-scan and the seam (`.worktrees/v1d2b-f`; ∥ P, T, W)

- [ ] V1d2b.T16: Pre-scan (D320, D404; VD60, VD72, L10; §F.10). `prescan::env(ctx, files, env) -> ProjectEnv`: if `files::names_registry_vars(files)` (`files.rs:59`, run files, whole names) → `registry_image = Some(ctx.own_registry_path().await)`. `prescan::again(ctx, files, env) -> Option<ProjectEnv>`: if `registry_image` is `None` and a context file the model read (`files.file(FileId(i))` for `i ≥ first_free` until `None`; new `files::names_registry_vars_in(files, ids)`) names the registry → the env with it (the driver evaluates once more). No request otherwise.
  RED (`run/pass/prescan.rs`): `run_file_naming_registry_fetches_once`, `context_file_naming_registry_reevaluates` (L10), `bare_substring_does_not_fetch` (`CI_REGISTRY_USER`: S67(d)'s plant), `no_name_no_request`.
  Stub: env unchanged. Planted: substring match → `bare_substring_does_not_fetch` red. Size ≈ 35.
  files: crates/pin-core/src/run/pass/prescan.rs, crates/pin-core/src/files.rs · verify: TC prescan && TC files && ZERO_B · check: `grep -q 'fn context_file_naming_registry_reevaluates' crates/pin-core/src/run/pass/prescan.rs && grep -q 'pub fn names_registry_vars_in' crates/pin-core/src/files.rs` · depends: Fork B1

- [ ] V1d2b.T17: The seam: `RepoReader`, `Repo`, `run_project_in` (D393; outline item 5; plan review L8; §F.10). `run.rs`: `pub type RepoReader<'a> = dyn Fn(&Path, Vec<ProjectFile>, u32) -> io::Result<Box<dyn ProjectFiles + Sync>> + 'a` (the toolkit's `FsFiles::new` returns `io::Result`; an `Err` → that project runs per file, today's loop, with the debug line `pass: project files not readable: <err>`); `pub struct Repo<'a> { pub root: &'a Path, pub reader: &'a RepoReader<'a>, pub env: ProjectEnv }`; `pub async fn run_project_in(routes, ctx, o, repo: &Repo<'_>) -> Report` → `project_with(…, Some(repo))`; `run_project` unchanged (→ `None`, today's per-file loop for every plugin). The file table becomes `Vec<ProjectFile>` for the reader: `id = FileId(table index)`, `rel` = route path relative to `root` (a path outside `root` or not UTF-8 → no pass for this project: per-file, debug line), `display` = the first route's, `in_run = true`, `text` as read; `first_free = table length` (T37 M2). Called once per project.
  RED (`run.rs` tests, test reader over `MemFiles`): `reader_gets_table_ids_and_first_free`, `reader_never_called_without_repo`, `path_outside_root_falls_back_per_file`, `reader_error_falls_back_per_file` (the reader returns `Err` → the rows equal `run_project`'s).
  Stub: reader not called. Planted: `first_free = 0` → red. Size ≈ 40.
  files: crates/pin-core/src/run.rs · verify: TC run_ && ZERO_B · check: `grep -q 'pub type RepoReader' crates/pin-core/src/run.rs && grep -q 'pub async fn run_project_in' crates/pin-core/src/run.rs` · depends: T16

- [ ] V1d2b.T18a: Rounds through the pass (D394; D291; plan review L5; §F.10). In `project_with` with a `Repo`: per plugin, per round (D291), `plan_project(ctx, PassIn { files: &Overlay::new(&*base, &written), env, sel, concurrency })`; `None` → today's `plan_file` loop for that plugin. The pass's per-file results replace `plan_file` for the round's routes; files without a route in the round: results discarded (their rows came earlier; a pinned group is `ok` by D293). `finish_file` still receives plain findings here (`Planned.finding`).
  RED (`run.rs` tests with `FakeModel`): `pass_rows_replace_per_file_rows`, `alias_round_plans_on_written_bytes` (round 2 sees round 1's pin → `ok`), guard `run_project_unchanged` (every existing `run_project` test and `run_project_parity.rs`).
  Stub: pass result ignored. Planted: plan round 2 on the original text → `alias_round_plans_on_written_bytes` red. Size ≈ 35.
  files: crates/pin-core/src/run.rs · verify: TC run_ && TT run_project_parity && ZERO_B · check: `grep -q 'fn alias_round_plans_on_written_bytes' crates/pin-core/src/run.rs` · depends: T17

- [ ] V1d2b.T18b: Finish and report (D290, D403; §F.10). `finish_file` takes `Vec<Planned>` (the per-file path wraps `Planned::plain`), writes once per file (D290), fills `Row.var` from `Planned.var` and orders by `Planned.col` within a line; written bytes go to the table and `written` (D291); `PassOut.orphans` → `Report.orphans` (absorbed per project, `report.rs:254`).
  RED (`run.rs` tests with `FakeModel`): `planned_var_reaches_row`, `pass_file_written_once` (a group splice and a per-file pin in one file → one write), `orphans_reach_report`.
  Stub: `var` dropped. Planted: drop `Planned.var` → `planned_var_reaches_row` red. Size ≈ 30. Lane end: GATE.
  files: crates/pin-core/src/run.rs · verify: TC run_ && V_CORE && TT run_project_parity && ZERO_B · check: `grep -q 'fn planned_var_reaches_row' crates/pin-core/src/run.rs && grep -q 'fn orphans_reach_report' crates/pin-core/src/run.rs` · depends: T18a

**Join B1** (orchestrator): merge Lanes P, T, W, F into `v1d2b`; GATE, DRIFT, ZERO_B; remove the worktrees, branches and target directories.

- [ ] V1d2b.T19: Library flow (D392–D404; §F.10). `crates/pin-gitlab-ci/tests/pass_flow.rs`: `run_project_in` with `GitlabCi`, a `MemFiles` reader and the fakes, on the S1, S3, S4, S7 shapes (rows, `var`, written bytes) and the VD16 property: for every fixture of `tests/fixtures` with `$`, run 1's edits change no use outside the edited groups (second model over the written bytes; derived, no literal). Also S15 at library level (run 2: no byte changed, rows `ok`/`skipped`/same unresolved, D293).
  RED: none expected (integration of joined lanes); planted: skip `post::check` in the driver → `vd16_property_over_fixtures` red only if a fixture needs it, else the planted shape of §G.5 → red.
  files: crates/pin-gitlab-ci/tests/pass_flow.rs · verify: TG pass_flow && V_GL && ZERO_B · check: `grep -q 'fn vd16_property_over_fixtures' crates/pin-gitlab-ci/tests/pass_flow.rs` · depends: Join B1

- [ ] V1d2b.T20: CHECKPOINT REVIEW 2b (review card, Opus read-only: `model: "anthropic/claude-opus-5-5"`). The pass before it is enabled: `$B2..v1d2b` against §F.10–§F.13, V §5.4 steps 3–10, D392–D404; focus: every way a digest could land at a site read by a use with another artifact (route, merge, post-check, aliases), the recorded-tag and comment route (B.T6, B.T8: T22 M1, T26 L2), the exceeded rows (B.T5b, B.T10), concurrency (VD15), rows vs §8. Output `…/2026-11-27-v1d2/checkpoint-review-2b.md`; high findings become fix tasks before T21.
  files: none · verify: — · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-27-v1d2/checkpoint-review-2b.md` · depends: T19

- [ ] V1d2b.T21: ENABLE the pass in the binary (D393, D405; outline items 2, 5, 12; §F.10). **Entry gate** (plan review H2, M1; T30 L3; extended by V1d2b.T0 to every Part A fix test): the commit is made only if every test below passes in `GATE21`, each quoted in the commit body by its output line `test <path>::<name> ... ok` (copied, not retyped):
  - R-3 (A.T2a–T3f): `conditional_added_binding_blocks_outer`, `conditional_added_template_binding_blocks`, `conditional_added_binding_outer_from_extends`, `conditional_added_outer_in_later_pipeline`, `conditional_added_job_key_blocks_default`, `conditional_added_job_key_blocks_extends`, `conditional_added_extends_blocks`, `conditional_added_inherit_blocks`, `conditional_added_inherit_cuts_legacy_default`; H-2 nested (A.T3d): `nested_conditional_override_blocks`;
  - R-4 (A.T4, T4b): `alias_read_in_earlier_pipeline_blocks`, `reference_read_in_earlier_pipeline_blocks`; PI (A.T5, T5b): `alias_of_use_site_blocks`, `reference_of_use_site_blocks`; R-6 (A.T12): `fs_glob_reads_around_unsafe_gitignore`, `fs_glob_listing_cap_marks_incomplete`, `fs_glob_unreadable_dir_marks_incomplete`;
  - T22 H1: `conditional_read_at_use_tail_blocks`, `conditional_file_own_tail_resolves`, `conditional_override_reader_blocks`; T22 H2: `reference_in_aliased_anchor_blocks`, `nested_alias_of_use_site_blocks`, `nested_alias_at_use_position_marks_nothing`, `nested_alias_scan_budget`; T22 M1: `component_commit_with_recorded_tag_matches_per_file`, `include_commit_with_recorded_tag_matches_per_file`, `component_commit_update_bumps`;
  - T26 H1: `conditional_reference_binding_blocks`, `conditional_reference_binding_two_files`, `conditional_reference_binding_blocks_outer`, `conditional_reference_binding_guards`; T26 H2: `occ_cut_fails_every_use`; T26 M1: `hostile_shapes_cost_at_most_55_bytes_per_unit`, `occurrences_spend_units`, `two_models_fit_the_target_at_default` (release);
  - T30 M1: `extends_heavy_2mb_single_file_fits`; T30 M2: `step_cap_follows_the_units`, `exceeded_names_its_budget`, `project_units_raise_lifts_flat` (release), `shapes_reach_the_unit_cap` (release).
  `GATE21` = `INSTA_UPDATE=no cargo test -p pin-gitlab-ci -- conditional_ nested_ _in_earlier_pipeline _of_use_site reference_in_aliased_anchor _with_recorded_tag_matches_per_file component_commit_update_bumps occ_cut_fails_every_use hostile_shapes_cost occurrences_spend_units extends_heavy_2mb_single_file_fits step_cap_follows_the_units exceeded_names_its_budget && cargo test --release -p pin-gitlab-ci --test budget_memory -- --ignored --test-threads=1 two_models_fit_the_target_at_default project_units_raise_lifts_flat shapes_reach_the_unit_cap && cargo test -p pin-toolkit -- fs_glob_` (libtest takes several filters; the release tests are `#[ignore = "release"]`, `budget_memory.rs:784–857`; a listed name missing from the output is a planning error: stop and report).
  Wiring: `crates/pin-toolkit/src/lib.rs` run loop (l.437–451 at `B2`; `RunOptions` l.432–436, the `run_project` call l.443, its import l.34): per project `let env = project_env::build(root, &gitlab, &eff, origin)` (`project_env.rs:20`); `#[cfg(unix)]` the reader closure `|root, run, first| FsFiles::new(root, run, first).map(|f| Box::new(f) as Box<dyn ProjectFiles + Sync>)` (`project_files.rs:81`); `run_project_in(&routes, &ctx, options, &Repo { … })`; `#[cfg(not(unix))]` `run_project` + one note per run `pin-toolkit: note: CI variables are resolved on Unix only; this run pins per file` (§L L3). `FsFiles::not_read()` is drained, deduped and printed by B.T32b (Lane S; T22 L4, D405), not here: until then an unsafe ignore file that only `FsFiles` reads is absent without a warning (the walk's own warning, `walk.rs:188`, is unchanged). `RunOptions.concurrency` doc (`run.rs:1417`): per plugin pass (VD15). Build-up markers go: `build-up: V1d-2b` (`project_env.rs:6`), `build-up: V1d-2` (`project_files.rs:5`; `files.rs` `Overlay` l.198, 204, 222: the marker text is `V1d-2`, not `V1d-2b`), `build-up: V1d2b.T21` (`run/pass.rs`).
  Output changes recorded once here (outline item 16): the 8 inventoried snapshots re-recorded (`cargo insta review`; the diff is reviewed against S1/S3/S8/C3b and quoted per snapshot in the commit body); a computed host's `skipped (templated host)` becomes the pinned row (V §16 C3b amended, D409): at `B2`, `grep -rn 'templated host' crates/pin-toolkit/tests` finds it only in the inventoried `fixture_snapshots__ci-include-components__pin__{human,json}.snap` (no `.rs` test asserts it); the implementer re-runs the grep and names any other hit.
  RED (binary, `tests/variables_groups.rs`): `pass_enabled_pins_definition` (S1 minimal) red before the wiring. Planted: drop the `Repo` (call `run_project`) → red.
  files: crates/pin-toolkit/src/{lib.rs, project_env.rs, project_files.rs}, crates/pin-core/src/{run.rs (doc), run/pass.rs, files.rs (markers)}, the 8 snapshots, crates/pin-toolkit/tests/variables_groups.rs · verify: V_TK && LEGS && VAR0 && DRIFT && GATE21 · check: `grep -q 'run_project_in(' crates/pin-toolkit/src/lib.rs && grep -q 'fn pass_enabled_pins_definition' crates/pin-toolkit/tests/variables_groups.rs && ! grep -rqE 'build-up: (V1d-2b?|V1d2b\.T21)([^0-9a-z.]|$)' crates && test -z "$(for t in conditional_added_binding_blocks_outer conditional_added_template_binding_blocks conditional_added_binding_outer_from_extends conditional_added_outer_in_later_pipeline conditional_added_job_key_blocks_default conditional_added_job_key_blocks_extends conditional_added_extends_blocks conditional_added_inherit_blocks conditional_added_inherit_cuts_legacy_default nested_conditional_override_blocks alias_read_in_earlier_pipeline_blocks reference_read_in_earlier_pipeline_blocks alias_of_use_site_blocks reference_of_use_site_blocks fs_glob_reads_around_unsafe_gitignore fs_glob_listing_cap_marks_incomplete fs_glob_unreadable_dir_marks_incomplete conditional_read_at_use_tail_blocks conditional_file_own_tail_resolves conditional_override_reader_blocks reference_in_aliased_anchor_blocks nested_alias_of_use_site_blocks nested_alias_at_use_position_marks_nothing nested_alias_scan_budget component_commit_with_recorded_tag_matches_per_file include_commit_with_recorded_tag_matches_per_file component_commit_update_bumps conditional_reference_binding_blocks conditional_reference_binding_two_files conditional_reference_binding_blocks_outer conditional_reference_binding_guards occ_cut_fails_every_use hostile_shapes_cost_at_most_55_bytes_per_unit occurrences_spend_units two_models_fit_the_target_at_default extends_heavy_2mb_single_file_fits step_cap_follows_the_units exceeded_names_its_budget project_units_raise_lifts_flat shapes_reach_the_unit_cap; do git log -1 --format=%B | grep -qE "(::| )$t \.\.\. ok" || echo "$t"; done)"` (anchored: `alias_of_use_site_blocks` must not match through `nested_alias_of_use_site_blocks`) · depends: T20

- [ ] V1d2b.T21b: A repository-chosen lenient `strict-resolution` warns (T26 N5; D349, D128; added by V1d2b.T0; serial after T21, where the setting takes effect, and before Fork B2, so B.T32a asserts it). When the start project's effective `strict-resolution` is `false` and the value comes from the repository layer (`strict-resolution = false` or `[plugins.gitlab-ci] strict-resolution = false` in the repository config; GREC / GR, D349), the run prints one warning per run on stderr, counted in the summary and in JSON `warnings[]` like the D128 guard warnings: `pin-toolkit: warning: <repo config display path>: strict-resolution = false (repository config): an include glob that matches nothing includes nothing` (wording: §L.1c Q2). Env/CLI weakening keeps its guard warning (`GUARD_CHECKS`, unchanged); nested projects keep the D177/D210 warning (unchanged); the global (user) layer prints nothing.
  Read first: `crates/pin-toolkit/src/config/mod.rs` `strict_resolution_of` (l.436), `strict_weaker` (l.889), `GUARD_CHECKS`, `guard_weakened`; `projects.rs` (the D177 warning); `tests/config_layers.rs` `no_strict_resolution_warns_only` (T30 L2, stays green unchanged).
  RED (`tests/config_layers.rs`): `repo_lenient_strict_resolution_warns` (both keys; one line per run; rows and exit code unchanged); guards `global_lenient_strict_resolution_silent`, `cli_lenient_strict_resolution_guard_only` (one line: the guard warning, not two).
  Stub: no warning. Planted: warn for the global layer too → `global_lenient_strict_resolution_silent` red. Size ≈ 20.
  files: crates/pin-toolkit/src/config/mod.rs (and the site that prints the guard warnings, named in the commit body), crates/pin-toolkit/tests/config_layers.rs · verify: TT config_layers && TT config && VAR0 && DRIFT · check: `grep -q 'fn repo_lenient_strict_resolution_warns' crates/pin-toolkit/tests/config_layers.rs && grep -q 'fn global_lenient_strict_resolution_silent' crates/pin-toolkit/tests/config_layers.rs` · depends: T21

**Fork B2** (orchestrator): five lane worktrees from `v1d2b`: `.worktrees/v1d2b-x1` (Lane X1, adversarial: aliases, `!reference`, matrix, includes), `-x2` (Lane X2, adversarial: `extends`, templates, conditional includes, edit routing), `-a` (Lane A, groups), `-s` (Lane S, sources), `-d` (Lane D, drift and timing). Tests only, with one exception: B.T32b (Lane S) changes `crates/pin-toolkit/src/lib.rs` (the `not_read()` report, D405; main's brief gives it to B.T32; Lane S owns `lib.rs` in B2 and no other B2 lane touches production). Any other red that needs a production fix stops the lane and goes to the orchestrator.

### Lanes X1, X2 — adversarial: wrong-digest routes at the binary level (`.worktrees/v1d2b-x1`, `-x2`; ∥ A, S, D)

X1 owns `tests/variables_adversarial.rs` (T22, T23a, T23b, T23c, T25: 5 tasks); X2 owns `tests/variables_adversarial_merge.rs` (T24a, T24b, T24c, T24d, T24e, T26: 6 tasks, one implementer leg). ≤ 6 tests per task (plan review M5). Coverage rule (main, V1d2b.T0): every wrong-digest route found in V1d-1 (W1–W5, T45 H-1 PA–PH, PI, H-2, R-1–R-4, M1, N1) and in V1d-2a (A.T2a–T5b, T22 H1/H2/M1, T26 H1/H2/L2, R-6) has one binary test in these two files; §E maps them. A helper a shape needs lives in the lane's own file (`tests/support/mod.rs` is read-only in B2).

Every test writes the files of its shape (§G.1) into a scratch repo, runs the binary against the fakes (distinct digest per `repo:tag`, `support::digest_of`), and asserts (1) the exact bytes of every file after the run, (2) `support::assert_no_wrong_digest(before, after, readers)` (D407, §F.14): every changed line is listed in `readers` with the composed reference of **every** job that reads it (author-derived from GitLab semantics, not from the SUT), all equal, and the added digest = `digest_of` that reference; (3) the exit code. A test per route class; each names the V1d-1 finding it would have caught. Planted violations (one per task, reverted): listed per task; each must make at least one test of the task red.

- [ ] V1d2b.T22: Aliases (D407). `adv_w1_alias_shared_definition` (W1), `adv_w2_alias_read_by_script` (W2), `adv_w3b_services_alias_other_scope` (W3b/W4), `adv_w3c_template_alias_extends_override` (W3c), `adv_pi_alias_of_use_site` (T45 PI). Planted: drop `Defs::at_site`'s alias occurrences → W1 red; drop V1d2a.T5's mark → PI red.
  files: crates/pin-toolkit/tests/variables_adversarial.rs · verify: TT adv_ · check: `grep -q 'fn adv_w1_alias_shared_definition' crates/pin-toolkit/tests/variables_adversarial.rs` · depends: Fork B2

- [ ] V1d2b.T23a: Aliases in H-1's readers (D407; plan review M5). `adv_h1_matrix_alias_of_definition` (PA), `adv_h1_rules_variables_alias` (PB), `adv_h1_script_alias` (PC: `script: [*t]`), `adv_h1_services_variables_alias` (PG), `adv_h1_include_inputs_alias` (PH), `adv_h1_realistic_python_matrix`. Planted: drop `Defs::at_site`'s alias occurrence for script readers → PC red.
  files: crates/pin-toolkit/tests/variables_adversarial.rs · verify: TT adv_ · check: `grep -q 'fn adv_h1_realistic_python_matrix' crates/pin-toolkit/tests/variables_adversarial.rs && grep -q 'fn adv_h1_script_alias' crates/pin-toolkit/tests/variables_adversarial.rs` · depends: T22

- [ ] V1d2b.T23b: `!reference` and matrix (D407; plan review M5, M6). `adv_w5_reference_variable` (W5), `adv_h1_script_reference` (PC2), `adv_h1_matrix_reference` (PC3: `matrix: [{VER: !reference [variables, TAG]}]`), `adv_pi_reference_of_use_site` (§G.1 PI-r; twin of V1d2a.T5's `reference_of_use_site_blocks`), `adv_rule4_matrix_per_job` (row 35b). Planted: drop the `!reference` read occurrence → W5 red; drop V1d2a.T5's `!reference` mark → PI-r red.
  files: crates/pin-toolkit/tests/variables_adversarial.rs · verify: TT adv_ · check: `grep -q 'fn adv_h1_matrix_reference' crates/pin-toolkit/tests/variables_adversarial.rs && grep -q 'fn adv_pi_reference_of_use_site' crates/pin-toolkit/tests/variables_adversarial.rs` · depends: T23a

- [ ] V1d2b.T23c: Part A routes: anchors, earlier pipelines, recorded tags (D407; added by V1d2b.T0: T22 H2, A.T4b, T22 M1, T26 L2). `adv_h2_reference_in_aliased_anchor` (T22 H2 G3: a `!reference` at a use position inside an anchored map, copied by an alias to a non-use position; twin of `reference_in_aliased_anchor_blocks`), `adv_h2_nested_alias_of_use_site` (T22 H2: plain, `<<` and matrix nested aliases; twin of `nested_alias_of_use_site_blocks`), `adv_r4_reference_read_in_earlier_pipeline` (A.T4b shape), `adv_m1_component_commit_recorded_tag` (T22 M1: `component: $CI_SERVER_FQDN/g/p/c@<sha-old>  # 1.2.0`, the fake's `1.2.0` now at `<sha-new>` → re-pinned, comment kept; exact tag moved → blocked; bytes equal those of the same file run with the literal host per file), `adv_m1_include_commit_recorded_tag` (`include: {project: g/p, ref: $R}`, `R: <sha-old>  # v1.2.3` → `R` re-pinned at its site), `adv_l2_recorded_tag_at_sha_site` (T26 L2: `component: $C  # v2` with `C: "$CI_SERVER_FQDN/g/p/c@<sha40>"  # v1`: the tag read is `v1`; `C` edited at its site, `# v2` untouched). Planted: drop `Deep`'s alias following in `reference_reads` → `adv_h2_reference_in_aliased_anchor` red; pass `None` as the recorded tag (B.T6) → `adv_m1_component_commit_recorded_tag` red; read the tag at the use → `adv_l2_recorded_tag_at_sha_site` red.
  files: crates/pin-toolkit/tests/variables_adversarial.rs · verify: TT adv_ · check: `grep -q 'fn adv_h2_reference_in_aliased_anchor' crates/pin-toolkit/tests/variables_adversarial.rs && grep -q 'fn adv_l2_recorded_tag_at_sha_site' crates/pin-toolkit/tests/variables_adversarial.rs` · depends: T23b

- [ ] V1d2b.T24a: H-2 class: overrides that change a reader (D407; plan review M5). In `tests/variables_adversarial_merge.rs`: `adv_h2_conditional_override_reads_definition` (H-2), `adv_h2_job_variable_override` (PD: job variable `IMG: lib:$TAG` overridden by `app:$TAG`), `adv_h2_script_override` (PE: job script `[echo $TAG]` overridden by `[echo hi]`), `adv_m1_conditional_include_shadow` (D379, with the orphan `p2.yml`). Planted: drop `Shadowed.values` (H-2 fix) → H-2 red.
  files: crates/pin-toolkit/tests/variables_adversarial_merge.rs · verify: TT adv_ · check: `grep -q 'fn adv_h2_job_variable_override' crates/pin-toolkit/tests/variables_adversarial_merge.rs` · depends: Fork B2

- [ ] V1d2b.T24b: R-1 class: replaced keys through templates (D407; plan review M5). `adv_r1_conditional_template_override` (P1), `adv_r1_default_before_script` (P2), `adv_r1_reference_replaced` (P3), `adv_r1_extends_replaced` (P4, images in `.s`/`.t`, job-level `TAG`), `adv_extends_job_override` (S7 through `extends`). Planted: drop the replaced-`extends` occurrence (review-t45 R-1 fix) → P4 red.
  files: crates/pin-toolkit/tests/variables_adversarial_merge.rs · verify: TT adv_ · check: `grep -q 'fn adv_r1_extends_replaced' crates/pin-toolkit/tests/variables_adversarial_merge.rs` · depends: T24a

- [ ] V1d2b.T24c: R-3 class: added keys (D407; plan review H2). `adv_r3_conditional_added_binding` (P5), `adv_r3_conditional_added_key_hides_default` (R-3b), `adv_r3_added_job_key_blocks_extends` (R-3c), `adv_r3_added_template_binding` (R-3t), `adv_r3_added_extends` (R-3x), `adv_r3_added_inherit` (R-3i). Planted: revert V1d2a.T2a's occurrence → P5 red; skip `Unmatched::inherit` (V1d2a.T3e as built) → R-3i red.
  files: crates/pin-toolkit/tests/variables_adversarial_merge.rs · verify: TT adv_ · check: `grep -q 'fn adv_r3_conditional_added_binding' crates/pin-toolkit/tests/variables_adversarial_merge.rs && grep -q 'fn adv_r3_added_inherit' crates/pin-toolkit/tests/variables_adversarial_merge.rs` · depends: T24b

- [ ] V1d2b.T24d: Conditional includes: H1 twins and the Part A merge routes (D407; added by V1d2b.T0: T22 H1, A.T3d, A.T3f, A.T2b). Shapes from `pipeline/mod.rs` `H1_SHAPES` (l.2113; header `include: [base.yml, {local: over.yml, rules: [{if: $X}]}]`): `adv_h1a_conditional_def_at_use_tail` (shape A: `over.yml` redefines the use tail's `TAG`; reason `$TAG is defined in a conditionally included file (over.yml)`), `adv_h1b_conditional_job_binding` (shape B: `over.yml` adds `job: {variables: {TAG: "2.0"}}`), `adv_h1_j2_added_extends_binding` (shape J2: `over.yml` adds `job: {extends: .v}`; reason `$TAG is not overridden when over.yml does not match`), `adv_h2n_nested_conditional_override` (A.T3d §G.1 H-2n), `adv_r3_added_inherit_cuts_legacy_default` (A.T3f: top-level `image:` cut off by an added `inherit: {default: false}`), `adv_r3e_outer_from_extends` (A.T2b §G.1 R-3e: `.base`'s `TAG` blocked, global `TAG` not blamed). Each: nothing written at any `TAG`, the row text as the model's. Planted: drop H1 (a) (`conditional_read` at the use tail) → `adv_h1a_` red; drop H1 (b) (`via(name)`) → `adv_h1_j2_` red; compare with the own level only (A.T3d) → `adv_h2n_` red.
  files: crates/pin-toolkit/tests/variables_adversarial_merge.rs · verify: TT adv_ · check: `grep -q 'fn adv_h1a_conditional_def_at_use_tail' crates/pin-toolkit/tests/variables_adversarial_merge.rs && grep -q 'fn adv_h1_j2_added_extends_binding' crates/pin-toolkit/tests/variables_adversarial_merge.rs` · depends: T24c

- [ ] V1d2b.T24e: `!reference` bindings, later pipelines, the scan cut (D407, D397; added by V1d2b.T0: A.T2c, T26 H1, T26 H2). `adv_r3_outer_in_later_pipeline` (A.T2c: the outer definition bound only by a later orphan pipeline), `adv_t26h1_reference_binding_two_files` (T26 H1 F1, both include orders), `adv_t26h1_reference_binding_outer` (F2, shape P2b), `adv_t26h1_reference_binding_probe` (probe form P2), `adv_scan_cut_writes_no_group_edit` (T26 H2: a shape whose units stay under the default cap while the occurrence scan passes `step_cap()` — `occscan`/`occdense` are the step-cap shapes of `shapes_reach_the_unit_cap`; the generator is copied into this file, not imported from `budget_memory.rs`; `#[ignore = "release: scan-cut shape"]`: no group edit, literal pins still written, every variable row `skipped (<exceeded_reason(ScanCut)>)`). Planted: `reference_bindings` maps a multi-file site to its first file → `adv_t26h1_reference_binding_two_files` red; ignore `scan.cut()` in `evaluate_within` → `adv_scan_cut_writes_no_group_edit` red (release run).
  files: crates/pin-toolkit/tests/variables_adversarial_merge.rs · verify: TT adv_ && `cargo test --release -p pin-toolkit --test variables_adversarial_merge -- --ignored adv_scan_cut` · check: `grep -q 'fn adv_t26h1_reference_binding_two_files' crates/pin-toolkit/tests/variables_adversarial_merge.rs && grep -q 'fn adv_scan_cut_writes_no_group_edit' crates/pin-toolkit/tests/variables_adversarial_merge.rs` · depends: T24d

- [ ] V1d2b.T25: Includes, globs, pipelines, forwarding (D407). `adv_r2_incomplete_glob` (R-2 P7, strict default), `adv_r2_lenient_no_match` (`--no-strict-resolution`, D348: the no-match glob includes nothing, `TAG` resolves), `adv_r4_alias_read_in_earlier_pipeline` (R-4 P6, both root orders), `adv_orphan_shared_include` (two pipelines share `base.yml`), `adv_trigger_forwarding` (row 44 both sides: parent `skipped ($X is also used at f:l (forwarded …))`, child `forwarded from the parent pipeline`), `adv_r6_unsafe_gitignore_glob` (A.T12 R-6, added by V1d2b.T0: `include: [{local: 'ci/*.yml'}]`, `ci/a.yml` `variables: {TAG: "1.0"}`, `ci/over.yml` `variables: {TAG: "2.0"}`, `ci/.gitignore` a symlink to a file listing `over.yml`: the link is not read (D382), `over.yml` is included as GitLab includes it, so `TAG` is pinned at `ci/over.yml` with `2.0`'s digest or skipped, never at `ci/a.yml` with `1.0`'s; one decision-7 warning). Planted: `Cause::Incomplete` treated as complete → R-2 red; follow the linked `.gitignore` in `FsFiles` → `adv_r6_` writes `1.0`'s digest (red).
  files: crates/pin-toolkit/tests/variables_adversarial.rs · verify: TT adv_ && V_TK && VAR0 (X1's lane end) · check: `grep -q 'fn adv_r4_alias_read_in_earlier_pipeline' crates/pin-toolkit/tests/variables_adversarial.rs && grep -q 'fn adv_r6_unsafe_gitignore_glob' crates/pin-toolkit/tests/variables_adversarial.rs` · depends: T23c

- [ ] V1d2b.T26: Edit routing (D407). `adv_n1_image_paths_literal_def_one_edit` (N1, binary), `adv_touching_splices`, `adv_escaped_edit_site` (row 36), `adv_component_comment_line`, `adv_post_check_refusal` (§G.5 shape: only VD16 sees it), `adv_exceeded_writes_no_group_edit` (`--project-units 100000`, D397: literal pins still written, no group edit, every variable row `skipped (<exceeded_reason(Budget)>)`: it names `limits.project-units`). Planted: skip `post::check` → `adv_post_check_refusal` red; ignore `exceeded` → red. Lane end (X2): V_TK and the release scan-cut test.
  files: crates/pin-toolkit/tests/variables_adversarial_merge.rs · verify: TT adv_ && `cargo test --release -p pin-toolkit --test variables_adversarial_merge -- --ignored adv_scan_cut` && V_TK && VAR0 · check: `grep -q 'fn adv_post_check_refusal' crates/pin-toolkit/tests/variables_adversarial_merge.rs` · depends: T24e

### Lane A — binary acceptance: groups and policy (`.worktrees/v1d2b-a`; ∥ X1, X2, S, D)

Tests in `crates/pin-toolkit/tests/variables_groups.rs`, named `s<NN>_…`/`row<NN>_…`; human + JSON outputs and edited files as insta snapshots where V §10 asks (new snapshots: additions, not fenced), exit codes asserted. Each task's planted violations are the spec's (V §10) where one exists.

- [ ] V1d2b.T27: S1, S2, S3, S10, S11, S15, row 19 (V §6.8; §E). Planted: flip the `variable-part` default → `s03_` red (V §10).
  files: crates/pin-toolkit/tests/variables_groups.rs · verify: TT variables_groups · check: `grep -q 'fn s15_second_run_edits_nothing' crates/pin-toolkit/tests/variables_groups.rs` · depends: Fork B2

- [ ] V1d2b.T28: S4, S5, S18, S19, S20, S25, rows 16, 17, 35b, 53, 54, 55, 57. Planted: drop the occurrence rule → `s05_` writes `APP_VERSION` (red); drop `Failed.defs` → `s20_` writes `V` (red); skips before rule 1 → `row57_` red.
  files: crates/pin-toolkit/tests/variables_groups.rs · verify: TT variables_groups · check: `grep -q 'fn s20_' crates/pin-toolkit/tests/variables_groups.rs && grep -q 'fn row57_' crates/pin-toolkit/tests/variables_groups.rs` · depends: T27

- [ ] V1d2b.T29: S7, S12, S16 (rule, `PIN_TOOLKIT_VARIABLES=false`, `--no-variables`), S17, S35, rows 18, 45, 49, 50, 52, 56, 65, 66; PT-C14's run half (`--no-variables` row text `skipped (pinning off by --no-variables)`). Planted: skip the pass when both classes are off → `s16_` loses the `$REG/app:1.2` pin (red); drop off uses → `row56_`/mixed-off writes `TAG` (red); write a context file → `s12_` red. Lane end: V_TK.
  files: crates/pin-toolkit/tests/variables_groups.rs · verify: TT variables_groups && V_TK && VAR0 · check: `grep -q 'fn s16_' crates/pin-toolkit/tests/variables_groups.rs && grep -q 'fn row66_' crates/pin-toolkit/tests/variables_groups.rs` · depends: T28

### Lane S — binary acceptance: sources, components, registry, orphans (`.worktrees/v1d2b-s`; ∥ X1, X2, A, D)

Tests in `crates/pin-toolkit/tests/variables_sources.rs`, as Lane A.

- [ ] V1d2b.T30: S6, S8 (list and single-map forms; `$CI_SERVER_FQDN`, `${CI_SERVER_FQDN}`, `$CI_SERVER_HOST`; G1 replaced, D409), S9, S13 (this repository's `.gitlab-ci.yml` copied into the scratch repo: skipped, `--check` exit 0), S26, rows 36, 37, 38, 44, 51. Planted: per-file `templated host` kept for claimed components → `s08_` red.
  files: crates/pin-toolkit/tests/variables_sources.rs · verify: TT variables_sources · check: `grep -q 'fn s08_' crates/pin-toolkit/tests/variables_sources.rs && grep -q 'fn row38_' crates/pin-toolkit/tests/variables_sources.rs` · depends: Fork B2

- [ ] V1d2b.T31: S50 (and its CI variant: no request; repo-only `gitlab-hosts` → skipped own path unknown), S65 (no request, verbose note; gitlab.com offline; CI with the job's value), S67 (a), (c), (d) (fixture `registry-key`; (d): whole-name pre-scan, no request caused by `CI_REGISTRY_USER`), L10 (`CI_REGISTRY_IMAGE` only in an included context file → one request, pinned). Planted: pre-scan by substring → `s67d_` red; drop the whole-name `CI_REGISTRY_IMAGE` → `s50_` skipped (red).
  files: crates/pin-toolkit/tests/variables_sources.rs · verify: TT variables_sources · check: `grep -q 'fn s67d_' crates/pin-toolkit/tests/variables_sources.rs` · depends: T30

- [ ] V1d2b.T32a: S51 and row 72 (summary note verbatim; `variables` for > 1; also when nothing else is summarised; `--no-summary`/`-q` print none; JSON unchanged), `strict-resolution` at the binary (default strict: no-match glob blocks; `--no-strict-resolution`, `PIN_TOOLKIT_STRICT_RESOLUTION=false`, repo `plugins.gitlab-ci.strict-resolution = false` resolve; CLI `--strict-resolution` beats the repo plugin key per D349; a repository `false` also prints B.T21b's warning once, asserted). The decision-7 warning through the pass moved to B.T32b (V1d2b.T0). Planted: orphan note only with other summary lines → `s51_` red (V §10); the plugin key always wins → a `strict_resolution_` test red.
  files: crates/pin-toolkit/tests/variables_sources.rs · verify: TT variables_sources · check: `grep -q 'fn s51_' crates/pin-toolkit/tests/variables_sources.rs && grep -q 'fn strict_resolution_' crates/pin-toolkit/tests/variables_sources.rs` · depends: T31

- [ ] V1d2b.T32b: `FsFiles::not_read()` reported, deduped with the walk (D405; T22 L4; Lane I residual 3; added by V1d2b.T0 out of B.T21; the one production task of B2: Lane S owns `crates/pin-toolkit/src/lib.rs` in B2). In the toolkit run loop (B.T21's wiring): the `#[cfg(unix)]` reader closure keeps a handle to every `FsFiles` it built (an `Rc`/`RefCell` list or an `Arc` clone, the implementer's choice); after `run_project_in` returns, each `FsFiles::not_read()` entry (`project_files.rs:192`; `NotRead` `ignore_files.rs:88`) becomes the same issue the walk emits (`walk.rs:188`: the path shown as the walk shows it, message `ignore file not read (<reason>)`) and joins the run's warnings, so `diag::settle` (`diag.rs:95`, dedup by (severity, file, line, message)) keeps one line per file per run.
  RED: unit test (`lib.rs` or the module holding the mapping) `not_read_maps_to_walk_issue` (a `NotRead` → an issue equal to the one `walk.rs` builds for the same path); binary (`tests/variables_sources.rs`): `fs_not_read_reported` (a shape where only `FsFiles` meets the unsafe file — the implementer finds one, e.g. a directory the walk does not enter but an include glob lists; if none exists, it is a guard and the commit body says why), guard `decision7_warning_once_through_pass` (an in-repo `.gitignore` symlink the walk and `FsFiles` both meet → exactly one `ignore file not read (a symbolic link)` line).
  Stub: `not_read()` ignored. Planted: show the path absolute (no dedup) → `decision7_warning_once_through_pass` red (two lines). Size ≈ 25. Lane end: V_TK.
  files: crates/pin-toolkit/src/lib.rs, crates/pin-toolkit/tests/variables_sources.rs · verify: TT not_read && TT variables_sources && V_TK && VAR0 · check: `grep -q 'not_read()' crates/pin-toolkit/src/lib.rs && grep -q 'fn decision7_warning_once_through_pass' crates/pin-toolkit/tests/variables_sources.rs && grep -q 'fn not_read_maps_to_walk_issue' crates/pin-toolkit/src/lib.rs` · depends: T32a

### Lane D — drift corpora, debug trace, timing (`.worktrees/v1d2b-d`; ∥ X1, X2, A, S)

- [ ] V1d2b.T33: Drift corpus 2 and the D289 multiset (D406; outline items 14, 16; S14). `tests/drift.rs` (**existing harness extended**, reason D406): corpus 1 (today's, variables-free) stays byte-identical (S14; its snapshots untouched); corpus 2 = `ci-variables.yml` (§G.6: S1, S3, S5, S10, S16-off rule variant, a component with a computed host) with snapshots recorded once here (human, JSON, files) and reviewed against the S rows (quoted in the commit body); `drift_debug_policy_lines` gains corpus 2: the pass's decision lines as a sorted multiset at `--concurrency 1` (D289).
  Planted: a second `decide_at` per use in the pass → the multiset red.
  files: crates/pin-toolkit/tests/drift.rs, crates/pin-toolkit/tests/fixtures/drift/ci-variables.yml (path as the corpus files), new drift snapshots · verify: DRIFT && VAR0 · check: `grep -q 'ci-variables.yml' crates/pin-toolkit/tests/drift.rs` · depends: Fork B2

- [ ] V1d2b.T34: Timing and memory e2e (D408; outline item 18; plan review H3c; §L.1a L2; T30 residuals (1)–(3), T26 N4: V1d2b.T0). `tests/variables_timing.rs` `#[ignore]` `pass_timing_large_config`: the 12 000-job extends-heavy config (≈ 2 MB, §G.4) with 200 variable uses, binary run against the fakes, `--check`: wall time; `crates/pin-gitlab-ci/tests/budget_memory.rs` gains, each `#[ignore = "release"]` and one shape per process as `probe_peak_rss` (l.677): `pass_peak_memory_large_config` (the same config through `run_project_in` under the counting allocator: peak of the whole pass, pre-scan, model, post-check model), `pass_peak_memory_hostile_at_cap` (each hostile §G.4 shape sized to use ≥ 90 % of the default cap **without** exceeding, plus one pinnable group so the post-check builds its second model while the first is alive, through `run_project_in`: whole-pass peak), `pass_peak_memory_2mb_flow_file` (T30 residual (1): the 2 MiB file of 2-byte flow items, `hostile_2mb_file_stays_bounded`'s shape (l.772): it exceeds, so one model and every variable row `skipped (<exceeded_reason>)`; heap ≤ 600 MB, the known residual (560 MB for one model in A.T30), RSS ≤ 700 MB) and `pass_peak_memory_dense_services_file` (T26 N4: one 4 MiB run file `services: [$A, …]`, past the cap, where `claim_over`, `enforce_claims`, `discover_with` and `scan` grow with the bytes; heap ≤ 500 MB, RSS ≤ 700 MB). Budget (D408, §L.1a L2): release wall ≤ 5 s on this machine; peak heap ≤ 500 MB and peak RSS (VmHWM) ≤ 700 MB for the large config, every hostile shape at the cap and the dense services file; the flow file is the one named exception (heap ≤ 600 MB, RSS ≤ 700 MB). RSS is measured on every row (T30 residual (2): not re-measured since the reserve change). A miss stops the lane for an orchestrator decision (N4: a shared `Cow<'static, str>` reason is the named cheap saving, a production change outside B2); results logged for T36.
  Planted: `MAX_UNITS` back to 2.5 M → the run reports everything `skipped (… exceeds its limit)` (the test asserts rows pinned) → red; build the post-check model twice → `pass_peak_memory_hostile_at_cap` red. Lane end: V_TK.
  files: crates/pin-toolkit/tests/variables_timing.rs, crates/pin-gitlab-ci/tests/budget_memory.rs · verify: `cargo test --release -p pin-toolkit --test variables_timing -- --ignored` && `cargo test --release -p pin-gitlab-ci --test budget_memory -- --ignored pass_peak_memory --test-threads=1` && V_TK · check: `grep -q 'fn pass_timing_large_config' crates/pin-toolkit/tests/variables_timing.rs && grep -q 'fn pass_peak_memory_hostile_at_cap' crates/pin-gitlab-ci/tests/budget_memory.rs` · depends: Fork B2

**Join B2** (orchestrator): merge Lanes X, A, S, D; GATE, DRIFT, VAR0; remove the worktrees, branches and target directories.

### Serial close (on `v1d2b`)

- [ ] V1d2b.T35: SECURITY REVIEW 2b (review card, Opus read-only: `model: "anthropic/claude-opus-5-5"`). Outline item 19: context files through `FsFiles` in the binary (no run file read twice: the table is the only reader, D357), `FsFiles` built from the file table, the `own_registry_path` request only after the whole-name pre-scan (L10: at most one extra evaluation), credentials for computed component hosts (N8), D78 on every written value (digests, SHAs; nothing copied from CI text), the post-check's coverage (what VD16 cannot see: non-use readers → V1d2a.T5), the exceeded path (D397), concurrency (VD15), terminal escaping of the suffix (N2), the decision-7 warning path, M5 residuals (TOCTOU, `.git` file, host excludes); and the V1d2b.T0 carries: the exceeded cause texts (B.T5b, B.T10), the recorded tag read at the version part's site and the comment rule (B.T6, B.T8; the flow-include divergence, §J), the `not_read()` report (B.T32b), the repository-lenient warning (B.T21b), T26 N2 (`dir_readable` TOCTOU, accepted), N3 (`server()` from an explicit primary, kept: §L.1c Q3), N4 (B.T34's dense services row), F4 (the H1 over-block, accepted). Output `…/2026-11-27-v1d2/security-review-2b.md`; high findings become fix tasks (T35a…) before T36.
  files: none · verify: — · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-27-v1d2/security-review-2b.md` · depends: Join B2

- [ ] V1d2b.T36: ACCEPTANCE SWEEP 2b. Re-plant every planted violation of Part B (T3–T34) and V §10's planted list (§E maps each), confirm red, revert; GATE, NIX, DRIFT, VAR0, LEGS, BUILDS; `grep -rnE 'build-up: (V1d2b\.|V1d-2b?([^0-9a-z.]|$))' crates` empty (`V1d-3` markers listed; the pattern also catches the `V1d-2` markers of `files.rs` and `project_files.rs`, which the old `V1d-2b` pattern missed); T34's timing and memory numbers; per-crate test counts vs `acceptance-2a.md`. Log `…/2026-11-27-v1d2/acceptance-2b.md`.
  files: none · verify: GATE && NIX && DRIFT && VAR0 · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-27-v1d2/acceptance-2b.md` · depends: T35

- [ ] V1d2b.T37: README "Behaviour changes (V1d)", Part B (outline item 20). Extend the V1d entry: variables are resolved (classes `literal`/`variable`/`variable-part`; `--no-variables`; the reader rule: a variable also read elsewhere is skipped; the `variable-part` caveat R9: settings/CI/dotenv variables outrank the YAML value, N4), the new JSON keys `variable`/`uses` and the human suffix, the orphan note, `strict-resolution` now in effect (not P's rejected `--strict`, PN3), component includes with a computed host pinned (C3b), limits (`limits.project-units`: past it the project model stops and every variable reference is skipped; the default fits a 2 MB extends-heavy configuration, as one file or many (T30 M1); a file reserves 9 units per byte before it is parsed, so one file above ≈ 2.17 MB (cap / 9 bytes; it scales with the setting) is refused, GitLab allows 2 MiB; a project that needs more than the step cap of the occurrence scan (proportional to the setting) is skipped too, and the message names which limit it was (`exceeded`: budget or scan cut); T45 M-4: a tracked-but-ignored file (`git add -f`) is not seen by include globs); T26 N3: on gitlab.com CI a `$CI_SERVER_FQDN/…` component stays unpinned unless `gitlab-hosts` lists gitlab.com (conservative); a commit-pinned flow-style include whose version comment follows the closing `}` is left as it is (its comment is not read as the recorded tag, T22 M1); a repository config that sets `strict-resolution = false` prints a warning (B.T21b). Remove Part A's "until then" sentences.
  RED: `readme_behaviour_v1d_mentions_variables` (`tests/readme_keys.rs`: the entry names `--no-variables`, `variable`, `uses`, `strict-resolution`). Planted: drop a key name → red.
  files: README.md, crates/pin-toolkit/tests/readme_keys.rs · verify: TT readme · check: `grep -q 'used at' README.md && ! grep -q 'change no output' README.md` · depends: T36

- [ ] V1d2b.T38: CLOSE-OUT 2b (outline item 21). Main spec §12 rows D392–D409 (and any number Part A took from this range); §14.1 "V1d-2 close-out" (gate counts, timing, what V1d-3 inherits: resolve anyway step 4a, legacy `run` deletion, `run_project` callers); V §5.4 and §8 "as built" notes (step functions, rows, D397 exceeded, D400 touching); V §16 C3b amended (G1 replaced, D409); V §5.3 `resolve_use(…, d, recorded)` (D389, T22 M1); `docs/plans/v1d-outline.md` §2 V1d-2 marked done, §5 rows pointed at tasks; §14.1 "V1d-2a close-out" corrected (V1d2b.T0): head `e76b3ff`, not `d2c6f62`, and the "Open for the owner" line is void (`readme_behaviour_v1d_mentions_ignore_warning` is in `tests/readme_keys.rs` since `e76b3ff`).
  files: docs/superpowers/specs/{2026-11-09-pin-toolkit-design.md, 2026-11-12-variable-resolution-design.md}, docs/plans/v1d-outline.md · verify: GATE · check: `grep -q '| D409 |' docs/superpowers/specs/2026-11-09-pin-toolkit-design.md && grep -q 'V1d-2 close-out' docs/superpowers/specs/2026-11-09-pin-toolkit-design.md` · depends: T37

- [ ] V1d2b.T39: FINAL REVIEW 2b (review card, Opus read-only: `model: "anthropic/claude-opus-5-5"`). Diff `$B2..v1d2b` against Part B, §C, §E, the outline, V §5.4–§5.7, §8, §10; re-derive two adversarial shapes of its own choosing beyond §G.1 and run them (scratch repo under `.tmp/`). Output `…/2026-11-27-v1d2/final-review-2b.md`; verdict approve / approve-with-fixes / reject. High findings block the owner's merge of `v1d2b`.
  files: none · verify: — · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-27-v1d2/final-review-2b.md` · depends: T38

## Design notes (not router tasks; read first)

### §A Motivation

**A.1 Requirement.** V §5.4 makes one pass per plugin over the whole project: the project model (V1d-1) groups every use of a CI variable, the share check decides which groups may be edited, one lookup per group resolves it, the edit lands at the definition or use site the spec names (§5.5), a post-check proves no other reference changed (VD16), and the rows report it at the edit site with `variable`/`uses` (§8). V1d-1 built the model, the contract and the share check with zero drift; V1d-2 wires them into the binary, closes the model's open gates (R-3, R-4, R-6, PI) first, makes the work budget memory-honest and configurable, and aligns ignore-file reading with git (decision 7). The main risk is a digest of one artifact written where another artifact is read; every lane is built around refusing that.

**A.2 Inventory at `B=b0084fd`** (Part A touch points; the files to read first are this column).

| Piece | Where | Use in V1d-2 |
|---|---|---|
| `Selection` (no `Default`) | `crates/pin-core/src/plugin.rs:228`, `From<KindSet>` l.238 | + `strict` (A.T1a) |
| `ProjectEnv` | `plugin.rs:335` | + `units` (A.T1a); built by `project_env::build` (A.T25) |
| `Plugin` / `resolve_use` | `plugin.rs:352`–413, l.404 | + `d: &Decision` (A.T1a, D389), + `recorded: Option<&str>` (T22 M1) |
| `git::origin`, `config_path`, `accept`, `read_capped`, `Refused` | `crates/pin-core/src/git.rs:118, ~135, 131, ~178, 95` | `linked_git_dirs` extracted (A.T1b, D182) |
| `git_trusted`, `entry_owner`, `Effective.gitlab_hosts` | `crates/pin-toolkit/src/config/mod.rs:1252, 1213, 184` | `git_dir_trusted` (A.T1b); hosts in order (A.T25) |
| `ignore` 0.4.34 `matched_ignore`, `resolve_git_commondir`, `build_with_cwd`, `has_jj`; `GitignoreBuilder::add`, `gitconfig_excludes_path` | `.cargo-home/registry/src/*/ignore-0.4.34/src/dir.rs:585–720, ~1092, 847, 386`; `gitignore.rs:408, 586` | the oracle's semantics (A.T10a–c) |
| `DynPlugin`, blanket impl | `plugin.rs:417`, l.446 | + `plan_project` (B.T1) |
| `Ctx::decide_at`, `gitlab_primary`, `own_registry_path`, `trusted_destination` | `run.rs` (`decide_at` in `Ctx`), l.1372, l.952, l.872 | pass decisions (B.T4), env (A.T25), pre-scan (B.T16) |
| `run_project`, `project_with`, `file_table`, `rounds` | `run.rs:1617`, l.1629, l.1587, l.1600 | seam (B.T17, B.T18a/b) |
| `plan_file`, `finish_file`, `ordered_splices`, `overlaps`, `mark_overlaps` | `run.rs:~1712`, `~1757`, l.1807, `~1825`, l.1835 | `finish_file(Vec<Planned>)` (B.T18b); `overlaps` unchanged (D400) |
| `pin_inline_image`, `decide_image`, `splice_value`, `splice_update`, `has_escape` | `crates/pin-core/src/oci/decide.rs:195` and above | `plan_image` sibling (A.T18) |
| `Composed::splice`, `Use::splice_end`, `NOT_VERBATIM` | `crates/pin-core/src/origin.rs:313`, l.381, l.204 | route (B.T7) |
| `Project` (`claimed`, `orphans`, `exceeded`) | `origin.rs:160`–170 | driver, post-check, orphans |
| `share::{clip, Seen, Group, groups, Scene, Reach, Outcome, check}` | `crates/pin-core/src/share.rs:17, 26, 39, 49, 141, 150, 213, 247` | decide/check (B.T4, B.T5), clip (B.T13) |
| `files::{ProjectFiles, Globbed, names_registry_vars, Overlay}` | `crates/pin-core/src/files.rs:34, 46, 59, 199` | pre-scan, post-check |
| `Report.orphans`, `render_human_rows`, `VarKeys`, `UseAt` | `crates/pin-core/src/report.rs:143, 312, 96, 88` | suffix (B.T14), orphans (B.T18b) |
| `term::escape`, `edit::{coalesce_comments, trailing_comment}` | `crates/pin-core/src/term.rs:18`, `edit.rs:60, 101` | suffix, comments |
| `KEYS`, `name`, rows `WALK_GITIGNORE`, `LIMITS_TAG_LIST_PAGES`, `SUMMARY` | `crates/pin-core/src/keys.rs:362, 177, 393, 402, 824`; tests l.1077, l.1171 | key rows (A.T13–T17) |
| `GitlabCi` `impl Plugin` | `crates/pin-gitlab-ci/src/lib.rs:81` | `resolve_use` (A.T19–T21) |
| `project`, `project_within`, `claim_over`, `templated`, `inputs_of`, `facts_of` | `crates/pin-gitlab-ci/src/project.rs:201, 210, 241, 272, 339, 327` | strict, units, `enforce_claims` (A.T6) |
| `resolve_component`, `resolve_include` | `crates/pin-gitlab-ci/src/policy.rs:349, 423` | `component_plan`, `include_plan` (A.T20, T21) |
| `Inputs.no_match`, `NoMatch` | `pipeline/mod.rs:77`, `include.rs:165` | A.T6 |
| budget (`MAX_UNITS`, `NODE_UNITS`, `units`, `Meter`), charge sites, `MAX_OCC_STEPS`, `steps::tick` | `pipeline/budget.rs:16, 20, 31`; `load.rs:93`, `value.rs:264`; `occur.rs:30`; `value.rs:174`; guards `mod.rs:982, 1092` | A.T23a–T24 |
| `overridden`, `Shadowed` | `pipeline/merge.rs:218, 34` | R-3 (A.T2a–T3c) |
| occurrence scan, `close`, `Defs::at_site` | `pipeline/occur.rs:324, 570`; `vars.rs:334`; per-pipeline scan `mod.rs:404`, `freeze_shadowed` l.409 | R-4, PI (A.T4, T5) |
| `walk`, `issues`, `WalkWarning`, `Inputs` | `crates/pin-toolkit/src/walk.rs:146, 115, 176, 187` | decision 7 (A.T11) |
| `FsFiles`, `new`, `list`, `unsafe_ignore`, `refused`, `unsafe_ignore_up`, `IGNORE_MAX` | `crates/pin-toolkit/src/project_files.rs:101, 124, 184, 29, 34, 60, 23`; tests `fs_glob_reports_incomplete` l.968, `fs_glob_refuses_unsafe_gitignore` l.1001 | decision 7, R-6 (A.T12) |
| `selection()` | `crates/pin-toolkit/src/enable.rs:152` | `strict` (A.T16) |
| toolkit run loop | `crates/pin-toolkit/src/lib.rs:428–449` (`run_project` l.441), import l.32, walk warnings l.333 | enable (B.T21) |
| config / show / cli | `crates/pin-toolkit/src/config/{env,global,repo,mod,schema}.rs` (`[limits]` `global.rs:230`), `show.rs:207, 417`, `cli.rs:179–182, 433` | keys (A.T13–T17) |

**A.3 Part B touch points at `B2 = e76b3ff`** (regenerated by V1d2b.T0, 2026-11-28; supersedes §A.2's lines for Part B, §A.2 stays at `$B`). Grep list (re-run it on a squashed `B2`): `fn run_project\b`, `fn project_with`, `fn finish_file`, `fn plan_file`, `fn render_human_rows`, `pub struct Report`, `fn names_registry_vars`, `pub struct Overlay`, `fn plan_project`, `fn resolve_use`, `fn component_plan`, `fn include_plan`, `fn plan_image`, `fn build` (`project_env.rs`), `fn not_read`, `run_project(&routes` (`lib.rs`); added by T0: `fn recorded_tag`, `pub enum Exceeded`, `fn written`, `fn version_comment`, `fn comment_insert`, `fn settle`, `build-up: V1d-2`.

| Piece | Where at `B2` | Part B task |
|---|---|---|
| `trusted_destination`, `own_registry_path`, `Ctx::decide_at`, `gitlab_primary` | `crates/pin-core/src/run.rs:872, 952, 1000, 1372` | B.T4, B.T16 |
| `RunOptions` (`concurrency` l.1417) | `run.rs:1413` | B.T21 (doc) |
| `file_table`, `rounds`, `run_project`, `project_with` | `run.rs:1587, 1601, 1617, 1629` | B.T17, B.T18a |
| `plan_file`, `finish_file`, `ordered_splices`, `overlaps`, `mark_overlaps` | `run.rs:1719, 1764, 1807, 1823, 1835` | B.T18b; `overlaps` unchanged (D400) |
| `Selection`, `ProjectEnv`, `Plugin`, `Plugin::project`, `resolve_use` (default, 5 params) | `crates/pin-core/src/plugin.rs:228, 339, 359, 384, 413` | B.T3, B.T6 |
| `DynPlugin`, blanket impl, `join_all`; `fn plan_project` absent | `plugin.rs:434, 463, 499` | B.T1a |
| `Site` (`comment_ok` l.30), `Composed`, `Leaf`, `Use`, `Exceeded` {`Budget`, `ScanCut`}, `Project` (`claimed` l.174, `orphans` l.176, `exceeded: Option<Exceeded>` l.180), `Plan` (`comment` l.205) | `crates/pin-core/src/origin.rs:20, 100, 107, 124, 160, 170, 198` | B.T3, B.T5b, B.T6, B.T8, B.T10, B.T15 |
| `NOT_VERBATIM`, `Composed::tail`, `Composed::splice`, `Use::splice_end`, `Use::recorded_tag` (tests l.1065–1106) | `origin.rs:250, 347, 359, 427, 453` | B.T6, B.T7 |
| `share::{clip, Seen, Group, groups, Scene, Reach, Outcome, check}` (unchanged) | `crates/pin-core/src/share.rs:17, 26, 39, 49, 141, 150, 213, 247` | B.T4, B.T5, B.T5b, B.T13 |
| `ProjectFile`, `ProjectFiles`, `Globbed`, `names_registry_vars`, `MemFiles`, `Overlay` (markers `build-up: V1d-2` l.198, 204, 222) | `crates/pin-core/src/files.rs:13, 34, 46, 59, 97, 199` | B.T9a, B.T16, B.T17, B.T21 |
| `Row.var`, `UseAt`, `VarKeys`, `Report`, `orphans`, `absorb` (orphans l.254), `render_human`, `render_human_rows` | `crates/pin-core/src/report.rs:76, 88, 96, 129, 143, 250, 305, 312` | B.T14, B.T15, B.T18b |
| `diag::settle` (dedup by severity, file, line, message), `summary_block` (orphan note; test `summary_orphan_note` l.399) | `crates/pin-core/src/diag.rs:95, 128` | B.T32a, B.T32b |
| `term::escape`; `edit::{coalesce_comments, trailing_comment, version_comment, comment_insert}` | `term.rs:18`; `edit.rs:60, 101, 144, 162` | B.T8, B.T11, B.T14 |
| `oci::plan_image` | `crates/pin-core/src/oci/decide.rs:289` | B.T6 (through `resolve_use`) |
| `GitlabCi::resolve_use`; `usable_comment`, `use_current`, `written`, `component_plan`, `include_plan`; `parse_use` | `crates/pin-gitlab-ci/src/lib.rs:151`; `policy.rs:128, 134, 308, 484, 574`; `project.rs:40` | B.T6, B.T8 |
| `OVER`; `exceeded` set, `over()`; `MAX_OCC_STEPS`, `step_cap`; `steps` (`tick` l.175) | `pipeline/budget.rs:93`; `pipeline/mod.rs:444–447, ~503`; `pipeline/occur.rs:34, 41`; `pipeline/value.rs:148` | B.T1a, B.T5b, B.T10 |
| `server()` (D339) | `crates/pin-gitlab-ci/src/predefined.rs:70` | §L.1c Q3 (kept) |
| per-file test driver | `crates/pin-gitlab-ci/tests/common/driver.rs:102` (`pin_file` call l.131) | B.T2 |
| toolkit run loop (`RunOptions` l.432–436, `run_project(&routes` l.443, `absorb` l.448), import l.34, `mod project_env` l.14, walk warnings l.338–340 | `crates/pin-toolkit/src/lib.rs:437–451` | B.T21, B.T32b |
| `project_env::build` (marker `build-up: V1d-2b` l.6; `primary_and_explicit` l.61) | `crates/pin-toolkit/src/project_env.rs:20` | B.T21 |
| `FsFiles`, `new` (`io::Result`), `list`, `not_read` (marker `build-up: V1d-2` l.5) | `crates/pin-toolkit/src/project_files.rs:56, 81, 142, 192` | B.T21, B.T32b |
| `NotRead`, `IgnoreSet::new`, `IgnoreSet::not_read`; the walk's not-read issue | `crates/pin-toolkit/src/ignore_files.rs:88, 138, 169`; `walk.rs:188` | B.T32b |
| `strict_resolution_of`, `strict_weaker` | `crates/pin-toolkit/src/config/mod.rs:436, 889` | B.T21b |
| `tests/support/mod.rs` (`scratch_repo` l.64; no `digest_of`, `assert_no_wrong_digest`, `run_pass_repo` yet); no `tests/variables_*.rs` yet | `crates/pin-toolkit/tests/` | B.T1b |
| Part A gate tests | `pin-gitlab-ci/src/pipeline/mod.rs:1656–2400` (`H1_SHAPES` l.2113), `pipeline/occur.rs:1935, 1993`, `tests/project_model.rs:788`, `tests/resolve_use.rs:405–434`, `tests/budget_memory.rs:721–841`; `pin-toolkit/src/project_files.rs:973–1036` | B.T21 (`GATE21`), B.T23c, B.T24d, B.T24e |
| snapshots with `$` (unchanged from `$B`): 6 pin-gitlab-ci `…__file.snap`, 12 toolkit (the 8 inventoried + `ci-update-helm-oci` × 4); `templated host` only in `fixture_snapshots__ci-include-components__pin__{human,json}.snap` | `crates/*/tests/snapshots/` | B.T2, B.T21 |

Lane check at `B2` (T0): Part A changed none of the Part B lane files except as listed above (`origin.rs` gained `Exceeded`; `plugin.rs` `resolve_use` gained `recorded`); B1's lanes stay disjoint with `origin.rs` added to Lane P (B.T6), and B2's with the one production file `crates/pin-toolkit/src/lib.rs` given to Lane S (B.T32b).

### §B Approach

**B.1 Pieces.** Part A: (1) entry gates in the model (Lane G); (2) decision 7 in one module used by `walk.rs` and `FsFiles` (Lane I); (3) the settings (Lane K); (4) plugin plans `plan_image`/`component_plan`/`include_plan` behind `resolve_use` (Lane R); (5) memory-honest units and the default (Lane U); (6) `project_env::build` (Lane E). Nothing in the binary calls the model (WIRE0). Part B: (7) the pass: driver + decide/check (Lane P), route/post/merge (Lane T), rows/suffix/orphans (Lane W), pre-scan + seam (Lane F); (8) the library flow test and the checkpoint; (9) the enabling commit with the inventoried snapshot changes; (10) adversarial, acceptance, drift and timing lanes (tests only); (11) reviews, README, close-out.

**B.2 Shape of the diff.** pin-core: `plugin.rs` (+2 fields, +1 parameter, +1 `DynPlugin` method), `oci/decide.rs` (+`plan_image`), `run.rs` (+`RepoReader`, `Repo`, `run_project_in`; `project_with` branches per plugin; `finish_file` takes `Planned`), new `run/pass.rs` + `run/pass/{decide,route,post,rows,prescan}.rs` (≈ 450 lines), `files.rs` (+`names_registry_vars_in`), `report.rs` (suffix), `keys.rs` (3 rows, 1 const), `git.rs` (`linked_git_dirs` extracted). pin-gitlab-ci: model fixes in `pipeline/{merge,occur,mod}.rs`, `vars.rs`; `project.rs` (strict, units, `enforce_claims`); `policy.rs`/`lib.rs` (`resolve_use`); `budget.rs` weights. pin-toolkit: new `ignore_files.rs`, `project_env.rs`; `walk.rs`, `project_files.rs` on `IgnoreSet`; `config/mod.rs` (`git_dir_trusted`); config/cli/show/schemas; `lib.rs` wiring (Part B only). Tests: ≈ 5300 lines.

**B.3 Lane disjointness.**

Part A:

| Lane | Tasks | Files (exclusive) |
|---|---|---|
| 0 | T0, T1a, T1b | `pin-core/src/plugin.rs`, `pin-core/src/git.rs`; toolkit `lib.rs`, `ignore_files.rs`/`project_env.rs` (doc only), `enable.rs` (one literal), `config/mod.rs` (`git_dir_trusted`); literal sites |
| G (legs G1, G2) | T2a, T2b, T3a, T3b → T3c, T4, T5 | gitlab-ci `pipeline/{merge,occur,mod}.rs`, `vars.rs` |
| C | T6, T7 | gitlab-ci `project.rs`, `discover.rs`, `pipeline/include.rs` (marker) |
| I | T8, T9, T10a, T10b, T10c, T11, T12 | toolkit `ignore_files.rs`, `walk.rs`, `project_files.rs` |
| K | T13–T17 | pin-core `keys.rs`; toolkit `cli.rs`, `show.rs`, `config/*`, `enable.rs`, `schemas/*`, tests `key_names.rs`, `config_layers.rs`, `limits.rs`, `readme_keys.rs`; `README.md` |
| R | T18–T21 | pin-core `oci/decide.rs`; gitlab-ci `lib.rs`, `policy.rs`, `tests/resolve_use.rs` |
| U (batch A2) | T23a, T23b, T24 | gitlab-ci `pipeline/{budget,load,value,merge,mod,occur}.rs`, `vars.rs`, `tests/budget_memory.rs`; pin-core `keys.rs` (one const); `README.md` (one default) |
| E (batch A2) | T25 | toolkit `project_env.rs` |

U overlaps G and K by file, hence batch A2 after Join A1. Cross-lane contracts (fixed by A.T1a/T1b): `linked_git_dirs` and `git_dir_trusted` (T1b writes, I reads), `Selection.strict` (K writes, G reads), `ProjectEnv.units` (E writes, G reads), `resolve_use(…, d)` (R implements, Part B calls), `DEFAULT_PROJECT_UNITS` (K defines, U raises).

Part B:

| Lane | Tasks | Files (exclusive) |
|---|---|---|
| 0 | T0–T2 (T1a/b) | this plan; pin-core `run.rs` (`mod pass;`), `plugin.rs`, `run/pass.rs` + `run/pass/*.rs` (stubs, `fake.rs`); toolkit test files + `tests/support/mod.rs`; `docs/plans/v1d2-snapshots.txt` |
| P | T3, T4, T5, T5b, T6 | `run/pass.rs`, `run/pass/decide.rs`, `origin.rs` (`Site::recorded_tag`, B.T6) |
| T | T7, T8, T9a, T9b, T10, T11 | `run/pass/route.rs`, `run/pass/post.rs` |
| W | T12–T15 | `run/pass/rows.rs`, `report.rs` |
| F | T16, T17, T18a, T18b | `run/pass/prescan.rs`, `files.rs`, `run.rs` |
| serial (B-2) | T19, T20, T21, T21b | gitlab-ci `tests/pass_flow.rs`; toolkit `src/{lib.rs, project_env.rs, project_files.rs, config/mod.rs}`, `tests/{variables_groups.rs, config_layers.rs}`; pin-core `run.rs` (doc), `run/pass.rs`, `files.rs` (markers); the 8 snapshots |
| X1 (batch B2) | T22, T23a, T23b, T23c, T25 | toolkit `tests/variables_adversarial.rs` |
| X2 (batch B2) | T24a, T24b, T24c, T24d, T24e, T26 | toolkit `tests/variables_adversarial_merge.rs` |
| A (batch B2) | T27–T29 | toolkit `tests/variables_groups.rs` + its new snapshots |
| S (batch B2) | T30, T31, T32a, T32b | toolkit `tests/variables_sources.rs` + its new snapshots; toolkit `src/lib.rs` (B.T32b, the only production file of B2) |
| D (batch B2) | T33–T34 | toolkit `tests/drift.rs`, drift fixture/snapshots, `tests/variables_timing.rs`; gitlab-ci `tests/budget_memory.rs` |

Cross-lane contracts (fixed by B.T1a/T1b, §F.10–§F.13, the single source): the types `PassIn`, `PassOut`, `Planned`, `UseState`, `GroupPlan`, `Routed`, every step signature and `run/pass/fake.rs`; the driver (Lane P) calls the other lanes' functions from T3 on (their stubs return "nothing happens": no drop, no group, no splice, no row).

**B.4 Order inside a task.** Read the files named → write the RED tests → stub (typed, `todo!()`-free) → see red (quote it) → implement → green → plant each violation, see red, revert → rustfmt, clippy, measure production lines → `verify:` → commit.

### §C Decisions

| # | Choice | Rationale | Rejected alternative, why |
|---|---|---|---|
| D380 | V1d-2 in two parts: 2a (foundations, branch `v1d2`, zero drift except decision 7 and the three settings) and 2b (the pass, branch `v1d2b`); each mergeable alone | the whole is ≈ 70 tasks; the entry gates and decision 7 stand alone; the pass's output change is reviewed on its own | one plan of ≈ 70 tasks (beyond one review's reach); pass pieces unwired in 2a (2b would be wiring only, 2a unreviewable as behaviour) |
| D381 | Decision 7: own ignore matching (`ignore_files::IgnoreSet`) that reproduces the `ignore` crate at `$B` — precedence per kind across levels (`.ignore` at any level > `.gitignore` up to the first repository level > `info/exclude` > global, deepest first), `parents`, `require_git`, `.jj` levels — with every file read by `read_ignore` (`O_NOFOLLOW` in the repo, `O_NONBLOCK`, regular, ≤ 1 MiB, lossy UTF-8) and matchers built with `GitignoreBuilder::add_line`; `info/exclude` behind a `.git` *file* read through `pin_core::git::linked_git_dirs` and the D182 owner check (untrusted → warning `gitdir not trusted`); global excludes from `gitconfig_excludes_path()` read bounded, links followed; the crate's own file reads are off; one module for `walk.rs` and `FsFiles`; amends D357's M5 text. Deviations from the crate, each tested: a refused file is absent with a warning; a non-UTF-8 line no longer ends the file with an error (lossy decoding; git matches bytes); a relative `gitdir:` resolves against the `.git` file (git's rule; the crate used the cwd); a linked `info/exclude` is refused; a refused global file warns (the crate skipped a FIFO silently, read a huge file, logged read errors at debug). Kept as the crate: a gitdir without `commondir` (submodule) → its `info/exclude` is not read (git reads it, §J) | git ≥ 2.32 does not follow in-tree links; a FIFO must not hang the walk; one reader for both walks (V1d-1 plan review L11); worktree users keep `info/exclude` (plan review H1, §L.1a L7); Home Manager links keep working (§L.1a L6, M3) | pre-checking files then letting the crate read them (TOCTOU, and the crate cannot treat one file as absent); refusing the whole listing (today's FsFiles: hides every file from globs and differs from git); not reading `info/exclude` behind a `.git` file (a regression for every worktree, H1); per-directory precedence (differs from the crate: plan review M2's root `.ignore` + `a/.gitignore` `!x` case) |
| D382 | `FsFiles`: an unsafe ignore file is absent and recorded (`not_read()`), the listing stays complete; R-6 re-scoped to the remaining incomplete causes (listing cap, unreadable entry) | follows D381; R-6's intent (assert `incomplete`) applies where incompleteness remains | keeping the refusal for FsFiles only (two rules for one file) |
| D383 | R-3: a conditional include's job map (a job or a hidden template the job extends) that adds a `variables:` key, a key the job would otherwise get from its `extends` chain or `default:`, or an `extends:`/`inherit:` key makes the definitions the job would read without it occur at that job's readers with `not overridden when <rel> does not match`; the outer definition is the job scope's definition without the addition (`extends` chain, then global) | the model merges as if every conditional include matched; the unmatched case reads the outer definition; the `extends` route is the same class (plan review H2) | freezing the outer definition outright (blocks unrelated jobs); modelling both branches (two models); `default:` only (leaves the `extends` route open, H2) |
| D384 | R-4: alias/`!reference` site reads are recorded during the per-pipeline scan and resolved in `close` against every pipeline's definitions (D368 pattern) | a read in an earlier pipeline must see a later pipeline's definitions | a second full scan per pipeline (cost) |
| D385 | PI: a use whose scalar carries an anchor read by an alias elsewhere is `Err` with `the reference is also read through an alias at <f>:<l>`; a use whose scalar a `!reference` reads elsewhere is `Err` with `the reference is also read through !reference at <f>:<l>` (plan review M6) | the edit changes the other reader's bytes; VD16 sees only uses | relying on the post-check (misses non-use readers); one text for both ("alias" would misname a `!reference`) |
| D386 | The claim invariant runs in `GitlabCi::project` (`enforce_claims`): an unclaimed target that `templated()` accepts (a `$` in the value or include project; never `HelmOci`, D376) becomes a claimed `Err` use `internal: reference not modelled` | pin-core cannot tell a `$` target; the plugin can; an internal row is visible, a silent per-file pin is not | checking in pin-core (GitLab syntax in pin-core) |
| D387 | Units weighted so every §G.4 shape costs ≤ 55 B/unit at the 400 000 cap, at the default and at 1.5 × the default (harness `budget_memory.rs`, counting allocator); the default `keys::DEFAULT_PROJECT_UNITS` = ⌊500 MB / worst two-model B/unit⌋ rounded down to 0.5 M (the post-check builds a second model while the first is alive; the pre-scan rebuild drops the first, D404), and `budget::MAX_UNITS` is that constant (one source); weights and default land in one commit after a harness-only and a refactor-only commit. **Measured (A.T24, release):** weights node 20, key 2 + b/24, copy 1 + b/64, occurrence 14 + 2 · (1 + b/16) for a `what` of b bytes (T26 M1 and fix review F3; was 0 + 2 · (1 + b/64)); default 19.5 M; one model ≤ 25.9 B heap per unit (≤ 453 MB), two models ≤ 25.6 B (worst fanout 458 MB heap); peak RSS (VmHWM) of two models at the default 663 MB fanout, 523 MB flowseq, 485 MB flat/extends (1.2–1.45 × heap); 2 MB extends-heavy 12.4 M units (64 %); T26 M1 `occdense` (496 run files × 100 globals, one job of 20 lines × 100 reads; the step cap binds): at occ 0 it spent 3.75 M units (19 %) for 403.5 MB two-model heap (108 B per spent unit; with fan-out on the rest ≈ 773 MB); at occ 14, 17.67 M units (91 %), one model 338.4 MB, two 403.5 MB (20.7 B/unit), RSS 481 MB (one model 355 MB); 20.0 B/unit at 400 k; F3 `occlong` (the same with a 63-byte job key): at occ 14 + 2 · (1 + b/64) two models 567.3 MB at the default; at the per-byte charge 19.5 M units (100 %), one 363.2 MB, two 464.9 MB (23.8 B/unit), RSS 478 MB (one model 333 MB), 400 k 22.3 B/unit, 1.5 × 19.4 B/unit two; after T26 every shape ≤ 22.3 B/unit (one model) at 400 k and ≤ 19.6 (one) / 23.6 (two) at 1.5 × the default; worst two-model heap at the default now `occlong` 464.9 MB (fanout 458.1 MB), worst RSS stays fanout 663 MB; targets heap ≤ 500 MB, RSS ≤ 700 MB; **T30 M1/M2 (final review):** one 2 MiB `.gitlab-ci.yml` fits the default: a file reserves 9 units per byte before it is parsed (`budget::file_units`; was `NODE × len / 2` = 10), 18.9 M of 19.5 M, so a file is refused above ≈ cap / 9 bytes (2.17 MB at the default; it scales with `limits.project-units`) and the extends-heavy config fits as one file or as 20 includes (`extends_heavy_2mb_single_file_fits`); a node cap in the parser (161311b, `tree_within`) was tried and dropped: single-file shapes then grew to 8 MB, past the sizes the reserve had implied, and the two-model heap at the default became aliasbomb 866 MB, matrix 716, occscan 640, occdense 588, deepchain 580; with the reserve at 9 the rows are D387's again (release, default: flat 380.4, extends 359.0, fanout 458.1, longkeys 375.8, flowseq 396.1, occscan 167.1, occdense 403.5, occlong 464.9, aliasbomb 264.0, matrix 336.7, roots 255.3, deepchain 189.8 MB); the densest single file (2 MiB of 2-byte flow items) peaks at 560 MB for one model (≈ 520 MB at 10 units per byte), outside the 500 MB target, which covers the §G.4 shapes (`hostile_2mb_file_stays_bounded` pins ≤ 600 MB; B.T34 measures the pass); the occurrence step cap is 2 M at the default and proportional to the units above it, one step per 9.75 units (`step_cap()`; `units / 8` would have lifted it 22 % at the default and occdense to 587.8 MB), and `Project.exceeded: Option<Exceeded>` (`Budget` | `ScanCut`) names the limit; `limits.project-units` bounds [100 000, 100 000 000] (orchestrator, 2026-11-28) | T45 binding row: heap ≤ 500 MB and RSS ≤ 700 MB for the whole pass at the cap (orchestrator, 2026-11-28), 2 MB extends-heavy fits; plan review H3 (guards at ≈ 89 % of `MAX_UNITS / 2` turn red on a reweight alone; peak heap is not linear in units; two live models) | raising the cap first (hostile 0.9–2.8 GB, D366 amended); a byte-proportional allowance (padding defeats it); 500 MB per model (two models = 1 GB); dropping the first model before the post-check (rows need it; a compact extract would change four lanes' signatures) |
| D388 | Settings: `variables` (EC, hidden, pair, two rules labelled `PIN_TOOLKIT_VARIABLES`/`--no-variables`); `strict-resolution` (GREC, Guard) + `plugins.gitlab-ci.strict-resolution` (GR) → `Selection.strict` → `Inputs.no_match`; `limits.project-units` (GEC, `[100 000, 100 000 000]`, Resource; bound amended T30 L1, A.T24 fix `0e20308`) → `ProjectEnv.units`. Visible in Part A, documented as read by the pass (§L L1) | P §9.5, D349, T45 row; one output change for config (Part A), one for the pass (Part B) | hidden until Part B (a `Show` change now and a second schema change later); keys in Part B (2a would ship the gates without their switch) |
| D389 | `resolve_use(ctx, u, p, d: &Decision)`: the pass decides once per use (one debug line, D289) and hands the representative's decision to the plugin; `oci::plan_image` is a sibling of `pin_inline_image` sharing `decide_image`, which stays untouched | no second decision, no drift in the per-file path | the plugin deciding again (duplicate policy lines, possible disagreement); rewriting `pin_inline_image` on top of `plan_image` (drift risk in every image snapshot) |
| D390 | N8: a computed component host takes the literal host's path (`decide(…, Some(&parts.host), …)`): same host gate, same credential lookup by host; `component_plan`/`include_plan` split from the per-file wrappers | the computed value is the host GitLab uses; trust follows the host, not the spelling | a separate trust rule for computed hosts (two rules to keep in sync) |
| D391 | `project_env::build` in the toolkit: hosts in config order (D339) from the effective `gitlab-hosts`, primary/explicit from the GitLab env, origin from the remote, `units` from `limits.project-units`, `registry_image` left to the pre-scan | the toolkit owns config; pin-core stays generic | building it in pin-core (config types do not live there) |
| D392 | Pass entry `DynPlugin::plan_project` + generic `pass::plan<P>`; steps in `run/pass/{decide,route,post,rows,prescan}.rs`; output `Planned { finding, var, col }` per run file | object safety (D353) with typed steps; submodules give lanes disjoint files | one big `pass.rs` (no parallel lanes); a `Finding.var` field (dozens of literals) |
| D393 | Seam `run_project_in(routes, ctx, o, &Repo { root, reader, env })`, `RepoReader = dyn Fn(&Path, Vec<ProjectFile>, u32) -> io::Result<Box<dyn ProjectFiles + Sync>>` (an `Err` → that project per file, one debug line; plan review L8); `run_project` keeps today's per-file behaviour (oracle, tests); off Unix the toolkit calls `run_project` and prints one note | `FsFiles` is `pub(crate)` in the toolkit and `#![cfg(unix)]` (T37 N5) | a portable reader now (a second reader, V1g); silently per-file off Unix (a user would not know) |
| D394 | Rounds (D291) run the pass over `Overlay(base, written)`; results for files without a route in the round are discarded | a later name plans on written bytes; a pinned group is `ok` (D293) | one pass for all rounds (alias names would get no rows) |
| D395 | VD15: one semaphore per plugin pass shared by group resolves and per-file targets; `RunOptions.concurrency` documented per pass | D286 deferred this to V1d | a semaphore per file (unbounded total) |
| D396 | Step 3: dropped uses (kind off, `ignore` on composed or written text) become occurrences; every `Ok` use parsed once and decided with its group's class (M4); step 4: share outcomes in VD38 order, leak guard last with the first use as representative | V §5.4 as built; M4 | deciding by the use's own class (a `variable-part` use in a `variable` group would decide differently from its group) |
| D397 | `Project.exceeded`: no group is resolved or written (uses are `Err(OVER)` → skipped rows); per-file targets without `$` are unaffected; a post-check model that exceeds → every edited group `unresolved (internal: <exceeded_reason(c)>)`, no project edit; every row of an exceeded model names its cause (`Project.exceeded: Option<Exceeded>`, `Budget` \| `ScanCut`; one source `exceeded_reason`, B.T1a; amended by V1d2b.T0 for T26 F5, T30 M2) | main's A2 note; literal pins are today's behaviour (S14) | blocking literal pins too (S14 breaks for large configs) |
| D398 | Route: the representative's edits through `Composed::splice`/`splice_end` for every use; disagreement → `internal: uses route differently`; an escaped edit-site token → `skipped (edit site has escapes)` before splicing (row 36), `NOT_VERBATIM` stays internal; `Plan.comment` via `trailing_comment` on the edit line, none → `skipped (no safe place for comment)` | V §5.4 step 6, V1c L2 unification | showing `NOT_VERBATIM` to users (an internal text for a policy case) |
| D399 | Post-check: apply in memory, model again over `Overlay`, (a) planned text per edited use, (b) every use outside every edited group unchanged — a missing or new use counts as changed; a changed use blames the edited groups whose edit sites it reads, an unattributable one fails all (plan review M8); failing groups lose edits; one more round; a second failure keeps no project edit | VD16 | comparing only edited files (misses a use elsewhere reading a changed scalar); "any use outside it" per group (with all groups applied together it blames everyone or no one) |
| D400 | Merge: a per-file finding at a group's edit site is dropped with its comment insertion (one edit, the group row); remaining group/per-file splices that overlap **or touch** → both `internal: overlapping edits`, checked after `coalesce_comments`; a group and a per-file comment insertion at one offset conflict; `run.rs` `overlaps` unchanged | T43 N1 (`image_paths_literal_def_one_edit`); per-file comment insertions at one offset stay legal | changing `overlaps` globally (per-file drift); two edits at one scalar (double digest) |
| D401 | Rows: group row at the edit site (run file) else the first run use site else none; skip rows per distinct (use site, reason); order (line, column) per file; no dedup by (at, context); `variable` only at definition edit sites; `uses` when a site differs | V §5.4 step 9, §8, D285 | dedup by site (hides a second context) |
| D402 | VD30 suffix (≤ 3 sites, `… +n more`) through `term::escape`; texts from `Use.context`, `Definition.name`, `Occurrence.what` through `share::clip` | T43 N2, M4 | escaping only the name |
| D403 | Orphan note: pinned/updated definitions in `Project.orphans` files → `PassOut.orphans` → `Report.orphans` → `summary_orphan_note` | VD61, S51, row 72 | listing every orphan definition (noise) |
| D404 | Pre-scan: whole names `CI_REGISTRY_IMAGE`/`CI_REGISTRY` in run files → one `own_registry_path` before the model; a context file the model read naming them while the env has none → fetch and evaluate once more (L10), dropping the first model before the second is built (`rebuild` takes it by value; plan review H3c) | D320, VD60, VD72, L10 | scanning every repository file (reads outside the model) |
| D405 | `FsFiles::not_read()` drained after each project and printed as decision 7's warning, deduped by path with the walk's warnings (B.T32b, moved from B.T21 by V1d2b.T0: mapped to the walk's issue, same display path and message, so `diag::settle` dedups) | one warning per file per run | printing both (duplicates) |
| D406 | Snapshot inventory (`docs/plans/v1d2-snapshots.txt`, 8 files) and VAR0; drift corpus 1 byte-identical (S14), corpus 2 with variables recorded once (B.T33); D289 multiset extended to the pass's decision lines | outline items 14–16 | re-recording all snapshots (hides drift) |
| D407 | Adversarial lane at the binary: exact bytes + `assert_no_wrong_digest` with author-derived readers per job + distinct fake digests per `repo:tag` | V1d-1's highs were found by hand at this level; bytes are the criterion | model-level assertions only (miss routing and merge) |
| D408 | Timing/memory budget on the 2 MB extends-heavy config with variables: release wall ≤ 5 s, whole-pass peak heap ≤ 500 MB; also ≤ 500 MB for each hostile §G.4 shape at ≥ 90 % of the default cap through the whole pass with the post-check (plan review H3c) | T45 binding row; outline item 18 | no budget (regressions unseen); the realistic config only (a hostile shape is what the cap is for) |
| D409 | G1's per-file `skipped (templated host)` is replaced by the model's entry uses in both forms (V §16 C3b amended); the per-file text stays reachable only where the pass does not run (off Unix); with `exceeded` the target is claimed and its use is `Err(OVER)` → `skipped (<exceeded_reason(c)>)`, the cause named (D397; plan review L3; V1d2b.T0) | outline item 12 | keeping both rows (duplicate rows for one site) |

Part A uses D380–D391 (12 numbers, none taken from Part B's range). The plan review fixes (§L.2) amend D381, D383, D385–D387, D393, D399, D400, D404, D408, D409 in place; no new number.

### §D Behaviour

**D.1a Part A output changes (complete list).** (1) Walk (`walk.rs`): an unsafe in-repo `.gitignore`/`.ignore`/`info/exclude` → warning line `pin-toolkit: warning: <path>: ignore file not read (<reason>)` and the files it would hide are walked (before: followed, read, or hung). Before-states named (plan review L6): an unreadable ignore file was an error (exit 2) and is now that warning (`not readable`); a non-UTF-8 line was an error (exit 2, earlier lines kept) and is now decoded leniently with every line applied, no message; `info/exclude` behind a `.git` file was read without an owner check and is now read through it (owned by another user: warning `gitdir not trusted`, not read); a linked `info/exclude` was followed and is now refused with the warning; git's global excludes file that is a FIFO/device was skipped silently, one > 1 MiB was read, a read error was logged at debug only — now each gives the warning (a link is still followed). (2) `config show`: `strict-resolution = true` (global section), `[limits] project-units = <default>`, with `--no-variables`/`PIN_TOOLKIT_VARIABLES=false` two `pin.rules[i]` lines origin `cli`/`env`, `[plugins.gitlab-ci] strict-resolution = …` when set. (3) Schemas `crates/pin-toolkit/schemas/{global,repo}.schema.json`: `strict-resolution`, `plugins.gitlab-ci.strict-resolution`, `limits.project-units` (global only). (4) README: keys table rows, settings reference, environment list (`PIN_TOOLKIT_VARIABLES`, `PIN_TOOLKIT_STRICT_RESOLUTION`, `PIN_TOOLKIT_PROJECT_UNITS`), the V1d behaviour entry. (5) CLI: `--variables`/`--no-variables`, `--strict-resolution`/`--no-strict-resolution`, `--project-units`. (6) Warnings that name `strict-resolution` before the pass reads it (T30 L2; no pin, row or exit code changes): the guard warning `<flag or env> weakens strict-resolution below the defaults and config files` (`GUARD_CHECKS`; stderr, counted in the summary, JSON `warnings[]`) and the D177/D210 nested-project warning `project X: its config weakens strict-resolution compared with the start project …` (`projects.rs`); guard `no_strict_resolution_warns_only`. (7) The global `[plugins]` table (D349) changes the error text of an invalid global `[plugins.*]` key (T30 N3; `config/global.rs`); reachable only through the new key. Tests changed by name: `fs_glob_refuses_unsafe_gitignore` (replaced, D382), `env_names_are_the_known_set`, `flags_follow_leaf_rule` data, `key_names.rs`, `readme_keys.rs` expectations (new names only). No snapshot changes (SNAP0).

**D.1b Part B output changes.** Variable references resolved per V §5.4/§5.5 (rows at edit sites, `variable`/`uses` JSON keys, human suffix, skipped rows with the §5.6 texts, the orphan summary note, the G1 replacement), `strict-resolution` and `limits.project-units` in effect, decision 7 warnings from `FsFiles` (B.T32b), the off-Unix note, exceeded rows that name their cause (B.T5b, B.T10), the repository-lenient `strict-resolution` warning (B.T21b). The 8 inventoried snapshots change in B.T21; existing tests asserting `templated host` for computed hosts change in B.T21 (named there).

**D.2a Why Part A cannot drift otherwise.** WIRE0 keeps `run.rs` and the toolkit's `lib.rs` untouched (bar two `mod` lines), so no project model runs in the binary; `plan_image` is a sibling (D389); `component_plan`/`include_plan` keep the per-file wrappers' output (SNAP0); the `--no-variables` rules match only variable subjects, which the per-file path never decides (guard `no_variables_changes_no_literal_row`); decision 7 on safe trees equals the crate (oracle on 26 trees, A.T10a–T12), deviations only on unsafe or malformed files (D381).

**D.2b Snapshot inventory reasons.** In: the 4 fixtures with variable references the binary now groups (`ci-components`: computed-host components; `ci-images-edge`, `ci-include-components`, `ci-pipeline`: `$` images/includes) × `pin` × {human, json}. Out: pin-gitlab-ci `…__file.snap` (per-file driver), `ci-update-helm-oci` × 4 (helm-oci script targets stay per-file; expected unchanged, VAR0 proves it), drift snapshots (corpus 1 has no `$`).

**D.3 Carry-overs (outline §2, §5, §7; §14.1; reviews) → home.**

| Item | Home |
|---|---|
| Outline 1 DynPlugin entry + resolve_use (images, components N8, includes) | B.T1, A.T18–T21 |
| 2 ProjectEnv + pre-scan L10 (D320) | A.T25, B.T16, B.T3 (`rebuild`) |
| 3 keys (D288, D349, D348 wiring) | A.T13–T16, A.T6 |
| 4 image-paths, kinds, ignore in the pass (D334, VD9, VD10) | A.T6 (via `Selection`), B.T4 |
| 5 FsFiles from the table, seam, cfg(unix), Overlay, claims dropped, invariant, `%NAME%` per-file | B.T17, B.T18a/b, B.T21, B.T3, A.T6 |
| 6–8 steps 3–5, VD15, VD63 | B.T4–T6 |
| 9 route, comments, row 36 vs NOT_VERBATIM, N1, PI | B.T7, B.T8, B.T11, A.T5 |
| 10 post-check, `Project.exceeded` | B.T9a, B.T9b, B.T10 |
| 11 write once, context never written, D78 | B.T18b, B.T11, Invariants |
| 12 rows, VD30, N2, C3b/G1 | B.T12–T14, A.T7, B.T21, B.T30 |
| 13 orphan note | B.T15, B.T18b, B.T32 |
| 14 D289 | B.T33 |
| 15–16 inventory, VAR0, corpora | B.T2, B.T21, B.T33 |
| 17 binary acceptance | B.T27–T32 (§E) |
| 18 timing | A.T24 (cap, two models), B.T34 (whole pass, hostile at the cap) |
| 19 reviews | A.T22, A.T26, A.T30, B.T20, B.T35, B.T39 |
| 20 README | A.T28, B.T37 |
| 21 close-out | A.T29, B.T38 |
| §5 T45: memory-honest units, `project-units` | A.T23a–T24, A.T17, A.T6 |
| §5 decision 7 (walk.rs + FsFiles) | A.T1b, A.T8–T12 (T10a–c) |
| §5 R-3, R-4, R-6 (entry gates) | A.T2a, A.T2b, A.T3a–T3c, A.T4, A.T12; enforced at B.T21 |
| §5 M4 clip, N2 escape, N4 close-out text | B.T13, B.T14, B.T37 |
| §5 M2 residuals (one file above ≈ 2.17 MB = cap / 9 bytes, T30 M1; project() twice, budget per run) | B.T37 (README), B.T9a (post-check model has its own meter: `project()` starts a fresh `Meter`; two live models budgeted by A.T24's `two`), B.T35 |
| §5 M5 residuals (TOCTOU, `.git` file, host excludes) | A.T10b (`.git` file through D182), A.T10c (host excludes bounded), A.T26, B.T35, §J |
| §5 T45 M-4 (git index) | §J, B.T37, §L L11 |
| §5 shared ignore builder (third copy) | A.T9–T12 (T10a–c) |
| §5 rows no dedup, D285 order, D291–D293 | B.T13, B.T18a, B.T27 (S15) |
| §5 new pass walks memoised + budget tests | §K R3 |
| §5 GitLab ground truth | §J (owner-run) |
| R-7 (field doc of `exceeded`) | A.T6 (doc line: the occurrence-scan cut is not covered) |
| Part A carry-overs (T22, T26, T30 reviews; §L.1a/b; §J; outline §8; §14.1; orchestrator notes) | table "Part A carry-overs into Part B (V1d2b.T0)" |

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
| S7 | G `s07_job_override` (T29); X2 `adv_extends_job_override` (T24b) | bind job var in global scope → red |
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
| V1d-1 highs W1–W5, H-1 (PA–PH incl. PC, PC2, PC3, realistic), PI (alias, `!reference`), H-2 (incl. PD, PE), R-1 (P1–P4), R-2–R-4, M1, N1 | X1 T22, T23a, T23b, T25; X2 T24a, T24b, T24c, T26 (one test each, §G.1) | per task |
| R-3 `extends` route (plan review H2): added job key over a chain value, binding on a template, outer from the chain, added `extends:`, added `inherit:` | unit `conditional_added_job_key_blocks_extends` (A.T3b), `conditional_added_template_binding_blocks`, `conditional_added_binding_outer_from_extends` (A.T2b), `conditional_added_extends_blocks`, `conditional_added_inherit_blocks` (A.T3c); X2 `adv_r3_added_*` (B.T24c); B.T21 gate | `inherited_value` reads `default:` only → A.T3b red; `outer_def` = global only → A.T2b red; skip `Inherit` → A.T3c and B.T24c red |
| PI through `!reference` (M6) | unit `reference_of_use_site_blocks` (A.T5); X1 `adv_pi_reference_of_use_site` (B.T23b) | skip `!reference` reads → red |
| Decision 7 | unit A.T8–T12 (oracle at `IgnoreSet` A.T10a–c, at `walk()` A.T11, at `FsFiles` A.T12); `info_exclude_through_git_file`, `untrusted_gitdir_exclude_not_read` (A.T10b, H1); `worktree_info_exclude_still_applies` (A.T11); `global_excludes_symlink_followed`, `global_excludes_fifo_warns` (A.T10c, M3); S warning dedup (B.T32b) | per task |
| `--variables` over `PIN_TOOLKIT_VARIABLES=false` (L2) | C `cli_variables_overrides_env_false` (A.T14) | rules from the env value only → red |
| Helm templated target stays per-file (M4) | `helm_templated_target_stays_per_file` (A.T6); VAR0 on `ci-update-helm-oci` (B.T21) | claim by `contains('$')` → red |
| Memory at the cap (H3) | `hostile_shapes_cost_at_most_55_bytes_per_unit`, `units_linear_across_caps`, `two_models_fit_the_target_at_default` (A.T24); `pass_peak_memory_hostile_at_cap` (B.T34) | `NODE_UNITS` back → red; second post-check model → B.T34 red |
| Exceeded names its cause (T26 F5, T30 M2) | unit `exceeded_reason_names_the_cause` (B.T1a), `exceeded_groups_name_the_cause` (B.T5b), `post_check_exceeded_unresolves_every_group` (B.T10); X2 `adv_exceeded_writes_no_group_edit` (B.T26), `adv_scan_cut_writes_no_group_edit` (B.T24e, release) | one text for both causes → B.T5b red |
| Recorded tag at the version part; comment in its place (T22 M1, T26 L2) | unit `recorded_tag_read_at_sha_site`, guard `flow_include_comment_is_not_the_recorded_tag` (B.T6), `update_replaces_recorded_tag_at_edit_site` (B.T8); X1 `adv_m1_component_commit_recorded_tag`, `adv_m1_include_commit_recorded_tag`, `adv_l2_recorded_tag_at_sha_site` (B.T23c) | read at the use → B.T6 and B.T23c red; `trailing_comment` → B.T8 red |
| V1d-2a wrong-digest routes at the binary (V1d2b.T0) | X1 B.T23c (T22 H2 × 2, A.T4b, T22 M1 × 2, T26 L2), B.T25 `adv_r6_unsafe_gitignore_glob` (R-6); X2 B.T24d (T22 H1 A, B, J2; A.T3d; A.T3f; A.T2b R-3e), B.T24e (A.T2c; T26 H1 F1, F2, P2; T26 H2) | per task |
| Repository-lenient `strict-resolution` warns (T26 N5) | C `repo_lenient_strict_resolution_warns` (B.T21b); S `strict_resolution_*` (B.T32a) | warn for the global layer → B.T21b red |
| `FsFiles::not_read()` once (D405, T22 L4) | unit `not_read_maps_to_walk_issue`, S `fs_not_read_reported`, guard `decision7_warning_once_through_pass` (B.T32b) | absolute path display → two lines |
| Whole-pass memory, RSS and residuals (§L.1a L2; T30 residuals; T26 N4) | `pass_peak_memory_{large_config,hostile_at_cap,2mb_flow_file,dense_services_file}` (B.T34) | second post-check model → red |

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
async fn resolve_use(&self, _ctx: &Ctx, _u: &Use<Self::Target>, _p: &Self::Parsed, _d: &Decision, _recorded: Option<&str>) -> Plan;
```

**F.2 R-3** (`merge.rs`, `occur.rs`).

```rust
/// A key a conditional include's job map adds (D383).
/// `job` is a job or a hidden template (`.tpl`); for a template the readers are the jobs whose chain holds it.
pub(crate) struct Added { pub job: String, pub key: AddedKey, pub rel: String }
pub(crate) enum AddedKey { Variable(String), Job(String), Extends, Inherit }
// Shadowed { …, pub added: Vec<Added> }
/// The job scope's definition of `name` without the conditional addition: the `extends` chain (nearest first), then global (T2a global, T2b chain).
fn outer_def(job: &str, name: &str, without: &Added) -> Option<DefId>;
/// The value the job gets for key `k` without the conditional map: the chain (T3b), then `default:` honouring `inherit: default:` (T3a).
fn inherited_value(job: &str, k: &str, without: &Added) -> Option<Site>;
// close: for a in &shadowed.added { for job in readers_of(a.job) {      // a.job itself, or each job extending the template
//   Variable(n): def = outer_def(job, n, a); for u in uses_in(job) reading n: push(Occurrence { def, at: u.at, what: format!("not overridden when {} does not match", a.rel) })
//   Job(k):      if let Some(v) = inherited_value(job, k, a) { for each var x v reads in job's scope: push(Occurrence { def: def_of(x), at: site(v), what: …same… }) }
//   Extends:     for each key k the added chain supplies: as Job(k) with the without-value (inherited_value without the added chain, or the job's own unconditional value)
//   Inherit:     for each global def / default: value it cuts off that job reads unmatched: push(Occurrence { def, at: <job's reader>, what: …same… })
// } } each step ticks steps::tick()
```

**F.3 R-4 and PI** (`occur.rs`, `mod.rs`).

```rust
// R-4: per pipeline: scan records Read { site, at, what } instead of Defs::at_site(site);
// close(uses, scan, defs): for r in reads { for d in defs.at_site_all(r.site) { push Occurrence } }  (all pipelines' defs, after freeze_shadowed)
// PI: anchors: HashMap<Site /*anchored scalar*/, Vec<At /*alias reads*/>>, built once per file (memo);
//     references: HashMap<Site /*scalar a !reference resolves to*/, Vec<At /*!reference reads*/>>, from the same scan (M6);
// for each Use u with value Ok and u.at's scalar read outside u.at (alias first, then !reference; first by (file, line)):
//   u.value = Err(Failed { reason: Skip::new(Policy, format!("the reference is also read through {} at {}:{}", "an alias" | "!reference", clip(f), l)), defs: composed_defs(u), as_seen: None })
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
/// `Ok(None)` absent; `Err(reason)` refused (D381); bytes decoded lossily.
pub(crate) fn read_ignore(path: &Path, follow: bool) -> Result<Option<String>, &'static str>;
pub(crate) enum GlobalExcludes { FromGitConfig /* ignore::gitignore::gitconfig_excludes_path() */, At(PathBuf) /* test seam */, Off }
pub(crate) struct IgnoreOpts {
    pub names: &'static [&'static str], // walk: [".ignore", ".gitignore"]; FsFiles: [".gitignore"]
    pub git: bool,                       // .gitignore, info/exclude, global only when true (and any_git)
    pub trusted: fn(&Path) -> bool,      // gitdirs behind a `.git` file (D182): config::git_dir_trusted
    pub global: GlobalExcludes,
    pub ceiling: Option<PathBuf>,        // no level above it (test seam; None = up to `/`)
}
pub(crate) struct IgnoreSet {
    o: IgnoreOpts, root: PathBuf,
    files: Mutex<HashMap<(PathBuf, &'static str), Option<Arc<Gitignore>>>>, // per (dir, name), memo
    repo: Mutex<HashMap<PathBuf, bool>>,                                       // dir holds .git (dir|file) or .jj (dir)
    exclude: Mutex<HashMap<PathBuf, Option<Arc<Gitignore>>>>,                  // per repository level
    global: OnceLock<Option<Gitignore>>,                                       // rooted at the process cwd
    not_read: Mutex<Vec<NotRead>>, errors: Mutex<Vec<ignore::Error>>,
}
impl IgnoreSet {
    pub(crate) fn new(root: &Path, o: IgnoreOpts) -> Self;
    /// Per kind across levels, deepest first (ignore's `matched_ignore`): .ignore (all levels) >
    /// .gitignore (to the first repository level) > info/exclude (first repository level) > global; `!x` stops.
    pub(crate) fn ignored(&self, path: &Path, is_dir: bool) -> bool;
    pub(crate) fn not_read(&self) -> Vec<NotRead>;
    pub(crate) fn errors(&self) -> Vec<ignore::Error>;
}
// exclude of a repository level d: d/.git is a dir → d/.git/info/exclude;
//   a file → match pin_core::git::linked_git_dirs(d, o.trusted) {
//     Ok(Some(Linked { common: Some(c), .. })) => c/info/exclude,
//     Ok(Some(Linked { common: None, .. })) | Ok(None) => none (silent, as the crate),
//     Err(Refused::Untrusted) => NotRead { d/.git, "gitdir not trusted" },
//     Err(NotRegular | TooLarge) => NotRead { d/.git, "not a regular file" | "larger than 1 MiB" } }
//   every exclude file: read_ignore(path, follow = false)
// walk.rs: WalkBuilder::new(dir).ignore(false).git_ignore(false).git_global(false).git_exclude(false)
//   .parents(false).hidden(false).filter_entry(move |e| e.file_name() != ".git" && !set.ignored(e.path(), is_dir(e)))

// pin-core git.rs (A.T1b): extracted from config_path's `.git`-file branch, behaviour unchanged
pub struct Linked { pub gitdir: PathBuf, pub common: Option<PathBuf> }
pub fn linked_git_dirs(root: &Path, trusted: impl Fn(&Path) -> bool) -> Result<Option<Linked>, Refused>;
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
pub(crate) async fn component_plan(ctx: &Ctx, parts: &ComponentParts, d: &Decision, recorded: Option<&str>) -> Plan; // as built (T22 M1)
pub(crate) async fn include_plan(ctx: &Ctx, (host, project, reference): (&str, &str, &str), d: &Decision, recorded: Option<&str>) -> Plan; // as built (T22 M1)
async fn resolve_use(&self, ctx: &Ctx, u: &Use<Target>, p: &Parsed, d: &Decision, recorded: Option<&str>) -> Plan {
    match p {
        Parsed::Image(r) => plan_image(ctx, r, d, &composed_text(u)).await,
        Parsed::Component(parts) => policy::component_plan(ctx, parts, d, recorded).await,
        Parsed::Include { host, project, reference } => policy::include_plan(ctx, (host, project, reference), d, recorded).await,
    }
}
```

**F.8 Budget** (`budget.rs`). Charge points (A.T23b, today's values): `node_units()`, `key_units(bytes)`, `copy_units(bytes)`, `occ_units()` (0 today); weights set from the harness table in A.T24; `pub(crate) const MAX_UNITS: usize = pin_core::keys::DEFAULT_PROJECT_UNITS;`. Harness (A.T23a): `#[global_allocator] static A: Peak = Peak::new();` (`alloc`/`dealloc` update `live` and `peak` atomics; `reset_peak()`).

```rust
struct Row { shape: &'static str, cap: usize, units: usize, one: usize, two: usize }
fn measure(shape: &Shape, cap: usize) -> Row {
    let over = shape.build_over(cap);         // sized to exceed cap: the model stops at the cap
    let base = A.live(); A.reset_peak();
    let m = GitlabCi.project(&over, &env(cap), &sel()); let one = A.peak() - base; drop(m);
    let under = shape.build_under(cap);       // largest size whose model fits: 90–100 % of cap, not exceeded
    let base = A.live(); A.reset_peak();      // (size search on the meter readout: doubling + bisection, ≤ 20 builds)
    let first = GitlabCi.project(&under, &env(cap), &sel());
    let second = GitlabCi.project(&under, &env(cap), &sel()); // second model, first alive (post-check, H3c)
    let two = A.peak() - base; drop((first, second));
    Row { shape: shape.name, cap, units: /* meter readout */, one, two }
}
// A.T24: ∀ shape, cap ∈ {400_000, DEFAULT, 3*DEFAULT/2}: one ≤ 55 × cap;  ∀ shape: two(DEFAULT) ≤ 500 MB
// DEFAULT = floor(500 MB / max_shape(two(cand)/cand) / 500_000) × 500_000, re-measured at most twice
```

**F.9 `project_env::build`** — signature in A.T25 (`eff: &Effective`: hosts in config order from `config/mod.rs:184`, units from `limits.project-units`); the GitLab env type is whatever `Ctx` is built from (`env.gitlab.primary`, `env.gitlab.hosts`, `run.rs` tests l.2500); the implementer reads `lib.rs` around l.420 for where the run builds it and where the project's remote is known (`own_path`).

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
/// The one source of the exceeded texts (B.T1a; T26 F5, T30 M2; wording §L.1c Q1). Rows of an
/// exceeded first model: `skipped (<this>)` (B.T5b); of an exceeded post-check model:
/// `unresolved (internal: <this>)` (B.T10).
pub(crate) fn exceeded_reason(c: Exceeded) -> &'static str {
    match c {
        Exceeded::Budget => "the project model exceeds its limit (raise limits.project-units)",
        Exceeded::ScanCut => "the project model exceeds its scan limit (raise limits.project-units)",
    }
}

// DynPlugin (plugin.rs):
fn plan_project<'a>(&'a self, ctx: &'a Ctx, i: PassIn<'a>) -> LocalBoxFuture<'a, Option<PassOut>>;
// blanket impl: Box::pin(pass::plan(self, ctx, i))

pub(crate) async fn plan<P: Plugin>(p: &P, ctx: &Ctx, i: PassIn<'_>) -> Option<PassOut> {
    let env = prescan::env(ctx, i.files, i.env).await;                       // Lane F
    let mut project = p.project(i.files, &env, i.sel)?;
    let env = match prescan::again(ctx, i.files, &env).await {               // Lane F (L10)
        Some(e) => { project = rebuild(p, i.files, &e, i.sel, project)?; e } // drops the first model first (H3c)
        None => env,
    };
    let (states, parsed) = decide::uses(p, ctx, &project, &env, i.sel).await; // Lane P
    let groups = decide::check(&project, &states, i.files);                    // Lane P (parse errors in UseState)
    let sem = Semaphore::new(i.concurrency.max(1));                            // VD15
    let (per_file, plans) = both(per_file(p, ctx, &i, &project.claimed, &sem),
                                 resolve(p, ctx, &project, &states, &parsed, &groups, &sem)).await;
    let routed = route::edits(&project, &groups, plans, i.files);              // Lane T
    let routed = post::check(p, &i, &env, &project, routed);                   // Lane T (second model while `project` lives: A.T24 `two`)
    let merged = route::merge(per_file, &routed, &groups, &project, i.files);  // Lane T
    Some(rows::assemble(&project, &states, &groups, &routed, merged, i.files)) // Lane W
}
/// L10 re-evaluation; takes the first model by value and drops it before building (D404, H3c). Lane P.
fn rebuild<P: Plugin>(p: &P, files: &dyn ProjectFiles, env: &ProjectEnv, sel: &Selection, first: Project<P::Target>) -> Option<Project<P::Target>> { drop(first); p.project(files, env, sel) }
// prescan.rs
pub(crate) async fn env(ctx: &Ctx, files: &dyn ProjectFiles, env: &ProjectEnv) -> ProjectEnv;
pub(crate) async fn again(ctx: &Ctx, files: &dyn ProjectFiles, env: &ProjectEnv) -> Option<ProjectEnv>;
// run.rs (Lane F)
pub type RepoReader<'a> = dyn Fn(&Path, Vec<ProjectFile>, u32) -> io::Result<Box<dyn ProjectFiles + Sync>> + 'a; // Err → per file (L8)
pub struct Repo<'a> { pub root: &'a Path, pub reader: &'a RepoReader<'a>, pub env: ProjectEnv }
pub async fn run_project_in(routes: &[Route<'_>], ctx: &Ctx, o: RunOptions, repo: &Repo<'_>) -> Report;
// run/pass/fake.rs (B.T1b, #[cfg(test)]): FakeTarget; FakeModel { project: Project<FakeTarget>, calls: Counters, in_flight: AtomicUsize, live: Arc<AtomicUsize>, live_at_entry: Mutex<Vec<usize>> } + impl Plugin
```
`both` = the crate's own `join_all` pattern (`plugin.rs`, after the blanket impl) over two futures; no new dependency. Stubs (B.T1): `prescan::env` → `env.clone()`, `again` → `None`, `decide::uses` → every use `UseState::default()`, `check` → no group, `route::edits` → empty, `post::check` → identity, `merge` → per-file only, `rows::assemble` → per-file rows only.

**F.11 Decide** (`decide.rs`): `pub(crate) async fn uses<P: Plugin>(p, ctx, project, env, sel) -> (Vec<UseState>, Vec<Option<P::Parsed>>)`; `pub(crate) fn check<T>(project: &Project<T>, states: &[UseState], files: &dyn ProjectFiles) -> Vec<GroupPlan>` (a representative's parse error is `states[rep].parse_err`); group class → `Where` by `Class` (literal / variable / variable-part).

**F.12 Route, post, merge**: `pub(crate) fn edits<T>(project: &Project<T>, groups: &[GroupPlan], plans: Vec<(usize, Plan)>, files: &dyn ProjectFiles) -> Vec<Routed>`; `pub(crate) fn check<P: Plugin>(p: &P, i: &PassIn<'_>, env: &ProjectEnv, first: &Project<P::Target>, routed: Vec<Routed>) -> Vec<Routed>` (B.T9a compare: changed = differs, missing or new, outside every edited group; B.T9b blame: `fn blame(changed: &Use, edited: &[Routed], first, second) -> Option<Vec<usize>>`, `None` = unattributable → all; B.T10 rounds); `pub(crate) fn merge<T>(per_file: BTreeMap<FileId, Result<Vec<Planned>, ScanError>>, routed: &[Routed], groups: &[GroupPlan], project: &Project<T>, files: &dyn ProjectFiles) -> BTreeMap<FileId, Result<Vec<Planned>, ScanError>>`; `fn touch(a: &Splice, b: &Splice) -> bool { a.start == b.start || a.end == b.start || b.end == a.start }` (applied with `overlaps` between a group splice — value edit or comment insertion — and a per-file splice only, after `coalesce_comments` on the per-file side; B.T11).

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
- H-1 PC: `variables: {TAG: &t "1.0"}`; `a: {image: reg/app:$TAG}`; `b: {script: [*t]}` (final-review l.74). PC3: `b: {parallel: {matrix: [{VER: !reference [variables, TAG]}]}, image: reg/lib:$VER}` (l.75).
- PI: `variables: {REG: r1.example.com}`; `a: {image: &i "$REG/app:1.0"}`; `b: {parallel: {matrix: [{IMG: [*i]}]}, script: [docker pull $IMG]}`.
- PI-r (M6): `variables: {REG: r1.example.com}`; `a: {image: "$REG/app:1.0"}`; `b: {variables: {REG: r2.example.com}, script: [!reference [a, image]]}` → `a`'s use blocked (b would pull `r2…/app:1.0@<r1 digest>`).
- H-2: `variables: {VERSION: "1.0", IMAGE: registry.example.com/app:$VERSION}`; `include: [{local: ci/arm.yml, rules: [{if: $ARM}]}]`; `build: {image: $IMAGE}`; `ci/arm.yml`: `variables: {IMAGE: registry.example.com/app-arm:$VERSION}`.
- H-2 PD: base `job: {variables: {IMG: reg/lib:$TAG}, image: $IMG}`, conditional over `job: {variables: {IMG: reg/app:$TAG}}`, `other: {image: reg/app:$TAG}`, global `TAG` (final-review l.133). PE: base `job: {script: [echo $TAG]}`, over `job: {script: [echo hi]}`, `a: {image: reg/app:$TAG}` (l.134) → `TAG` blocked.
- R-1 P1: `include: [base.yml, {local: over.yml, rules: [{if: $X}]}]`; `other: {image: reg/app:$TAG}`; `job: {extends: .tpl, variables: {TAG: "2.0"}}`; `base.yml`: `.tpl: {image: reg/lib:$TAG}`; `over.yml`: `.tpl: {image: reg/app:$TAG}`.
- R-1 P2: `job: {variables: {TAG: "2.0"}, image: reg/app:$TAG}`; base `default: {before_script: [echo $TAG]}`; over `default: {before_script: [echo hi]}` (review-t45 l.86). P3: base `b: {script: !reference [.s, script]}`, `.s: {script: [echo $TAG]}`; over `b: {script: [echo hi]}` (l.87). P4: base `b: {extends: .s}`, over `b: {extends: .t}`, images in `.s` (`reg/lib:$TAG`) and `.t` (`reg/app:$TAG`), job-level `TAG` (l.88).
- R-2 P7: `include: 'ci/*.yml'`; `b: {image: reg/lib:$TAG}`; `ci/a.yml`: `variables: {TAG: "1.0"}`, `job: {image: reg/app:$TAG}`; listing made incomplete (unreadable `ci/sub/`).
- R-3 P5: `include: [base.yml, {local: over.yml, rules: [{if: $X}]}]`; `variables: {TAG: "1.0"}`; `other: {image: reg/app:$TAG}`; `base.yml`: `job: {image: reg/lib:$TAG}`; `over.yml`: `job: {variables: {TAG: "2.0"}}`.
- R-3b: `include: [base.yml, {local: over.yml, rules: [{if: $X}]}]`; `variables: {TAG: "1.0"}`; `base.yml`: `default: {image: reg/lib:$TAG}`, `job: {variables: {TAG: "2.0"}, script: [x]}`; `over.yml`: `job: {image: reg/app:$TAG}` → `job`'s own `TAG` (`base.yml:2`) blocked. (The global `TAG` is already blocked in V1d-1: the `default:` image is itself a use; leg G1.)
- H-2n (T3d): `.gitlab-ci.yml` `include: [base.yml, mid.yml]`, `build: {image: $IMAGE}`; `base.yml` `variables: {VERSION: "1.0", IMAGE: reg/app:$VERSION}`; `mid.yml` `include: [{local: over.yml, rules: [{if: $X}]}]`; `over.yml` `variables: {IMAGE: reg/app-arm:$VERSION}` → `VERSION` blocked.
The R-3 shapes below share `include: [base.yml, {local: over.yml, rules: [{if: $X}]}]` and `other: {image: reg/app:$TAG}` in `.gitlab-ci.yml`; each would pin `TAG` with the `app` digest while the unmatched pipeline pulls `lib:…@<app digest>` (plan review H2).
- R-3t (binding on a template): `variables: {TAG: "1.0"}`; `base.yml`: `.tpl: {script: [x]}`, `job: {extends: .tpl, image: reg/lib:$TAG}`; `over.yml`: `.tpl: {variables: {TAG: "2.0"}}` → global `TAG` blocked.
- R-3e (outer from the chain): `variables: {TAG: "9.9"}`; `base.yml`: `.base: {variables: {TAG: "1.0"}}`, `job: {extends: .base, image: reg/lib:$TAG}`, `other2: {extends: .base, image: reg/app:$TAG}`; `over.yml`: `job: {variables: {TAG: "2.0"}}` → `.base`'s `TAG` blocked.
- R-3c (key over a chain value): `variables: {TAG: "1.0"}`; `base.yml`: `.tpl: {image: reg/lib:$TAG}`, `job: {extends: .tpl, variables: {TAG: "2.0"}, script: [x]}`; `over.yml`: `job: {image: reg/app:$TAG}` → `job`'s own `TAG` blocked (`.tpl` is itself a use, so the global `TAG` already was; leg G1).
- R-3x (added `extends:`): `variables: {TAG: "1.0"}`; `base.yml`: `default: {image: reg/lib:$TAG}`, `.app: {image: reg/app:$TAG}`, `job: {variables: {TAG: "2.0"}, script: [x]}`; `over.yml`: `job: {extends: .app}` → `job`'s own `TAG` blocked (the `default:` image is itself a use, so the global `TAG` already was; leg G2). R-3xv: `base.yml` `.vars: {variables: {TAG: "2.0"}}`, `job: {image: reg/lib:$TAG}`; `over.yml` `job: {extends: .vars}` → global `TAG` blocked.
- R-3i (added `inherit:`): `variables: {TAG: "1.0"}`; `base.yml`: `job: {image: reg/lib:$TAG}`; `over.yml`: `job: {inherit: {variables: false}}` (matched: `job`'s `$TAG` undefined; unmatched: global `TAG`). R-3id: R-3b's `base.yml`; `over.yml` `job: {inherit: {default: false}, image: reg/app:$TAG}` → `job`'s own `TAG` blocked. R-3ib: `base.yml` `default: {before_script: [docker pull reg/lib:$TAG]}`, `job: {variables: {TAG: "2.0"}, image: reg/app:$TAG}`; `over.yml` `job: {inherit: {default: false}}` → `job`'s own `TAG` blocked.
- R-4 P6: run files `.gitlab-ci.yml` (`include: [f.yml, g.yml]`, `g.yml` overrides `TAG`) and `other.yml` (orphan root: `include: f.yml`, `a: {image: reg/app:$TAG}`, `b: {parallel: {matrix: [{VER: ["2"]}]}}`); `f.yml`: `variables: {TAG: &t "1.0"}`, `b: {parallel: {matrix: [{VER: [*t]}]}, image: reg/lib:$VER}`.
- M1 (D379): `include: [{local: base.yml}, {local: over.yml, rules: [{if: $X}]}]`; `a: {image: other:$TAG}`; `base.yml` `TAG: 1.0`; `over.yml` `TAG: 2.0`; orphan `p2.yml`: `include: base.yml`, `b: {image: app:$TAG}`.
- N1: `plugins.gitlab-ci.image-paths = ["variables.TOOLS_IMAGE"]`; `variables: {TOOLS_IMAGE: reg/tools:1.0}`; `job: {image: $TOOLS_IMAGE}` → one edit at `TOOLS_IMAGE`, one row (group, `variable = TOOLS_IMAGE`).
- Trigger (row 44): parent `variables: {TAG: "1.0"}`, `deploy: {trigger: {include: child.yml, forward: {yaml_variables: true}}}`, `build: {image: reg/app:$TAG}`; `child.yml`: `job: {image: reg/lib:$TAG}`.

**G.2 Oracle trees** (A.T10a–c, A.T11, A.T12; plan review H1, M2). Every tree is a scratch root with a `.git` directory unless named: (1) `*.yml` + `!keep.yml`; (2) `/top.yml` anchored; (3) `build/` dir-only; (4) `a/.gitignore` `*.yml`, `a/b/.gitignore` `!x.yml`; (5) `.ignore` `x.yml` vs `.gitignore` `!x.yml` in one directory; (6) kinds across levels: root `.ignore` `x.yml` + `a/.gitignore` `!x.yml` (`a/x.yml` ignored); (7) `.git/info/exclude` `secret.yml`; (8) nested repository `sub/.git` with its own `.gitignore` (the parent's rules stop there); (9) worktree: `main/.git/` (`info/exclude` `secret.yml`, `worktrees/wt/commondir` = `../..`), `wt/.git` file `gitdir: <abs>/main/.git/worktrees/wt`, walk root `wt`; (10) submodule layout: `sub/.git` file `gitdir: <abs>/mods/sub` without `commondir`, `mods/sub/info/exclude` `secret.yml` (not read, as the crate) and the root `.gitignore` stopping at `sub` (`saw_git` at a `.git` file); (11) walk root below the git root (`sub/` walked; the root `.gitignore` applies through `parents`); (12) UTF-8 BOM on line 1 and CRLF line ends; (13) a `.jj` directory as a repository level (`sub/.jj`); (14)–(26) = (1)–(13) with `gitignore = false`. Not oracle trees (hand-derived, A.T10a/b): outside a repository (`ceiling` seam: under `.tmp` the crate always sees the host worktree's `.git`); a relative `gitdir:` (the crate resolves it against the process cwd); an untrusted gitdir; non-UTF-8 lines (the crate stops with an error). Oracle: `WalkBuilder` with `$B`'s `walk.rs` options (`FsFiles`: `$B`'s `list()` options); property: equal file sets.

**G.3 Strict table** (A.T16): (global key layer/value, plugin key layer/value) → effective: (G t, —) t; (G f, —) f; (G t, G f) f (tie → plugin); (G f, R t) t; (R f, R t) t (tie → plugin); (C f, R t) f; (E f, G t) f; (—, —) t.

**G.4 Budget shapes** (A.T23a/T24, B.T34): flat (2000 jobs × 200 globals × 50 includes, `mod.rs:981`), extends-heavy (60 globals; `.rules-a` 35 rules; `.base` image, before_script, cache, artifacts, 20 variables; jobs `extends: [.base, .rules-a]` with 3 variables and a 4-line script; 2500 jobs ≈ 413 KB, 12 000 jobs ≈ 1.98 MB), merge fan-out (`<<:` K = M = 1560), long keys (keys of 4 KB), four 1 MB flow sequences; plan review M9: occurrence scan near `MAX_OCC_STEPS` (`occur.rs:30`: many readers × many definitions, e.g. 1500 jobs × 1300 `$V_<n>` reads in scripts), alias bomb (anchors nesting 9 levels × 10 aliases each, billion-laughs style), `parallel: matrix` fan-out (200 jobs × matrix 10 × 10 × 10), roots × shared includes (50 run-file roots each including the same 40 files), deep `extends` chains (2000 jobs on 50-deep chains). Each shape has `build_over(cap)` and `build_under(cap)` (§F.8). B.T34 adds 200 `image: $IMG_<n>` uses with `IMG_<n>` globals to the 2 MB config and one pinnable group to each hostile shape.

**G.5 Post-check backstop shape** (B.T19, B.T26): `variables: {TAG: "1.0"}`; `j1: {image: reg/app:$TAG}`; `j2: {image: reg/app:$TAG-slim}` → rule 1 refuses (`app:1.0` vs `app:1.0-slim`); with rule 1 planted off, the post-check refuses (`unresolved (internal: edit changes another reference)`); with both off, red.

**G.6 Drift corpus 2** (B.T33): `ci-variables.yml` = S1 (`GO_IMAGE` used twice), S3 (`TAG` + `app:$TAG`), S5 (`APP_VERSION` also in `script`), S10 (`IMG: "$REG/app:$TAG2"`), `image: $REG/app:1.2`, a component `$CI_SERVER_FQDN/g/p/name@1.2.0`, and one literal image (per-file).

### §H Type checking and testing strategy

- No principles document exists in the repository (no `AGENTS.md`); the gate is the Invariants above, checked per task (verify/check) and per part (sweeps T27/B.T36, reviews).
- Type checker: `rustc` + `clippy -D warnings` (per task in `verify:`, every feature leg at lane ends via LEGS/V_CORE). Expected rejections: missing `strict`/`units` fields in literals (A.T1a lists them), the `resolve_use` arity (A.T1a), `rebuild` taking the first model by value (a later use of it does not compile, B.T3), `RepoReader`'s `io::Result` (B.T17), private types in `DynPlugin::plan_project` (the pass types are `pub` in a private module, D392), `#![cfg(unix)]` `FsFiles` used off Unix (B.T21's `cfg` gate; `cargo check --target` for a non-unix target is not available offline: §J).
- pin-core unit: pass steps on `run/pass/fake.rs`'s `FakeModel` over `MemFiles` (B.T3–T18b); `linked_git_dirs` refactor guarded by the existing git.rs trust tests (A.T1b); `plan_image` ≡ `pin_inline_image` property (A.T18); suffix (B.T14); key rows (A.T13–T17). Needs `--all-features` (MemFiles, yaml).
- pin-gitlab-ci pipeline unit: entry gates and budget tests (A.T2a–T7); integration with wiremock fakes: `tests/resolve_use.rs` (A.T19–T21), `tests/budget_memory.rs` (counting allocator, one test thread; A.T23a–T24, B.T34), `tests/pass_flow.rs` (B.T19).
- pin-toolkit unit: `ignore_files`, `walk`, `project_files`, `project_env`, `enable` (scratch roots with `.git`); integration (binary): `config_layers.rs`, `limits.rs`, `readme_keys.rs`, `variables_*.rs`, `drift.rs`.
- Properties (expectations derived, not pinned): decision-7 oracle on 26 trees at `IgnoreSet` (A.T10a–c), `walk()` (A.T11) and `FsFiles` (A.T12); `plan_image` equivalence (A.T18); VD16 and "bytes outside the edits identical" over the fixture corpus (B.T19, V §10); idempotence (S15, D293); `assert_no_wrong_digest` (B.T22–T26 incl. T23a/b, T24a–c); claim invariant (guard, V1d-1); units ≤ 55 B/unit at three caps and two models ≤ 500 MB (A.T24). Literals only where the literal is the criterion: reason texts, the warning line, the suffix, the summary note, the exact bytes of adversarial files.
- E2E: the binary against wiremock registry + GitLab fakes (support `fakes`), human + JSON + files, exit codes.
- Nix: NIX at both sweeps.
- A layer that does not apply: property-based fuzzing of YAML shapes (not in the toolchain; the adversarial table and the oracle stand in; §J).

### §J Coverage gap (what a human runs)

- GitLab ground truth (owner-run, outline §5): a project with the S1/S3/S8 shapes pushed to a real GitLab, the pinned pipeline runs and pulls the pinned digests; Runner expansion of `$VAR` in `image:` and `services:`; settings/group/instance variables overriding a pinned definition (N4, documented caveat).
- Off Unix: the per-file fallback and the note are compile-gated only (no Windows/macOS runner here); `read_ignore`'s non-unix TOCTOU between `symlink_metadata` and `open`.
- Unix: `dir_readable` canonicalises a `.git` link and opens by path later; a concurrent local attacker could swap it in between (accepted, T26 N2).
- Follow boundary (T26 L1, deviation from D381 found by the fix review F6): a jj-only repository nested in a git work tree (e.g. under a `~/.git` dotfiles repository) takes the outer `.git` level as its boundary; an in-tree ignore link between the two is refused and its patterns do not apply (before T26 it was followed). Not covered by the oracle trees.
- `.git` as a file: in a worktree (`gitdir:` + `commondir`) `info/exclude` is read through the owner-checked gitdir (D381, D182; A.T10b); a gitdir without `commondir` (submodule layout) → its `info/exclude` is not read, as the crate at `$B` (git reads `<gitdir>/info/exclude`); a `.git` directory is not owner-checked (as at `$B`). Host global excludes follow the host's `core.excludesFile` (outside the repo, links followed by design, read bounded); the `ignore` crate's own reads of the git config files that name it (`$GIT_CONFIG_GLOBAL`, `~/.gitconfig`, XDG, system) stay unbounded (host files outside the repository; a FIFO there would block).
- Tracked-but-ignored files (`git add -f`) are invisible to include globs (T45 M-4; README); a git-index listing is not built (§L L11).
- Timing and memory on other machines (D408 numbers are this machine's; heap measured by the allocator, not RSS).
- `CI_JOB_TOKEN` fetches and relative URL roots of `CI_SERVER_FQDN` (V §10 human list).
- Flow-style include comments (T22 M1, conservative): in `include: [{project: g/p, ref: <sha40>}]  # v1` the comment follows `}`, so the pass reads no recorded tag (D355 shape) and the commit-pinned include stays `ok` with no request; the per-file path reads that comment. No edit and no wrong digest, but a moved tag is not reported there (B.T6 guard, B.T37).
- `server()` (T26 N3, kept: §L.1c Q3): when the origin's host differs from an explicit primary and is not listed, `CI_SERVER_*` is computed from the primary; a component pinned through it names a SHA the origin's instance may lack (a broken pipeline, not a wrong digest).

### §K Risks

- R1 (top) A digest of one artifact written where another is read. Mitigation: entry gates before enabling (B.T21 refuses to commit otherwise), share check, post-check (VD16), merge rule (D400), PI (D385), the adversarial lane at the binary with author-derived readers (D407), two reviews at the pass (B.T20, B.T35), final review re-deriving shapes (B.T39).
- R2 Decision 7 changes which files a normal walk lists. Mitigation: oracle property against the crate on 26 trees (§G.2) at `IgnoreSet`, `walk()` and `FsFiles` (A.T10a–T12), worktree `info/exclude` kept (A.T10b, A.T11 guard), deviations each named and tested (D381), every existing walk test kept.
- R3 Unbounded work on hostile input. Every new walk and its bound: added bindings (`added_bindings_budget`, A.T2a), added keys through chains (`added_keys_budget`, A.T3c), recorded alias reads (`recorded_reads_budget`, A.T4), anchors × aliases (`use_alias_scan_budget`, A.T5), ignore matchers (memo per directory, `matcher_memoised_per_dir`, A.T9; only the walked path's ancestor chain stays alive, `ignore_memo_bounded_by_depth`, T26 M2), decide (`decide_budget`, B.T4), check (`check_budget`, B.T5), post-check compare (`post_check_budget`, B.T9a; its model is metered by its own `Meter`; two live models within A.T24's `two`), rows (`rows_budget`, B.T13), pre-scan (≤ 1 re-evaluation, the first model dropped first, B.T3/B.T16), units (`hostile_shapes_cost_at_most_55_bytes_per_unit`, `units_linear_across_caps`, `two_models_fit_the_target_at_default`, A.T24; whole pass B.T34), the occurrence scan (`MAX_OCC_STEPS` steps; a cut scan sets `exceeded`, `occ_cut_fails_every_use`, T26 H2; its memory metered through `occ_units` = 14, `occdense`, T26 M1), global excludes (one bounded read per `IgnoreSet`, A.T10c).
- R4 Implementers hit the 150-request cap. Mitigation: ≤ 7 tasks per lane and ≤ ~6 per implementer (Lane G runs as two legs G1/G2), B2 lanes are tests only (X split into X1/X2), large tasks split (T2a/b, T3a–c, T10a–c, T23a/b, B.T9a/b, B.T18a/b, B.T23a/b, B.T24a–c), every task names its files. After V1d2b.T0: P 5, T 6, W 4, F 4, X1 5, X2 6, A 3, S 4, D 2 tasks; X2 at 6 is one leg at the limit (a seventh task would split it).
- R5 Reweighting units moves the existing guards. Mitigation: harness and charge-point refactor land first without changing any value (A.T23a/b); weights and the default in one commit (A.T24); guards not edited; a red guard, or a default too small for the 2 MB extends-heavy config with two live models, stops the lane for an orchestrator decision.
- R6 Part A's settings look effective before Part B. Mitigation: documented (README, settings reference), guard `no_variables_changes_no_literal_row`; §L L1.
- R7 Alias rounds (D291) with the pass. Mitigation: `alias_round_plans_on_written_bytes` (B.T18a), S15.
- R11 The two-model default may be too small for realistic configs (H3c vs the T45 row). Mitigation: A.T24 measures both and stops for a decision instead of picking one silently.
- R8 Snapshot drift beyond the inventory. Mitigation: VAR0 in every Part B verify from T21 on.
- R9 VD15 changes request interleaving and debug order. Mitigation: D289 multiset (B.T33); stdout of corpus 1 byte-identical.
- R10 Unit tests run on `MemFiles`, the binary on `FsFiles`. Mitigation: binary lanes X/A/S; `files_contract` on both (V1d-1).

### §L Open for main

**L.1 Decisions** (recommendation first; main may veto any).
- L1 [decided by the planner per main's instruction] Part A's settings are **visible** (config show, schemas, README keys table, CLI) and documented as read by the variable pass (V1d-2b), with "until then they are shown and validated and change no output" in README; B.T37 removes the sentence. Why: `KEYS` renders the README table and the schemas, so hiding needs a `Show` change now and a second output change later; the guard `no_variables_changes_no_literal_row` proves the no-op. Rejected: hidden until 2b; keys only in 2b (2a would merge the gates without their switch).
- L2 [resolved by A.T24 fix `0e20308`, T30 L1] `limits.project-units` bounds `[100 000, 100 000 000]` (100 M × 25 B ≈ 2.5 GB of heap: an operator raises it knowingly, D387) and the default 19.5 M from A.T24's measurement (two live models within 500 MB, plan review H3c). Was `[100 000, 20 000 000]` here.
- L3 [open] Off Unix: per-file only, one default-level note per run `pin-toolkit: note: CI variables are resolved on Unix only; this run pins per file`. Recommend: default level (silent degradation would surprise); alternative: verbose only.
- L4 [open] D397: with `Project.exceeded`, literal per-file pins still happen (S14), only groups are blocked. Recommend: accept (main's A2 note read as "no project edit").
- L5 [open] New user-visible texts: `not overridden when <rel> does not match` (outline), `the reference is also read through an alias at <f>:<l>` (PI), `internal: reference not modelled` (D386), and the spec's `edit site has escapes`, `no safe place for comment`, `internal: uses route differently`, `internal: edit changes another reference`. Recommend: accept the three new ones.
- L6 [open] Above the git root, an ignore file that is a FIFO/device, unreadable or > 1 MiB is now absent with the warning (today `FsFiles` refuses the whole listing; `walk.rs` reads it). Links there are still followed. Recommend: accept (one rule everywhere).
- L7 [decided by main, §L.1a L7 and plan review H1] `.git/info/exclude` goes through the safe reader too (in-repo file, `follow = false`); with a `.git` *file* (worktree) it is read from the common dir resolved by `pin_core::git::linked_git_dirs` under the D182 owner check (untrusted → warning `ignore file not read (gitdir not trusted)`), because the binary at `$B` reads it there (`ignore` `resolve_git_commondir`); a gitdir without `commondir` (submodule) is not read, as at `$B`. (Superseded: "not read, follow the gitdir in V1g".)
- L8 [open] If the owner squashes `v1d2` into `main`, `B2` = that `main` commit and `v1d2b` is created from it (B.T0). Recommend: accept.
- L9 [open] D408 numbers (release wall ≤ 5 s, peak heap ≤ 500 MB on the 2 MB config). Recommend: accept; they mirror the T45 row.
- L10 [open] Review file naming: one directory `2026-11-27-v1d2/` for both parts, files suffixed `-2a`/`-2b`; the plan review covers both parts once (A.T0), Part B gets a delta review only if B.T0 changes scope. Recommend: accept.
- L11 [open] T45 M-4 (tracked-but-ignored files) stays a documented limit; a git-index listing would need `git` or a `gix` dependency (Cargo change). Recommend: document, decide in V1g.

#### §L.1a Orchestrator decisions (2026-11-27)

- L1 accepted: the Part A settings are visible and documented as "read by the pass (V1d-2b); until then they change no output", guarded by `no_variables_changes_no_literal_row`.
- L2 accepted: `project-units` bounds 100k–20M. The default comes from Lane U's measurement and is recorded with its numbers.
- L2 **decided** (A.T24, 2026-11-28): default 19.5 M (heap ≤ 500 MB for two models; RSS up to ≈ 700 MB on hostile shapes is accepted on CI runners); the upper bound is raised to 100 M (README: ≈ 25 B heap / ≈ 35 B RSS per unit; opt in knowingly). B.T34 asserts heap ≤ 500 MB and RSS ≤ 700 MB.
- Notes for the T26 security review (A.T24): (1) memory past the cap grows with the input, not with the units (`claim_over`, `discover_with`, `scan` over every file are unmetered); at 2× and 4× the over-cap size every §G.4 shape stayed ≤ 50 B heap per unit at 400 k, and a far larger input is bounded by the file-size limits only (B.T34 owns the whole pass); (2) RSS is 1.2–1.45 × the heap peak (fanout 663 MB at the default); (3) a raised `limits.project-units` (up to 100 M) is a deliberate memory opt-in of about 2.5 GB heap for one hostile model.
- L3, L5, L8, L9, L10, L11 accepted as recommended.
- L4 accepted: consistent with D373 as amended in T43; literal per-file pins are unaffected by `exceeded`.
- L6 accepted: one rule for unsafe ignore files everywhere. Links above the git root stay followed, because user-level excludes (e.g. `~/.config/git/ignore`) are often symlinks from dotfile managers such as Home Manager.
- L7 accepted, provided today's binary does not read `info/exclude` through a `.git` file either (verify in Lane I; if it does, keep reading it through the M-C trusted-gitdir seam, D182). Not reading it would be a regression for worktree users.
- L7 **decided** (plan review H1, 2026-11-27): the condition holds — `walk.rs:146` and `FsFiles::list` use `git_exclude(true)`, and `ignore`'s `resolve_git_commondir` follows a `.git` file. Decision 7 keeps reading it through the D182 seam (A.T1b, A.T10b; D381, §J, A.T28 rewritten; oracle tree (9) and RED `info_exclude_through_git_file`).

- Plan-fix decisions 1–7 (fix-v1d2-plan report, 2026-11-27) accepted: (1) a `.git` directory gets no owner check, as today; (2) a submodule gitdir without `commondir` does not read `info/exclude`, as today; (3) non-UTF-8 ignore files are decoded leniently (today: the run exits 2), listed in the README under Behaviour changes; (4) a relative `gitdir:` resolves from the `.git` file, a symlinked `info/exclude` is refused; (5) the new `!reference` text; (6) Lane C and the X1/X2 split; (7) A.T24 stops for the orchestrator if the default that fits two models is too small for a 2 MB extends-heavy config.

#### §L.1b Security review notes (T26, 2026-11-28)

- N3 (Lane E): `gitlab_explicit = primary ≠ gitlab.com` (`project_env.rs:64`) errs only toward "not explicit" (`$CI_SERVER_*` unknown, conservative). Cost: on gitlab.com CI, `$CI_SERVER_FQDN/…` components stay unpinned unless `gitlab-hosts` lists gitlab.com; B.T37 (README, Part B) documents it. Pre-existing (D339, `predefined.rs:69–82`): when the origin's host differs from an explicit primary and is not listed, `server()` still computes `CI_SERVER_*` from the primary (a broken pipeline, not a silent wrong digest); B.T0 decides whether Part B makes it unknown there. **B.T0:** kept (§L.1c Q3).
- N4: past the cap, `claim_over`, `enforce_claims`, `discover_with` and `scan` grow with the run files' bytes (≤ 4 MiB each, ≤ 64 MiB in total); the densest input is a flow list of `$A` targets (≈ 100× the input as owned reason strings, as today's per-file findings). B.T34 also measures a 4 MiB `services: [$A, …]` run file with two models; a shared reason (`Cow<'static, str>`) is the cheap saving if it misses the target. **B.T0:** B.T34 `pass_peak_memory_dense_services_file`.
- F4 (fix review): H1's `bound` keys on the target's value sites, which every inheritor shares: an unconditional `extends: .v` or `!reference [.v, variables]` of a template that a conditional file also references fails with `$NAME is not overridden when <rel> does not match` (fail-safe; costs pins in monorepos with shared variable templates). Accepted for Part A; a later narrowing to the jobs whose `variables` the tag is under is optional.
- N5: a repository can choose lenient `strict-resolution` (GREC) or `plugins.gitlab-ci.strict-resolution` (D349, Guard class); for the start project this is silent (D128 covers env/CLI). Part B: one stderr line when the effective value comes from the repository layer (B.T0 places it). **B.T0:** new serial B.T21b; text §L.1c Q2.

#### §L.1c V1d2b.T0 decisions and questions (2026-11-28)

- Q1 [open, recommend] Exceeded texts (new user text, T26 F5): `Budget` → `the project model exceeds its limit (raise limits.project-units)`; `ScanCut` → `the project model exceeds its scan limit (raise limits.project-units)`. Both keep today's prefix `the project model exceeds its` (`OVER`); raising the units also raises the step cap above the default (`step_cap()`, `occur.rs:41`), so the advice holds for both. A post-check model: `internal: ` + the same text.
- Q2 [open, recommend] B.T21b's warning: `pin-toolkit: warning: <repo config>: strict-resolution = false (repository config): an include glob that matches nothing includes nothing`; once per run, start project only; the global (user) layer is silent.
- Q3 [planner decision, veto-able] T26 N3: `server()` stays as it is in Part B. Making `CI_SERVER_*` unknown there would cost every computed-host pin of a mirrored project, while today's behaviour cannot write a wrong digest (a SHA exists on the instance or the pipeline fails). B.T37 documents the gitlab.com half; B.T35 re-checks.
- Q4 [planner decision, veto-able] B.T32b is production in B2 (main's brief gives the dedupe to B.T32): Lane S owns `crates/pin-toolkit/src/lib.rs` in B2; no other B2 lane touches production. Rejected: a serial T21c (B.T32 would then test a feature it does not own).
- Q5 [open] Delta plan review: T0 changed scope beyond file:line (new tasks B.T5b, B.T21b, B.T23c, B.T24d, B.T24e, B.T32b; changed B.T1a, T6, T8, T10, T21, T25, T26, T34). The T0 rule asks the orchestrator for an Opus delta review before T1a.
- Q6 [planner decision] B.T5b split from B.T5 by size (≈ 45 + ≈ 15 lines); B.T32 split into T32a (tests) and T32b (production); the X2 twins of T22 H1 and the other V1d-2a routes form B.T24d/B.T24e, because B.T24c is full.

- Orchestrator (2026-11-28): Q1 accepted (both texts), Q2 accepted, Q3 accepted (server() unchanged), Q4 accepted (B.T32b in B2, Lane S), Q5 yes: Opus delta plan review before T1a → `.superpowers/sdd/2026-11-27-v1d2/plan-review-2b-delta.md`, findings applied before T1a.

#### §L.2 Plan review resolution (2026-11-27)

Review: `/home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-27-v1d2/plan-review.md` (approve-with-fixes, 3H/9M/8L/1N). Every finding applied; none kept as it was.

- H1 applied (orchestrator decision): `info/exclude` behind a `.git` file via `pin_core::git::linked_git_dirs` + `config::git_dir_trusted` (A.T1b, Lane 0 because `config/mod.rs` is Lane K's); A.T10b REDs `info_exclude_through_git_file`, `untrusted_gitdir_exclude_not_read`, oracle trees (9), (10); A.T11 guard `worktree_info_exclude_still_applies`; D381, §J, L7, A.T26, A.T28 rewritten. Planner choices: a `.git` *directory* stays without owner check (as at `$B`); a gitdir without `commondir` → not read (as at `$B`); a relative `gitdir:` resolves against the `.git` file (git's rule).
- H2 applied: R-3 over the `extends` route — A.T2a (jobs), A.T2b (template bindings, outer from the chain), A.T3a (`default:`), A.T3b (chain keys), A.T3c (added `extends:`/`inherit:`); §G.1 R-3t/e/c/x/i; B.T21 gate, verify and check; binary twins B.T24c; D383; §E row.
- H3 applied: (a) A.T23a harness only, A.T23b charge-point refactor (values unchanged), A.T24 weights + default + one source in one green commit, guards not edited, stop rule (R5, R11); (b) `one ≤ 55 × cap` at 400 000, the default and 1.5 × it (`units_linear_across_caps`); (c) planner's choice of the two options: the pre-scan rebuild drops the first model (`rebuild` by value, B.T3, D404) and the post-check keeps two models with the default set from the measured two-model peak (`two_models_fit_the_target_at_default`; D387); B.T34 `pass_peak_memory_hostile_at_cap` (whole pass, ≥ 90 % of the cap, D408).
- M1 applied: cap/unreadable tests relabelled guards; plant `(Vec::new(), true)`; real RED `fs_glob_reads_around_unsafe_gitignore` (A.T12); B.T21 verify runs `TG conditional_added && TG alias_ && TG reference_of_use_site && TT fs_glob_`, check greps the commit body once per gate test.
- M2 applied: the crate's precedence per kind across levels (A.T10a, D381); 26 oracle trees (§G.2: cross-level kinds, `.git` file stop, `parents`, BOM/CRLF, `.jj`, worktree, submodule); "outside a repository" via a `ceiling` seam, hand-derived; lossy decoding instead of refusing non-UTF-8 (D381 deviation); the oracle also through `walk()` (A.T11) and `FsFiles` (A.T12); T10 split T10a/b/c.
- M3 applied (orchestrator decision): global excludes from `gitconfig_excludes_path()` read with `read_ignore(follow = true)`, `GlobalExcludes::At` seam; REDs `global_excludes_symlink_followed`, `global_excludes_fifo_warns` (A.T10c).
- M4 applied (orchestrator decision): `enforce_claims` uses `templated()` (no `HelmOci`); guard `helm_templated_target_stays_per_file` (A.T6); D386.
- M5 applied: PC, PC3, PD, PE, P2, P3, P4 at the binary (B.T23a, B.T23b, B.T24a, B.T24b); Lane X split into X1/X2 with two files, ≤ 6 tests per task; §E, §G.1.
- M6 applied: `reference_of_use_site_blocks` (A.T5) + twin `adv_pi_reference_of_use_site` (B.T23b); new text `the reference is also read through !reference at <f>:<l>` (D385).
- M7 applied: §F.10–§F.13 the single source, B.T5/T7/T9a/T11 cite them; F.10/F.11 reconciled (`decide::check` takes no `parse_err`); `run/pass/fake.rs` in B.T1b.
- M8 applied: (b) = outside every edited group, missing/new use = changed, attribution by edit sites read (B.T9a, B.T9b; D399).
- M9 applied: §G.4 gains occurrence-scan, alias-bomb, matrix fan-out, roots × shared includes, deep `extends`; `occ_units` charge point (A.T23b).
- L1 applied: `project_env::build` reads `eff` (hosts in config order), planted `crate::gitlab_hosts(eff)` (A.T25).
- L2 applied: rules follow the effective value; `cli_variables_overrides_env_false` (A.T14).
- L3 applied: D409 reworded (`exceeded` → `Err(OVER)`).
- L4 applied: lines in §A.2 and tasks (210, 241, 272, 404, 409, 982, 1092, 174, 968, 1001).
- L5 applied: A.T10 → T10a–c, B.T9 → T9a/b, B.T18 → T18a/b; Lane G → G (legs G1/G2) + C; every lane ≤ 7 tasks.
- L6 applied: before-states (unreadable, non-UTF-8, worktree exclude, global file) in §D.1a and A.T28.
- L7 applied: two different reasons in `same_site_two_contexts_two_rows`; guard `same_site_same_reason_one_row` (B.T13).
- L8 applied: touch rule after `coalesce_comments`, comment-insertion conflict (B.T11, D400); `RepoReader` returns `io::Result`, `Err` → per file (B.T17, D393).
- N1 applied: §J and L7 rewritten with H1; A.T28 lists every reason text verbatim from the source.

### §M Suggested batches

| Batch | Tasks | Notes |
|---|---|---|
| A-0 | V1d2a.T0, T1a, T1b | serial on `v1d2`; T0 Opus (done: plan-review.md) |
| A-1 (Fork A1) | G: T2a, T2b, T3a, T3b (leg G1) → T3c, T4, T5 (leg G2) ∥ C: T6, T7 ∥ I: T8, T9, T10a, T10b, T10c, T11, T12 ∥ K: T13–T17 ∥ R: T18–T21 | 5 lanes, private target dirs; G's legs serial in one worktree |
| A-2 | Join A1, T22 | checkpoint before units |
| A-3 (Fork A2) | U: T23a, T23b, T24 ∥ E: T25 | 2 lanes |
| A-4 | Join A2, T26, T27, T28, T29, T30 | security (Opus), sweep, README, close-out, final (Opus); owner merges `v1d2` |
| B-0 | V1d2b.T0, T1a, T1b, T2 | serial on `v1d2b` |
| B-1 (Fork B1) | P: T3, T4, T5, T5b, T6 ∥ T: T7, T8, T9a, T9b, T10, T11 ∥ W: T12–T15 ∥ F: T16, T17, T18a, T18b | 4 lanes (P 5, T 6, W 4, F 4) |
| B-2 | Join B1, T19, T20, T21, T21b | library flow, checkpoint (Opus), enable (`GATE21`), repository-lenient warning; serial |
| B-3 (Fork B2) | X1: T22, T23a, T23b, T23c, T25 ∥ X2: T24a, T24b, T24c, T24d, T24e, T26 ∥ A: T27–T29 ∥ S: T30, T31, T32a, T32b ∥ D: T33, T34 | 5 lanes (X1 5, X2 6, A 3, S 4, D 2); tests only except B.T32b (toolkit `lib.rs`, Lane S); X2's and D's lane ends run release tests |
| B-4 | Join B2, T35, T36, T37, T38, T39 | security (Opus), sweep, README, close-out, final (Opus); owner merges `v1d2b` |
