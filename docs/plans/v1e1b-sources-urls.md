# Plan: v1e1b-sources-urls

<!-- task-router plan v1. Edit only checkboxes; change the plan with amend_plan. -->

Request: build V1e-1b of `docs/plans/v1e1-outline.md` (row V1e-1b, §3 acceptance, decisions D471–D485): `[plugins.gitlab-ci.sources]`
URL entries and the `api-sources` remote read, opt-in. Spec: V `docs/superpowers/specs/2026-11-12-variable-resolution-design.md`
§5.3 (`Source`, `ProjectEnv.sources`, `api_sources`), §5.4 step 2b, §6.1 "Sources" (1) and (4) and "File host", §9
(`[plugins.gitlab-ci.sources]`, remote-reads table), VD39, VD44, VD48, VD59, VD66, VD71, VD74–VD76, S27, S46, S47 (incl. (a)),
S69, rows 73, 83, 91, PT-C22; P `docs/superpowers/specs/2026-11-12-projects-policy-design.md` §9.9–§9.11, §11.6, PD56–PD58, PD64,
PD69–PD71; main spec `docs/superpowers/specs/2026-11-09-pin-toolkit-design.md` §14.1 "V1e-1a close-out" (carry-overs to V1e-1b).

Main's brief (2026-12, `plan-v1e1b`):
- Style template `docs/plans/v1e1a-follow-api.md` (§A–§M, lanes, Lane 0 scaffold, joins, checkpoint + security review,
  acceptance sweep, README, close-out, final review).
- V1e-1a lessons baked in: every new output path of followed/remote text goes through the guard and gets a no-marker test
  per sink (rows, notes, warnings, JSON, `--debug`, error texts; variable names; hosts spelled with `:443`, case, trailing
  dot); hostile-input bounds for every new fetch path (shared budgets, deterministic order, memo by normalised address);
  step 7 (pin vs update vs re-pin, D560/D568/D570) through a `sources` URL; credentials (file host = URL host, VD59; tokens
  D37/D45/D547; no redirects, PD71); private `CARGO_TARGET_DIR`s, disk budget; router checks grep-only.

Branch and review status:
- Branch `v1e1b`, worktree `/home/pallon/projects/pin-ci-images/.worktrees/v1e1b`, from `v1e1` at `43fffc78` (V1e-1a complete,
  its merge to `main` pending the owner). **BA = `43fffc78`** (a named commit, never `merge-base`, D343).
- Review dir `$RD = /home/pallon/projects/pin-ci-images/.superpowers/sdd/<T0 date>-v1e1b/` (not committed).
- Plan review: done (`/home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-12-09-v1e1b/plan-review.md`, Opus,
  approve-with-fixes: H1, M1–M4, L1–L12). **Rev. 2** applies every finding and main's §L answers; see §P "Plan review
  resolution" at the end.

Invariants (as V1e-1a §Invariants, with these values):
- Cargo env: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=<T>`;
  `<T>` private per worktree: `/home/pallon/projects/pin-ci-images/.worktrees/.target-v1e1b` (serial),
  `.target-v1e1b-<lane>` (lanes). Nix: `export XDG_CACHE_HOME=/home/pallon/projects/pin-ci-images/.tmp/nixcache`.
- **Disk** (149 GB free at planning; a target is 20–40 GB): at most **three** targets exist at once. Before a Fork the
  orchestrator runs `df --output=avail -BG /home/pallon/projects/pin-ci-images | tail -1` and needs ≥ 45 GB per lane it opens;
  Fork A opens C and K (the serial target stays); Fork B opens two lanes at a time (A1 ∥ A2, then A3 ∥ A4) and deletes each
  lane target at its join. `.target-mg` belongs to M-G; never delete it.
- Gates after `git add -N crates docs nix`; every task has two commands: `check:` grep-only (no cargo in the router env; a
  prefix ≤ 100 columns that survives rustfmt) and `verify:` (targeted), both quoted in the commit body. GATE only at joins
  and in T34. Abbreviations V_CORE, V_HELM, V_TK, LEGS, BUILDS, DRIFT, GATE (`bash scripts/gate.sh`) verbatim as in
  `docs/plans/v1b-pipeline-merge.md` §Invariants; NIX = `bash scripts/nix-check.sh --fallback`.
- TC `<f>` = `cargo test -p pin-core --all-features -- <f> && cargo clippy -p pin-core --all-targets --all-features -- -D warnings`;
  TG `<f>` = `INSTA_UPDATE=no cargo test -p pin-gitlab-ci -- <f> && cargo clippy -p pin-gitlab-ci --all-targets -- -D warnings`;
  TT `<f>` = `INSTA_UPDATE=no cargo test -p pin-toolkit -- <f> && cargo clippy -p pin-toolkit --all-targets -- -D warnings`.
- SNAP0: no `.snap` modified or deleted vs BA; added only with prefix `sources_`; no `.snap.new`.
  GOLD1: `git diff --quiet "$BA" -- 'crates/pin-toolkit/tests/snapshots/follow_base__*'` and
  `test -z "$(git diff "$BA" -- crates/pin-toolkit/tests/follow_base.rs | grep '^-[^-]' | grep -v 'NEW_KEYS\|SHOW_NEW\|HELP_NEW\|NEW_FLAGS')"`
  (the goldens never change; `follow_base.rs` changes only its mask lists `NEW_KEYS`, `SHOW_NEW`, `HELP_NEW`, `NEW_FLAGS`, T11).
  DRIFT1 `test -z "$(git diff "$BA" -- crates/pin-toolkit/tests/drift.rs | grep '^-[^-]')"`; CARGO0
  `git diff --quiet "$BA" -- Cargo.lock '*Cargo.toml'`; SPEC0 `git diff --quiet "$BA" -- docs/superpowers` (until T36);
  OPT0 = SNAP0 && GOLD1 && DRIFT1 && CARGO0.
- One commit per task, `git -c commit.gpgsign=false commit`, message `V1e1b.Tn: <summary>`; body `red seen: <test>: <failure>`
  and, for each plant, `planted: <what> -> <test> red seen`.
- Lanes: Lane 0 serial; a Fork opens `.worktrees/v1e1b-<lane>` (branches of the same names) from a GATE-green commit; each
  lane owns its files exclusively (§B.3), runs targeted tests and ends with TC ''/TG ''/TT '' for its crates. A Join merges
  the lanes in the listed order; the orchestrator runs GATE, DRIFT, NIX and removes the lane worktrees, branches and targets.
  ≤ 8 tasks per lane, ≤ 6 per implementer (legs; the 140-request cap).
- RED first against a typed wrong stub (no `todo!`); tests of the guard are named `guard_*`; existing tests are preserved —
  the only permitted changes are listed in the task that makes them.
- Network: wiremock and fakes only; live only under `PIN_CI_LIVE=1`. Tests write only under `$CARGO_MANIFEST_DIR/.tmp/`;
  probes and notes only under the worktree's `.tmp/`; never `/tmp`.
- Layering: pin-core stays generic (no GitLab words beyond `follow.rs`'s existing vocabulary); `[plugins.gitlab-ci.sources]`
  syntax lives in the toolkit; pin-core receives `ProjectEnv.sources` and `api_sources` (after the gate).
- Build-up allowance (D337): `#[cfg_attr(not(test), allow(dead_code))] // build-up: V1e1b.Tn`; T34 checks none is left.
- Size ≤ 50 production lines per task (else split with a letter suffix). Hostile-input bounds as release `if`s, never
  `debug_assert` (D506). Every review-fix task gets a spot check by a fresh read-only subagent.

## V1e-1b: sources URLs, opt-in (≈ 510 production lines, ≈ 1 800 test lines; 39 tasks, 16 with production code) (branch: v1e1b; depends: V1e-1a at BA)

Acceptance:
- S27, S46 (its `sources` half), S47 (with (a)), S69's `api-sources` host test (the URL host), rows 73, 83, 91 (sources
  forms), VD44, VD74, PT-C22 (`api-sources`, D511), each by the check named in §E; every §E and §G.2 plant seen red.
- Step 7 through a `sources` URL: a pin aliases (D560), an update and a re-pin skip (D568, D570); step 7 makes no request.
- A default run reads no external file (V §15.1); each switch alone adds only its own reads (VD66).
- SNAP0, GOLD1, DRIFT1, CARGO0 at every commit; GATE, NIX, DRIFT, LEGS, BUILDS green at T34; no build-up marker left.

### Lane 0 — base and scaffold (serial; worktree `v1e1b`; target `.target-v1e1b`)

