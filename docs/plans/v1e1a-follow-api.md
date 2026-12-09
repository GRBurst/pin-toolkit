# Plan: v1e1a-follow-api

<!-- task-router plan v1. Edit only checkboxes; change the plan with amend_plan. -->

Request: Plan V1e-1a, part 1 of V1e-1 (`docs/plans/v1e1-outline.md` §2, binding): following `project:` and `component:` includes over the GitLab Files API, opt-in (`api-includes`), and the leak guard's followed half. V spec `docs/superpowers/specs/2026-11-12-variable-resolution-design.md` §5.3, §5.4 steps 2b, 4b, 9, 10, §6.1, §6.8 rows 43–43c, 61–64, 68, 70, 71, 82, 91, 92, VD41–VD47, VD51, VD54–VD56, VD59, VD62, VD63, VD66, VD71, VD75, VD76; P spec `docs/superpowers/specs/2026-11-12-projects-policy-design.md` §9.6, §9.9–§9.11, §11.5, §11.6, PD56–PD58, PD64, PD69–PD71.

Main's brief (2026-12, spawn of the planner):
- Most security-sensitive milestone so far: first remote file read, first followed text that may leave the machine. A SECURITY REVIEW (Opus) runs after the remote-read and leak-guard code, before acceptance.
- Every new remote read is off by default; with no new key the output equals the base on every corpus (OPT0), except the spec-mandated texts of D442, which `base_view` (T0b) states as code (§L L1).
- Network only through fakes or wiremock; live tests behind `PIN_CI_LIVE` only. RED first for every task.
- Disk is tight: lanes use private `CARGO_TARGET_DIR`s and run targeted tests only; the orchestrator runs GATE at joins.

Branch and review status:
- Branch `v1e1` in `/home/pallon/projects/pin-ci-images/.worktrees/v1e1`, from `v1d3` at `BA = 367b0ab` (V1d-3 close-out; outline commit `ccfa76f` on top). V1d-3 is not merged into `main` yet: if the owner squashes it, `BA` becomes that `main` commit and `v1e1` is re-created from it (§L L6); T0 re-runs §A.3 there.
- Review files: `/home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-12-08-v1e1/` (not committed; named at T0: `plan-review.md`, `orchestrator-notes.md`, `rss-base.md`).
- Plan review: done by a fresh read-only subagent (`/home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-12-08-v1e1/plan-review.md`, approve-with-fixes: H1–H4, M1–M9, L1–L7); applied with main's decisions of 2026-12-08, see "Plan review resolution" (new decisions D501–D513: D441–D470 is full).

Invariants:
- Environment for every cargo command: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=<T>`. `<T>` is **private per worktree**: `/home/pallon/projects/pin-ci-images/.worktrees/.target-v1e1` (serial work) and `.worktrees/.target-v1e1-<lane>`; never shared. Nix: `export XDG_CACHE_HOME=/home/pallon/projects/pin-ci-images/.tmp/nixcache`.
- Base commit, named, never a `merge-base` (D343): `BA=367b0ab`. Gates run after `git add -N crates docs nix`.
- Two commands per task. `check:` is grep-only (prefix ≤ 100 columns that survives rustfmt). `verify:` is targeted and quoted in the commit body; GATE runs only at joins, at T27 and in the sweep (disk). Abbreviations:
  - V_CORE, V_HELM, V_TK, LEGS, BUILDS, DRIFT, GATE (`bash scripts/gate.sh`): verbatim as in `docs/plans/v1b-pipeline-merge.md` §Invariants. NIX = `bash scripts/nix-check.sh --fallback`.
  - TC `<f>` = `cargo test -p pin-core --all-features -- <f> && cargo clippy -p pin-core --all-targets --all-features -- -D warnings`.
  - TG `<f>` = `INSTA_UPDATE=no cargo test -p pin-gitlab-ci -- <f> && cargo clippy -p pin-gitlab-ci --all-targets -- -D warnings`.
  - TT `<f>` = `INSTA_UPDATE=no cargo test -p pin-toolkit -- <f> && cargo clippy -p pin-toolkit --all-targets -- -D warnings`.
  - SNAP0: `test -z "$(git diff --no-renames --name-only --diff-filter=MD "$BA" -- '*.snap')" && test -z "$(git diff --no-renames --name-only --diff-filter=A "$BA" -- '*.snap' | grep -v 'follow_base__')" && test -z "$(find crates -name '*.snap.new' -not -path '*/target/*')"`. No existing snapshot holds a changed text (planner grep at BA: `include … is not followed in this version` occurs in no `.snap`); acceptance tests assert literal rows with `assert_eq!`, never new snapshots (D470).
  - GOLD0 (every task after T0b): `G=$(git log --format=%H -1 --grep='^V1e1a.T29a:') && test -n "$G" && git diff --quiet "$G" -- 'crates/pin-toolkit/tests/snapshots/follow_base__*' crates/pin-toolkit/tests/follow_base.rs`. T0b's goldens and its `base_view` never change after T0b. Note (T29k): the reference moved from T0b to T29a (4b008610), which changed `follow_base.rs` on purpose (D544: S40 count, header underflow); the goldens are T0b's. If T15 finds a D442 form T0b's `base_view` missed, stop and report (main decides; the change goes to the SECURITY REVIEW, §K R1).
  - DRIFT1: `test -z "$(git diff "$BA" -- crates/pin-toolkit/tests/drift.rs | grep '^-[^-]')"` (drift tests may only gain rows).
  - CARGO0: `git diff --quiet "$BA" -- Cargo.lock '*Cargo.toml'` (reqwest, wiremock, insta exist; percent-encoding is a local helper, D451).
  - SPEC0: `git diff --quiet "$BA" -- docs/superpowers` (until T45).
  - OPT0 = `SNAP0 && DRIFT1 && CARGO0` (and GOLD0 after T0b); every task's `verify:` ends with it.
- One commit per task: `git -c commit.gpgsign=false commit`, message `V1e1a.Tn: <summary>`.
- Lanes: Lane 0 runs serially first. A **Fork** opens lane worktrees `.worktrees/v1e1-<lane>` (branches of the same names) from `v1e1`; each lane owns its files exclusively (§B.3), runs targeted tests only and ends with `TC ''`, `TG ''` or `TT ''` of its own crate(s) (not GATE). A **Join** merges the lanes in the listed order; the orchestrator runs GATE, DRIFT, NIX and removes the lane worktrees, branches and target directories. ≤ 8 tasks per lane, ≤ 6 tasks per implementer (150-request cap; lanes K, F, P and G have two legs).
- RED first: every task writes its tests first and sees them fail against a `todo!()`-free stub (a stub returns a wrong but typed value). Guard tests (green at RED) are named `guard`. Commit body: `red seen: <test>: <failure>` and, per planted violation, `planted: <what> -> <test> red seen` naming the test that actually went red.
- Existing tests are preserved. Permitted changes, and only these: T15 replaces the literal `include <label> is not followed in this version` by the row-82 text for `project:`/`component:` labels in `crates/pin-gitlab-ci/src/pipeline/include.rs` (test ~l.620), `crates/pin-gitlab-ci/tests/pipeline.rs` (~l.549, the component line; ~l.541 `template:` stays), `crates/pin-gitlab-ci/tests/pass_flow.rs` (~l.764, F1), `crates/pin-toolkit/tests/verbosity.rs` (~l.997), `crates/pin-toolkit/tests/variables_anyway_families.rs` (~l.360) and any `variables_groups.rs` line T0 finds; T1a adds `external: None` to `ProjectFile` literals (construction only); T2–T4, T6 add `config show` lines, README key-table rows, `repo.schema.json` entries and drift rows for the three new keys. Any other change to an existing expectation: stop and report.
- Network: tests talk only to wiremock or in-process fakes; every base URL points at a stub. Live tests run only with `PIN_CI_LIVE=1` (T42).
- Tests write only under `$CARGO_MANIFEST_DIR/.tmp/`; nothing writes to `/tmp`.
- Layering: pin-core gains generic vocabulary only (`External`, `Want`, `Admitted`, the follow phase, the guard); GitLab words (`project:`, `component:`, template paths, VD46, VD55) stay in pin-gitlab-ci; pin-toolkit turns settings into `ProjectEnv`/`Policy` and prints diagnostics.
- Build-up allowance (D337): `#[cfg_attr(not(test), allow(dead_code))] // build-up: V1e1a.Tn`; T43 checks none is left.
- Size: ≤ 50 production lines per task after rustfmt (tests not counted); over 50 → split with a letter suffix before the commit.
- Hostile input: followed files are untrusted. Runtime bounds are checked in release code (`if`, never `debug_assert`; D506): requests ≤ 150 per pass, `externals` parses ≤ 1 + 150 (each followed file once), rounds ≤ 151, distinct `follow` warnings ≤ 50 per pass plus one summary (D505); bodies are capped (1 MiB) before parse; node budget 100 000 (VD54). The test-only step budgets (`run/pass.rs` `mod steps`, pin-gitlab-ci `value::steps`) tick once per want and per nested include, so tests prove the walks linear.
- Security invariants (each has a test and a plant, §G.2): **S1** a Files API request exists only for an `Admitted` value (type-checked; `admit`, `gitlab_file`, `file_raw` crate-private; D443, D507); **S2** no request when the switch is off, the host is unknown or not allowed, the path is invalid or outside `remote-read-paths`; **S3** no redirect is followed and a 3xx makes exactly one request (PD71); **S4** the request path is built from the parsed `ProjectPath` that was matched, and its host from the `host_key` form that was tested (VD75, D512); **S5** a request carrying followed text goes only to a trusted host or under `send-followed-text` (VG6), on every lookup path (S12); **S6** an address written in a followed file is requested only from that file's host (VD59); **S7** followed text appears in no output of a group that was not looked up, through any printer (VD62, D502); **S8** followed files are never written; **S9** a token goes only to the host it is bound to (D31): a bound token only to its host, `CI_JOB_TOKEN` never to a host other than the CI server, `GITLAB_TOKEN` never to a non-primary host of the resolve set; **S10** the phase is bounded and deterministic: ≤ 150 requests, each followed file parsed once, ≤ 50 distinct `follow` warnings plus one summary, results independent of completion order (VD43, VD45, D504–D506); **S11** followed labels and text are escaped wherever printed (`term::escape`; D126, D221), labels of nested includes written in followed files included; **S12** every request call site of the pass (§A.2: the group lookup, `stale.rs::context_rows`, `stale.rs::failed`) is guarded (D501).
- Fix diffs: every review fix task is followed by a spot check of its diff by a fresh read-only subagent before the next task.

## V1e-1a: follow over the GitLab API with the leak guard (≈ 1 450 production lines, ≈ 4 300 test lines; 58 tasks, 37 with production code; the plan review added 7) (branch: v1e1; depends: v1d3 at BA)

