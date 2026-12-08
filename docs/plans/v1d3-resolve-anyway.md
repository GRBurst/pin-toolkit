# Plan: v1d3-resolve-anyway
<!-- task-router plan v1. Edit only checkboxes; change the plan with amend_plan. -->

Request: Plan V1d-3 of the approved variable-resolution design: `docs/plans/v1d-outline.md` §3 (binding, ≈ 22 production tasks) with every §4/§5 row V1d-3 owns; V spec `docs/superpowers/specs/2026-11-12-variable-resolution-design.md` §5.4 step 4a, §5.6 rule 6, §5.7, §5.9 (cases A–C of A1 rev. 6; D and E stay V1e-1), §8, §10, VD64–VD73, S55–S58, S61 (a),(b),(d),(e),(f), S62, S66, rows 76–78, 81, 86–88; P spec `docs/superpowers/specs/2026-11-12-projects-policy-design.md` §8.10, PT-C21, PT-V13; every V1d-3 carry-over of main spec `docs/superpowers/specs/2026-11-09-pin-toolkit-design.md` §14.1 "V1d-2 close-out" (l.2129: resolve anyway, legacy `run`, S-L1, the orchestrator-notes items); the V1d-2 review lessons (`/home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-27-v1d2/{security-review-2b,final-review-2b,fix-final-spotcheck,acceptance-2b}.md`). Decisions D410–D429.

Main's brief (2026-12, spawn of the planner):
- Scope is binding: outline §3 plus every §4/§5 row owned by V1d-3; resolve anyway (step 4a, cases A–C), site groups, `splice_end` pins, `# <tag>` comments (VD65, VD70), recorded tag, A3 `-v` notes; deleting the legacy `run` oracle and `run_routes.rs` (D287).
- Resolve anyway writes use-site pins and must never write a digest a different reader would pull: a **wrong-digest families checklist** (§G.2) with aliases, `!reference`, anchors on include entries, forwarding to trigger include/project, image-paths waivers and stopped scans; each family has a binary RED per new edit route.
- Opt-in: output changes only with `[pin.resolve-anyway]` set or at `-v` (and `config show`, which lists every key); no snapshot changes (SNAP0 at every task).
- Plan review (`.superpowers/sdd/2026-12-08-v1d3/plan-review.md`, approve-with-fixes) is applied; see "Plan review resolution" at the end.