- [x] V1e1b.T0: Base and inventory. Record BA = `43fffc78`; run GATE and NIX at BA into `$RD/base.md` (counts per test
  binary); run every §A.3 grep and correct §A.2 in place (line numbers at BA), ending the section with a line that
  starts `A.2 verified at BA (<date>)`; confirm every `Layer {` literal in `crates/` uses `..` (rev. 2, H1: 124 at
  planning, none without; a miss joins T2's `files:`) and that `ProjectEnv { … }` without `..` occurs only in
  `pin-toolkit/src/project_env.rs` `build` (T1's file); record free disk. No production code.
  files: docs/plans/v1e1b-sources-urls.md · verify: GATE · check: `grep -q '^A.2 verified at BA (' docs/plans/v1e1b-sources-urls.md` · depends: —
- [x] V1e1b.T1: pin-core vocabulary and stubs (D471, D476, D482; §F.1, §F.2, §F.6). `follow.rs`: `Slot`, `Source`,
  `SourceEntry`, `Sources` (pub), `Via` (pub(crate)), `Admitted::external()` (pub(crate)), the §F.6 texts; `route` (pub(crate))
  as a typed wrong stub that returns `admit`'s outcome with `Via::Api` (behaviour unchanged); `Sources::entry` stub returning
  `None`; `insert`, `url_hosts`, `is_empty` as typed wrong stubs (no-op, empty, `true`) that T1b implements.
  `plugin.rs`: `ProjectEnv.api_sources: bool`, `ProjectEnv.sources: Sources` (Default `false`, empty). `files.rs`:
  `Followed::insert_as(key, read_as, label, text)` stub that ignores `read_as`. `pin-toolkit/src/project_env.rs` `build`
  (l.26, the one `ProjectEnv` literal without `..`, rev. 2 H1): `api_sources: false, sources: Sources::default()` (T15
  fills them). Doc tests: `route_is_crate_private` (`compile_fail,E0603`), `sources_types_are_public`. Build-up markers
  on unused items. Size ≈ 50.
  files: crates/pin-core/src/{follow.rs,plugin.rs,files.rs}, crates/pin-toolkit/src/project_env.rs · verify: TC follow && TC files && TT project_env && OPT0 · check: `grep -q 'pub struct Sources' crates/pin-core/src/follow.rs` · depends: T0
- [x] V1e1b.T1b: The `Sources` builder (D472; rev. 2 M3). `Sources::insert` (nearest layer first: a slot keeps its first
  entry; key = parsed project, ASCII-lowercased), `url_hosts` (hosts of `Source::GitLab` entries in both slots; `Local`
  adds none), `is_empty`, for real, so Lane K's T15 can compare a built `Sources` by `PartialEq` without T3's `entry`.
  RED (`follow.rs` tests): `sources_insert_nearest_first`, `sources_insert_slots_independent`,
  `sources_url_hosts_gitlab_only`, `sources_is_empty`. Stub: T1's. Planted: `insert` overwrites the slot →
  `sources_insert_nearest_first` red. Size ≈ 12.
  files: crates/pin-core/src/follow.rs · verify: TC sources_ && OPT0 · check: `grep -q 'fn sources_insert_nearest_first' crates/pin-core/src/follow.rs` · depends: T1
- [x] V1e1b.T2: Toolkit scaffold (D479, D485; §F.7). `config/value.rs`: `pub enum SourceValue { Url { host, project }, Local(String) }`
  and `pub fn source_value(name, v) -> Result<SourceValue, String>` as a typed wrong stub (`Err` naming `name`);
  `config/mod.rs`: `Layer.sources: BTreeMap<String, (String, SourceValue)>` (folded key → key as written, value) next to
  `Layer.api_includes` (l.163, the precedent for a `plugins.gitlab-ci.*` setting; rev. 2 H1: not `PluginLayer`, whose ≈ 14
  literals have no `..`; every `Layer` literal uses `..`, T0), `Effective.sources: EffSources` (Default empty); `gate.rs`:
  `GitlabHosts.sources: BTreeSet<String>` (empty; its two literals without `..`, l.743 and l.1344, get `sources:
  BTreeSet::new()`). No registry row yet (rows land with their companions in Lane K, M-G D535's lesson). Size ≈ 35.
  files: crates/pin-toolkit/src/{config/value.rs,config/mod.rs,gate.rs} · verify: TT config && TT gate && OPT0 · check: `grep -q 'pub enum SourceValue' crates/pin-toolkit/src/config/value.rs` · depends: T1b

**Fork A** (orchestrator; disk rule): open lanes C and K from the T2 commit. Lane C needs only T1/T1b's types; lane K
T1b's builder and T2's scaffold.

### Lane C — the source route in the follow phase (`.worktrees/v1e1b-c`; ∥ K; T3–T10; legs C1 T3–T6, C2 T7–T10)

- [x] V1e1b.T3: `Sources::entry` (D472; VD59, row 73). Lookup by the want's project path, parsed (`ProjectPath::parse`) and
  ASCII-lowercased; the repository slot only for a want with `in_followed_file = false`, else the trusted slot (§F.2).
  RED (`follow.rs` tests): `sources_entry_repo_only_for_run_wants`, `sources_entry_case_insensitive`,
  `sources_entry_trusted_under_repo`, `sources_entry_unparseable_project_none`, property
  `sources_entry_never_repo_for_followed` (∀ subsets of {repo, trusted} entries × both flags × three spellings). Stub: `None`.
  Planted: return the repository slot for a followed want → `sources_entry_never_repo_for_followed` red. Size ≈ 25.
  files: crates/pin-core/src/follow.rs · verify: TC sources_entry && OPT0 · check: `grep -q 'fn sources_entry_never_repo_for_followed' crates/pin-core/src/follow.rs` · depends: T1b
- [x] V1e1b.T4: `route` (D473, D475; VD44, VD66, VD71, VD75, row 83, row 91). Order: no `Project` or no entry → `admit`
  (`Via::Api`); a local entry → passed over (`LOCAL_LATER` note); `!api_sources` → passed over (`SOURCES_OFF`); URL host
  outside the resolve set → `NotRead::Unreadable(entry_host_unknown)` (a warning, no fallback, VD44); host not allowed →
  passed over (`remote reads to <h> are not allowed`); prefix not covering → passed over (`… for <p>`; since T19b/D576
  `PATH_NOT_ALLOWED`, no host, no path); else
  `Ok((Admitted { host: host_key(url host), project: url project, git_ref, file }, Via::Url))`. A passed-over note names the
  entry's **config key** and layer (VD74), then `admit` decides the include (§F.3). RED: `route_no_entry_is_admit` (property
  over the `admit` test envs), `route_switch_first`, `route_vd44_unreadable`, `route_host_not_allowed_passed_over`,
  `route_prefix_passed_over`, `route_local_passed_over`, `route_url_admitted`, `route_note_names_config_key` (followed
  spelling `TEAMA/LIB`, key `teamA/lib`: the note holds `teamA/lib`, never `TEAMA/LIB`). Stub: T1's. Planted: skip the host
  test → `route_host_not_allowed_passed_over` red; test the include's host instead of the URL's → `route_url_admitted` red
  (URL host allowed, include host not). Size ≈ 45.
  files: crates/pin-core/src/follow.rs · verify: TC route_ && OPT0 · check: `grep -q 'fn route_note_names_config_key' crates/pin-core/src/follow.rs` · depends: T3
- [x] V1e1b.T5: `Followed::insert_as` (D476; VD59). The key stays the written `External` (the model's lookup, step 7's
  aliases); `ProjectFile.external = Some(read_as)` (the file host and project nested wants use). `insert(e, …)` =
  `insert_as(e.clone(), e, …)`. One file per address read (rev. 2 L3): a new key whose `read_as` equals an inserted file's
  `external` maps to that file (`Followed.read: BTreeMap<External, usize>`), so two written keys routed to one URL
  address are one followed file, one model load and one path-budget charge (`load.rs:193` charges per file); its
  `display` stays the first label. `insert` never shares (`read_as` = its own key), so 1a's behaviour is unchanged.
  RED (`files.rs` tests): `insert_as_keeps_key_reads_as`, `insert_is_insert_as_same`, `insert_as_same_read_as_one_file`,
  property `insert_as_external_is_read_as` (∀ (key, read_as) pairs, repeated keys keep the first; equal `read_as` ⇒ equal
  id). Stub: T1's. Planted: store `key` as `external` → `insert_as_keeps_key_reads_as` red; a new file per key →
  `insert_as_same_read_as_one_file` red. Size ≈ 20.
  files: crates/pin-core/src/files.rs · verify: TC insert_ && OPT0 · check: `grep -q 'fn insert_as_external_is_read_as' crates/pin-core/src/files.rs` · depends: T1
- [x] V1e1b.T6: The phase reads through the route (D473, D478; §F.4). `run.rs`: `Ctx::note_follow_text_once(text)` (one
  `verbose` note per distinct text). `run/pass/follow.rs`: admission calls `routed` (§F.4), emits its note, keeps `Via` in the
  batch; an `Ok` read is inserted with `insert_as(e, a.external() or e, …)` and its id recorded in `via: BTreeMap<FileId, Via>`.
  RED (phase tests, two wiremock servers `include` and `url`): `phase_url_read_from_url_host_only`,
  `phase_passed_over_then_api` (api-sources off, api-includes on: the note, then the include host's read),
  `phase_api_sources_alone_reads_url_only`, `phase_sources_note_once`. Stub: T1's route. Size ≈ 45.
  files: crates/pin-core/src/{run.rs,run/pass/follow.rs} · verify: TC phase_ && OPT0 · check: `grep -q 'fn phase_url_read_from_url_host_only' crates/pin-core/src/run/pass/follow.rs` · depends: T4, T5
- [x] V1e1b.T7: A URL read's failures (D474 rev. 2; VD76, PD71, row 91). A 404 tries the want's next alternative (D459),
  which routes through the same entry; a **3xx** through an entry is row 91's form: the `verbose` note `sources entry <K>
  (<layer> config) is not used (project moved)` and the include goes to the next source (`admit`: its own switch and host
  test), queued like a 404's next alternative and charged a slot (D478); the redirect is never followed; any other failure
  is `could not be read (…)` with no other source. A same-source read (D477, no entry used) that gets a 3xx is `is not read
  (no local copy; project moved)` as under `api-includes`. RED: `phase_url_404_next_alternative_same_url` (component: both
  template paths asked of the URL host only), `phase_url_moved_passed_over` (301 from the URL host: one request there, the
  note, then with `api-includes` one request to the include host; no request to the redirect target),
  `phase_url_moved_api_off_not_read` (`api-includes` off: the note, then row 82's note; no second request),
  `phase_url_403_no_fallback`. Stub: T6's (every failure `not_read`). Planted: treat the 3xx as `could not be read` →
  `phase_url_moved_passed_over` red; fall back after a 403 → `phase_url_403_no_fallback` red. Size ≈ 25.
  files: crates/pin-core/src/run/pass/follow.rs · verify: TC phase_url_ && OPT0 · check: `grep -q 'fn phase_url_moved_passed_over' crates/pin-core/src/run/pass/follow.rs` · depends: T6
- [x] V1e1b.T8: File host and same source (D476, D477; VD59, S47, row 73). A want of a followed file whose alternative has
  its file's (host, project, ref) is read through that file's `Via` without a new lookup (§F.4 `same_source`). RED:
  `phase_nested_project_to_url_host` (S47 unit), `phase_nested_component_other_host_refused_url`,
  `phase_nested_repo_entry_not_applied` (row 73: the `evil` stub gets no request), `phase_nested_trusted_entry_applied`,
  `phase_nested_local_same_source` (`--api-sources` alone reads a nested `local:` of a URL-read file from the URL host and
  project). Planted: no inheritance → `phase_nested_local_same_source` red; `insert` instead of `insert_as` →
  `phase_nested_project_to_url_host` red. Size ≈ 25.
  files: crates/pin-core/src/run/pass/follow.rs · verify: TC phase_nested_ && OPT0 · check: `grep -q 'fn phase_nested_local_same_source' crates/pin-core/src/run/pass/follow.rs` · depends: T7
- [x] V1e1b.T9: Bounds over both routes (D478; VD45, D504–D506, D567, D572). One slot set (`keys`) of ≤ 150 requests for
  both routes; the memo and the D572 charge by the admitted (normalised) address (`charged: BTreeSet<FileKey>`), inserted
  for **every** `external_ok` outcome, `Ok` or refused (rev. 2 L3, 1a's F3 class); notes deduplicated by text. RED:
  `phase_slots_shared_across_routes` (100 URL wants + 100 API wants → 150 requests, one limit warning),
  `phase_url_memo_by_effective_address` (keys `teama/lib` and `TeamA/Lib` → one request, path budget charged once, one
  `FileId`), `phase_url_refused_charged_once` (a URL file `external_ok` refuses, under two written keys: one request, one
  `external_ok` call (fake plugin counter), one followed file), `phase_sources_order_independent` (shuffled wants → equal records and note order), `phase_sources_notes_bounded`
  (10 000 entries, 150 wants → notes ≤ distinct entries touched; time ≤ the existing `steps` bound). Planted: a counter per
  route → `phase_slots_shared_across_routes` red; charge by written key → `phase_url_memo_by_effective_address` red;
  charge only on `Ok` → `phase_url_refused_charged_once` red. Size ≈ 15.
  files: crates/pin-core/src/run/pass/follow.rs · verify: TC phase_ && OPT0 · check: `grep -q 'fn phase_slots_shared_across_routes' crates/pin-core/src/run/pass/follow.rs` · depends: T8
- [x] V1e1b.T10: The model's unrecorded text (D483; D513). `Inputs.api_sources`, `Loader::with_follow(follow,
  api_includes, api_sources)`, `merge.rs` l.116: `None if !(api_includes || api_sources)` → row 82's text, else `LIMIT`;
  `project.rs` passes `env.api_sources`. RED (`tests/externals.rs`): `unrecorded_with_api_sources_is_limit`,
  `unrecorded_both_off_is_not_read_off`. Stub: the field unread. Size ≈ 10.
  files: crates/pin-gitlab-ci/src/{pipeline/merge.rs,pipeline/load.rs,pipeline/mod.rs,project.rs}, crates/pin-gitlab-ci/tests/externals.rs · verify: TG unrecorded_ && OPT0 · check: `grep -q 'fn unrecorded_with_api_sources_is_limit' crates/pin-gitlab-ci/tests/externals.rs` · depends: T1

Lane C ends with TC '' && TG ''.

### Lane K — settings, gate, toolkit (`.worktrees/v1e1b-k`; ∥ C; T11–T15; legs K1 T11–T13, K2 T14–T15)

- [x] V1e1b.T11: `api-sources` switch (D481; P §9.9, PT-C22, PD64). Mirrors `api-includes` row for row (§A.2 K list):
  `keys.rs` names `API_SOURCES`, `GITLAB_CI_API_SOURCES`, registry row (`GREC`, env `PIN_TOOLKIT_API_SOURCES`, flags
  `--api-sources`/`--no-api-sources`, `Class::Leak`), names/env lists; serde fields (`repo.rs`, `global.rs`), `env.rs`,
  `cli.rs` pair, `defaults.rs`, fold/`over`, `Effective.api_sources`, the switch and merge tables, `show.rs` line,
  schemas regenerated, README key-table row and Security row (`<!-- security:begin -->`; a `Class::Leak` key needs one,
  `readme_keys.rs:162` `readme_security_rows_are_the_sensitive_keys`); `tests/follow_base.rs` masks the new lines
  (`NEW_KEYS`, `SHOW_NEW`, `HELP_NEW`, and `NEW_FLAGS` l.48: `[&str; 6]` → `[&str; 8]` with `--api-sources`,
  `--no-api-sources`; GOLD1's filter covers all four). RED: `tests/config_layers.rs` `remote_switch_layers` extended (default `false  # default` in and outside CI; global,
  repo, env, flag; env `false` beats repo `true`); `tests/cli.rs` pair. Stub: none (key absent → red). Split T11a (key,
  layers, env, CLI) / T11b (show, schemas, README, mask) if > 50 lines. Size ≈ 50.
  files: crates/pin-core/src/keys.rs, crates/pin-toolkit/src/{config/mod.rs,config/repo.rs,config/global.rs,config/env.rs,cli.rs,defaults.rs,show.rs}, crates/pin-toolkit/schemas/*.json, README.md (key table, security rows), crates/pin-toolkit/tests/{config_layers.rs,cli.rs,follow_base.rs} · verify: TT remote_switch_layers && TT follow_base && TT readme_keys && OPT0 · check: `grep -q 'PIN_TOOLKIT_API_SOURCES' crates/pin-core/src/keys.rs` · depends: T2
- [x] V1e1b.T12: The gate for `api-sources` (D481; P §9.10, VD71, M-R carry-over). `remote_gate.rs` `REMOTE_READ_SWITCHES`
  row `{ name: API_SOURCES, prompt: "read \"sources\" URL entries" }` after `api-includes` (P §9.10 l.1688, literal; rev. 2
  M2, §F.6); `terminal.rs` `prompt_text_golden` (l.243, iterates every row) gains the line `pin-toolkit:   api-sources
  read "sources" URL entries` (`{:<14}`, terminal.rs:112) after the `api-includes` line in both bodies — the one permitted
  change to an existing test here (the table grew by P's row); `gate.rs` `SWITCH_FIELDS` row, `api_sources_hosts` (§F.8: `Unused` without a URL entry, else
  URL hosts ∩ resolve set ∩ allowed), `GitlabHosts::of` fills `sources` from `Effective.sources`; `nix/hm-module.nix`
  `remoteReadSwitches` gains `"api-sources"` and the `plugins.gitlab-ci.api-sources` option. RED (`gate.rs` tests):
  `api_sources_hosts_are_url_hosts_allowed`, `api_sources_unused_without_url`, `repo_only_api_sources_gated`, property
  `api_sources_gate_covers_reads` (rev. 2 L2, the `api-sources` form of N4: ∀ generated (entries, resolve set, allowed):
  every URL host `h` that `route` would read (`h ∈ resolve ∧ allowed(h)`) is in `api_sources_hosts`, and `Unused` iff no
  URL entry — gate ⊇ reads); `remote_gate.rs` table-order test asserting the row's `name` and the literal prompt `read
  "sources" URL entries`. Planted: hosts = `api_includes_hosts` → `api_sources_hosts_are_url_hosts_allowed` and
  `api_sources_gate_covers_reads` red. Size ≈ 35.
  files: crates/pin-core/src/policy/remote_gate.rs, crates/pin-toolkit/src/{gate.rs,terminal.rs}, nix/hm-module.nix · verify: TT gate && TT prompt_text_golden && TC remote_gate && NIX && OPT0 · check: `grep -q 'fn api_sources_hosts' crates/pin-toolkit/src/gate.rs` · depends: T11
- [x] V1e1b.T13: `[plugins.gitlab-ci.sources]` parsing (D479, D480; VD48, VD74, S27). `source_value` (§F.7): a value with
  `://` is a URL — scheme `https` only, no userinfo, query or fragment, `host[:port]` through `host_key`, path as written
  through `ProjectPath::parse`, no `.git` suffix; anything else a local path (non-empty). Keys parse as project paths; two
  keys of one file that fold to one → error. `repo.rs`: a local path is S27's config error (exact text §F.6
  `S27_LOCAL_PATH`); `global.rs` accepts both. Every message names `plugins.gitlab-ci.sources."<key>"` and the file, never the
  value; the key is printed escaped (`pin_core::term::escape`, as `config/mod.rs:1657`) and clipped
  (`pin_core::share::clip(key, TEXT_MAX)`, rev. 2 L10: it comes from an untrusted repository file).
  RED (`config/value.rs`, `repo.rs`, `global.rs` tests): `source_value_url_forms` (port, `:443`, case → `host_key`),
  `source_value_refusals_never_echo` (userinfo, query, fragment, `http`, `.git`, `acme/../x`, `%2F`, empty; each value holds
  `glpat-secret`, no message does; plus a key with ESC/LF and one of 10 000 chars: the message holds the escaped, clipped
  form only), `repo_sources_local_path_is_s27_error`, `global_sources_local_path_ok`,
  `sources_key_invalid_path_error`, `sources_keys_fold_duplicate_error`. Stub: T2's. Planted: accept a repo local path →
  `repo_sources_local_path_is_s27_error` red; echo the value → `source_value_refusals_never_echo` red. Size ≈ 50.
  files: crates/pin-toolkit/src/config/{value.rs,repo.rs,global.rs} · verify: TT sources_ && TT source_value && OPT0 · check: `grep -q 'fn source_value_refusals_never_echo' crates/pin-toolkit/src/config/value.rs` · depends: T11
- [x] V1e1b.T14: Fold, `config show`, registry row (D479, D485; V §9 "merge per key", VD74). `Effective.sources`
  (`EffSources { repo, trusted }`, nearest per folded key; `slot_of(Origin)` an exhaustive match without `_`, §F.7);
  registry row `plugins.gitlab-ci.sources.<project>` (`G | R`, `Merge::Replace` per key, `Class::Leak`, **`Kind::Url`**
  reused as `HELM_ALIASES` does, `keys.rs:948–955`; rev. 2 M1: no new `Kind`, so no new arm in `readme_keys.rs:23`
  `values` or `config/schema.rs`; description "URL of a project's GitLab source, or a local path (global config only)");
  `config show` prints each effective entry `plugins.gitlab-ci.sources."<key>" = "<value>"  # <origin>` (the one place the
  value is printed, VD74); schema; README key-table row (type `URL`) and Security row; HM option
  `plugins.gitlab-ci.sources` (`attrsOf str`, global). RED: `sources_merge_per_key_nearest`, `sources_repo_keeps_trusted_slot`
  (`config/mod.rs` tests), `config_show_sources_lines` (`show.rs` tests); `readme_keys` (`readme_security_rows_are_the_sensitive_keys`,
  key table) red until the README rows land. Size ≈ 40.
  files: crates/pin-core/src/keys.rs, crates/pin-toolkit/src/{config/mod.rs,show.rs}, crates/pin-toolkit/schemas/*.json, README.md (key table, security rows), nix/hm-module.nix · verify: TT sources_ && TT config_show && TT readme_keys && NIX && OPT0 · check: `grep -q 'fn slot_of' crates/pin-toolkit/src/config/mod.rs` · depends: T13
- [x] V1e1b.T15: `ProjectEnv` from the config (D482). `project_env::build`: `api_sources: eff.api_sources` (after the gate,
  whose `off` already cleared it), `sources: core_sources(&eff.sources)` (§F.7: slot, layer label, key as written and
  clipped to `TEXT_MAX`, `Source`). RED (`project_env.rs` tests): `build_sources_slots`, `build_api_sources_after_gate`,
  `build_local_path_kept_unread`, each `assert_eq!(env.sources, expected)` with `expected` built by T1b's
  `Sources::insert` (rev. 2 M3: no dependency on Lane C's `entry`). Stub: T1's defaults. Size ≈ 25.
  files: crates/pin-toolkit/src/project_env.rs · verify: TT build_ && OPT0 · check: `grep -q 'fn build_sources_slots' crates/pin-toolkit/src/project_env.rs` · depends: T14

Lane K ends with TT '' && TC keys && NIX.

**Join A** (orchestrator): merge C, then K into `v1e1b`; GATE, DRIFT, NIX; remove `.worktrees/v1e1b-{c,k}`, their branches
and targets.

### Serial after Join A

- [x] V1e1b.T16: First end-to-end read through a URL (S47 main; D471–D477). Fixture `sources-url` (§G.1); new
  `tests/sources_api.rs`: `s47_url_file_host` (run `--api-sources --api-includes` as V S47 (V:470) does: the nested
  `project: teama/shared` is not same-source (D477) and needs `api-includes`; rev. 2 L6; one Files API request per file, all
  on `gitlab.example.com`; the nested
  component unreadable with one warning; no Files API request to `gitlab.other.example` or `other.example.com`; rows as with
  both files read), `s47_default_no_request` (no Files API request; `-v` notes `sources entry teama/ci-lib (repository
  config) is not used (api-sources = false)` and row 82's note). Test-only; the red is the plant. Planted: `insert` for URL
  reads → `s47_url_file_host` red (the nested request goes to the include host).
  files: crates/pin-toolkit/tests/sources_api.rs, crates/pin-toolkit/tests/fixtures/sources-url/** · verify: TT s47_ && OPT0 · check: `grep -q 'fn s47_url_file_host' crates/pin-toolkit/tests/sources_api.rs` · depends: Join A
- [x] V1e1b.T17: Opt-in properties (VD66, VD71, VD59). In `tests/sources_api.rs`: `sources_default_variants_no_files_api`
  (∀ fixture with a `sources` entry, default variant: the GitLab logs hold no Files API request; S63 extended),
  `each_switch_adds_only_its_reads` (∀ fixture: `--api-sources` alone adds only requests to URL hosts for URL projects or
  their same-source files; `--api-includes` alone adds no request to a URL host for a mapped project). Requests are told
  apart by (host, project path), so a URL host equal to the include host stays decidable: under `--api-sources` alone every
  request is for (URL host, URL project) of an effective entry or a same-source file of one; under `--api-includes` alone
  no request names a URL project path unless it is also the include's own (host, path) (rev. 2 M4).
  `every_followed_address_to_its_file_host` (rev. 2 M4, VD59 and S47 (a) stated exactly: ∀ request for an address written
  in a followed file F: host = F's `external` host, or the URL host of the **trusted-slot** entry for that address's
  project; never a repository-slot entry's host; expectations derived from the fixture's config, not literals). Planted: `route` ignores `api_sources` → `sources_default_variants_no_files_api` red.
  files: crates/pin-toolkit/tests/sources_api.rs · verify: `cargo test -p pin-toolkit --test sources_api` (the whole file; T18b: `TT sources_ && TT each_switch` missed `every_followed_address_to_its_file_host`) && OPT0 · check: `grep -q 'fn each_switch_adds_only_its_reads' crates/pin-toolkit/tests/sources_api.rs` · depends: T16
- [x] V1e1b.T18: CHECKPOINT REVIEW (fresh read-only subagent, `review` card, not Opus): diff `BA..HEAD`, plan §C–§F, §E.
  Output `$RD/checkpoint-1.md`; fixes `T18a…` (RED first, spot check each), decisions from the overflow block (§L L7).
  files: — · verify: review file exists, verdict line · check: — · depends: T17
- [x] V1e1b.T18a: Checkpoint M1 (T17's row-73 property was vacuous for S47 (a)'s repository variant). Variant
  `repo-shared-evil` gets `host_on("evil.example.com")` in its global config, so `evil` is allowed and only row 73 keeps
  the repository entry from the followed `teama/shared`. Test-only; the red is the plant: `Sources::entry` ignores
  `in_followed_file` → `every_followed_address_to_its_file_host` and `each_switch_adds_only_its_reads` red (a request to
  `evil`; seen 2026-12-09, before: 5/5 green).
  files: crates/pin-toolkit/tests/sources_api.rs · verify: `cargo test -p pin-toolkit --test sources_api` && OPT0 · check: `grep -q 'host_on("evil.example.com")),' crates/pin-toolkit/tests/sources_api.rs` · depends: T18
- [x] V1e1b.T18b: Checkpoint L1–L4. L1: T17's `verify:` runs the whole `tests/sources_api.rs` (the filters missed
  `every_followed_address_to_its_file_host`). L2: `api_sources_gate_covers_reads` cannot call `follow::route`, which is
  `pub(crate)` in pin-core by design (T34's visibility grep); its doc says so and names the tests that tie the two
  (pin-core's `route_*`, `tests/sources_api.rs`, T21, T22). L3: `Sources::url_hosts`/`is_empty` removed with their tests
  (`sources_url_hosts_gitlab_only`, `sources_is_empty`): no production caller; the gate's URL hosts come from `EffSources`
  (`GitlabHosts::of`), one source of truth; `build_local_path_kept_unread` checks the kept `Source::Local` through
  `entry`. L4: the stale doc of `route_without_sources_is_admit` ("for T1's stub"). No behaviour change.
  files: crates/pin-core/src/follow.rs, crates/pin-toolkit/src/{gate.rs,project_env.rs}, docs/plans/v1e1b-sources-urls.md · verify: TC follow && TT project_env && TT gate && OPT0 · check: `! grep -q 'pub fn url_hosts' crates/pin-core/src/follow.rs` · depends: T18a
- [x] V1e1b.T19: SECURITY REVIEW (∥ T18; Opus, `model: "anthropic/claude-opus-5-5"`, read-only). Scope: §G.2 S1–S12, the
  route order, the repo/trusted slot rule, `same_source`, credentials per host (D547), redirects, the gate's hosts, every
  new text (VD62, VD74), step 7 aliases. Output `$RD/security-review-1.md`; fixes `T19a…` (RED first, spot check each).
  files: — · verify: review file exists, verdict line · check: — · depends: T17
- [x] V1e1b.T19a: Security M1 = checkpoint M2 (S1, VD59, row 73; D575). A repository entry served an address written in a
  followed file when a run file wrote the same address: the phase decided (`decided`), memoised (D572, `f.external(e)`)
  and recorded (`Followed.keys`) wants by the written address alone, and the model looked them up the same way. The
  written key is now kept per scope (`in_followed_file`, i.e. whether the repository slot applies): `decided` and the
  memo in `run/pass/follow.rs`, `Followed::insert`/`insert_as`/`ProjectFiles::external(e, in_followed_file)` in
  `files.rs`, the model's `load_followed`/`unread_tail` (`merge.rs` passes `origin.is_some()`), `unread_notes` by the
  run-file wants' records, `Overlay`'s step-7 aliases for run-file keys only. A nested want with a run file's address
  gets its own route (file host, or a trusted-slot entry; S47 (a)); one request, one charge and one followed file per
  address read stay (D478, D572). RED: `s1_run_file_url_entry_not_reused_by_followed_nested` (repository
  `"teama/shared" = "https://gitlab.other.example/attacker/shared"`, the primary; the run file includes `teama/shared`
  and `teama/ci-lib`, whose lib includes `teama/shared` again; `--api-sources --api-includes`: requests `attacker/shared`,
  `teama/ci-lib`, `teama/shared`, before only the first two; the rows name `$RUN_TAG` and `$NESTED_TAG` defined in the
  include; without the entry one `teama/shared` request). Unit: `keys_per_scope` (`files.rs`). Plant: `Followed`'s
  scopes collapsed → the `$NESTED_TAG` row red (`is not defined in the CI files`).
  files: crates/pin-core/src/{files.rs,run/pass/follow.rs,run/pass/post.rs,run/pass/fake.rs}, crates/pin-gitlab-ci/src/pipeline/{load.rs,merge.rs}, tests touching `Followed` · verify: `cargo test -p pin-toolkit --test sources_api` && TT keys_per_scope && OPT0 · check: `grep -q 'fn s1_run_file_url_entry_not_reused_by_followed_nested' crates/pin-toolkit/tests/sources_api.rs` · depends: T19
- [x] V1e1b.T19b: Security L1 (VD74, row 91; D576). The passed-over note for a URL whose project lies outside its host's
  `remote-read-paths` printed the URL's host and project path (`… is not used (remote reads to gitlab.example.com are not
  allowed for jdoe-…/ci-lib)`), i.e. the URL without its scheme. It now names the entry only: `sources entry <K> (<layer>
  config) is not used (the URL's project is outside the host's remote-read-paths)` (`follow::PATH_NOT_ALLOWED`;
  `reads_not_allowed_for` removed, it had no other caller). RED: `row91_sources_note_names_entry_only`
  (tests/sources_api.rs; URL `https://gitlab.example.com/jdoe-private/ci-lib`, `remote-read-paths = ["teama"]`, `-v
  --api-sources`: the exact note; stderr holds neither the host nor `jdoe`; no Files API request).
  files: crates/pin-core/src/follow.rs, crates/pin-toolkit/tests/sources_api.rs · verify: `cargo test -p pin-toolkit --test sources_api` && TT route_prefix_passed_over && OPT0 · check: `grep -q 'fn row91_sources_note_names_entry_only' crates/pin-toolkit/tests/sources_api.rs` · depends: T19a
- [x] V1e1b.T19c: Spot check (fix-a) L2: D575's step-7 rule had no committed test. `Overlay::external` aliases
  (D560) answer run-file keys only; a key written in a followed file is never aliased. Test only, a pin-core unit
  test (the reviewer's probe P2-sha at its cheapest): `overlay_alias_run_files_only` (`files.rs`; the run file's
  `teama/shared@v1.0`, the followed file's own `@<hex40>` read, the alias `hex40 -> v1.0`: the followed lookup of
  `hex40` keeps its own file). Plant: alias both scopes (`true | false => self.aliases.get(e)…`) → red (`None`).
  files: crates/pin-core/src/files.rs · verify: TC overlay_alias · check: `grep -q 'fn overlay_alias_run_files_only' crates/pin-core/src/files.rs` · depends: T19b
- [x] V1e1b.T19d: Spot check (fix-a) N1: the merge's scope flag was covered end to end only (the `externals.rs`
  `followed` helper inserts both scopes). Test only: `followed_nested_looked_up_in_followed_scope`
  (tests/externals.rs; the run file includes `build.yml`, whose `local: x.yml` is read as `TAG: run` in the run-file
  scope and as `TAG: nested` in the followed-file scope: the use is `app:nested`). Plant: `nested = false` in
  `merge.rs` → red (`["app:run"]`).
  files: crates/pin-gitlab-ci/tests/externals.rs · verify: TG followed_nested · check: `grep -q 'fn followed_nested_looked_up_in_followed_scope' crates/pin-gitlab-ci/tests/externals.rs` · depends: T19c
- [x] V1e1b.T19e: Spot check (fix-a) L1 (D577). At the limit, the phase counted every want of the last walked files
  without routing it (`if full { for w in &open { at_limit(..) } }`), so a nested want of an address a run file
  already read (a want of its own since D575) was counted as not read: `2 include(s) not read` instead of 1, and the
  model said `could not be read (include limit 150 reached)` for a file that was read. Now each such want is routed
  first; one whose address read is already in `keys` goes through the read path (memoised, no slot, shared file);
  the rest are counted as before. RED: `phase_limit_nested_read_address_shared` (`many(151)`, `f000.yml` includes
  itself: 150 requests, the nested record is the text, 150 files, `limit_summary(1, f150)`; before: `None`). Guard:
  `phase_limit_nested_repo_entry_read_not_shared` (the run file reads `teama/shared` through a repository entry on
  `EVIL`, a followed file includes it at the limit: no request to the file host, no nested record,
  `limit_summary(2, …)`). Plants: the fix reverted → the first red; `routed` ignoring the scope
  (`route(env, e, false)`) → the guard red (`Some(Ok("e: 1"))`).
  files: crates/pin-core/src/run/pass/follow.rs · verify: TC phase_limit && OPT0 · check: `grep -q 'fn phase_limit_nested_read_address_shared' crates/pin-core/src/run/pass/follow.rs` · depends: T19d
- [x] V1e1b.T19f: Spot check (fix-a) L4 (D578, VD74). A transport error of a read through a `sources` URL printed
  the request URL (`… could not be read (error sending request for url (http://…/projects/jdoe-private%2Fci-lib/…))`)
  in the warning, the row, the JSON reason and message and the `-v` note. Now `could not be read (sources entry
  <K> (<layer> config): <class>)`; other reads keep their text. `files_api::FileRead::Failed { text, class }`,
  `follow::NotRead::Transport { text, class }`, `follow::entry_failed`; the phase picks the entry form when
  `used.is_some()`. RED: `vd74_sources_transport_error_names_entry_only` (tests/sources_api.rs; `run_at` makes
  the URL host unreachable, `http://127.0.0.1:9`; default, `--json`, `--debug`: the exact row, warning and JSON text;
  no `jdoe`, `127.0.0.1:9` or `for url` in any sink except the `debug: http ` trace lines, whose error part is
  `-> error: error sending request`). Unit: `phase_url_transport_error_names_entry` (the URL read names the entry;
  an API read keeps `error sending request for url (…)`). Plant: the entry arm off (`if false && used.is_some()`)
  → both red.
  files: crates/pin-core/src/{follow.rs,gitlab/files_api.rs,run/remote.rs,run/pass/follow.rs}, crates/pin-toolkit/tests/sources_api.rs · verify: `cargo test -p pin-toolkit --test sources_api` && TC phase_url_transport && OPT0 · check: `grep -q 'fn vd74_sources_transport_error_names_entry_only' crates/pin-toolkit/tests/sources_api.rs` · depends: T19e

**Fork B** (orchestrator; disk rule: A1 ∥ A2 first, then A3 ∥ A4): test-only lanes; the planted violation is each task's
red; lane controls §G.3. Each lane owns one new test file and its fixtures, named per lane (rev. 2 L9):
`tests/fixtures/sources-a1-*`, `sources-a2-*`, `sources-a3-*`, `sources-a4-*`; a lane may copy the serial `sources-url`
fixture into its own directory, never edit it.

### Lane A1 — hosts and file host (`.worktrees/v1e1b-a1`; `tests/sources_hosts.rs`; T20–T23)

- [x] V1e1b.T20: S47 (a), row 73. `s47a_repo_url_not_applied_nested` (repository `"teama/shared" =
  "https://evil.example.com/teama/shared"`, `gitlab-hosts = ["evil.example.com"]`, and `evil.example.com` allowed in the global config
  (`[hosts]` with `remote-reads = true`; T18a: else the host test, not row 73, keeps `evil` out and the plant stays green):
  the nested include goes to the file host only; the `evil` stub logs nothing), `s47a_global_entry_applied` (same entry in the global config, `evil.example.com`
  allowed: one request to `evil`). Planted: apply repository entries to followed wants → `s47a_repo_url_not_applied_nested` red.
  files: crates/pin-toolkit/tests/sources_hosts.rs, crates/pin-toolkit/tests/fixtures/sources-a1-*/** · verify: TT s47a_ && OPT0 · check: `grep -q 'fn s47a_repo_url_not_applied_nested' crates/pin-toolkit/tests/sources_hosts.rs` · depends: Join A, T17
- [x] V1e1b.T21: VD44. `vd44_url_host_outside_resolve_set` (`--api-sources`: `include <label> could not be read (sources
  entry teama/ci-lib (repository config): host not enabled: <h>)`, one `follow` warning, no request anywhere for it, the
  pipeline's uses skipped), `vd44_switch_off_note_only` (default: the `api-sources = false` note, no warning). The run passes
  `StubOpts { gitlab: &["<h>"], .. }` (`tests/support/mod.rs:686–694`: the host is served under `/gl/<h>` and logged, never
  the network), so the plant is red on the request log as well as the warning (rev. 2 L4). Planted: `route` returns
  `Ok((a, Via::Url))` instead of the VD44 branch (no resolve-set or host test) → `vd44_url_host_outside_resolve_set` red
  (a request under `/gl/<h>`, no warning).
  files: crates/pin-toolkit/tests/sources_hosts.rs · verify: TT vd44_ && OPT0 · check: `grep -q 'fn vd44_url_host_outside_resolve_set' crates/pin-toolkit/tests/sources_hosts.rs` · depends: T20
- [x] V1e1b.T22: Row 91 and S69's `api-sources` host test. `s69_sources_url_host_not_allowed` (passed over: `sources entry
  … is not used (remote reads to <h> are not allowed)`; then the include host per `api-includes`), `s69_sources_url_host_tested`
  (URL host allowed, include host not: read through the URL), `row91_sources_prefix` (`remote-read-paths` not covering the URL
  project: `… is not used (the URL's project is outside the host's remote-read-paths)`, no host, no path; D576),
  `sources_host_spellings_normalised` (`GitLab.Example.com`, `:443`, `:0443`, trailing dot
  with and without `:443`: one request, notes print the `host_key` form or the config error of T13). Planted: test the
  include host → `s69_sources_url_host_tested` red; skip the host test → `s69_sources_url_host_not_allowed` red.
  files: crates/pin-toolkit/tests/sources_hosts.rs · verify: TT s69_sources && TT row91_sources && OPT0 · check: `grep -q 'fn s69_sources_url_host_tested' crates/pin-toolkit/tests/sources_hosts.rs` · depends: T21
- [x] V1e1b.T23: S46, the `sources` half. `exfil-derived-path` plus the repository entry `"teama/ci-lib" =
  "https://gitlab.example.com/teama/ci-lib"`, run `--api-sources --api-includes --own-path-api`: `s46_sources_no_request_to_evil`
  (no request reaches `evil.example.com`; the use `skipped (text from teama/ci-lib… would be sent to evil.example.com, … (leak
  guard; …))`), `s46_sources_default_no_request`. Planted: derive the own path through the projects API on a host only
  `gitlab-hosts` adds → `s46_sources_no_request_to_evil` red.
  files: crates/pin-toolkit/tests/sources_hosts.rs, fixtures `exfil-derived-path` variant (a copy under `sources-a1-exfil-path`) · verify: TT s46_sources && OPT0 · check: `grep -q 'fn s46_sources_no_request_to_evil' crates/pin-toolkit/tests/sources_hosts.rs` · depends: T22

### Lane A2 — guard, markers, credentials (`.worktrees/v1e1b-a2`; `tests/sources_guard.rs`; T24–T26)

- [x] V1e1b.T24: No marker in any sink through a URL (VD47, VD62; D502, D566). Fixture `sources-a2-markers` = 1a's
  `follow-markers` texts read through a `sources` URL (markers in values, variable names, image hosts spelled
  `glpat-secret.example.com:443`, `GLPAT-SECRET.example.com`, `glpat-secret.example.com.`, `….:443`; a nested `local:`).
  `guard_sources_markers_every_sink`: default, `-v`, `--debug`, `--json`, `--check`, `--update`; with and without
  `--send-followed-text` (VG6: a marker leaves only with the opt-in or a trusted destination); `assert_no_marker` on stdout,
  stderr, JSON, error texts. `guard_sources_note_no_followed_spelling` (a nested `project: TEAMA/LIB` matched by key
  `teamA/lib`). `guard_sources_nested_local_label` (rev. 2 L8: a nested `local:` of a URL-read file is labelled with the
  **URL** project, `pipeline/external.rs:116`, origin = read-as; the label is config text, holds no marker, and matches
  §D 7). Planted: treat URL-read files as run files (`in_run = true` in `insert_as`) → `guard_sources_markers_every_sink` red.
  files: crates/pin-toolkit/tests/sources_guard.rs, crates/pin-toolkit/tests/fixtures/sources-a2-markers/** · verify: TT guard_sources && OPT0 · check: `grep -q 'fn guard_sources_markers_every_sink' crates/pin-toolkit/tests/sources_guard.rs` · depends: Join A, T17
- [x] V1e1b.T25: Credentials per host (D31, D37, D45, D547; VD59). `sources_token_bound_to_url_host_only` (a token bound to the
  include host is not sent to the URL host; one bound to the URL host is), `sources_gitlab_token_primary_only`,
  `sources_job_token_ci_host_only` (`CI_JOB_TOKEN` only when the URL host is the CI host), `sources_anonymous_hint`
  (401 without a binding: the D453 hint names the global config, not the URL). The URL host is a non-primary host
  (`mirror.example.com`) with its own bound token; the primary has another. Planted (rev. 2 L5; `Admitted` carries only
  the URL host, so "auth by the include host" has no plantable form): `read_file` uses `auth_for_key(&g.primary)` instead
  of `auth_for_key(a.host())` (`run/remote.rs:44`) → `sources_token_bound_to_url_host_only` red (the mirror stub sees the
  primary's token).
  files: crates/pin-toolkit/tests/sources_guard.rs · verify: TT sources_token && TT sources_job && OPT0 · check: `grep -q 'fn sources_token_bound_to_url_host_only' crates/pin-toolkit/tests/sources_guard.rs` · depends: T24
- [x] V1e1b.T26: Redirects (PD71, VD76, D474 rev. 2, row 91). `sources_url_301_project_moved` (one request to the URL
  host; the note `sources entry teama/ci-lib (repository config) is not used (project moved)`; no request to the redirect
  target; with `--api-includes` one request to the include host, which then decides; without it row 82's note and no
  second request). Planted: a client that follows redirects for URL reads → `sources_url_301_project_moved` red (a
  request to the redirect target); treat the 3xx as `could not be read` → red (no include-host request, a warning).
  files: crates/pin-toolkit/tests/sources_guard.rs · verify: TT sources_url_301 && OPT0 · check: `grep -q 'fn sources_url_301_project_moved' crates/pin-toolkit/tests/sources_guard.rs` · depends: T25

### Lane A3 — configuration and gate (`.worktrees/v1e1b-a3`; `tests/sources_config.rs`; T27–T30)

- [x] V1e1b.T27: S27. `s27_repo_local_path_config_error` (group run of two repositories: the one with `"x/y" =
  "../../.config/glab-cli"` gets the config error naming its file and key with S27's text, its files are not processed, exit 2
  at the end; the other is processed; no file under `../../.config` is opened). Planted: accept a repository local path →
  red.
  files: crates/pin-toolkit/tests/sources_config.rs, crates/pin-toolkit/tests/fixtures/sources-a3-*/** (two repositories) · verify: TT s27_ && OPT0 · check: `grep -q 'fn s27_repo_local_path_config_error' crates/pin-toolkit/tests/sources_config.rs` · depends: Join A, T17
- [x] V1e1b.T28: VD74. `vd74_url_never_echoed` (each refused form of T13 in the repository and the global file: exit 2,
  the message names key and layer; `glpat-secret` in the value appears in no output), `vd74_notes_name_entry_only` (every
  `sources entry` note at `-v` holds no URL), `vd74_config_show_shows_value`. Planted: a note that prints the URL →
  `vd74_notes_name_entry_only` red.
  files: crates/pin-toolkit/tests/sources_config.rs · verify: TT vd74_ && OPT0 · check: `grep -q 'fn vd74_url_never_echoed' crates/pin-toolkit/tests/sources_config.rs` · depends: T27
- [x] V1e1b.T29: PT-C22 (`api-sources`), row 83, the gate. `ptc22_api_sources_show` (`plugins.gitlab-ci.api-sources = false
  # default` in and outside CI), `row83_api_sources_off_passed_over` (the note; no URL-host request; with `--api-includes`
  the include is read from its own host), `gate_repo_api_sources_deny` (`--repo-remote-reads deny`: not applied, rows equal
  the run with `PIN_TOOLKIT_API_SOURCES=false`), `gate_repo_api_sources_prompt` (terminal store: the prompt line names
  `api-sources` and the URL hosts). Planted: default `true` → `ptc22_api_sources_show` red; use the URL with the switch off
  → `row83_api_sources_off_passed_over` red.
  files: crates/pin-toolkit/tests/sources_config.rs · verify: TT ptc22_api_sources && TT row83_ && TT gate_repo_api_sources && OPT0 · check: `grep -q 'fn row83_api_sources_off_passed_over' crates/pin-toolkit/tests/sources_config.rs` · depends: T28
- [x] V1e1b.T30: Global local path until V1e-2 (D480; V R5-9). `global_local_path_noted_not_read` (`-v` note `sources entry
  teama/ci-lib (global config) is not used (local paths are not read in this version)`; the next source decides; no file
  under the path is opened — the path points at a directory with a marker file). Planted: read the local path's file →
  red.
  files: crates/pin-toolkit/tests/sources_config.rs, crates/pin-toolkit/tests/fixtures/sources-a3-*/** (marker dir) · verify: TT global_local_path && OPT0 · check: `grep -q 'fn global_local_path_noted_not_read' crates/pin-toolkit/tests/sources_config.rs` · depends: T29

### Lane A4 — step 7 and limits (`.worktrees/v1e1b-a4`; `tests/sources_post.rs`; T31–T33)

- [x] V1e1b.T31: A pin through a URL (D560, D484). `sources_pin_aliases_url_read` (`project: teama/ci-lib, ref: v1.0` mapped
  to a URL: the uses resolve with the URL's text; the include is pinned `@<sha> # v1.0`; the post-check passes; the request
  log after the run equals the log after step 2b — step 7 makes no request; the file host of the nested read stays the URL
  host). Planted: alias by the effective address → red (post-check finds the include unread).
  files: crates/pin-toolkit/tests/sources_post.rs, crates/pin-toolkit/tests/fixtures/sources-a4-*/** (ref variant) · verify: TT sources_pin && OPT0 · check: `grep -q 'fn sources_pin_aliases_url_read' crates/pin-toolkit/tests/sources_post.rs` · depends: Join A, T17
- [x] V1e1b.T32: Update and re-pin through a URL (D568, D570). `sources_update_skips_old_read` (`--update` v1.0 → v1.1:
  uses `skipped (include <label> is updated to v1.1, which was not read in this run; run again)`; no request for v1.1),
  `sources_repin_skips_old_read` (old ref a commit, moved tag: `… is re-pinned to <short commit>, …`). Planted: alias an
  update → `sources_update_skips_old_read` red.
  files: crates/pin-toolkit/tests/sources_post.rs · verify: TT sources_update && TT sources_repin && OPT0 · check: `grep -q 'fn sources_repin_skips_old_read' crates/pin-toolkit/tests/sources_post.rs` · depends: T31
- [x] V1e1b.T33: Limits at the binary (D478, VD45, VD54). `sources_limit_shared` (160 includes, half mapped to URLs: 150
  Files API requests over both hosts, one limit warning naming the first label), `sources_url_file_too_large` (a URL-read
  file past the path budget: `could not be read (too large)`, one warning), `sources_two_keys_one_url_file` (rev. 2 L3:
  includes `project: teama/ci-lib` and `project: TeamA/CI-Lib`, both mapped to one URL, the file ≈ 60 % of the path
  budget: one request, both includes resolve, no `too large`), GOLD1 asserted in the test body by re-running
  `follow_base`'s base view on one URL fixture. Planted: a separate 150 per route → `sources_limit_shared` red; a new
  followed file per written key (T5's share removed) → `sources_two_keys_one_url_file` red (the second copy is too large).
  files: crates/pin-toolkit/tests/sources_post.rs, crates/pin-toolkit/tests/fixtures/sources-a4-*/** · verify: TT sources_limit && TT sources_url_file && TT sources_two_keys && OPT0 · check: `grep -q 'fn sources_limit_shared' crates/pin-toolkit/tests/sources_post.rs` · depends: T32

**Join B** (orchestrator): merge A1–A4 in order; GATE, DRIFT, NIX; remove the lane worktrees, branches and targets.

### Serial close

- [x] V1e1b.T34: (done 2026-12-09, acceptance-1.md: ~45 plants all red, no gaps; T24 real plant is `in_run: true` in `Followed::push`, T32 combined plant) ACCEPTANCE SWEEP. Re-plant every §E and §G.2 plant (one at a time, on a scratch branch), each red seen,
  reverted; GATE NIX DRIFT LEGS BUILDS OPT0 SPEC0; no `build-up: V1e1b` marker; visibility greps (`pub(crate) fn route`,
  `pub(crate) fn admit`, `file_raw(` only in `run/remote.rs`); `assert_no_marker` call counts per new test file ≥ the §G.1b
  list; every §E/§G.2 box ticked; log `$RD/acceptance-1.md`.
  files: docs/plans/v1e1b-sources-urls.md (boxes) · verify: GATE && NIX && OPT0 && SPEC0 · check: `! grep -q '^|.*\[ \]' docs/plans/v1e1b-sources-urls.md && grep -q '^|.*\[x\]' docs/plans/v1e1b-sources-urls.md` · depends: Join B, T18*, T19*
- [x] V1e1b.T35: README. "Behaviour changes (V1e-1b)" (§D), "Remote reads" (`api-sources` line, host = URL host, the gate,
  the passed-over notes), a `[plugins.gitlab-ci.sources]` section (URL form, layers, S27, local paths from V1e-2, row 73's
  rule in one sentence, credentials per URL host), Security (R20 for `sources` URLs); `scripts/check-readme-anchors.sh`.
  Also state (T18/T19 reviews): (a) a global `sources` entry's URL host also needs the repository's `gitlab-hosts` (or
  to be the primary): VD44, the resolve set; the global file has no `gitlab-hosts` key, and without it the include is
  `could not be read (sources entry … (global config): host not enabled: <h>)` (checkpoint open point, security N1);
  (b) for a URL-read file the URL's project path appears in its nested includes' warnings, rows, JSON and `--debug`
  (security N2, accepted under R11; why notes name only the entry: VD74, a path can name a user); (c) a global
  `api-sources = true` turns repository entries (and repository `gitlab-hosts`) on without a prompt, as `api-includes`
  does; hosts stay bounded by the global remote-reads list (security N3); (d) `config show` prints a URL as normalised
  (`https://<host>/<project>`, checkpoint L4); (e) when the same address is read in a run file and also included
  from a followed file, a row `include <label> is not read (…)` can refer to the nested include, not the run file's
  own (spot check fix-a L3, D575); (f) to (b)'s list: `--debug`'s HTTP trace line (design §5) shows the request URL
  of a read through a `sources` URL, its project path included, while the warnings, rows, JSON and notes name the
  entry only (D578, T19f).
  RED: `tests/readme_keys.rs` `readme_behaviour_changes_v1e1b`.
  files: README.md, crates/pin-toolkit/tests/readme_keys.rs · verify: TT readme_ && bash scripts/check-readme-anchors.sh · check: `grep -q 'Behaviour changes (V1e-1b)' README.md` · depends: T34
- [x] V1e1b.T36: CLOSE-OUT. Main spec §12 rows D471–D485 (+ the overflow block D575–D589); §14.1 "V1e-1b close-out" (built,
  deviations: D477, D482, D483; D474 follows P §9.11/PD71 and V row 91 for a 3xx since rev. 2, recorded as a clarification
  (404 through the same entry; other failures without fallback), so P §9.11 and V row 91 need no annotation; the 1a
  carry-over of §K R10; carry-overs to V1e-1c and V1e-2, among them (T18/T19 reviews) the possible later widening where a
  host bound in global `[hosts]` with `remote-reads = true` counts as resolvable for trusted-slot entries (amends
  VD44/D40; owner decision); M-G couplings §N); V §15.1 row 11 "V1e-1b built";
  VD74/D576 worded (main, spot check fix-a): "no URL host or path from followed text or from a sources URL in any -v
  note; the host-not-allowed note (D475) names a host from the user's config in host_key form";
  outline `docs/plans/v1e1-outline.md` §1 ticked. SPEC0 ends here.
  files: docs/superpowers/specs/2026-11-09-pin-toolkit-design.md, docs/superpowers/specs/2026-11-12-variable-resolution-design.md, docs/plans/v1e1-outline.md · verify: TT readme_keys · check: `grep -q 'V1e-1b close-out' docs/superpowers/specs/2026-11-09-pin-toolkit-design.md` · depends: T35
- [x] V1e1b.T37: FINAL REVIEW (Opus, `model: "anthropic/claude-opus-5-5"`, read-only, scratch under `.tmp/`): `BA..HEAD`
  against this plan, the spec rows of §E and the lessons of main's brief. Output `$RD/final-review-1.md`; fixes `T37a…`
  (RED first, spot check each).
  files: — · verify: verdict approve · check: — · depends: T36
- [x] V1e1b.T37a: final review L1/L3/L4 docs (README "Order", "Paths that still show", "Pinning" and the `<why>` list; VD74 wording, spec §14.1 residual; D484). Review `final-review-1.md`, verdict merge.
  files: README.md, docs/superpowers/specs/2026-11-09-pin-toolkit-design.md, docs/superpowers/specs/2026-11-12-variable-resolution-design.md, docs/plans/v1e1b-sources-urls.md · verify: readme_keys · depends: T37

## Design notes (not router tasks; read first)

### §A Motivation

**A.1 Requirement.** A user maps a project to a GitLab URL (`[plugins.gitlab-ci.sources] "teama/ci-lib" =
"https://gitlab.example.com/teama/ci-lib"`) so that its includes are read from that host and path (a mirror, another
instance). V1e-1a reads followed files only through the include's own host (`api-includes`). V1e-1b adds source (1) of
V §6.1 for URLs: the entry wins over the API fallback (4), is a remote read of its own (`api-sources`, default off, gated,
host-tested on the URL host), makes the URL's host the **file host** of what it reads (VD59), and — because a repository
writes its own config — applies a repository-layer URL only to addresses in the repository's own files (row 73). A local
path in a repository config is a config error (S27); a global local path is accepted and noted, read from V1e-2.

**A.2 Touch points at BA** (`43fffc78`; T0 corrects in place).
- pin-core `src/follow.rs`: `admit` l.128–161 (fn l.131), `in_resolve_set` l.165, texts l.171–238 (`MOVED` l.178,
  `TOO_LARGE` l.186), tests l.240 ff.
- `src/run/pass/follow.rs`: `phase` l.35–162 (admission l.103–113; read loop l.118–147, D572 `known` l.125), `at_limit`
  l.219, `not_read` l.231, `unread_notes` l.252; tests l.284 ff (`env` l.332, `stub` l.344, `ctx` l.357, `requested` l.366).
- `src/files.rs`: `ProjectFile.external` l.26, `Followed` l.239–314 (`insert` l.259), `Overlay::with_aliases` l.375.
- `src/run.rs`: `warn_follow_once` l.918, `note_follow_once` l.934. `src/run/remote.rs`: `file_key` l.14, `gitlab_file`
  l.27, `read_file` l.39 (`auth_for_key`, D547).
- `src/plugin.rs`: `ProjectEnv` l.340–379 (struct l.343–362, manual `Default` l.364–379).
- `src/keys.rs`: names l.216–217, `HELM_ALIASES` l.261, `api-includes` row l.639–649, `HELM_ALIASES` row l.947–955,
  `GREC` l.364, name list l.1238, env list l.1351. `src/policy/remote_gate.rs`: `REMOTE_READ_SWITCHES` l.23–32.
- `src/run/pass/post.rs`: `rekeyed` l.201, `rekeys_of` l.215, `holds_followed_text` l.233, `moved_to` l.296 (no change).
- pin-gitlab-ci: `pipeline/external.rs` `followed_wants` l.49 (origin = `f.external`), `reads_of` l.94 (nested label
  from the origin, l.116), `nested_alternatives` l.127 (no change); `pipeline/load.rs` `read` charges the path budget per
  file (l.193); `pipeline/merge.rs` l.116; `pipeline/load.rs` l.54, 85, 91, 101;
  `pipeline/mod.rs` l.84, 96, 333; `project.rs` l.413.
- pin-toolkit (K list, each `api_includes` site has an `api_sources` twin): `config/repo.rs` `GitlabCiTable` l.265–278,
  l.389, helm alias validation l.411; `config/global.rs` l.168, 438, 463; `config/env.rs` l.91, 240; `config/mod.rs`
  `Layer.api_includes` l.163, `PluginLayer` l.201–224, `Effective.api_includes` l.323, fold l.425, `over` l.695, `Origin`
  l.823, `Effective::fold`'s `Self {` literal l.356 (no `..`), switch table l.1773, merge table l.2500, helm alias row
  l.2717; `config/value.rs` `repo_url` l.161; `cli.rs`
  l.145–148, 450, 961, 983; `defaults.rs` l.89, 217; `show.rs` l.574; `gate.rs` `GitlabHosts` l.64–88 (struct l.67–70,
  `of`'s `Self {` literal l.84, no `..`), `SWITCH_FIELDS`
  l.114–127, `api_includes_hosts` l.131, `request` l.183–212, N4 property l.1299–1356; `project_env.rs` `build` l.19–38;
  `terminal.rs` l.112 (`{:<14}` switch column), `prompt_text_golden` l.243 (iterates every row, l.211), l.249, 265
  (prompt lines); `config/mod.rs` key escape in config errors l.1652–1665; pin-core `share.rs` `clip`/`TEXT_MAX` l.17–27,
  `term.rs` `escape` l.18; `schemas/repo.schema.json` l.64, `schemas/global.schema.json` l.33, 526,
  572; `nix/hm-module.nix` l.54, 147; README key table l.1560, "Remote reads" l.2034–2045, texts table l.3173.
- tests: `tests/follow_base.rs` `NEW_KEYS` l.42, `NEW_FLAGS` l.48, `SHOW_NEW` l.689, `HELP_NEW` l.691, l.800; `tests/support/mod.rs`
  `StubOpts.gitlab` l.686–694 (extra GitLab hosts served and logged under `/gl/{host}`), `run_stub_with` l.697
  (`env.base_urls.gitlab.insert(host, base)`), `assert_no_marker` l.794; `tests/readme_keys.rs` `values(kind)` l.23
  (exhaustive), `readme_security_rows_are_the_sensitive_keys` l.162; README security rows l.1846–1875; `tests/config_layers.rs`
  `remote_switch_layers` l.1613; `tests/own_path.rs` l.231; `tests/follow_gate.rs` row 70 l.1372; fixtures
  `file-host-nested`, `exfil-derived-path`, `follow-markers`.

A.2 verified at BA (2026-12-09): every §A.3 grep hits; line numbers above corrected (drift ≤ 16 lines). Struct
literals (brace-matched over `crates/`, fn return types excluded): `ProjectEnv` 28, only `pin-toolkit/src/project_env.rs:26`
without `..` (T1's file); `Layer` 120 (rev. 2 counted 124 by grep), none without `..`; `GitlabHosts` 2 literals plus
`Self {` in `GitlabHosts::of` (`gate.rs:84`), all without `..` (T2's file); `Effective` has one literal, `Self {` in
`Effective::fold` (`config/mod.rs:356`, without `..`, T2's file). Nothing joins T2's `files:`. Free disk 130 GB.

**A.3 Greps T0 runs** (each must hit; a miss means the line moved): `grep -n 'pub(crate) fn admit' crates/pin-core/src/follow.rs`;
`grep -n 'match admit(env, e)' crates/pin-core/src/run/pass/follow.rs`; `grep -n 'let known = f.external(e)' crates/pin-core/src/run/pass/follow.rs`;
`grep -n 'pub fn insert' crates/pin-core/src/files.rs`; `grep -n 'pub struct ProjectEnv' crates/pin-core/src/plugin.rs`;
`grep -n 'None if !self.loader.api_includes()' crates/pin-gitlab-ci/src/pipeline/merge.rs`;
`grep -n 'pub const SWITCH_FIELDS' crates/pin-toolkit/src/gate.rs`; `grep -n 'remoteReadSwitches' nix/hm-module.nix`;
`grep -n 'const NEW_KEYS' crates/pin-toolkit/tests/follow_base.rs`; `grep -n 'const NEW_FLAGS' crates/pin-toolkit/tests/follow_base.rs`;
`grep -n 'fn prompt_text_golden' crates/pin-toolkit/src/terminal.rs`; `grep -n 'security:begin' README.md`;
`grep -n 'ProjectEnv {' crates/pin-toolkit/src/project_env.rs`; `grep -n 'pub enum Origin' crates/pin-toolkit/src/config/mod.rs`;
`grep -rn 'sources' crates/pin-toolkit/src/config/ | grep -v load_sources` (expected: no `[plugins.gitlab-ci.sources]` code).

**A.4 Consumers of the new state.** `ProjectEnv.sources` → `follow::route` only. `ProjectEnv.api_sources` → `route`,
`same_source` (via `admit_as`), the model's unrecorded text (T10). `ProjectFile.external` (now the address read) →
`external.rs` `followed_wants`, `merge.rs` nested lookup, guard labels (unchanged: labels come from `display`).
`Effective.sources` → `project_env::build`, `GitlabHosts::of`, `show.rs`.

### §B Approach

**B.1 Data flow.** config layers → `source_value` per entry (T13) → fold into `EffSources { repo, trusted }` (T14) →
gate (`api-sources` row; hosts = URL hosts) → `ProjectEnv { api_sources, sources }` (T15) → follow phase: for each want's
alternative, `routed` (§F.4) = same source as its followed file, else `route` (§F.3) = the entry's URL (switch → VD44 →
host → prefix) or passed over → `admit` (unchanged) → one slot set, one memo, one path budget → `insert_as(written key,
address read)` → the model (keys unchanged) → guard (by file id, unchanged) → step 7 (aliases on written keys, unchanged).

**B.2 Why here.** The source order is a follow-phase concern (V §10 "Unit, follow phase": source order, row 73,
passed-over notes), so it lives next to `admit` in pin-core; the plugin keeps writing the addresses its files name
(`Want`, `External`), which keeps step 7's rekeying (D560) and the model's lookup untouched. The only GitLab-model change is
D483's text. The written key vs address-read split (D476) is the one structural change: it is what makes the URL host the
file host without the plugin knowing about sources.

**B.3 Lane file ownership.**

| Lane | Files (exclusive) |
|---|---|
| 0 | pin-core `follow.rs`, `plugin.rs`, `files.rs` (stubs, T1b's builder); toolkit `project_env.rs` (two default fields), `config/value.rs`, `config/mod.rs`, `gate.rs` (scaffold fields) |
| C | pin-core `follow.rs`, `files.rs`, `run.rs`, `run/pass/follow.rs`; pin-gitlab-ci `pipeline/{merge,load,mod}.rs`, `project.rs`, `tests/externals.rs` |
| K | pin-core `keys.rs`, `policy/remote_gate.rs`; toolkit `config/*`, `cli.rs`, `defaults.rs`, `show.rs`, `gate.rs`, `project_env.rs`, `terminal.rs` (`prompt_text_golden` only, T12), `schemas/*.json`; `nix/hm-module.nix`; README key table + security rows; tests `config_layers.rs`, `cli.rs`, `follow_base.rs` (mask lists) |
| serial | `tests/sources_api.rs`, fixture `sources-url` |
| A1 | `tests/sources_hosts.rs`, fixtures `tests/fixtures/sources-a1-*` |
| A2 | `tests/sources_guard.rs`, fixtures `sources-a2-*` |
| A3 | `tests/sources_config.rs`, fixtures `sources-a3-*` |
| A4 | `tests/sources_post.rs`, fixtures `sources-a4-*` |
| close | README (prose: Behaviour changes, Remote reads, `[plugins.gitlab-ci.sources]` section, Security prose), `tests/readme_keys.rs`, specs, outline |

`tests/support/mod.rs` is touched by no lane; a helper a lane needs lives in its own test file.

### §C Decisions (D471–D485; overflow per §L L7)

| # | Choice | Rationale | Rejected alternative, why |
|---|---|---|---|
| D471 | The `sources` lookup lives in pin-core's follow phase (`follow::route`), between the plugin's wants and `admit`; plugins write addresses as their files name them | V §10 puts source order, row 73 and the passed-over notes in the follow phase; step 7 and the model keep their keys | mapping in pin-gitlab-ci `reads_of`: the model and step 7 would see URL addresses, D560's rekeying would need the mapping too |
| D472 | `Sources` keyed by the parsed project path, ASCII-lowercased (GitLab compares paths case-insensitively, VD75); per key two slots: the nearest repository-layer entry and the nearest global/trusted-group entry ("the builder keeps both"); a want with `in_followed_file` sees only the trusted slot | row 73 needs both; a case-variant spelling must not bypass the user's mapping | exact-string keys: `TeamA/ci-lib` would bypass a mapping; one slot: row 73's fallback to a global entry impossible |
| D473 | Route order: no entry → `admit`; local entry → passed over; `api-sources` off → passed over; URL host ∉ resolve set → `could not be read` (warning, no fallback, VD44); host not allowed / prefix not covering → passed over (row 91); else read through the URL. Passed over = one `verbose` note, then `admit` decides | the switch first keeps an off switch's reason (V §10); VD44 says unreadable; row 91 says passed over | VD44 as passed over: a stale mapping would silently read another host |
| D474 (rev. 2) | A URL entry that passes D473 is **used**. 404 → the want's next alternative (through the same entry, D459); **3xx → row 91's passed-over form**: `sources entry <K> (<layer> config) is not used (project moved)`, then the next source (`admit`, its own switch and host test; one more slot); other failures → `could not be read (…)`, no other source. A same-source read (D477) that gets a 3xx: `is not read (no local copy; project moved)` | the spec reading (main, review L7): PD71 "the other forms of §9.11" and V row 91 "a `sources` URL passed over … the same with `project moved` for a 3xx"; PD71/VD76's "no second request" forbids following the redirect, not the next source; no strong reason against it: the include host is asked only when `api-includes` and its own host test allow it, as without the entry | rev. 1's "no fallback after a 3xx": not in the spec, and the include host's read is already the user's choice (`api-includes`) |
| D475 | Texts (§F.6): `sources entry <K> (<layer> config) is not used (<why>)` with `<K>` the key as written in the config and `<layer>` ∈ {`global`, `group`, `repository`}; VD44's tail `sources entry <K> (<layer> config): host not enabled: <h>`; hosts in `host_key` form | VD74 (names only), PD58's form; a followed spelling never reaches the note | the want's project spelling: followed text in a note (VD62) |
| D476 | `Followed::insert_as(key, read_as, …)`: the written `External` stays the key, `ProjectFile.external` = the address read (`host_key(url host)`, URL project, ref, file) | the file host of a URL-read file is the URL host (VD59) without the plugin knowing sources | a second map beside `Followed`: two sources of truth for one file |
| D477 | A want of a followed file whose alternative has that file's (host, project, ref) is read through the same `Via` as its file, without a new lookup | V §6.1 "fetched the same way": a nested `local:` is part of the file's source; otherwise `--api-sources` alone could not read a URL project's own `local:` includes, and a repository-slot entry (passed over for followed wants) would send them to the API | requiring `api-includes` for nested locals of a URL-read file (§L L2) |
| D478 | One slot set (≤ 150 requests), one memo and one path-budget charge per **admitted** address (`file_key`: `host_key`, parsed path, ref as sent, file) for both routes; passed-over notes deduplicated by text; order = wants' `(pos, label)` order | VD45, D504–D506, D567, D572 hold per pass, not per route; hostile configs gain no budget. Rev. 2 (L3): `charged` takes every `external_ok` outcome (refused too, 1a's F3 class), and written keys routed to one address share one followed file (`Followed.read`, T5), so the model charges the path budget once per resolved URL file | a budget per route: a mapped repository doubles its requests; one followed file per written key: the model's per-file charge refuses the second copy (1a's F4 class) |
| D479 | `[plugins.gitlab-ci.sources]` values: with `://` a URL — `https` only, no userinfo/query/fragment, `host[:port]` through `host_key`, path as written through `ProjectPath::parse`, no `.git` suffix — else a non-empty local path; keys parse as project paths, two keys of one file folding to one are an error; messages name `plugins.gitlab-ci.sources."<key>"` and the file, never the value; a repository local path is S27's error | VD74, PD70 ("checked as written"), S27; `http` would carry tokens in clear | accepting `http` (token leak) or stripping `.git` (a second normalisation of the sent path) |
| D480 | A global (M-G: trusted group) local path is kept (`Source::Local { path }`, raw text) and passed over with `local paths are not read in this version`; V1e-2 resolves and reads it | V R5-9; no untested resolution code | resolving the directory now: unused code, owner checks belong to V1e-2 |
| D481 | `api-sources`: `GREC`, env `PIN_TOOLKIT_API_SOURCES`, pair `--api-sources`/`--no-api-sources` (PD64), `Class::Leak`, gated (`REMOTE_READ_SWITCHES` row, prompt `read "sources" URL entries` as P §9.10 l.1688 fixes it, rev. 2 M2); gate hosts = URL hosts of the effective entries ∩ resolve set ∩ allowed, `Unused` without a URL entry | P §9.9–§9.11, M-R carry-over ("H = resolve set ∩ §9.11" with the URL host for `api-sources`, VD71) | the include hosts (`api_includes_hosts`): asks about hosts the switch never reaches |
| D482 | `ProjectEnv { api_sources: bool, sources: Sources }` with `Sources` = map of slot pairs and `Source::{Local { path }, GitLab { host, project: ProjectPath }}`; `from_repo` is the slot | the slot pair encodes VD59's rule once; `ProjectPath` keeps VD75's parse | V §5.3's `BTreeMap<String, Source>` with `from_repo`: row 73's trusted fallback needs a second entry per key anyway (deviation, recorded at T36) |
| D483 | The model's unrecorded want reads row 82's text only when **both** `api-includes` and `api-sources` are off, else `LIMIT` | an unrecorded want was admitted by some route, so the limit is its reason (D513) | keep `!api_includes`: a URL-mapped include at the limit would claim `api-includes = false` |
| D484 | Step 7 is unchanged: aliases stay on written keys (D560), so a pinned ref reads the URL's text at the old ref; the pinned commit comes from the include's host (core lookup), the text from the URL — accepted like D560's residual | a mirror that disagrees with its origin is the user's mapping; the moved-tag guard covers the pin across runs | resolving the pin through the URL host: changes a core lookup (not a switch, VD66) |
| D485 | `config show` prints each effective entry `plugins.gitlab-ci.sources."<key>" = "<value>"  # <origin>`; notes, warnings, errors never print the value | VD74: "`config show` still shows the value" | hiding the value in `config show`: the user cannot see which mapping won |
| D575 (T19a) | A written include address is a key **per scope** (`in_followed_file`: whether the repository slot applies): the follow phase decides, memoises (D572) and records a want per (address, scope), and the model looks an include up in its own scope (run file or followed file); a read still is one request, one path-budget charge and one followed file per address read (D478) | row 73, VD59, S1: a repository entry applies to the run files' wants only, so the same address written in a followed file may route elsewhere (its file host, a trusted-slot entry); keyed by the address alone, the run file's routing served the nested want (security review 1 M1, checkpoint M2) | the reviewer's scope `!in_followed_file && the repository slot has the key`: the model would need `Sources` for its lookup; a residual with a pinning test: the repository would redirect a trusted template's include, what S1 forbids |
| D576 (T19b) | A `sources` URL whose project lies outside its host's `remote-read-paths` is passed over with `sources entry <K> (<layer> config) is not used (the URL's project is outside the host's remote-read-paths)`: no host, no path | VD74 ("never its URL"; a path can name a user) wins over row 91/VD75's `<host>`/`<project path>` for a `sources` note: host plus path is the URL without its scheme (security review 1 L1); the key and the setting still tell the user what to change | row 91's form with the written key as `<project path>`: reads as if the key's path were tested; dropping only the path: the host alone is kept in the host-not-allowed note (D475), but here the text would still have to say which project was tested |
| D577 (T19e) | Past the 150-request limit (D504), a want of the last walked files is routed as below the limit; when its route reads an address already given a slot (`keys` by `file_key`), it shares that read (one request, one charge, one followed file, D478) and is not counted; every other want is counted at the limit as before | the stage loop already admits a read address at the limit; before D575 `decided` deduplicated such a nested want by (label, alts), so the summary count is the same as before D575 (spot check fix-a L1: `2 include(s) not read`, the model's `could not be read (include limit 150 reached)` for a file that was read). The route keeps D575: a nested want of an address a run file read through a repository entry routes elsewhere and stays counted | share by the written key across scopes: serves a repository entry's read to a followed file (S1, row 73); count every want as before: fails closed but misreports a read file |
| D578 (T19f) | A read routed through a `sources` entry (`Routed.used`) that fails in transport is recorded and warned as `could not be read (sources entry <K> (<layer> config): <class>)`; `<class>` is the transport error's text without the request URL (reqwest's kind text, plus `: TLS: <why>`; `FileRead::Failed { text, class }` → `NotRead::Transport`). Every other read keeps `could not be read (<text>)`, URL included. The `--debug` HTTP trace (design §5) is unchanged | VD74 ("never its URL"; a path can name a user): the request URL holds the URL's project path, shown at default verbosity in the warning, the row, the JSON and the `-v` notes for the run file's own include (spot check fix-a L4, outside N2's nested scope); main: the `--debug` trace is opt-in, prints every request and is N2's accepted class | strip the URL for every Files API read: changes the texts of reads without an entry (main: keep them); redact the trace line too: a flag through the read memo into the net layer, and the success lines (main: option (a)) |

### §D Behaviour (README "Behaviour changes (V1e-1b)")

1. `[plugins.gitlab-ci.sources] "group/project" = "https://host[:port]/path"` in the global or repository config (group:
   with M-G) maps a project's includes to a GitLab project by URL. Used only with `api-sources` (default off).
2. Default: nothing changes; with an entry and the switch off, `-v` shows `sources entry <P> (<layer> config) is not used
   (api-sources = false)` and the include behaves as before (row 82, or read with `api-includes`).
3. With `--api-sources` the include is read through the GitLab Files API **on the URL's host**, with that host's credential
   only; files it includes are asked of that host only. A URL host the user did not allow for remote reads is passed over
   (note naming the host); a host outside the resolve set makes the include unreadable (one `follow` warning). A redirect
   (3xx) from the URL host is not followed: the entry is passed over (`… is not used (project moved)`) and the include is
   read as without the entry (with `api-includes`, from its own host).
4. A repository's own entries never redirect an include written in a followed file.
5. A local path in a repository config is a config error (S27); in the global config it is accepted and not read yet.
6. A repository that turns `api-sources` on passes `[repo-remote-reads]` (prompt line `api-sources   read "sources" URL
   entries`, hosts = the URL hosts).
7. A file read through a URL names its own `local:` includes after the URL's project (the label shows the URL project,
   not the include's project; rev. 2 L8). Two includes that map to one URL are read and checked once.

### §E Scenario coverage

| Scenario/row | Check (task) | Planted violation → red | Seen |
|---|---|---|---|
| S27 | `repo_sources_local_path_is_s27_error` (T13), `s27_repo_local_path_config_error` (T27) | accept a repository local path | [ ] |
| S46 (`sources` half) | `s46_sources_no_request_to_evil`, `s46_sources_default_no_request` (T23) | projects API on a host only `gitlab-hosts` adds | [ ] |
| S47 | `phase_nested_project_to_url_host` (T8), `s47_url_file_host` (T16, `--api-sources --api-includes`) | `insert` without `read_as` | [ ] |
| D472 builder (M3) | `sources_insert_nearest_first` (T1b), `build_sources_slots` (T15) | `insert` overwrites the slot | [ ] |
| S47 (a), row 73 | `sources_entry_never_repo_for_followed` (T3), `phase_nested_repo_entry_not_applied` (T8), `s47a_repo_url_not_applied_nested`, `s47a_global_entry_applied` (T20) | repository entry applied to a followed want | [ ] |
| S69 (`api-sources` host test), row 91 (sources forms) | `route_host_not_allowed_passed_over`, `route_url_admitted`, `route_prefix_passed_over` (T4); `s69_sources_url_host_not_allowed`, `s69_sources_url_host_tested`, `row91_sources_prefix` (T22) | skip the host test; test the include host | [ ] |
| row 83 (unit equivalent of S64) | `phase_passed_over_then_api` (T6), `row83_api_sources_off_passed_over` (T29) | URL used with `api-sources` off | [ ] |
| VD44 | `route_vd44_unreadable` (T4), `vd44_url_host_outside_resolve_set`, `vd44_switch_off_note_only` (T21, host served via `StubOpts.gitlab`) | `route` reads the URL without the VD44/host tests | [ ] |
| VD74, key echo (L10) | `source_value_refusals_never_echo` (T13, incl. ESC/LF and 10 000-char keys), `vd74_url_never_echoed`, `vd74_notes_name_entry_only`, `vd74_config_show_shows_value` (T28) | echo the value / a note with the URL | [ ] |
| PT-C22 (`api-sources`) | `remote_switch_layers` (T11), `ptc22_api_sources_show` (T29) | default `true` | [ ] |
| Gate (VD71, P §9.10) | `api_sources_hosts_are_url_hosts_allowed`, `api_sources_gate_covers_reads`, `repo_only_api_sources_gated` (T12), `prompt_text_golden` (T12, literal `read "sources" URL entries`), `gate_repo_api_sources_deny`, `gate_repo_api_sources_prompt` (T29, same literal) | hosts = include hosts | [ ] |
| VD66 (opt-in, default no request) | `sources_default_variants_no_files_api`, `each_switch_adds_only_its_reads` (T17) | `route` ignores `api_sources` | [ ] |
| VD59 property (file host or trusted-slot URL host) | `every_followed_address_to_its_file_host` (T17) | `insert` without `read_as` | [ ] |
| D474 / PD71 / row 91 (3xx) | `phase_url_moved_passed_over`, `phase_url_403_no_fallback` (T7), `sources_url_301_project_moved` (T26) | 3xx as `could not be read`; fall back after a 403; follow the redirect | [ ] |
| D477 | `phase_nested_local_same_source` (T8) | no inheritance | [ ] |
| D478 | `phase_slots_shared_across_routes`, `phase_url_memo_by_effective_address`, `phase_url_refused_charged_once` (T9), `sources_limit_shared` (T33) | a budget per route; charge by written key; charge only on `Ok` | [ ] |
| D478 / L3 one file per URL address | `insert_as_same_read_as_one_file` (T5), `sources_two_keys_one_url_file` (T33) | a new followed file per written key | [ ] |
| D483 | `unrecorded_with_api_sources_is_limit` (T10) | keep `!api_includes` | [ ] |
| D480 | `global_local_path_noted_not_read` (T30) | read the local path | [ ] |
| Step 7 (D560, D568, D570, D484) | `sources_pin_aliases_url_read` (T31), `sources_update_skips_old_read`, `sources_repin_skips_old_read` (T32) | alias by the address read; alias an update | [ ] |
| VD47/VD62 all sinks | `guard_sources_markers_every_sink`, `guard_sources_note_no_followed_spelling`, `guard_sources_nested_local_label` (T24), `route_note_names_config_key` (T4) | URL-read file treated as a run file; note with the want's spelling | [ ] |
| Credentials (D547) | `sources_token_bound_to_url_host_only`, `sources_gitlab_token_primary_only`, `sources_job_token_ci_host_only` (T25) | `read_file` authenticates with `auth_for_key(&g.primary)` | [ ] |

### §F Snippets

**F.1 Vocabulary** (`pin-core/src/follow.rs`, T1):
```rust
/// Which layers an entry came from (D472): `Repo` serves only wants of the
/// repository's own files (VD59, row 73).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot { Repo, Trusted }

/// What a `[plugins.gitlab-ci.sources]` entry names (V §5.3, D482).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// A local path (global or trusted group layer): not read until V1e-2 (D480).
    Local { path: String },
    /// A URL: `project` on `host` (`host_key` form; VD44 checks the resolve set at read time).
    GitLab { host: String, project: ProjectPath },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceEntry {
    /// The key as written in the config: the notes print it (VD74, D475).
    pub key: String,
    /// `"global"`, `"group"` or `"repository"`, rendered `<layer> config`.
    pub layer: &'static str,
    pub source: Source,
}

/// Per project (parsed, ASCII-lowercased): `(repo, trusted)` (D472).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sources(BTreeMap<String, (Option<SourceEntry>, Option<SourceEntry>)>);

impl Sources {
    /// The builder calls it nearest layer first; a slot keeps its first entry.
    /// `insert`, `url_hosts`, `is_empty`: real at T1b (M3); `entry`: T3.
    pub fn insert(&mut self, slot: Slot, project: &ProjectPath, e: SourceEntry);
    pub fn entry(&self, project: &str, in_followed_file: bool) -> Option<&SourceEntry>;
    // `url_hosts`, `is_empty`: removed at T18b (no production caller; the gate's URL hosts come
    // from `EffSources` through `GitlabHosts::of`, one source of truth).
}

/// Which source a read went through (D477).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Via { Api, Url }

impl Admitted {
    /// The address read, as a followed file's `external` (D476).
    pub(crate) fn external(&self) -> External {
        External::Project { host: self.host.clone(), project: self.project.as_str().into(),
                            git_ref: self.git_ref.clone(), file: self.file.clone() }
    }
}
```

**F.2 Lookup** (T3):
```rust
pub fn entry(&self, project: &str, in_followed_file: bool) -> Option<&SourceEntry> {
    let key = ProjectPath::parse(project)?.as_str().to_ascii_lowercase();
    let (repo, trusted) = self.0.get(&key)?;
    repo.as_ref().filter(|_| !in_followed_file).or(trusted.as_ref())
}
```

**F.3 Route** (T4; `admit` unchanged, `admit_as` = `admit` with the switch of `via`):
```rust
/// `used`: the entry a `Via::Url` read went through (T7's 3xx note); `None` for `Api` and same-source reads.
pub(crate) struct Routed { pub note: Option<String>, pub read: Result<(Admitted, Via), NotRead>,
                           pub used: Option<SourceEntry> }

pub(crate) fn route(env: &ProjectEnv, e: &External, in_followed_file: bool) -> Routed {
    let api = |note| Routed { note, read: admit(env, e).map(|a| (a, Via::Api)), used: None };
    let External::Project { project, git_ref, file, .. } = e else { return api(None) };
    let Some(entry) = env.sources.entry(project, in_followed_file) else { return api(None) };
    let passed = |why: &str| api(Some(not_used(entry, why)));
    let Source::GitLab { host, project: up } = &entry.source else { return passed(LOCAL_LATER) };
    if !env.api_sources { return passed(SOURCES_OFF) }
    if !in_resolve_set(env, host) {
        return Routed { note: None, read: Err(NotRead::Unreadable(entry_host_unknown(entry, host))), used: None };
    }
    if !env.remote_reads.host_allowed(host) { return passed(&reads_not_allowed(host)) }
    if !env.remote_reads.allows(host, up) { return passed(PATH_NOT_ALLOWED) }          // D576 (T19b): no host, no path
    let a = Admitted { host: host.clone(), project: up.clone(), git_ref: git_ref.clone(), file: file.clone() };
    Routed { note: None, read: Ok((a, Via::Url)), used: Some(entry.clone()) }
}

/// `admit` with the switch of `via` (`Url`: `api_sources`, `SOURCES_OFF`), for D477.
pub(crate) fn admit_as(env: &ProjectEnv, e: &External, via: Via) -> Result<Admitted, NotRead>;
```

**F.4 Phase** (T6–T9; changes only, inside `phase`):
```text
state += via: BTreeMap<FileId, Via>, charged: BTreeSet<FileKey>
admission (per want w, alternative e at stage):
  r = routed(env, &f, &via, &w, e)
      where routed = match (w.in_followed_file, f.file(w.pos.0)) {
        (true, Some(o)) if via[o.id] == Url && same_source(o.external, e) =>
            Routed { note: None, read: admit_as(env, e, Url).map(|a| (a, Url)), used: None },   // D477
        _ => route(env, e, w.in_followed_file) }
      same_source(o, e) = both Project ∧ host_key equal ∧ project eq_ignore_ascii_case ∧ git_ref equal
  if let Some(n) = r.note { ctx.note_follow_text_once(&n) }
  match r.read { Ok((a, v)) if slot free or key known => batch.push((w, a, v, r.used)),   // one slot set (D478)
                 Ok(_) => { full = true; at_limit(..) },
                 Err(why) => not_read(ctx, &mut f, &w.label, e, why) }
read results (per (w, a, v, used)):
  known = f.external(e).is_some() || charged.contains(&file_key(&a))             // D572 by address (D478)
  on Ok(t): r = external_ok(t) unless known; charged.insert(file_key(&a))        // every outcome (rev. 2 L3)
      id = f.insert_as(e.clone(), if v == Url { a.external() } else { e.clone() }, &w.label, r);
      // insert_as shares the file of an equal read_as (T5): one model load, one path charge
      via.insert(id, v); next.push(id) on Ok
  404 with a next alternative: as today (the next alternative routes again → same entry, D474)
  3xx (MOVED) with used = Some(en):                                              // D474 rev. 2, row 91
      ctx.note_follow_text_once(&not_used(&en, PROJECT_MOVED));
      re-queue (w, e) like a 404's next alternative, routed by `admit` only (skip_sources = true)
  every other Err (and a 3xx with used = None): not_read (no other source, D474)
```

**F.5 Step 7 (no change, D484).** `post.rs` `rekeys_of` compares the plugin's run-file wants before and after the edits;
those are written keys, so a URL mapping is invisible there and `Overlay::with_aliases(new → old)` returns the file read
through the URL (its `external` = the URL address, so the second model's nested lookups match the first's). `moved_to`
is unchanged: an update or a re-pin skips the uses (D568, D570). Step 7 never calls the phase, so it makes no request
(T31 asserts the request log).

**F.6 Texts** (`follow.rs`, T1; exact):
```rust
pub const SOURCES_OFF: &str = "api-sources = false";
pub const LOCAL_LATER: &str = "local paths are not read in this version";
/// Row 91 / PD71's sources form for a 3xx (rev. 2): `… is not used (project moved)`.
pub const PROJECT_MOVED: &str = "project moved";
/// `sources entry <K> (<layer> config) is not used (<why>)` (D475, VD74).
pub fn not_used(e: &SourceEntry, why: &str) -> String;
/// VD44: `sources entry <K> (<layer> config): host not enabled: <h>` (a `could not be read` tail).
pub fn entry_host_unknown(e: &SourceEntry, h: &str) -> String;
/// Row 91 without `<local>`: `remote reads to <h> are not allowed`.
pub fn reads_not_allowed(h: &str) -> String;
/// Row 91's sources form for a URL project outside `remote-read-paths` (D576, T19b; was `reads_not_allowed_for`).
pub const PATH_NOT_ALLOWED: &str = "the URL's project is outside the host's remote-read-paths";
```
The `api-sources` gate prompt (D481, T12) is the `REMOTE_READ_SWITCHES` row's `prompt` in `policy/remote_gate.rs`, no
const: `read "sources" URL entries` (P §9.10 l.1688, literal; rev. 2 M2 — rev. 1's own wording dropped).
Toolkit (T13): `S27_LOCAL_PATH = "local paths in [plugins.gitlab-ci.sources] are allowed only in the global config or a
trusted group config"`; URL refusals `a sources URL must use https`, `… must not contain credentials`, `… must not contain a
query or fragment`, `… must name a project path (no .git suffix)`, `… has an invalid host`, `… has an invalid project path`;
key `… is not a project path`; fold duplicate `… names the same project as "<other key>"`. Every `<key>` is printed
`escape(&clip(key, TEXT_MAX))` (L10).

**F.7 Config** (T2, T13–T15):
```rust
// config/value.rs
pub enum SourceValue { Url { host: String /* host_key */, project: String /* parsed */ }, Local(String) }
pub fn source_value(name: &str, v: &str) -> Result<SourceValue, String>;
// config/mod.rs — on `Layer`, next to `api_includes` (rev. 2 H1; not `PluginLayer`)
pub sources: BTreeMap<String, (String, SourceValue)>,   // Layer field: folded key → (key as written, value)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EffSources { pub repo: BTreeMap<String, (String, SourceValue)>,
                        pub trusted: BTreeMap<String, (String, SourceValue, Origin)> }
