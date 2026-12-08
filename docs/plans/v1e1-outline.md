# Outline: V1e-1 — following includes and sources over the GitLab API (binding)

Status: draft for main (planner `plan-v1e1`, 2026-12). Source: V spec
`docs/superpowers/specs/2026-11-12-variable-resolution-design.md` §15.1 row 11 and every section it
names; P spec `docs/superpowers/specs/2026-11-12-projects-policy-design.md` §9.6, §9.9–§9.11, §11.5,
§11.6, PD56–PD58, PD64, PD69–PD71; main spec §14.1 carry-overs (V1b, V1c, M-O, M-R, V1d-3 close-outs).
Branch base: `v1d3` at `367b0ab` (V1d-3 close-out; not yet merged into `main`).

## 1. The split

V1e-1 is the first milestone that reads remote files and may send followed text to a registry. It is
too large for one branch (≈ 2 400 production lines, ≈ 110 tasks). Three parts, each mergeable alone,
each keeps "a default run reads no external file" (V §15.1: true until V1e-2).

| Part | Branch | Content | Output | Decisions |
|---|---|---|---|---|
| V1e-1a | `v1e1` (this worktree) | the read path and the leak guard: `follow`, `api-includes`, `send-followed-text`; `Plugin::externals`, `ProjectFile.external`, the follow phase (step 2b), `Ctx::gitlab_file` (Files API, redirects off, `ProjectPath`, host test, budget, memo, hints), the GitLab model merging followed `project:`/`component:` files (labels, nested includes, file host for the run's server, VD55, VD54), the leak guard's followed half (VD47), report rule (VD62), `"external": true` (VD56), L5 warning | following over the API works end to end, opt-in, guarded | D441–D470 |
| V1e-1b | `v1e1b` (from `v1e1` after merge) | `[plugins.gitlab-ci.sources]` (URL entries; S27's repository-layer local-path config error; a global or group local path ignored with a `verbose` note until V1e-2), `api-sources` (switch row, gate, host test on the URL host), VD44, VD74, source order (1) then (4), URL host as file host, repository-layer URL only for wants without `in_followed_file` (VD59, row 73) | sources URLs, opt-in | D471–D485 |
| V1e-1c | `v1e1c` (from `v1e1b` after merge) | resolve-anyway cases D and E (V §5.9; `Failed.as_seen` reserved for case E; `tail_check`'s `as_seen` fixed), E as one more outcome of the use's group, `<local>` reasons (L2), S59, S60, S61 (c); V1d-3 close-out residuals N3, spot N2, X1 | cases D, E built; D410's inert keys become live | D486–D500 |

Why this order: the guard must merge with the first read of followed text (a part that reads and does
not guard is not mergeable); sources URLs only add a source to a working read path; cases D and E pin
uses whose definitions the read path supplies (D) or whose includes it reports unread (E).

## 2. V1e-1a (plan: `docs/plans/v1e1a-follow-api.md`)

1. Settings land with their first reader: `[plugins.gitlab-ci] follow` (group/repo, `PIN_TOOLKIT_FOLLOW`,
   `--follow`/`--no-follow`, default `true`, P §9.6), `api-includes` (every layer, env, CLI pair, gated by
   `[repo-remote-reads]`, P §9.9–§9.10), `send-followed-text` (global, env, CLI pair, P §11.5); one row
   each in `REMOTE_READ_SWITCHES` (only `api-includes`), `SWITCH_FIELDS`, `remoteReadSwitches` (HM).
2. pin-core vocabulary (V §5.3): `External`, `Want`, `ProjectFile.external`, `ProjectFiles::external`,
   `Plugin::externals`; external files get ids of their own range; never run files, never written.
3. The follow phase (V §5.4 step 2b): rounds until no want is new; admission (switch → resolve set →
   allowed host → `ProjectPath` → path prefix) as a capability type; ≤ 150 files; concurrency;
   one `follow` warning per (label, message); D45 and job-token hints.
4. `Ctx::gitlab_file`: Files API `…/repository/files/:path/raw?ref=<ref or HEAD>`, redirects off
   (`project moved`), 1 MiB, memoised per run; credential rules D31/D37/D45.
5. GitLab model: `project:` (file list, no `ref:` → `HEAD`) and `component:` (two template paths) wants,
   VD46 catalog versions, VD55 fetch condition, merge like local includes, nested `local:`/`project:`
   from the file host, nested `component:` on another host unreadable (VD59, row 70), node budget
   (VD54), `remote:`/`template:` still not followed (VD51, row 63, S40's warning).
6. Leak guard followed half (§5.4 step 4b, VD47, VD62, VD63), `a host named in <label>`, report rule,
   L5 end-of-run warning, `pin.own` never trusts (S52).
7. Acceptance: S22, S23, S24, S28, S29, S30, S34, S39, S40, S43 (API variant), S44, S52, S63, S68,
   S69 (a)–(c), S70 (row 91), row 70 (S47's nested-component half), PT-C34 (k)/(l) for `api-includes`.

## 3. V1e-1b and V1e-1c (planned after V1e-1a merges)

V1e-1b acceptance: S27, S46, S47 (incl. (a)), S69's `api-sources` host test (URL host), rows 73, 83,
91 (sources forms), VD44, VD74; planted: repository-layer local path accepted (S27), repository-layer
URL for an `in_followed_file` want (S47 a), sources URL with `api-sources` off (unit equivalent of
S64), projects API on a host only `gitlab-hosts` adds (S46).
V1e-1c acceptance: S59, S60 (all variants), S61 (c); rows 79, 80; planted: resolve anyway after the
guard (S59 b), E matching only the tail's name (S60), a case-E use pinned without its group's other
outcomes (S60 script-reader variant); `Failed.as_seen` property (only case E sets it).

## 4. Ownership of scenarios and rows

| Item | Model-level check | Binary-level owner |
|---|---|---|
| S22, S23, S24, S39, S40, S43 (API), S44, S63; rows 43, 43b, 43c, 63, 64, 68, 82 | V1e-1a units (pin-gitlab-ci `tests/externals.rs`, pin-core follow phase) | V1e-1a lane A1 |
| S28, S29, S30, S34, S52; rows 61, 62, 71; VG6, no-marker, VD62, VD63 | V1e-1a lane G units | V1e-1a lane A2 |
| S68, S69 (a)–(c), S70; rows 91 (include forms), 92; PT-C34 (k), (l) | V1e-1a lane F units | V1e-1a lane A3 |
| row 70 (nested component, other host) | V1e-1a T19 | V1e-1a lane A3 (S47's half without sources) |
| S27, S46, S47, rows 73, 83, 91 (sources forms) | V1e-1b | V1e-1b |
| S59, S60, S61 (c), rows 79, 80 | V1e-1c | V1e-1c |
| S21, S31–S33, S41, S42, S48, S49, S53, S64, row 74 | — | V1e-2 (local sources) |

## 5. Carry-overs

| Carry-over (source) | Part |
|---|---|
| Diagnostics handle in `Ctx` with the first pin-core producer (D216; main spec l.436) | V1e-1a |
| Five V classes without producer (M-O close-out): `follow` gets its producer | V1e-1a (`shared`, `outside`, `unknown-value`, `frozen`: already produced by V1d rows; T44 records) |
| M-R: each new switch adds `REMOTE_READ_SWITCHES`, `SWITCH_FIELDS`, `remoteReadSwitches` rows and a `hosts` function (H = resolve set ∩ §9.11) | V1e-1a (`api-includes`), V1e-1b (`api-sources`) |
| M-R N1: D274's placeholder skips deny entries (apply root-only and other deny entries against the raw canonical root without identity) | V1e-1a (lane K) |
| M-R N4: property "derive `Ask` ⇒ `own_path_hosts ≠ ∅`" (or a `None` host key counts as gated) | V1e-1a (lane A3) |
| M-R: end-to-end loose-project prompt (D268) and identity of an origin outside `ProjectPath` (D274) | V1e-1a (lane A3) |
| V1b: `ProjectFile.external`, `ProjectFiles::external`; D301 replaced for `project:`/`component:`; VD54 for followed files | V1e-1a |
| V1c: `project:` includes without `ref:` (read at `ref=HEAD`) | V1e-1a |
| v1d-outline §5: `UseAt` lacks `"external": true` | V1e-1a (T26) |
| v1d-outline §5: `tail_check` sets `as_seen: Some(c)` (`vars.rs:822`) though V §5.2 reserves it for case E | V1e-1c |
| V1d-3 close-out: S61 (c); cases D, E; `Failed.as_seen` | V1e-1c |
| V1d-3 close-out: the leak guard's followed half | V1e-1a |
| V1d-3 close-out: X1 aliased include `ref` without a row (D426); N3; spot N2 | V1e-1c |
| V1d-3 close-out: RSS margin measurement ("measure before V1e-1"), `budget_memory`/`pass_peak_memory_dense_services_file` `#[ignore]` | V1e-1a (T0 base, T43 after) |
| V1d-3 close-out: T40 quadratic `dissolve::sites` plant (wall time), `#[ignore]` ScanCut tests | not planned (no change; T44 records) |
| D365 downstream `forwarded to downstream <project> (not followed in this version)` | V1f (unchanged) |
| group-layer half of PT-C21 | M-G (unchanged) |

## 6. Decision ranges

V1e-1a D441–D470, V1e-1b D471–D485, V1e-1c D486–D500. A part that runs out asks main for the next
block; numbers are never reused.

## Appendix: V1e-1a plan

Target file: `docs/plans/v1e1a-follow-api.md` (main splits it out; its first line there is `# Plan: v1e1a-follow-api`, followed by the router comment below). Everything from here to the end of this file is that plan.

<!-- task-router plan v1. Edit only checkboxes; change the plan with amend_plan. -->

Request: Plan V1e-1a, part 1 of V1e-1 (`docs/plans/v1e1-outline.md` §2, binding): following `project:` and `component:` includes over the GitLab Files API, opt-in (`api-includes`), and the leak guard's followed half. V spec `docs/superpowers/specs/2026-11-12-variable-resolution-design.md` §5.3, §5.4 steps 2b, 4b, 9, 10, §6.1, §6.8 rows 43–43c, 61–64, 68, 70, 71, 82, 91, 92, VD41–VD47, VD51, VD54–VD56, VD59, VD62, VD63, VD66, VD71, VD75, VD76; P spec `docs/superpowers/specs/2026-11-12-projects-policy-design.md` §9.6, §9.9–§9.11, §11.5, §11.6, PD56–PD58, PD64, PD69–PD71.

Main's brief (2026-12, spawn of the planner):
- Most security-sensitive milestone so far: first remote file read, first followed text that may leave the machine. A SECURITY REVIEW (Opus) runs after the remote-read and leak-guard code, before acceptance.
- Every new remote read is off by default; with no new key the output equals the base on every corpus (OPT0), except the spec-mandated texts of D442, which `base_view` (T0b) states as code (§L L1).
- Network only through fakes or wiremock; live tests behind `PIN_CI_LIVE` only. RED first for every task.
- Disk is tight: lanes use private `CARGO_TARGET_DIR`s and run targeted tests only; the orchestrator runs GATE at joins.

Branch and review status:
- Branch `v1e1` in `/home/pallon/projects/pin-ci-images/.worktrees/v1e1`, from `v1d3` at `BA = 367b0ab` (V1d-3 close-out; outline commit `ccfa76f` on top). V1d-3 is not merged into `main` yet: if the owner squashes it, `BA` becomes that `main` commit and `v1e1` is re-created from it (§L L6); T0 re-runs §A.3 there.
- Review files: `/home/pallon/projects/pin-ci-images/.superpowers/sdd/<date>-v1e1/` (not committed; named at T0).
- Plan review: pending (fresh read-only subagent, AGENTS.md), before T0.

Invariants:
- Environment for every cargo command: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=<T>`. `<T>` is **private per worktree**: `/home/pallon/projects/pin-ci-images/.worktrees/.target-v1e1` (serial work) and `.worktrees/.target-v1e1-<lane>`; never shared. Nix: `export XDG_CACHE_HOME=/home/pallon/projects/pin-ci-images/.tmp/nixcache`.
- Base commit, named, never a `merge-base` (D343): `BA=367b0ab`. Gates run after `git add -N crates docs nix`.
- Two commands per task. `check:` is grep-only (prefix ≤ 100 columns that survives rustfmt). `verify:` is targeted and quoted in the commit body; GATE runs only at joins, at T27 and in the sweep (disk). Abbreviations:
  - V_CORE, V_HELM, V_TK, LEGS, BUILDS, DRIFT, GATE (`bash scripts/gate.sh`): verbatim as in `docs/plans/v1b-pipeline-merge.md` §Invariants. NIX = `bash scripts/nix-check.sh --fallback`.
  - TC `<f>` = `cargo test -p pin-core --all-features -- <f> && cargo clippy -p pin-core --all-targets --all-features -- -D warnings`.
  - TG `<f>` = `INSTA_UPDATE=no cargo test -p pin-gitlab-ci -- <f> && cargo clippy -p pin-gitlab-ci --all-targets -- -D warnings`.
  - TT `<f>` = `INSTA_UPDATE=no cargo test -p pin-toolkit -- <f> && cargo clippy -p pin-toolkit --all-targets -- -D warnings`.
  - SNAP0: `test -z "$(git diff --no-renames --name-only --diff-filter=MD "$BA" -- '*.snap')" && test -z "$(git diff --no-renames --name-only --diff-filter=A "$BA" -- '*.snap' | grep -v 'follow_base__')" && test -z "$(find crates -name '*.snap.new' -not -path '*/target/*')"`. No existing snapshot holds a changed text (planner grep at BA: `include … is not followed in this version` occurs in no `.snap`); acceptance tests assert literal rows with `assert_eq!`, never new snapshots (D470).
  - GOLD0 (every task after T0b): `G=$(git log --format=%H -1 --grep='^V1e1a.T0b:') && test -n "$G" && git diff --quiet "$G" -- 'crates/pin-toolkit/tests/snapshots/follow_base__*' crates/pin-toolkit/tests/follow_base.rs`. T0b's goldens and its `base_view` never change after T0b. If T15 finds a D442 form T0b's `base_view` missed, stop and report (main decides; the change goes to the SECURITY REVIEW, §K R1).
  - DRIFT1: `test -z "$(git diff "$BA" -- crates/pin-toolkit/tests/drift.rs | grep '^-[^-]')"` (drift tests may only gain rows).
  - CARGO0: `git diff --quiet "$BA" -- Cargo.lock '*Cargo.toml'` (reqwest, wiremock, insta exist; percent-encoding is a local helper, D451).
  - SPEC0: `git diff --quiet "$BA" -- docs/superpowers` (until T45).
  - OPT0 = `SNAP0 && DRIFT1 && CARGO0` (and GOLD0 after T0b); every task's `verify:` ends with it.
- One commit per task: `git -c commit.gpgsign=false commit`, message `V1e1a.Tn: <summary>`.
- Lanes: Lane 0 runs serially first. A **Fork** opens lane worktrees `.worktrees/v1e1-<lane>` (branches of the same names) from `v1e1`; each lane owns its files exclusively (§B.3), runs targeted tests only and ends with `TC ''`, `TG ''` or `TT ''` of its own crate(s) (not GATE). A **Join** merges the lanes in the listed order; the orchestrator runs GATE, DRIFT, NIX and removes the lane worktrees, branches and target directories. ≤ 8 tasks per lane, ≤ 6 tasks per implementer (150-request cap; lanes K and P have two legs).
- RED first: every task writes its tests first and sees them fail against a `todo!()`-free stub (a stub returns a wrong but typed value). Guard tests (green at RED) are named `guard`. Commit body: `red seen: <test>: <failure>` and, per planted violation, `planted: <what> -> <test> red seen` naming the test that actually went red.
- Existing tests are preserved. Permitted changes, and only these: T15 replaces the literal `include <label> is not followed in this version` by the row-82 text for `project:`/`component:` labels in `crates/pin-gitlab-ci/src/pipeline/include.rs` (test ~l.620), `crates/pin-gitlab-ci/tests/pipeline.rs` (~l.549, the component line; ~l.541 `template:` stays), `crates/pin-gitlab-ci/tests/pass_flow.rs` (~l.764, F1), `crates/pin-toolkit/tests/verbosity.rs` (~l.997), `crates/pin-toolkit/tests/variables_anyway_families.rs` (~l.360) and any `variables_groups.rs` line T0 finds; T1a adds `external: None` to `ProjectFile` literals (construction only); T2–T4, T6 add `config show` lines, README key-table rows, `repo.schema.json` entries and drift rows for the three new keys. Any other change to an existing expectation: stop and report.
- Network: tests talk only to wiremock or in-process fakes; every base URL points at a stub. Live tests run only with `PIN_CI_LIVE=1` (T42).
- Tests write only under `$CARGO_MANIFEST_DIR/.tmp/`; nothing writes to `/tmp`.
- Layering: pin-core gains generic vocabulary only (`External`, `Want`, `Admitted`, the follow phase, the guard); GitLab words (`project:`, `component:`, template paths, VD46, VD55) stay in pin-gitlab-ci; pin-toolkit turns settings into `ProjectEnv`/`Policy` and prints diagnostics.
- Build-up allowance (D337): `#[cfg_attr(not(test), allow(dead_code))] // build-up: V1e1a.Tn`; T43 checks none is left.
- Size: ≤ 50 production lines per task after rustfmt (tests not counted); over 50 → split with a letter suffix before the commit.
- Hostile input: followed files are untrusted. Every new walk ticks a budget (`run/pass.rs` `mod steps`; pin-gitlab-ci `steps::tick()`): follow rounds (≤ 151), wants per round, nested includes; bodies are capped (1 MiB) before parse; node budget 100 000 (VD54).
- Security invariants (each has a test and a plant, §G.2): **S1** a Files API request exists only for an `Admitted` value (type-checked, D443); **S2** no request when the switch is off, the host is unknown or not allowed, the path is invalid or outside `remote-read-paths`; **S3** no redirect is followed and a 3xx makes exactly one request (PD71); **S4** the request path is built from the parsed `ProjectPath` that was matched (VD75); **S5** a request carrying followed text goes only to a trusted host or under `send-followed-text` (VG6); **S6** an address written in a followed file is requested only from that file's host (VD59); **S7** followed text appears in no output of a group that was not looked up (VD62); **S8** followed files are never written; **S9** a token goes only to the host it is bound to (D31).
- Fix diffs: every review fix task is followed by a spot check of its diff by a fresh read-only subagent before the next task.

## V1e-1a: follow over the GitLab API with the leak guard (≈ 1 250 production lines, ≈ 3 600 test lines; 51 tasks, 31 with production code) (branch: v1e1; depends: v1d3 at BA)

Acceptance:
- S22, S23, S24, S28, S29, S30, S34, S39, S40, S43 (API variant), S44, S52, S63, S68, S69 (a)–(c), S70 (a)–(f); rows 43, 43b, 43c, 61, 62, 63, 64, 68, 70, 71, 82, 91 (include forms), 92; PT-C22 (its two switches `follow`, `api-includes`), PT-C25 (its reads), PT-C34 (k), (l) for `api-includes` — each by the check named in §E.
- Every §E planted violation seen red (box ticked in T43's log).
- Opt-in: SNAP0, DRIFT1, CARGO0 and GOLD0 hold at every commit; `follow_base_goldens` (T0b) and `default_run_no_files_api_request` (T28) hold on every corpus.
- Security invariants S1–S9 each covered by a red-seen plant; SECURITY REVIEW verdict approve (or approve-with-fixes, all fixed).
- GATE, NIX, DRIFT, LEGS, BUILDS green at T43; no build-up marker left.

### Lane 0 — base and scaffold (serial)

- [ ] V1e1a.T0: Base and inventory (no code). Record `BA = 367b0ab` and the review directory in this header; run §A.3's grep list at `BA` and correct §A.2's line numbers in place; list §G.1's corpora (every fixture directory with an `include:`); measure the RSS baseline (carry-over): `command time -v cargo test -p pin-core --all-features --release -- --include-ignored pass_peak_memory_dense_services_file budget_memory` → max RSS into `<review dir>/rss-base.md`. If a §A.2 piece is missing, stop and report. Size 0.
  files: docs/plans/v1e1a-follow-api.md · verify: §A.3 grep list, every line found · check: `grep -q 'BA = 367b0ab' docs/plans/v1e1a-follow-api.md` · depends: —
- [ ] V1e1a.T0b: Keys-off goldens at BASE (test-only, at BA code). New `crates/pin-toolkit/tests/follow_base.rs` (`mod support;`): §G.1's corpora × mode (default, `--no-variables`) × format (human `-v`, `--json`) and `config show`, `--help`: exit code, stdout, stderr and the stub request log (method + path, sorted) → `insta::assert_snapshot!("follow_base__<corpus>_<mode>_<format>", base_view(out))`. `base_view` is D442 as code (§F.9); at BA it changes nothing. RED: none (golden capture); guard `base_view_identity_at_base` (no BA output line matches a D442 form). Size 0.
  files: crates/pin-toolkit/tests/follow_base.rs, crates/pin-toolkit/tests/snapshots/follow_base__*.snap · verify: TT follow_base && OPT0 && `git diff --quiet "$BA" -- crates/*/src` · check: `grep -q 'fn base_view' crates/pin-toolkit/tests/follow_base.rs && ls crates/pin-toolkit/tests/snapshots/ | grep -q '^follow_base__'` · depends: T0
- [ ] V1e1a.T1a: Vocabulary (D445, D446, D456; §F.1, §F.6, §F.8). New `crates/pin-core/src/follow.rs` (`pub mod follow;` in lib.rs): `External`, `Refusal`, `Want`, `Admitted` (private fields, getters), `NotRead`, the §F.6 text constants, `admit` stub returning `Err(NotRead::Note("internal: not admitted".into()))`. `origin.rs`: `FileId::EXTERNAL_BASE = 1 << 31`, `FileId::is_external()`. `files.rs`: `ProjectFile.external: Option<External>` (every literal gains `external: None`: files.rs, test_support.rs, pin-toolkit `project_files.rs`, test literals), `ProjectFiles::external(&self, &External) -> Option<&ProjectFile>` default `None`. `plugin.rs`: `Plugin::externals` (default `vec![]`), `Plugin::external_ok` (default `Ok(())`); `ProjectEnv` gains `follow`, `api_includes`, `remote_reads: RemoteReads` with a manual `Default` (`follow: true`, the rest off/empty; D456). RED (`follow.rs` tests): `external_ord_is_by_host_project_ref_file`, `file_id_external_range` (`FileId(5)` not external, `FileId(EXTERNAL_BASE + 3)` external), `project_env_default_follows`. Stub: derived `Default` (`follow: false`). Size ≈ 45.
  files: crates/pin-core/src/{follow.rs,lib.rs,origin.rs,files.rs,plugin.rs,test_support.rs}, crates/pin-core/src/policy/project_path.rs (`Default` for `RemoteReads` only), crates/pin-toolkit/src/project_files.rs (literal only), test literals · verify: TC follow:: && TC file_id_external && TT project_files && OPT0 · check: `grep -q 'pub enum External' crates/pin-core/src/follow.rs && grep -q 'fn externals' crates/pin-core/src/plugin.rs && grep -q 'pub external: Option<External>' crates/pin-core/src/files.rs` · depends: T0b
- [ ] V1e1a.T1b: Ctx handles (D447, D448; §F.4). New `crates/pin-core/src/run/remote.rs` (`mod remote;` in run.rs): `impl Ctx { pub async fn gitlab_file(&self, a: &Admitted) -> Result<Arc<str>, NotRead> }` stub `Err(NotRead::Unreadable("internal: not built".into()))`. `Ctx` fields + accessors in run.rs: `diag: Option<Arc<Diagnostics>>` with `with_diagnostics`, `warn_follow_once(label, text)` (dedup set `Mutex<BTreeSet<(String, String)>>`), `followed_sent: Mutex<BTreeSet<String>>` with `record_followed_sent`/`followed_sent`, the file memo slot (§F.4). `Policy` (`policy/decide.rs`) gains `send_followed_text: bool`, `with_send_followed_text`; `Ctx::send_followed_text()`. RED (`run.rs` tests): `warn_follow_once_dedups` (two identical calls → one diagnostic of class `follow`), `followed_sent_sorted`, guard `policy_send_followed_text_default_off`. Stub: `warn_follow_once` records nothing. Size ≈ 45.
  files: crates/pin-core/src/run.rs, crates/pin-core/src/run/remote.rs, crates/pin-core/src/policy/decide.rs · verify: TC warn_follow_once && TC followed_sent && OPT0 · check: `grep -q 'pub async fn gitlab_file' crates/pin-core/src/run/remote.rs && grep -q 'fn warn_follow_once' crates/pin-core/src/run.rs` · depends: T1a
- [ ] V1e1a.T1c: Pass and plugin wiring (D450, D458; §F.2, §F.5). `files.rs`: `Followed<'a>` overlay (base + `BTreeMap<External, ProjectFile>`; stub holds nothing; `ProjectFiles` impl delegates). `run/pass.rs`: `mod follow; mod guard;` (new files): `follow::phase(p, ctx, env, files, sem)` stub returns `Followed::new(files)`; `guard::check(p, ctx, project, states, parsed, groups, files)` stub returns `groups` unchanged; `plan()` runs `follow::phase` first and builds everything later over the `Followed` files, and calls `guard::check` after `dissolve::step4a` (§F.2). pin-gitlab-ci: new `crates/pin-gitlab-ci/src/pipeline/external.rs` (`pub(crate) fn wants(..) -> Vec<Want>` stub `vec![]`); `GitLabCi::externals` and `GitLabCi::external_ok` (stub `Ok(())`) delegate. RED (`run/pass.rs` tests): `pass_model_sees_followed_files` (fake plugin whose `externals` yields one want and a phase double that inserts one file → the fake model counts it). Planted: phase called after `p.project` → `pass_model_sees_followed_files` red. Guard: `pass_unchanged_without_wants`. Size ≈ 40.
  files: crates/pin-core/src/files.rs, crates/pin-core/src/run/pass.rs, crates/pin-core/src/run/pass/{follow.rs,guard.rs}, crates/pin-gitlab-ci/src/{lib.rs,pipeline/mod.rs,pipeline/external.rs} · verify: GATE && OPT0 · check: `grep -q 'mod follow;' crates/pin-core/src/run/pass.rs && grep -q 'guard::check' crates/pin-core/src/run/pass.rs && grep -q 'fn externals' crates/pin-gitlab-ci/src/lib.rs` · depends: T1b

**Fork A** (orchestrator): open lanes K, F, P, G from `v1e1` after T1c. Join A order: K, F, P, G.

### Lane K — settings and toolkit (`.worktrees/v1e1-k`; ∥ F, P, G; T2–T7b; legs K1 T2–T5, K2 T6–T7b)

- [ ] V1e1a.T2: `follow` (D455, D456, D457; P §9.6). Registry row `plugins.<id>.follow` (class `L`, layers group + repo; global → config error naming key and layer), env `PIN_TOOLKIT_FOLLOW` (boolean), CLI `--follow`/`--no-follow` (pair, last wins, PD64), default `true`; per-plugin `Effective` `follow`; `config show` `plugins.gitlab-ci.follow = true  # default`. RED (`config/mod.rs` tests): `follow_layers_fold` (repo `false`, env `true` → `true`; `--no-follow` last wins), `follow_global_is_error`, `follow_show_default`. Stub: `follow` always `true`. Size ≈ 40.
  files: crates/pin-core/src/keys.rs (name), crates/pin-toolkit/src/config/{mod.rs,repo.rs,env.rs,schema.rs}, crates/pin-toolkit/src/{cli.rs,show.rs} · verify: TT follow_ && OPT0 · check: `grep -q 'plugins.<id>.follow' crates/pin-core/src/keys.rs` · depends: T1c
- [ ] V1e1a.T3: `api-includes` and its gate rows (D454, D455; P §9.9, §9.10; M-R carry-over). Key `[plugins.gitlab-ci] api-includes` (every file layer), env `PIN_TOOLKIT_API_INCLUDES`, CLI `--api-includes`/`--no-api-includes`, default `false`; `REMOTE_READ_SWITCHES` row (`name: API_INCLUDES`, prompt §F.6), `SWITCH_FIELDS` row (`get`, `off`, `hosts` = resolve set ∩ §9.11 allowed hosts); `config show` line. RED (`gate.rs`, `config/mod.rs` tests): `api_includes_layers_fold`, guard `switch_tables_agree` (existing, now 2 rows), `repo_only_api_includes_gated` (repo `true`, mode `deny` → effective `false` + trust warning), `api_includes_hosts_are_resolve_set_and_allowed`. Stub: `hosts` returns the resolve set. Planted: resolve-set host treated allowed → `api_includes_hosts_are_resolve_set_and_allowed` red. Size ≈ 45.
  files: crates/pin-core/src/{keys.rs,policy/remote_gate.rs}, crates/pin-toolkit/src/config/{mod.rs,global.rs,repo.rs,env.rs,schema.rs}, crates/pin-toolkit/src/{cli.rs,gate.rs,show.rs} · verify: TT api_includes && TT switch_tables && TC remote_gate && OPT0 · check: `grep -q 'API_INCLUDES' crates/pin-core/src/policy/remote_gate.rs && grep -q 'api_includes' crates/pin-toolkit/src/gate.rs` · depends: T2
- [ ] V1e1a.T4: `send-followed-text` (D448, D455; P §11.5, §11.6). Global key (group/repo → config error), env `PIN_TOOLKIT_SEND_FOLLOWED_TEXT`, CLI `--send-followed-text`/`--no-send-followed-text`, default `false`, class `L`; folded into `Policy::with_send_followed_text`; `config show` line. RED: `send_followed_text_global_only`, `send_followed_text_reaches_policy`. Stub: not passed to `Policy`. Size ≈ 35.
  files: crates/pin-core/src/keys.rs, crates/pin-toolkit/src/config/{mod.rs,global.rs,repo.rs,env.rs,schema.rs}, crates/pin-toolkit/src/{cli.rs,show.rs,projects.rs} · verify: TT send_followed_text && OPT0 · check: `grep -q 'SEND_FOLLOWED_TEXT' crates/pin-core/src/keys.rs` · depends: T3
- [ ] V1e1a.T5: `ProjectEnv` from settings (D456; V §5.3, VD71). `project_env::build` fills `follow` (the plugin's effective), `api_includes` (the value **after** the gate: a repository `true` not applied arrives `false`), `remote_reads` (`config::remote_reads(eff, primary)`). RED (`project_env.rs` tests): `project_env_carries_follow_and_switch`, `project_env_switch_after_gate`, `project_env_remote_reads_from_hosts`. Stub: `..Default::default()`. Size ≈ 25.
  files: crates/pin-toolkit/src/{project_env.rs,projects.rs} · verify: TT project_env && OPT0 · check: `grep -q 'api_includes:' crates/pin-toolkit/src/project_env.rs` · depends: T4
- [ ] V1e1a.T6: Nix, schema, README key rows, drift (D454; M-R carry-over). `nix/hm-module.nix` `remoteReadSwitches = [ "own-path-api" "api-includes" ]` and typed options for the three keys as the module does for `own-path-api`; `repo.schema.json` entries; README key-table rows (`tests/readme_keys.rs`); drift rows (additions only, DRIFT1). RED: the drift/readme/schema tests that fail after T2–T4 (named in the commit). Size ≈ 20 (Nix, JSON).
  files: nix/hm-module.nix, the repo schema file T0 names, README.md (key table only), crates/pin-toolkit/tests/drift.rs (additions) · verify: TT drift && TT readme_keys && NIX && OPT0 · check: `grep -q '"api-includes"' nix/hm-module.nix` · depends: T5
- [ ] V1e1a.T7: Diagnostics handle and the L5 warning (D447, D448; V §5.4 step 10; P §11.5). The toolkit passes its one `Diagnostics` to `Ctx::with_diagnostics` (D216 fulfilled); at end of run, with `send-followed-text` on, one `trust` warning (§F.6): hosts recorded → `send-followed-text is on: text from followed files was sent to <h1>, <h2>` (sorted); none → `send-followed-text is on: text from followed files may be sent to registries that are not trusted (none was sent in this run)`. RED (pin-toolkit run-driver tests): `l5_warning_names_sent_hosts`, `l5_warning_when_nothing_sent`, guard `no_l5_warning_when_off`. Planted: warn only when sent → `l5_warning_when_nothing_sent` red. Size ≈ 30.
  files: the run driver and stderr modules T0 names in crates/pin-toolkit/src · verify: TT l5_warning && OPT0 · check: `grep -rq 'none was sent in this run' crates/pin-toolkit/src` · depends: T6
- [ ] V1e1a.T7b: M-R residual N1 (D469; main spec §14.1 M-R residuals). D274's placeholder identity no longer skips deny entries: root-only and other deny entries apply against the raw canonical root when the origin has no `ProjectPath` identity. RED (`policy/remote_gate.rs` tests): `deny_root_entry_applies_without_identity`, `deny_other_entry_applies_without_identity`. Stub: BA behaviour. Size ≈ 20.
  files: crates/pin-core/src/policy/remote_gate.rs · verify: TC remote_gate && TT '' && OPT0 · check: `grep -q 'fn deny_root_entry_applies_without_identity' crates/pin-core/src/policy/remote_gate.rs` · depends: T7

### Lane F — the read path (`.worktrees/v1e1-f`; ∥ K, P, G; T8–T13)

- [ ] V1e1a.T8: Admission (D443, D444, D445; VD71, VD75, PD69, PD70; §F.3). `follow::admit(env, e) -> Result<Admitted, NotRead>` in §F.3's order. RED (`follow.rs` tests): `admit_not_followed_whatever_switch`, `admit_switch_first` (switch off + host not allowed → switch reason), `admit_refused_after_switch`, `admit_unknown_host`, `admit_host_not_allowed`, `admit_invalid_paths` (`acme/../evil/x`, `acme/./x`, `acme//x`, `acme/%2Fevil`, `acme/%2E%2E/evil/x`), `admit_prefix_segment_bounded` (`acme` vs `acme-evil/x`; `ACME/` case-insensitive), `admit_carries_parsed_path`; doctest `compile_fail` `admitted_has_no_public_constructor`. Planted: host test before the switch → `admit_switch_first` red; match the raw string, send a normalised one → `admit_carries_parsed_path` red. Size ≈ 45.
  files: crates/pin-core/src/follow.rs · verify: TC admit_ && `cargo test -p pin-core --all-features --doc follow` && OPT0 · check: `grep -q 'pub fn admit' crates/pin-core/src/follow.rs && grep -q 'fn admit_switch_first' crates/pin-core/src/follow.rs` · depends: T1c
- [ ] V1e1a.T9: Files API request (D451, D452; PD71; §F.4). New `crates/pin-core/src/gitlab/files_api.rs` (`mod files_api;` in gitlab.rs): `GitLabClient::file_raw(&self, p: &ProjectPath, file: &str, git_ref: Option<&str>) -> FileRead`: `GET {base}/projects/{p.encoded()}/repository/files/{pct(file)}/raw?ref={pct(ref)|HEAD}` with this client's token; `is_redirection` → `Moved`; non-2xx → `Status(code)`; body > 1 MiB → `TooLarge`; not UTF-8 → `NotUtf8`; transport → `Failed(transport_error)`. `pct`: RFC 3986 unreserved kept, every other byte `%XX`. RED (wiremock): `file_raw_path_and_ref_encoded` (`templates/a b.yml`, ref `v1/x`), `file_raw_ref_head_when_none`, `file_raw_301_one_request` (same-origin `Location: /api/v4/projects/123/…`; log length 1, with the `remote_read` client), `file_raw_too_large`, `file_raw_not_utf8`. Planted: a D71 client → `file_raw_301_one_request` red. Size ≈ 45.
  files: crates/pin-core/src/gitlab.rs (`mod files_api;` only), crates/pin-core/src/gitlab/files_api.rs · verify: TC file_raw && OPT0 · check: `grep -q 'pub async fn file_raw' crates/pin-core/src/gitlab/files_api.rs` · depends: T8
- [ ] V1e1a.T10: `Ctx::gitlab_file` (D453, D462; D31, D37, D45; §F.4). One `remote_read` client per host from `env.gitlab.auth_for(host)` (token only for its bound host; anonymous otherwise); memo per `(host, project, ref-as-sent, file)` (one request per run); outcome → `Ok(text)`; `Moved` → `Note(MOVED)`; `Status(c)` → `Unreadable("HTTP <c>")` plus, for 401/403/404 from a host with no bound credential, the D45 hint and, with `CI_JOB_TOKEN`, the job-token hint (§F.6); `TooLarge` → `Unreadable("too large")`; `NotUtf8`, `Failed(m)` → `Unreadable(..)`. RED (wiremock, `run/remote.rs` tests): `gitlab_file_memo_one_request`, `gitlab_file_anonymous_without_binding` (no `PRIVATE-TOKEN`), `gitlab_file_token_only_for_bound_host` (S9), `gitlab_file_hint_unbound_404`, `gitlab_file_job_token_hint`, `gitlab_file_moved_is_note`. Planted: the primary's token to every host → `gitlab_file_token_only_for_bound_host` red. Size ≈ 50.
  files: crates/pin-core/src/run/remote.rs · verify: TC gitlab_file && OPT0 · check: `grep -q 'bind it in' crates/pin-core/src/run/remote.rs` · depends: T9
- [ ] V1e1a.T11: `Followed` overlay (D446, D468). Real `Followed`: `insert(e, label, Result<Arc<str>, String>) -> FileId` (an existing key returns its id; new ids `EXTERNAL_BASE + n` in insertion order; `rel` = `display` = label; `in_run = false`; `external = Some(e)`), `external(e)`, `file(id)` for external ids, `count()`; run files, `get`, `glob` = the base's. RED (`files.rs` tests): `followed_contract` (`test_support::files_contract` over a `Followed`), `followed_ids_disjoint_from_reads`, `followed_files_not_run_files`. Stub: T1c's. Size ≈ 40.
  files: crates/pin-core/src/files.rs · verify: TC followed_ && OPT0 · check: `grep -q 'fn followed_contract' crates/pin-core/src/files.rs` · depends: T10
- [ ] V1e1a.T12: The follow phase (D447, D457–D462, D467; V §5.4 step 2b, VD43, VD45; §F.5). `follow::phase` per §F.5. RED (`run/pass/follow.rs` tests; fake plugin from `fake.rs` with `wants`, and a stub file source behind `Ctx`): `phase_follow_off_asks_nothing`, `phase_rounds_until_no_new_want`, `phase_second_alternative_on_404`, `phase_no_fallback_on_403`, `phase_limit_150`, `phase_warns_once_per_label_message`, `phase_notes_not_warned`, `phase_not_followed_warns_s40_text`, `phase_external_ok_err_unreadable`, `phase_budget_bounded`. Planted: fetch although `follow = false` → `phase_follow_off_asks_nothing` red. Size ≈ 50 (split T12b at measurement).
  files: crates/pin-core/src/run/pass/{follow.rs,fake.rs} · verify: TC phase_ && OPT0 · check: `grep -q 'fn phase_limit_150' crates/pin-core/src/run/pass/follow.rs` · depends: T11
- [ ] V1e1a.T13: Followed files are never written (D468; S8; test-only). Pass-level property with the fake plugin: a group whose edit site lies in an external file plans no edit there; `Overlay` ignores edits of external ids; written bytes ⊆ run files. RED: none (guard `followed_never_written`). Planted: `Followed::insert` with `in_run: true` → `followed_never_written` red. Size 0.
  files: crates/pin-core/src/run/pass/follow.rs (tests) · verify: TC followed_never_written && TC '' && OPT0 · check: `grep -q 'fn followed_never_written' crates/pin-core/src/run/pass/follow.rs` · depends: T12

### Lane P — the GitLab model (`.worktrees/v1e1-p`; ∥ K, F, G; T14–T21; legs P1 T14–T17, P2 T18–T21)

- [ ] V1e1a.T14: Include targets by kind (refactor; D463, D465). `IncTarget::External(String)` → `Project { project, git_ref: Option<String>, files: Vec<String> }`, `Component { host, project, name, version }`, `Remote(String)`, `Template(String)`; labels unchanged (BA's label text for every kind). Before/after evidence: `TG include` and `TG pipeline` green before and after with no test edit; GOLD0. Size ≈ 40.
  files: crates/pin-gitlab-ci/src/pipeline/{include.rs,merge.rs} · verify: TG include && TG pipeline && OPT0 · check: `grep -q 'Component {' crates/pin-gitlab-ci/src/pipeline/include.rs` · depends: T1c
- [ ] V1e1a.T15: Reasons from the phase (D442, D457, D467; rows 43b, 43c, 63, 82, 91). `Cause::External` → `Cause::Phase(String)` (the tail the phase stored, rendered `include <label> <tail>`), `Cause::FollowOff` (`… is not followed (follow = false)`, every external kind, D457), `Cause::NotFollowed` (`remote:`/`template:`, BA's D301 text). Lookup per §F.5 "plugin side": alternatives' files in order, the first `Ok` is read, else the last `Err` tail; nothing fetched → `!env.follow` → `FollowOff`, else `Phase(NOT_READ_OFF tail)`. The §Invariants literal changes land here. RED (new `tests/externals.rs`): `default_reason_row_82`, `follow_off_reason_row_43c`, `template_keeps_d301`, `phase_tail_rendered`. Stub: BA texts. Planted: an unreadable include read as empty → `default_reason_row_82` (use pinned) red. Size ≈ 40.
  files: crates/pin-gitlab-ci/src/pipeline/{include.rs,merge.rs}, crates/pin-gitlab-ci/tests/{externals.rs,pipeline.rs,pass_flow.rs}, crates/pin-toolkit/tests/{verbosity.rs,variables_anyway_families.rs,variables_groups.rs} (literals only) · verify: TG externals && TG pipeline && TG pass_flow && TT verbosity && TT follow_base && OPT0 · check: `grep -q 'Cause::FollowOff' crates/pin-gitlab-ci/src/pipeline/include.rs` · depends: T14
- [ ] V1e1a.T16: Wants (D445, D459, D463–D465; V §6.1, VD46, VD51). `external::wants` for run-file includes: `project:` → one want per file (`Project { host: §6.5 server, project, git_ref, file }`; `None` ref read at `HEAD`); `component:` → one want, alternatives `templates/<n>.yml`, `templates/<n>/template.yml` at `version`, host = the reference's; catalog version (`is_catalog_managed`) → `Refused(Unreadable(<D464 text>))`; `remote:`/`template:` → `Refused(NotFollowed)`; a file path `normalize` refuses → `Refused(Unreadable("outside the repository"))`; `in_followed_file = false`. RED (`tests/externals.rs`): `wants_project_file_list_no_ref`, `wants_component_two_paths`, `wants_catalog_version_refused`, `wants_remote_template_not_followed`, `wants_sorted_deterministic`. Stub: `vec![]`. Size ≈ 50.
  files: crates/pin-gitlab-ci/src/pipeline/external.rs, crates/pin-gitlab-ci/src/policy.rs (`is_catalog_managed` visibility only) · verify: TG wants_ && OPT0 · check: `grep -q 'template.yml' crates/pin-gitlab-ci/src/pipeline/external.rs` · depends: T15
- [ ] V1e1a.T17: Fetch condition (D458; VD55, S39, S44). Wants only for pipelines with a target use containing `$` or a variable definition in a run file. RED: `wants_need_dollar_or_run_definition` (S39 shape → none; S44 shape, definition only → want; `$` only → want). Planted: no condition → S39 shape red; `$`-only condition → S44 shape red. Size ≈ 25.
  files: crates/pin-gitlab-ci/src/pipeline/external.rs · verify: TG wants_need && OPT0 · check: `grep -q 'fn wants_need_dollar_or_run_definition' crates/pin-gitlab-ci/tests/externals.rs` · depends: T16
- [ ] V1e1a.T18: Merge followed files (D463; V §6.1, row 43). The loader reads `files.external(&alt)` `Ok(text)` like a local include (definitions, jobs, uses, occurrences; sites on the external id; each include merged after its nested ones, later wins, root last); occurrences and uses name `<label>:<line>`. RED (`tests/externals.rs`, `MemFiles` + `Followed`): `followed_reader_blocks` (S21/S22 shape: `skipped ($TAG is also used at teama/ci-lib:build.yml:7 (script))`), `followed_definition_merged_later_wins`, `followed_sites_external_ids`. Stub: external `Ok` ignored. Size ≈ 45.
  files: crates/pin-gitlab-ci/src/pipeline/{load.rs,merge.rs} · verify: TG followed_ && OPT0 · check: `grep -q 'fn followed_reader_blocks' crates/pin-gitlab-ci/tests/externals.rs` · depends: T17
- [ ] V1e1a.T19: Nested includes and the file host (D445; VD59, row 70). In a followed file: `local:` → `Project` of the same project and ref; `project:` → host = the file's host; `component:` whose host ≠ file host → `Refused(Unreadable(OTHER_HOST))`; `remote:`/`template:` → `Refused(NotFollowed)`; all `in_followed_file = true`. RED: `nested_local_same_project_ref`, `nested_project_uses_file_host`, `nested_component_other_host_refused`. Planted: nested want to the run's server → `nested_project_uses_file_host` red. Size ≈ 35.
  files: crates/pin-gitlab-ci/src/pipeline/external.rs · verify: TG nested_ && OPT0 · check: `grep -q 'OTHER_HOST' crates/pin-gitlab-ci/src/pipeline/external.rs` · depends: T18
- [ ] V1e1a.T20: Node budget (D460; VD54, S43). `GitLabCi::external_ok(text)`: > 1 MiB or > 100 000 nodes after alias and merge-key expansion → `Err("too large")` (budget.rs counter, ticks). RED: `external_ok_alias_bomb_too_large`, guard `external_ok_small_file`. Planted: drop the budget → alias bomb red. Size ≈ 25.
  files: crates/pin-gitlab-ci/src/{lib.rs,pipeline/budget.rs} · verify: TG external_ok && OPT0 · check: `grep -q 'fn external_ok' crates/pin-gitlab-ci/src/lib.rs` · depends: T19
- [ ] V1e1a.T21: Values never quoted from followed files (VD62, r4 L9). `parse_use` errors and YAML errors of a followed file name label, line and key path, never a value: a use whose composed leaves touch an external id gets the value-free form; run-file uses keep BA's text (GOLD0). RED: `parse_use_error_no_followed_value` (marker `glpat-secret::`), `followed_yaml_error_names_label_line` (syntax error on the marker line). Planted: quote the composed text → marker red. Size ≈ 30.
  files: crates/pin-gitlab-ci/src/{lib.rs,pipeline/load.rs} · verify: TG no_followed_value && TG followed_yaml_error && TG '' && OPT0 · check: `grep -q 'fn parse_use_error_no_followed_value' crates/pin-gitlab-ci/tests/externals.rs` · depends: T20

### Lane G — leak guard and report rule (`.worktrees/v1e1-g`; ∥ K, F, P; T22–T26)

- [ ] V1e1a.T22: Followed text (D446, D449; §F.7). `guard::followed(c: &Composed) -> Option<FileId>` (the first leaf on an external id) and `guard::host_followed(c, loc) -> bool`. RED: `followed_none_for_run_text`, `followed_first_external_leaf`, `host_followed_only_for_host_segment`. Stub: `None`/`false`. Size ≈ 35.
  files: crates/pin-core/src/run/pass/guard.rs · verify: TC guard::tests::followed && OPT0 · check: `grep -q 'fn host_followed' crates/pin-core/src/run/pass/guard.rs` · depends: T1c
- [ ] V1e1a.T23: The guard (D450; §5.4 step 4b, VD47, rows 61, 62, 71; §F.7). `guard::check` per §F.7. RED (hand-built projects): `guard_skips_untrusted`, `guard_trusted_looks_up`, `guard_opt_in_records_host`, `guard_unknown_host`, `guard_host_named_in_label`, `guard_mixed_group_uses_run_text`, `guard_pin_own_not_trusted` (S52), `guard_after_other_skips`. Planted: drop the guard → `guard_skips_untrusted` red; `pin.own` trusted → `guard_pin_own_not_trusted` red. Size ≈ 50.
  files: crates/pin-core/src/run/pass/guard.rs · verify: TC guard_ && OPT0 · check: `grep -q 'leak guard; allow with trusted-registries' crates/pin-core/src/run/pass/guard.rs` · depends: T22
- [ ] V1e1a.T24: Report rule (VD62, row 61, §5.4 step 9). Rows of a group not looked up that holds followed text show the reference **as written** at the use site (`evil.example.com/x:$T-1`), never composed text; the `policy` debug line likewise. RED (`rows.rs` tests): `guarded_row_reference_as_written`, `guarded_debug_line_as_written`, guard `looked_up_group_unchanged`. Planted: print the composed text → `guarded_row_reference_as_written` red. Size ≈ 30.
  files: crates/pin-core/src/run/pass/{rows.rs,decide.rs} · verify: TC guarded_ && OPT0 · check: `grep -q 'fn guarded_row_reference_as_written' crates/pin-core/src/run/pass/rows.rs` · depends: T23
- [ ] V1e1a.T25: One parse, one host (VD63; test-only). Property over fake projects: ∀ group, `parse_use` is called once and every request's host = `location(&parsed)`'s host. RED: none (guard `request_host_is_location_host`). Planted: parse again in resolve with a different host rule → red. Size 0.
  files: crates/pin-core/src/run/pass/guard.rs (tests) · verify: TC request_host_is_location_host && OPT0 · check: `grep -q 'fn request_host_is_location_host' crates/pin-core/src/run/pass/guard.rs` · depends: T24
- [ ] V1e1a.T26: `"external": true` (D466; VD56; v1d-outline §5). `UseAt` gains `external: bool`, serialized only when `true` (`skip_serializing_if`), set from `FileId::is_external`. RED (`report.rs` tests): `use_at_external_true_for_followed`, guard `use_at_json_unchanged_for_run_files`. Stub: always `false`. Size ≈ 15.
  files: crates/pin-core/src/report.rs, crates/pin-core/src/run/pass/rows.rs · verify: TC use_at_ && TC '' && OPT0 · check: `grep -q 'pub external: bool' crates/pin-core/src/report.rs` · depends: T25

**Join A** (orchestrator): merge K, F, P, G (conflicts only in `mod` lines, §B.3); GATE, DRIFT, NIX; remove lane worktrees, branches, target dirs.

### Serial after Join A

- [ ] V1e1a.T27: End to end (S22). Fixture `tests/fixtures/follow-api/`, new `crates/pin-toolkit/tests/follow_api.rs`: `--api-includes` with a wiremock GitLab (Files API `teama/ci-lib`, `build.yml`, `ref=HEAD`) → exactly one Files API request and S21's row. Wiring gaps are fixed here (≤ 50 lines; else split). RED: `s22_api_includes_reads_once`. Size ≤ 50.
  files: crates/pin-toolkit/tests/{follow_api.rs,fixtures/follow-api/**}, wiring files the task names · verify: TT s22_ && GATE && OPT0 · check: `grep -q 'fn s22_api_includes_reads_once' crates/pin-toolkit/tests/follow_api.rs` · depends: Join A
- [ ] V1e1a.T28: Opt-in properties (D442; S63, VD66; test-only). `default_run_no_files_api_request`: ∀ §G.1 corpus and E2E fixture, default run → the GitLab stub log equals BA's (`follow_base`) and holds no `/repository/files/`; `switch_adds_only_its_kind`: `--api-includes` adds only Files API requests; `follow_base_goldens` green. RED: none (guards). Planted: Files API with the switch off → `default_run_no_files_api_request` red. Size 0.
  files: crates/pin-toolkit/tests/follow_api.rs · verify: TT default_run_no_files_api_request && TT switch_adds_only && TT follow_base && OPT0 · check: `grep -q 'fn default_run_no_files_api_request' crates/pin-toolkit/tests/follow_api.rs` · depends: T27
- [ ] V1e1a.T29: CHECKPOINT REVIEW (fresh read-only subagent, `review` card; not Opus). Diff `BA..HEAD` against §C, §E, §F; output `<review dir>/checkpoint-1.md`. Fixes as T29a… (RED first, spot check each). Runs ∥ T30. Size 0.
  files: — · verify: review file exists, verdict line · check: — · depends: T28
- [ ] V1e1a.T30: SECURITY REVIEW (Opus card, `model: "anthropic/claude-opus-5-5"`, read-only). Scope: S1–S9; `admit` order; `file_raw`/`gitlab_file` (redirects, encoding, tokens, caps, memo); the phase (limits, warnings, rounds); `Followed` ids; VD59 nesting; guard and report rule; `base_view` (it must hide no leak and no new request); §G.2's plants. Output `<review dir>/security-review-1.md` (approve / approve-with-fixes / reject). Fixes as T30a… (RED first; spot check each by a fresh subagent). Size 0.
  files: — · verify: verdict file · check: — · depends: T28

**Fork B** (orchestrator, after the T29/T30 fixes): test-only lanes A1–A4. Their tests expect no RED of their own: the planted violation is the red; each lane plants its control once (§G.3).

### Lane A1 — following (`.worktrees/v1e1-a1`; ∥ A2–A4; T31–T33)

- [ ] V1e1a.T31: S22 default variant, S63, S23 (rows 43b, 82). Default → no request, row 82, one `-v` note, no warning, summary under `follow`; S23 with `--api-includes`: 404 unbound (D45 hint), 404 bound (no hint), `CI_JOB_TOKEN` (job-token hint), unknown host, `~latest` → one warning each, row 43b. Planted: unreadable = reads nothing → S23 use pinned (red). Size 0.
  files: crates/pin-toolkit/tests/{follow_api.rs,fixtures/follow-unreadable/**} · verify: TT s23_ && TT s22_default && OPT0 · check: `grep -q 'fn s23_' crates/pin-toolkit/tests/follow_api.rs` · depends: Fork B
- [ ] V1e1a.T32: S24, S39, S40 (rows 43c, 63). S24: key, `PIN_TOOLKIT_FOLLOW=false`, `--no-follow` → equal outputs, no request, no warning, also with `--api-includes`; S39: `--api-includes`, no fetch; S40: template include → D301 row + one warning (§F.6 S40 text). Planted: fetch for every pipeline → S39 request red. Size 0.
  files: crates/pin-toolkit/tests/{follow_api.rs,fixtures/{follow-off,no-dollar-no-fetch,template-include}/**} · verify: TT s24_ && TT s39_ && TT s40_ && OPT0 · check: `grep -q 'fn s39_' crates/pin-toolkit/tests/follow_api.rs` · depends: T31
- [ ] V1e1a.T33: S43 (API), S44, S34 (rows 64, 68; VD56). S43: alias bomb from the stub → `too large`, uses skipped, one warning; S44: one request, pinned at `GO_IMAGE`, JSON `uses` holds `teama/ci-templates:go.yml:3` with `"external": true`; default: no request, no row, `-v` note; S34: include-entry component pinned, image variable uses skipped. Planted: `$`-only fetch condition → S44 no fetch (red); no node budget → S43 (red). Size 0.
  files: crates/pin-toolkit/tests/{follow_api.rs,fixtures/{follow-budget,shared-template-consumer-var,include-entry-exempt}/**} · verify: TT s43_ && TT s44_ && TT s34_ && OPT0 · check: `grep -q 'fn s44_' crates/pin-toolkit/tests/follow_api.rs` · depends: T32

### Lane A2 — leak guard (`.worktrees/v1e1-a2`; ∥ A1, A3, A4; T34–T36)

- [ ] V1e1a.T34: S28 (row 61; VD62). New `crates/pin-toolkit/tests/follow_guard.rs`, fixture `exfil-guard` (a second wiremock stands for `evil.example.com` via the registry base-URL override): guard skip at the use site, reference as written, the evil stub gets no request, summary class `trust`; `glpat-secret` in no output (stdout, JSON, stderr at `-vv`); variant `T: "glpat-secret::"` + a second followed file with a YAML error on the marker line → parse skip and unreadable warning naming label, line, key path, no marker. Planted: drop the guard → evil request (red); print composed text → no-marker (red); quote composed text in the parse error → no-marker (red). Size 0.
  files: crates/pin-toolkit/tests/{follow_guard.rs,fixtures/exfil-guard/**} · verify: TT s28_ && OPT0 · check: `grep -q 'fn s28_' crates/pin-toolkit/tests/follow_guard.rs` · depends: Fork B
- [ ] V1e1a.T35: S29, S52 (rows 62, 71). S29: followed component defines `REG`, global `trusted-registries` → pinned, no warning; S52: S28 + repo `pin.own = ["evil.example.com/x"]` → still skipped, no request. Planted: `pin.own` trusted → S52 request (red). Size 0.
  files: crates/pin-toolkit/tests/{follow_guard.rs,fixtures/{trusted-registry,pin-own-guard}/**} · verify: TT s29_ && TT s52_ && OPT0 · check: `grep -q 'fn s52_' crates/pin-toolkit/tests/follow_guard.rs` · depends: T34
- [ ] V1e1a.T36: S30 and VG6 (row 62; L5). S30 via flag, env and global key: lookup runs, one warning naming `evil.example.com`; a second run with nothing untrusted sent → the "none was sent" warning. VG6 over every A2 fixture × {off, on}: ∀ stub request carrying followed text → host trusted or opt-in on. Planted: warn only when sent → second run silent (red). Size 0.
  files: crates/pin-toolkit/tests/{follow_guard.rs,fixtures/send-followed-text/**} · verify: TT s30_ && TT vg6_ && OPT0 · check: `grep -q 'fn vg6_' crates/pin-toolkit/tests/follow_guard.rs` · depends: T35

### Lane A3 — gate and hosts (`.worktrees/v1e1-a3`; ∥ A1, A2, A4; T37–T40)

- [ ] V1e1a.T37: S68 (row 92; M-R carry-overs). New `crates/pin-toolkit/tests/follow_gate.rs`: `api-includes = true` only in the repo file; `allow` (default; `-v` note `… turns on api-includes for gitlab.example.com; applied (repo-remote-reads = allow)`), `--repo-remote-reads deny`, `PIN_TOOLKIT_REPO_REMOTE_READS=ask` (no terminal), each also `--json`: deny/ask → default rows, no request, one trust warning; stdout and JSON rows equal the run without the repo key. Also the loose-project prompt end to end (D268) and an origin outside `ProjectPath` (D274 identity). Planted: switch folded before the gate → deny run requests (red); gate line on stdout → stdout differs (red). Size 0.
  files: crates/pin-toolkit/tests/follow_gate.rs · verify: TT s68_ && OPT0 · check: `grep -q 'fn s68_' crates/pin-toolkit/tests/follow_gate.rs` · depends: Fork B
- [ ] V1e1a.T38: S69 (a)–(c) (VD71; M-R N4). A second wiremock stands for `gitlab.com`: (a) one request to the primary, none to `gitlab.com`, note `… remote reads to gitlab.com are not allowed`, no warning; (b) `[hosts."gitlab.com"] kind = "gitlab"`, `remote-reads = true` → request without `PRIVATE-TOKEN`; (c) primary `remote-reads = false` → no Files API request. Core lookups unchanged in every variant. Properties `resolution_hosts_allowed`, `derive_ask_implies_gated_host` (N4). Planted: skip the host test → (a) gitlab.com request (red). Size 0.
  files: crates/pin-toolkit/tests/{follow_gate.rs,fixtures/remote-read-hosts/**} · verify: TT s69_ && TT resolution_hosts_allowed && OPT0 · check: `grep -q 'fn s69_' crates/pin-toolkit/tests/follow_gate.rs` · depends: T37
- [ ] V1e1a.T39: S70 and PT-C34 (k), (l) (row 91; PD69–PD71). S70 (a)–(f) with `api-includes` (`gitlab.com` primary, `remote-read-paths`, Dedicated via `GITLAB_URI`, CI, `acme-evil/x`); (k) Files API 301 → one request, note `project moved`; control: a pinned `component:` ref-resolution 301 is followed (D71); (l) `acme/../evil/x`, `acme/./x`, `acme//x`, `acme/%2E%2E/evil/x`, `acme/%2Fevil` → no request, note `invalid project path`, no `evil` path in the log. Planted: follow redirects → (k) second request (red); normalise before sending → (l) request (red). Size 0.
  files: crates/pin-toolkit/tests/{follow_gate.rs,fixtures/shared-primary/**} · verify: TT s70_ && TT ptc34_ && OPT0 · check: `grep -q 'fn ptc34_k' crates/pin-toolkit/tests/follow_gate.rs` · depends: T38
- [ ] V1e1a.T40: Row 70 (S47's half without sources; VD59). Followed `teama/ci-lib` (from `gitlab.example.com`) names `project: teama/shared` and `component: other.example.com/g/p/n@1.0`: nested project read from `gitlab.example.com` only; component unreadable, one warning `… its host is not the host of the file that names it`; no request to `other.example.com`; property `file_host_property`: ∀ request for an address written in a followed file, host = file host. Planted: nested include to the run's server (fixture whose run server differs) → request (red). Size 0.
  files: crates/pin-toolkit/tests/{follow_gate.rs,fixtures/file-host-nested/**} · verify: TT row70_ && TT file_host_property && OPT0 · check: `grep -q 'fn row70_' crates/pin-toolkit/tests/follow_gate.rs` · depends: T39

### Lane A4 — limits, cost, live (`.worktrees/v1e1-a4`; ∥ A1–A3; T41–T42)

- [ ] V1e1a.T41: Limits (VD43, VD45, VD15). New `crates/pin-toolkit/tests/follow_limits.rs`: 151 included files → 150 requests, `include limit 150 reached` once; one file named by two includes → one request; a delayed stub → max in-flight ≤ `concurrency`; a nested chain of depth 20 → bounded rounds (< 5 s). Planted: no memo → two requests (red). Size 0.
  files: crates/pin-toolkit/tests/follow_limits.rs · verify: TT follow_limits && OPT0 · check: `grep -q 'fn limit_150' crates/pin-toolkit/tests/follow_limits.rs` · depends: Fork B
- [ ] V1e1a.T42: Live and RSS (carry-over). `tests/live.rs` gains `live_follow_api` (`#[ignore]`; runs only with `PIN_CI_LIVE=1` and `PIN_CI_LIVE_GITLAB_PROJECT`; reads one file, asserts a row; not gating); RSS after: T0's command → `<review dir>/rss-after.md` with the margin to BA (stop and report if > 10 % worse). Size 0.
  files: crates/pin-toolkit/tests/live.rs · verify: TT live_follow_api (skips without env) && OPT0 · check: `grep -q 'fn live_follow_api' crates/pin-toolkit/tests/live.rs` · depends: T41

**Join B** (orchestrator): merge A1–A4; GATE, DRIFT; remove worktrees, branches, target dirs.

### Serial close

- [ ] V1e1a.T43: ACCEPTANCE SWEEP. Re-plant every §E/§G.2 plant (one at a time, named filter only), see it red, revert; GATE, NIX, DRIFT, LEGS, BUILDS, OPT0, SPEC0; no `build-up: V1e1a.` marker; §E table complete; log `<review dir>/acceptance-1.md` with each box. Size 0.
  files: docs/plans/v1e1a-follow-api.md (boxes) · verify: as listed · check: `grep -q 'acceptance-1.md' docs/plans/v1e1a-follow-api.md` · depends: Join B
- [ ] V1e1a.T44: README. "Behaviour changes" for V1e-1a (row-82 text, S40 warning, the three keys, `--api-includes`), `follow`/`api-includes`/`send-followed-text` lines in "Remote reads" and the key table (anchors via `scripts/check-readme-anchors.sh`); the Leak guard section stays M-H's. RED: `readme_behaviour_changes_v1e1a` in `tests/readme_keys.rs`. Size 0 (docs).
  files: README.md, crates/pin-toolkit/tests/readme_keys.rs · verify: TT readme_ && `bash scripts/check-readme-anchors.sh` && OPT0 · check: `grep -q 'V1e-1a' README.md` · depends: T43
- [ ] V1e1a.T45: CLOSE-OUT. Main spec: decision rows D441–D470 as built; §14.1 "V1e-1a close-out" (carry-overs to V1e-1b/c and V1e-2; deviations: `External::Refused`, `Plugin::external_ok`, `remote_reads: RemoteReads` instead of a raw map, the D442 texts); V spec §15.1 row 11 "V1e-1a built"; outline §1 ticked; SPEC0 ends. Size 0.
  files: docs/superpowers/specs/{2026-11-09-pin-toolkit-design.md,2026-11-12-variable-resolution-design.md}, docs/plans/v1e1-outline.md · verify: `git diff --stat "$BA" -- docs/superpowers` · check: `grep -q 'V1e-1a close-out' docs/superpowers/specs/2026-11-09-pin-toolkit-design.md` · depends: T44
- [ ] V1e1a.T46: FINAL REVIEW (Opus, read-only; scratch repo under `.tmp/`; verdict `<review dir>/final-review-1.md`). Fixes T46a… with spot checks. Size 0.
  files: — · verify: verdict approve · check: — · depends: T45

## Design notes (not router tasks; read first)

### §A Motivation

**A.1 Requirement.** V §15.1 row 11: follow `project:`/`component:` includes over the GitLab API so that variable uses whose definitions or readers live in another project are decided on the real files; every such read is opt-in (`api-includes`, VD66), gated per host (§9.11, VD71), never redirected (VD76), path-checked (VD75); text from followed files reaches a registry only when trusted or under `send-followed-text` (VD47), and no output prints it for a group not looked up (VD62). V1e-1a is the part of row 11 without `sources` (V1e-1b) and cases D/E (V1e-1c).

**A.2 Touch points at BA** (T0 corrects line numbers in place):
- pin-core: `files.rs:14` `ProjectFile`, `:35` `ProjectFiles`, `:224` `Overlay`; `origin.rs:16` `FileId`, `:113` `Part`, `:139` `Leaf`, `:156` `Use`, `:168` `Failed`; `plugin.rs:341` `ProjectEnv`, `:361` `Plugin`, `:402` `parse_use`, `:411` `location`; `run.rs:799` `Ctx`, `:879` `trusted_destination`, `:913` `ask` (the own-path remote read: the pattern for `gitlab_file`); `gitlab.rs:291` `remote_read`, `:318` `project_registry_prefix` (3xx → `Moved`); `net/http.rs:195` `Redirects::Never`; `policy/project_path.rs:16` `ProjectPath`, `:29` `encoded`, `:49` `PathPrefix`, `:75` `RemoteReads` (`:81` `host_allowed`, `:86` `allows`); `policy/remote_gate.rs:23` `REMOTE_READ_SWITCHES`; `run/pass.rs:256` `plan`; `diag.rs:25` `WarnClass`, `:216` `Diagnostics`; `report.rs:436` `ReasonClass::Trust`.
- pin-gitlab-ci: `pipeline/include.rs:13` `IncTarget`, `:251` `render` (D301 text at `:256`); `pipeline/merge.rs:126` `Cause::External`, `:501`; `policy.rs:27` `is_catalog_managed`.
- pin-toolkit: `gate.rs:82` `SWITCH_FIELDS`; `project_env.rs:21` `build`; `config/mod.rs:312` `Effective`, `:717` `remote_reads`; `cli.rs:136` `own_path_api` pair (pattern); `config/env.rs:232`; `show.rs:408`.
- `nix/hm-module.nix:54` `remoteReadSwitches`.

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
```

### §B Approach

**B.1 Data flow.** `pass::plan` → `follow::phase` (rounds: `p.externals(&followed, env)` → new wants → `admit` → `ctx.gitlab_file` → `p.external_ok` → `Followed::insert`) → every later step runs over `&Followed` (the model merges followed files like local includes; their sites carry external ids) → step 3 parses once → step 4a → `guard::check` (step 4b) → resolve → rows (report rule) → the toolkit prints diagnostics and the L5 warning.

**B.2 Why a phase before the model.** `externals` needs only the include graph; one model rebuild per round would cost a full model per nesting level. The phase calls `externals` (a cheap include walk) per round and the model is built once over the final file set (plus BA's `prescan::again`).

**B.3 Lane file ownership** (exclusive; Lane 0 touches every shared file first):

| Lane | Files |
|---|---|
| 0 | pin-core `follow.rs` (new), `lib.rs`, `origin.rs`, `files.rs`, `plugin.rs`, `test_support.rs`, `run.rs`, `run/remote.rs` (new), `policy/decide.rs`, `policy/project_path.rs`, `run/pass.rs`, `run/pass/{follow,guard}.rs` (new); pin-gitlab-ci `lib.rs`, `pipeline/mod.rs`, `pipeline/external.rs` (new); pin-toolkit `project_files.rs`, `tests/follow_base.rs` (new) |
| K | pin-core `keys.rs`, `policy/remote_gate.rs`; pin-toolkit `src/config/*`, `cli.rs`, `gate.rs`, `show.rs`, `projects.rs`, `project_env.rs`, run driver + stderr module, repo schema, `tests/drift.rs` (additions), `README.md` (key table); `nix/hm-module.nix` |
| F | pin-core `follow.rs`, `gitlab.rs` (`mod` line), `gitlab/files_api.rs` (new), `run/remote.rs`, `files.rs`, `run/pass/follow.rs`, `run/pass/fake.rs` |
| P | pin-gitlab-ci `src/pipeline/{include,merge,load,external,budget}.rs`, `src/lib.rs`, `src/policy.rs` (visibility), `tests/{externals,pipeline,pass_flow}.rs`; pin-toolkit `tests/{verbosity,variables_anyway_families,variables_groups}.rs` (T15 literals only) |
| G | pin-core `run/pass/{guard,rows,decide}.rs`, `report.rs` |
| A1–A4 | one test file each (`follow_api.rs` A1, after T27/T28; `follow_guard.rs` A2; `follow_gate.rs` A3; `follow_limits.rs` + `live.rs` A4) and their fixture dirs |

### §C Decisions (D441–D470)

| # | Choice | Rationale | Rejected alternative, why |
|---|---|---|---|
| D441 | Split V1e-1 into a (read path + guard), b (sources URLs, `api-sources`), c (cases D, E) | the guard must merge with the first followed text; ≈ 110 tasks do not fit one branch | read path without guard first: not mergeable (leak) |
| D442 | Keys-off output = BA except: row-82 text for `project:`/`component:` includes; S40's warning for `remote:`/`template:` includes of pipelines meeting VD55; three `config show` default lines; new `--help` flags. `base_view` (§F.9) maps these back; goldens frozen at T0b | the spec mandates these texts (rows 63, 82; P §9.9 `config show`); a code map is reviewable and exact | byte-equal: contradicts the spec; re-recording goldens: loses the BA anchor |
| D443 | `Admitted` capability: private fields, constructed only by `follow::admit`; `Ctx::gitlab_file(&Admitted)` | S1 enforced by rustc (`compile_fail` doctest) | bool checks at call sites: one missed check is a leak |
| D444 | Order: `Refused(NotFollowed)` → switch → `Refused(Unreadable)` → resolve-set host → §9.11 allowed host → `ProjectPath` parse → path prefix | VD71 "switch tested first"; row 43b lists unknown host as unreadable; matching needs the parsed path (VD75) | host before switch: gives a host reason to a user who never turned reads on (planted) |
| D445 | `External::Refused(Refusal)` beside `Project` (§5.3 has only `Project`) | the plugin states VD46/VD51/VD59 refusals; pin-core keeps switch-first, warnings and texts in one place | plugin-side warnings: pin-core owns diagnostics (D216) |
| D446 | External ids `FileId(EXTERNAL_BASE + n)`, `EXTERNAL_BASE = 1 << 31`; followed text = a leaf whose site is on an external id | generic, O(1), no new field in `Site` | ids after `first_read`: collide with later `get`s |
| D447 | `Ctx` gets the `Diagnostics` handle (D216); the phase warns `follow` once per (label, text); `is not read` notes stay A3 notes (D422) | one note per text, no duplicate; D216 named this milestone | phase notes too: duplicates A3 notes |
| D448 | `send-followed-text` in `Policy` (D38), sent hosts recorded in `Ctx`, the L5 warning printed by the toolkit at end of run | policy goes through `Ctx`; the toolkit owns stderr | a `ProjectEnv` field: `ProjectEnv` carries no policy (P §9.2) |
| D449 | `a host named in <label>` ⇔ the composed bytes of the first `/`-segment intersect a followed leaf and the segment equals the location host (ASCII case-insensitive, port included) | generic over every plugin whose location host is written first | a `Plugin::host_span` hook: trait growth for one text |
| D450 | Guard after `dissolve::step4a` over the final groups; applies to a group whose uses **all** hold followed text (otherwise the representative carries none); a group already skipped keeps its reason | VG6 is about requests carrying followed text; "guard after every other skip" (§10) | guard every group with any followed use: skips lookups that send no followed text |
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
| D461 | Rounds ≤ 151, `steps::tick` per want | hostile nesting must terminate | unbounded loop |
| D462 | One memo per run keyed `(host, project, ref-as-sent, file)`; requests under the pass semaphore | VD43 one read per file; VD15 concurrency | per-pass memo: two plugins could read twice |
| D463 | Include labels unchanged from BA; followed sites named `<project>[@<ref>]:<file>:<line>` (VD42) | GOLD0; VD42 | new labels: keys-off drift |
| D464 | Catalog version text: `include <label> could not be read (<v> is a catalog version, not a ref)` | VD46 names the rule, not the text | §L L2 |
| D465 | A `project:` include without `ref:` is read at `ref=HEAD`; label without `@` | V1c carry-over; V §6.1 | default-branch lookup: an extra API call |
| D466 | `"external": true` serialized only when true | keys-off JSON unchanged | always serialize: JSON drift |
| D467 | S40's warning `include <label> is not followed in this version; variable uses of this pipeline are skipped` once per label, only for pipelines meeting VD55 | nothing is skipped elsewhere | warn for every remote include: noise |
| D468 | Followed files: `in_run = false`, `Overlay` ignores non-run ids, property `followed_never_written` | S8 | a write guard only: a second path could forget it |
| D469 | M-R N1: deny entries apply against the raw canonical root without identity | main spec §14.1 M-R residual | keep skipping: a deny entry silently ignored |
| D470 | Acceptance asserts literal rows, no new snapshots (SNAP0 strict) | snapshots of new behaviour are rubber-stamped by `INSTA_UPDATE` | snapshot per scenario |

### §D Behaviour

- Keys off: no Files API request; `project:`/`component:` includes → `include <label> is not read (no local copy; api-includes = false)` on every variable use of the pipeline (row 82), one `-v` note per text (A3), no warning; `remote:`/`template:` → BA text + S40's warning (D467).
- `follow = false` (key, env, flag): no want, row 43c on every external include, no request, no warning, also with `--api-includes` (S24).
- `--api-includes`: wants per VD55; admission (§F.3); `Note` outcomes give row 91 forms (`remote reads to <host> are not allowed`, `… for <path>`, `invalid project path`, `project moved`) with no warning; `Unreadable` outcomes give row 43b with one warning per (label, text); read files merge like local includes; nested includes only from the file host; a component on another host is refused (row 70).
- Guard (step 4b): a group whose uses all hold followed text is looked up only for a trusted destination or under `send-followed-text`; else row 61 (class `trust`) with the reference as written; `pin.own` never trusts (S52).
- End of run: the L5 warning whenever `send-followed-text` is on.
- `<local>` is always `no local copy` in V1e-1a (local sources: V1e-2).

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
| S9 tokens | `gitlab_file_token_only_for_bound_host` (T10), S69 (b) (T38) | primary token everywhere [ ] |
| VD45, VD43 | `phase_limit_150` (T12), `limit_150`, memo (T41) | no memo [ ] |
| PT-C22 (two switches) | T2, T3 layer tests; S24, S68 | — |
| PT-C25 (its reads) | S69, S70 (T38, T39) | — |
| M-R N1, N4, D268, D274 | T7b; `derive_ask_implies_gated_host` (T38); T37 | — |
| OPT0 | `follow_base_goldens` (T0b), T28 | `base_view` guard at BA (T0b) |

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
pub struct Want { pub label: String, pub alternatives: Vec<External>, pub in_followed_file: bool }
/// A read that passed `admit` (D443): no public constructor.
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
pub fn admit(env: &ProjectEnv, e: &External) -> Result<Admitted, NotRead> {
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
    Ok(Admitted { host: host.clone(), project: p, git_ref: git_ref.clone(), file: file.clone() })
}
```
`in_resolve_set` = `env.gitlab_primary` ∪ `env.gitlab_hosts` (normalised, D99); host tests use the `canonical_host` rules `RemoteReads` uses.

**F.4 Read.**
```rust
pub enum FileRead { Text(String), Moved, Status(u16), TooLarge, NotUtf8, Failed(String) }
impl GitLabClient {
    pub async fn file_raw(&self, p: &ProjectPath, file: &str, git_ref: Option<&str>) -> FileRead;
}
// URL: format!("{}/projects/{}/repository/files/{}/raw?ref={}",
//              self.base(), p.encoded(), pct(file), git_ref.map_or("HEAD".into(), pct))
fn pct(s: &str) -> String; // keep [A-Za-z0-9-._~], else %XX per byte
impl Ctx {
    pub async fn gitlab_file(&self, a: &Admitted) -> Result<Arc<str>, NotRead>;
}
// Ctx fields: diag: Option<Arc<Diagnostics>>, warned: Mutex<BTreeSet<(String, String)>>,
// followed_sent: Mutex<BTreeSet<String>>,
// files: Mutex<HashMap<(String, String, String, String), Arc<OnceCell<Result<Arc<str>, NotRead>>>>>
```
Client: `GitLabClient::remote_read(self.gitlab_base(host), token, job, tls)` with `(token, job) = self.env.gitlab.auth_for(host).into_parts()`, `.with_net(..)`, `.with_limits(..)` — as `Ctx::ask` (run.rs ~l.913).

**F.5 Phase.**
```text
phase(p, ctx, env, files, sem):
  f = Followed::new(files)
  if !env.follow: return f
  for round in 0..=150:
    wants = p.externals(&f, env) − already decided (by label + alternatives)
    if wants.is_empty(): break
    for w in wants (concurrently under sem; tick):
      for (i, e) in w.alternatives.enumerate():
        if f.count() >= 150: rec(e, Unreadable(LIMIT)); warn; break
        match admit(env, e):
          Err(NotFollowed)    → warn(label, S40 text); break          // nothing recorded
          Err(Note(t))        → rec(e, Err(format!("is not read ({t})"))); break
          Err(Unreadable(t))  → rec(e, Err(format!("could not be read ({t})"))); warn; break
          Ok(a) → match ctx.gitlab_file(&a):
            Ok(text) → match p.external_ok(&text) { Ok → rec(e, Ok(text)); Err(m) → rec + warn Unreadable(m) }; break
            Err(Unreadable(t)) if t starts "HTTP 404" and i + 1 < len → rec(e, Err(..)); continue
            Err(x) → rec(e, Err(..)); warn if Unreadable; break
  return f
```
Plugin side (T15): over a want's alternatives, the first `files.external(e)` with `Ok` is read; else the last `Err` tail; none recorded → `!env.follow` → `FollowOff`; `Refused(NotFollowed)` → `NotFollowed`; else the row-82 tail.

**F.6 Texts (constants in `follow.rs`; user-visible, pinned literally in tests).**
- `NOT_READ_OFF` = `no local copy; api-includes = false` → `include <label> is not read (no local copy; api-includes = false)` (row 82)
- `not_allowed(h)` = `no local copy; remote reads to <h> are not allowed`; `not_allowed_for(h, p)` = `… are not allowed for <p>` (row 91)
- `INVALID_PATH` = `no local copy; invalid project path`; `MOVED` = `no local copy; project moved` (VD75, VD76)
- `LIMIT` = `include limit 150 reached` (VD45); `OTHER_HOST` = `its host is not the host of the file that names it` (VD59); `too large` (VD54); D464 catalog text; `not UTF-8` (D452)
- unknown host: the `<why>` §6.5/C3 already emits (T8 reuses that function's text)
- hints (D453): `bind it in <global config path>`, `the job token reads only public, internal or allowlisted projects`
- S40: `include <label> is not followed in this version; variable uses of this pipeline are skipped`
- row 43c: `include <label> is not followed (follow = false)`
- guard (row 61): `text from <label> would be sent to <host>, which is not a trusted registry (leak guard; allow with trusted-registries, or send-followed-text to send anyway)`; `<host>` ∈ {host, `an unknown host`, `a host named in <label>`}
- L5: `send-followed-text is on: text from followed files was sent to <hosts>` / `send-followed-text is on: text from followed files may be sent to registries that are not trusted (none was sent in this run)`
- gate prompt line (D454): `read included files of other projects through the GitLab Files API`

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

**F.8 Plugin and env.**
```rust
fn externals(&self, _files: &dyn ProjectFiles, _env: &ProjectEnv) -> Vec<Want> { vec![] }
fn external_ok(&self, _text: &str) -> Result<(), String> { Ok(()) }
pub struct ProjectEnv { /* BA fields */ pub follow: bool, pub api_includes: bool, pub remote_reads: RemoteReads }
impl Default for ProjectEnv { /* BA defaults; follow: true */ }
```

**F.9 `base_view` (`tests/follow_base.rs`; D442 as code).**
```rust
fn base_view(out: &str) -> String {
    // 1. `include <L> is not read (no local copy; api-includes = false)` → `include <L> is not followed in this version`
    //    only when <L> does not start with `template:`, `http://`, `https://` (those never get row 82).
    // 2. drop whole lines of S40's warning form (`…; variable uses of this pipeline are skipped`).
    // 3. drop `config show` lines whose key is `plugins.gitlab-ci.follow`, `plugins.gitlab-ci.api-includes`,
    //    `send-followed-text`, and `--help` lines of the six new flags.
    // Nothing else; every rule is a literal pattern (no regex wider than the label).
}
```

### §G Test data

**G.1 Corpora (T0 lists; T0b goldens).** Every `crates/pin-toolkit/tests/fixtures/*` directory with an `include:` (at BA at least `verbose-notes`, `drift`), plus `const` shapes: S22 (`include: {project: teama/ci-lib, file: build.yml}`, app defines `TAG`, `image: …/app:$TAG`), S24 (same), S39 (external include, no `$` target, no run-file definition), S40 (`include: {template: Security/SAST.gitlab-ci.yml}` + `image: $REG/x`), S44 (`GO_IMAGE` defined, `include: {project: teama/ci-templates, file: go.yml}`), S28 (`include: {project: teama/ci-lib, file: vars.yml}`, `image: evil.example.com/x:$T-1`), a component include with `~latest`, a `remote:` include.

**G.2 Security checklist** (S1–S9 × check × plant; T43 ticks each):

| Invariant | Check | Plant |
|---|---|---|
| S1 | `admitted_has_no_public_constructor` (doctest); T9/T10 take `&Admitted` | — (compile_fail) |
| S2 | `admit_*` (T8), S69 (a)/(c), S70, PT-C34 (l), T28 | host before switch; resolve-set host allowed; Files API with switch off |
| S3 | `file_raw_301_one_request` (T9), PT-C34 (k) | D71 client |
| S4 | `admit_carries_parsed_path` (T8), PT-C34 (l) | match raw, send normalised |
| S5 | `guard_*` (T23), S28, S52, VG6 | drop guard; `pin.own` trusted |
| S6 | `nested_project_uses_file_host` (T19), `file_host_property` (T40) | nested include to run's server |
| S7 | `guarded_row_reference_as_written` (T24), no-marker (T34), T21 | print composed; quote in parse error |
| S8 | `followed_never_written` (T13) | `in_run: true` |
| S9 | `gitlab_file_token_only_for_bound_host` (T10), S69 (b) | primary token everywhere |

**G.3 Lane controls.** A1: the Files API stub serves a file whose job reads nothing → S22's row changes (red). A2: the evil stub registered as trusted → S28 pins (red). A3: `remote-reads = true` on `gitlab.com` in S69 (a) → a request appears (red). A4: concurrency 1 vs 4 → max in-flight changes (red).

### §H Type checking and testing strategy

- **Type checker** (rustc + clippy `-D warnings`, every task): rejects a Files API call without `Admitted` (D443; `compile_fail` doctest), a `ProjectFile` literal without `external` (T1a); `ProjectPath` is the only path type `file_raw` accepts.
- **Units pin-core**: `follow.rs` (admission table), `gitlab/files_api.rs` (wiremock), `run/remote.rs` (wiremock; memo, tokens, hints), `files.rs` (`files_contract` over `Followed`), `run/pass/guard.rs` (hand-built projects), `rows.rs`, `report.rs`.
- **Pass level**: `run/pass/follow.rs` with `fake.rs` (rounds, limits, warnings, never written); `run/pass.rs` wiring.
- **Units pin-gitlab-ci**: `tests/externals.rs` with `MemFiles` + `Followed` (D310 inline files): wants, VD55, merge, nesting, budget, reasons, value-free errors.
- **Binary pin-toolkit**: `follow_api.rs`, `follow_guard.rs`, `follow_gate.rs`, `follow_limits.rs` with wiremock GitLab and registries (a second wiremock for `evil.example.com` and for `gitlab.com`); the harness has no terminal, `XDG_STATE_HOME` in the temp HOME.
- **Snapshots/drift**: only `follow_base__*` (T0b, frozen); drift rows added in T6 (DRIFT1).
- **Properties**: `base_view` equality (T0b), no Files API request keys-off (T28), switch adds only its kind (T28), VG6 (T36), request host = location host (T25), resolution hosts allowed (T38), file host (T40), never written (T13).
- **Nix**: the HM module evaluates with the new switch (T6; NIX at joins).
- **Live**: `live_follow_api` behind `PIN_CI_LIVE=1` (T42), not gating.

### §J Coverage gap (a human runs these)

- A real `CI_JOB_TOKEN` reading another project's file (job-token allowlist) and a real GitLab answering a transferred project with 301 (stubs imitate both).
- A GitLab under a relative URL root (`https://host/gitlab/api/v4`): the base comes from BA's `gitlab_base`, untested against a real server.
- The `ask` prompt in a real terminal for `api-includes` (the harness has none).
- A real registry receiving followed text under `send-followed-text` (stubs only); README wording of the risk (M-H).
- RSS on a large real monorepo with many followed files (T42 measures the dense synthetic case only).

### §K Risks

- R1 `base_view` masks a real regression (e.g. a `template:` label turned into row 82). Mitigation: literal patterns restricted by label (§F.9), `base_view_identity_at_base` guard, the SECURITY REVIEW reads it, GOLD0 forbids later edits.
- R2 followed text leaks through a path the guard does not cover (debug lines, notes, JSON, warnings). Mitigation: no-marker over every output at `-vv` (T34), VD62 units (T21, T24); reviewers list every printer of `Composed`.
- R3 external id collisions or a followed file treated as a run file. Mitigation: D446 range, `files_contract`, T13.
- R4 the phase adds rounds and memory to every pass. Mitigation: no wants keys-off (VD55, switch), RSS measured (T0, T42).
- R5 gate interplay (repo-only switch, ask/deny) regresses `own-path-api`. Mitigation: existing gate tests unchanged; S68 (T37).
- R6 hostile followed YAML (alias bombs, deep nesting, 150+ includes). Mitigation: 1 MiB cap before parse, node budget, rounds bound, ticks.
- R7 disk: four lanes × target dir. Mitigation: two waves if free space is short (K + F, then P + G).
- R8 scope creep into `sources` (V1e-1b) or cases D/E (V1e-1c). Mitigation: `<local>` fixed to `no local copy`; no `sources` key parsed; D/E keys stay inert (D410).

### §L Open for main (recommended defaults)

- L1 OPT0 cannot be byte-equal: the spec mandates row-82 text, S40's warning and three `config show` lines. Recommend D442 (`base_view` as the single, reviewed delta; goldens frozen).
- L2 New user texts the spec does not fix: catalog version (D464), `not UTF-8` (D452), hint format (D453), the gate prompt line (D454). Recommend as written.
- L3 `follow = false` on `remote:`/`template:` includes → row 43c instead of row 63 (D457). Recommend yes.
- L4 `--no-send-followed-text` exists as PD64's pair (D455). Recommend yes.
- L5 Round 9 (strict default + narrower override): `send-followed-text` stays global/env/CLI only (P §11.5 forbids group configs from loosening the guard); no per-plugin override. Recommend keep.
- L6 If V1d-3 is squashed into `main`, `BA` becomes that commit and `v1e1` is re-created from it before T0.

### §M Suggested batches

| Batch | Tasks | Agent |
|---|---|---|
| Lane 0 | T0, T0b, T1a, T1b, T1c | one implementer (sonnet high), serial |
| K1 / K2 | T2–T5 / T6–T7b | sonnet medium |
| F | T8–T13 | opus high (security-critical) |
| P1 / P2 | T14–T17 / T18–T21 | sonnet high |
| G | T22–T26 | opus high (security-critical) |
| Serial | T27, T28 | sonnet high |
| Reviews | T29 (review card), T30 (Opus) | read-only |
| A1, A2, A3, A4 | T31–T33, T34–T36, T37–T40, T41–T42 | sonnet medium (A2, A3: high) |
| Close | T43–T46 | orchestrator + Opus final |

## Plan review resolution

Pending: a fresh read-only subagent reviews this plan before T0 (AGENTS.md); findings and their resolution go here.