Branch and review status:
- Branch `v1d3` in `/home/pallon/projects/pin-ci-images/.worktrees/v1d3`, from `v1d2b` at `B3 = 287e1c5` (V1d-2b close-out; T0: `main` = `287e1c5`, the owner merged `v1d2b` fast-forward, so `B3 = 287e1c5` stands and §A.3 ran there, every line found). If it is squashed into `main`, `B3` becomes that `main` commit and `v1d3` is re-created from it (§L L9); the orchestrator re-runs §A.3 there before T0b (T0b's goldens are then taken at the new `B3`).
- Review files: `/home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-12-08-v1d3/` (not committed; named at T0).

Invariants:
- Environment for every cargo command: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=<T>`. `<T>` is **private per worktree**: `/home/pallon/projects/pin-ci-images/.worktrees/.target-v1d3` (serial work) and `.worktrees/.target-v1d3-<lane>` (lane `<lane>`). Never shared across worktrees (V1d-1 §L.1a L4). The orchestrator deletes a lane's target directory at its join and `.target-v1d3` after T45. Nix: `export XDG_CACHE_HOME=/home/pallon/projects/pin-ci-images/.tmp/nixcache`.
- Base commit, named, never a `merge-base` (D343): `B3=287e1c5`. Gates run after `git add -N crates docs`, so new files appear in `git diff`.
- Two commands per task. `check:` is grep-only (the router's check env has no cargo); every grep uses a prefix ≤ 100 columns that survives rustfmt. `verify:` is what the implementer runs before the commit, quoted in the commit body. Per-task `verify:` is **targeted**; the full gate runs once per lane (its last task), at every join and in the acceptance sweep. Abbreviations:
  - V_CORE, V_HELM, V_TK, LEGS, BUILDS, DRIFT, GATE (`bash scripts/gate.sh`), NIX (`bash scripts/nix-check.sh`): verbatim as in `docs/plans/v1b-pipeline-merge.md` §Invariants. V_GL = `INSTA_UPDATE=no cargo test -p pin-gitlab-ci && cargo clippy -p pin-gitlab-ci --all-targets -- -D warnings`.
  - TC `<f>` = `cargo test -p pin-core --all-features -- <f> && cargo clippy -p pin-core --all-targets --all-features -- -D warnings`.
  - TG `<f>` = `INSTA_UPDATE=no cargo test -p pin-gitlab-ci -- <f> && cargo clippy -p pin-gitlab-ci --all-targets -- -D warnings`.
  - TT `<f>` = `INSTA_UPDATE=no cargo test -p pin-toolkit -- <f> && cargo clippy -p pin-toolkit --all-targets -- -D warnings`.
  - SNAP0: `test -z "$(git diff --no-renames --name-only --diff-filter=MD "$B3" -- '*.snap')" && test -z "$(git diff --no-renames --name-only --diff-filter=A "$B3" -- '*.snap' | grep -v 'variables_anyway__off_')" && test -z "$(find crates -name '*.snap.new' -not -path '*/target/*')"`. **No task may change a snapshot** (opt-in, §D); the only new snapshots are T0b's keys-off goldens.
  - GOLD0 (every task after T0b): `G=$(git log --format=%H -1 --grep='^V1d3.T0b:') && test -n "$G" && git diff --quiet "$G" -- 'crates/pin-toolkit/tests/snapshots/variables_anyway__off_*'` (the B3 goldens never change; plan review M5).
  - DRIFT0: `git diff --quiet "$B3" -- crates/pin-toolkit/tests/drift.rs`.
  - CARGO0: `git diff --quiet "$B3" -- Cargo.lock '*Cargo.toml'` (`regex` is already a direct dependency of pin-core and pin-toolkit).
  - SPEC0: `git diff --quiet "$B3" -- docs/superpowers` (until T44).
  - OPT0 = `SNAP0 && DRIFT0 && CARGO0` (every task's `verify:` ends with it; after T0b it includes GOLD0).
- One commit per task: `git -c commit.gpgsign=false commit`, message `V1d3.Tn: <summary>`.
- Lanes: Lane 0 runs serially first. A **Fork** opens ≤ 6 lane worktrees (`.worktrees/v1d3-<lane>`, branches of the same names) from `v1d3`; each lane owns its files exclusively (§B.3) and ends with its full gate. A **Join** merges the lanes, runs GATE and DRIFT, removes the lane worktrees, branches and target directories. ≤ 7 tasks per lane and ≤ 6 tasks per implementer (150-request cap).
- RED first: every task writes its tests first and sees them fail against a `todo!()`-free stub (a stub returns a wrong but typed value), then implements. Guard tests (green at RED) are named `guard` in their task. The commit body carries `red seen: <test>: <failure>` and, for every planted violation, `planted: <what> -> <test> red seen` naming **the test that actually went red** (acceptance-2b gaps 3–8: a plant whose named test stayed green proved nothing). A refactor task carries before/after evidence instead.
- Existing tests are preserved. A task that changes one names it and the reason (spec row or decision); the permitted changes are listed per task (T1b `VarKeys` literals gain `names`, T3 README key table and defaults block, T4 `repo.schema.json`, T5 `config show` lines, T21/T22 legacy oracle, T25 `-v` note lines). Any other change to an existing expectation means: stop and report to the orchestrator.
- Opt-in exception (spec-mandated, S62; D420, plan review M2): a use whose tail leaf is its **own** scalar and whose composed tag lies outside it (`image: reg/app:$TAG@sha256:…  # 2.4.1`) re-pins on a bumped tag with or without the table ("setting removed → pins still maintained"). No fixture or existing test holds that shape at B3; T0b's goldens exclude S62's later-run input for this reason.
- Tests write only under `$CARGO_MANIFEST_DIR/.tmp/`; nothing writes to `/tmp`.
- Layering: pin-core gains generic vocabulary only (`AnywayCase`, site groups, `Plugin::pin_tag`, `Plugin::names_in`, `VarNote`); GitLab words (`$NAME` lexing, images vs includes) stay in pin-gitlab-ci; pin-toolkit turns settings into `Policy` and notes into stderr.
- Build-up allowance (D337): an item unused outside tests until a later task carries `#[cfg_attr(not(test), allow(dead_code))] // build-up: V1d3.Tn`. T42 checks no `build-up: V1d3.` and no `build-up: V1d-3` marker is left (acceptance-2b GAP2).
- Size: ≤ 50 production lines per task (tests not counted), measured after rustfmt; a task measured over 50 is split (letter suffix) before its commit.
- Hostile input: every new walk (site formation over uses, the notes' name walk through definitions) is memoised or bounded and has a budget test: the pin-core pass ticks its `#[cfg(test)] mod steps` in `run/pass.rs` (`tick`/`budget`); pin-gitlab-ci code ticks `steps::tick()` (`pipeline/value.rs` ~l.175). Bounds are listed in §K R6.
- D78: every value written comes from a validated source: digests from the registry (`decide_image`), the comment tag is the composed tag **validated by the tag grammar** (`[A-Za-z0-9_][A-Za-z0-9_.-]{0,127}`, `oci/chart.rs:213 tag_ok`) or `latest`. No other CI text is written; a pin is bytes appended at the end of the same use scalar (`Use::splice_end`).
- Wrong-digest rule (main's brief): no new edit route (§G.2: E1 site pin, E2 site comment, E3 recorded-tag re-pin) may change bytes another reader composes differently. Every family of §G.2 has, per route, one binary test in **both modes** (default and `--no-variables`, final-review-2b N1) with every case key on; its planted violation is its red.
- Guards: acceptance and adversarial tests (T24, T27–T40) expect no RED of their own: their planted violation is the red; each lane plants its lane control once (§G.3).
- Fix diffs (fix-final-spotcheck lesson): every review fix task is followed by a spot check of its diff by a fresh read-only subagent before the next task.

## V1d-3: resolve anyway, A3 notes, legacy oracle deleted (≈ 950 production lines, ≈ 2900 test lines; 52 tasks, 27 with production code) (branch: v1d3; depends: v1d2b at B3)

Acceptance:
- S55, S56, S57, S58, S61 (a),(b),(d),(e),(f), S62, S66; rows 76, 77, 78, 81, 86, 87, 88; PT-C21 (repository half; group half with M-G, §L L1), PT-V13 — each by the check named in §E.
- Every family of §G.2 × every route E1–E3 has a binary test in both modes asserting exact rows at every reader line, red under its plant (or marked guard with the reason, §G.2).
- Opt-in: SNAP0, DRIFT0 and GOLD0 hold at every commit; `anyway_keys_false_equal_absent` (T24) holds against T0b's B3 goldens; the only changed existing expectations are T3's README key table and defaults block, T4's `repo.schema.json`, T5's `config show` lines, T25's `-v` note lines and T21/T22's legacy oracle; the only output change without the table or `-v` is the S62 recorded-tag exception (Invariants).
- BUILDS shows no build reaches a deleted symbol (`run`, `run_routes.rs`).
- GATE, NIX, DRIFT, LEGS, BUILDS green at T42; no build-up marker left.

### Lane 0 — base and scaffold (serial)

- [x] V1d3.T0: Base and inventory (no code). Record `B3 = 287e1c5` and the review directory in this plan's header; run §A.3's grep list at `B3` and correct §A.2's line numbers in place (one commit). If a row's piece is missing, stop and report. Size 0.
  files: docs/plans/v1d3-resolve-anyway.md · verify: §A.3 grep list, every line found · check: `grep -q 'B3 = 287e1c5' docs/plans/v1d3-resolve-anyway.md` · depends: —
- [x] V1d3.T0b: Keys-off goldens at BASE (plan review M5; test-only, at B3 code: no production commit precedes it). New file `crates/pin-toolkit/tests/variables_anyway.rs` (`mod support;`, module doc) holding the §G.1 corpora as `const`s (S55 and its block-sequence and `$A`/`$B` variants, S56, S18, S19, S20, S35, S57/S37, S38, S58/S12, S25, S61 (a)–(f), the §G.3 control shape; **not** S62's later-run input, which changes by design (Invariants, opt-in exception), and not S66, whose fixture is T33's and whose default output T25/T33 compare with the run without notes) and `anyway_off_goldens`: ∀ corpus × mode (default, `--no-variables`) × format (human, `--json`): exit code, stdout, stderr (scratch root redacted) and the written files, rendered as one text and `insta::assert_snapshot!("off_<corpus>_<mode>", …)` → new snapshots `crates/pin-toolkit/tests/snapshots/variables_anyway__off_*.snap` (accepted once with `INSTA_UPDATE=always` in this task only; listed in the commit body with their count). From here GOLD0 freezes them; T24 compares every off-state with them. RED: none (a golden is green by construction); planted: edit one corpus's expected stdout in its `.snap` by one byte → `anyway_off_goldens` red, revert. Size 0 production.
  files: crates/pin-toolkit/tests/variables_anyway.rs, crates/pin-toolkit/tests/snapshots/variables_anyway__off_*.snap · verify: TT anyway_off_goldens && OPT0 && `git diff --quiet "$B3" -- crates/*/src` · check: `grep -q 'fn anyway_off_goldens' crates/pin-toolkit/tests/variables_anyway.rs && ls crates/pin-toolkit/tests/snapshots/ | grep -q '^variables_anyway__off_'` · depends: T0
- [x] V1d3.T1a: Settings for real (D411, D412; §F.1; plan review H1). New module `crates/pin-core/src/policy/anyway.rs`: `AnywayCase` with `ALL` and `key()`, `Anyway`, `AnywaySettings` with `Default` all off and **real** `new` (each `-match` compiled `^(?:<re>)$`, case-sensitive, `""` = none; regex size limit as `moved.rs`), `enabled` (`all` ∨ the anchored regex matches) and `any` (some case has `all` or a regex); `new`'s error is `(case, "invalid regex")` (a fixed text, never the pattern; T2 replaces it with `regex_reason`'s detail); `pub mod anyway;` in `policy/mod.rs`. Lane C (T7, T10) relies on `enabled` and `any` from here. RED (`policy/anyway.rs` tests): `anyway_case_keys_in_table_order` (`ALL.map(key)` = `["different-artifacts","other-readers","outside-run","followed-definition","unseen-include"]`), `anyway_match_is_anchored` (`"APP_VERSION"` matches `APP_VERSION`, not `APP_VERSION_X`, not `MY_APP_VERSION`), `anyway_true_enables_every_name`, `anyway_any_iff_some_key` (default → false; one key true → true; one non-empty `-match` → true; only `""` → false). Stub: `key()` returns `""`, `enabled` and `any` return `false`. Planted: compile without `^(?:…)$` → `anyway_match_is_anchored` red. Size ≈ 50.
  files: crates/pin-core/src/policy/{anyway.rs,mod.rs} · verify: TC anyway_ && OPT0 · check: `grep -q 'pub enum AnywayCase' crates/pin-core/src/policy/anyway.rs && grep -q '"^(?:' crates/pin-core/src/policy/anyway.rs && grep -q 'pub fn any(' crates/pin-core/src/policy/anyway.rs` · depends: T0b
- [x] V1d3.T1b: Policy, plugin hooks, report types, fake model and test support (D411, D421, D422; §F.1, §F.5, §F.7). `Policy` gains field `anyway: AnywaySettings` (default), `with_anyway(self, a) -> Self`, `anyway(&self, case, name) -> bool` (delegates to `enabled`); `Plugin::pin_tag` and `Plugin::names_in` with defaults `None` / empty (§F.5); `report.rs`: `VarNote`, `Report.var_notes: Vec<VarNote>` `#[serde(skip)]` merged by `absorb` like `orphans`, `VarKeys.names: Vec<String>` `#[serde(skip)]` (existing `VarKeys { … }` literals at report.rs l.937/955/972/1388, run.rs l.4187, rows.rs l.242/481 gain `names: Vec::new()`: construction only, no assertion changes). `fake.rs` `FakeModel` implements `pin_tag` (a parsed image text without `@`: the text after the last `:` past the last `/`, else `latest`) and `names_in` (`$NAME` and `${NAME}`). Toolkit `tests/support/mod.rs`: `ANYWAY_ALL` (repo TOML with `different-artifacts`, `other-readers`, `outside-run` = true), `ANYWAY_OFF` (the six A–C keys false), `no_var_notes(stderr) -> String` (drops lines matching `^pin-toolkit: note: .*: \$[A-Za-z_][A-Za-z0-9_]* not resolved \(`), `comments_added(before, after) -> Vec<(usize, String)>`, `ctl_anyway()` (§G.3); new test files `crates/pin-toolkit/tests/{variables_anyway_families.rs,variables_anyway_families_scope.rs}` with `mod support;` and a module doc only (`variables_anyway.rs` exists since T0b). Support helpers are frozen after this task (lanes keep helpers local). RED: `policy_anyway_delegates` (`policy/decide.rs`; stub `anyway` returns `false`), `fake_pin_tag_and_names` (fake.rs; stub returns `None`/empty); guard `report_json_ignores_var_notes_and_names`. Size ≈ 35.
  files: crates/pin-core/src/policy/decide.rs, crates/pin-core/src/plugin.rs, crates/pin-core/src/report.rs, crates/pin-core/src/run.rs (literal only), crates/pin-core/src/run/pass/rows.rs (literals only), crates/pin-core/src/run/pass/fake.rs, crates/pin-toolkit/tests/support/mod.rs, crates/pin-toolkit/tests/{variables_anyway_families.rs,variables_anyway_families_scope.rs} · verify: TC policy_anyway && TC fake_pin_tag && TC report_json_ignores && OPT0 · check: `grep -q 'fn with_anyway' crates/pin-core/src/policy/decide.rs && grep -q 'fn pin_tag' crates/pin-core/src/plugin.rs && grep -q 'pub var_notes' crates/pin-core/src/report.rs && grep -q 'pub const ANYWAY_ALL' crates/pin-toolkit/tests/support/mod.rs` · depends: T1a
- [x] V1d3.T1c: Scaffold the pass wiring (D413–D422; §F.2–§F.6; plan review H2). `run/pass.rs`: `mod dissolve; mod site_edit; mod notes;` (new files with `todo!()`-free stubs: `dissolve::step4a` is **`async`** and returns `groups` unchanged; `site_edit::route` returns `Err(Skip::new(ReasonClass::Error, "internal: resolve anyway is not built"))`; `site_edit::guard` does nothing; `notes::notes` returns `Vec::new()`); `GroupPlan` gains `cases: Vec<Option<AnywayCase>>`, `anyway: Vec<AnywayCase>`, `names: Vec<String>`, `dissolved: bool`, `decision: Option<Decision>` (a site group's own decision, C7) and `tag: Option<String>` (a site group's comment tag, C3) (every existing constructor fills defaults); `PassOut.notes: Vec<VarNote>`; `plan()` awaits `dissolve::step4a` after `decide::check`, calls `site_edit::guard` after `merge::guard`, and fills `notes` (§F.2 order); `resolve` takes `groups[g].decision` when `Some`, else `states[rep].decision` (C7); the post-check `member` closure skips groups with `dissolved` (their uses belong to their site groups); `route::edits` sends a plan whose `anyway` is non-empty to `site_edit::route`; run.rs moves `PassOut.notes` into `Report.var_notes` next to `orphans`. RED (`run/pass.rs` tests): `resolve_takes_group_decision` (hand-built `GroupPlan` with `decision: Some(d)`, `d.update.enabled = false`, over a state whose decision has `update` on: the `Decision` FakeModel's `resolve_use` receives is `d`; extend the fake's call log with the decision if it lacks one; stub: `resolve` ignores `decision`); guard: the whole GATE is unchanged (no behaviour change). Size ≈ 50 (split T1c/T1d at measurement if over). **Split at measurement** (≈ 100 production lines): T1c keeps the `GroupPlan` fields with `GroupPlan::new(group)` (every existing constructor uses it), `PassOut.notes` → `Report.var_notes` in run.rs, and `resolve` (C7) with its RED; the three modules and the `plan()`/`route::edits`/`member` wiring are T1d. The fake's call log is unchanged: the existing `Spy` in `run/pass.rs` tests already logs the `Decision`.
  files: crates/pin-core/src/run/pass.rs, crates/pin-core/src/run/pass/{decide.rs,merge.rs,route.rs,rows.rs} (constructors only), crates/pin-core/src/run.rs · verify: TC resolve_takes_group_decision && OPT0 · check: `grep -q 'pub decision: Option<Decision>' crates/pin-core/src/run/pass.rs && grep -q 'fn resolve_takes_group_decision' crates/pin-core/src/run/pass.rs` · depends: T1b
- [x] V1d3.T1d: Wire the step modules into the pass (split from T1c; D413–D422; §F.2–§F.7). `run/pass.rs`: `mod dissolve; mod site_edit; mod notes;` with the T1c stubs (`dissolve::step4a` **`async`**, returns `groups` unchanged; `site_edit::route(project, gp, plan, files)` returns `Err(Skip::new(ReasonClass::Error, "internal: resolve anyway is not built"))`; `site_edit::guard(m, project, groups)` does nothing; `notes::notes(p, project, states, groups, files)` returns `Vec::new()`); `plan()` awaits `dissolve::step4a` after `decide::check`, computes `notes` before step 5 and moves them into `PassOut.notes`, calls `site_edit::guard` after `merge::guard` (§F.2 order); the post-check `member` closure skips `dissolved` groups; `route::edits` sends a group whose `anyway` is non-empty to `site_edit::route` (a `ReasonClass::Error` skip → `unresolved`, any other class → `skipped`). RED: none (stub wiring); guard: the whole GATE unchanged (no behaviour change). Size ≈ 40 production lines plus module docs.
  files: crates/pin-core/src/run/pass.rs, crates/pin-core/src/run/pass/{dissolve.rs,site_edit.rs,notes.rs,route.rs} · verify: GATE && OPT0 · check: `grep -q 'mod dissolve;' crates/pin-core/src/run/pass.rs && grep -q 'dissolve::step4a' crates/pin-core/src/run/pass.rs && grep -q 'site_edit::route' crates/pin-core/src/run/pass/route.rs` · depends: T1c

**Fork A** (orchestrator): open lanes K, C, R, T, N, L from `v1d3` after T1d (T1c split at measurement; §B.3). Each lane's last task runs GATE.

### Lane K — settings (`.worktrees/v1d3-k`; ∥ C, R, T, N, L; T2–T5)

- [x] V1d3.T2: The regex error reason (D412; P §8.10; §F.1). `new`, `enabled`, `any` and anchoring are T1a's (plan review H1); this task replaces T1a's fixed `"invalid regex"` by `moved.rs` `regex_reason` (made `pub(crate)`; never the pattern). RED (`policy/anyway.rs`): `anyway_invalid_regex_names_case` (`"(("` → `(OtherReaders, "unclosed group")`, no `((` in the reason). Stub: T1a's fixed text. Planted: reason built from `e.to_string()` → `anyway_invalid_regex_names_case` red (`((` appears). Size ≈ 10.
  files: crates/pin-core/src/policy/anyway.rs, crates/pin-core/src/moved.rs (visibility only) · verify: TC anyway_ && OPT0 · check: `grep -q 'fn anyway_invalid_regex_names_case' crates/pin-core/src/policy/anyway.rs && grep -q 'regex_reason' crates/pin-core/src/policy/anyway.rs` · depends: T1c
- [x] V1d3.T3: Ten registry rows (D410, D411; P §8.10). `keys.rs`: `name::PIN_RESOLVE_ANYWAY_*` and ten `Key::new` rows `pin.resolve-anyway.<case>` (Bool, default false) and `pin.resolve-anyway.<case>-match` (String, default empty), Layers REPO only (no group layer exists before M-G, §L L1; no env, no CLI; not leak-capable), next to `pin.own`; toolkit `defaults.rs` `RESOLVE_ANYWAY`. README key table rows and the defaults block (`README.md` l.~1347) so `readme_key_table_matches_registry` and `defaults_match_registry` stay green. RED (`keys.rs` tests): `resolve_anyway_keys_registered` (ten names in A–E order, each `Layers::REPO` only, not sensitive). Guards: `readme_key_table_matches_registry`, `defaults_match_registry`, `key_names` suite. Planted: one row with `Layers::ENV` → `resolve_anyway_keys_registered` red. Size ≈ 35.
  files: crates/pin-core/src/keys.rs, crates/pin-toolkit/src/defaults.rs, README.md (key table, defaults block only) · verify: TC resolve_anyway_keys && TT readme_ && TT key_names && OPT0 · check: `grep -q 'fn resolve_anyway_keys_registered' crates/pin-core/src/keys.rs && grep -q 'pin.resolve-anyway.other-readers-match' README.md` · depends: T2
- [x] V1d3.T4: Load `[pin.resolve-anyway]` into `Policy` (D411, D412; PT-C21). `config/repo.rs`: `PinTable.resolve_anyway: Option<ResolveAnywayTable>` (`deny_unknown_fields`, kebab-case, ten optional fields); `config/mod.rs` merges by nearest layer (repo `""` clears; Last), compiles via `AnywaySettings::new`, error `{path}: pin.resolve-anyway.<case>-match: invalid regex ({reason})`; `Policy::with_anyway` at the three `Policy::new` sites (`projects.rs:276`, `config/mod.rs:1003`, `enable.rs:154`); the global file keeps refusing any `[pin]` (PN4: error test). Regenerate `crates/pin-toolkit/schemas/repo.schema.json` (cli.rs l.1309 compares it; named change). RED (`tests/config_layers.rs`): `resolve_anyway_keys` (PT-C21: `"^APP_VERSION$"` → enabled for `APP_VERSION` only; `"(("` → error naming `pin.resolve-anyway.other-readers-match` without `((`; `readers = true` → unknown-key error; global `[pin.resolve-anyway]` → error; **repo file absent and repo file present without the table** → every case off (acceptance-2b K04: both)). Planted: drop `deny_unknown_fields` → `resolve_anyway_keys` red. Size ≈ 50.
  files: crates/pin-toolkit/src/config/{repo.rs,mod.rs}, crates/pin-toolkit/src/{projects.rs,enable.rs}, crates/pin-toolkit/schemas/repo.schema.json, crates/pin-toolkit/tests/config_layers.rs · verify: TT resolve_anyway_keys && TT config_layers && TT cli && OPT0 · check: `grep -q 'fn resolve_anyway_keys' crates/pin-toolkit/tests/config_layers.rs && grep -q 'with_anyway' crates/pin-toolkit/src/projects.rs` · depends: T3
- [x] V1d3.T5: `config show` lists the ten keys (P §8.10). Ten lines `pin.resolve-anyway.<key> = …  # <origin>` after `pin.rules`, before `moved-tags.*`. RED (`tests/config_layers.rs`): `config_show_resolve_anyway` (ten lines in A–E order, `<key>` then `<key>-match`; origin `default` without the table, `repo` for a set key). **Changed existing expectations** (P §8.10, named): `cli.rs` l.205 and l.296 blocks, l.612 `lines[..41]` → `lines[..51]` and l.719, plus every `config show` expectation in `config_layers.rs`, `projects.rs`, `moved_tags.rs` found by `grep -n 'pin.rules = ' crates/pin-toolkit/tests/*.rs` — each gains exactly the ten lines; list them in the commit body. Planted: lines after `moved-tags.*` → `config_show_resolve_anyway` red. Lane K runs GATE. Size ≈ 25.
  files: crates/pin-toolkit/src/show.rs, crates/pin-toolkit/tests/{config_layers.rs,cli.rs,projects.rs,moved_tags.rs} · verify: GATE && OPT0 · check: `grep -q 'fn config_show_resolve_anyway' crates/pin-toolkit/tests/config_layers.rs && grep -q 'resolve-anyway' crates/pin-toolkit/src/show.rs` · depends: T4

### Lane C — step 4a: cases, dissolving, site groups (`.worktrees/v1d3-c`; ∥ K, R, T, N, L; T6–T10)

- [x] V1d3.T6: Outcomes tagged with their case (D413; V §5.9 table; §F.3). `share.rs`: `check_cases(s, r, g) -> Vec<(Outcome, Option<AnywayCase>)>` in VD38 order; `check` becomes its projection (no behaviour change). Tagging: rule 1 → A; styles (VD35) → A; context with a definition (`$X is defined in <f>, …`) → C; rule 2b → B; rule 2 (incl. the off-use rule, VD35, and downstream readers, VD52) → B; rule 4, all-off, mark, `site_failed`, `site_other`, context without a definition → `None`. `conflict` returns which rule fired. `decide::check` fills `GroupPlan.cases`. RED (`share.rs` tests): `check_cases_tags_rules` (one fixture per row of the tagging list); guard `check_is_projection_of_check_cases` (∀ existing share unit fixture: `check == check_cases.map(.0)`). Stub: every tag `None`. Planted: rule 4 tagged A → `check_cases_tags_rules` red. Size ≈ 35.
  files: crates/pin-core/src/share.rs, crates/pin-core/src/run/pass/decide.rs · verify: TC share:: && TC pass:: && OPT0 · check: `grep -q 'pub fn check_cases' crates/pin-core/src/share.rs && grep -q 'fn check_cases_tags_rules' crates/pin-core/src/share.rs` · depends: T1c
- [x] V1d3.T7: Which groups dissolve (D414; V §5.4 step 4a; §F.3). `dissolve::dissolvable(p, ctx, project, gp, parsed, in_run) -> bool`: `project.exceeded.is_none()` ∧ `gp.group.def = Some(d)` ∧ `gp.cases` non-empty ∧ ∀ case `Some(c)` with `ctx.policy.anyway(c, name(d))` ∧ ∃ use of the group in a run file ∧ ∀ use: `Ok` and `p.pin_tag(parsed[u]).is_some()` (no digest already held; images only). RED (`dissolve.rs` tests, FakeModel): `dissolve_needs_every_outcome_enabled` (S25 shape: A and C, only A on → false; both → true), `dissolve_match_is_whole_name` (S55 `"SVC"` → false), `dissolve_refuses_not_cases` (rule 4, mark, all-off → false), `dissolve_refuses_digest_or_no_run_use`, `dissolve_never_when_exceeded` (unit only: at the binary level an exceeded model has no `Ok` use, §G.2 F6). Policies are built with T1a's real `AnywaySettings::new`. Stub: `false`. Planted: `any` instead of `all` over cases → `dissolve_needs_every_outcome_enabled` red. Size ≈ 40.
  files: crates/pin-core/src/run/pass/dissolve.rs · verify: TC dissolve_ && OPT0 · check: `grep -q 'fn dissolvable' crates/pin-core/src/run/pass/dissolve.rs && grep -q 'fn dissolve_needs_every_outcome_enabled' crates/pin-core/src/run/pass/dissolve.rs` · depends: T6
- [x] V1d3.T8a: Site formation (D415; V §5.4 step 4a rev. 7 M1; §F.4). `dissolve::sites(project, states, groups, dissolved) -> Vec<SiteDraft>`: one draft per run-file use site (key `(file, span.start)`) of a dissolved group; `U(S)` = **every** use of the project at that site (every group, every job, `Err` and dropped uses included); formed iff ∀ u ∈ U(S): `Ok`, not dropped, in a dissolved group; and no `Definition` has its value at S (`Reach::defs_at` of the site empty: the image-paths family, §G.2 F5). One memoised pass over uses (`steps::tick` per use). A dissolved group with a run-file site that formed no draft keeps its step-4 row; else `dissolved = true`, row `None`. RED (`dissolve.rs` tests): `site_group_per_site_not_per_use` (S61(e): `.base` extended by two jobs → one draft, both uses), `site_group_needs_every_group_dissolved` (S61(f) second half), `site_group_refuses_definition_value_site`, `dissolved_group_keeps_row_when_a_site_fails`, budget `site_formation_ticks_once_per_use`. Stub: no drafts. Planted: `U(S)` = the dissolved group's own uses → `site_group_needs_every_group_dissolved` red. Size ≈ 50. **Split at measurement** (62 production lines with the fixpoint): T8a forms the drafts and clears the flags of the dissolved groups with a use at a failed site (one round; `states` is not a parameter: a use in a group is composed and kept, `share::groups`; the `defs_at` set is built in `dissolve.rs` from `project.defs`, `Reach`'s map is private); T8b makes the clearing a fixpoint.
  files: crates/pin-core/src/run/pass/dissolve.rs · verify: TC site_ && TC dissolve_ && OPT0 · check: `grep -q 'fn sites' crates/pin-core/src/run/pass/dissolve.rs && grep -q 'fn site_group_per_site_not_per_use' crates/pin-core/src/run/pass/dissolve.rs` · depends: T7
- [x] V1d3.T8b: Site formation reaches its fixpoint (split from T8a; D415; §F.4). A group whose flag T8a cleared fails its other run-file sites, which clear the flags of the other dissolved groups there, and so on: a worklist over failed sites (each site and group once, linear). RED (`dissolve.rs` tests): `dissolved_group_unforms_its_other_sites` (S61(f) shape: `.base` read by job `a` (top `TAG`) and job `b` (its own `TAG`), job `b` also reads its `TAG` at a second site, the top `TAG` also read at a third site that a failed use shares: no draft, both groups keep their rows). Stub: T8a's one round. Planted: one round → `dissolved_group_unforms_its_other_sites` red. Size ≈ 12.
  files: crates/pin-core/src/run/pass/dissolve.rs · verify: TC site_ && TC dissolve_ && OPT0 · check: `grep -q 'fn dissolved_group_unforms_its_other_sites' crates/pin-core/src/run/pass/dissolve.rs` · depends: T8a
- [x] V1d3.T9: Site-group checks and decisions (D416; V §5.6 rule 6, §5.9; §F.4; plan review H2). `async fn site_group(…)`: per draft: `Group { site: <use site>, def: None, class: Class::Literal, uses: U(S), mark: None }`; re-decide every use with `ctx.decide_at(…, Where::Literal, …).await` exactly as `decide::uses` does, then set `update.enabled = false` (VD13: the tag is not in the tail leaf); outcomes = `share::check` on the scene of those literal decisions (rule 4 across jobs → `unresolved (resolves to different artifacts per job: …)`; D378 `site_failed`/`site_other`; all-off; styles) — first outcome is the row; else `leak_guard` (V §5.6: last); else `rep` = first use in project order and **`GroupPlan.decision = Some(<rep's literal decision, update off>)`** (C7), which step 5 resolves with instead of `states[rep].decision` (the variable-class decision; with `--update` it would plan `ImageDecision::Update`, whose tag-to-end edit T11 refuses as `internal`). RED (`dissolve.rs` tests): `site_group_rule4_across_jobs` (S61(f) exact text), `site_group_off_by_literal_rule` (rule `where = "literal"`, `style = "off"` → off row, no rep), `site_group_decision_update_off` (a rule enabling update for `where = "variable"` and `"literal"`: the site group's `decision` is `Some`, its `rule` is the literal cell's label, `update.enabled == false`), `site_group_blocked_by_reader_at_site` (D378 text), `site_group_leak_guard_last`. Stub: rep always first use, `decision: None`. Planted: skip `share::check` → `site_group_rule4_across_jobs` red; `decision: None` → `site_group_decision_update_off` red (binary twin: T24 `anyway_update_first_run_pins`). Size ≈ 50.
  files: crates/pin-core/src/run/pass/{dissolve.rs,decide.rs} · verify: TC site_group_ && OPT0 · check: `grep -q 'fn site_group_rule4_across_jobs' crates/pin-core/src/run/pass/dissolve.rs && grep -q 'Where::Literal' crates/pin-core/src/run/pass/dissolve.rs` · depends: T8
- [x] V1d3.T10: `step4a` assembles (D413–D416; §F.2). `async fn step4a`: dissolved groups flagged; one `GroupPlan` per draft appended after the step-4 groups (project order of sites) with `anyway` = union of the dissolved groups' cases at S in A–E order, `names` = their variable names sorted, deduped, without `$`, `cases` empty, `decision` from T9, `tag = p.pin_tag(parsed[rep])` (C3; `None` without a rep); nothing when no case key can enable any name (`AnywaySettings::any` from T1a, cost). RED (`dissolve.rs` tests): `step4a_appends_site_groups_in_site_order` (fixture whose use order differs from its site order: FakeModel uses at lines 5 then 1, as two jobs extending two templates written in the other order; plan review Low), `step4a_keys_in_table_order`, `step4a_site_group_carries_tag_and_decision`, guard `step4a_off_returns_groups_unchanged` (policy default: `groups` byte-equal by `Debug`). Planted: append drafts in use order → `step4a_appends_site_groups_in_site_order` red. Lane C runs GATE. Size ≈ 35.
  files: crates/pin-core/src/run/pass/dissolve.rs · verify: GATE && OPT0 · check: `grep -q 'fn step4a_appends_site_groups_in_site_order' crates/pin-core/src/run/pass/dissolve.rs` · depends: T9

### Lane R — site edits, comments, guard (`.worktrees/v1d3-r`; ∥ K, C, T, N, L; T11–T14)

- [x] V1d3.T11: Site pins through `splice_end` only (D417; V §5.4 step 6, VD65; §F.6). `site_edit::route(project, gp, plan, tag, files)`: the plan must be `Pinned` with exactly one insertion `len..len` whose text matches `^@sha256:[0-9a-f]{64}$` (D78) — else `unresolved (internal: …)`; the splice is `u.splice_end(text, "@sha256:…")` for the site (all uses share it; one splice); `Err(e)` → `skipped (<e>)` class `Policy` for this site only; never `Composed::splice`. RED (`site_edit.rs` tests): `site_pin_lands_at_use_end` (`image: …/app:$TAG`, `image: $GO_IMAGE`, `image: "${REG}/app:${TAG}"` → `"${REG}/app:${TAG}@sha256:<d>"`), `site_pin_block_scalar_skipped`, `site_pin_refuses_non_digest_edit`, property `site_pin_never_inside_a_definition` (∀ shape of the T11 table: splice offset ∉ any `Definition` value span taken as the **closed** interval `[start, end]`: `splice_end` inserts at `span.end` of a plain scalar, plan review M3). The tag comes from `gp.tag` (C3). Stub: the T1c refusal. Planted: route through `Composed::splice` → `site_pin_never_inside_a_definition` red. Size ≈ 40.
  files: crates/pin-core/src/run/pass/site_edit.rs · verify: TC site_pin_ && OPT0 · check: `grep -q 'fn site_pin_lands_at_use_end' crates/pin-core/src/run/pass/site_edit.rs && grep -q 'splice_end' crates/pin-core/src/run/pass/site_edit.rs` · depends: T1c
- [x] V1d3.T12: The site comment rule (D418; V §5.4 step 6 rev. 7 H1, VD70; §F.6). `site_edit::comment(site, text, tag) -> Result<Option<Splice>, Skip>`: tag must pass the tag grammar (`tag_token`, same grammar as `oci/chart.rs:213 tag_ok`; a `#[cfg(feature = "oci")]` test asserts both agree on a table) or be `latest`; `!site.comment_ok` → refuse; the rest of the site's last line after the token: no `#` → insert `  # <tag>` at the end of the line's content (after a flow `]`); exactly `# <tag>` → `Ok(None)`; anything else → refuse. Refusal = `skipped (no safe place for comment)` class `Policy`, and the site's pin is dropped with it. RED (`site_edit.rs` tests): `site_comment_at_line_end` (block, flow), `site_comment_equal_kept`, `site_comment_foreign_refused`, `site_comment_tag_validated` (tags `a#b`, `a b`, 129 bytes → refuse), `site_comment_not_ok_refused`, `tag_token_agrees_with_tag_ok`. Stub: always `Ok(None)`. Planted: skip the tag check → `site_comment_tag_validated` red. Size ≈ 40.
  files: crates/pin-core/src/run/pass/site_edit.rs · verify: TC site_comment_ && TC tag_token_ && OPT0 · check: `grep -q 'fn site_comment_tag_validated' crates/pin-core/src/run/pass/site_edit.rs && grep -q 'no safe place for comment' crates/pin-core/src/run/pass/site_edit.rs` · depends: T11
- [x] V1d3.T12b: An image re-pin replaces the recorded comment at its edit site (D420; S62, VD65; §F.9; plan review H3). `route.rs` `comment(site, text, t, recorded)`: today `recorded` = `replaces_commit` (commit SHAs only), so an E3 re-pin of `image: reg/app:$TAG@sha256:old  # 2.4.1` appends (`edit.rs` `comment_insert`) and yields `…@sha256:new  # 2.4.1  # 2.5.0`; the next run's `version_in` then finds no single word and every later bump gets the moved verdict. New: `recorded` is also true when the plan replaces a digest (an edit whose old text in the rep's composed text starts with `sha256:`) and the rep's tail leaf is a literal at the group's own site (`own_tail`, the site `pass.rs` `recorded_tag` read); then the version comment at the site's line is replaced by `t`, and a version comment already equal to `t` gives **no** comment splice (`--accept-moved` with an equal comment). No `Plan.comment` for images exists at B3 (`oci/decide.rs` test l.508), so no existing output changes. RED (`route.rs` tests): `repin_replaces_recorded_comment` (single line and block-sequence item: applied text holds exactly one `# 2.5.0` and no `2.4.1`), `repin_equal_comment_kept` (comment `2.4.1`, `t = 2.4.1` → only the digest splice), guards `repin_foreign_comment_appends` (`# keep me` → `  # 2.5.0` appended, user text kept) and `commit_repin_replaces_as_before` (existing behaviour). Stub: the B3 rule. Planted: `recorded` = `replaces_commit` only → `repin_replaces_recorded_comment` red (binary twin: T32 `s62_single_line_bump_replaces_comment`). Size ≈ 20.
  files: crates/pin-core/src/run/pass/route.rs · verify: TC repin_ && TC route:: && OPT0 · check: `grep -q 'fn repin_replaces_recorded_comment' crates/pin-core/src/run/pass/route.rs` · depends: T12