Acceptance:
- S22, S23, S24, S28 (and its variant), S29, S30, S34, S39, S40, S43 (API variant), S44, S46 (guard half, D511), S52, S63, S68, S69 (a)–(c), S70 (a)–(f); rows 43, 43b, 43c, 45b (the skip; case D's pin is V1e-1c's, D503), 61, 62, 63, 64, 68, 70, 71, 82, 91 (include forms), 92; PT-C22 (its `api-includes` switch; the `api-sources` switch is V1e-1b's, D511), PT-C25 (its reads), PT-C34 (k), (l) for `api-includes` — each by the check named in §E. S42's default variant is V1e-2's (D511).
- Every §E planted violation seen red (box ticked in T43's log).
- Opt-in: SNAP0, DRIFT1, CARGO0 and GOLD0 hold at every commit; `follow_base_goldens` (T0b) and `default_run_no_files_api_request` (T28) hold on every corpus.
- Security invariants S1–S12 each covered by a red-seen plant; SECURITY REVIEW verdict approve (or approve-with-fixes, all fixed).
- GATE, NIX, DRIFT, LEGS, BUILDS green at T43; no build-up marker left.

### Lane 0 — base and scaffold (serial)

- [x] V1e1a.T0: Base and inventory (no code). Record `BA = 367b0ab` and the review directory (the header's `Review files:` line); run §A.3's grep list at `BA`, correct §A.2's line numbers in place and end §A.2 with a line reading `A.2 verified at BA`; confirm §A.2's request call sites and §A.4's `in_run` consumers line by line (a call site or consumer not listed: stop and report); record `summary_block`'s header and per-class forms, every JSON field carrying a warning count, and whether a warning changes the exit code (it must not, D442; if it does: stop and report); list §G.1's corpora (every fixture directory with an `include:`); measure the RSS baseline (carry-over; review M6): `cargo test -p pin-gitlab-ci --release --test budget_memory -- --include-ignored --nocapture pass_peak_memory_dense_services_file` → the heap peak and VmHWM it prints into `<review dir>/rss-base.md`. If a §A.2 piece is missing, stop and report. Size 0.
  files: docs/plans/v1e1a-follow-api.md · verify: §A.3 grep list, every line found · check: `grep -q '^- Review files: .*2026-12-08-v1e1' docs/plans/v1e1a-follow-api.md && grep -q '^A.2 verified at BA' docs/plans/v1e1a-follow-api.md` · depends: —
- [x] V1e1a.T0b: Keys-off goldens at BASE (test-only, at BA code). New `crates/pin-toolkit/tests/follow_base.rs` (`mod support;`): §G.1's corpora × mode (default, `--no-variables`) × format (human `-v`, `--json`) and `config show`, `--help`: exit code, stdout, stderr and the stub request log (method + path, sorted) → `insta::assert_snapshot!("follow_base__<corpus>_<mode>_<format>", base_view(out))`. `base_view` is D442 as code (§F.9), structural (review H4): human lines plus the summary counts they feed, JSON `warnings[]` entries and count fields as values; at BA it changes nothing. RED: `base_view_maps_d442_forms`, `base_view_removes_only_listed` (synthetic post-change outputs; red against an identity stub); guard `base_view_identity_at_base`. Planted: map a `template:` row-82 line → `base_view_maps_d442_forms` red. Size 0.
  files: crates/pin-toolkit/tests/follow_base.rs, crates/pin-toolkit/tests/snapshots/follow_base__*.snap · verify: TT follow_base && OPT0 && `git diff --quiet "$BA" -- crates/*/src` · check: `grep -q 'fn base_view_removes_only_listed' crates/pin-toolkit/tests/follow_base.rs && ls crates/pin-toolkit/tests/snapshots/ | grep -q '^follow_base__'` · depends: T0
- [x] V1e1a.T1a: Vocabulary (D445, D446, D456; §F.1, §F.6, §F.8). New `crates/pin-core/src/follow.rs` (`pub mod follow;` in lib.rs): `External`, `Refusal`, `Want` (with `pos`, D504), `Scope` (D506), `Admitted` (private fields, getters), `NotRead`, the §F.6 text constants (named as §F.6), `pub(crate) fn admit` stub returning `Err(NotRead::Note("internal: not admitted".into()))`. `origin.rs`: `FileId::EXTERNAL_BASE = 1 << 31`, `FileId::is_external()`. `files.rs`: `ProjectFile.external: Option<External>` (every literal gains `external: None`: files.rs, test_support.rs, pin-toolkit `project_files.rs`, test literals), `ProjectFiles::external(&self, &External) -> Option<&ProjectFile>` default `None`. `plugin.rs`: `Plugin::externals(files, env, scope: Scope<'_>)` (default `vec![]`; D506), `Plugin::external_ok` (default `Ok(())`); `ProjectEnv` gains `follow`, `api_includes`, `remote_reads: RemoteReads` with a manual `Default` (`follow: true`, the rest off/empty; D456). RED (`follow.rs` tests): `external_ord_is_by_host_project_ref_file`, `file_id_external_range` (`FileId(5)` not external, `FileId(EXTERNAL_BASE + 3)` external), `project_env_default_follows`. Stub: derived `Default` (`follow: false`). Size ≈ 45.
  files: crates/pin-core/src/{follow.rs,lib.rs,origin.rs,files.rs,plugin.rs,test_support.rs}, crates/pin-core/src/policy/project_path.rs (`Default` for `RemoteReads` only), crates/pin-toolkit/src/project_files.rs (literal only), test literals · verify: TC follow:: && TC file_id_external && TT project_files && OPT0 · check: `grep -q 'pub enum External' crates/pin-core/src/follow.rs && grep -q 'fn externals' crates/pin-core/src/plugin.rs && grep -q 'pub external: Option<External>' crates/pin-core/src/files.rs` · depends: T0b
- [x] V1e1a.T1b: Ctx handles (D447, D448; §F.4). New `crates/pin-core/src/run/remote.rs` (`mod remote;` in run.rs): `impl Ctx { pub(crate) async fn gitlab_file(&self, a: &Admitted) -> Result<Arc<str>, NotRead> }` stub `Err(NotRead::Unreadable("internal: not built".into()))`. `Ctx` fields + accessors in run.rs: `diag: Option<Arc<Diagnostics>>` with `with_diagnostics`, `warn_follow_once(label, text)` (dedup set `Mutex<BTreeSet<(String, String)>>`), `followed_sent: Mutex<BTreeSet<String>>` with `record_followed_sent`/`followed_sent`, the file memo slot (§F.4). `Policy` (`policy/decide.rs`) gains `send_followed_text: bool`, `with_send_followed_text`; `Ctx::send_followed_text()`. RED (`run.rs` tests): `warn_follow_once_dedups` (two identical calls → one diagnostic of class `follow`), `followed_sent_sorted`, guard `policy_send_followed_text_default_off`. Stub: `warn_follow_once` records nothing. Size ≈ 45.
  files: crates/pin-core/src/run.rs, crates/pin-core/src/run/remote.rs, crates/pin-core/src/policy/decide.rs · verify: TC warn_follow_once && TC followed_sent && OPT0 · check: `grep -q 'pub(crate) async fn gitlab_file' crates/pin-core/src/run/remote.rs && grep -q 'fn warn_follow_once' crates/pin-core/src/run.rs` · depends: T1a
- [x] V1e1a.T1c: Pass and plugin wiring (D450, D458; §F.2, §F.5). `files.rs`: `Followed<'a>` overlay (base + `BTreeMap<External, ProjectFile>`; stub holds nothing; `ProjectFiles` impl delegates). `run/pass.rs`: `mod follow; mod guard;` (new files): `follow::phase(p, ctx, env, files, sem)` stub returns `Followed::new(files)`; `guard::check(p, ctx, project, states, parsed, groups, files)` stub returns `groups` unchanged; `plan()` runs `follow::phase` first and builds everything later over the `Followed` files, and calls `guard::check` after `dissolve::step4a` (§F.2). pin-gitlab-ci: new `crates/pin-gitlab-ci/src/pipeline/external.rs` (`pub(crate) fn wants(..) -> Vec<Want>` stub `vec![]`); `GitLabCi::externals` (with `Scope`) and `GitLabCi::external_ok` (stub `Ok(())`) delegate. RED (`run/pass.rs` tests): `pass_model_sees_followed_files` (fake plugin whose `externals` yields one want and a phase double that inserts one file → the fake model counts it). Planted: phase called after `p.project` → `pass_model_sees_followed_files` red. Guard: `pass_unchanged_without_wants`. Size ≈ 40.
  files: crates/pin-core/src/files.rs, crates/pin-core/src/run/pass.rs, crates/pin-core/src/run/pass/{follow.rs,guard.rs}, crates/pin-gitlab-ci/src/{lib.rs,pipeline/mod.rs,pipeline/external.rs} · verify: GATE && OPT0 · check: `grep -q 'mod follow;' crates/pin-core/src/run/pass.rs && grep -q 'guard::check' crates/pin-core/src/run/pass.rs && grep -q 'fn externals' crates/pin-gitlab-ci/src/lib.rs` · depends: T1b

- [x] V1e1a.T11: `Followed` overlay (D446, D468, D508; moved into Lane 0 by review M2, so lanes P and G test over real followed files). Real `Followed`: `insert(e, label, Result<Arc<str>, String>) -> FileId` (an existing key returns its id; new ids `EXTERNAL_BASE + n` in insertion order; `rel` = `display` = label; `in_run = false`; `external = Some(e)`), `external(e)`, `file(id)` for external ids, `count()`, `followed_ids()` (insertion order; trait method `ProjectFiles::followed_ids` with default `vec![]`); run files, `get`, `glob` and `first_read` = the base's. RED (`files.rs` tests): `followed_contract` (`test_support::files_contract` over a `Followed`), `followed_ids_disjoint_from_reads`, `followed_files_not_run_files`, `followed_first_read_is_base`, `followed_ids_in_insertion_order`. Stub: T1c's. Size ≈ 45.
  files: crates/pin-core/src/files.rs · verify: TC followed_ && GATE && OPT0 · check: `grep -q 'fn followed_contract' crates/pin-core/src/files.rs && grep -q 'fn followed_ids' crates/pin-core/src/files.rs` · depends: T1c

**Main (Lane 0 finding b):** `entry_uses_not_gated` (pin-gitlab-ci `src/pipeline/mod.rs` ~l.1422, asserts "is not followed in this version") joins T15's §Invariants list; Lane P may edit that one test line in `pipeline/mod.rs` (no other change to that file).

**Fork A** (orchestrator): open lanes K, F, P, G from `v1e1` after T11. Join A order: K, F, P, G.

### Lane K — settings and toolkit (`.worktrees/v1e1-k`; ∥ F, P, G; T2–T7c; legs K1 T2–T5, K2 T6–T7c)

- [x] V1e1a.T2: `follow` (D455, D456, D457; P §9.6). Registry row `plugins.<id>.follow` (class `L`, layers group + repo; global → config error naming key and layer), env `PIN_TOOLKIT_FOLLOW` (boolean), CLI `--follow`/`--no-follow` (pair, last wins, PD64), default `true`; per-plugin `Effective` `follow`; `config show` `plugins.gitlab-ci.follow = true  # default`. RED (`config/mod.rs` tests): `follow_layers_fold` (repo `false`, env `true` → `true`; `--no-follow` last wins), `follow_global_is_error`, `follow_show_default`. Stub: `follow` always `true`. Size ≈ 40.
  files: crates/pin-core/src/keys.rs (name), crates/pin-toolkit/src/config/{mod.rs,repo.rs,env.rs,schema.rs}, crates/pin-toolkit/src/{cli.rs,show.rs} · verify: TT follow_ && OPT0 · check: `grep -q 'plugins.<id>.follow' crates/pin-core/src/keys.rs` · depends: T11
- [x] V1e1a.T3: `api-includes` and its gate rows (D454, D455; P §9.9, §9.10; M-R carry-over). Key `[plugins.gitlab-ci] api-includes` (every file layer), env `PIN_TOOLKIT_API_INCLUDES`, CLI `--api-includes`/`--no-api-includes`, default `false`; `REMOTE_READ_SWITCHES` row (`name: API_INCLUDES`, prompt §F.6), `SWITCH_FIELDS` row (`get`, `off`, `hosts` = resolve set ∩ §9.11 allowed hosts); `config show` line. RED (`gate.rs`, `config/mod.rs` tests): `api_includes_layers_fold`, guard `switch_tables_agree` (existing, now 2 rows), `repo_only_api_includes_gated` (repo `true`, mode `deny` → effective `false` + trust warning), `api_includes_hosts_are_resolve_set_and_allowed`. Stub: `hosts` returns the resolve set. Planted: resolve-set host treated allowed → `api_includes_hosts_are_resolve_set_and_allowed` red. Size ≈ 45.
  files: crates/pin-core/src/{keys.rs,policy/remote_gate.rs}, crates/pin-toolkit/src/config/{mod.rs,global.rs,repo.rs,env.rs,schema.rs}, crates/pin-toolkit/src/{cli.rs,gate.rs,show.rs} · verify: TT api_includes && TT switch_tables && TC remote_gate && OPT0 · check: `grep -q 'API_INCLUDES' crates/pin-core/src/policy/remote_gate.rs && grep -q 'api_includes' crates/pin-toolkit/src/gate.rs` · depends: T2
- [x] V1e1a.T4: `send-followed-text` (D448, D455; P §11.5, §11.6). Global key (group/repo → config error), env `PIN_TOOLKIT_SEND_FOLLOWED_TEXT`, CLI `--send-followed-text`/`--no-send-followed-text`, default `false`, class `L`; folded into `Policy::with_send_followed_text`; `config show` line. RED: `send_followed_text_global_only`, `send_followed_text_reaches_policy`. Stub: not passed to `Policy`. Size ≈ 35.
  files: crates/pin-core/src/keys.rs, crates/pin-toolkit/src/config/{mod.rs,global.rs,repo.rs,env.rs,schema.rs}, crates/pin-toolkit/src/{cli.rs,show.rs,projects.rs} · verify: TT send_followed_text && OPT0 · check: `grep -q 'SEND_FOLLOWED_TEXT' crates/pin-core/src/keys.rs` · depends: T3
- [x] V1e1a.T5: `ProjectEnv` from settings (D456; V §5.3, VD71). `project_env::build` fills `follow` (the plugin's effective), `api_includes` (the value **after** the gate: a repository `true` not applied arrives `false`), `remote_reads` (`config::remote_reads(eff, primary)`). RED (`project_env.rs` tests): `project_env_carries_follow_and_switch`, `project_env_switch_after_gate`, `project_env_remote_reads_from_hosts`. Stub: `..Default::default()`. Size ≈ 25.
  files: crates/pin-toolkit/src/{project_env.rs,projects.rs} · verify: TT project_env && OPT0 · check: `grep -q 'api_includes:' crates/pin-toolkit/src/project_env.rs` · depends: T4
- [x] V1e1a.T6: Nix, schema, README key rows, drift (D454; M-R carry-over). `nix/hm-module.nix` `remoteReadSwitches = [ "own-path-api" "api-includes" ]` and typed options for the three keys as the module does for `own-path-api`; `repo.schema.json` entries; README key-table rows (`tests/readme_keys.rs`); drift rows (additions only, DRIFT1). RED: the drift/readme/schema tests that fail after T2–T4 (named in the commit). Size ≈ 20 (Nix, JSON).
  files: nix/hm-module.nix, the repo schema file T0 names, README.md (key table only), crates/pin-toolkit/tests/drift.rs (additions) · verify: TT drift && TT readme_keys && NIX && OPT0 · check: `grep -q '"api-includes"' nix/hm-module.nix` · depends: T5
- [x] V1e1a.T7: Diagnostics handle and the L5 warning (D447, D448; V §5.4 step 10; P §11.5). The toolkit passes its one `Diagnostics` to `Ctx::with_diagnostics` (D216 fulfilled); at end of run, with `send-followed-text` on, one `trust` warning (§F.6): hosts recorded → `send-followed-text is on: text from followed files was sent to <h1>, <h2>` (sorted); none → `send-followed-text is on: text from followed files may be sent to registries that are not trusted (none was sent in this run)`. RED (pin-toolkit run-driver tests): `l5_warning_names_sent_hosts`, `l5_warning_when_nothing_sent`, guard `no_l5_warning_when_off`. Planted: warn only when sent → `l5_warning_when_nothing_sent` red. Size ≈ 30.
  files: the run driver and stderr modules T0 names in crates/pin-toolkit/src · verify: TT l5_warning && OPT0 · check: `grep -rq 'L5_NONE_SENT' crates/pin-toolkit/src` · depends: T6
- [x] V1e1a.T7b: M-R residual N1 (D469; main spec §14.1 M-R residuals). D274's placeholder identity no longer skips deny entries: root-only and other deny entries apply against the raw canonical root when the origin has no `ProjectPath` identity. RED (`policy/remote_gate.rs` tests): `deny_root_entry_applies_without_identity`, `deny_other_entry_applies_without_identity`. Stub: BA behaviour. Size ≈ 20.
  files: crates/pin-core/src/policy/remote_gate.rs · verify: TC remote_gate && TT '' && OPT0 · check: `grep -q 'fn deny_root_entry_applies_without_identity' crates/pin-core/src/policy/remote_gate.rs` · depends: T7
- [x] V1e1a.T7c: M-R residual N4 (main spec §14.1 M-R residuals; moved here from T38 by review L4, because a red property needs production code). Property `derive_ask_implies_gated_host`: ∀ settings over T3's switch table whose gate derives `Ask` for `own-path-api` or `api-includes`, that switch's `hosts` is non-empty (a `None` host key counts as gated). RED (`gate.rs` tests, settings generated over the table): `derive_ask_implies_gated_host`; if it is green at BA it is a guard and the commit says so. GREEN: the minimum fix in `gate.rs` (a `None` key gates). Planted: a `None` host key not gated → `derive_ask_implies_gated_host` red. Last K task: `TT follow_base` (review L6). Size ≈ 15.
  files: crates/pin-toolkit/src/gate.rs · verify: TT derive_ask && TT '' && TT follow_base && OPT0 · check: `grep -q 'fn derive_ask_implies_gated_host' crates/pin-toolkit/src/gate.rs` · depends: T7b

### Lane F — the read path (`.worktrees/v1e1-f`; ∥ K, P, G; T8–T10, T12–T13b; legs F1 T8–T10, F2 T12–T13b; T11 runs in Lane 0, review M2)

- [x] V1e1a.T8: Admission (D443, D444, D445, D507, D512; VD71, VD75, PD69, PD70; §F.3). `pub(crate) fn follow::admit(env, e) -> Result<Admitted, NotRead>` in §F.3's order. RED (`follow.rs` tests): `admit_not_followed_whatever_switch`, `admit_switch_first` (switch off + host not allowed → switch reason), `admit_refused_after_switch`, `admit_unknown_host`, `admit_host_not_allowed`, `admit_invalid_paths` (`acme/../evil/x`, `acme/./x`, `acme//x`, `acme/%2Fevil`, `acme/%2E%2E/evil/x`), `admit_prefix_segment_bounded` (`acme` vs `acme-evil/x`; `ACME/` case-insensitive), `admit_carries_parsed_path`, `admit_host_key_form` (`GitLab.Example.com:443` against primary `gitlab.example.com` → admitted, `host()` = `gitlab.example.com`; D512); doctests on `Admitted` (review M5): `compile_fail` `admitted_has_no_public_constructor` and `admit_is_crate_private`, each with a positive twin that compiles the same snippet minus the forbidden expression (`admitted_type_is_public`: a fn taking `&pin_core::follow::Admitted` calls `file()`), so neither compile_fail passes on an unrelated error. Planted: host test before the switch → `admit_switch_first` red; match the raw string, send a normalised one → `admit_carries_parsed_path` red; keep the raw host → `admit_host_key_form` red. Size ≈ 50.
  files: crates/pin-core/src/follow.rs · verify: TC admit_ && `cargo test -p pin-core --all-features --doc follow` && OPT0 · check: `grep -q 'pub(crate) fn admit' crates/pin-core/src/follow.rs && grep -q 'fn admit_host_key_form' crates/pin-core/src/follow.rs` · depends: T11
- [x] V1e1a.T9: Files API request (D451, D452; PD71; §F.4). New `crates/pin-core/src/gitlab/files_api.rs` (`mod files_api;` in gitlab.rs): crate-private (D507) `GitLabClient::file_raw(&self, p: &ProjectPath, file: &str, git_ref: Option<&str>) -> FileRead`: `GET {base}/projects/{p.encoded()}/repository/files/{pct(file)}/raw?ref={pct(ref)|HEAD}` with this client's token; `is_redirection` → `Moved`; non-2xx → `Status(code)`; body > 1 MiB → `TooLarge`; not UTF-8 → `NotUtf8`; transport → `Failed(transport_error)`. `pct`: RFC 3986 unreserved kept, every other byte `%XX`. RED (wiremock): `file_raw_path_and_ref_encoded` (`templates/a b.yml`, ref `v1/x`), `file_raw_ref_head_when_none`, `file_raw_301_one_request` (same-origin `Location: /api/v4/projects/123/…`; log length 1, with the `remote_read` client), `file_raw_too_large`, `file_raw_not_utf8`. Planted: a D71 client → `file_raw_301_one_request` red. Size ≈ 45.
  files: crates/pin-core/src/gitlab.rs (`mod files_api;` only), crates/pin-core/src/gitlab/files_api.rs · verify: TC file_raw && OPT0 · check: `grep -q 'pub(crate) async fn file_raw' crates/pin-core/src/gitlab/files_api.rs` · depends: T8
- [x] V1e1a.T10: `Ctx::gitlab_file` (D453, D462; D31, D37, D45; §F.4). One `remote_read` client per host from `env.gitlab.auth_for(host)` (token only for its bound host; anonymous otherwise); memo per `(host, project, ref-as-sent, file)` (one request per run); outcome → `Ok(text)`; `Moved` → `Note(MOVED)`; `Status(c)` → `Unreadable("HTTP <c>")` plus, for 401/403/404 from a host with no bound credential, the D45 hint and, with `CI_JOB_TOKEN`, the job-token hint (§F.6); `TooLarge` → `Unreadable("too large")`; `NotUtf8`, `Failed(m)` → `Unreadable(..)`. RED (wiremock, `run/remote.rs` tests): `gitlab_file_memo_one_request`, `gitlab_file_anonymous_without_binding` (no `PRIVATE-TOKEN`), `gitlab_file_token_only_for_bound_host` (S9), `gitlab_file_hint_unbound_404`, `gitlab_file_job_token_hint`, `gitlab_file_moved_is_note`, `gitlab_file_job_token_only_ci_host`, `gitlab_file_gitlab_token_only_primary` (S9 variants, review L5), `gitlab_file_memo_key_is_host_key` (D512). Planted: the primary's token to every host → `gitlab_file_token_only_for_bound_host` red; `CI_JOB_TOKEN` to every host → `gitlab_file_job_token_only_ci_host` red. Size ≈ 50 (tests not counted).
  files: crates/pin-core/src/run/remote.rs · verify: TC gitlab_file && OPT0 · check: `grep -q 'HINT_BIND' crates/pin-core/src/run/remote.rs` · depends: T9
- [x] V1e1a.T12: The follow phase (D447, D457–D462, D467; V §5.4 step 2b, VD43, VD45; §F.5). `follow::phase` per §F.5 without the limit and bounds (T12b): `Scope::Run`, then `Scope::Followed(fresh)`; staged alternatives; admission; records; warnings. RED (`run/pass/follow.rs` tests; fake plugin from `fake.rs` with `wants`, and a stub file source behind `Ctx`): `phase_follow_off_asks_nothing`, `phase_rounds_until_no_new_want`, `phase_followed_scope_only_fresh_ids`, `phase_second_alternative_on_404`, `phase_no_fallback_on_403`, `phase_warns_once_per_label_message`, `phase_notes_not_warned`, `phase_not_followed_warns_s40_text`, `phase_external_ok_err_unreadable`. Planted: fetch although `follow = false` → `phase_follow_off_asks_nothing` red. Size ≈ 45.
  files: crates/pin-core/src/run/pass/{follow.rs,fake.rs} · verify: TC phase_ && OPT0 · check: `grep -q 'fn phase_followed_scope_only_fresh_ids' crates/pin-core/src/run/pass/follow.rs` · depends: T10
- [x] V1e1a.T12b: Limits, order and bounds (D461, D504–D506; VD43, VD45; S10; review M3, M4; §F.5). Wants sorted by `(pos, label)`; per alternative stage, admission and slot reservation serial in that order, fetches concurrent under `sem`, inserts in that order; only requests count (a key already reserved takes no slot); at the limit the rest is recorded `could not be read (include limit 150 reached)` without a request, the phase stops issuing wants (the last round's fresh files are enumerated once more, so every want is recorded) and emits one `limit_summary` warning; `Ctx::warn_follow_once` keeps ≤ 50 distinct warnings per pass and `Ctx::flush_follow_overflow` emits one `overflow_summary` (D505); release-checked bounds (parses ≤ 1 + 150, rounds ≤ 151). RED (`run/pass/follow.rs` tests; the stub file source takes a per-file latency): `phase_limit_150` (151 wants → 150 requests), `phase_limit_order_independent` (two latency orders → equal records, warnings and request sets), `phase_limit_one_warning` (a followed file with 10 000 nested `local:` entries → 150 requests, one warning), `phase_reserved_key_takes_no_slot`, `phase_warnings_capped` (200 distinct refused labels → 50 warnings + one summary), `phase_chain_parses_once` (150-deep chain: the counting fake's `externals` sees each followed id once; `steps::budget(c·n)` holds), `phase_bounds_checked_in_release` (every followed file includes a new one → ends at 150 requests, ≤ 151 rounds; also run with `--release`). Planted: reserve slots at fetch completion → `phase_limit_order_independent` red; pass every followed id each round → `phase_chain_parses_once` red; warn per limited label → `phase_limit_one_warning` red. Size ≈ 50.
  files: crates/pin-core/src/run/pass/{follow.rs,fake.rs}, crates/pin-core/src/run.rs (warning cap only) · verify: TC phase_ && TC warn_follow && `cargo test -p pin-core --all-features --release -- phase_bounds` && OPT0 · check: `grep -q 'fn phase_limit_order_independent' crates/pin-core/src/run/pass/follow.rs` · depends: T12
- [x] V1e1a.T13: Followed files are never written (D468; S8; test-only). Pass-level property with the fake plugin: a group whose edit site lies in an external file plans no edit there; `Overlay` ignores edits of external ids; written bytes ⊆ run files. RED: none (guard `followed_never_written`). Planted: `Followed::insert` with `in_run: true` → `followed_never_written` red. Size 0.
  files: crates/pin-core/src/run/pass/follow.rs (tests) · verify: TC followed_never_written && TC '' && OPT0 · check: `grep -q 'fn followed_never_written' crates/pin-core/src/run/pass/follow.rs` · depends: T12b
- [x] V1e1a.T13b: VD60 over followed files (D508; review M7). `prescan::again` scans `files.followed_ids()` (T11) after the run ids, so `$CI_REGISTRY_IMAGE` in a followed file counts as "any file of the pass". RED (`run/pass/prescan.rs` tests): `prescan_again_sees_followed_file`, guard `prescan_again_run_ids_unchanged`. Stub: BA's walk. Planted: skip `followed_ids` → `prescan_again_sees_followed_file` red. Last F task: `TT follow_base` (review L6). Size ≈ 10.
  files: crates/pin-core/src/run/pass/prescan.rs · verify: TC prescan_again && TC '' && TT follow_base && OPT0 · check: `grep -q 'followed_ids' crates/pin-core/src/run/pass/prescan.rs` · depends: T13

### Lane P — the GitLab model (`.worktrees/v1e1-p`; ∥ K, F, G; T14–T21; legs P1 T14–T17, P2 T18–T21)

- [x] V1e1a.T14: Include targets by kind (refactor; D463, D465). `IncTarget::External(String)` → `Project { project, git_ref: Option<String>, files: Vec<String> }`, `Component { host, project, name, version }`, `Remote(String)`, `Template(String)`; labels unchanged (BA's label text for every kind). Before/after evidence: `TG include` and `TG pipeline` green before and after with no test edit; GOLD0. Size ≈ 40.
  files: crates/pin-gitlab-ci/src/pipeline/{include.rs,merge.rs} · verify: TG include && TG pipeline && OPT0 · check: `grep -q 'Component {' crates/pin-gitlab-ci/src/pipeline/include.rs` · depends: T11
- [x] V1e1a.T15: Reasons from the phase (D442, D457, D467; rows 43b, 43c, 63, 82, 91). `Cause::External` → `Cause::Phase(String)` (the tail the phase stored, rendered `include <label> <tail>`), `Cause::FollowOff` (`… is not followed (follow = false)`, every external kind, D457), `Cause::NotFollowed` (`remote:`/`template:`, BA's D301 text). Lookup per §F.5 "plugin side": alternatives' files in order, the first `Ok` is read, else the last `Err` tail; nothing recorded → `!env.follow` → `FollowOff`; `!env.api_includes` → `Phase(NOT_READ_OFF tail)`; else `Phase(could not be read (LIMIT))` (D513: with the switch on never the `api-includes = false` text; review L7). The §Invariants literal changes land here. RED (new `tests/externals.rs`): `default_reason_row_82`, `follow_off_reason_row_43c`, `template_keeps_d301`, `phase_tail_rendered`, `unrecorded_with_switch_on_says_limit`. Stub: BA texts. Planted: an unreadable include read as empty → `default_reason_row_82` (use pinned) red; fall back to `NOT_READ_OFF` with the switch on → `unrecorded_with_switch_on_says_limit` red. Size ≈ 40.
  files: crates/pin-gitlab-ci/src/pipeline/{include.rs,merge.rs}, crates/pin-gitlab-ci/tests/{externals.rs,pipeline.rs,pass_flow.rs}, crates/pin-toolkit/tests/{verbosity.rs,variables_anyway_families.rs,variables_groups.rs} (literals only) · verify: TG externals && TG pipeline && TG pass_flow && TT verbosity && TT follow_base && OPT0 · check: `grep -q 'Cause::FollowOff' crates/pin-gitlab-ci/src/pipeline/include.rs` · depends: T14
- [x] V1e1a.T16: Wants (D445, D459, D463–D465; V §6.1, VD46, VD51). `external::wants` for `Scope::Run` (run-file includes; each want carries `pos` = (file id, byte offset of the include entry), D504): `project:` → one want per file (`Project { host: §6.5 server, project, git_ref, file }`; `None` ref read at `HEAD`); `component:` → one want, alternatives `templates/<n>.yml`, `templates/<n>/template.yml` at `version`, host = the reference's; catalog version (`is_catalog_managed`) → `Refused(Unreadable(<D464 text>))`; `remote:`/`template:` → `Refused(NotFollowed)`; a file path `normalize` refuses → `Refused(Unreadable("outside the repository"))`; `in_followed_file = false`. RED (`tests/externals.rs`): `wants_project_file_list_no_ref`, `wants_component_two_paths`, `wants_catalog_version_refused`, `wants_remote_template_not_followed`, `wants_sorted_deterministic`. Stub: `vec![]`. Size ≈ 50.
  files: crates/pin-gitlab-ci/src/pipeline/external.rs, crates/pin-gitlab-ci/src/policy.rs (`is_catalog_managed` visibility only) · verify: TG wants_ && OPT0 · check: `grep -q 'template.yml' crates/pin-gitlab-ci/src/pipeline/external.rs` · depends: T15
- [x] V1e1a.T17: Fetch condition (D458; VD55, S39, S44). Wants only for pipelines with a target use containing `$` or a variable definition in a run file. RED: `wants_need_dollar_or_run_definition` (S39 shape → none; S44 shape, definition only → want; `$` only → want). Planted: no condition → S39 shape red; `$`-only condition → S44 shape red. Size ≈ 25.
  files: crates/pin-gitlab-ci/src/pipeline/external.rs · verify: TG wants_need && OPT0 · check: `grep -q 'fn wants_need_dollar_or_run_definition' crates/pin-gitlab-ci/tests/externals.rs` · depends: T16
- [x] V1e1a.T18: Merge followed files (D463; V §6.1, row 43). The loader reads `files.external(&alt)` `Ok(text)` like a local include (definitions, jobs, uses, occurrences; sites on the external id; each include merged after its nested ones, later wins, root last); occurrences and uses name `<label>:<line>`. RED (`tests/externals.rs`, `MemFiles` + `Followed`): `followed_reader_blocks` (S21/S22 shape: `skipped ($TAG is also used at teama/ci-lib:build.yml:7 (script))`), `followed_definition_merged_later_wins`, `followed_sites_external_ids`. Stub: external `Ok` ignored. Size ≈ 45.
  files: crates/pin-gitlab-ci/src/pipeline/{load.rs,merge.rs} · verify: TG followed_ && OPT0 · check: `grep -q 'fn followed_reader_blocks' crates/pin-gitlab-ci/tests/externals.rs` · depends: T17
- [x] V1e1a.T19: Nested includes and the file host (D445, D506, D513; VD59, row 70). For `Scope::Followed(ids)` only those files are parsed (once each), and in each: `local:` → `Project` of the same project and ref (a path with a wildcard or `$` → `Refused(Unreadable(PATTERN))`, D513, review L7); `project:` → host = the file's host; `component:` whose host ≠ file host → `Refused(Unreadable(OTHER_HOST))`; `remote:`/`template:` → `Refused(NotFollowed)`; all `in_followed_file = true`. RED: `nested_local_same_project_ref`, `nested_project_uses_file_host`, `nested_component_other_host_refused`, `nested_local_pattern_refused` (`local: '*.yml'`, `local: $DIR/a.yml`), `nested_scope_parses_only_given_ids`. Planted: nested want to the run's server → `nested_project_uses_file_host` red; a nested glob followed → `nested_local_pattern_refused` red. Size ≈ 40.
  files: crates/pin-gitlab-ci/src/pipeline/external.rs · verify: TG nested_ && OPT0 · check: `grep -q 'OTHER_HOST' crates/pin-gitlab-ci/src/pipeline/external.rs` · depends: T18
- [x] V1e1a.T20: Node budget and YAML errors (D460, D510; VD54, S43, S28 variant; review M9). `GitLabCi::external_ok(text)` parses the file: > 1 MiB or > 100 000 nodes after alias and merge-key expansion → `Err("too large")` (budget.rs counter, ticks); a YAML syntax error → `Err(yaml_error(line, key path))` = `invalid YAML at line <l>[, under <key path>]`, value-free (the parser's message is never passed on: it may quote the line). The phase turns either into the unreadable warning (§F.5). RED: `external_ok_alias_bomb_too_large`, `external_ok_yaml_error_value_free` (syntax error on a line holding `glpat-secret::` → the error names line and key path, not the marker), guard `external_ok_small_file`. Planted: drop the budget → alias bomb red; pass the parser's message on → `external_ok_yaml_error_value_free` red. Size ≈ 40.
  files: crates/pin-gitlab-ci/src/{lib.rs,pipeline/budget.rs} · verify: TG external_ok && OPT0 · check: `grep -q 'fn external_ok' crates/pin-gitlab-ci/src/lib.rs` · depends: T19
- [x] V1e1a.T21: Values never quoted from followed files (VD62, r4 L9). `parse_use` errors and (defensively: T20 rejects such a file before the loader) the loader's YAML errors of a followed file name label, line and key path, never a value: a use whose composed leaves touch an external id gets the value-free form; run-file uses keep BA's text (GOLD0). RED: `parse_use_error_no_followed_value` (marker `glpat-secret::`), `followed_yaml_error_names_label_line` (syntax error on the marker line). Planted: quote the composed text → marker red. Size ≈ 30.
  files: crates/pin-gitlab-ci/src/{lib.rs,pipeline/load.rs} · verify: TG no_followed_value && TG followed_yaml_error && TG '' && TT follow_base && OPT0 · check: `grep -q 'fn parse_use_error_no_followed_value' crates/pin-gitlab-ci/tests/externals.rs` · depends: T20

### Lane G — leak guard and report rule (`.worktrees/v1e1-g`; ∥ K, F, P; T22–T26b; legs G1 T22–T24, G2 T24b–T26b)

- [x] V1e1a.T22: Followed text (D446, D449; §F.7). `guard::followed(c: &Composed) -> Option<FileId>` (the first leaf on an external id) and `guard::host_followed(c, loc) -> bool`. RED: `followed_none_for_run_text`, `followed_first_external_leaf`, `host_followed_only_for_host_segment`. Stub: `None`/`false`. Size ≈ 35.
  files: crates/pin-core/src/run/pass/guard.rs · verify: TC guard::tests::followed && OPT0 · check: `grep -q 'fn host_followed' crates/pin-core/src/run/pass/guard.rs` · depends: T11
- [x] V1e1a.T23: The guard (D450; §5.4 step 4b, VD47, rows 61, 62, 71; §F.7). `guard::check` per §F.7, and `decide.rs::leak_guard` takes as representative the first use without followed text (VD47; review M1: BA takes `g.uses.first()`). RED (hand-built projects): `guard_skips_untrusted`, `guard_trusted_looks_up`, `guard_opt_in_records_host`, `guard_unknown_host`, `guard_host_named_in_label`, `guard_mixed_group_uses_run_text`, `guard_pin_own_not_trusted` (S52), `guard_after_other_skips`. Planted: drop the guard → `guard_skips_untrusted` red; `pin.own` trusted → `guard_pin_own_not_trusted` red; representative = first use regardless → `guard_mixed_group_uses_run_text` red. Size ≈ 50 (over 50 → split per §Invariants).
  files: crates/pin-core/src/run/pass/{guard.rs,decide.rs} · verify: TC guard_ && OPT0 · check: `grep -q 'leak guard; allow with trusted-registries' crates/pin-core/src/run/pass/guard.rs` · depends: T22
- [x] V1e1a.T23b: Stale-pin lookups behind the guard (D501; S5, S12, VG6; review H1). `stale.rs::context_rows` (D437) and `::failed` (D438), per use: (a) a use sited in a followed file gets no lookup and no row; (b) a use whose composed text holds followed text (`guard::followed`) is looked up only when `trusted_destination(location) || send_followed_text()` (an untrusted host sent to is recorded, `record_followed_sent`); otherwise no request, and the use keeps the row it has without the lookup (D437: none; D438: its failure reason), printed per D502. RED (`run/pass/stale.rs` tests; hand-built project over `Followed`; a counting fake `resolve_use`): `stale_context_followed_site_no_lookup`, `stale_context_followed_text_untrusted_no_lookup`, `stale_failed_followed_text_untrusted_no_lookup`, `stale_followed_text_trusted_looks_up`, `stale_followed_text_opt_in_records_host`, guard `stale_run_text_unchanged`. Stub: BA behaviour. Planted: stale path without the guard → `stale_context_followed_text_untrusted_no_lookup` red (one lookup counted). Size ≈ 35.
  files: crates/pin-core/src/run/pass/stale.rs · verify: TC stale_ && OPT0 · check: `grep -q 'fn stale_context_followed_text_untrusted_no_lookup' crates/pin-core/src/run/pass/stale.rs` · depends: T23
- [x] V1e1a.T24: Report rule (D502; VD62, row 61, §5.4 step 9). `guard::shown` (§F.7) decides every printed text of a use; T24 applies it to rows and the `policy` debug line: rows of a group not looked up that holds followed text show the reference **as written** at the use site (`evil.example.com/x:$T-1`), never composed text; the debug line likewise. RED (`rows.rs` tests): `guarded_row_reference_as_written`, `guarded_debug_line_as_written`, guard `looked_up_group_unchanged`. Planted: print the composed text → `guarded_row_reference_as_written` red. Size ≈ 30.
  files: crates/pin-core/src/run/pass/{rows.rs,decide.rs} · verify: TC guarded_ && OPT0 · check: `grep -q 'fn guarded_row_reference_as_written' crates/pin-core/src/run/pass/rows.rs` · depends: T23b
- [x] V1e1a.T24b: Every other printer of a use (D502; VD62, S7; review H2). `share.rs` rule-4 entries (`Composed::text`, ~l.431) and rule-1 `entry` (as written, ~l.589), `notes.rs` (reasons and `token_text`, the A3 notes at `-v`) and `stale.rs` rows (`context_row`/`failed`: `reference`, `old`) print through `guard::shown`: a site in a followed file → `<label>:<line>` only; composed text holding followed text → the use site as written; else BA's text. RED (units over `Followed` projects with `glpat-secret::` in a followed definition, a followed use-site literal and a rule-4 conflict): `rule4_reason_followed_as_written`, `rule1_entry_followed_site_label_only`, `notes_followed_no_marker`, `stale_row_followed_as_written`, guard `printers_run_text_unchanged`. Planted: rule-4 reason with composed text → `rule4_reason_followed_as_written` red; rule-1 entry with the followed literal → `rule1_entry_followed_site_label_only` red; notes `token_text` of a followed site → `notes_followed_no_marker` red. Size ≈ 40.
  files: crates/pin-core/src/share.rs, crates/pin-core/src/run/pass/{notes.rs,stale.rs} · verify: TC rule4_reason && TC rule1_entry && TC notes_followed && TC stale_row && TC printers_run_text && OPT0 · check: `grep -q 'fn rule4_reason_followed_as_written' crates/pin-core/src/share.rs` · depends: T24
- [x] V1e1a.T25: One parse, one host (VD63; test-only). Property over fake projects: ∀ group, `parse_use` is called once and every request's host = `location(&parsed)`'s host. RED: none (guard `request_host_is_location_host`). Planted: parse again in resolve with a different host rule → red. Size 0.
  files: crates/pin-core/src/run/pass/guard.rs (tests) · verify: TC request_host_is_location_host && OPT0 · check: `grep -q 'fn request_host_is_location_host' crates/pin-core/src/run/pass/guard.rs` · depends: T24b
- [x] V1e1a.T26: `"external": true` (D466; VD56; v1d-outline §5). `UseAt` gains `external: bool`, serialized only when `true` (`skip_serializing_if`), set from `FileId::is_external`. RED (`report.rs` tests): `use_at_external_true_for_followed`, guard `use_at_json_unchanged_for_run_files`. Stub: always `false`. Size ≈ 15.
  files: crates/pin-core/src/report.rs, crates/pin-core/src/run/pass/rows.rs · verify: TC use_at_ && TC '' && OPT0 · check: `grep -q 'pub external: bool' crates/pin-core/src/report.rs` · depends: T25
- [x] V1e1a.T26b: Row 45b, the conservative half (D503; V §6.8 row 45b; review H3). `share::context`: a group whose edit site is on an external id gives `$X is defined in <label>, an external include (read only)` (without a name: `the reference is in <label>, an external include (read only)`), class `outside`, and no `AnywayCase` tag, so case C's `outside-run-match` never dissolves or pins it; V1e-1c's case D pins it later. RED (`share.rs` tests): `followed_definition_row_45b`, `followed_definition_not_case_c` (with `outside-run-match = "TAG"`: still skipped, no `OutsideRun` in `cases`), guard `context_file_keeps_row_45` (a context file keeps BA's text and tag). Stub: BA's `context`. Planted: a followed definition tagged `OutsideRun` → `followed_definition_not_case_c` red. Last G task: `TT follow_base` (review L6). Size ≈ 20.
  files: crates/pin-core/src/share.rs · verify: TC followed_definition && TC context_file_keeps && TC '' && TT follow_base && OPT0 · check: `grep -q 'an external include (read only)' crates/pin-core/src/share.rs` · depends: T26

**Join A** (orchestrator): merge K, F, P, G (conflicts only in `mod` lines, §B.3); GATE, DRIFT, NIX; remove lane worktrees, branches, target dirs.

### Serial after Join A

- [x] V1e1a.T27: End to end (S22). Fixture `tests/fixtures/follow-api/`, new `crates/pin-toolkit/tests/follow_api.rs`: `--api-includes` with a wiremock GitLab (Files API `teama/ci-lib`, `build.yml`, `ref=HEAD`) → exactly one Files API request and S21's row. `tests/support/mod.rs` gains `assert_no_marker(&Run)` (stdout, stderr, JSON and every written file hold no `glpat-secret`; D502), which every A-lane scenario test calls on every run (§G.1 marker rule; review H2). Wiring gaps are fixed here (≤ 50 lines; else split). RED: `s22_api_includes_reads_once`. Size ≤ 50.
  files: crates/pin-toolkit/tests/{follow_api.rs,support/mod.rs,fixtures/follow-api/**}, wiring files the task names · verify: TT s22_ && GATE && OPT0 · check: `grep -q 'fn s22_api_includes_reads_once' crates/pin-toolkit/tests/follow_api.rs` · depends: Join A
- [x] V1e1a.T28: Opt-in properties (D442; S63, VD66; test-only). `default_run_no_files_api_request`: ∀ §G.1 corpus and E2E fixture, default run → the GitLab stub log equals BA's (`follow_base`) and holds no `/repository/files/`; `switch_adds_only_its_kind`: `--api-includes` adds only Files API requests; `follow_base_goldens` green. RED: none (guards). Planted: Files API with the switch off → `default_run_no_files_api_request` red. Size 0.
  files: crates/pin-toolkit/tests/follow_api.rs · verify: TT default_run_no_files_api_request && TT switch_adds_only && TT follow_base && OPT0 · check: `grep -q 'fn default_run_no_files_api_request' crates/pin-toolkit/tests/follow_api.rs` · depends: T27
- [ ] V1e1a.T29: CHECKPOINT REVIEW (fresh read-only subagent, `review` card; not Opus). Diff `BA..HEAD` against §C, §E, §F; output `<review dir>/checkpoint-1.md`. Fixes as T29a… (RED first, spot check each). Runs ∥ T30. Size 0.
  files: — · verify: review file exists, verdict line · check: — · depends: T28
- [ ] V1e1a.T30: SECURITY REVIEW (Opus card, `model: "anthropic/claude-opus-5-5"`, read-only). Scope: S1–S12; `admit` order; `file_raw`/`gitlab_file` (redirects, encoding, tokens, caps, memo); the phase (limits, warnings, rounds); `Followed` ids; VD59 nesting; guard and report rule; `base_view` (it must hide no leak and no new request); §G.2's plants; §A.2's request call-site list (S12: each site guarded, D501's stale paths included); D502's printers; D504–D506's ordering and bounds; D507's visibility. Output `<review dir>/security-review-1.md` (approve / approve-with-fixes / reject). Fixes as T30a… (RED first; spot check each by a fresh subagent). Size 0.
  files: — · verify: verdict file · check: — · depends: T28
- [x] V1e1a.T29a (checkpoint H1 = security M1, sec L2; D544): no `follow` warning reached the user: `execute` held a plain `Diagnostics` and built `Ctx::for_run` without `with_diagnostics`, so `warn_follow_once`, the limit summary and the overflow summary went to a detached collector. Fix: `execute` holds `Arc<Diagnostics>` and hands a clone to the run's `Ctx`; every phase warning prints on stderr, lands in the JSON `warnings` (class `follow`) and counts in the summary header. `follow_base_goldens` checks each run's S40 warnings against `S40_PRINTED` (s40 and remote: 1 each, both modes; others 0), so `base_view`'s rule 2 never strips an absent delta; a header counting fewer warnings than it drops panics (sec L2) instead of dropping the header. RED (new `tests/follow_warnings.rs`): `s40_warning_reaches_the_user`, `not_found_include_warns_once` (`--api-includes`, a 404), `include_limit_summaries_reach_the_user` (151 includes: 50 warnings + limit + overflow summary, header 52); `follow_base_goldens` (S40 count) red at the old wiring; `base_view_header_underflow_panics`. No snapshot changes.
- [x] V1e1a.T29b (checkpoint H2; D545): `"- " * 20000 + "x"` (40 KB) overflowed a 2 MiB stack (a tokio worker's) in `external_ok` (`budget.rs` `count`/`anchored`), the loader's walkers and `Tree` drop. Fix: `yaml::MAX_DEPTH = 256` is checked in scan's `Walker::event`, which `tree`'s `Builder` drives. The check counts every open collection, skipped and hidden ones included, so both `scan` and `tree` refuse deeper text as `ScanError { line, "invalid YAML: nesting deeper than 256 levels" }` (value-free). A run file exits 2 with `<file>:<line>: invalid YAML: …` like any parse error. A followed file is `could not be read (invalid YAML at line N…)` (D510). `count`/`anchored` stay recursive, bounded by the cap: an alias adds at most one frame, since its anchor is memoised in pre-order. RED (all on a 2 MiB thread): `tree_nesting_capped` (pin-core), `external_ok_deep_nesting_is_error` (new `pin-gitlab-ci/tests/deep_nesting.rs`), and `deep_run_file_is_a_parse_error` + `deep_followed_file_is_not_read` (new `pin-toolkit/tests/deep_yaml.rs`; at the cap, both are read). All aborted with a stack overflow before the fix. No snapshot changed.
- [x] V1e1a.T29c (checkpoint M1; D546): memory at the include limit was unbounded. `at_limit` inserted a `Followed` record and cloned a label for every want, and `decided` kept every want of every followed file. Fix: a `Limited { count, first }` replaces the label list. At the limit, alternative 0 is counted and not recorded; D513 makes the plugin say `could not be read (include limit 150 reached)` for an unrecorded want. A later alternative keeps its record, so the plugin's last tail is not the earlier 404. A followed file's wants are decided up to `MAX_WANTS_PER_FILE = 151` (GitLab expands at most 150 includes per pipeline, the model's `MAX_INCLUDES`). The rest are counted in the limit summary unless already decided. Run files are not capped: they are the project's own, metered with its model, and their warnings stay byte for byte. The summary text and count are unchanged. RED: `phase_limit_state_bounded` (10 000 nested includes: 1 + 151 want steps, 150 records, `limit_summary(9_851, n00149)`; step budget exhausted before the fix). Guard: `phase_limit_later_alternative_recorded`. Changed expectations, records no longer kept at the limit: `phase_limit_150`, `phase_limit_one_warning`, `phase_reserved_key_takes_no_slot` and `phase_bounds_checked_in_release` (`rec(…) == None`), `phase_limit_order_independent` (150 records).
- [x] V1e1a.T30a (security L1; D547): `read_file` called `auth_for(a.host())`. `a.host()` is the `host_key` form, which drops `:443` (D512), while `auth_source` compares the `normalise_host` form, which keeps it. So with `--gitlab-host X:443` every Files API read went out anonymous with a false `bind it in …` hint. Fix: `GitlabEnv::auth_for_key` compares each configured host (primary, `CI_SERVER_HOST`, `[hosts]` bindings) in `host_key` form, and `read_file` uses it. `auth_for` keeps D99's exact form elsewhere: its test `host_case_variants_are_the_same_host` asserts `x:443` is another host there. Both share one rule list (`auth_by`). RED: `gitlab_file_token_for_443_forms` (wiremock: PRIVATE-TOKEN, bound and JOB-TOKEN each sent for a `:443` configuration; was anonymous). Guard: `auth_for_key_443_equivalent` (both forms bind, `:8443` stays another host, `auth_for` exact).
- [x] V1e1a.T29e (found while fixing T29b; D548): a run file with a 3000-link merge-key chain (`.aK: &aK {<<: *aK-1}`) aborted the binary on a 2 MiB stack. The cause was `occur.rs` `Deep::visit`/`enter`, which recursed once per alias hop, so its depth was the chain length, which the nesting cap does not bound. Fix: `Deep::visit` is iterative. One explicit stack of `Walk { t, merge, at, seg }` steps shares one `path`, and an alias's walk is pushed on top, so leaves, `seen` checks and ticks keep `visit`'s order. `enter` and `visit` share `admit`. No semantic change: no hop cap and no new reason. All pin-gitlab-ci and pin-toolkit tests are unchanged and green. RED: `alias_chain_run_file` (`pin-toolkit/tests/deep_yaml.rs`, 2 MiB thread, debug), which hit a stack overflow before the fix. After it, the row is skipped by the unit budget, as before for a model that large. Other per-hop recursion checked: `value.rs` `Ctx::value`/`anchor` is memoised (one frame per hop at most); `budget.rs` `count` is memoised in pre-order (T29b); `Tree::anchored`/`collect_*` (pin-core) follow no alias; `!reference` resolution and `extends` stop at 10 and 11 levels; include nesting is bounded by `MAX_INCLUDES`. Open: Values built through nested aliases (`x: *prev` ×3000, used in a job) are 3000 deep, and the recursive Value walkers (`structure.rs` `walk`/`mark`/`first_in`/`go`, `occur.rs` `read_value`/`first_scalar`/`scan`, `value.rs` `merge_memo`) overflow. This is reported to main and not fixed here.
- [x] V1e1a.T30b (sec H1 + checkpoint H3; fix-b): model reasons from followed nodes are value-free (D550): `!reference` (`value.rs`, `structure.rs`), `${…}`/`$[[ … ]]` (`vars.rs` `unsupported_in`), typed values and refs, undefined `extends:` base, trigger descriptions (`occur.rs`). Names and VD42 labels stay. Tests `followed_model_reasons_value_free`, `followed_include_ref_typed_value_free`, `followed_trigger_description_value_free`, `model_reasons_no_marker` (follow_api.rs; T34b's placements 5–10: `${`, `$[[`, `!reference` scalar and sequence, `extends:`, trigger project — T34b's `follow-markers` fixture adds them).
- [x] V1e1a.T29d (checkpoint M2; fix-b): `repo_only_api_includes_gated` (gate.rs).
- [x] V1e1a.T29e (checkpoint M3; fix-b): `project_env_switch_after_gate` runs `gate::apply` then `build` (D551).
- [x] V1e1a.T29f (checkpoint L4; fix-b): nested component host in `host_key` form (D554), `nested_component_host_normalised`.
- [x] V1e1a.T29g (checkpoint L1; fix-b): `wants_ref_variable_refused`.
- [x] V1e1a.T29h (checkpoint M4; fix-b): VD55 per project recorded (D552), `vd55_per_project_superset`; T45 lists it as deviation; T42 measures the keys-off cost.
- [x] V1e1a.T29i (checkpoint L3; fix-b): `host_followed` by equality (D553), `host_followed_equals_not_contains`.
- [x] V1e1a.T29j (checkpoint L2; fix-b): L5 texts from `pin_core::follow` constants.
- [x] V1e1a.T29k (T29e's open item; D549): `.aK: &aK [*aK-1]` (or `{x: *aK-1}`) ×3000, used in a job, built a Value 3000 deep and the recursive Value walkers overflowed a 2 MiB stack (debug; reproduced for `script`, `services`, `image`, `include`, `default`, `trigger`, `extends`, `!reference` uses). Fix: `value.rs` `Ctx::value` returns each value's height; at an alias, the open collections above it plus the anchor's height (built from depth 0, memoised with it) must stay ≤ `value::MAX_DEPTH` (= `yaml::MAX_DEPTH`, 256), else the alias is `Opaque` and its line noted. A merge key's entries join its map (Psych), so merge chains stay shallow (T29e's test unchanged). `too_deep(text, docs)` runs the same `Ctx::value` in heights-only mode (`check`: collections stay empty, leaves `Opaque`, a merge still told by its value's kind; nothing built or spent, linear in the text), so its line is the full build's (`alias_nesting_capped` asserts both). A first version built the values under a scratch meter: it tripled `alias_chain_run_file`'s time (discover runs per kind) and could hold a third model's memory; replaced before review. Run file: `discover_with` (only when the scan saw an alias) exits 2 with `<file>:<line>: invalid YAML: nesting deeper than 256 levels (through aliases)`; the loader refuses the config document as `LoadError::Parse`. Followed file: `external_ok`, after the node cap (which bounds the build; a 3000-link chain is `too large` first), gives `could not be read (invalid YAML at line <l>)`. Walkers: `file_value` values are ≤ 256 high by construction (debug_assert at the root); `deep_merge` (extends, includes) never deepens; `apply_default` copies at the same level. RED (2 MiB thread): `alias_nesting_run_file_is_a_parse_error` (stack overflow before; at the cap, 253 links, exit 0), `alias_nesting_followed_file_is_not_read` (300 links, under the node cap; read before), `external_ok_alias_nesting_is_error` (Ok before), `alias_nesting_capped` (boundary 253/254, 3000 → line 256, height 256); guard `merge_chain_not_too_deep`. No snapshot changed. `!reference` resolution still deepened values: T29l.
- [x] V1e1a.T29l (found in T29k; D555, main's go-ahead): `!reference` resolution (`structure.rs` `Refs`) put each target's value in place of the tag, up to 11 × 256 levels: 10 nested references, each target 250 sequences deep written, overflowed a 2 MiB stack (no alias involved). Fix: `Refs` tracks `depth` (output collections above the walked node; the configuration's own is 1) and each output's height (both memos hold it). A collection that would end past `value::MAX_DEPTH`, checked before the walk descends and on every memo or `failed` hit (a memoised value may be reused deeper), is `Broken("!reference resolution nests deeper than 256 levels")` (value-free, `broke` set, so the uses are skipped with it). Configurations without references never reach it (≤ 256 by T29k). README: Behaviour changes (V1e-1a). RED: `reference_nesting_is_skipped` (`pin-toolkit/tests/deep_yaml.rs`, 2 MiB thread; stack overflow before), `reference_nesting_capped` (253 sequences resolve, 254 Broken, `first_broken` names it). No snapshot changed. Every recursive Value walker now sees values ≤ 256 levels: `file_value` by construction (debug_assert at the root), `deep_merge`/`extends`/includes/`apply_default` never deepen, `Refs` output capped.
- [x] V1e1a.T29m (spot check 1a H1; D556): `forwarding` (`occur.rs`) decided "followed" from the trigger map's first scalar, while the printed project or child path comes from `trigger_child` (`mod.rs`), so a run-file trigger whose project or path is followed text printed it in rows, `-v` and JSON (4 shapes: mixed `extends: [.a, .b]` with a followed `.b.trigger.project`; `project: !reference [.b, p]`; `include: !reference [.b, p]`; `include: ci/$CHILD.yml` with a followed `CHILD`). Fix: `Child::Unread`/`Child::Downstream` carry `followed`, decided from the scalar the text comes from (`trigger_project` returns the `Rc<Scalar>`; a child path: its scalar's file, or any followed literal leaf of the composed value, `followed_leaf`); a followed text gives the value-free descriptions. Run texts and triggers in followed files unchanged. RED: `trigger_text_followed_no_marker` (follow_api.rs; all 4 shapes × `-v`/`--json` leaked).
- [x] V1e1a.T29n (spot check 1a H2; D557): `Refs::reference` and `Extender::hops` (`structure.rs`) recursed once per hop and checked their limits afterwards; a 20 000-hop chain overflowed a 2 MiB stack (run and followed file). Fix: `reference` returns `nests more than 10 levels` before pushing when 10 references are on the chain (after the not-valid, circular and not-found checks); `hops(key, stack, room)` stops at room 0 before descending and memoises `(count, exact)` (a count equal to its room is a lower bound, counted again for a larger room), so `resolve` sees today's `min(hops, 12)`. Recursion depth is bounded whatever the chain: `walk`/`reference` ≤ 10 references and 256 output levels, `hops` ≤ 12, `resolve` ≤ 12 (checked before descending), `mark`/`first_in` ≤ 256; no other graph recursion in `structure.rs`. Past 10 references the text names the 11th reference (before: the innermost, or a deeper failure). RED: `reference_and_extends_chains_bounded` (deep_yaml.rs, 2 MiB thread, SIGABRT before); guard `extends_long_chain_lower_keys_resolve` (red with the naive cut that memoises 12).
- [x] V1e1a.T29o (spot check 1a H3, pre-existing; D558, main's decision): every scanned node holds its path from the root, so 1 MiB of flow text 100 deep peaked at 2.83 GB in `yaml::tree`. Fix: scan's `Walker` counts the bytes its nodes' paths hold (`size_of::<PathSeg>()` per step + key bytes) before building each; past `yaml::MAX_PATH_BYTES` (256 MiB) the file is `ScanError { line, PATHS_TOO_LARGE }` (value-free): a run file exits 2, a followed file is `could not be read (too large)` (`external_ok`). `tree`'s Builder moves each scalar node into the tree (one copy of the paths, not two). Measured: tracked YAML ≤ 15.7 KB of paths; 100k values at depth 20: 62.1 MB (budget 4.3 ×); budget_memory shapes ≤ 166.5 MB per file. Peak RSS (VmHWM, release) of the 1 MiB depth-100 shape: 2.83 GB / 5.85 s → 473 MB / 0.53 s (refused); realistic 340 → 213 MB. README: Behaviour changes. RED: `path_budget_refuses_deep_flow` (pin-core/tests/yaml_paths.rs); guard `path_budget_keeps_realistic`; `external_ok_path_budget_too_large`, `path_budget_run_and_followed`; `#[ignore]` `path_budget_peak_rss` (`PATH_PROBE=deep|realistic`). No snapshot changed. Carry-over for T45: shared path prefixes (a parent index per node instead of a path) are the real fix; the budget stays as the bound.
- [x] V1e1a.T29p (spot check 1a L1; D559): README's followed parse error reads `could not be read (invalid YAML at line <l>[, under <keys>])`.
- Notes (fix-b): sec L2 → done in T29a (D544). Checkpoint N1 (`run.rs:931` build-up marker) left for T43; L7 (helm depth-50 shape) noted only: depth 250 discriminates, keep it.

**Fork B** (orchestrator, after the T29/T30 fixes): test-only lanes A1–A4. Their tests expect no RED of their own: the planted violation is the red; each lane plants its control once (§G.3).

### Lane A1 — following (`.worktrees/v1e1-a1`; ∥ A2–A4; T31–T33)

- [x] V1e1a.T31: S22 default variant, S63, S23 (rows 43b, 82). Default → no request, row 82, one `-v` note, no warning, summary under `follow`; S23 with `--api-includes`: 404 unbound (D45 hint), 404 bound (no hint), `CI_JOB_TOKEN` (job-token hint), unknown host, `~latest` → one warning each, row 43b. Planted: unreadable = reads nothing → S23 use pinned (red). Size 0.
  files: crates/pin-toolkit/tests/{follow_api.rs,fixtures/follow-unreadable/**} · verify: TT s23_ && TT s22_default && OPT0 · check: `grep -q 'fn s23_' crates/pin-toolkit/tests/follow_api.rs` · depends: Fork B
- [x] V1e1a.T32: S24, S39, S40 (rows 43c, 63). S24: key, `PIN_TOOLKIT_FOLLOW=false`, `--no-follow` → equal outputs, no request, no warning, also with `--api-includes`; S39: `--api-includes`, no fetch; S40: template include → D301 row + one warning (§F.6 S40 text). Planted: fetch for every pipeline → S39 request red. Size 0.
  files: crates/pin-toolkit/tests/{follow_api.rs,fixtures/{follow-off,no-dollar-no-fetch,template-include}/**} · verify: TT s24_ && TT s39_ && TT s40_ && OPT0 · check: `grep -q 'fn s39_' crates/pin-toolkit/tests/follow_api.rs` · depends: T31
- [x] V1e1a.T33: S43 (API), S44, S34, row 45b (rows 45b, 64, 68; VD56; D503). S43: alias bomb from the stub → `too large`, uses skipped, one warning; S44: one request, pinned at `GO_IMAGE`, JSON `uses` holds `teama/ci-templates:go.yml:3` with `"external": true`; default: no request, no row, `-v` note; S34: include-entry component pinned, image variable uses skipped; row 45b (fixture `anyway-followed`, S59's shape without `followed-definition-match`, with `outside-run-match = "TAG"` and S59 (a)'s trusted registry): `skipped ($TAG is defined in <label>, an external include (read only))`, class `outside`, nothing written, no `resolved_anyway`. Planted: `$`-only fetch condition → S44 no fetch (red); no node budget → S43 (red); a followed definition tagged `OutsideRun` → row 45b pinned (red). Size 0.
  files: crates/pin-toolkit/tests/{follow_api.rs,fixtures/{follow-budget,shared-template-consumer-var,include-entry-exempt,anyway-followed}/**} · verify: TT s43_ && TT s44_ && TT s34_ && TT row45b_ && OPT0 · check: `grep -q 'fn s44_' crates/pin-toolkit/tests/follow_api.rs` · depends: T32

### Lane A2 — leak guard (`.worktrees/v1e1-a2`; ∥ A1, A3, A4; T34–T36)

- [x] V1e1a.T34: S28 (row 61; VD62). New `crates/pin-toolkit/tests/follow_guard.rs`, fixture `exfil-guard` (a second wiremock stands for `evil.example.com` via the registry base-URL override): guard skip at the use site, reference as written, the evil stub gets no request, summary class `trust`; `glpat-secret` in no output (stdout, JSON, stderr at `-vv`); variant `T: "glpat-secret::"` + a second followed file with a YAML error on the marker line → parse skip and unreadable warning naming label, line, key path, no marker. Planted: drop the guard → evil request (red); print composed text → no-marker (red); quote composed text in the parse error → no-marker (red). Size 0.
  files: crates/pin-toolkit/tests/{follow_guard.rs,fixtures/exfil-guard/**} · verify: TT s28_ && OPT0 · check: `grep -q 'fn s28_' crates/pin-toolkit/tests/follow_guard.rs` · depends: Fork B
- [x] V1e1a.T34b: No marker in any output, four placements (D502; VD62, S7; review H2). Fixture `follow-markers` (untrusted evil stub): `glpat-secret::` in (1) a followed definition read by a run-file use, (2) a followed use-site literal of a skipped group, (3) a rule-4 conflict whose entries compose followed text, (4) a YAML syntax error on a marker line of a second followed file. ∀ run ∈ {default, `--api-includes`} × {human `-vv`, `--json`}: `assert_no_marker` over stdout, stderr (debug, notes, warnings), JSON and every written file. Planted: rule-4 reason with composed text → `markers_four_placements` red; notes `token_text` of a followed site → red. Size 0.
  files: crates/pin-toolkit/tests/{follow_guard.rs,fixtures/follow-markers/**} · verify: TT markers_ && OPT0 · check: `grep -q 'fn markers_four_placements' crates/pin-toolkit/tests/follow_guard.rs` · depends: T34
- [x] V1e1a.T35: S29, S52, S46's guard half (rows 62, 71; D511). S29: followed component defines `REG`, global `trusted-registries` → pinned, no warning; S52: S28 + repo `pin.own = ["evil.example.com/x"]` → still skipped, no request; S46 (guard × derived-path half; the `sources` half is V1e-1b's): fixture `exfil-derived-path` without `sources`, `--api-includes --own-path-api`, origin `https://evil.example.com/a/p.git`, repository `gitlab-hosts = ["evil.example.com"]`, followed `teama/ci-lib:vars.yml` (`SECRET: glpat-secret`), `image: evil.example.com/a/p:$SECRET` → no request reaches `evil.example.com` (no projects API call, no registry request), the guard text at the use site. Planted: `pin.own` trusted → S52 request (red); the derived own path treated as trusted → S46 evil request (red). Size 0.
  files: crates/pin-toolkit/tests/{follow_guard.rs,fixtures/{trusted-registry,pin-own-guard,exfil-derived-path}/**} · verify: TT s29_ && TT s52_ && TT s46_ && OPT0 · check: `grep -q 'fn s52_' crates/pin-toolkit/tests/follow_guard.rs` · depends: T34b
- [x] V1e1a.T36: S30 and VG6 (row 62; L5; S12, D501). S30 via flag, env and global key: lookup runs, one warning naming `evil.example.com`; a second run with nothing untrusted sent → the "none was sent" warning. VG6 over every A2 fixture × {off, on}, fixture `exfil-stale` included (review H1: a context file `ci/ctx.yml`, not in the run, holds `image: evil.example.com/x:$T@sha256:<d>  # 1` with `T` from a followed private file; a run-file failed use with a recorded pin is the D438 variant): ∀ stub request carrying followed text → host trusted or opt-in on; off: the evil stub gets no request and no row prints the composed text. Planted: warn only when sent → second run silent (red); stale path without the guard → `exfil-stale` evil request (red). Size 0.
  files: crates/pin-toolkit/tests/{follow_guard.rs,fixtures/{send-followed-text,exfil-stale}/**} · verify: TT s30_ && TT vg6_ && OPT0 · check: `grep -q 'fn vg6_' crates/pin-toolkit/tests/follow_guard.rs` · depends: T35

### Lane A3 — gate and hosts (`.worktrees/v1e1-a3`; ∥ A1, A2, A4; T37–T40)

- [x] V1e1a.T37: S68 (row 92; M-R carry-overs). New `crates/pin-toolkit/tests/follow_gate.rs`: `api-includes = true` only in the repo file; `allow` (default; `-v` note `… turns on api-includes for gitlab.example.com; applied (repo-remote-reads = allow)`), `--repo-remote-reads deny`, `PIN_TOOLKIT_REPO_REMOTE_READS=ask` (no terminal), each also `--json`: deny/ask → default rows, no request, one trust warning; stdout and JSON rows equal the run without the repo key. Also the loose-project prompt end to end (D268) and an origin outside `ProjectPath` (D274 identity). Planted: switch folded before the gate → deny run requests (red); gate line on stdout → stdout differs (red). Size 0.
  files: crates/pin-toolkit/tests/follow_gate.rs · verify: TT s68_ && OPT0 · check: `grep -q 'fn s68_' crates/pin-toolkit/tests/follow_gate.rs` · depends: Fork B
- [x] V1e1a.T38: S69 (a)–(c) (VD71). A second wiremock stands for `gitlab.com`: (a) one request to the primary, none to `gitlab.com`, note `… remote reads to gitlab.com are not allowed`, no warning; (b) `[hosts."gitlab.com"] kind = "gitlab"`, `remote-reads = true` → request without `PRIVATE-TOKEN`; (c) primary `remote-reads = false` → no Files API request. Core lookups unchanged in every variant. Property `resolution_hosts_allowed` (N4's property moved to T7c, review L4). Planted: skip the host test → (a) gitlab.com request (red). Size 0.
  files: crates/pin-toolkit/tests/{follow_gate.rs,fixtures/remote-read-hosts/**} · verify: TT s69_ && TT resolution_hosts_allowed && OPT0 · check: `grep -q 'fn s69_' crates/pin-toolkit/tests/follow_gate.rs` · depends: T37
- [x] V1e1a.T39: S70 and PT-C34 (k), (l) (row 91; PD69–PD71). S70 (a)–(f) with `api-includes` (`gitlab.com` primary, `remote-read-paths`, Dedicated via `GITLAB_URI`, CI, `acme-evil/x`); (k) Files API 301 → one request, note `project moved`; control: a pinned `component:` ref-resolution 301 is followed (D71); (l) `acme/../evil/x`, `acme/./x`, `acme//x`, `acme/%2E%2E/evil/x`, `acme/%2Fevil` → no request, note `invalid project path`, no `evil` path in the log. Planted: follow redirects → (k) second request (red); normalise before sending → (l) request (red). Size 0.
  files: crates/pin-toolkit/tests/{follow_gate.rs,fixtures/shared-primary/**} · verify: TT s70_ && TT ptc34_ && OPT0 · check: `grep -q 'fn ptc34_k' crates/pin-toolkit/tests/follow_gate.rs` · depends: T38
- [x] V1e1a.T40: Row 70 (S47's half without sources; VD59). Followed `teama/ci-lib` (from `gitlab.example.com`) names `project: teama/shared` and `component: other.example.com/g/p/n@1.0`: nested project read from `gitlab.example.com` only; component unreadable, one warning `… its host is not the host of the file that names it`; no request to `other.example.com`; property `file_host_property`: ∀ request for an address written in a followed file, host = file host; S11 (review L5): a nested include label holding a control character (`project: "teama/x\u001b[31m"`) prints escaped (`term::escape`) in rows, notes and warnings, no raw ESC byte in stdout or stderr. Planted: nested include to the run's server (fixture whose run server differs) → request (red); the nested label printed unescaped → raw ESC (red). Size 0.
  files: crates/pin-toolkit/tests/{follow_gate.rs,fixtures/file-host-nested/**} · verify: TT row70_ && TT file_host_property && OPT0 · check: `grep -q 'fn row70_' crates/pin-toolkit/tests/follow_gate.rs` · depends: T39

### Lane A4 — limits, cost, live (`.worktrees/v1e1-a4`; ∥ A1–A3; T41–T42)

- [x] V1e1a.T41: Limits (VD43, VD45, VD15; S10; D504–D506). New `crates/pin-toolkit/tests/follow_limits.rs`: 151 included files → 150 requests, one warning `include limit 150 reached: 1 include(s) not read, first <label>`; the same corpus with two stub latency orders → byte-equal outputs and equal request sets; a followed file with 10 000 nested `local:` entries → 150 requests, one warning; one file named by two includes → one request; a delayed stub → max in-flight ≤ `concurrency`; a nested chain of depth 150 (64 KiB files) → each file requested once, run < 5 s. Planted: no memo → two requests (red); reserve slots at fetch completion → latency orders differ (red). Size 0.
  files: crates/pin-toolkit/tests/follow_limits.rs · verify: TT follow_limits && OPT0 · check: `grep -q 'fn limit_150' crates/pin-toolkit/tests/follow_limits.rs` · depends: Fork B
- [x] V1e1a.T42: Live and RSS (carry-over). `tests/live.rs` gains `live_follow_api` (`#[ignore]`; runs only with `PIN_CI_LIVE=1` and `PIN_CI_LIVE_GITLAB_PROJECT`; reads one file, asserts a row; not gating); RSS after (review M4, M6): T0's command, plus `budget_memory.rs`'s new `#[ignore]` `pass_peak_memory_follow_heavy` (150 followed files × 64 KiB through `MemFiles` + `Followed`) run the same way; heap peak and VmHWM of both → `<review dir>/rss-after.md` with the margin to BA (stop and report if the dense case is > 10 % worse, or the follow-heavy heap peak exceeds 10 × the followed bytes). Size 0.
  files: crates/pin-toolkit/tests/live.rs, crates/pin-gitlab-ci/tests/budget_memory.rs (new ignored test) · verify: TT live_follow_api (skips without env) && `cargo test -p pin-gitlab-ci --release --test budget_memory -- --include-ignored --nocapture pass_peak_memory` && OPT0 · check: `grep -q 'fn live_follow_api' crates/pin-toolkit/tests/live.rs` · depends: T41
- [x] V1e1a.T29w (T42's stop condition, M-FOLLOW; D565): the follow-heavy case peaked at 26.7 × the followed bytes (realistic, 260.7 MB heap / 317.7 MB VmHWM) and 33.3 × (dense, 327.3 / 408.9 MB) at fd070785 (the plan's bound: 10 ×). Massif (one model's peak, realistic, 259 MB): each followed file's YAML tree 116 MB (entries 45, sequence items 24, strings 33, paths 14), its `Value` 64 MB, the merged pipeline's copies 27 MB, job scopes and occurrences 27 MB, texts 10 MB; the first model is dropped to its uses before the second, so the peak is one model's. Fix: `yaml::tree` shrinks each closed mapping, sequence and tag argument list to its length (a 1-item sequence held 4 slots of 144 bytes). Measured (release, `pass_peak_memory_follow_heavy`): realistic 230.3 MB heap / 287.4 MB VmHWM (23.6 ×), dense 269.6 / 355.8 MB (27.4 ×); `pass_peak_memory_hostile_at_cap` heap equal or lower for every shape (flat 457 → 418 MB, matrix 330 → 288, deepchain 224 → 182; fanout 537.6 → 536.6, still over 500 MB: the separate regression, fix-v1e1a-gaps); `pass_peak_memory_dense_services_file` 3 037.1 MB heap both. 10 × is not reachable without a design change (D565): with no tree at all a followed file would still cost ≈ 14 ×. `FOLLOW_HEAP`/`FOLLOW_RSS` lowered to 265 / 330 MB (measurement + ~15 %). RED: `closed_collections_hold_no_spare_capacity` (pin-core `yaml::tree`). No snapshot changed; paths and the D558 budget unchanged.
  files: crates/pin-core/src/yaml/tree.rs, crates/pin-gitlab-ci/tests/budget_memory.rs · verify: `cargo test -p pin-core --features yaml --lib yaml::` && `cargo test -p pin-gitlab-ci --release --test budget_memory -- --include-ignored --nocapture pass_peak_memory_follow_heavy` · depends: T42

**Join B** (orchestrator): merge A1–A4; GATE, DRIFT; remove worktrees, branches, target dirs.

### Serial close

- [ ] V1e1a.T43: ACCEPTANCE SWEEP. Re-plant every §E/§G.2 plant (one at a time, named filter only), see it red, revert; GATE, NIX, DRIFT, LEGS, BUILDS, OPT0, SPEC0; no `build-up: V1e1a.` marker; visibility (D507): `pub(crate) fn admit`, `pub(crate) async fn gitlab_file`, `pub(crate) async fn file_raw` present and `grep -rln 'file_raw(' crates/*/src` lists only `gitlab/files_api.rs` and `run/remote.rs`; every scenario test of `follow_{api,guard,gate,limits}.rs` calls `assert_no_marker` (per file: count of `assert_no_marker(` ≥ count of test fns); §E and §G.2 boxes ticked; log `<review dir>/acceptance-1.md` with each box. Size 0.
  files: docs/plans/v1e1a-follow-api.md (boxes) · verify: as listed · check: `! grep -q '^|.*\[ \]' docs/plans/v1e1a-follow-api.md && grep -q '^|.*\[x\]' docs/plans/v1e1a-follow-api.md` · depends: Join B
- [ ] V1e1a.T44: README. "Behaviour changes" for V1e-1a (row-82 text, S40 warning, row 45b's skip of followed definitions, the include-limit summary, the three keys, `--api-includes`), `follow`/`api-includes`/`send-followed-text` lines in "Remote reads" and the key table (anchors via `scripts/check-readme-anchors.sh`); the Leak guard section stays M-H's. RED: `readme_behaviour_changes_v1e1a` in `tests/readme_keys.rs`. Size 0 (docs).
  files: README.md, crates/pin-toolkit/tests/readme_keys.rs · verify: TT readme_ && `bash scripts/check-readme-anchors.sh` && OPT0 · check: `grep -q 'V1e-1a' README.md` · depends: T43
- [ ] V1e1a.T45: CLOSE-OUT. Main spec: decision rows D441–D470 and D501–D513 as built; §14.1 "V1e-1a close-out" (carry-overs to V1e-1b/c and V1e-2, shared YAML path prefixes instead of a path per node (T29o, D558: the path budget stays the bound), S42's default variant to V1e-2 (D511); deviations: `External::Refused`, `Plugin::external_ok`, `remote_reads: RemoteReads` instead of a raw map, the D442 texts, `Plugin::externals`' `Scope` and `Want.pos` (D504, D506), `ProjectFiles::followed_ids` (D508), the crate-private read API (D507), the limit and warning summaries (D504, D505), row 45b's skip in 1a (D503)); V spec §15.1 row 11 "V1e-1a built"; outline §1 ticked; SPEC0 ends. Size 0.
  files: docs/superpowers/specs/{2026-11-09-pin-toolkit-design.md,2026-11-12-variable-resolution-design.md}, docs/plans/v1e1-outline.md · verify: `git diff --stat "$BA" -- docs/superpowers` · check: `grep -q 'V1e-1a close-out' docs/superpowers/specs/2026-11-09-pin-toolkit-design.md` · depends: T44
- [ ] V1e1a.T46: FINAL REVIEW (Opus, read-only; scratch repo under `.tmp/`; verdict `<review dir>/final-review-1.md`). Fixes T46a… with spot checks. Size 0.
  files: — · verify: verdict approve · check: — · depends: T45

## Design notes (not router tasks; read first)

### §A Motivation

**A.1 Requirement.** V §15.1 row 11: follow `project:`/`component:` includes over the GitLab API so that variable uses whose definitions or readers live in another project are decided on the real files; every such read is opt-in (`api-includes`, VD66), gated per host (§9.11, VD71), never redirected (VD76), path-checked (VD75); text from followed files reaches a registry only when trusted or under `send-followed-text` (VD47), and no output prints it for a group not looked up (VD62). V1e-1a is the part of row 11 without `sources` (V1e-1b) and cases D/E (V1e-1c).

**A.2 Touch points at BA** (T0 corrects line numbers in place):
- pin-core: `files.rs:14` `ProjectFile`, `:35` `ProjectFiles`, `:224` `Overlay`; `origin.rs:16` `FileId`, `:113` `Part`, `:139` `Leaf`, `:156` `Use`, `:168` `Failed`; `plugin.rs:341` `ProjectEnv`, `:361` `Plugin`, `:402` `parse_use`, `:411` `location`; `run.rs:799` `Ctx`, `:879` `trusted_destination`, `:913` `ask` (the own-path remote read: the pattern for `gitlab_file`); `gitlab.rs:291` `remote_read`, `:319` `project_registry_prefix` (3xx → `Moved`); `net/http.rs:195` `Redirects::Never`; `policy/project_path.rs:16` `ProjectPath`, `:29` `encoded`, `:49` `PathPrefix`, `:75` `RemoteReads` (`:81` `host_allowed`, `:86` `allows`); `policy/remote_gate.rs:23` `REMOTE_READ_SWITCHES`; `run/pass.rs:256` `plan`; `diag.rs:25` `WarnClass`, `:216` `Diagnostics`; `report.rs:436` `ReasonClass::Trust`.
- pin-gitlab-ci: `pipeline/include.rs:13` `IncTarget`, `:252` `render` (D301 text at `:256`); `pipeline/merge.rs:126` `Cause::External`, `:501`; `policy.rs:27` `is_catalog_managed`.
- pin-toolkit: `gate.rs:82` `SWITCH_FIELDS`; `project_env.rs:19` `build`; `config/mod.rs:264` `Effective`, `:717` `remote_reads`; `cli.rs:136` `own_path_api` pair (pattern); `config/env.rs:232`; `show.rs:408`.
- `nix/hm-module.nix:54` `remoteReadSwitches`.
- Plan review additions: pin-core `run/pass/stale.rs:91` `context_rows` (D437; `resolve_use` at `:114`), `:124` `context_row` (`reference` = composed, `:133`), `:169` `failed` (D438; `resolve_use` at `:212`); `share.rs:369` `context` (row-45 text `:380`), `:414` `rule4` (composed entries `:431`), `:542` `rule1`, `:589` `entry`; `run/pass/notes.rs:62` `token_text`, `:126` `notes`; `run/pass/decide.rs:200` `leak_guard` (`g.uses.first()` at `:201`); `run/pass/prescan.rs:25` `again` (walks from `first_read()` until a gap); `run/pass.rs:712` `mod steps` (`#[cfg(test)]`); `term.rs:18` `escape`; `diag.rs` `summary_block`; `policy/anyway.rs:12` `AnywayCase::OutsideRun`; pin-gitlab-ci `tests/budget_memory.rs` `pass_peak_memory_dense_services_file`.
- **Request call sites of the pass** (S12; T0 confirms the list is complete, T30 checks each is guarded): (1) the group lookup after step 4b (`pass.rs` resolve; guarded by `guard::check`, D450); (2) `stale.rs::context_rows` (D501); (3) `stale.rs::failed` (D501). A call site not in this list: stop and report.
- T0 (at BA, crates unchanged up to `daba4e2`): every §A.3 line found; every number above checked, four corrected in place (`Effective` 312→264, `build` 21→19, `render` 251→252, `project_registry_prefix` 318→319). Call sites confirmed: `resolve_use(` in production code only at `pass.rs:361`, `:376` (resolve, (1)), `stale.rs:114` ((2)), `stale.rs:212` ((3)). The other requests of the pass carry no use text, hence no followed text: `per_file` (`pass.rs:596` `p.resolve`, over the targets of `i.files.run_files()` only, `scans` `pass.rs:633`; `Followed` delegates `run_files` to the base, T11) and the own-path derivation (`prescan.rs:15`, `:39` `own_registry_path`; `decide_use` → `Ctx::decide_at` → `whose` → `derived`/`ask`, a request for the run's own project only).
A.2 verified at BA

**A.3 Grep list (T0 runs at BA; every line must be found):**
```
grep -n 'pub struct ProjectFile' crates/pin-core/src/files.rs
grep -n 'pub struct ProjectEnv' crates/pin-core/src/plugin.rs
grep -n 'pub async fn trusted_destination' crates/pin-core/src/run.rs
grep -n 'pub(crate) fn remote_read' crates/pin-core/src/gitlab.rs
grep -n 'pub fn allows' crates/pin-core/src/policy/project_path.rs
grep -n 'pub const REMOTE_READ_SWITCHES' crates/pin-core/src/policy/remote_gate.rs
grep -n 'dissolve::step4a' crates/pin-core/src/run/pass.rs
grep -n 'is not followed in this version' crates/pin-gitlab-ci/src/pipeline/include.rs
grep -rn 'is not followed in this version' crates/*/tests crates/pin-gitlab-ci/src
grep -n 'remoteReadSwitches' nix/hm-module.nix
grep -n 'pub fn remote_reads' crates/pin-toolkit/src/config/mod.rs
grep -rln 'include:' crates/pin-toolkit/tests/fixtures
grep -rn 'fn auth_for' crates/pin-core/src
grep -rn 'struct UseAt' crates/pin-core/src
grep -rn 'resolve_use(' crates/pin-core/src/run
grep -n 'fn context_rows\|fn failed' crates/pin-core/src/run/pass/stale.rs
grep -n 'fn leak_guard' crates/pin-core/src/run/pass/decide.rs
grep -n 'fn context<\|fn rule4\|fn entry' crates/pin-core/src/share.rs
grep -n 'fn again' crates/pin-core/src/run/pass/prescan.rs
grep -rn 'fn summary_block' crates/pin-core/src
grep -rn 'in_run' crates/pin-core/src crates/pin-gitlab-ci/src
grep -rn 'fn host_key\|fn normalise_host' crates/pin-core/src
grep -n 'pass_peak_memory_dense_services_file' crates/pin-gitlab-ci/tests/budget_memory.rs
```

**A.4 `in_run` consumers** (review M8; D509: a followed file behaves as a context file except where a row says *changed*; T0 confirms line by line; a consumer not listed: stop and report):

| Consumer at BA | Effect on a followed file | Decision |
|---|---|---|
| `run/pass/route.rs:51` (route only when every splice is in a run file) | no route through a followed file | as context (S8) |
| `run/pass/merge.rs:53` (run files only) | no merged edit in a followed file | as context (S8) |
| `run/pass/dissolve.rs:39–148` (`dissolvable`, `sites`: run-file uses and sites only) | never dissolved at a followed site | as context; case C blocked by D503 (no `OutsideRun` tag) |
| `run/pass/rows.rs:39–300` (rows for run files only) | no row for a followed file | as context; texts per D502 (T24) |
| `run/pass/notes.rs:151`, `:203` (notes for run-file uses not looked up) | no note at a followed site | as context; texts per D502 (T24b) |
| `run/pass/stale.rs:101`, `:221` (D437, D438 for `!in_run` files) | would look up and print followed text | **changed**: D501 (T23b), D502 (T24b) |
| `run/pass/decide.rs:164` → `share.rs:370` `context` (row 45, case C tag) | would say `not in this run's files` and tag case C | **changed**: row 45b, class `outside`, no tag, D503 (T26b) |
| `run.rs:1770`, `:4410` (constructions with `in_run: true`) | — | unchanged |
| `files.rs`, `test_support.rs` (contract, `Overlay`) | `Overlay` ignores non-run ids | as context (D468; T11, T13) |
| pin-gitlab-ci `pipeline/load.rs:23`, `:103` (the model copies `in_run`) | followed models have `in_run = false` | as context |
| pin-gitlab-ci `pipeline/mod.rs:409` (a pipeline needs a run-file model) | a followed file alone never makes a pipeline | as context |

T0 (at BA): every consumer above confirmed at its line (`rows.rs` :39, :150, :154, :300; `share.rs:370` through `Scene::in_run`, `share.rs:147`; `files.rs:163` `MemFiles::all`). No other consumer: the remaining `in_run` hits are tests (`share.rs:873`, `:885`; pin-gitlab-ci `pipeline/mod.rs:1626`, `load.rs:123`; pin-toolkit `project_files.rs:439`, `:1127`) and the construction of repository reads in pin-toolkit `project_files.rs:276` (`in_run: false`).

**A.5 T0 inventory (at BA).**
- `summary_block` (`diag.rs:128`; printed by pin-toolkit `stderr.rs::tail` at `default` and above): header `pin-toolkit: summary: <S> skipped, <U> unresolved, <W> warning` (W = 1) or `… <W> warnings` (W ≠ 1); per-class lines `pin-toolkit: summary: <class>: <k> skipped[, <m> unresolved] (<explanation>)[: <sites>]`, one per row `ReasonClass` (rows only, never a warning); then the warnings, each `pin-toolkit: warning: [<file>:<line>: ]<message>` (`diag::line`); then the orphan note `pin-toolkit: summary: note: …`. The block is empty when S + U = 0 with no warning and no orphan. A warning therefore feeds only the header's `<W>`: §F.9 step 2's "per-class `follow` line" does not exist (class lines count rows). With `--no-summary` the warning lines come alone.
- JSON: `warnings[]` (`Report.warnings`, entries `{class, file?, line?, message}`). No JSON field carries a warning count (`summary`, `plugins.<id>.summary`, `projects[].summary` count rows).
- Exit code: `Report::exit_code` (`report.rs:303`) reads file errors, `summary.unresolved` and, with `--check`, pinned + updated; a warning never changes it (D442 holds).
- §G.1 corpora: `grep -rln 'include:' crates/pin-toolkit/tests/fixtures` → `verbose-notes` (`remote.gitlab-ci.yml`: `project: teama/shared-ci`, `file: ci/unread.yml`; `ci/unread.yml`; `.gitlab-ci.yml`) and `drift` (`ci-variables-component.yml`: `component: $CI_SERVER_FQDN/g/p/name@1.2.0`; `ci-variables.yml` matches only in a comment), plus §G.1's `const` shapes.
- Include labels at BA (`include.rs:94`, `:116`–`:130`): `remote:<url>` (a `remote:` map and a bare `http(s)://` string), `template:<name>`, a component as written, a project `<p>[@<ref>]:<file>`. §F.9 names `http://`/`https://` as the not-followed prefixes, but BA labels a remote include `remote:…`: `base_view` uses `template:` and `remote:` (T0b deviation).
- T15 literals: `variables_groups.rs` holds none. Not in §Invariants' list: pin-gitlab-ci `src/pipeline/mod.rs:1422` (`entry_uses_not_gated`, a component include, `ends_with("is not followed in this version")`) turns red at T15 (reported to main; main decides before T15).
- Repo schema (T6): `crates/pin-toolkit/schemas/repo.schema.json` (global keys: `crates/pin-toolkit/schemas/global.schema.json`). Run driver and stderr module (T7): `crates/pin-toolkit/src/lib.rs` (the run's settle, `:499`–`:514`) and `crates/pin-toolkit/src/stderr.rs` (`tail`).
- `host_key`: `crates/pin-core/src/registry_host.rs:147` (`pub fn host_key(s: &str) -> Option<String>`; `RemoteReads::paths_of` uses it). `RemoteReads` already derives `Default` at BA (`project_path.rs:74`): T1a's `project_path.rs` change is void.
- RSS baseline (review M6): `<review dir>/rss-base.md`: heap peak 2992.3 MB, VmHWM 2403.7 MB (6.59 s, 1 398 103 rows).

### §B Approach

**B.1 Data flow.** `pass::plan` → `follow::phase` (rounds: `p.externals(&followed, env, scope)` with `Scope::Run`, then `Scope::Followed(fresh ids)` → new wants sorted by `(pos, label)` → `admit` and slot reservation (serial) → `ctx.gitlab_file` (concurrent) → `p.external_ok` → `Followed::insert` (sorted order)) → every later step runs over `&Followed` (the model merges followed files like local includes; their sites carry external ids) → step 3 parses once → step 4a → `guard::check` (step 4b) → resolve → stale lookups (guarded, D501) → rows (report rule through `guard::shown`, D502) → the toolkit prints diagnostics and the L5 warning.

**B.2 Why a phase before the model.** `externals` needs only the include graph; one model rebuild per round would cost a full model per nesting level. The phase calls `externals` per round over the files inserted in the previous round only (`Scope::Followed`, D506), so the phase parses each followed file once, and the model is built once over the final file set (plus BA's `prescan::again`, which also scans followed files, D508).

**B.3 Lane file ownership** (exclusive; Lane 0 touches every shared file first):

| Lane | Files |
|---|---|
| 0 | pin-core `follow.rs` (new), `lib.rs`, `origin.rs`, `files.rs`, `plugin.rs`, `test_support.rs`, `run.rs`, `run/remote.rs` (new), `policy/decide.rs`, `policy/project_path.rs`, `run/pass.rs`, `run/pass/{follow,guard}.rs` (new); pin-gitlab-ci `lib.rs`, `pipeline/mod.rs`, `pipeline/external.rs` (new); pin-toolkit `project_files.rs`, `tests/follow_base.rs` (new) |
| K | pin-core `keys.rs`, `policy/remote_gate.rs`; pin-toolkit `src/config/*`, `cli.rs`, `gate.rs`, `show.rs`, `projects.rs`, `project_env.rs`, run driver + stderr module, repo schema, `tests/drift.rs` (additions), `README.md` (key table); `nix/hm-module.nix` |
| F | pin-core `follow.rs`, `gitlab.rs` (`mod` line), `gitlab/files_api.rs` (new), `run/remote.rs`, `run.rs` (warning cap, T12b), `run/pass/follow.rs`, `run/pass/fake.rs`, `run/pass/prescan.rs` (T13b); `files.rs` moved to Lane 0 with T11 |
| P | pin-gitlab-ci `src/pipeline/{include,merge,load,external,budget}.rs`, `src/lib.rs`, `src/policy.rs` (visibility), `tests/{externals,pipeline,pass_flow}.rs`; pin-toolkit `tests/{verbosity,variables_anyway_families,variables_groups}.rs` (T15 literals only) |
| G | pin-core `run/pass/{guard,rows,decide,stale,notes}.rs`, `share.rs`, `report.rs` |
| A1–A4 | one test file each (`follow_api.rs` A1, after T27/T28; `follow_guard.rs` A2; `follow_gate.rs` A3; `follow_limits.rs` + `live.rs` + pin-gitlab-ci `tests/budget_memory.rs` A4) and their fixture dirs; `tests/support/mod.rs` is written by T27 only and read by all |

### §C Decisions (D441–D470; plan review: D501–D513, rows amended in place are marked "review")

| # | Choice | Rationale | Rejected alternative, why |
|---|---|---|---|
| D441 | Split V1e-1 into a (read path + guard), b (sources URLs, `api-sources`), c (cases D, E) | the guard must merge with the first followed text; ≈ 110 tasks do not fit one branch | read path without guard first: not mergeable (leak) |
| D442 | Keys-off output = BA except: row-82 text for `project:`/`component:` includes; S40's warning for `remote:`/`template:` includes of pipelines meeting VD55; three `config show` default lines; new `--help` flags. `base_view` (§F.9) maps these back structurally (review H4: the human line and the summary counts it feeds, the JSON `warnings[]` entry and count fields as values), and `base_view_removes_only_listed` proves it exact; goldens frozen at T0b | the spec mandates these texts (rows 63, 82; P §9.9 `config show`); a code map is reviewable and exact | byte-equal: contradicts the spec; re-recording goldens: loses the BA anchor |
| D443 | `Admitted` capability: private fields, constructed only by `follow::admit`; `Ctx::gitlab_file(&Admitted)` | S1 enforced by rustc (`compile_fail` doctests with positive twins) and by visibility (review M5, D507) | bool checks at call sites: one missed check is a leak |
| D444 | Order: `Refused(NotFollowed)` → switch → `Refused(Unreadable)` → resolve-set host → §9.11 allowed host → `ProjectPath` parse → path prefix; hosts compared and carried in `host_key` form (review L3, D512) | VD71 "switch tested first"; row 43b lists unknown host as unreadable; matching needs the parsed path (VD75) | host before switch: gives a host reason to a user who never turned reads on (planted) |
| D445 | `External::Refused(Refusal)` beside `Project` (§5.3 has only `Project`) | the plugin states VD46/VD51/VD59 refusals; pin-core keeps switch-first, warnings and texts in one place | plugin-side warnings: pin-core owns diagnostics (D216) |
| D446 | External ids `FileId(EXTERNAL_BASE + n)`, `EXTERNAL_BASE = 1 << 31`; followed text = a leaf whose site is on an external id | generic, O(1), no new field in `Site` | ids after `first_read`: collide with later `get`s |
| D447 | `Ctx` gets the `Diagnostics` handle (D216); the phase warns `follow` once per (label, text); `is not read` notes stay A3 notes (D422) | one note per text, no duplicate; D216 named this milestone | phase notes too: duplicates A3 notes |
| D448 | `send-followed-text` in `Policy` (D38), sent hosts recorded in `Ctx`, the L5 warning printed by the toolkit at end of run | policy goes through `Ctx`; the toolkit owns stderr | a `ProjectEnv` field: `ProjectEnv` carries no policy (P §9.2) |
| D449 | `a host named in <label>` ⇔ the composed bytes of the first `/`-segment intersect a followed leaf and the segment equals the location host (ASCII case-insensitive, port included) | generic over every plugin whose location host is written first | a `Plugin::host_span` hook: trait growth for one text |
| D450 | Guard after `dissolve::step4a` over the final groups; applies to a group whose uses **all** hold followed text (otherwise the representative carries none: review M1, the representative is the first use without followed text, VD47, which `decide::leak_guard` picks from T23 on; BA took the first use); a group already skipped keeps its reason | VG6 is about requests carrying followed text; "guard after every other skip" (§10) | guard every group with any followed use: skips lookups that send no followed text |
| D451 | Files API URL per §F.4; `pct` local (RFC 3986 unreserved kept) | CARGO0; one small pure helper with tests | `url`/`percent-encoding` crate: new dependency |
| D452 | Body cap 1 MiB before UTF-8 decode; non-UTF-8 → `could not be read (not UTF-8)` | VD54; YAML is UTF-8 | lossy decode: alters followed text |
| D453 | Failure tails: `HTTP <code>`, transport text, `too large`; hints appended `; bind it in <global config path>` and `; the job token reads only public, internal or allowlisted projects` | V §5.4 texts, one parenthesis | a second warning line: two warnings per include |
| D454 | `api-includes` prompt line `read included files of other projects through the GitLab Files API`; `hosts` = resolve set ∩ allowed hosts | M-R carry-over (each switch gets a row and a hosts fn) | listing all allowed hosts: the prompt would name hosts no include uses |
| D455 | CLI pairs `--follow/--no-follow`, `--api-includes/--no-api-includes`, `--send-followed-text/--no-send-followed-text` | PD64 supersedes presence-only flags | presence-only: contradicts PD64 |
| D456 | `ProjectEnv`: manual `Default` with `follow: true`; `remote_reads: RemoteReads` (the M-C matcher); `api_sources`, `sources` land in V1e-1b | "settings land with their first reader"; `..Default::default()` keeps meaning "defaults" | derived `Default`: every existing test would mean `follow = false` |
| D457 | `follow = false`: `externals` is not called; every external include kind gets row 43c, no warning | S24 "no warning"; the user's switch is the most specific cause | keep row 63 for `template:`: a warning the user turned off |
| D458 | VD55 computed in the plugin per pipeline; the phase runs before the model | the plugin knows `$` targets and run-file definitions | pin-core heuristic: no GitLab words in pin-core |
| D459 | Component alternatives in order; a 404 tries the next, any other failure ends the want | GitLab's own lookup order; a 403/5xx must not make us read a different file than GitLab | fall back on every failure |
| D460 | `Plugin::external_ok(text)` (default `Ok`) for the format budget (VD54 nodes) | the node budget is format-specific; the phase still owns warnings | parse in pin-core: layering |
| D461 | Rounds ≤ 151 and `externals` parses ≤ 1 + 150, checked in release (review M4, D506); the test-only `steps::tick` per want proves linearity | hostile nesting must terminate; a `cfg(test)` budget bounds nothing at runtime | unbounded loop; a `debug_assert`: absent in release |
| D462 | One memo per run keyed `(host, project, ref-as-sent, file)`; requests under the pass semaphore | VD43 one read per file; VD15 concurrency | per-pass memo: two plugins could read twice |
| D463 | Include labels unchanged from BA; followed sites named `<project>[@<ref>]:<file>:<line>` (VD42) | GOLD0; VD42 | new labels: keys-off drift |
| D464 | Catalog version text: `include <label> could not be read (<v> is a catalog version, not a ref)` | VD46 names the rule, not the text | §L L2 |
| D465 | A `project:` include without `ref:` is read at `ref=HEAD`; label without `@` | V1c carry-over; V §6.1 | default-branch lookup: an extra API call |
| D466 | `"external": true` serialized only when true | keys-off JSON unchanged | always serialize: JSON drift |
| D467 | S40's warning `include <label> is not followed in this version; variable uses of this pipeline are skipped` once per label, only for pipelines meeting VD55 | nothing is skipped elsewhere | warn for every remote include: noise |
| D468 | Followed files: `in_run = false`, `Overlay` ignores non-run ids, property `followed_never_written` | S8 | a write guard only: a second path could forget it |
| D469 | M-R N1: deny entries apply against the raw canonical root without identity | main spec §14.1 M-R residual | keep skipping: a deny entry silently ignored |
| D470 | Acceptance asserts literal rows, no new snapshots (SNAP0 strict) | snapshots of new behaviour are rubber-stamped by `INSTA_UPDATE` | snapshot per scenario |
| D501 | Stale-pin lookups (D437 `context_rows`, D438 `failed`) obey the guard: a use sited in a followed file gets no lookup and no row; a use whose composed text holds followed text is looked up only for a trusted destination or under `send-followed-text` (an untrusted host recorded for L5); otherwise no request, and the row it has without the lookup, printed per D502 | VG6 covers every request carrying followed text, not only groups (review H1; main: same rule as a group); followed files are "never given rows" (V §6.8) | guard groups only: a context file holding `image: evil.example.com/x:$T@sha256:<d>  # 1` exfiltrates without opt-in |
| D502 | One printing rule, `guard::shown`: a use sited in a followed file → `<label>:<line>`, no text; a composed text holding followed text in an output of a group not looked up → the use site as written; else BA's text. Used by rows, the `policy` debug line, rule-1 and rule-4 reasons, A3 notes and stale rows | VD62 binds every printer (review H2); one function is reviewable | a fix per printer: the next printer forgets |
| D503 | Row 45b in V1e-1a as the conservative half: a followed definition (edit site on an external id) gives `$X is defined in <label>, an external include (read only)`, class `outside`, no `AnywayCase` tag; V1e-1c's case D pins it | at BA `share::context` tags every `!in_run` site as case C, so the case-C key would pin a followed definition (review H3); D410 keeps case D inert until 1c | leave row 45b to 1c: 1a would pin under the wrong key; class `follow`: P §10.6 gives it to unread includes, `outside` is "not in this run's files" |
| D504 | Deterministic limit: `Want.pos` = include position; per round and alternative stage, wants sorted by `(pos, label)`, admitted and given request slots serially, fetched concurrently, inserted in that order; only requests count (a key already reserved and every refusal take no slot); at the limit every remaining want is recorded `could not be read (include limit 150 reached)` without a request, the phase stops, and one warning `include limit 150 reached: <n> include(s) not read, first <label>` | VD43: completion order must not change results; one warning per limited label is unbounded (review M3) | limit checked at fetch completion: order-dependent; a warning per label: up to 100 000 |
| D505 | At most 50 distinct `follow` warnings per pass; the rest are counted and one `<n> more follow warning(s) not shown; each skipped use names its include` ends the phase | main: warnings bounded and summarised (M3); every skipped use still carries its reason | uncapped: a hostile file floods stderr; a silent cap hides the drop |
| D506 | `Plugin::externals(files, env, scope)`: `Scope::Run` in round 0 (run-file includes, VD55), then `Scope::Followed(ids)` (only the files inserted in the previous round); release-checked bounds: requests ≤ 150, parses ≤ 1 + 150, rounds ≤ 151 | each followed file parsed once by the phase: linear (review M4) | re-walk every followed file per round: ≈ 11 000 parses for a 150-deep chain; a plugin-side cache: state across projects |
| D507 | `follow::admit`, `Ctx::gitlab_file`, `GitLabClient::file_raw` are `pub(crate)`; `file_raw(` is called only from `run/remote.rs`; every `compile_fail` doctest has a positive twin | a `pub admit` with a caller-built `ProjectEnv` mints `Admitted`, a `pub file_raw` skips it; a compile_fail passes on any error (review M5) | a sealed trait: more code, same guarantee |
| D508 | `ProjectFiles::followed_ids()` (default empty; `Followed` lists its ids); `prescan::again` scans them after the run ids; `Followed` delegates `first_read` | VD60 "any file of the pass"; `again` stops at the first id gap, below `EXTERNAL_BASE` (review M7) | ids after `first_read`: rejected in D446 |
| D509 | `in_run` consumers: a followed file behaves as a context file except D501, D502, D503; §A.4 decides each consumer, T0 confirms | `in_run = false` gives followed files every context-file path (review M8) | a third file kind threaded through 13 files for three differences |
| D510 | `GitLabCi::external_ok` parses the file; a YAML error becomes `invalid YAML at line <l>[, under <key path>]`, never the parser's message | the phase turns it into the S28 variant's unreadable warning; the parser's message may quote a value (review M9) | the loader's `Cause::Parse(m)`: a row, no warning, a value in `m` |
| D511 | Coverage moves: S42's default variant to V1e-2 (its `<local>` is a local-copy failure, never `no local copy`); PT-C22's two switches are `api-includes` (1a) and `api-sources` (1b), `follow` is P §9.6's; S46's guard × derived-path half in 1a (A2), its `sources` half in 1b | V1e-1a reads no local copy (R8); row 11 names PT-C22's two switches (review L1) | S42 default in 1a: needs V1e-2's local sources |
| D512 | `Admitted.host` holds the `host_key` form; the base URL, auth, the memo key and the test override use it; `in_resolve_set` compares `host_key` forms | BA's `normalise_host` keeps `:443`, `host_key` drops it: one form per request (review L3) | the raw string: one host memoised and authorised twice |
| D513 | In a followed file a nested `local:` with a wildcard or `$` is refused (`could not be read (its path uses a wildcard or a variable)`); a want the plugin finds unrecorded while the switch is on reads `could not be read (include limit 150 reached)`, never the `api-includes = false` text | a pattern in another project cannot be expanded without a tree listing; with the switch on the off text is false (review L7) | expand patterns over the API: a request per pattern; the off text: wrong |
| D544 | `execute` shares one `Arc<Diagnostics>` with the run's `Ctx` (D447 wired end to end); `follow_base` checks the S40 warnings each run prints, and a header counting fewer warnings than `base_view` drops fails | the phase's warnings were silently lost and a vacuous mapping hid it (checkpoint H1, sec M1, L2) | a second collector merged at the end: two orders, two counts |
| D545 | Collections nest at most 256 deep (`yaml::MAX_DEPTH`), checked in scan's walker, so scan and the tree both refuse deeper text as a value-free parse error with its line; tree walkers stay recursive, bounded by the cap | the tree walkers recurse per level and every scan `Node` holds its path: 40 KB aborted the process (checkpoint H2); no real CI or values file nests 256 deep | the cap in the tree builder only: a run file then passes scan silently and skips its model without a message; iterative walkers everywhere: many sites for no real file |
| D546 | Past the include limit the phase keeps a count and the first label; it records an at-limit include only for a later alternative; a followed file's wants are decided up to 151, the rest counted | the plugin already reports an unrecorded want as the limit (D513); GitLab expands at most 150 includes per pipeline, so a followed file's 152nd want can never be read (checkpoint M1) | a record per want: millions of entries for 150 hostile files; cap run files too: changes the warnings of the project's own files |
| D547 | A followed file's read looks its credential up with `auth_for_key`, which compares every configured host in `host_key` form; `auth_for` keeps D99's exact `normalise_host` form | the read goes to the `host_key` host (D512): `x:443` is `x` there, and the lookup must agree (security L1); other ports stay distinct | `host_key` inside `auth_for`: changes D99 for every other path (component lookups, own-path API) beyond this finding |
| D548 | `occur.rs` `Deep` walks aliases with one explicit stack in `visit`'s order; no hop cap | its recursion per alias hop was bounded by no cap: a 3000-hop run file aborted the process; the order keeps `seen` and the readers' first-wins exact | a hop cap: a new skip reason for no real file |
| D549 | A value built through aliases nests at most 256 levels (`value::MAX_DEPTH` = `yaml::MAX_DEPTH`), checked at each alias in `value.rs` `Ctx::value` from heights (a merge key's entries join its map); past it a run file exits 2 with `<file>:<line>: invalid YAML: nesting deeper than 256 levels (through aliases)` and a followed file is `could not be read (invalid YAML at line <l>)` | the recursive Value walkers overflowed on 3000 nested aliases (T29e open item); GitLab refuses CI YAML deeper than `max_yaml_depth` (default 100; `Gitlab::Config::Loader::Yaml#load_raw!` → `Gitlab::Utils::DeepSize`, which walks the Psych-loaded object with aliases expanded and merge keys merged), so no valid pipeline is lost on a default instance | iterative walkers everywhere: many sites for no real file; cap at GitLab's 100: an admin may raise `max_yaml_depth` |
| D550 | A reason the gitlab-ci model builds from a node of a followed file (external id) names `<label>:<line>` and the fixed kind of problem, never the node's text (`!reference`, `${…}`, `$[[ … ]]`, typed values and refs, an undefined `extends:` base, a trigger's child path or downstream project); run and context files keep BA's texts. Variable, job and key names and VD42 labels stay | VD62 rev. 5, S7: model texts bypass `guard::shown`; names and labels are what the spec prints (S21) | route model texts through `guard::shown`: the model has no lookup state |
| D551 | `project_env_switch_after_gate` runs `gate::apply` then `build` (deny → off, allow → on) | review M3: the old test set the value by hand | a binary-level test: lib.rs is the other fixer's |
| D552 | VD55 stays per project (Lane P deviation 4): the wants are a superset of per-pipeline wants, so no reader is missed; extra reads and warnings for pipelines that do not meet VD55, sharing the 150 limit (earlier `limit reached` skips, never wrong writes) | equivalent or stricter for correctness; per pipeline needs the roots' include closure in `external.rs` | per pipeline: fewer reads, more code, the downstream clause needs its own analysis |
| D553 | `host_followed`: the first segment equals `host[:port]` of the location (ASCII case-insensitive) | D449's letter; `contains` matched longer hosts | `contains`: wrong host text for exotic segments |
| D554 | A nested `component:` is compared with the file's host in `host_key` form and read on the file's host; an unparseable host never matches | review L4: case and `:443` variants were refused | raw comparison: fail-closed but wrong |
| D555 | `!reference` resolution yields no collection past 256 levels (`value::MAX_DEPTH`): one that would end deeper (first walk or memo hit) is `Broken("!reference resolution nests deeper than 256 levels")`, value-free | resolution deepened values up to 11 × 256 levels and the Value walkers overflowed (T29l); main: fail-safe, value-free, only pathological pipelines | GitLab's limit: none after resolution (its depth check runs before), so this is a deviation past 256 resolved levels; iterative walkers everywhere: many sites |
| D556 | A trigger's printed child path or downstream project is followed text when the scalar it comes from is a followed file's (through `extends` or `!reference` too) or the composed path has a followed leaf; then the value-free texts of D550 print, wherever the trigger is written | spot check 1a H1: the trigger map's first scalar is not where the text comes from (4 leaking shapes) | the first scalar: leaks; value-free for every trigger: loses run texts |
| D557 | `!reference` and `extends` check their limits (10, 11) before descending: a reference with 10 on the chain is `nests more than 10 levels` at once; `hops` walks at most 12 levels, memoising exact counts and lower bounds | spot check 1a H2: per-hop recursion overflowed a 2 MiB stack at 1 000–3 000 hops; outcomes within the limits unchanged, the same texts past them (the 11th reference is named, as GitLab stops there) | iterative walkers: more code; a naive cut memoising 12 fails shorter keys (`extends_long_chain_lower_keys_resolve`) |
| D558 | The YAML walker's nodes hold at most 256 MiB of paths (`yaml::MAX_PATH_BYTES`: steps × `size_of::<PathSeg>()` + key bytes); past it `ScanError` `too large: the key paths of its values exceed 256 MiB` (run file exit 2, followed `could not be read (too large)`); `tree` keeps one copy of the paths | spot check 1a H3: depth × values reached 2.8 GB for 1 MiB at depth 100; main: a budget ≥ 4 × the largest realistic shape (62.1 MB), bounded near 500 MB (473 MB measured) | a segment count: a long key under many values escapes it; shared path prefixes: the real fix, carried over to T45 |
| D559 | README names the `[, under <keys>]` suffix of `could not be read (invalid YAML at line <l>…)` | spot check 1a L1: the text has it | — |
| D565 | M-FOLLOW (T42's stop condition): `yaml::tree` closes each mapping, sequence and tag argument list without spare slots (`shrink_to_fit`), since a file model keeps its tree for the whole pass; `pass_peak_memory_follow_heavy` stays a regression bound (measurement + ~15 %: 265 MB heap, 330 MB VmHWM), not 10 ×. The paths and the D558 budget are unchanged | massif at fd070785, realistic body, one model's peak 259 MB: tree 116 MB (Vec growth slack 30 MB of it), file `Value`s 64 MB, merged pipeline copies 27 MB, scopes and occurrences 27 MB, texts 10 MB. After: 26.7 → 23.6 × realistic, 33.3 → 27.4 × dense; no budget_memory shape worse | dropping a followed file's tree after its `Value` (occur and uses read it: design change; alone ≈ 14 ×); shared path prefixes (T45 carry-over, ≈ −22 MB here, `PathSeg` API); one index for `value::Map` keys (keys held twice) and a shared `Scalar::top`. 10 × needs the first plus `Value` compaction |

### §D Behaviour

- Keys off: no Files API request; `project:`/`component:` includes → `include <label> is not read (no local copy; api-includes = false)` on every variable use of the pipeline (row 82), one `-v` note per text (A3), no warning; `remote:`/`template:` → BA text + S40's warning (D467).
- `follow = false` (key, env, flag): no want, row 43c on every external include, no request, no warning, also with `--api-includes` (S24).
- `--api-includes`: wants per VD55; admission (§F.3); `Note` outcomes give row 91 forms (`remote reads to <host> are not allowed`, `… for <path>`, `invalid project path`, `project moved`) with no warning; `Unreadable` outcomes give row 43b with one warning per (label, text); read files merge like local includes; nested includes only from the file host; a component on another host is refused (row 70).
- Guard (step 4b): a group whose uses all hold followed text is looked up only for a trusted destination or under `send-followed-text`; else row 61 (class `trust`) with the reference as written; `pin.own` never trusts (S52).
- End of run: the L5 warning whenever `send-followed-text` is on.
- `<local>` is always `no local copy` in V1e-1a (local sources: V1e-2).
- Stale-pin lookups (D437, D438): none for a use in a followed file; a use holding followed text is looked up only under the guard's rule, else it keeps its row without the lookup (D501).
- Every printed text of a use goes through `guard::shown` (D502).
- A followed definition: row 45b, class `outside`, never case C (D503); case D (V1e-1c) pins it.
- Limits: ≤ 150 requests in include-position order and one summary warning at the limit (D504); ≤ 50 distinct `follow` warnings plus one summary (D505); a YAML error in a followed file is one value-free unreadable warning (D510).

### §E Scenario coverage

| Scenario/row | Check (task) | Planted violation → red |
|---|---|---|
| S22 / row 43 | `s22_api_includes_reads_once` (T27), `followed_reader_blocks` (T18) | unreadable = empty → `default_reason_row_82` (T15) [ ] |
| S22 default, S63 / row 82 | `s22_default_*` (T31), `default_run_no_files_api_request` (T28) | Files API with switch off → T28 [ ] |
| S23 / row 43b | `s23_*` (T31), `gitlab_file_hint_unbound_404`, `gitlab_file_job_token_hint` (T10) | unreadable = reads nothing → S23 pinned [ ] |
| S24 / row 43c | `s24_*` (T32), `follow_off_reason_row_43c` (T15), `phase_follow_off_asks_nothing` (T12) | fetch under follow=false → T12 [ ] |
| S28 / row 61, VD62 | `s28_*` (T34), `guard_skips_untrusted` (T23), `guarded_row_reference_as_written` (T24) | drop guard → evil request [ ]; print composed → no-marker [ ]; quote in parse error → `parse_use_error_no_followed_value` (T21) + S28 variant [ ] |
| S29 / row 62 | `s29_*` (T35), `guard_trusted_looks_up` (T23) | — (positive control) |
| S30 / row 62, L5 | `s30_*`, `vg6_*` (T36), `l5_warning_*` (T7) | warn only when sent → second run silent [ ] |
| S34 / row 64 | `s34_*` (T33) | — (regression guard) |
| S39 / VD55 | `s39_*` (T32), `wants_need_dollar_or_run_definition` (T17) | fetch for every pipeline [ ] |
| S40 / row 63 | `s40_*` (T32), `template_keeps_d301` (T15), `phase_not_followed_warns_s40_text` (T12) | — |
| S43 (API) / VD54 | `s43_*` (T33), `external_ok_alias_bomb_too_large` (T20) | drop node budget [ ] |
| S44 / row 68, VD56 | `s44_*` (T33), `use_at_external_true_for_followed` (T26) | `$`-only condition [ ] |
| S52 / row 71 | `s52_*` (T35), `guard_pin_own_not_trusted` (T23) | `pin.own` trusted [ ] |
| S68 / row 92 | `s68_*` (T37), `repo_only_api_includes_gated` (T3) | switch folded before gate [ ]; gate line on stdout [ ] |
| S69 (a)–(c) / VD71 | `s69_*`, `resolution_hosts_allowed` (T38), `admit_host_not_allowed` (T8) | skip host test [ ]; resolve-set host allowed (T3) [ ]; host before switch (T8) [ ] |
| S70 / row 91 | `s70_*` (T39), `admit_prefix_segment_bounded` (T8) | — (P's PT-C34 table is the oracle) |
| PT-C34 (k) / VD76 | `ptc34_k*` (T39), `file_raw_301_one_request` (T9) | follow redirect [ ] |
| PT-C34 (l) / VD75 | `ptc34_l*` (T39), `admit_invalid_paths`, `admit_carries_parsed_path` (T8) | match as written, send normalised [ ] |
| row 70 / VD59 | `row70_*`, `file_host_property` (T40), `nested_*` (T19) | nested include to run's server [ ] |
| VG6 | `vg6_*` (T36) | drop guard (T34 plant) |
| VD63 | `request_host_is_location_host` (T25) | parse again with another host rule [ ] |
| S8 never written | `followed_never_written` (T13) | followed file `in_run: true` [ ] |
| S9 tokens | `gitlab_file_token_only_for_bound_host`, `gitlab_file_job_token_only_ci_host`, `gitlab_file_gitlab_token_only_primary` (T10), S69 (b) (T38) | primary token everywhere [ ]; job token everywhere [ ] |
| VD45, VD43, S10 | `phase_limit_150`, `phase_limit_order_independent`, `phase_limit_one_warning`, `phase_warnings_capped`, `phase_chain_parses_once`, `phase_bounds_checked_in_release` (T12b); `limit_150`, memo, latency orders (T41) | no memo [ ]; reserve at fetch completion [ ]; warn per limited label [ ]; pass every followed id each round [ ] |
| PT-C22 (its `api-includes` switch; `api-sources`: V1e-1b, D511) | T3 layer tests; S68 (T37); `follow`'s layers (P §9.6): T2, S24 | — |
| PT-C25 (its reads) | S69, S70 (T38, T39) | — |
| M-R N1, N4, D268, D274 | T7b; `derive_ask_implies_gated_host` (T7c); T37 | `None` host key not gated → T7c [ ] |
| row 45b (the skip; case D: V1e-1c) | `followed_definition_row_45b`, `followed_definition_not_case_c` (T26b), `row45b_*` (T33) | followed definition tagged `OutsideRun` → case-C pin [ ] |
| S12 / VG6 stale paths | `stale_*` (T23b), `vg6_*` over `exfil-stale` (T36) | stale path without the guard → evil request [ ] |
| S7 / VD62 printers | `guarded_*` (T24); `rule4_reason_followed_as_written`, `rule1_entry_followed_site_label_only`, `notes_followed_no_marker`, `stale_row_followed_as_written` (T24b); `markers_four_placements` (T34b); `assert_no_marker` in every A-lane scenario (T43 counts) | rule-4 reason with composed text [ ]; rule-1 entry with the followed literal [ ]; notes token text of a followed site [ ] |
| VD47 representative | `guard_mixed_group_uses_run_text` (T23) | first use regardless [ ] |
| VD60 over followed files | `prescan_again_sees_followed_file` (T13b) | skip `followed_ids` [ ] |
| S28 variant (YAML error) | `external_ok_yaml_error_value_free` (T20), `markers_four_placements` (T34b), S28 variant (T34) | pass the parser's message on [ ] |
| S1 / D507 | doctests with positive twins (T8); T43 visibility greps | — (compile_fail with twin) |
| S4 host form / D512 | `admit_host_key_form` (T8), `gitlab_file_memo_key_is_host_key` (T10) | keep the raw host [ ] |
| S11 escaping | T40's nested label | nested label printed unescaped [ ] |
| D513 (review L7) | `nested_local_pattern_refused` (T19), `unrecorded_with_switch_on_says_limit` (T15) | nested glob followed [ ]; off text with the switch on [ ] |
| D544 (checkpoint H1, sec M1, L2) | `s40_warning_reaches_the_user`, `not_found_include_warns_once`, `include_limit_summaries_reach_the_user` (T29a), `follow_base_goldens` S40 count, `base_view_header_underflow_panics` | detached `Diagnostics` [x]; vacuous `base_view` [x] |
| D545 (checkpoint H2) | `tree_nesting_capped`, `external_ok_deep_nesting_is_error`, `deep_run_file_is_a_parse_error`, `deep_followed_file_is_not_read` (T29b) | no depth cap [x] (stack overflow) |
| D546 (checkpoint M1) | `phase_limit_state_bounded`, `phase_limit_later_alternative_recorded` (T29c) | a record per want past the limit [x] |
| D547 (sec L1) | `gitlab_file_token_for_443_forms`, `auth_for_key_443_equivalent` (T30a) | `auth_for(host_key)` [x] |
| D548 | `alias_chain_run_file` (T29e) | recursion per alias hop [x] (stack overflow) |
| D549 | `alias_nesting_run_file_is_a_parse_error`, `alias_nesting_followed_file_is_not_read`, `external_ok_alias_nesting_is_error`, `alias_nesting_capped`, `merge_chain_not_too_deep` (T29k) | no depth cap through aliases [x] (stack overflow) |
| D555 | `reference_nesting_is_skipped`, `reference_nesting_capped` (T29l) | no depth cap after `!reference` [x] (stack overflow) |
| D556 | `trigger_text_followed_no_marker` (T29m) | first scalar decides [x] (4 shapes leaked) |
| D557 | `reference_and_extends_chains_bounded`, `extends_long_chain_lower_keys_resolve` (T29n) | limit checked after descending [x] (stack overflow); naive cut memoising 12 [x] |
| D558 | `path_budget_refuses_deep_flow`, `path_budget_keeps_realistic`, `external_ok_path_budget_too_large`, `path_budget_run_and_followed`; `path_budget_peak_rss` (ignored) (T29o) | no path budget [x] (2.83 GB) |
| D565 | `closed_collections_hold_no_spare_capacity` (pin-core `yaml::tree`); `pass_peak_memory_follow_heavy` (ignored, release) (T29w) | growth slack kept [x] (capacity 4 for 1 item) |
| S46 (guard half) | `s46_*` (T35) | derived own path treated as trusted [ ] |
| S42 default variant | V1e-2 (D511) | — |
| OPT0, D442 | `follow_base_goldens`, `base_view_maps_d442_forms`, `base_view_removes_only_listed` (T0b), T28 | `base_view` guard at BA (T0b); a `template:` row-82 line mapped → `base_view_maps_d442_forms` [ ] |

### §F Snippets

**F.1 Vocabulary (`crates/pin-core/src/follow.rs`).**
```rust
/// What a plugin asks to read (V §5.3; D445 adds `Refused`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum External {
    /// `file` of `project` on `host` at `git_ref` (`None`: sent as `HEAD`).
    Project { host: String, project: String, git_ref: Option<String>, file: String },
    /// Never read; the plugin knows why (VD46, VD51, VD59).
    Refused(Refusal),
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Refusal {
    /// `remote:`/`template:` (VD51): BA's D301 text, a warning, whatever the switch.
    NotFollowed,
    /// Unreadable once the switch is on (`could not be read (<why>)`).
    Unreadable(String),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Want {
    pub label: String, pub alternatives: Vec<External>, pub in_followed_file: bool,
    /// Include position (file id, byte offset of the include entry); the sort key with `label` (D504).
    pub pos: (FileId, usize),
}
/// What `Plugin::externals` walks (D506).
#[derive(Clone, Copy, Debug)]
pub enum Scope<'a> {
    /// Round 0: the run files' includes (VD55 applies).
    Run,
    /// Later rounds: only the followed files inserted in the previous round.
    Followed(&'a [FileId]),
}
/// A read that passed `admit` (D443, D507): no public constructor; `host` in `host_key` form (D512).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Admitted { host: String, project: ProjectPath, git_ref: Option<String>, file: String }
impl Admitted { pub fn host(&self) -> &str; pub fn project(&self) -> &ProjectPath;
                pub fn git_ref(&self) -> Option<&str>; pub fn file(&self) -> &str; }
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotRead {
    /// `is not read (<tail>)`: a `verbose` note (A3), no warning.
    Note(String),
    /// `could not be read (<tail>)`: one `follow` warning per (label, text).
    Unreadable(String),
    /// D301 text plus S40's warning.
    NotFollowed,
}
```

**F.2 Pass order (`run/pass.rs::plan`).** `let followed = follow::phase(p, ctx, i.env, i.files, &sem).await;` then BA's body with `&followed` in place of `i.files` (prescan, project, again, decide::uses, decide::check, `dissolve::step4a`, **`guard::check`**, notes, scans, resolve, stale, route, merge, guards, post, rows). The semaphore is created before the phase.

**F.3 `admit`.**
```rust
pub(crate) fn admit(env: &ProjectEnv, e: &External) -> Result<Admitted, NotRead> {
    let (host, project, git_ref, file) = match e {
        External::Refused(Refusal::NotFollowed) => return Err(NotRead::NotFollowed),
        _ if !env.api_includes => return Err(NotRead::Note(NOT_READ_OFF.into())),
        External::Refused(Refusal::Unreadable(w)) => return Err(NotRead::Unreadable(w.clone())),
        External::Project { host, project, git_ref, file } => (host, project, git_ref, file),
    };
    if !in_resolve_set(env, host) { return Err(NotRead::Unreadable(unknown_host(host))) } // §6.5 <why>
    if !env.remote_reads.host_allowed(host) { return Err(NotRead::Note(not_allowed(host))) }
    let Some(p) = ProjectPath::parse(project) else { return Err(NotRead::Note(INVALID_PATH.into())) };
    if !env.remote_reads.allows(host, &p) { return Err(NotRead::Note(not_allowed_for(host, &p))) }
    Ok(Admitted { host: host_key(host), project: p, git_ref: git_ref.clone(), file: file.clone() })
}
```
`in_resolve_set(env, h)` = `host_key(h)` ∈ the `host_key` forms of `env.gitlab_primary` ∪ `env.gitlab_hosts` (D99, D512); `host_key` is the function `RemoteReads::host_allowed` uses (T0 names its path); BA's `normalise_host` keeps `:443` and is not used here.

**F.4 Read.**
```rust
pub enum FileRead { Text(String), Moved, Status(u16), TooLarge, NotUtf8, Failed(String) }
impl GitLabClient {
    pub(crate) async fn file_raw(&self, p: &ProjectPath, file: &str, git_ref: Option<&str>) -> FileRead;
}
// URL: format!("{}/projects/{}/repository/files/{}/raw?ref={}",
//              self.base(), p.encoded(), pct(file), git_ref.map_or("HEAD".into(), pct))
fn pct(s: &str) -> String; // keep [A-Za-z0-9-._~], else %XX per byte
impl Ctx {
    pub(crate) async fn gitlab_file(&self, a: &Admitted) -> Result<Arc<str>, NotRead>;
}
// Ctx fields: diag: Option<Arc<Diagnostics>>, warned: Mutex<BTreeSet<(String, String)>> (≤ 50, D505), overflow: AtomicUsize,
// followed_sent: Mutex<BTreeSet<String>>,
// files: Mutex<HashMap<(String, String, String, String), Arc<OnceCell<Result<Arc<str>, NotRead>>>>>
```
Client: `GitLabClient::remote_read(self.gitlab_base(host), token, job, tls)` with `(token, job) = self.env.gitlab.auth_for(host).into_parts()`, `.with_net(..)`, `.with_limits(..)` — as `Ctx::ask` (run.rs ~l.913).

**F.5 Phase.**
```text
phase(p, ctx, env, files, sem):                    // T12; the limit, caps and bounds: T12b
  f = Followed::new(files)
  if !env.follow: return f
  scope = Scope::Run; keys = {}; requests = 0; parses = 0; stopped = false; limited = []
  for round in 0..=150:                            // release-checked (D506)
    parses += max(1, |scope|); if parses > 1 + 150: break
    open = sort_by_key((pos, label), p.externals(&f, env, scope) − decided (label + alternatives))
    if stopped: for w in open: rec(w.alternatives[0], Err(could not be read (LIMIT))); limited += w
                break                              // the last round's fresh files, enumerated once (D513)
    if open.is_empty(): break
    fresh = []
    for stage in 0..:                              // alternative `stage` of each open want
      batch = []
      for w in open (sorted, serial):              // decisions and slot reservation (D504)
        e = w.alternatives[stage]
        match admit(env, e):
          Err(NotFollowed)   → warn(w.label, S40_TAIL); close w                 // nothing recorded
          Err(Note(t))       → rec(e, Err(is not read (t))); close w
          Err(Unreadable(t)) → rec(e, Err(could not be read (t))); warn; close w
          Ok(a) if keys ∋ a or requests < 150 → if keys.insert(a): requests += 1; batch += (w, e, a)
          Ok(_)              → stopped = true; rec(e, Err(could not be read (LIMIT))); limited += w; close w
      results = join_all(batch.map(|(_, _, a)| ctx.gitlab_file(a)) under sem)   // concurrent; tick per want
      for ((w, e, _), r) in zip(batch, results):   // serial, in sorted order
        Ok(text) → match p.external_ok(&text) {
                     Ok → fresh += rec(e, Ok(text)); Err(m) → rec(e, Err(could not be read (m))); warn }; close w
        Err(Unreadable(t)) if t starts "HTTP 404" and stage + 1 < |w.alternatives| → rec(e, Err(could not be read (t)))  // stays open
        Err(x) → rec(e, Err(..)); warn if Unreadable; close w
      if open.is_empty(): break
    scope = Scope::Followed(fresh)
  if limited ≠ []: warn once: limit_summary(|limited|, limited[0].label)   // one warning (D504)
  ctx.flush_follow_overflow()                      // D505's summary, if warnings were dropped
  return f
```
Plugin side (T15): over a want's alternatives, the first `files.external(e)` with `Ok` is read; else the last `Err` tail; none recorded → `!env.follow` → `FollowOff`; `Refused(NotFollowed)` → `NotFollowed`; `!env.api_includes` → the row-82 tail; else the LIMIT tail (D513). `warn` = `ctx.warn_follow_once(label, text)`: deduplicated per (label, text), ≤ 50 distinct per pass, the rest counted for `flush_follow_overflow` (D505).

**F.6 Texts** (constants in `follow.rs` from T1a under the names given; the guard text lives in `guard.rs` (T23), row 45b's in `share.rs` (T26b), `yaml_error` in pin-gitlab-ci (T20); user-visible, pinned literally in tests; router checks grep a constant's name where it is used, review L2).
- `NOT_READ_OFF` = `no local copy; api-includes = false` → `include <label> is not read (no local copy; api-includes = false)` (row 82)
- `not_allowed(h)` = `no local copy; remote reads to <h> are not allowed`; `not_allowed_for(h, p)` = `… are not allowed for <p>` (row 91)
- `INVALID_PATH` = `no local copy; invalid project path`; `MOVED` = `no local copy; project moved` (VD75, VD76)
- `LIMIT` = `include limit 150 reached` (VD45); `limit_summary(n, first)` = `include limit 150 reached: <n> include(s) not read, first <label>` (D504); `overflow_summary(n)` = `<n> more follow warning(s) not shown; each skipped use names its include` (D505); `OTHER_HOST` = `its host is not the host of the file that names it` (VD59); `PATTERN` = `its path uses a wildcard or a variable` (D513); `TOO_LARGE` = `too large` (VD54); `catalog_version(v)` (D464); `NOT_UTF8` = `not UTF-8` (D452); `yaml_error(l, path)` = `invalid YAML at line <l>[, under <key path>]` (D510)
- unknown host: the `<why>` §6.5/C3 already emits (T8 reuses that function's text)
- hints (D453): `HINT_BIND` = `bind it in <global config path>`, `HINT_JOB_TOKEN` = `the job token reads only public, internal or allowlisted projects`
- `S40_TAIL` (S40): `include <label> is not followed in this version; variable uses of this pipeline are skipped`
- `FOLLOW_OFF` (row 43c): `include <label> is not followed (follow = false)`
- row 45b (`share.rs`, D503): `$X is defined in <label>, an external include (read only)`
- guard (row 61; `guard.rs`): `text from <label> would be sent to <host>, which is not a trusted registry (leak guard; allow with trusted-registries, or send-followed-text to send anyway)`; `<host>` ∈ {host, `an unknown host`, `a host named in <label>`}
- L5: `L5_SENT` = `send-followed-text is on: text from followed files was sent to <hosts>` / `L5_NONE_SENT` = `send-followed-text is on: text from followed files may be sent to registries that are not trusted (none was sent in this run)`
- `GATE_PROMPT` (D454): `read included files of other projects through the GitLab Files API`

**F.7 Guard.**
```rust
pub(super) fn followed(c: &Composed) -> Option<FileId>;          // first leaf with at.file.is_external()
pub(super) fn host_followed(c: &Composed, l: &Location) -> bool;  // D449
pub(super) async fn check<P: Plugin>(p: &P, ctx: &Ctx, project: &Project<P::Target>,
    states: &[UseState], parsed: &[Option<P::Parsed>], groups: Vec<GroupPlan>,
    files: &dyn ProjectFiles) -> Vec<GroupPlan>;
```
```text
for g in groups not skipped:
  fs = [followed(value(k)) for k in g.uses]
  if any(f is None for f in fs): continue                  // D450: the representative carries no followed text
  rep = first use by (file order, line); label = files.file(fs[rep]).display
  loc = p.location(parsed[rep])                            // the one parse (VD63)
  ok = loc.is_some_and(|l| ctx.trusted_destination(l).await || ctx.send_followed_text())
  if ok && !trusted: ctx.record_followed_sent(l.host)
  if !ok: g.skip(Trust, guard_text(label, host_desc(loc, host_followed)))
```
```rust
/// D502: what any printer may show of a use (rows, debug, rule-1/rule-4 reasons, notes, stale rows).
pub(crate) enum Shown { Text(String), AsWritten(String), SiteOnly(String) }
pub(crate) fn shown<T>(u: &Use<T>, files: &dyn ProjectFiles, looked_up: bool) -> Shown;
// u.at.file.is_external()                       → SiteOnly("<label>:<line>")
// !looked_up && followed(value(u)).is_some()    → AsWritten(the use site's text as written)
// otherwise                                     → Text(BA's text)
```
```text
decide::leak_guard (review M1): rep = first u in g.uses with followed(value(u)) == None, else g.uses[0]
stale (D501), per use u in context_rows / failed:
  if u.at.file.is_external(): continue                        // no lookup, no row
  if followed(value(u)).is_some():
    ok = loc.is_some_and(|l| ctx.trusted_destination(l).await || ctx.send_followed_text())
    if !ok: keep the row u has without the lookup (printed through shown); continue
    if !trusted: ctx.record_followed_sent(l.host)
  BA's lookup and row
```

**F.8 Plugin and env.**
```rust
fn externals(&self, _files: &dyn ProjectFiles, _env: &ProjectEnv, _scope: Scope<'_>) -> Vec<Want> { vec![] }
// ProjectFiles (D508): fn followed_ids(&self) -> Vec<FileId> { vec![] }
fn external_ok(&self, _text: &str) -> Result<(), String> { Ok(()) }
pub struct ProjectEnv { /* BA fields */ pub follow: bool, pub api_includes: bool, pub remote_reads: RemoteReads }
impl Default for ProjectEnv { /* BA defaults; follow: true */ }
```

**F.9 `base_view` (`tests/follow_base.rs`; D442 as code).**
```rust
/// One captured run: exit code, stdout, stderr, parsed JSON (for `--json`), the sorted stub request log.
fn base_view(out: &Out) -> Out {
    // 1. Row 82 back to BA: `include <L> is not read (no local copy; api-includes = false)` → `include <L> is not followed
    //    in this version`, only when <L> does not start with `template:`, `http://`, `https://` (those never get row 82);
    //    in human text and in JSON string values.
    // 2. S40's warning, only for <L> starting with `template:`, `http://`, `https://`
    //    (`include <L> is not followed in this version; variable uses of this pipeline are skipped`):
    //    human: drop its line in the warning list and decrement every summary count it fed (the header `… <N> warning(s)`
    //    and the per-class `follow` line, in `summary_block`'s forms recorded by T0; a line whose count reaches 0 is dropped);
    //    JSON: drop `warnings[]` entries whose `message` has that form and decrement every count field T0 lists.
    // 3. Drop `config show` lines whose key is `plugins.gitlab-ci.follow`, `plugins.gitlab-ci.api-includes`,
    //    `send-followed-text`, and `--help` lines of the six new flags.
    // Nothing else: exit code and request log pass unchanged; every rule is a literal pattern (no regex wider than the
    // label); JSON is mapped as a value, never as text.
}
// T0b tests (review H4):
// base_view_identity_at_base: ∀ BA output: base_view(out) == out (no BA line or entry matches a D442 form).
// base_view_maps_d442_forms: synthetic post-change outputs (human and JSON; one and two S40 warnings; singular and plural
//   headers) map to the BA output they were derived from; a `template:` label with the row-82 tail is NOT mapped.
// base_view_removes_only_listed (exactness): BA output + each listed delta → base_view = BA output; near misses (an S40
//   tail on a `project:` label, another warning, another `config show` key, a row-82 tail on a `remote:` label) survive
//   byte for byte.
```

### §G Test data

**G.1 Corpora (T0 lists; T0b goldens).** Every `crates/pin-toolkit/tests/fixtures/*` directory with an `include:` (at BA at least `verbose-notes`, `drift`), plus `const` shapes: S22 (`include: {project: teama/ci-lib, file: build.yml}`, app defines `TAG`, `image: …/app:$TAG`), S24 (same), S39 (external include, no `$` target, no run-file definition), S40 (`include: {template: Security/SAST.gitlab-ci.yml}` + `image: $REG/x`), S44 (`GO_IMAGE` defined, `include: {project: teama/ci-templates, file: go.yml}`), S28 (`include: {project: teama/ci-lib, file: vars.yml}`, `image: evil.example.com/x:$T-1`), a component include with `~latest`, a `remote:` include.

**G.1b A-lane fixtures and the marker rule** (D502, T27; review H2). Every A-lane fixture's followed bodies carry `glpat-secret::` in at least one value that no lookup of that scenario sends (a definition read by a guarded use, or an unused definition), and every scenario test calls `assert_no_marker` on every run (T43 counts the calls). Plan-review fixtures: `follow-markers` (T34b: the four placements, followed definition, followed use-site literal, rule-4 conflict, YAML error), `exfil-stale` (T36: D437 context file and D438 failed use), `anyway-followed` (T33: row 45b), `exfil-derived-path` (T35: S46's guard half), the follow-heavy memory case (T42).

**G.2 Security checklist** (S1–S12 × check × plant; T43 ticks each):

| Invariant | Check | Plant | Seen |
|---|---|---|---|
| S1 | `admitted_has_no_public_constructor`, `admit_is_crate_private` with positive twins (T8); T9/T10 take `&Admitted`; T43 visibility greps (D507) | — (compile_fail with twin) | — |
| S2 | `admit_*` (T8), S69 (a)/(c), S70, PT-C34 (l), T28 | host before switch; resolve-set host allowed; Files API with switch off | [ ] |
| S3 | `file_raw_301_one_request` (T9), PT-C34 (k) | D71 client | [ ] |
| S4 | `admit_carries_parsed_path`, `admit_host_key_form` (T8), PT-C34 (l) | match raw, send normalised; keep the raw host | [ ] |
| S5 | `guard_*` (T23), S28, S52, S46 guard half (T35), VG6 (T36) | drop guard; `pin.own` trusted; first use regardless; derived own path trusted | [ ] |
| S6 | `nested_project_uses_file_host` (T19), `file_host_property` (T40) | nested include to run's server | [ ] |
| S7 | `guarded_*` (T24), T24b's printer tests, T21, `markers_four_placements` (T34b), `assert_no_marker` in every A-lane scenario | print composed; quote in parse error; rule-4 composed; rule-1 followed literal; notes token text | [ ] |
| S8 | `followed_never_written` (T13) | `in_run: true` | [ ] |
| S9 | `gitlab_file_token_only_for_bound_host`, `gitlab_file_job_token_only_ci_host`, `gitlab_file_gitlab_token_only_primary` (T10), S69 (b) | primary token everywhere; job token everywhere | [ ] |
| S10 | `phase_limit_*`, `phase_warnings_capped`, `phase_chain_parses_once`, `phase_bounds_checked_in_release` (T12b); T41 | reserve at fetch completion; warn per limited label; pass every followed id each round | [ ] |
| S11 | T40's escaped nested label | nested label printed unescaped | [ ] |
| S12 | `stale_*` (T23b), `vg6_*` over `exfil-stale` (T36); §A.2 call-site list (T0, T30) | stale path without the guard | [ ] |

**G.3 Lane controls.** A1: the Files API stub serves a file whose job reads nothing → S22's row changes (red). A2: the evil stub registered as trusted → S28 pins (red). A3: `remote-reads = true` on `gitlab.com` in S69 (a) → a request appears (red). A4: concurrency 1 vs 4 → max in-flight changes (red).

### §H Type checking and testing strategy

- **Type checker** (rustc + clippy `-D warnings`, every task): rejects a Files API call without `Admitted` (D443, D507; `compile_fail` doctests with positive twins; `admit`, `gitlab_file`, `file_raw` crate-private), a `ProjectFile` literal without `external` (T1a); `ProjectPath` is the only path type `file_raw` accepts.
- **Units pin-core**: `follow.rs` (admission table), `gitlab/files_api.rs` (wiremock), `run/remote.rs` (wiremock; memo, tokens, hints), `files.rs` (`files_contract` over `Followed`), `run/pass/guard.rs` (hand-built projects), `rows.rs`, `report.rs`, `run/pass/stale.rs` (D501, counting fake `resolve_use`), `share.rs` (D502, D503), `run/pass/notes.rs`, `run/pass/prescan.rs` (D508).
- **Pass level**: `run/pass/follow.rs` with `fake.rs` (rounds, scopes, staged alternatives, limits in two latency orders, warning cap, parse-once chain, release bounds, never written); `run/pass.rs` wiring.
- **Units pin-gitlab-ci**: `tests/externals.rs` with `MemFiles` + `Followed` (D310 inline files): wants, VD55, merge, nesting, budget, reasons, value-free errors.
- **Binary pin-toolkit**: `follow_api.rs`, `follow_guard.rs`, `follow_gate.rs`, `follow_limits.rs` with wiremock GitLab and registries (a second wiremock for `evil.example.com` and for `gitlab.com`); the harness has no terminal, `XDG_STATE_HOME` in the temp HOME.
- **Snapshots/drift**: only `follow_base__*` (T0b, frozen); drift rows added in T6 (DRIFT1).
- **Properties**: `base_view` equality and exactness (T0b), order independence (T12b, T41), each followed file parsed once (T12b), no marker in any output (`assert_no_marker` in every A-lane scenario; T34b), stale lookups guarded (T23b, T36), no Files API request keys-off (T28), switch adds only its kind (T28), VG6 (T36), request host = location host (T25), resolution hosts allowed (T38), file host (T40), never written (T13).
- **Nix**: the HM module evaluates with the new switch (T6; NIX at joins).
- **Live**: `live_follow_api` behind `PIN_CI_LIVE=1` (T42), not gating.

### §J Coverage gap (a human runs these)

- A real `CI_JOB_TOKEN` reading another project's file (job-token allowlist) and a real GitLab answering a transferred project with 301 (stubs imitate both).
- A GitLab under a relative URL root (`https://host/gitlab/api/v4`): the base comes from BA's `gitlab_base`, untested against a real server.
- The `ask` prompt in a real terminal for `api-includes` (the harness has none).
- A real registry receiving followed text under `send-followed-text` (stubs only); README wording of the risk (M-H).
- RSS on a large real monorepo with many followed files (T42 measures the dense synthetic case and a synthetic follow-heavy case only).
- A real GitLab chain with more than 150 includes (the limit and its summary warning, D504, are checked against stubs only).

### §K Risks

- R1 `base_view` masks a real regression (e.g. a `template:` label turned into row 82). Mitigation: literal patterns restricted by label (§F.9), `base_view_identity_at_base` guard, the SECURITY REVIEW reads it, GOLD0 forbids later edits.
- R2 followed text leaks through a path the guard does not cover (debug lines, notes, JSON, warnings). Mitigation: one printing rule, `guard::shown` (D502), used by every printer (T24, T24b); no marker in any output of any A-lane scenario (`assert_no_marker`) and over the four placements (T34b); VD62 units (T21); every request call site listed and guarded (§A.2, D501, S12); reviewers list every printer of `Composed`.
- R3 external id collisions or a followed file treated as a run file. Mitigation: D446 range, `files_contract`, T13.
- R4 the phase adds rounds and memory to every pass. Mitigation: no wants keys-off (VD55, switch), RSS measured (T0, T42).
- R5 gate interplay (repo-only switch, ask/deny) regresses `own-path-api`. Mitigation: existing gate tests unchanged; S68 (T37).
- R6 hostile followed YAML (alias bombs, deep nesting, 150+ includes). Mitigation: 1 MiB cap before parse, node budget, rounds bound, ticks.
- R7 disk: four lanes × target dir. Mitigation: two waves if free space is short (K + F, then P + G).
- R8 scope creep into `sources` (V1e-1b) or cases D/E (V1e-1c). Mitigation: `<local>` fixed to `no local copy`; no `sources` key parsed; D/E keys stay inert (D410); row 45b only skips (D503).
- R9 spec deviations grow with the plan review (`Scope`, `Want.pos`, `followed_ids`, the crate-private read API, the D504/D505/D510/D513 texts). Mitigation: T45 lists each; the new texts are open for main's wording (§L) before T12b, T19, T20.
- R10 Lane G carries 8 tasks over 7 files and two of them (T23b, T24b) touch `stale.rs`. Mitigation: legs G1 T22–T24, G2 T24b–T26b, serial within the lane; Opus high.

### §L Open for main (recommended defaults)

- L1 OPT0 cannot be byte-equal: the spec mandates row-82 text, S40's warning and three `config show` lines. Recommend D442 (`base_view` as the single, reviewed delta; goldens frozen).
- L2 New user texts the spec does not fix: catalog version (D464), `not UTF-8` (D452), hint format (D453), the gate prompt line (D454). Recommend as written.
- L3 `follow = false` on `remote:`/`template:` includes → row 43c instead of row 63 (D457). Recommend yes.
- L4 `--no-send-followed-text` exists as PD64's pair (D455). Recommend yes.
- L5 Round 9 (strict default + narrower override): `send-followed-text` stays global/env/CLI only (P §11.5 forbids group configs from loosening the guard); no per-plugin override. Recommend keep.
- L6 If V1d-3 is squashed into `main`, `BA` becomes that commit and `v1e1` is re-created from it before T0.

**Main's answers (orchestrator, 2026-12-08):** L1 accepted (D442, `base_view` the single reviewed delta). L2 accepted as written (plan review may propose wording). L3 yes. L4 yes. L5 keep (global/env/CLI only; a repository or group can never turn the guard off; a narrower override that only tightens may come later). L6 noted; owner merges with `--ff-only`, so `BA` stays `367b0ab` unless main moves.

**Open for main after the plan review (recommended as written):** L7 new user texts: `limit_summary` (D504), `overflow_summary` and the cap of 50 (D505), `yaml_error` (D510), `PATTERN` (D513). L8 D501 reads main's H1 rule "no request unless `send-followed-text`" as the group rule (trusted destination **or** `send-followed-text`), as "follows the same guard rule as a group" says; if a stale lookup must never go out without `send-followed-text`, even to a trusted registry, T23b drops the trusted branch.

**Main's answers to the review-fix questions (2026-12-08):** L8: the group rule holds for stale lookups too (trusted destination or `send-followed-text`), no stricter special case. L7 texts accepted as written. Direct plan edits are fine (no `amend_plan` in this flow).

### §M Suggested batches

| Batch | Tasks | Agent |
|---|---|---|
| Lane 0 | T0, T0b, T1a, T1b, T1c, T11 | one implementer (sonnet high), serial |
| K1 / K2 | T2–T5 / T6–T7c | sonnet medium |
| F1 / F2 | T8–T10 / T12–T13b | opus high (security-critical) |
| P1 / P2 | T14–T17 / T18–T21 | sonnet high |
| G1 / G2 | T22–T24 / T24b–T26b | opus high (security-critical) |
| Serial | T27, T28 | sonnet high |
| Reviews | T29 (review card), T30 (Opus) | read-only |
| A1, A2, A3, A4 | T31–T33, T34–T36, T37–T40, T41–T42 | sonnet medium (A2, A3: high) |
| Close | T43–T46 | orchestrator + Opus final |

## Plan review resolution

Review: `/home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-12-08-v1e1/plan-review.md` (review-v1e1a-plan, read-only; approve-with-fixes). Applied 2026-12-08 with main's decisions: H1, H2, H4 and M1–M9 as the review suggests (M2: T11 into Lane 0; M3: deterministic order, warnings bounded and summarised; M4: parse once plus release-checked bounds; M5: crate-private read API with doctest twins and greps); H3: row 45b's skip in 1a, case D's pin in 1c; every Low applied.

Effect: 51 → 58 tasks (new T7c, T12b, T13b, T23b, T24b, T26b, T34b; T11 moved to Lane 0), 31 → 37 with production code. Decisions: D441–D470 was full, so new decisions overflow to **D501–D513**, the block after V1e-1c's reservation (outline §6); D442, D443, D444, D450, D461 amended in place.

| Finding | Change | Plan location |
|---|---|---|
| H1 `stale.rs` lookups bypass the guard | Both D437 and D438 paths guarded like a group: no lookup or row for a use in a followed file; a use holding followed text is looked up only for a trusted destination or under `send-followed-text`, else no request and its row cleaned (D501); `stale.rs` in Lane G; request call-site list; S12; E2E plant "stale path without the guard → evil request" | T23b, T36 (`exfil-stale`), T0, T30, §A.2 call sites, §A.4, §B.1, §B.3, §C D501, §D, §E, §F.7, §G.2 S5/S12, §L L8 |
| H2 printers of followed text without owner | One printing rule `guard::shown` (D502); T24 covers rows and debug, T24b rule-1 and rule-4 reasons, notes and stale rows; `share.rs`, `notes.rs`, `stale.rs` in Lane G; `assert_no_marker` on every run of every A-lane scenario (T27 helper, T43 count); `follow-markers` with the four placements; plants rule-4 composed, rule-1 literal, notes token | T24, T24b, T27, T34b, T43, §B.3, §C D502, §E, §F.7, §G.1b, §G.2 S7, §H, §K R2 |
| H3 row 45b in no part | 1a: a followed definition gets row 45b's text, class `outside`, no case-C tag, never pinned (D503); 1c: case D pins it | T26b, T33 (`anyway-followed`), Acceptance, §A.4, §C D503, §D, §E, §F.6; outline §1, §2, §3, §4 |
| H4 `base_view` cannot absorb S40's warning | `base_view` structural: human line plus the summary counts it feeds, JSON `warnings[]` entries and count fields as values (D442 amended); positive tests `base_view_maps_d442_forms` (a `template:` row-82 line not mapped) and `base_view_removes_only_listed` (exactness); T0 records the summary forms and that warnings do not change the exit code | T0, T0b, §C D442, §E, §F.9 |
| M1 representative is the first use | `decide::leak_guard` takes the first use without followed text; plant "first use regardless" (D450 amended) | T23, §C D450, §E, §F.7, §G.2 S5 |
| M2 `Followed` a stub inside the lanes | T11 moved into Lane 0 before Fork A; lane first tasks depend on T11 | T11, Fork A, T2, T8, T12, T14, T22, §B.3, §M |
| M3 limit order-dependent, warnings unbounded | `Want.pos`; wants sorted by `(pos, label)`; staged alternatives; serial admission and slot reservation, concurrent fetch, sorted insert; requests only count; at the limit everything else recorded, one summary warning (D504); ≤ 50 distinct warnings plus one summary (D505); tests for two latency orders and 10 000 nested entries | T1a, T12b, T16, T41, Invariants (S10), §C D504/D505, §D, §E, §F.1, §F.5, §F.6 |
| M4 re-walks every round; bound is test-only | `Plugin::externals(…, Scope)`: each followed file parsed once; release-checked bounds on requests, parses and rounds (D461 amended, D506); 150-deep chain with a linear step budget; follow-heavy RSS case | T1a, T1c, T12, T12b, T19, T41, T42, Invariants, §B.2, §C D461/D506, §F.5, §F.8 |
| M5 S1 overstated | `admit`, `gitlab_file`, `file_raw` `pub(crate)`; compile_fail doctests with positive twins; T43 greps that `file_raw(` is called only from `run/remote.rs` (D443 amended, D507) | T1a, T1b, T8, T9, T43, §C D443/D507, §F.3, §F.4, §G.2 S1, §H |
| M6 RSS command measures cargo | `cargo test -p pin-gitlab-ci --release --test budget_memory -- --include-ignored --nocapture pass_peak_memory_dense_services_file`, heap peak and VmHWM recorded | T0, T42 |
| M7 `prescan::again` never reaches external ids | `ProjectFiles::followed_ids`, `Followed` delegates `first_read`, `prescan::again` scans followed ids (D508) | T11, T13b, §B.2, §B.3, §C D508, §E, §F.8 |
| M8 `in_run` consumers undecided | §A.4 decides each consumer; T0 confirms line by line (D509) | §A.3, §A.4, T0, §C D509 |
| M9 no warning for a followed YAML error | `external_ok` parses; value-free `invalid YAML at line <l>[, under <key path>]` becomes the phase's unreadable warning (D510); T21's loader path defensive | T20, T21, §C D510, §E, §F.6 |
| L1 coverage bookkeeping | S42's default variant to V1e-2, PT-C22 = `api-includes` (1a) + `api-sources` (1b), S46's guard half tested in 1a (D511) | Acceptance, T35, T45, §C D511, §E; outline §3, §4 |
| L2 vacuous or misdirected checks | T0 greps its own `Review files:` line and `A.2 verified at BA`; T43 greps ticked table boxes; §F.6 names the constants; T7 and T10 grep constant names | T0, T7, T10, T43, §F.6 |
| L3 raw host string | `Admitted.host` in `host_key` form, `in_resolve_set` by `host_key` (D512) | T8, T10, §C D444/D512, §F.1, §F.3 |
| L4 N4 in a test-only lane | moved to Lane K as RED property T7c | T7c, T38, §E |
| L5 invariants | S10, S11, S12 added; S9 variants tested | Invariants, T10, T40, §G.2 |
| L6 lanes skip `follow_base` | the last task of K, F, P, G runs `TT follow_base` | T7c, T13b, T21, T26b |
| L7 nested patterns; unrecorded fallback | nested `local:` with a wildcard or `$` refused; unrecorded with the switch on gives the LIMIT tail (D513) | T15, T19, §C D513, §F.5, §F.6 |