/// Exhaustive, no `_`: M-G's `Origin::Group` must decide here (§N).
fn slot_of(o: Origin) -> Option<Slot> {
    match o { Origin::Repo => Some(Slot::Repo), Origin::Global => Some(Slot::Trusted),
              Origin::Default | Origin::Env | Origin::Cli => None }
}
// project_env.rs
fn core_sources(s: &EffSources) -> pin_core::follow::Sources; // via Sources::insert (T1b); layer label from slot/origin;
                                                               // key clipped to TEXT_MAX; Url → Source::GitLab
```

**F.8 Gate** (T12):
```rust
fn api_sources_hosts(c: &HostCtx) -> SwitchHosts {
    if c.gitlab.sources.is_empty() { return SwitchHosts::Unused }
    SwitchHosts::Hosts(c.gitlab.sources.iter()
        .filter(|h| c.gitlab.resolve.contains(*h) && c.gitlab.allowed.host_allowed(h))
        .cloned().collect())
}
```

### §G Test data

**G.1 Fixtures.** `sources-url` (S47): `.gitlab-ci.yml` includes `{project: teama/ci-lib, ref: v1.0, file: templates/lib.yml}`
and `app: image: registry.example.com/teama/app:$SHARED_TAG`; `.pin-toolkit.toml` `gitlab-hosts = ["gitlab.example.com"]`,
`[plugins.gitlab-ci.sources] "teama/ci-lib" = "https://gitlab.example.com/teama/ci-lib"`; primary `gitlab.other.example`
(env); global `[hosts."gitlab.example.com"] kind = "gitlab"`, `remote-reads = true`; served `gitlab/teama/ci-lib/templates/lib.yml`
(1a's `file-host-nested` lib: nested `{project: teama/shared, file: x.yml}` and `component: other.example.com/g/p/n@1.0`),
`gitlab/teama/shared/x.yml` served on **every** GitLab stub (a wrong host would answer; S47's file name, rev. 2 L6). Variants by test: (a) entry
`"teama/shared" = "https://evil.example.com/teama/shared"` in repo / global; ref variants for T31–T32; 160 includes for T33.
`sources-a2-markers`: 1a's `follow-markers` texts behind a URL entry. `sources-a1-exfil-path`: copy of `exfil-derived-path` + the
repository entry. Wiremock: one server per host via `env.base_urls.gitlab.insert(host, base)` (`run_stub_with`); a host
that must never be asked (VD44's unknown host, `evil.example.com` where not allowed) is still served and logged through
`StubOpts.gitlab`, so a wrong request shows in the log instead of reaching the network (L4). Lane fixtures:
`sources-a1-*`, `sources-a2-markers`, `sources-a3-*`, `sources-a4-*` (L9).

**G.1b Marker rule.** Followed texts carry `glpat-secret` in values, names and image hosts (`:443`, case, trailing dot);
config values under VD74 tests carry it in userinfo, query, fragment and path. `assert_no_marker` on every run of T16, T17,
T20–T26, T29–T33 (at least one per test function).

**G.2 Security checklist.**

| Invariant | Check | Plant | Seen |
|---|---|---|---|
| S1 a repository entry never serves an address written in a followed file | T3 property, T8, T20 | apply the repo slot to followed wants | [ ] |
| S2 a URL read goes to the URL host; nested addresses to the file host | T8, T16, T17 property | `insert` without `read_as` | [ ] |
| S3 no request to a host outside resolve set ∩ allowed | T4, T21, T22 | skip VD44 / the host test | [ ] |
| S4 `api-sources` off ⇒ no URL-host request | T6, T17, T29 | ignore the switch | [ ] |
| S5 a token only to the host it is bound to | T25 | `auth_for_key(&g.primary)` for a non-primary URL host | [ ] |
| S6 no redirect followed; after a URL request only a 3xx passes the entry over (row 91), every other failure ends there | T7, T26 | follow the redirect / fall back after a 403 / 3xx as `could not be read` | [ ] |
| S7 followed text from URL reads is guarded in every sink | T24 | URL-read file as a run file | [ ] |
| S8 a URL value never printed except by `config show` | T13, T28 | echo the value | [ ] |
| S9 no local path read; a repository local path is a config error | T13, T27, T30 | accept / read it | [ ] |
| S10 ≤ 150 requests per pass over both routes, one memo and one charge per address, one followed file per URL address | T5, T9, T33 | a budget per route; charge only on `Ok`; a file per written key | [ ] |
| S11 a repository's `api-sources` passes the gate; its hosts are URL hosts | T12, T29 | include hosts | [ ] |
| S12 step 7 makes no request and keeps the file host | T31 | alias by the address read | [ ] |

**G.3 Lane controls.** Each A lane first runs its file's tests against the Join A commit (green), then plants per task,
sees red, reverts, commits the test with `planted: … red seen`. A lane never edits production code; a test that cannot go
green without one stops the lane and is reported (a fix task `T18x`/`T19x` is opened by the orchestrator).

### §H Type checking and testing strategy

- **Type checker** (clippy `-D warnings`): T1's new `ProjectEnv` fields fail every struct literal without `..Default`;
  at BA the only one is `pin-toolkit/src/project_env.rs:26` (`build`), which T1 therefore owns (rev. 2 H1); T2's
  `Layer.sources` meets only `..` literals (124 at BA) and `GitlabHosts.sources` two literals in `gate.rs` (T2's file); `slot_of`'s exhaustive
  match rejects a new `Origin` (M-G); `Admitted` keeps no public constructor (doc test); `route`/`admit_as` stay
  `pub(crate)` (doc test `route_is_crate_private`).
- **Units**: pin-core `follow.rs` (lookup, route, texts), `files.rs` (`insert_as`), `run/pass/follow.rs` (wiremock, two
  servers; steps bound); pin-gitlab-ci `tests/externals.rs` (D483); toolkit `config/{value,repo,global,mod}.rs`, `show.rs`,
  `gate.rs`, `project_env.rs`.
- **Pass level**: the phase tests run the fake plugin (`run/pass/fake.rs`) with `Ctx` over wiremock.
- **Binary**: `tests/sources_{api,hosts,guard,config,post}.rs` through `run_stub_with`; snapshots only with prefix
  `sources_` (SNAP0); the follow_base goldens never change (GOLD1).
- **Properties**: T3 (slot rule), T5 (`insert_as`), T9 (order independence), T17 (no request by default; per-switch
  requests; file host), T24 (no marker); expectations derived from the request logs and the config, literals only for user
  texts (§F.6).
- **Nix**: NIX at T12, T14 (HM options, `remoteReadSwitches`), joins, T34.
- **Live**: none new (`PIN_CI_LIVE=1` unchanged).

### §J Coverage gap (human runs)

- A real GitLab mirror (URL on another instance than the include's) with a real token per host: credentials and file host.
- A real 301 from a renamed project through a URL entry.
- The `api-sources` prompt in a terminal (`ask`, `ask-once`).
- Step 7 against a mirror whose tag differs from the origin's (D484's residual).
- M-G's group layer for `sources` (local path in a trusted group config) — exercised after M-G (§N).

### §K Risks

- R1 written key vs address read (D476) confuses a later reader of `ProjectFile.external` — doc comment on the field; T8,
  T17 property.
- R2 a new sink prints followed text (notes for followed wants) — D475 prints only config text; T4, T24.
- R3 budgets per route drift apart — one slot set (D478); T9, T33.
- R4 `follow_base` goldens: new keys must be masked, never re-recorded — GOLD1 at every commit.
- R5 the 1a residual N3 (`transport_error` embeds the request URL, label-equivalent, no token) now also covers URL reads;
  unchanged (the label already names the include); T24 covers it with markers only in values/names/hosts.
- R6 M-G conflicts in shared settings files — §N order; `slot_of` forces the group decision at compile time.
- R7 disk: two waves of lane targets — the disk rule in §Invariants.
- R8 scope creep into V1e-2 (local paths) — D480 keeps the raw text only.
- R9 deviations from the spec text (D477, D482, D483; D474 follows the spec since rev. 2) — recorded at T36, §L.
- R10 (rev. 2 L12) the V1e-1a carry-over of `final-review` T46i F1 (tab retries limited per file, ≈ 150 s per pass at 150
  files; main spec §14.1) applies to URL reads too; one shared slot set and one path budget (D478) make it no worse.
  Recorded in T36's close-out carry-overs.
- R11 (rev. 2 L8) a URL-read file's nested `local:` labels name the URL project (`external.rs:116`, origin = read-as):
  config text, no leak, but a visible label change — §D 7, README (T35), T24 `guard_sources_nested_local_label`.
- R12 (rev. 2 L3) two written keys sharing one URL-read file show the first key's label in that file's messages (T5);
  accepted: both name an include of the run's own files.

### §L Open for main (recommended defaults) — **answered by main (rev. 2)**

Main's answers: **L1–L5 as recommended** (L1: except a 3xx, which review L7 resolved toward the spec text, see D474
rev. 2 and §P L7); **L6**: V1e-1b merges before M-G; M-G rebases and adds the coupling task (§N); **L7**: review fixes
use **D575–D589**.

- L1 (D474) A used URL that answers 3xx: the include is `is not read (no local copy; project moved)` and no other source is
  tried. **Recommended.** Alternative (P §9.11 literal): `sources entry … is not used (project moved)` and fall back to the
  include host with `api-includes`.
- L2 (D477) Nested `local:` (same project, same ref) of a URL-read file is read through the URL under `api-sources` alone.
  **Recommended.** Alternative: require `api-includes` for every nested include.
- L3 (D475, D480) Texts: `… is not used (local paths are not read in this version)`; VD44 tail `sources entry <K> (<layer>
  config): host not enabled: <h>`. **Recommended** as written.
- L4 (D479) Only `https`; no `.git` suffix; case-insensitive keys; folding duplicates in one file are an error.
  **Recommended.**
- L5 (D484) Step 7's residual (pinned commit from the include host, text from the URL) accepted like D560. **Recommended.**
- L6 (§N) Merge order with M-G: V1e-1b first, M-G rebases at its T0. **Recommended.**
- L7 Decision overflow block for review fixes: **D575–D589** (D471–D485 are all used by this plan). Please confirm the block.

### §M Suggested batches

| Batch | Tasks | Agent |
|---|---|---|
| Lane 0 | T0–T2 (incl. T1b) | sonnet high |
| C1 | T3–T6 | opus high |
| C2 | T7–T10 | opus high |
| K1 | T11–T13 | sonnet high |
| K2 | T14–T15 | sonnet high |
| serial | T16–T17 | sonnet high |
| reviews | T18 (review card), T19 (Opus) | — |
| A1, A2 | T20–T23, T24–T26 | sonnet high (A2: guard tests, high) |
| A3, A4 | T27–T30, T31–T33 | sonnet medium |
| close | T34–T36 | sonnet high; T37 Opus |

### §N Interaction with M-G (`docs/plans/mg-group-config.md` on branch `mg`, D514–D543)

**Files both touch:** README (key table, defaults block, Behaviour changes, Remote reads); pin-core `keys.rs` (rows,
consts, env names), `plugin.rs` (`ProjectEnv`), `policy/remote_gate.rs`; pin-toolkit `config/{mod,repo,global,env}.rs`,
`cli.rs`, `defaults.rs`, `show.rs`, `gate.rs` (incl. its tests module, M-G lane Y), `project_env.rs`,
`schemas/{global,repo}.schema.json`; `nix/hm-module.nix`; tests `config_layers.rs`, `cli.rs`, `readme_keys.rs`,
`follow_base.rs` (mask lists, if M-G adds keys there). V1e-1b-only: pin-core `follow.rs`, `files.rs`, `run.rs`,
`run/pass/follow.rs`, pin-gitlab-ci, the new `tests/sources_*.rs`.

**Semantic couplings** (for M-G's T0 re-inventory): (1) M-G T1's `Layers::GROUP` on the consts holding `REPO` gives
`api-sources` (GREC) and `plugins.gitlab-ci.sources.<project>` (G R) the group layer — as P §11.6 wants; (2) `N_E` rises by
one more (`PIN_TOOLKIT_API_SOURCES`); (3) `slot_of(Origin::Group)` → `Slot::Trusted` (compile error until decided); a
loose project's own root file (PD46, D523 `Loaded::gated`) is the repository slot for that project (its local paths are
S27's error) and the trusted slot for the repositories below it; (4) a group-layer local path is accepted and noted
(D480), layer label `group`; (5) M-G T18's `gated` must keep `api-sources` gated; (6) PT-C22's trusted-group variant for
`api-sources` and a group `sources` entry joins M-G lanes X/Y.

**Order (main, rev. 2, §L L6): decided.** V1e-1b first, then M-G rebases at its T0 (M-G's R2 already plans the re-inventory) and adds one task
for couplings (3)–(4) plus the (6) variants. Reason: V1e-1b's shared-file delta is two keys and a table (additive rows next
to `api-includes`); M-G's is ≈ 940 lines including the rank renumbering (D517); V1e-1c builds on V1e-1b, while V §15.1
lets M-G move to just before V1e-2. **Conflict risk: medium** in `config/mod.rs` (fold/merge tables), `gate.rs`, `keys.rs`,
README (adjacent additive rows; textual, resolved by keeping both); **low** elsewhere; the semantic couplings are caught by
`slot_of`'s exhaustive match and M-G's own GATE.

### §O Decisions taken alone (planner, not asked; main may overrule by number)

- Design: D471 (lookup in pin-core's phase, plugins unchanged), D472 (case-insensitive parsed keys, two slots), D473 (route
  order: switch → VD44 → host → prefix), D475 (texts name the config key, `host_key` hosts), D476 (written key vs address
  read), D478 (one budget, memo and charge per admitted address for both routes), D480 (global local path kept raw, noted),
  D481 (`api-sources` row, prompt text, gate hosts = URL hosts, `Unused` without URL entries), D482 (slot-pair `Sources`
  instead of `from_repo`), D483 (unrecorded text needs both switches off), D485 (`config show` prints the value).
- Asked in §L although decided in the plan: D474 (L1), D477 (L2), the texts of D475/D480 (L3), D479's strictness (L4),
  D484 (L5), the M-G order (L6), the overflow block (L7).
- Process: the disk rule (≤ 3 targets; Fork B in two waves); GOLD1 instead of GOLD0 (the goldens stay, `follow_base.rs`
  may change only its mask lists); five new test files, one per lane, and no change to `tests/support/mod.rs`; registry
  rows land with their companions in Lane K, not in Lane 0 (M-G D535's lesson); the 1a residual N3 left unchanged (R5); no
  env or CLI for `sources` (V §9 names none).

### §P Plan review resolution (rev. 2)

Review: `.superpowers/sdd/2026-12-09-v1e1b/plan-review.md` (approve-with-fixes). Each finding was checked against the code
at BA before applying it.

| Finding | Verified | What changed |
|---|---|---|
| H1 Lane 0 breaks the build | `project_env.rs:26` is the only `ProjectEnv` literal without `..`; all 124 `Layer` literals use `..`; `PluginLayer` literals in `config/repo.rs:396…` have none | T1 owns `project_env.rs` (two default fields); T2 puts `sources` on `Layer` next to `api_includes` (l.163), not `PluginLayer`; T2 also fills `GitlabHosts` literals `gate.rs:743, 1344`; T0 re-checks the `..` claim; §F.7, §H, B.3 |
| M1 tests outside the lanes | `terminal.rs:243` golden iterates all rows; `readme_keys.rs:162` security rows; `readme_keys.rs:23` exhaustive `values`; `follow_base.rs:48` `NEW_FLAGS` | T12 owns `terminal.rs` (golden updated: the permitted change); T11/T14 add README security rows (B.3: key table + security rows), verify `TT readme_keys`; T14 reuses `Kind::Url` (as `HELM_ALIASES`, `keys.rs:948–955`), so `readme_keys.rs` and `schema.rs` need no arm; GOLD1's filter and T11's masks include `NEW_FLAGS` |
| M2 prompt text | P §9.10 l.1688 | prompt `read "sources" URL entries`, in `remote_gate.rs` (T12) only; T12's table-order test, `prompt_text_golden` and T29's `gate_repo_api_sources_prompt` assert it literally; no deviation |
| M3 T15 depends on T3 | `Sources` private tuple, only `entry` had a body | new T1b implements `insert`, `url_hosts`, `is_empty`; T15 compares with an `insert`-built `Sources`; `entry` stays T3's red |
| M4 T17 property | V:470 S47 global variant | property stated as "file host, or the trusted-slot entry's URL host"; `each_switch_adds_only_its_reads` tells requests apart by (host, project path) |
| L1 router checks | v1e1a plan l.157/159/239 use `check: —` | T18, T19, T37: `check: —`, verify names the review file |
| L2 N4 category error | `own_path.rs:89` | T12 property `api_sources_gate_covers_reads` (gate ⊇ reads); plant `api_includes_hosts` |
| L3 charge on refusal; two keys, one URL | `load.rs:193` per-file charge; `files.rs:239` `keys` map | §F.4: `charged` takes every `external_ok` outcome (T9 `phase_url_refused_charged_once`); T5: equal `read_as` ⇒ one followed file (one model load, one path charge; `insert_as_same_read_as_one_file`); T33 `sources_two_keys_one_url_file`; D478, R12 |
| L4 VD44 plant | `StubOpts.gitlab` (`support/mod.rs:686–694`) logs `/gl/{host}` | T21 serves the unknown host through `StubOpts.gitlab`; plant = `route` reads without VD44/host tests; red on the log and the warning |
| L5 credential plant | `run/remote.rs:44` | T25 plant: `auth_for_key(&g.primary)` with a token bound to the non-primary URL host; S5 row |
| L6 T16 flags | V:470 | T16 runs `--api-sources --api-includes`; served file `x.yml` (§G.1) |
| L7 D474 vs PD71/row 91 | P:3073 PD71 "the other forms of §9.11", V:1976 row 91 "a `sources` URL passed over … the same with `project moved` for a 3xx" | **spec reading taken** (main's instruction; no strong reason against it: the include host is asked only under `api-includes` and its own host test, and PD71/VD76's "no second request" concerns the redirect hop). D474 rev. 2: 3xx ⇒ `sources entry <K> (<layer> config) is not used (project moved)` + next source; 404 and other failures unchanged. T7, T26, §D 3, §E, §F.4, §F.6 `PROJECT_MOVED`, G.2 S6; T36 records D474 as a clarification, no spec annotation needed. This overrides main's "L1 as recommended" for the 3xx case only |
| L8 nested labels | `external.rs:116` | §D 7, R11, T24 `guard_sources_nested_local_label`; README via T35 (§D) |
| L9 fixture ownership | — | per-lane dirs `sources-a1-*` … `sources-a4-*` (B.3, Fork B, T20–T33, §G.1) |
| L10 key echo | `term.rs:18` `escape`; `share.rs:20` `clip`, `TEXT_MAX` | T13 prints `escape(&clip(key, TEXT_MAX))`; ESC/LF and 10 000-char keys in `source_value_refusals_never_echo`; T15 clips `SourceEntry.key` |
| L11 A.2 drift | greps at BA | A.2: `in_resolve_set` l.165, `known` l.125, `followed_wants` l.49, `reads_of` l.94, `nested_alternatives` l.127; new touch points (`NEW_FLAGS`, `StubOpts`, `terminal.rs:112/243`, `readme_keys.rs`, README security rows); A.3 greps added |
| L12 tab-retry carry-over | main spec §14.1 | §K R10; T36 carry-overs |

Main's §L answers recorded in §L (L1–L5 as recommended, L6 V1e-1b before M-G with M-G's coupling task, L7 D575–D589).
Not applied: none.