- [x] V1d3.T13: Comments per line coalesce (D418; S55 H1; §F.6). In `route::edits`, after every group is routed: site-group comment inserts keyed by (file, line): equal tags → one insert; different tags → every site group on that line refused (`skipped (no safe place for comment)`, its pin dropped); a site-group comment on a line that also gets any other comment splice (component, include, re-pin) → the site groups on it refused. Equal `Plan.comment` replacement splices of one comment (two re-pinned uses on one line) collapse to one; different → each refused (the flow-line source of such splices is T24b). Never `coalesce_comments`' `# a, b` join for these. RED (`route.rs` tests): `site_comments_coalesce_equal_tags` (S55: one `  # 2.4.1`), `site_comments_different_tags_refused` (S55 variant `api:$A, worker:$B`), `site_comment_beside_component_comment_refused`, `repin_comments_equal_collapse`, `repin_comments_different_refused` (one line tag shared by tokens of different composed tags: each refused; §L L13 caveat). Stub: no coalescing. Planted: join with `, ` → `site_comments_different_tags_refused` red. Size ≈ 45.
  files: crates/pin-core/src/run/pass/route.rs · verify: TC site_comments_ && TC repin_comments_ && TC route:: && OPT0 · check: `grep -q 'fn site_comments_coalesce_equal_tags' crates/pin-core/src/run/pass/route.rs && grep -q 'fn repin_comments_different_refused' crates/pin-core/src/run/pass/route.rs` · depends: T12b
- [x] V1d3.T14: Post-check (c) guard and post-check of site pins (D419; V §5.4 step 7 (c); §F.6). `site_edit::guard(m, project, groups)`: every splice of a site group is its `splice_end` insertion at its own site or its own comment insertion, and no splice offset lies inside any `Definition` value span taken as the closed interval `[start, end]` (plan review M3) — else the group's splices are dropped and its row is `unresolved (internal: edit changes another reference)`. `post.rs` `expected`: a use whose own site holds a routed site group's splice (`sp.group_in(&u.at)` when the tail leaf holds none, `member` true) composes to its planned text (composed text plus `@sha256:…`). RED (`site_edit.rs`/`post.rs` unit tests over hand-built `GroupPlan`s and `Merged`, as `post_check_accepts_planned_text` builds them; step 4a is a stub in this lane, plan review H1): `anyway_guard_refuses_definition_splice`, `anyway_guard_refuses_append_at_plain_definition_end` (splice at `span.end` of `TAG: 2.4.1`), `anyway_guard_refuses_foreign_site`, `post_check_accepts_site_group_pin` (first model `image: reg/app:$TAG`, second model the same use composing `reg/app:2.4.1@sha256:<d>`: the routed site group keeps its splices). Stub: guard does nothing; `expected` unchanged. Planted: guard returns early → `anyway_guard_refuses_definition_splice` red; half-open interval → `anyway_guard_refuses_append_at_plain_definition_end` red; post expectation without the digest → `post_check_accepts_site_group_pin` red. The pass-level twin (FakeModel through `pass::plan`) is T24's. Size ≈ 40.
  files: crates/pin-core/src/run/pass/{site_edit.rs,post.rs} · verify: TC anyway_guard_ && TC post_check_ && OPT0 · check: `grep -q 'fn anyway_guard_refuses_definition_splice' crates/pin-core/src/run/pass/site_edit.rs && grep -q 'fn post_check_accepts_site_group_pin' crates/pin-core/src/run/pass/post.rs` · depends: T13
- [x] V1d3.T14b: The site groups of one comment line drop as a unit (D418; §F.10; plan review M4). T13 puts a coalesced `  # <tag>` on one site group of the line (the first in routed order); if that group alone is dropped later (`merge::guard` `drop_group`/`stop_group`, `site_edit::guard`), the other pins on the line survive without their recorded tag, breaking "no digest without its comment". `site_edit::guard` ends with `line_units`: site groups keyed by (file, line of `site.span.end`); when any member of a key has no splices while another has, every member's splices are dropped and its row becomes the first dropped member's row (routed order). The post-check blocks whole files, so it never splits a line. RED (`site_edit.rs` tests): `line_unit_drops_comment_holder_with_partner` (two site groups on one flow line, the non-holder dropped by an overlap → holder dropped, same row), `line_unit_drops_partner_with_holder` (holder dropped → partner dropped), guard `line_unit_keeps_other_lines`. Stub: no sweep. Planted: sweep skipped → `line_unit_drops_comment_holder_with_partner` red. Lane R runs GATE. Size ≈ 20.
  files: crates/pin-core/src/run/pass/site_edit.rs · verify: GATE && OPT0 · check: `grep -q 'fn line_unit_drops_comment_holder_with_partner' crates/pin-core/src/run/pass/site_edit.rs` · depends: T14

### Lane T — recorded tag and the GitLab plugin (`.worktrees/v1d3-t`; ∥ K, C, R, N, L; T15–T17)

- [x] V1d3.T15: The recorded tag decides re-pin vs moved tag for images (D420; V §5.7, S62; §F.8). `oci/decide.rs`: `plan_image_recorded(ctx, r, d, composed, recorded: Option<&str>) -> Plan`; `plan_image` = it with `None` (no caller changes). With `r.digest` set and `recorded = Some(w)`, `w` one tag token, compared with `r.effective_tag()` (`latest` when untagged; plan review M2 — else an untagged anyway pin re-pins on every run and `--check` never passes): `w ≠` composed tag → fresh pin of the composed tag (replace after the last `@`), `Status::Pinned`, `Plan.comment = Some(<composed tag>)`, `Notice::Plain`, never a moved reason, also with `image-exact = block`; `w =` composed tag → today's moved-tag guard; an accepted move (`--accept-moved`) writes `Plan.comment`. `None` or not one word → today's guard. RED (`oci/decide.rs` tests): `recorded_tag_differs_repins_with_comment`, `recorded_tag_differs_repins_under_block`, `recorded_tag_equal_keeps_moved_verdict`, `recorded_tag_latest_equals_untagged` (`reg/app@sha256:<d>` with `w = latest` → today's verdict, no re-pin), `recorded_tag_not_one_word_keeps_verdict`, `accepted_move_writes_comment`. Guard: every existing `plan_image_*` test unchanged. Stub: ignore `recorded`. Planted: re-pin whenever `recorded` is `Some` (equal included) → `recorded_tag_equal_keeps_moved_verdict` red; compare with `r.tag` instead of `effective_tag()` → `recorded_tag_latest_equals_untagged` red. Size ≈ 40.
  files: crates/pin-core/src/oci/decide.rs · verify: TC recorded_tag_ && TC plan_image_ && TC accepted_move && OPT0 · check: `grep -q 'pub async fn plan_image_recorded' crates/pin-core/src/oci/decide.rs && grep -q 'fn recorded_tag_latest_equals_untagged' crates/pin-core/src/oci/decide.rs` · depends: T1c
- [x] V1d3.T16: The GitLab plugin passes the recorded tag only for the anyway-pin shape (D420, §L L6 as narrowed by plan review M2). `origin.rs`: `Composed::in_tail(range) -> bool` (the composed byte range lies inside the tail leaf) and `Use::own_tail() -> bool` (the tail leaf is a literal at `self.at`, the notion `route.rs` l.160 `own_tail` already uses). `pin-gitlab-ci/src/lib.rs` `resolve_use`: `Parsed::Image(r)` → `plan_image_recorded(…, recorded.filter(|_| u.own_tail() && !composed.in_tail(tag range)))` (tag range: after the last `:` past the last `/`, before `@`): tail leaf = the use's own site, the tag outside it. A hand-written definition tail (`IMG: reg/app:$TAG@sha256:…  # 1.0` read by `image: $IMG`) keeps the moved verdict. RED (`pin-gitlab-ci/tests/resolve_use.rs`): `resolve_use_image_recorded_tag_repins` (`image: …/app:$TAG@sha256:<old>  # 2.4.1`, `TAG: "2.5.0"` → pinned fresh, comment `2.5.0`); guards `resolve_use_image_tag_in_tail_ignores_recorded` (`image: $IMG`, `IMG: "…/app:1.0@sha256:<old>"  # 0.9` → today's verdict) and `resolve_use_definition_tail_ignores_recorded` (`image: $IMG`, `IMG: reg/app:$TAG@sha256:<old>  # 1.0`, `TAG: "2.0"` → today's moved verdict, M2). `origin.rs` tests `composed_in_tail`, `use_own_tail`. Stub: always `None`. Planted: drop the `in_tail` filter → `resolve_use_image_tag_in_tail_ignores_recorded` red; drop the `own_tail` filter → `resolve_use_definition_tail_ignores_recorded` red. Size ≈ 30.
  files: crates/pin-core/src/origin.rs, crates/pin-gitlab-ci/src/lib.rs, crates/pin-gitlab-ci/tests/resolve_use.rs · verify: TG resolve_use_ && TC composed_in_tail && TC use_own_tail && OPT0 · check: `grep -q 'pub fn in_tail' crates/pin-core/src/origin.rs && grep -q 'pub fn own_tail' crates/pin-core/src/origin.rs && grep -q 'plan_image_recorded' crates/pin-gitlab-ci/src/lib.rs` · depends: T15
- [x] V1d3.T17: `pin_tag` and `names_in` for GitLab CI (D414, D422; §F.5). `pin_tag`: `Parsed::Image(r)` with `r.digest == None` → `Some(r.tag or "latest")`; components, includes, images with a digest → `None` (V §5.9: cases only for `image`/`services`). `names_in`: the names of `vars::lex(text, false)` variable tokens in order, deduped (`$$X` is not a name). RED (`pin-gitlab-ci/tests/plugin.rs`): `pin_tag_image_without_digest` (tag, `latest`, digest → `None`, include → `None`, component → `None`), `names_in_dollar_forms` (`$A`, `${B}`, `$$C`, `$A$A`). Stub: defaults. Planted: `Some` for includes → `pin_tag_image_without_digest` red. Lane T runs GATE. Size ≈ 20.
  files: crates/pin-gitlab-ci/src/lib.rs, crates/pin-gitlab-ci/tests/plugin.rs · verify: GATE && OPT0 · check: `grep -q 'fn pin_tag' crates/pin-gitlab-ci/src/lib.rs && grep -q 'fn names_in_dollar_forms' crates/pin-gitlab-ci/tests/plugin.rs` · depends: T16

### Lane N — rows and the notes model (`.worktrees/v1d3-n`; ∥ K, C, R, T, L; T18–T20)

- [x] V1d3.T18: Site-group rows (D421; V §5.9 rows, §8). `rows.rs`: a group with `dissolved` and no row emits nothing; a site group's row is a use-site row (reference = composed text, column of the use) with `VarKeys { variable: None, uses: [], resolved_anyway: <keys>, names }` **only when its status is pinned or ok** (§L L5); its skipped/unresolved rows are plain use-site rows. `report.rs` `suffix`: with `resolved_anyway` non-empty → `  (resolved anyway: <keys joined ", ">; $N1[, $N2 …])` (names `escape`d); JSON unchanged except `resolved_anyway`. RED: `rows.rs` `site_group_row_has_resolved_anyway`, `dissolved_group_emits_no_row`; `report.rs` `suffix_resolved_anyway` (two keys, two names, an escaped name), guard `var_keys_resolved_anyway_only` (existing). Stub: keys empty. Planted: keys on a skipped site row → `site_group_row_has_resolved_anyway` red. Size ≈ 40.
  files: crates/pin-core/src/run/pass/rows.rs, crates/pin-core/src/report.rs · verify: TC site_group_row && TC suffix_ && TC rows:: && OPT0 · check: `grep -q 'fn suffix_resolved_anyway' crates/pin-core/src/report.rs && grep -q 'resolved anyway: ' crates/pin-core/src/report.rs` · depends: T1c
- [x] V1d3.T19: The names a use reads (D422; VD68 "directly or through definitions, undefined and run-time names included"; §F.7). `notes::read(p, project, files, u) -> Vec<(String, Option<DefId>)>`: `p.names_in` of the use token's text, then through each definition the use reads (`Composed` var parts; `Failed.defs`), lexing each definition's value text with `p.names_in`; a name with a definition among those read is paired with it (one entry per definition, a job override gives two), else `None`. Memoised per definition across uses, `tick` per definition visited. RED (`notes.rs` tests, FakeModel): `names_read_direct_and_through_definitions`, `names_read_one_entry_per_definition` (job override), `names_read_undefined_has_no_definition`, `names_read_cycle_terminates` (definition cycle `A: $B`, `B: $A`, one use), budget `names_read_walk_bounded` (N = 200 uses each reading `$D1`, chain `D1: $D2` … `D49: $D50`: ticks ≤ N + 50 + c with the memo, ≈ N · 50 without; a cycle with one use does not exercise the memo, plan review Low). Stub: empty. Planted: no memo → `names_read_walk_bounded` red. Size ≈ 30.
  files: crates/pin-core/src/run/pass/notes.rs · verify: TC names_read_ && OPT0 · check: `grep -q 'fn names_read_one_entry_per_definition' crates/pin-core/src/run/pass/notes.rs` · depends: T18
- [x] V1d3.T20: The A3 notes (D422; VD68, row 86; §F.7). `notes::notes(p, project, states, groups, files) -> Vec<VarNote>`: for every run-file target use **not looked up** (its group has no `rep` and no site group covering its site has a `rep`; or the use is `Err`; parse errors included) and every `(name, def)` of `notes::read`: site = `def`'s line when `def` is in a run file, else the first use (project order) whose `read` holds the name; reason = the use's row reason verbatim (group row, `Failed.reason`, parse error). One note per (site, name, reason), sorted by (file, line, name, reason). A run-file definition read only by uses in unread files is never reached (not **found**). RED (`notes.rs` tests): `notes_site_is_definition_in_run_file`, `notes_undefined_name_at_first_use`, `notes_none_when_looked_up_or_anyway`, `notes_deduped_per_site_name_reason`, `notes_off_use_noted` (§L L10). Stub: empty. Planted: skip `Err` uses → `notes_undefined_name_at_first_use` red. Lane N runs GATE. Size ≈ 35.
  files: crates/pin-core/src/run/pass/notes.rs · verify: GATE && OPT0 · check: `grep -q 'fn notes_undefined_name_at_first_use' crates/pin-core/src/run/pass/notes.rs` · depends: T19

### Lane L — legacy oracle, S-L1 (`.worktrees/v1d3-l`; ∥ K, C, R, T, N; T21–T23)

- [x] V1d3.T21: `run_project_parity.rs` compares `run_project` with `run_project_in` (D423, §L L4). Replace `run(…)` with `run_project_in(…, &Repo { root, reader: &MemFiles…, env })` built as `pin-gitlab-ci/tests/pass_flow.rs` builds it, over the corpus files with no `$` (the pass differs from the per-file run on variables by design, D393); rename the test `run_project_matches_run_project_in_over_corpora`. Existing test changed: its only check compared against the legacy oracle (D287). Guard (green at RED); planted: drop one file from the `MemFiles` → the test red. Size 0 production.
  files: crates/pin-toolkit/tests/run_project_parity.rs · verify: TT run_project_matches && OPT0 · check: `grep -q 'fn run_project_matches_run_project_in_over_corpora' crates/pin-toolkit/tests/run_project_parity.rs` · depends: T1c
- [x] V1d3.T22: Delete the legacy `run` and `run_routes.rs` (D287, D423). `run.rs` l.1492–1515 (`#[doc(hidden)] … pub async fn run`) and the module doc's mention (l.3–4); `crates/pin-core/tests/run_routes.rs` deleted (no `[[test]]` stanza); `run_project.rs` `mod oracle`: `Driver::Legacy` removed, `differ` compares `project` with `path_only` where the corpus has no links (L1), and corpora with links keep their own asserts (named reason D287). Before/after evidence: `cargo test -p pin-core --all-features -- --list | wc -l` before and after (difference = the deleted tests, listed), BUILDS green. Size ≈ −30.
  files: crates/pin-core/src/run.rs, crates/pin-core/tests/{run_routes.rs,run_project.rs} · verify: BUILDS && V_CORE && OPT0 · check: `! grep -q 'pub async fn run(' crates/pin-core/src/run.rs && test ! -e crates/pin-core/tests/run_routes.rs && ! grep -q 'Driver::Legacy' crates/pin-core/tests/run_project.rs` · depends: T21
- [x] V1d3.T23: S-L1 recorded, test-only (D424 as decided: record-only; §L L3; main §14.1 S-L1; plan review M1). Why no rule: GitLab's `Gitlab::Ci::Config::External::Processor#perform` deletes `:include` (`remove_include_keyword!`) before `Tags::Resolver` runs (`lib/gitlab/ci/config.rb` `build_config`), so `!reference [include, ref]` is a config error there and the pinned SHA is never consumed; and our scan's `Node::Tagged` carries no args (`pin-core/src/yaml.rs` l.99–105), so the rule cannot be built per file (D376) without touching the scan (SCAN0). Documenting test (`tests/variables_adversarial.rs`): `sl1_reference_of_single_mapping_include_ref` — `include: {project: gitlab-org/cli, ref: v1.36.0}` (single mapping) + a trigger include `ref: !reference [include, ref]`, (i) same project, (ii) another project, both modes: asserts today's output (the entry pinned, rows as today), its doc comment cites the two GitLab sources above and "config error in GitLab, never consumed". The §14.1 note citing `remove_include_keyword!` is written by T44 (SPEC0 holds until T44). No production change, no expectation change. Guard (green at RED); planted: `discover.rs` `IncludeRef.alias_read` set for every include entry → `sl1_reference_of_single_mapping_include_ref` red (the entry is no longer pinned). Lane L runs GATE. Size 0 production.
  files: crates/pin-toolkit/tests/variables_adversarial.rs · verify: GATE && OPT0 · check: `grep -q 'fn sl1_reference_of_single_mapping_include_ref' crates/pin-toolkit/tests/variables_adversarial.rs && grep -q 'remove_include_keyword' crates/pin-toolkit/tests/variables_adversarial.rs` · depends: T22

**Join A** (orchestrator): merge lanes K, C, R, T, N, L into `v1d3`; GATE, DRIFT, OPT0; remove the lane worktrees, branches and target directories.

### Serial after Join A

- [ ] V1d3.T24: End to end, the opt-in property and the pass-level guards (D410, D416, D419; S55 basic; §D; plan review H1, H2, H4, M5). `tests/variables_anyway.rs`: `anyway_end_to_end_s55` (S55 with `different-artifacts-match = "SVC_VERSION"`: two rows pinned at the use sites, one `  # 2.4.1`, `SVC_VERSION` bytes unchanged, JSON `resolved_anyway: ["different-artifacts"]` on both, human suffix `(resolved anyway: different-artifacts; $SVC_VERSION)`, exit 0); `anyway_update_first_run_pins` (S55 + the table + `--update`, a newer tag served: first run → both rows `pinned` at the use sites with `  # 2.4.1`, no tag edit, `SVC_VERSION` unchanged, no `internal` reason; H2); property `anyway_keys_false_equal_absent` (∀ T0b corpus × mode × format: no table, `ANYWAY_OFF` and a table `different-artifacts-match = "VERSION"` (anchored, it matches no name of any corpus) each render to T0b's B3 golden `off_<corpus>_<mode>` (same `insta` names, `INSTA_UPDATE=no`), so the off-states are compared with BASE, not only with each other, M5); `anyway_needs_the_setting` (S55 without the table = S4: `unresolved`, exit 1). pin-core `run/pass.rs` test `pass_site_group_pin_survives_post_check` (moved from T14, H1: FakeModel through `pass::plan`, a dissolvable S55-shaped model, both models given: the site group's pin and comment survive steps 7–8, its row pinned). Planted (each with its red test): `step4a` returns `groups` unchanged → `anyway_end_to_end_s55`; `-match` compiled without anchors (T1a) → `anyway_keys_false_equal_absent` (the `VERSION` table now matches `SVC_VERSION`; red at the non-matching-table state); `enabled` returns `true` for every name → `anyway_keys_false_equal_absent` (red at the no-table state against the B3 golden — without M5's goldens all three states change alike and the property stays green, H4); site group `decision: None` (T9) → `anyway_update_first_run_pins` (`unresolved (internal: …)`); post expectation without the digest (T14) → `pass_site_group_pin_survives_post_check`. Size 0 production.
  files: crates/pin-toolkit/tests/variables_anyway.rs, crates/pin-core/src/run/pass.rs (tests only) · verify: TT variables_anyway && TC pass_site_group_pin && OPT0 · check: `grep -q 'fn anyway_end_to_end_s55' crates/pin-toolkit/tests/variables_anyway.rs && grep -q 'fn anyway_keys_false_equal_absent' crates/pin-toolkit/tests/variables_anyway.rs && grep -q 'fn anyway_update_first_run_pins' crates/pin-toolkit/tests/variables_anyway.rs && grep -q 'fn pass_site_group_pin_survives_post_check' crates/pin-core/src/run/pass.rs` · depends: Join A
- [ ] V1d3.T24b: The recorded tag of a flow-line pin (D420; S62 on S55's flow output; §L L13). `Site::recorded_tag` refuses a token followed by more flow content (`, …]`), so S55's `services: […/api:$V@sha256:…, …/worker:$V@sha256:…]  # 2.4.1` records nothing and a bump would raise the moved verdict. `origin.rs`: `Site::line_tag(text)` = the version comment ending the token's last line (`edit::version_in`), also when flow content follows the token; `None` for block scalars. `plugin.rs`: hook `fn recorded_on_line(&self, _p: &Self::Parsed) -> bool { false }`; gitlab-ci: `true` for `Parsed::Image` only (includes and components keep V1d-2's conservative flow rule, guard `flow_include_comment_is_not_the_recorded_tag`). `run/pass.rs` `recorded_tag`: strict tag, else `line_tag` when `recorded_on_line`. `route.rs`: a re-pin whose recorded tag came from the line replaces that line-end comment (T12's line rule, as T12b does for the token's own comment), never inserts after the token. Caveat (plan review L13): a line tag shared by tokens of different composed tags is refused (T13 `repin_comments_different_refused`). RED (`tests/variables_anyway.rs`): `s62_flow_line_bump_repins` (S55 output, `SVC_VERSION: "2.5.0"` → both re-pinned, one `  # 2.5.0`, pinned, no moved reason; variant `[…/api:$A@sha256:…, …/worker:$B@sha256:…]  # 1.0` with `A` bumped only → both `skipped (no safe place for comment)`, nothing written); units `site_line_tag` (origin.rs), `recorded_on_line_images_only` (gitlab-ci `plugin.rs` tests). Guard: `flow_include_comment_is_not_the_recorded_tag`. Planted: `recorded_on_line` true for includes → the guard red. Size ≈ 45.
  files: crates/pin-core/src/{origin.rs,plugin.rs}, crates/pin-core/src/run/pass.rs, crates/pin-core/src/run/pass/route.rs, crates/pin-gitlab-ci/src/lib.rs, crates/pin-gitlab-ci/tests/plugin.rs, crates/pin-toolkit/tests/variables_anyway.rs · verify: TT s62_flow && TC site_line_tag && TG recorded_on_line && TC flow_include_comment && OPT0 · check: `grep -q 'pub fn line_tag' crates/pin-core/src/origin.rs && grep -q 'fn s62_flow_line_bump_repins' crates/pin-toolkit/tests/variables_anyway.rs` · depends: T24
- [ ] V1d3.T25: Print the A3 notes at verbose (D422; VD68, PT-V13, row 86). `pin-toolkit/src/stderr.rs` `var_notes(report, diag)`: one `diag.note(Some(file), Some(line), "${NAME} not resolved ({reason})")` per `Report.var_notes` entry (name `escape`d, reason verbatim), called where `stderr::moved` is called. RED (`tests/verbosity.rs`): `variable_notes_at_verbose` (notes at `-v`, `--debug` and `verbosity = "verbose"` only; sorted, deduped; default and `quiet` stderr byte-equal to the run without notes; JSON equal across levels). **Changed existing expectations** (VD68, named): `verbosity.rs` `verbose_notes` l.120 (`-v` and global-verbose `want` gain `pin-toolkit: note: sub/.gitlab-ci.yml:1: $X not resolved (<reason>)`), and every `-v`/`--debug` expectation in `debug.rs`, `variables_sources.rs`, `moved_tags.rs`, `remote_gate.rs`, `drift.rs` (must stay DRIFT0: a drift change → stop and report), `own_path.rs`, `config_layers.rs`, `own_path_helm.rs`, `projects.rs` that gains note lines; each gains only `… not resolved (…)` lines (verify with `no_var_notes(actual) == old want`); list every changed test in the commit body. Planted: notes at default verbosity → `variable_notes_at_verbose` red. Size ≈ 25.
  files: crates/pin-toolkit/src/{stderr.rs,lib.rs}, crates/pin-toolkit/tests/verbosity.rs, the `-v` suites named above (expectations only) · verify: GATE && OPT0 · check: `grep -q 'fn variable_notes_at_verbose' crates/pin-toolkit/tests/verbosity.rs && grep -q 'fn var_notes' crates/pin-toolkit/src/stderr.rs` · depends: T24b
- [ ] V1d3.T26: CHECKPOINT REVIEW (fresh read-only subagent, `review` card; not Opus). Input: `git diff $B3..HEAD -- crates` and §B, §D, §F, §G.2. Questions: does any site-group splice reach a scalar another reader composes differently (walk §G.2 by hand on the code)? Does any path write without `[pin.resolve-anyway]` or `-v`? Are the tags written validated (D78)? Is every RED/plant in the commit bodies real? Output `.superpowers/sdd/<date>-v1d3/checkpoint-3.md` with verdict; each high/medium becomes `V1d3.T26a…` (RED first, then fix, then a spot check of the fix diff by a fresh subagent; decisions D427–D429). Size 0.
  files: (review output only) · verify: the review file exists with a verdict · check: `test -n "$(git log --format=%s -1 --grep='V1d3.T26')"` · depends: T25

**Fork B** (orchestrator): open test-only lanes S, V, X1, X2, D after T26 and its fixes. No production file changes; a red that needs one → stop and report.

### Lane S — acceptance (`.worktrees/v1d3-s`; ∥ V, X1, X2, D; T27–T32; two legs: S1 T27–T29, S2 T30–T32)

- [ ] V1d3.T27: S55 and row 76 (case A). `s55_row76_flow_line_one_comment` (main shape), `s55_variants` (block sequence → one comment per line; `api:$A, worker:$B` on one flow line → both `skipped (no safe place for comment)`, nothing written; `match = "SVC"` → as no setting; `different-artifacts = true` → as `match`; `--no-variables` → nothing anyway). Planted: unanchored regex → `s55_variants` red (the `"SVC"` half). Size 0.
  files: crates/pin-toolkit/tests/variables_anyway.rs · verify: TT s55_ && OPT0 · check: `grep -q 'fn s55_row76_flow_line_one_comment' crates/pin-toolkit/tests/variables_anyway.rs` · depends: Fork B
- [ ] V1d3.T28: S56, S57 and row 77 (case B), with the service-off carry-over. `s56_row77_pinned_at_image_site` (definition and script byte-identical); `s56_variants` (S18 `PUSH_ARGS` unchanged; S20 `reg/app:$V` pinned, the other use stays `skipped ($CI_COMMIT_TAG is set at run time)`; S35 off service unchanged via **both** `what = "gitlab-ci:service"` and `where = "variable-part"` (orchestrator notes: only `row56_` covered the off-use rule); S19 env-only reader `TC_IMAGE` unchanged); `s57_row77_downstream_reader_unchanged` (S37 downstream B pushes `…/app:$APP_VERSION`, `other-readers-match = "APP_VERSION"` → pinned at A's use site, A's `APP_VERSION` unchanged, B never written; S38's unread B likewise). Planted: dissolve with only the first outcome enabled → `s56_variants` red (the S20 half). Size 0.
  files: crates/pin-toolkit/tests/variables_anyway.rs · verify: TT s56_ && TT s57_ && OPT0 · check: `grep -q 'fn s57_row77_downstream_reader_unchanged' crates/pin-toolkit/tests/variables_anyway.rs` · depends: T27
- [ ] V1d3.T29: S58 and row 78 (case C). `s58_row78_outside_run_pinned_at_use_site` (S12 + `outside-run-match = "TAG"`; the context file byte-identical); `s58_s25_needs_both_cases` (only `different-artifacts-match` → `skipped ($TAG is defined in <f>, which is not in this run's files)` at the first use site; both → one pin per run use site). Planted: `any` over cases (T7) → `s58_s25_needs_both_cases` red. Size 0.
  files: crates/pin-toolkit/tests/variables_anyway.rs · verify: TT s58_ && OPT0 · check: `grep -q 'fn s58_s25_needs_both_cases' crates/pin-toolkit/tests/variables_anyway.rs` · depends: T28
- [ ] V1d3.T30: S61 (a),(b),(d) and row 81 (not cases). `s61a_template_two_tags_unresolved_per_job`; `s61b_frozen_never_anyway` (conditional include, row 42, every key on); `s61d_digest_in_definition_rule2_stays`; `row81_not_cases` (one shape each, every key on, output equal to keys off: rule 4, frozen (typed, `expand: false`), `rules:variables` VD17, `parallel:matrix` VD18, run-time/undefined, child-forwarded VD19, unfollowable local include, computed tail, no run-file use site, off by rule and by `--no-variables`, leak guard). Planted: frozen through 4a (drop `mark` from not-cases) → `s61b_frozen_never_anyway` red. Size 0.
  files: crates/pin-toolkit/tests/variables_anyway.rs · verify: TT s61 && TT row81_ && OPT0 · check: `grep -q 'fn row81_not_cases' crates/pin-toolkit/tests/variables_anyway.rs` · depends: T29
- [ ] V1d3.T31: S61 (e),(f) and row 88 (site group per site). `s61e_row88_one_site_group_two_jobs` (one row, one pin, one comment, no `internal: overlapping edits`); `s61f_row88_override_unresolved_per_job` (both enabled → `unresolved (resolves to different artifacts per job: …/app:1.0 (job a), …/app:2.0 (job b))` at the template, nothing written; only top-level `TAG` enabled → both keep step-4 rows); `row88_splice_end_err_skips_only_that_site` (one block-scalar use site + one plain site → the plain one pinned). Planted: site groups per use → `s61e_row88_one_site_group_two_jobs` red; site group although one group not dissolved → `s61f_row88_override_unresolved_per_job` red; skip the whole group on a `splice_end` `Err` → `row88_splice_end_err_skips_only_that_site` red. Size 0.
  files: crates/pin-toolkit/tests/variables_anyway.rs · verify: TT s61e && TT s61f && TT row88_ && OPT0 · check: `grep -q 'fn s61f_row88_override_unresolved_per_job' crates/pin-toolkit/tests/variables_anyway.rs` · depends: T30
- [ ] V1d3.T32: S62 and row 87 (later runs). `s62_second_run_no_edits` (on S55's output: 0 edits, rows ok, `resolved_anyway` absent); `s62_row87_bump_repins` (`2.5.0`: `--check` exit 1; run writes digests and `# 2.5.0`; pinned, no moved reason or warning; also `image-exact = "block"`); `s62_moved_verdicts` (comment kept + registry other digest → moved verdict: warn by default, `block` → `unresolved (tag moved: …)`; no comment → moved verdict when the digest differs; `--accept-moved` writes the comment; setting removed → pins still maintained, no new pins); `s62_update_not_offered` (`--update` → no tag edit, definition unchanged); `s62_single_line_bump_replaces_comment` (S55's block-sequence output and a single-line `image: …/app:$TAG@sha256:<old>  # 2.4.1`, bumped to `2.5.0`, both modes: exactly one `# 2.5.0` per line, no `2.4.1` left, never both; a third run: 0 edits; plan review H3). Planted: omit the comment on bump → `s62_row87_bump_repins` red; treat a bump as moved → `s62_row87_bump_repins` red under `block`; T12b's `recorded` = `replaces_commit` only → `s62_single_line_bump_replaces_comment` red. Lane S runs GATE. Size 0.
  files: crates/pin-toolkit/tests/variables_anyway.rs · verify: GATE && OPT0 · check: `grep -q 'fn s62_row87_bump_repins' crates/pin-toolkit/tests/variables_anyway.rs && grep -q 'fn s62_single_line_bump_replaces_comment' crates/pin-toolkit/tests/variables_anyway.rs` · depends: T31

### Lane V — S66 (`.worktrees/v1d3-v`; ∥ S, X1, X2, D; T33)

- [ ] V1d3.T33: S66 fixture `verbose-notes` and row 86. New fixture `crates/pin-toolkit/tests/fixtures/verbose-notes/{.gitlab-ci.yml,ci/unread.yml}` (not under `pin-gitlab-ci/tests/fixtures`, which `fixture_snapshots` reads: no new snapshot); shape §G.1 S66. `s66_row86_verbose_notes` (default, `-v`, global `verbosity = "verbose"`: at verbose one note per (site, name, reason), e.g. `pin-toolkit: note: .gitlab-ci.yml:4: $APP_VERSION not resolved ($APP_VERSION is also used at .gitlab-ci.yml:30 (script))`; `$DEV_MODEL_VERSION_IMAGE` and `$CI_COMMIT_TAG` noted; `REG` and `T` with the include reason; none for `GO_IMAGE`; stdout, JSON and default stderr unchanged); `s66_anyway_names_get_no_note` (with `ANYWAY_ALL`, the resolved name's note is gone). Planted: skip failed-composition names → `s66_row86_verbose_notes` red; notes at default → red. Lane V runs GATE. Size 0.
  files: crates/pin-toolkit/tests/verbosity.rs, crates/pin-toolkit/tests/fixtures/verbose-notes/** · verify: GATE && OPT0 && NIX · check: `grep -q 'fn s66_row86_verbose_notes' crates/pin-toolkit/tests/verbosity.rs && test -f crates/pin-toolkit/tests/fixtures/verbose-notes/.gitlab-ci.yml` · depends: Fork B

### Lane X1 — wrong-digest families F1–F3 (`.worktrees/v1d3-x1`; ∥ S, V, X2, D; T34–T36)

Every test here: every A–C key on (`ANYWAY_ALL`), both modes (default and `--no-variables`), **the exact status and reason of the row at every reader line** and the exact written bytes (`comments_added` for E2), plus `assert_no_wrong_digest(before, after, readers)` with every reader of §G.2's shape listed, plus the lane control `ctl_anyway()` pinned in default mode. One test function per (family, route) cell of §G.2. Plants follow §G.2 (the layer that decides; "backstops off" plants disable the named backstops in the same planted diff, as K02b did); the `--no-variables` halves of E1/E2 are guards (variables off is all-off, not a case). A plant whose named test stays green is not recorded as seen: the cell becomes a guard with the reason in the commit body and §G.2 (T42 audits it).

- [ ] V1d3.T34: F1 aliases × E1, E2, E3. `fam_alias_e1_site_pin`, `fam_alias_e2_site_comment`, `fam_alias_e3_recorded_repin` (shapes §G.2 F1). Plants per §G.2 F1; lane control plant (no `[pin.resolve-anyway]` table) → every test of the lane red once. Size 0.
  files: crates/pin-toolkit/tests/variables_anyway_families.rs · verify: TT fam_alias_ && OPT0 · check: `grep -q 'fn fam_alias_e3_recorded_repin' crates/pin-toolkit/tests/variables_anyway_families.rs` · depends: Fork B
- [ ] V1d3.T35: F2 `!reference` × E1, E2, E3. `fam_reference_e1_site_pin`, `fam_reference_e2_site_comment`, `fam_reference_e3_recorded_repin`. Plants per §G.2 F2. Size 0.
  files: crates/pin-toolkit/tests/variables_anyway_families.rs · verify: TT fam_reference_ && OPT0 · check: `grep -q 'fn fam_reference_e1_site_pin' crates/pin-toolkit/tests/variables_anyway_families.rs` · depends: T34
- [ ] V1d3.T36: F3 anchors on include entries × E1, E2, E3. `fam_include_anchor_e1_site_pin`, `fam_include_anchor_e2_site_comment`, `fam_include_anchor_e3_recorded_repin` (include bytes and include rows equal to the keys-off run). Plants per §G.2 F3. Lane X1 runs GATE. Size 0.
  files: crates/pin-toolkit/tests/variables_anyway_families.rs · verify: GATE && OPT0 · check: `grep -q 'fn fam_include_anchor_e2_site_comment' crates/pin-toolkit/tests/variables_anyway_families.rs` · depends: T35

### Lane X2 — wrong-digest families F4–F6 (`.worktrees/v1d3-x2`; ∥ S, V, X1, D; T37–T39)

Same rules as Lane X1.

- [ ] V1d3.T37: F4 forwarding to trigger include/project × E1, E2, E3. `fam_forward_e1_site_pin`, `fam_forward_e2_site_comment`, `fam_forward_e3_recorded_repin`. Plants per §G.2 F4; lane control plant once. Size 0.
  files: crates/pin-toolkit/tests/variables_anyway_families_scope.rs · verify: TT fam_forward_ && OPT0 · check: `grep -q 'fn fam_forward_e1_site_pin' crates/pin-toolkit/tests/variables_anyway_families_scope.rs` · depends: Fork B
- [ ] V1d3.T38: F5 image-paths waivers × E1, E2, E3. `fam_waiver_e1_site_pin`, `fam_waiver_e2_site_comment`, `fam_waiver_e3_recorded_repin` (the S-H1 shape included: waived forwarding occurrences). Plants per §G.2 F5. Size 0.
  files: crates/pin-toolkit/tests/variables_anyway_families_scope.rs · verify: TT fam_waiver_ && OPT0 · check: `grep -q 'fn fam_waiver_e3_recorded_repin' crates/pin-toolkit/tests/variables_anyway_families_scope.rs` · depends: T37
- [ ] V1d3.T39: F6 stopped scans × E1, E2, E3. `fam_stopped_e1_site_pin`, `fam_stopped_e2_site_comment`, `fam_stopped_e3_recorded_repin` (`ScanCut` and `Budget` via low `[limits] project-units`; rows name the cause). Plants per §G.2 F6. Lane X2 runs GATE. Size 0.
  files: crates/pin-toolkit/tests/variables_anyway_families_scope.rs · verify: GATE && OPT0 · check: `grep -q 'fn fam_stopped_e2_site_comment' crates/pin-toolkit/tests/variables_anyway_families_scope.rs` · depends: T38

### Lane D — cost (`.worktrees/v1d3-d`; ∥ S, V, X1, X2; T40)

- [ ] V1d3.T40: Timing and memory with resolve anyway on (orchestrator notes: fanout RSS margin ~2 %, timing ≤ 5 s unstable). `variables_timing.rs`: `anyway_all_keys_within_budget` (the existing timing corpus with `ANYWAY_ALL`: same bound as the keys-off test); `anyway_dense_dissolving_within_budget` (a generated corpus whose groups actually dissolve: 300 jobs `image: reg/app-<k>:$TAG`, `TAG` overridden in half of them so case A fires for every group, `ANYWAY_ALL`; same bound); re-measure the keys-off timing and `pass_peak_memory_dense_services_file` on an idle host (`nproc`, load average and three runs in the commit body). Over budget → stop and report (§L L8). Planted: real quadratic work in `dissolve::sites` (U(S) found by a linear scan of every use per site instead of the `at_site` map; `steps::tick` is `#[cfg(test)]` in pin-core and pin-gitlab-ci, so a tick plant cannot slow the binary, plan review Low) → `anyway_dense_dissolving_within_budget` red. Lane D runs GATE. Size 0.
  files: crates/pin-toolkit/tests/variables_timing.rs · verify: GATE && OPT0 · check: `grep -q 'fn anyway_all_keys_within_budget' crates/pin-toolkit/tests/variables_timing.rs && grep -q 'fn anyway_dense_dissolving_within_budget' crates/pin-toolkit/tests/variables_timing.rs` · depends: Fork B

**Join B** (orchestrator): merge lanes S, V, X1, X2, D; GATE, DRIFT, OPT0; remove worktrees, branches, target directories.

### Serial close

- [ ] V1d3.T41: SECURITY REVIEW (Opus card, `model: "anthropic/claude-opus-5-5"`). Focus: D78 for the comment tag (grammar, `latest`, `#`/newline/quote in a tag, a tag from an escape); the three new edit routes against §G.2, re-derived by hand on the code with two shapes per family beyond §G.2 in a scratch repo under `.tmp/`; `splice_end` on quoted scalars with escapes; regex cost from a repository `-match` (size limit as `moved.rs`); notes leaking text (VD62). Output `.superpowers/sdd/<date>-v1d3/security-review-3.md`. Each high/medium → `V1d3.T41a…` (RED binary test first in both modes, fix, spot check of the fix diff by a fresh subagent, written to `…/spotcheck-3-<id>.md`). Size 0.
  files: (review output; fix tasks name theirs) · verify: review file with verdict; every fix task GATE · check: `test -n "$(git log --format=%s -1 --grep='V1d3.T41')"` · depends: Join B
- [ ] V1d3.T42: ACCEPTANCE SWEEP. Re-plant every planted violation of this plan (commit bodies, §E, §G.2), run **the named test filter only**, confirm that test is red, revert; any plant whose named test stays green is a gap (fix the test or the plan line). GATE, NIX (every new file under `crates/`; `nix/common.nix` fileset unchanged unless a file outside `crates/` was added — acceptance-2b GAP1), DRIFT, LEGS, BUILDS (no build reaches `run` or `run_routes.rs`), OPT0, SPEC0; `! grep -rn 'build-up: V1d3\.\|build-up: V1d-3' crates` (GAP2); the §E table has no row without a check. Log `.superpowers/sdd/<date>-v1d3/acceptance-3.md` (gate counts, plants table plant → test → red seen). Size 0.
  files: (log only) · verify: as listed · check: `! grep -rqn 'build-up: V1d3\.' crates` · depends: T41 and its fixes
- [ ] V1d3.T43: README (D410, D422). "**Behaviour changes (V1d).**" (README l.~904) gains: resolve anyway (opt-in `[pin.resolve-anyway]`, cases A–C, use-site pins with `  # <tag>`, the definition never written, later runs and the recorded tag, `resolved_anyway` in JSON); `-v` notes `… not resolved (…)`; the S62 recorded-tag rule (a pinned `…:$TAG@sha256:…  # <tag>` re-pins on a bump, also without the table). A `[pin.resolve-anyway]` settings section next to `### Moved tags` (README l.~2456) showing the anchored `-match` beside the moved-tags unanchored `match` (P7-8), the ten keys, repository layer only (group with M-G), D/E inert until V1e-1. RED (`tests/readme_keys.rs`): `readme_behaviour_v1d_mentions_resolve_anyway` (the V1d block names `[pin.resolve-anyway]`, `resolved_anyway`, `not resolved`, `-v`, `# <tag>`; the section names `-match`, `anchored`, the ten keys). Guards: `readme_behaviour_v1d_mentions_variables`, `scripts/check-readme-anchors.sh`. Size 0 production.
  files: README.md, crates/pin-toolkit/tests/readme_keys.rs · verify: TT readme_ && bash scripts/check-readme-anchors.sh && NIX && OPT0 · check: `grep -q 'fn readme_behaviour_v1d_mentions_resolve_anyway' crates/pin-toolkit/tests/readme_keys.rs` · depends: T42
- [ ] V1d3.T44: CLOSE-OUT. Main spec: decision rows D410–D429 (§C, final wording), §14.1 "V1d-3 close-out" (gate counts, review fixes with commits, carry-overs to V1e-1: S61(c), cases D/E, `Failed.as_seen`, leak guard followed half, the group layer half of PT-C21 to M-G, X1 aliased include `ref` without a row, timing/RSS result; S-L1 recorded with no change: GitLab's `Processor#perform` deletes `:include` (`remove_include_keyword!`) before `Tags::Resolver` runs (`lib/gitlab/ci/config.rb` `build_config`), so `!reference [include, …]` is a GitLab config error and the pinned SHA is never consumed; T23's documenting test); V spec §15.1 row 10 Built, as-built notes for §5.4 step 4a/6/7, §5.7, §5.9, VD68 (where each piece lives); P spec §8.10 as-built (repository layer only until M-G); outline §3 status and §4/§5 rows ticked; this plan's §L answers. SPEC0 ends here. Size 0.
  files: docs/superpowers/specs/{2026-11-09-pin-toolkit-design.md,2026-11-12-variable-resolution-design.md,2026-11-12-projects-policy-design.md}, docs/plans/{v1d-outline.md,v1d3-resolve-anyway.md} · verify: GATE && NIX · check: `grep -q 'V1d-3 close-out' docs/superpowers/specs/2026-11-09-pin-toolkit-design.md && grep -q 'D429' docs/superpowers/specs/2026-11-09-pin-toolkit-design.md` · depends: T43
- [ ] V1d3.T45: FINAL REVIEW (Opus card, `model: "anthropic/claude-opus-5-5"`, read-only). Input: `git diff $B3..HEAD`, this plan, the review files. Re-derive two adversarial shapes per §G.2 family beyond the tests, in a scratch repo under `.tmp/` (both modes, every key on), and one S-L1 shape; check opt-in (no table, no `-v` → output byte-equal to `B3` on every §G.1 corpus); verdict approve / approve-with-fixes / reject in `.superpowers/sdd/<date>-v1d3/final-review-3.md`. Fixes as `V1d3.T45a…` with a spot check each. Size 0.
  files: (review output) · verify: verdict recorded · check: `test -n "$(git log --format=%s -1 --grep='V1d3.T45')"` · depends: T44

## Design notes (not router tasks; read first)

### §A Motivation

**A.1 Requirement.** V1d-2 leaves a variable group unresolved or skipped whenever pinning its definition would change what another reader pulls (rule 1 different artifacts, rule 2/2b other readers, the definition outside the run). The owner's A1 (V rev. 6) lets a repository opt in, per case and per variable name, to pin **at the use sites** instead: `image: …/app:$TAG` → `image: …/app:$TAG@sha256:<d>  # 2.4.1`. The definition is never written, so every other reader keeps composing exactly what it composed before; the runner ends a name at `@` (os.Expand), so `$TAG@sha256:…` pulls the pinned digest. Later runs treat the pin as an ordinary use-site literal; the trailing `# <tag>` records which tag the digest belongs to, so a bumped `TAG` re-pins instead of raising a moved-tag verdict. A3 (VD68) makes every variable that was found but not resolved visible at `-v`. D287 retires the legacy `run` oracle now that the pass and `run_project` cover it.

**A.2 Touch points at B3** (T0 corrects line numbers):

| Piece | Where at B3 | Task |
|---|---|---|
| `Outcome`, `check`, `conflict`, `context`, `site_failed`, `site_other`, `Group`, `Reach::defs_at` | `crates/pin-core/src/share.rs` l.237, 271, 338, 347, 308, 322, 41, 227 | T6, T8, T9 |
| `decide::uses`, `where_of`, `check`, `leak_guard` | `crates/pin-core/src/run/pass/decide.rs` l.25, 118, 134, 177 | T6, T9 |
| `plan()` step order, `GroupPlan`, `Routed`, `PassOut`, `resolve` (reads `states[rep].decision` l.262–266), `recorded_tag` | `crates/pin-core/src/run/pass.rs` l.210, 92, 105, 49, 248, 306 | T1c, T24 |
| `decide_at` (async; step 3 awaits it, `pass/decide.rs` l.61) | `crates/pin-core/src/run.rs` l.1008 | T9 |
| `route::edits`, `use_splices` (`own_tail` l.160), `comment` (`recorded` = `replaces_commit` l.120; `comment` l.132) | `crates/pin-core/src/run/pass/route.rs` | T1c, T12b, T13 |
| `drop_group`, `stop_group`, `edit_sites` (drops per-file rows at a group's edit site when it has no splices, l.72–131) | `crates/pin-core/src/run/pass/merge.rs` l.218, 226, 72 | T14b (read), §D.1 |
| exceeded model → every use `Err(over())`; PI `also_read` | `crates/pin-gitlab-ci/src/pipeline/mod.rs` l.454–467, l.519–533 | §G.2 F2, F6 plants only |
| `IncludeRef.alias_read` (S-M1) | `crates/pin-gitlab-ci/src/discover.rs` l.100, 333 | T23 plant only |
| `ImageRef::effective_tag` | `crates/pin-core/src/oci/image_ref.rs` l.136 | T15 |
| `merge::guard` | `crates/pin-core/src/run/pass/merge.rs` l.333 | (unchanged; `site_edit::guard` runs after it) |
| `post::check`, `expected`, `planned`, `Splices::group_in` | `crates/pin-core/src/run/pass/post.rs` l.27, 191, 222, 309 | T14 |
| `rows::assemble`, `group`, `var_keys` | `crates/pin-core/src/run/pass/rows.rs` l.341, 137, 208 | T18 |
| `FakeModel` | `crates/pin-core/src/run/pass/fake.rs` l.121 (`impl Plugin` l.207) | T1b, T1c |
| `Site { comment_ok, verbatim }`, `Site::recorded_tag`, `Use::splice_end`, `Use::recorded_tag`, `Composed` | `crates/pin-core/src/origin.rs` l.20, 71, 457, 482 | T11, T12, T16 |
| `comment_insert` (appends after an existing comment, l.184–192), `version_comment`, `version_in`, `coalesce_comments` | `crates/pin-core/src/edit.rs` | T12, T12b, T13 |
| `plan_image`, `decide_image` | `crates/pin-core/src/oci/decide.rs` l.289 | T15 |
| `tag_ok` | `crates/pin-core/src/oci/chart.rs` l.213 | T12 |
| `regex_reason` | `crates/pin-core/src/moved.rs` (used l.170) | T2 |
| `Plugin` (`parse_use`, `resolve_use(…, recorded)`) | `crates/pin-core/src/plugin.rs` l.380–440 | T1b |
| `Policy { base, rules, trust }`, `Policy::new` | `crates/pin-core/src/policy/decide.rs` l.11, 19 | T1b |
| `Where`, `Decision { style, update, rule }` | `crates/pin-core/src/policy/mod.rs` l.30, 249 | T9 |
| `VarKeys`, `suffix`, `Report.orphans` | `crates/pin-core/src/report.rs` l.97, 372, 144 | T1b, T18 |
| `Diagnostics::note` | `crates/pin-core/src/diag.rs` l.237 | T25 |
| key registry (`name::PIN_OWN`, rows, `PREFIXED_TABLES`) | `crates/pin-core/src/keys.rs` l.224, 725, 259 | T3 |
| legacy `run`, module doc | `crates/pin-core/src/run.rs` l.1492–1516 (`pub async fn run` l.1501), l.3–4 | T22 |
| `run_project_in`, `run_project` | `crates/pin-core/src/run.rs` l.1649; `crates/pin-toolkit/src/lib.rs` l.819, l.862 (off Unix, D393) | (kept) |
| `resolve_use` (Image → `plan_image`) | `crates/pin-gitlab-ci/src/lib.rs` l.156 | T16, T17 |
| `vars::lex` | `crates/pin-gitlab-ci/src/vars.rs` l.34 | T17 |
| S-M1 refusal (T39g, D385) | `crates/pin-gitlab-ci/src/discover.rs` (`alias_read`) | T23 (plant only) |
| `Node::Tagged` (no args; why S-L1 cannot be built per file) | `crates/pin-core/src/yaml.rs` l.99–105 | T23 (cited) |
| `PinTable` | `crates/pin-toolkit/src/config/repo.rs` l.99 | T4 |
| `Policy::new` callers | `crates/pin-toolkit/src/projects.rs:276`, `config/mod.rs:1003`, `enable.rs:154` | T4 |
| `config show` text | `crates/pin-toolkit/src/show.rs` l.294 (`pin_rules` call l.363) | T5 |
| `stderr::moved` | `crates/pin-toolkit/src/stderr.rs` l.30 | T25 |
| test support (`digest_of`, `run_pass_repo`, `assert_no_wrong_digest`, `scratch_repo`) | `crates/pin-toolkit/tests/support/mod.rs` | T0b (uses), T1b |
| `verbose_notes` | `crates/pin-toolkit/tests/verbosity.rs` l.120 | T25 |
| `config show` expectations | `crates/pin-toolkit/tests/cli.rs` l.205, 296, 600 (`lines[..41]`), 710–720 (+ grep) | T5 |
| repo schema (compared by `cli.rs` l.1309) | `crates/pin-toolkit/schemas/repo.schema.json` | T4 |
| legacy users | `crates/pin-core/tests/run_routes.rs`; `run_project.rs` l.784–1143 `mod oracle`; `crates/pin-toolkit/tests/run_project_parity.rs` | T21, T22 |
| README V1d block, Moved tags, defaults block | `README.md` l.~904, l.~2456, l.~1347 | T3, T43 |

**A.3 Grep list** (T0 runs it at `B3`; every line must be found):

```
grep -n "pub fn check<T>\|pub enum Outcome\|fn site_other\|fn defs_at" crates/pin-core/src/share.rs
grep -n "fn where_of\|pub(crate) fn check\|fn leak_guard" crates/pin-core/src/run/pass/decide.rs
grep -n "async fn plan<\|struct GroupPlan\|pub struct PassOut\|fn recorded_tag\|states\[rep\].decision" crates/pin-core/src/run/pass.rs
grep -n "pub async fn decide_at" crates/pin-core/src/run.rs
grep -n "fn replaces_commit\|let own_tail" crates/pin-core/src/run/pass/route.rs
grep -n "pub fn comment_insert\|pub fn version_in" crates/pin-core/src/edit.rs
grep -n "fn drop_group\|fn stop_group\|fn edit_sites" crates/pin-core/src/run/pass/merge.rs
grep -n "fn expected\|fn group_in" crates/pin-core/src/run/pass/post.rs
grep -n "true => Err(over())\|fn also_read" crates/pin-gitlab-ci/src/pipeline/mod.rs
grep -n "alias_read" crates/pin-gitlab-ci/src/discover.rs
grep -n "pub fn effective_tag" crates/pin-core/src/oci/image_ref.rs
grep -n "pub fn splice_end\|pub fn recorded_tag\|comment_ok" crates/pin-core/src/origin.rs
grep -n "pub async fn plan_image" crates/pin-core/src/oci/decide.rs
grep -n "fn tag_ok" crates/pin-core/src/oci/chart.rs
grep -n "fn regex_reason" crates/pin-core/src/moved.rs
grep -n "async fn resolve_use\|fn parse_use" crates/pin-core/src/plugin.rs
grep -n "pub struct VarKeys\|fn suffix\|pub orphans" crates/pin-core/src/report.rs
grep -n "pub async fn run(\|pub async fn run_project_in" crates/pin-core/src/run.rs
grep -rn "Policy::new(" crates --include=*.rs
grep -n "struct PinTable" crates/pin-toolkit/src/config/repo.rs
grep -n "pin.rules = " crates/pin-toolkit/tests/*.rs
grep -n "fn verbose_notes" crates/pin-toolkit/tests/verbosity.rs
grep -n "pub(crate) fn lex" crates/pin-gitlab-ci/src/vars.rs
grep -n "Behaviour changes (V1d)\|### Moved tags" README.md
```

### §B Approach

**B.1 Pieces.** (1) settings → `Policy::anyway(case, name)`; (2) `share::check_cases` tags each step-4 outcome with its case; (3) step 4a in `run/pass/dissolve.rs`: dissolve groups whose every outcome is an enabled case, form one **site group** per use site whose every group dissolved, check it like a literal group (rule 4 across jobs, D378, styles, off, leak guard); (4) `run/pass/site_edit.rs`: the site group's pin is `Use::splice_end` + `  # <tag>`, comments coalesce per line, a guard proves no definition byte moves; (5) the recorded tag decides re-pin vs moved tag for images whose tag comes from a definition (later runs); (6) rows: use-site rows with `resolved_anyway`; (7) A3 notes computed in the pass, printed by the toolkit at verbose; (8) the legacy oracle deleted; (9) S-L1.

**B.2 Shape of the diff.** pin-core: one new policy module (`policy/anyway.rs`), three new pass modules (`dissolve.rs`, `site_edit.rs`, `notes.rs`), small edits to `share.rs` (projection), `decide.rs`, `route.rs`, `post.rs`, `rows.rs`, `report.rs`, `oci/decide.rs`, `origin.rs`, `plugin.rs`, `keys.rs`, `run.rs` (wiring; legacy `run` removed). pin-gitlab-ci: `lib.rs` (`pin_tag`, `names_in`, recorded tag for images), S-L1 in the include read set. pin-toolkit: config table, `config show`, `stderr::var_notes`, schema, README. Tests: three new toolkit suites, one fixture directory, units next to the code.

**B.3 Lanes and files** (exclusive per fork; `support/mod.rs` is Lane 0's and frozen after T1b; the T0b goldens are frozen by GOLD0):

| Lane | Tasks | Files |
|---|---|---|
| 0 | T0, T0b, T1a, T1b, T1c | this plan; T0b: toolkit `tests/variables_anyway.rs` (corpora, goldens), `tests/snapshots/variables_anyway__off_*.snap`; `policy/{anyway,mod,decide}.rs` (settings for real), `plugin.rs`, `report.rs`, `run.rs` (wiring), `run/pass.rs`, `run/pass/{dissolve,site_edit,notes,route,fake,rows}.rs` (stubs, literals, the route branch, async step 4a, `decision`/`tag`), toolkit `tests/support/mod.rs`, two new families test files |
| K | T2–T5 | `policy/anyway.rs` (error reason only), `moved.rs` (visibility), `keys.rs`; toolkit `config/{repo,mod}.rs`, `projects.rs`, `enable.rs`, `defaults.rs`, `show.rs`, `schemas/repo.schema.json`, `README.md`; tests `config_layers.rs`, `cli.rs`, `projects.rs`, `moved_tags.rs` |
| C | T6–T10 | `share.rs`, `run/pass/decide.rs`, `run/pass/dissolve.rs` |
| R | T11, T12, T12b, T13, T14, T14b | `run/pass/site_edit.rs`, `run/pass/route.rs`, `run/pass/post.rs` |
| T | T15–T17 | `oci/decide.rs`, `origin.rs`; gitlab-ci `lib.rs`, tests `resolve_use.rs`, `plugin.rs` |
| N | T18–T20 | `run/pass/rows.rs`, `report.rs`, `run/pass/notes.rs` |
| L | T21–T23 | `run.rs` (l.1492–1515, doc), `tests/run_routes.rs`, `tests/run_project.rs`; toolkit `tests/run_project_parity.rs`, `tests/variables_adversarial.rs` (T23 test-only) |
| (serial) | T24, T24b, T25, T26 | `tests/variables_anyway.rs`, pin-core `run/pass.rs` (T24 tests only); T24b: `origin.rs`, `plugin.rs`, `run/pass.rs`, `run/pass/route.rs`, gitlab-ci `lib.rs`, `tests/plugin.rs`; toolkit `src/{stderr,lib}.rs`, `tests/verbosity.rs` and the `-v` suites |
| S | T27–T32 | `tests/variables_anyway.rs` |
| V | T33 | `tests/verbosity.rs`, `tests/fixtures/verbose-notes/**` |
| X1 | T34–T36 | `tests/variables_anyway_families.rs` |
| X2 | T37–T39 | `tests/variables_anyway_families_scope.rs` |
| D | T40 | `tests/variables_timing.rs` |

Cross-lane contracts (fixed by T1a–T1c; a lane that needs another field stops and reports):
- C1. A `GroupPlan` with non-empty `anyway` is a site group: `group.def = None`, `group.class = Class::Literal`, `group.site` = the use scalar's `Site`, `group.uses` = every use at that site in project order, `cases` empty, `names` sorted and deduped without `$`; `rep` is `Some` only when `row` is `None`, and then `decision` and `tag` are `Some` (C3, C7). Every other group has `decision: None`, `tag: None`.
- C2. `dissolved = true` ⇒ the group has `row = None` and `rep = None` and emits no row; a dissolved group that keeps its step-4 row has `dissolved = false`.
- C3. `site_edit::route(project, gp, plan, files)` returns the splices of exactly one site (the pin, then the comment) or one `Skip`; it never calls `Composed::splice`. The comment tag is `gp.tag` (`Plugin::pin_tag` of the rep's parse, filled by `step4a`, T10; plan review Low: the carrier is fixed now, no `Routed.tag`).
- C4. `Plugin::pin_tag` is `Some` exactly for uses a use-site digest can pin; `Plugin::names_in` returns names without `$`, in text order, deduped.
- C5. `VarNote { file: String /* display path */, line: usize /* 1-based */, name: String /* no `$` */, reason: String /* verbatim */ }`; `PassOut.notes` sorted and deduped.
- C6. `plan_image(ctx, r, d, c)` ≡ `plan_image_recorded(ctx, r, d, c, None)`.
- C7. Step 5 resolves group `g` with `groups[g].decision` when `Some`, else with `states[rep].decision` (T1c). A site group's `decision` is its rep's decision in the `Where::Literal` cell with `update.enabled = false` (T9; VD13), so `--update` never plans a tag edit for a site group and its style and `whose` come from the literal cell (plan review H2). `dissolve::step4a` is `async` (the literal decisions need `Ctx::decide_at`).

**B.4 Order inside a task:** read the files named → write RED tests → stub → see red (quote it) → implement → green → plant/revert each planted violation (quote the red test) → rustfmt, clippy, measure size → `verify:` → commit.

### §C Decisions (D410–D429)

| # | Choice | Rationale | Rejected alternative, why |
|---|---|---|---|
| D410 | Resolve anyway on for cases A–C, opt-in by `[pin.resolve-anyway]`; D and E keys parsed and shown but inert until V1e-1 (no outcome maps to them) | outline §3, V rev. 6 R6-8; ten keys are one stable surface | parse only six keys now: a V1e-1 config break |
| D411 | `AnywaySettings` in `pin-core/src/policy/anyway.rs`; `Policy::with_anyway` builder; repository layer only until M-G adds group files | the three `Policy::new` callers stay untouched; no group layer exists at B3 (`lib.rs` "group none") | a fifth `Policy::new` argument: churn in 8 call sites |
| D412 | `-match` compiled `^(?:<re>)$` at load; reason via `regex_reason` (never the pattern); default regex size limit | P §8.10, K decision 17; one error style | compile at use: errors surface mid-run |
| D413 | `share::check_cases` tags outcomes; `check` is its projection | keeps every V1d-2 caller and test; one source of the VD38 order | a second rule walk in `dissolve.rs`: two copies of the rules drift |
| D414 | Dissolvable = a definition group, every outcome an enabled case, a run-file use, every use `Ok` with `pin_tag` `Some` (no digest held, image only), not exceeded | V §5.4 step 4a, §5.9 not-cases | dissolve on the first enabled outcome: S25/S58 plant |
| D415 | A site group forms only when every use at the site (all groups, all jobs, failed and dropped uses) is in a dissolved group and no definition has its value at the site | rev. 7 M1; the image-paths family (a use at a definition scalar would write a definition) | per-group site groups: S61(e) overlapping edits, S61(f) wrong digest |
| D416 | The site group is checked by `share::check` as a literal group (rule 4 across jobs, D378, styles, off with `Where::Literal`), update off (VD13), then the leak guard; its literal, update-off decision is stored in `GroupPlan.decision` and step 5 resolves with it (C7; step 4a is async) | one rule table; V §5.6 order; without the stored decision step 5 used the variable-class one and `--update` planned a tag edit (plan review H2) | trust the dissolved groups' checks: they never saw the other groups at the site; re-decide inside `resolve`: step 5 would need the site-group notion |
| D417 | Site pins only through `Use::splice_end`; an `Err` skips that site only | VD65; a pin is bytes appended to the same scalar (D78) | `Composed::splice`: lands in the tail leaf = the definition |
| D418 | Comment = composed tag, validated by the tag grammar; inserted at the end of the line's content; an existing equal comment is kept; any other `#` refuses; equal tags on one line coalesce, different tags or any other comment edit on the line refuse; the site groups of one comment line are kept or dropped as a unit (T14b) | rev. 7 H1, S55 H1, D78; no digest without its comment (plan review M4) | `coalesce_comments`' `# a, b`: the recorded tag becomes unreadable (S62); drop groups singly: a surviving pin loses the shared comment |
| D419 | `site_edit::guard` after `merge::guard`: site-group splices only at their own site and comment, never inside a definition value span | V §5.4 step 7 (c), defence in depth | rely on routing alone: the V1d-2 reviews found route bugs a guard would have caught |
| D420 | Recorded tag for images only when the tail leaf is the use's own scalar and the composed tag lies outside it (the anyway-pin shape); compared with `effective_tag()` (`latest`); differing one-word tag → fresh re-pin + comment, pinned, plain notice (also under `block`); the re-pin replaces the version comment it was read from (equal → no comment splice; T12b) | §5.7, S62 (a spec-mandated opt-in exception, Invariants); plan review M2 (hand-written definition tails keep the moved verdict), H3 (never `# old  # new`) | every image with a trailing comment: `image: $IMG` with a commented definition would change; append the new comment: the next run cannot read the recorded tag |
| D421 | Site rows: use-site rows; `resolved_anyway` and the suffix only on pinned/ok rows; `VarKeys.names` serde-skipped | V §8 (no `variable` on use-site rows); a skipped row is not "resolved" (§L L5) | keys on every site row: JSON consumers would count refusals as resolved |
| D422 | A3 notes computed in the pass (`notes.rs`, names via `Plugin::names_in`), carried in `Report.var_notes` (serde skip), printed by `stderr::var_notes` at verbose | D216 (the toolkit owns diagnostics); layering (GitLab lexing stays in the plugin) | print from pin-core: breaks D216 |
| D423 | Legacy `run` and `run_routes.rs` deleted; `run_project.rs` oracle compares project with path-only; `run_project_parity.rs` compares `run_project` with `run_project_in` on `$`-free corpora | D287; the parity of the off-Unix path with the Unix pass is worth keeping (§L L4) | retire the parity file: loses the only off-Unix parity check |
| D424 | S-L1: record-only; T23 documents today's output (the entry pinned) and T44 records why in §14.1 | GitLab deletes `:include` (`remove_include_keyword!`) before `Tags::Resolver`, so `!reference [include, …]` is a GitLab config error and the SHA is never consumed; the per-file scan's `Node::Tagged` has no args (plan review M1; main decided) | the conservative read rule: cannot be built per file without touching the scan (SCAN0) and guards nothing GitLab accepts |
| D425 | Wrong-digest families checklist (§G.2): every family × route has a binary test in both modes with every key on | main's brief; final-review-2b N1 | unit tests only: acceptance-2b found binary twins missing |
| D426 | X1 aliased include `ref` without a row stays (safe UX gap), recorded | orchestrator notes; out of V1d-3 scope | add a row: a reporting change in a security-sensitive path |
| D427–D429 | reserved for T26/T41/T45 review fixes | — | — |

### §D Behaviour

**D.1 Output changes (complete list):**
1. With `[pin.resolve-anyway]` enabling a case for a name: use-site pins `…@sha256:<d>` + `  # <tag>`; rows pinned at use sites with JSON `resolved_anyway` and the human suffix `  (resolved anyway: <keys>; $NAME…)`; new row texts `skipped (no safe place for comment)` and `skipped (<splice_end error>)`; a site group's rule 4 row `unresolved (resolves to different artifacts per job: …)`.
2. Uses that hold an anyway pin (`…:$TAG@sha256:…  # <tag>`: tail leaf = the use's own scalar, the tag outside it; written by item 1 or by hand): a bumped tag re-pins and **replaces** the comment (`# 2.4.1` → `# 2.5.0`, never both) instead of a moved-tag verdict, with or without the table (S62; the spec-mandated opt-in exception). No fixture or existing test holds this shape at B3 (§A.3; T16's guards cover `image: $IMG` and a definition tail, M2).
3. At `-v`/`--debug`/`verbosity = "verbose"`: `pin-toolkit: note: {file}:{line}: ${NAME} not resolved ({reason})` lines.
4. `config show`: ten `pin.resolve-anyway.*` lines; `repo.schema.json`; README key table and defaults block.
5. A dissolved group emits no row, and `merge.rs` `edit_sites` (l.72–131, `theirs = None`) drops any per-file row at its definition site (as for a refused group today; e.g. an `[image-paths]` target at the definition): visible only with the table, and asserted by the F5 cells' exact rows (T38).
6. Not user-visible: the legacy oracle is gone. S-L1 is recorded, not changed (D424).

**D.2 Why no snapshot or drift changes:** no fixture sets `[pin.resolve-anyway]`, runs at `-v`, or holds `$VAR@sha256` (§A.3), and `fixture_snapshots`/`drift.rs` run at default verbosity. `config show` is not snapshotted (`drift__debug_policy*.snap` hold no `pin.` line at B3). The composite drift corpus runs at `-v` (`drift.rs` l.349) but holds no `$`, so no note appears there. S-L1 changes nothing (D424). The only new snapshots are T0b's keys-off goldens, taken at B3 code and frozen by GOLD0.

### §E Scenario coverage

| Scenario / row | Check (task) | Planted violation → red |
|---|---|---|
| PT-C21 (repo half; group half → M-G, L1 approved by main) | `resolve_anyway_keys` (T4), `anyway_match_is_anchored` (T1a), `anyway_invalid_regex_names_case` (T2), `config_show_resolve_anyway` (T5) | unanchored → `anyway_match_is_anchored`; pattern in the reason → T2 test; `deny_unknown_fields` dropped → T4; lines misplaced → T5 |
| PT-V13 | `variable_notes_at_verbose` (T25) | notes at default → red |
| S55, row 76 | `anyway_end_to_end_s55`, `pass_site_group_pin_survives_post_check` (T24), `s55_row76_flow_line_one_comment`, `s55_variants` (T27) | unanchored regex → `s55_variants`; joined comment → `site_comments_different_tags_refused` (T13); post expectation without the digest → `pass_site_group_pin_survives_post_check` |
| S55 + `--update` (VD13; site-group decision) | `site_group_decision_update_off` (T9), `resolve_takes_group_decision` (T1c), `anyway_update_first_run_pins` (T24) | `decision: None` → `anyway_update_first_run_pins` (`internal`) |
| one comment line, one unit (D418) | `line_unit_drops_comment_holder_with_partner`, `line_unit_drops_partner_with_holder` (T14b) | sweep skipped → red |
| S56, row 77 | `s56_row77_pinned_at_image_site`, `s56_variants` (T28) | anyway pin into the definition → `site_pin_never_inside_a_definition` (T11) and `s56_row77_…` (definition bytes) |
| S57, row 77 | `s57_row77_downstream_reader_unchanged` (T28) | site group ignores `site_failed` → red |
| S58, row 78; S25 | `s58_row78_outside_run_pinned_at_use_site`, `s58_s25_needs_both_cases` (T29) | dissolve with only the first outcome enabled → `s58_s25_needs_both_cases` |
| S61 (a) | `s61a_template_two_tags_unresolved_per_job` (T30) | rule 4 tagged A → red |
| S61 (b) | `s61b_frozen_never_anyway` (T30) | frozen through 4a → red |
| S61 (d) | `s61d_digest_in_definition_rule2_stays` (T30) | `pin_tag` ignores the digest → red |
| S61 (e), row 88 | `s61e_row88_one_site_group_two_jobs` (T31) | site groups per use → red (overlapping edits) |
| S61 (f), row 88 | `s61f_row88_override_unresolved_per_job` (T31) | site group though one group not dissolved → red |
| row 88 (`splice_end` Err) | `row88_splice_end_err_skips_only_that_site` (T31) | skip the whole group → red |
| row 81 | `row81_not_cases` (T30) | any not-case mapped to a case → red |
| S62, row 87 | `s62_flow_line_bump_repins` (T24b), `repin_replaces_recorded_comment` (T12b), `recorded_tag_latest_equals_untagged` (T15), `resolve_use_definition_tail_ignores_recorded` (T16), `s62_second_run_no_edits`, `s62_row87_bump_repins`, `s62_moved_verdicts`, `s62_update_not_offered`, `s62_single_line_bump_replaces_comment` (T32) | omit the comment / bump as moved → `s62_row87_bump_repins`; classify as floating → `s62_moved_verdicts` (quiet); append instead of replace → `s62_single_line_bump_replaces_comment`; `r.tag` instead of `effective_tag()` → T15 test; no `own_tail` filter → T16 guard |
| S66, row 86 | `s66_row86_verbose_notes`, `s66_anyway_names_get_no_note` (T33) | skip failed-composition names → red; notes at default → red |
| opt-in | `anyway_off_goldens` (T0b, at B3), `anyway_keys_false_equal_absent` (T24, against the goldens), SNAP0/DRIFT0/GOLD0 every task | `enabled` true for every name → red at the no-table state (B3 golden); unanchored `-match` with the `VERSION` table → red at the non-matching state |
| S-L1 (record-only, D424) | `sl1_reference_of_single_mapping_include_ref` (T23, documents today's output) | `alias_read` set for every include entry → red |
| service off (orchestrator notes) | `s56_variants` S35 half (T28) | off-use rule dropped from rule 2 → red |
| §G.2 F1–F6 × E1–E3 | T34–T39 | per cell, §G.2 |
| BUILDS / deleted symbols | T22 check, T42 BUILDS | re-add a `use pin_core::run::run` in a test → BUILDS red |

### §F Snippets

**F.1 Settings** (`crates/pin-core/src/policy/anyway.rs`, all of it real at T1a; T2 only swaps the error text; `Policy` part T1b):

```rust
/// The resolve-anyway cases (V §5.9), in the table's order A–E.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AnywayCase { DifferentArtifacts, OtherReaders, OutsideRun, FollowedDefinition, UnseenInclude }

impl AnywayCase {
    pub const ALL: [AnywayCase; 5] = [Self::DifferentArtifacts, Self::OtherReaders,
        Self::OutsideRun, Self::FollowedDefinition, Self::UnseenInclude];
    /// The JSON value and the key stem (`different-artifacts`, …).
    pub fn key(self) -> &'static str { /* match */ }
}

#[derive(Clone, Debug, Default)]
struct Anyway { all: bool, matching: Option<regex::Regex> } // `^(?:<re>)$`

#[derive(Clone, Debug, Default)]
pub struct AnywaySettings { cases: [Anyway; 5] }

impl AnywaySettings {
    /// `spec[i]` = `(<key>, <key>-match)` of `AnywayCase::ALL[i]`; `""` = no regex.
    pub fn new(spec: [(bool, &str); 5]) -> Result<Self, (AnywayCase, String)>;
    pub fn enabled(&self, case: AnywayCase, name: &str) -> bool {
        let a = &self.cases[case as usize];
        a.all || a.matching.as_ref().is_some_and(|re| re.is_match(name))
    }
    /// Some case can enable some name (step 4a is skipped otherwise).
    pub fn any(&self) -> bool { self.cases.iter().any(|a| a.all || a.matching.is_some()) }
}
// policy/decide.rs
impl Policy {
    pub fn with_anyway(mut self, a: AnywaySettings) -> Self { self.anyway = a; self }
    pub fn anyway(&self, case: AnywayCase, name: &str) -> bool { self.anyway.enabled(case, name) }
}
```

**F.2 Pass order** (`run/pass.rs` `plan()`, after T1c):

```rust
let (states, parsed) = decide::uses(p, ctx, &project, &env, i.sel, i.files).await;
let groups = decide::check(&project, &states, i.files);           // fills `cases` (T6)
let groups = dissolve::step4a(p, ctx, &project, &states, &parsed, groups, i.files).await; // 4a (async: literal decisions)
let notes = notes::notes(p, &project, &states, &groups, i.files); // VD68 (before resolve)
// resolve (step 5): site groups have a `rep` like any group; the decision is
// `groups[g].decision.as_ref().or(states[rep].decision.as_ref())` (C7)
let routed = route::edits(&project, &groups, plans, i.files);    // anyway → site_edit::route
let mut m = merge::merge(/* … */);
merge::guard(&mut m, i.files);
site_edit::guard(&mut m, &project, &groups);                      // step 7 (c)
// post::check, rows::assemble as today; PassOut { notes, .. }
```

**F.3 Cases and dissolving:**

```rust
// share.rs
pub fn check_cases<T>(s: &Scene<T>, r: &Reach, g: &Group) -> Vec<(Outcome, Option<AnywayCase>)>;
pub fn check<T>(s: &Scene<T>, r: &Reach, g: &Group) -> Vec<Outcome> {
    check_cases(s, r, g).into_iter().map(|(o, _)| o).collect()
}
// dissolve.rs
fn dissolvable<P: Plugin>(p: &P, ctx: &Ctx, project: &Project<P::Target>, gp: &GroupPlan,
                          parsed: &[Option<P::Parsed>], in_run: &dyn Fn(FileId) -> bool) -> bool {
    let Some(d) = gp.group.def else { return false };
    let name = &project.defs[d].name;
    project.exceeded.is_none()
        && !gp.cases.is_empty()
        && gp.cases.iter().all(|c| c.is_some_and(|c| ctx.policy.anyway(c, name)))
        && gp.group.uses.iter().any(|&u| in_run(project.uses[u].at.file))
        && gp.group.uses.iter().all(|&u| project.uses[u].value.is_ok()
            && parsed[u].as_ref().and_then(|x| p.pin_tag(x)).is_some())
}
```

**F.4 Site formation** (one pass, memoised by site key):

```text
at_site: BTreeMap<(FileId, usize), Vec<usize>>   // every use of the project, tick per use
for S in run-file sites of dissolved groups (project order):
  U = at_site[S]
  formed ⇔ ∀u∈U: Ok(u) ∧ ¬dropped(u) ∧ group_of(u) dissolved
           ∧ reach.defs_at(site group of S) = ∅
  formed  → GroupPlan { group: Group { site: S, def: None, class: Literal, uses: U, mark: None },
                        outcomes: share::check(scene_literal, reach, group), … }
            row = first outcome | leak_guard | None; rep = row.is_none().then(first of U)
  ¬formed → every dissolved group with a use at S keeps its step-4 row (dissolved = false)
```

`scene_literal` = the scene with every `u ∈ U` re-decided with `ctx.decide_at(…, Where::Literal, …).await` and `update` off; when formed with a rep, `decision = Some(literal decision of rep, update.enabled = false)` (C7), `tag = p.pin_tag(parsed[rep])` (C3).

**F.5 Plugin hooks** (`plugin.rs`, defaults):

```rust
/// The tag a resolve-anyway pin records (V §5.9): `Some` only for a use a
/// use-site digest can pin (an image without a digest); `latest` when untagged.
fn pin_tag(&self, _p: &Self::Parsed) -> Option<String> { None }
/// The variable names `text` reads, without `$`, in order, deduped (VD68).
fn names_in(&self, _text: &str) -> Vec<String> { Vec::new() }
```

**F.6 Site edits** (`run/pass/site_edit.rs`):

```rust
pub(crate) const NO_COMMENT: &str = "no safe place for comment";
pub(crate) fn route<T>(project: &Project<T>, gp: &GroupPlan, plan: &Plan,
                       files: &dyn ProjectFiles) -> Result<Vec<(FileId, Splice)>, Skip>;
// tag = gp.tag (C3); None → Err(internal)
// 1. plan Pinned, edits == [len..len "@sha256:<64 hex>"] else Err(internal)
// 2. u = first use of gp.group.uses; (f, pin) = u.splice_end(text, digest)? -> Err(Policy, e)
// 3. comment(&u.at, text, tag)? -> Some(c) => push; None => nothing
pub(crate) fn comment(site: &Site, text: &str, tag: &str) -> Result<Option<Splice>, Skip>;
fn tag_token(s: &str) -> bool; // [A-Za-z0-9_][A-Za-z0-9_.-]{0,127}
pub(crate) fn guard(m: &mut Merged, project: &Project<impl Sized>, groups: &[GroupPlan]);
```

The tag comes from `p.pin_tag(parsed[rep])`, computed by `step4a` (which has `p` and `parsed`) and carried as `GroupPlan.tag` (decided now, plan review Low; `route::edits` has neither `p` nor `parsed`).

**F.7 Notes** (`run/pass/notes.rs`):

```rust
pub(crate) fn read<P: Plugin>(p: &P, project: &Project<P::Target>, files: &dyn ProjectFiles,
                              u: usize, memo: &mut Memo) -> Vec<(String, Option<DefId>)>;
pub(crate) fn notes<P: Plugin>(p: &P, project: &Project<P::Target>, states: &[UseState],
                               groups: &[GroupPlan], files: &dyn ProjectFiles) -> Vec<VarNote>;
// toolkit stderr.rs
pub fn var_notes(report: &Report, diag: &Diagnostics) {
    for n in &report.var_notes {
        diag.note(Some(n.file.clone()), Some(n.line),
                  format!("${} not resolved ({})", escape(&n.name), n.reason));
    }
}
```

**F.8 Recorded tag** (`oci/decide.rs`):

```rust
pub async fn plan_image(ctx: &Ctx, r: &ImageRef, d: &Decision, composed: &str) -> Plan {
    plan_image_recorded(ctx, r, d, composed, None).await
}
pub async fn plan_image_recorded(ctx: &Ctx, r: &ImageRef, d: &Decision, composed: &str,
                                 recorded: Option<&str>) -> Plan;
// tag(r) = r.effective_tag()  ("latest" when untagged; plan review M2)
// r.digest Some ∧ recorded = Some(w) ∧ one tag token ∧ w ≠ tag(r)
//   → fresh digest of tag(r); edit = replace after the last '@'; Status::Pinned;
//     comment = Some(tag(r)); Notice::Plain; no moved reason (any moved-tags action)
// otherwise today's decide_image path; an accepted move sets comment = Some(tag(r))
// gitlab-ci resolve_use (T16): recorded.filter(|_| u.own_tail() && !composed.in_tail(tag range))
```

**F.9 Re-pin comment** (`run/pass/route.rs` `edits`, T12b; plan review H3):

```rust
let rep = g.rep.map(|i| &project.uses[i]);
let c = rep.and_then(|u| u.value.as_ref().ok());
let digest = c.is_some_and(|c| replaces_digest(&c.text(), &plan.edits)); // old text starts "sha256:"
let own = rep.is_some_and(|u| u.own_tail()) && rep.is_some_and(|u| u.at == g.group.site);
let recorded = c.is_some_and(|c| replaces_commit(&c.text(), &plan.edits)) || digest && own;
// comment(): version comment r at the site's line
//   recorded ∧ Some(r) ∧ text[r] == t → no comment splice (equal kept)
//   recorded ∧ Some(r)                 → Splice::replace(r, t)
//   otherwise                          → comment_insert (today)
```

**F.10 Line unit** (`run/pass/site_edit.rs`, end of `guard`, T14b; plan review M4):

```text
key(g) = (site.file, line of site.span.end)          for every routed site group g
for each key K with members M (routed order):
  if ∃ m∈M: m.splices = ∅ ∧ ∃ m'∈M: m'.splices ≠ ∅:
     why = row of the first m with splices = ∅
     ∀ m∈M: m.splices.clear(); m.plan = Plan::unresolved/skipped(why) as that m's class; m.row = why
```

### §G Test data

**G.1 Corpora** (V §6 S-rows; the T24 property iterates all of them): S55 (`SVC_VERSION: "2.4.1"`, `services: [registry.example.com/teama-docker-dev-local/api:$SVC_VERSION, registry.example.com/teama-docker-dev-local/worker:$SVC_VERSION]`), its block-sequence and `$A`/`$B` variants; S56 (`APP_VERSION: "1.2.0"`, `image: …/app:$APP_VERSION`, `script: docker push …/app:$APP_VERSION-$CI_COMMIT_TAG`) and S18/S19/S20/S35; S57 (S37 + downstream B); S58 (S12: `TAG` in a context file) and S25; S61 (a)–(f); S62 (S55's output, then `2.5.0`); S66 (`verbose-notes`: `image: $DEV_MODEL_VERSION_IMAGE` undefined; `APP_VERSION` with a script reader at l.30; `TAG` read by two artifacts; `reg/x:$CI_COMMIT_TAG`; `$REG/app:$T` with an include not read defining both; `GO_IMAGE` pinned); `ctl_anyway()`.

**G.2 Wrong-digest families checklist** (main's brief; D425; revised by plan review H4). Routes: **E1** site pin (`splice_end` insertion, first run), **E2** site comment (`  # <tag>`, first run, coalesced), **E3** recorded-tag re-pin (later run: `…:$TAG@sha256:<old>  # <old>` with a bumped definition). Each cell = one test function (both modes, every A–C key on) asserting (1) **the exact status and reason of the row at every reader line**, (2) the exact written bytes (`comments_added` for E2), (3) `assert_no_wrong_digest` with every reader listed. "Expect" is the safe outcome; the plant is the cell's red, placed **at the layer that decides** the cell, and "red via" names the assertion that turns red. Backstops: **Bd** = T9's D378 check on the site group (`site_failed`/`site_other`), **Bg** = `site_edit::guard` (T14), **Bp** = post-check (b), **Bm** = `merge::guard` overlap. "Backstops off" = the plant disables the named backstops in the same planted diff (K02b). The `--no-variables` halves of E1/E2 are guards (variables off is all-off, not a case); an E3 `--no-variables` half keeps the plant only if it turns red, else it is a guard (reason in the commit body). A plant that cannot turn its cell red even with the backstops off makes the cell a guard: the reason is recorded here and in the commit body, and T42 audits it.

| Family | Shapes | E1 (expect; plant → red via) | E2 (expect; plant → red via) | E3 (expect; plant → red via) |
|---|---|---|---|---|
| F1 aliases | (a) `.tpl: &img reg/app:$TAG` read as `image: *img` by job a (top `TAG`) and job b (`TAG: "2.0"`); (b) `variables: {FULL: *img}` + `script: docker pull $FULL`; (c) `<<: *base` of `{image: reg/app:$TAG}` into two jobs with different `TAG`; (d) H-1 own-scalar alias read (the anchored use read by `services: [*img]` in the same job, same `TAG`); E3 input (a′) `.tpl: &img reg/app:$TAG@sha256:<d1>  # 1.0`, job a `TAG: "1.0"`, job b `TAG: "2.0"` | (a),(c) nothing written, row `unresolved (resolves to different artifacts per job: …)` at the shared site; (b) nothing written (`FULL`'s definition at the site, T8 `defs_at`), rows as keys-off; (d) one pin, one `pinned` row, every reader composes the same digest. Plants: T9 skips `share::check` → (a),(c) red via wrong digest and rows (both uses compose to the planned text, so Bp passes); T8 `U(S)` = the dissolved group's own uses → (a) red via rows only (Bm turns the two site groups into `internal: overlapping edits`, no digest is written: the masked plant of the review) | `comments_added` = [] for (a)–(c); exactly one `  # <tag>` on (d)'s anchored line. Plants: T11 emits one comment per use instead of per site → (d) red via `comments_added`; T9 skips `share::check` → (a) red via `comments_added` | (a′) nothing written, rule-4 row across jobs (`share.rs` rule 4 on the literal group). Plant: rule 4 skipped for groups without a definition (`share.rs`) → red via wrong digest and rows |
| F2 `!reference` | (a) `.tpl: {image: reg/app:$TAG}` extended by job a, `script: [!reference [.tpl, image]]` in job b with another `TAG`; (b) `variables: {IMG: !reference [.tpl, image]}`; (c) `variables: !reference [.vars, variables]` reading the definition; E3 input (a) with `@sha256:<d>  # 1.0` and `TAG` bumped in job b | (a),(b) nothing written: PI `also_read` (D385, `pipeline/mod.rs` l.519–533) fails the `.tpl` use, so T8 forms no site; (c) definition bytes unchanged; rows as keys-off. Plant: `also_read` returns `value` unchanged → (a) red via wrong digest and rows (job b's script reader is not a use, so Bp and Bg pass). Dropped: "drop `site_other` from the site check" — unreachable, the use is never `Ok` (H4) | no comment on (a)/(b) lines. Plant: `also_read` off → (a) red via `comments_added`. Dropped: "comment written before the site check" — no site group forms | nothing written (the use fails by `also_read` again). Plant: `also_read` off → red via wrong digest and rows. Dropped: "E3 ignores `site_other`" — unreachable |
| F3 anchors on include entries | (a) S-M1: `include: [{project: g/p, ref: &r v1.0, file: a.yml}]` + `variables: {REF: *r}`; (b) final-review-2b H1: `<<: *e` of an anchored `$` include entry into a literal entry; (c) S-L1 `ref: !reference [include, ref]` (documented, D424); (d) `include: [{project: g/p, ref: $REF, file: a.yml}]` with `REF: v1.0` also read by a script (rule 2: case B for the include group); (e) a flow include `include: [{project: g/p, ref: <sha>, file: a.yml}]  # v1.0`; each beside an anyway-pinned image | include bytes and include rows equal to the keys-off run; images pinned as allowed. Plant: `pin_tag` `Some` for includes (T17) → (d) red via rows (the include group dissolves; its site group is refused by T11 or writes, either way its row differs from keys-off). (a)–(c),(e): guards (a literal include `ref` has no definition group, so nothing can dissolve; reason recorded) | no comment on an include line. Plant: as E1 → (d) red via rows; `comments_added` = [] is then a guard (T11 refuses a non-digest plan before any comment) | later run: (e) and a bumped image `TAG`: include bytes and rows unchanged. Plant: T24b `recorded_on_line` true for includes (the layer that decides whether an include's line comment is a recorded tag) → (e) red via rows |
| F4 forwarding to trigger include/project | (a) `trigger: {include: child.yml, forward: {yaml_variables: true}}`, child includes the same `tpl.yml` (`image: reg/app:$TAG`) and sets another `TAG`; (b) `trigger: {project: g/down}` with `variables: {APP: reg/app:$TAG}` (opaque occurrence); (c) S57 downstream push; E3 input (a) with `@sha256:<d>  # 1.0` in `tpl.yml` and `TAG` bumped in the child only | (a) nothing written: the child's use fails (VD19), so T8 refuses the site (`∀u∈U(S): Ok`); (b),(c) definition unchanged, downstream never written. Plant: T8 forms the site from the `Ok` uses only, **backstops off: Bd** (`site_failed`) → (a) red via wrong digest (the child composes its own `TAG`). Dropped: "drop `site_failed`" alone — T8 refuses first (H4) | no comment on the shared template line. Plant: as E1 → red via `comments_added` | nothing written: D378 `site_failed` on the literal group (`share.rs`: the site also feeds the child's failed use). Plant: `site_failed` off in `share::check` → red via wrong digest and rows (re-sited from "E3 ignores contexts") |
| F5 image-paths waivers | (a) `[image-paths]` marking `variables.IMG` (`IMG: reg/app:$TAG`) + `image: $IMG`; (b) fix-final S-H1: a waiver with forwarding occurrences (opaque, never waived); (c) security-review-2b H2: waiver in scope with a differing prefix; E3 inputs (a) after its first run (`image: $IMG@sha256:<d>  # <tag>`) and (a″) `IMG: reg/app:$TAG@sha256:<d>  # 1.0` (a hand-written definition tail) | (a) IMG definition unchanged, at most `image: $IMG@sha256:<d>  # <tag>`, exact rows including the per-file row `edit_sites` drops at IMG's definition (§D.1 item 5); (b),(c) nothing written. Plants: T8 `defs_at` check dropped → red via rows (Bg makes it `unresolved (internal: edit changes another reference)`); the same with **Bg off** → red via wrong digest | no comment on a definition line. Plant: T8 `defs_at` dropped, Bg off → red via `comments_added` | (a) bumped: definition unchanged, use re-pinned, one comment; (a″) moved verdict as keys-off (M2). Plant: T16's `own_tail` filter dropped → (a″) red via rows (the definition tail re-pins). Re-sited from "E3 re-pins through `Composed::splice`" (a re-pin is a replacement, which goes through `Composed::splice` legitimately) |
| F6 stopped scans | (a) `ScanCut` (a file past the scan limit); (b) `Budget` (low `[limits] project-units`); E3 inputs with an anyway pin in an exceeded project | nothing written by 4a, rows name the cause. Plant (the layer that decides): `pipeline/mod.rs` l.463 keeps the uses' values instead of `Err(over())`, **backstops off: T7's `exceeded.is_none()`** → red via rows. Dropped: "`step4a` runs when `exceeded`" — an exceeded model has no `Ok` use, so there is no group to dissolve (H4; unit `dissolve_never_when_exceeded` keeps T7's clause) | no comment. Plant: as E1 → red via `comments_added` | nothing written, rows name the cause. Plant: `pipeline/mod.rs` keeps the values (no `Err(over())`) → red via rows. Dropped: "resolve groups when `exceeded`" — no group exists (H4) |

Every new edit route added by a review fix joins this table with its six cells before the fix is accepted.

**G.3 Lane control** (`support::ctl_anyway()`, X1/X2 and S): `variables: {CTL_TAG: "1.0"}`, `ctl-a: {image: reg.example.com/ctl-a:$CTL_TAG}`, `ctl-b: {image: reg.example.com/ctl-b:$CTL_TAG}` → case A; in default mode with `ANYWAY_ALL` both pinned at their use sites with `  # 1.0` (`digest_of`). Planted once per lane: drop the table → every test of the lane red (count recorded).

### §H Type checking and testing strategy

No principles document and no `AGENTS.md` in the repository; the gate is the invariants above, row by row. Type checking: `cargo clippy -D warnings` per task; the T1a–T1c fields and trait defaults make every later lane compile against fixed types (C1–C7); `AnywayCase` is `Copy` and exhaustive inside pin-core, so a missed case is a compile error in `key()` and `check_cases`; making `step4a` `async` at T1c means T9 cannot call `decide_at` from a sync context (the compiler rejects a missing `.await`).

Layers:
- **Units (pin-core):** settings, case tagging, dissolving, site formation and checks, the site group's decision, site edits, comments, re-pin comment replacement, guard, line units, recorded tag, rows, notes — FakeModel, no network, hand-built `GroupPlan`s in Lane R (step 4a is a stub there). Cover every rule in isolation.
- **Pass level (pin-core):** `resolve_takes_group_decision` (T1c), `pass_site_group_pin_survives_post_check` (T24, after Join A: FakeModel through `pass::plan`).
- **Units (pin-gitlab-ci):** `pin_tag`, `names_in`, `resolve_use` with recorded tag (own tail only) — fake registry.
- **Binary (pin-toolkit):** acceptance S-rows, families (exact rows at every reader line), notes, settings, README — `run_pass_repo`/`run_group` against the fake registry, both modes. Cover what users see and the wrong-digest property.
- **Snapshots/drift:** unchanged by design (OPT0); they prove opt-in. T0b adds keys-off goldens taken at B3 code, frozen by GOLD0.
- **Property tests:** `anyway_keys_false_equal_absent` (three off-states, each equal to the B3 golden), `site_pin_never_inside_a_definition` (closed intervals), `check_is_projection_of_check_cases`, `assert_no_wrong_digest` over every family shape.
- **Nix:** NIX at T33, T42, T43, T44 (new fixture and snapshot files under `crates/`).
- **Live GitLab/registry:** not run (§J).

### §J Coverage gap

- The runner's expansion of `$TAG@sha256:…` (os.Expand ends a name at `@`) is stated by the spec, not executed: a human runs one GitLab job with `image: <reg>/app:$TAG@sha256:<d>` and `services: [<reg>/a:$T@sha256:<d>]` before the owner merges (T44 records the result).
- S-L1's GitLab side (`remove_include_keyword!` before `Tags::Resolver`) is read from the GitLab sources, not executed; the same human run may add a job with `ref: !reference [include, ref]` to see the config error (T44 records it if run).
- Real registries: digests come from the fake registry only.
- The group layer of `[pin.resolve-anyway]` (PT-C21 "repo false beats group true") waits for M-G.
- Timing/RSS on a loaded host are not reproducible (T40 measures on an idle host and records the host state).
- Cases D and E are inert (V1e-1).
- §G.2 cells marked guard (no plant turns them red) are proved only by their assertions; T42 lists them.

### §K Risks

- R1 A reader of a use-site scalar the model does not see (an alias form, a tag) gets a wrong digest → D415's "every use at the site" + `defs_at` + D378 on the site group; §G.2; T41/T45 re-derive shapes.
- R2 A comment insertion corrupts YAML (flow line, quoted `#`, CRLF) → conservative refusal on any `#` after the token; post-check re-parses; T41 probes CRLF and quoted `#`.
- R3 `-v` test churn in T25 hides a real change → `no_var_notes(actual) == old want` per changed test; list in the commit body.
- R4 The recorded-tag rule changes existing behaviour → restricted to the use's own tail with the tag outside it (D420, M2), T16 guards, SNAP0, GOLD0 (S62 input excluded by design).
- R5 Deleting the legacy oracle loses coverage → T21 converts parity first; T22 lists the deleted tests.
- R6 Cost: site formation O(uses) with one map (tick per use); the notes walk memoised per definition (tick per definition); regex size limit as `moved.rs` (`Regex::new` defaults); T40 times `ANYWAY_ALL` on a corpus whose groups dissolve.
- R7 Plants whose named test is not the one that goes red (acceptance-2b gaps 3–8) → commit bodies name the red test; plants sit at the deciding layer or with named backstops off (§G.2); T42 re-runs each plant with that filter only.
- R8 Review fixes add a route the families never saw (fix-final S-H1) → §G.2 last line; spot check per fix.
- R9 The site group's decision and the comment line unit are cross-step state (`GroupPlan.decision`, T14b's sweep) that later steps could ignore → C7, T24 `anyway_update_first_run_pins`, T14b units.
- R10 The T0b goldens embed paths or nondeterministic text → the scratch root is redacted; a golden that differs between two runs at T0b → stop and report before committing.

### §L Open for main (recommended defaults)

- L1 [decided: approved by main as recommended] No group config layer exists before M-G. Repository layer only now (`Layers::REPO`), README says "group layer with M-G"; PT-C21's group half moves to M-G (recorded in T44).
- L2 [decided: accepted] Cases D/E keys: parse, show and validate now, inert until V1e-1 (D410).
- L3 [decided: record-only, plan review M1] S-L1: T23 is test-only (documents today's output) and T44 records in §14.1 that GitLab's `remove_include_keyword!` runs before `Tags::Resolver`, so the SHA is never consumed (D424).
- L4 [decided: accepted] `run_project_parity.rs`: convert to `run_project` ↔ `run_project_in` parity over `$`-free corpora (T21).
- L5 [decided: accepted] `resolved_anyway` on skipped/unresolved site-group rows: only pinned/ok rows carry it and the suffix (D421).
- L6 [decided: narrowed, plan review M2] Scope of the recorded-tag rule for images: only when the tail leaf is the use's own scalar and the composed tag lies outside it (D420), compared with `effective_tag()`; a spec-mandated (S62) opt-in exception (Invariants, Acceptance).
- L7 [decided: accepted] X1 aliased include `ref` gets no row: accept and record (D426), no change in V1d-3.
- L8 [decided: accepted] Timing/RSS: if T40's idle-host measurement exceeds 5 s or the RSS margin drops below 2 %: record and raise to the owner; no code change in V1d-3.
- L9 [decided: accepted] If the owner squashes `v1d2b` into `main`, recreate `v1d3` from that commit (T0 re-records `B3`; T0b then runs on the new `B3`).
- L10 [decided: accepted] A3 notes for uses that are `off` by rule or `--no-variables`: note them (reason verbatim).
- L11 [decided: accepted] N1 (use-site group rows have no `variable`, D401): closed as V §8 as-built (no change), recorded in T44.
- L13 [decided: accepted with the review's caveat] A flow-line anyway pin records its tag in the line's comment: T24b's image-only hook `recorded_on_line` (includes and components unchanged); a line tag shared by tokens of different composed tags is refused (T13 `repin_comments_different_refused`, T24b variant).
- L12 [decided: accepted] The comment goes at the end of the line's content (after a flow `]`), per V §5.9's written forms; an existing comment there refuses unless it is exactly `# <tag>`.

### §M Suggested batches

| Batch | Tasks | Agent |
|---|---|---|
| 0 | T0, T0b, T1a, T1b, T1c | one implementer, serial (T0b before any production commit) |
| Fork A | K: T2–T5; C: T6–T10; R: T11, T12, T12b, T13, T14, T14b; T: T15–T17; N: T18–T20; L: T21–T23 | six implementers in parallel (C and R are the longest: 5 and 6 tasks, `high` importance) |
| Join A + serial | T24, T24b, T25, T26 (+ fixes) | one implementer; T26 a fresh reviewer |
| Fork B | S: T27–T32 (two legs); V: T33; X1: T34–T36; X2: T37–T39; D: T40 | five implementers (test-only) |
| Close | T41 (Opus) + fixes, T42, T43, T44, T45 (Opus) | serial |

## Plan review resolution

Review: `/home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-12-08-v1d3/plan-review.md` (verdict approve-with-fixes, at `c2f2279`). Main's decisions applied; task count 48 → 52 (+T0b, +T1c, +T12b, +T14b), production tasks 25 → 27 (T23 became test-only).

| Finding | Decision | Change |
|---|---|---|
| H1 Lane 0 does not let Lanes C and R go green alone | review's fix | T1a implements `AnywaySettings::{new, enabled, any}` for real (anchoring, its tests and plant moved from T2); old T1a's `Policy`/plugin/report part moved to a new T1b; old T1b became T1c; T2 keeps only the error reason (`regex_reason`), its RED and plant; Lane K keeps parsing, config and show (T3–T5). T14's pass-level guard moved to T24 (`pass_site_group_pin_survives_post_check`); Lane R keeps hand-built `GroupPlan`/`Merged` units (T14 `post_check_accepts_site_group_pin` is now hand-built). Every lane depends on T1c. |
| H2 the site group's decision never reaches step 5 | mechanism: `GroupPlan.decision` | T1c: `step4a` is `async`, `GroupPlan.decision: Option<Decision>`, `resolve` (`run/pass.rs`) takes it when `Some` (RED `resolve_takes_group_decision`); T9 (`dissolve.rs`) re-decides with `decide_at(…, Where::Literal, …).await`, stores the rep's literal decision with update off (RED `site_group_decision_update_off`); T24 binary `anyway_update_first_run_pins` (`--update` + the table, first run → pinned, not internal). Contract C7, D416, F.2, F.4. |
| H3 an E3 re-pin appends a second comment | new task | T12b (`route.rs` `comment`): a digest re-pin whose recorded tag was read at its own edit site replaces the version comment; equal → no comment splice. RED `repin_replaces_recorded_comment` (`# 2.4.1` → `# 2.5.0`, never both); binary `s62_single_line_bump_replaces_comment` (T32). D420, F.9, §D.1 item 2. |
| H4 plants that cannot turn their test red | re-sited | Lane X intro and §G.2 rewritten: every cell asserts exact rows at every reader line plus bytes; plants at the deciding layer (F2 → PI `also_read`; F4 E1 → T8's `Ok` rule with Bd off, E3 → `share.rs` `site_failed`; F6 → the exceeded `Err(over())` mapping with T7's clause off; F5 E3 → T16 `own_tail`; F3 → `pin_tag` / `recorded_on_line`); unobservable plants dropped with the reason; `--no-variables` halves of E1/E2 are guards; T24's plants are the unanchored `-match` with a non-matching `VERSION` table and `enabled → true` (red only against M5's goldens). |
| M1 S-L1 | record-only (main) | T23 test-only: documenting test of today's output citing `remove_include_keyword!` and `build_config`, plant on `alias_read`; the §14.1 note is written by T44 (SPEC0). D424, §D.1, §D.2, T43, L3. |
| M2 L6 too wide; `latest` | narrow | T16 filters on `Use::own_tail()` too (guard `resolve_use_definition_tail_ignores_recorded`); T15 compares with `effective_tag()` (`recorded_tag_latest_equals_untagged`); the rule is named a spec-mandated (S62) exception in the Invariants and Acceptance. D420, L6. |
| M3 closed interval | apply | T11 property and T14 guard use `[start, end]`; new unit `anyway_guard_refuses_append_at_plain_definition_end`. |
| M4 coalesced comment owner | apply | new T14b: site groups of one comment line drop as a unit (`site_edit::guard` sweep), REDs `line_unit_drops_comment_holder_with_partner`, `line_unit_drops_partner_with_holder`. D418, F.10. |
| M5 opt-in compares off-states only with each other | goldens at BASE | new T0b (before any production commit): §G.1 corpora as `const`s in `variables_anyway.rs` and `variables_anyway__off_*` insta goldens at B3 code; GOLD0 freezes them; SNAP0 allows only these new snapshots; T24's property compares each off-state with them. The "only changed existing expectations" lists now include T3's README and T4's schema; T23 changes none. |
| Low T40 tick plant | apply | plant = real quadratic work in `dissolve::sites`; new `anyway_dense_dissolving_within_budget` on a corpus whose groups dissolve. |
| Low T1b/F.6 carrier | apply | `GroupPlan.tag` (filled by `step4a`, C3); no `Routed.tag`. |
| Low T10 plant shape | apply | fixture whose use order differs from its site order. |
| Low T19 budget | apply | 200 uses over a 50-definition chain; the cycle stays as a termination test. |
| Low rows of a dissolved group | apply | §D.1 item 5 (`edit_sites` drops the per-file row at its definition site); asserted by F5's exact rows. |
| L1 | approved by main | PT-C21 group half → M-G (§E, §L). |
| L2, L4, L5, L7–L12 | accepted | marked decided in §L. |
| L3 | record-only | see M1. |
| L6 | narrowed | see M2. |
| L13 | accepted with caveat | T13 `repin_comments_different_refused`; T24b variant with different composed tags refused. |

New open questions: none. Risks the orchestrator should watch: T1c may measure over 50 lines (pre-authorised split T1c/T1d); some §G.2 plants (F1 skip-`share::check` passing Bp, F4 with Bd off, F6 with T7's clause off) are reasoned from the code, not yet run — a plant that stays green turns its cell into a recorded guard, not a silent pass.
