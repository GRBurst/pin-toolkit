# Plan: v1e2b-check-upstream

<!-- task-router plan v1. Edit only checkboxes; change the plan with amend_plan. -->

Request: build V1e-2b of `docs/plans/v1e2-outline.md` (row V1e-2b, §3, the V1e-2b rows of §4 and §5, §7 Q2; decisions
D670–D687, overflow left D688–D694): the remote-read switch `check-upstream`, and the N1 widening (option B). Spec: V
`docs/superpowers/specs/2026-11-12-variable-resolution-design.md` §5.4 step 2b, §6.1 "Check upstream" and "File host",
§9, §10, VD44, VD58, VD59, VD66, VD71, VD75, VD76, S48, S49, S53, S69 (d), rows 74 and 91, §15's open point on the two
404s; P `docs/superpowers/specs/2026-11-12-projects-policy-design.md` §9.8–§9.11, §11.6, PD49, PD56, PD58, PD64, PD70,
PD71, PT-C22, PT-C34 (k); main spec `docs/superpowers/specs/2026-11-09-pin-toolkit-design.md` §14.1 (V1e-1b close-out
N1, M-G close-out 2). Built on `docs/plans/v1e2a-local-sources.md` ("2a").

Branch and review status:
- Branch `v1e2b`, worktree `/home/pallon/projects/pin-toolkit/.worktrees/v1e2b`, from `integrate-v1e` (V1e-1d, V1e-2a and
  release 0.2.0 merged). **BA = `3e632a25`** (its tip, T0; a named commit, never `merge-base`, D343). Planned against
  `v1e2a` at `32793999`; T0 corrected §A.2. Lanes 0, C and K run one after the other in this one worktree (main,
  2026-12-25): no Fork A, no Join A; GATE, NIX and DRIFT run where Join A stood.
- Review dir `$RD = /home/pallon/projects/pin-toolkit/.superpowers/sdd/2026-12-25-v1e2b/` (not committed). §O is the
  owner's plain-language overview (copy: `$RD/overview.md`). The owner answered Q1 (a) and (b) on 2026-12-25 and said to
  continue (§L).
- Plan review: `$RD/plan-review.md`, "accept with fixes"; every finding is applied, §P says where.

Invariants (as 2a §Invariants, with these values):
- GATE, NIX, DRIFT, TC, TG, TT and `env.sh` as in 2a; `<name>` = `v1e2b` (serial) or `v1e2b-<lane>`. DENY and STATIC are
  not needed: no Cargo file changes (CARGO0 against BA).
- **Disk**: at most two targets at once (2a's rule: the serial target is deleted before a Fork; ≥ 45 GB free per lane
  opened).
- SNAP0: no `.snap` modified or deleted vs BA; new ones only with prefix `upstream_`; no `.snap.new`. GOLD1 (as V1e-1b):
  the `follow_base__*` goldens never change, and `tests/follow_base.rs` changes only its mask lists `NEW_KEYS`,
  `NEW_FLAGS`, `SHOW_NEW`, `HELP_NEW` (T10). DRIFT1 as V1e-1b. SPEC0 `git diff --quiet "$BA" -- docs/superpowers` until
  T30. OPT0 = SNAP0 && GOLD1 && DRIFT1 && CARGO0.
- One task = one commit, `git -c commit.gpgsign=false commit`, `V1e2b.Tn: <summary>`, body `red seen: <test>: <failure>`
  and `planted: <what> -> <test> red seen`, plus its `check:` and `verify:` commands.
- RED first against a typed wrong stub (no `todo!`), one failing check at a time. Existing tests are preserved; the only
  permitted changes are listed in the task that makes them. ≤ 50 production lines per task, else split with a letter
  suffix.
- Tests write only under `$CARGO_MANIFEST_DIR/.tmp/`; repositories come from `pin_core::test_support::repo` (D659),
  GitLab is wiremock. A test that serves 503 sets `PIN_TOOLKIT_RETRY_ATTEMPTS=1` (binary) or serves 500 (phase): 503 is
  retried otherwise.
- Layering: pin-core stays generic; `gix` stays in `git/read_at.rs`; the plugin `pin-gitlab-ci` is not touched.
- Build-up allowance (D337): `// build-up: V1e2b.Tn`; T28 checks that none is left.

## V1e-2b: check-upstream, opt-in, and the N1 widening (≈ 370 production lines, ≈ 1 600 test lines; 33 tasks, 12 with production code) (branch: v1e2b; depends: V1e-2a merged, BA)

Acceptance:
- S48 (all variants), S49, S53's `check-upstream` variant, S69 (d), PT-C22 (`check-upstream`), PT-C25 (this read's
  share: which hosts are asked, and with which token), PT-C34 (k)'s `check-upstream` case, rows 74 and 91
  (`check-upstream` parts), the gate and its prompt line, the no-credential note (r4 L3), the CI-twin property, the N1
  widening: each by the test §E names. Every §E and §G.2 plant seen red.
- A default run makes no request (VD66); `check-upstream` alone adds only requests for files that a local copy has.
- OPT0 at every commit; GATE, NIX, DRIFT green at the joins and T28; no build-up marker left.

### Lane 0 — base and scaffold (serial; worktree `v1e2b`; target `.target-v1e2b`)

- [x] V1e2b.T0: Base and inventory. Record BA; GATE and NIX at BA into `$RD/base.md`. Run every §A.3 grep, correct §A.2
  in place and end it with a line starting `A.2 verified at BA (`. Count `ProjectEnv {`, `GitlabHosts {` and `Layer {`
  literals without `..` (a new one joins T1's, T13's or T10's `files:`). List every test that enumerates the switches
  (§A.3 last grep); one that §A.2 lacks joins T10's or T11's permitted changes. Confirm that 2a's T38 to T40 are closed
  and that security review 5's L1 is fixed on `main` (§R). Free disk. No production code.
  files: docs/plans/v1e2b-check-upstream.md · verify: GATE · check: `grep -q '^A.2 verified at BA (' docs/plans/v1e2b-check-upstream.md` · depends: —
- [x] V1e2b.T1: Vocabulary and stubs (D670, D672, D673; §F.1). `plugin.rs`: `ProjectEnv.check_upstream: bool` (default
  `false`). `follow.rs`: `enum Upstream { Local, Ask(Admitted), Refused(String) }` (pub(crate)), `upstream(env, a, l) ->
  Upstream` as a typed wrong stub (`Local`), `Sources::found(project, in_followed_file) -> Option<(Slot, &SourceEntry)>`
  for real with `entry` = `found` without the slot. `project_env.rs` `build`: `check_upstream: false` (build-up; T12
  fills it). RED: `sources_found_names_slot` (repository entry and trusted entry, both flags; stub: always
  `Slot::Repo`). Behaviour unchanged. Size ≈ 35.
  files: crates/pin-core/src/{plugin.rs,follow.rs}, crates/pin-toolkit/src/project_env.rs · verify: TC follow && TT project_env && OPT0 · check: `grep -q 'pub(crate) enum Upstream' crates/pin-core/src/follow.rs` · depends: T0

**Fork A** (orchestrator; disk rule): delete the serial target; open lanes C and K from the T1 commit. Their files are
disjoint (§B.3).

### Lane C — the check in the follow phase (`.worktrees/v1e2b-c`; ∥ K; T2–T9; legs C1 T2–T4, C2 T5–T8, C3 T9a, T9)

- [ ] V1e2b.T2: Branch-like (D671; VD58). `fn branch_like(git_ref: Option<&str>, l: &Located) -> bool` (§F.2). RED
  (`follow.rs` tests): `branch_like_table`: no ref → yes; found at `refs/remotes/origin/R` → yes; only at `refs/heads/R`
  → yes; found at `refs/tags/R` → no; a 40-hex commit → no; a branch whose name is 40 hex →
  no; 39 hex and upper-case hex found as branches → yes. Property `branch_like_iff_no_tag_no_sha` (∀ ref × refname of
  the table: the result equals the definition of V §6.1, written out in the test). Stub: `true`. Planted: test the ref's
  text for `refs/tags/` instead of the copy's → red. Size ≈ 8.
  files: crates/pin-core/src/follow.rs · verify: TC branch_like && OPT0 · check: `grep -q 'fn branch_like_iff_no_tag_no_sha' crates/pin-core/src/follow.rs` · depends: T1
- [ ] V1e2b.T3: Who may be asked (D672, D687; VD71, VD75, D444's order). `may_read`, the one host test, and `upstream`
  for real (§F.2): switch, then `branch_like`, then `may_read` (resolve set, allowed host, `remote-read-paths`); `Ask`
  holds the copy's own address. RED:
  `upstream_off_is_local`, `upstream_tag_and_sha_local`, `upstream_host_not_enabled`, `upstream_host_not_allowed`,
  `upstream_path_not_covered` (the reasons as §F.3), `upstream_asks_the_copys_address` (the include's host differs from
  the copy's origin host: the address asked is the one the local read is recorded under), property `upstream_ask_iff` (∀
  switch × ref kind × resolve set × {not allowed, allowed, prefix that covers, prefix that does not}: `Ask` ⟺ all
  conditions). Stub: T1's `Local`. Planted: skip the allowed-host test → `upstream_ask_iff` red; test the host before
  the switch → `upstream_off_is_local` red (off with a host that is not allowed: `Refused`). Size ≈ 35.
  files: crates/pin-core/src/follow.rs · verify: TC upstream_ && OPT0 · check: `grep -q 'fn upstream_ask_iff' crates/pin-core/src/follow.rs` · depends: T2
- [ ] V1e2b.T4: The lines (D673, D674; VD58, r4 L3; §F.3). `follow.rs`: `upstream_failed`, `upstream_refused`.
  `run/remote.rs`: `unbound_refusal(text) -> bool`, next to the code that writes the hint. `run.rs`:
  `Ctx::warn_follow_text_once(text)`: one `follow` warning per text and run, counted by D505's cap of 50; when the cap
  hides one, the summary has D686's wording. RED:
  `upstream_texts_as_in_f3` (no ref → `HEAD`; a ref with ESC and LF is escaped, one of 10 000 characters is cut),
  `unbound_refusal_iff_hint` (∀ status in {400, 401, 403, 404, 409, 500} × {anonymous, private token, job token},
  through `gitlab_file`: true ⟺ status ∈ {401, 403, 404} ∧ anonymous), `warn_follow_text_once_counts_in_cap` (51 texts →
  50 and the summary of D686; 51 include warnings → 50 and today's summary; the next pass starts anew). Stubs: empty
  text, `false`, no-op. Planted: `unbound_refusal` = "starts with `HTTP 40`" → `unbound_refusal_iff_hint` red (400; a
  token with 404); always today's summary → `warn_follow_text_once_counts_in_cap` red. Size ≈ 48.
  files: crates/pin-core/src/{follow.rs,run.rs,run/remote.rs} · verify: TC upstream_texts && TC unbound_ && TC warn_follow_ && OPT0 · check: `grep -q 'fn unbound_refusal_iff_hint' crates/pin-core/src/run/remote.rs` · depends: T3
- [ ] V1e2b.T5: The phase asks GitLab first (D670, D687; §F.4). The batch holds a `Read` per slot, from `first_read`: a
  `Via::Local` read goes through `upstream`: `Ask(u)` → `Read::Request`, sent with `ctx.gitlab_file(&u)`, the copy
  unread; `Refused(why)` → `Read::Copy`, and, once the copy gave a text, the `verbose` note `upstream_refused` for a run
  file's include only (D672, D676); `Local` → `Read::Copy`, as 2a. GitLab's text is used as the file's text: no read
  note (D655), charged without a blob id. RED (phase tests, builder repositories + wiremock): `phase_upstream_text_wins`
  (switch on, stale copy: GitLab's text, one request, no line), `phase_upstream_off_no_request`,
  `phase_upstream_tag_sha_no_request`, `phase_upstream_asks_origin_host_only` (`sources` path whose origin host differs
  from the include's: the include's server logs nothing), `phase_upstream_refused_note` (host not allowed: no request,
  the copy's text, one note, no warning; the same want in a followed file: no line),
  `phase_upstream_url_entry_unaffected` (`api-sources` and `check-upstream` on, a copy that has the file, a URL entry on
  `MIRROR`: one request, to `MIRROR`, none to the copy's origin, no line of §F.3; `api-sources` off: the entry is passed
  over and the copy's origin is asked once), property `phase_upstream_requests_iff_copy_has_file` (∀ {the copy has the
  file, has it over 1 MiB, no such file, no such ref, unusable, no copy} × switch, `api-includes` off: requests = 1 ⟺ on
  ∧ the copy has the file with at most 1 MiB; over 1 MiB: `could not be read (too large)`, on and off, D685). Stub: T4's
  phase (the copy is always read). Planted: read the copy first while on → `phase_upstream_text_wins` red; ask the
  include's host → `phase_upstream_asks_origin_host_only` red; `route` looks into the copies before the URL entry →
  `phase_upstream_url_entry_unaffected` red. Size ≈ 45.
  files: crates/pin-core/src/run/pass/follow.rs · verify: TC phase_ && TT '' && OPT0 · check: `grep -q 'fn phase_upstream_requests_iff_copy_has_file' crates/pin-core/src/run/pass/follow.rs` · depends: T4
- [ ] V1e2b.T6: The copy is the fallback (D674, D675, D676; VD58, VD76; §F.4). `fall_back`: after the round's requests
  have ended, the copy's text, then one line. RED: `phase_upstream_failure_reads_copy` (table: 500, too large, not
  UTF-8, refused connection, 401/403/404 with a token → the copy's text and one warning; 401/403/404 without a
  credential, 301 → the copy's text and one note, no warning; every row one request, and none to the redirect's target),
  `phase_upstream_transport_names_no_url` (the line has the error's class, not the request URL),
  `phase_upstream_line_once` (three files of one `project@ref`: one line), `phase_upstream_copy_unreadable` (a copy that
  is not UTF-8, once with GitLab's 500 and once with a host that is not allowed: `could not be read (not UTF-8)`, and no
  line that says the copy was read), `phase_upstream_copy_read_only_on_failure` (D676; a `#[cfg(test)]` count of blob
  reads in `LocalReads`: 0 after a 200, 1 after a 500). Stub: T5's (a failure is `not_read`). Planted: a warning for
  every failure → the no-credential rows red; a 301 taken for another source (`MOVED && used`) → the 301 row with a
  `sources` path red; print the "not asked" note before the read → `phase_upstream_copy_unreadable` red; read the copy
  before the request → `phase_upstream_copy_read_only_on_failure` red. Size ≈ 35.
  files: crates/pin-core/src/run/pass/follow.rs, crates/pin-core/src/run/remote.rs · verify: TC phase_ && TT '' && OPT0 · check: `grep -q 'fn phase_upstream_failure_reads_copy' crates/pin-core/src/run/pass/follow.rs` · depends: T5
- [ ] V1e2b.T7: Bounds and sharing (D677; VD43, VD45, D478, D572). Test-only unless a red needs a guard (≤ 15 lines,
  named in the commit). RED: `phase_upstream_one_slot` (160 wants of a copy, every request 500: 150 requests, 150 files
  from the copy, one limit warning: request and fallback share the slot), `phase_upstream_memo_two_passes` (two passes
  of one run: one request, one line), `phase_upstream_and_api_one_file` (one address through the check and through
  `api-includes`: one request, one followed file), `phase_upstream_checked_per_text` (GitLab's text does not parse, the
  copy's does: `could not be read`, no fallback after a text, D677), `phase_upstream_order_independent` (shuffled wants,
  mixed outcomes: equal records and lines). Planted: a slot for the request and one for the fallback →
  `phase_upstream_one_slot` red; read the copy after a text that `external_ok` refused →
  `phase_upstream_checked_per_text` red.
  files: crates/pin-core/src/run/pass/follow.rs · verify: TC phase_ && OPT0 · check: `grep -q 'fn phase_upstream_one_slot' crates/pin-core/src/run/pass/follow.rs` · depends: T6
- [ ] V1e2b.T8: Nested includes and components (D678, D679; V §6.1 "fetched the same way"). Test-only unless a red needs
  a change (as T7). RED: `phase_upstream_nested_same_copy_checked` (GitLab's new `x.yml` includes `y.yml`, which the
  copy has: `y.yml` is asked too, two requests), `phase_upstream_nested_new_file_needs_api_includes` (it includes
  `new.yml`, which the copy lacks: no request, `is not read (local copy lib has no file new.yml at
  refs/remotes/origin/HEAD; api-includes = false)`; with `api-includes` one request, read),
  `phase_upstream_component_asks_found_template` (the copy has only the second template: only that one is asked),
  `phase_upstream_component_404_reads_copy` (404 for the first template, which the copy has: the copy's text, the second
  template not asked). Planted: a 404 moves to the next alternative → `phase_upstream_component_404_reads_copy` red.
  files: crates/pin-core/src/run/pass/follow.rs · verify: TC phase_ && OPT0 · check: `grep -q 'fn phase_upstream_component_404_reads_copy' crates/pin-core/src/run/pass/follow.rs` · depends: T7
- [ ] V1e2b.T9a: Refactor: one host test (D687; §F.5). `admit_on` and `try_url` call `may_read` instead of their own
  copies of it; the order and every text stay. No new behaviour: `TC route_`, `TC admit` and `TC phase_` list the same
  tests, all green, before and after (both runs in the commit body). Planted: `may_read` skips `remote-read-paths` →
  `admit_prefix_segment_bounded` and `route_prefix_passed_over` red. Size ≈ 25.
  files: crates/pin-core/src/follow.rs · verify: TC route_ && TC admit && TC phase_ && OPT0 · check: `test "$(grep -c 'remote_reads.host_allowed(' crates/pin-core/src/follow.rs)" -eq 1` · depends: T8
- [ ] V1e2b.T9: N1 widening in the route (D682; amends VD44/D40; §F.5). `host_enabled(env, slot, key)`: the resolve set,
  or `Slot::Trusted` and a host the global `[hosts]` allows for remote reads; `may_read` gains the slot. `try_url` takes
  it from `found`; `upstream` passes `Repo` (Q1 (a)); `admit_on` takes it too: `Trusted` for a same-source read of a
  URL-read file (D477), `Repo` for every other. RED: `route_trusted_host_widened`, `route_repo_entry_not_widened` (the
  same host and `[hosts]` entry, repository slot: `host not enabled`), `route_trusted_host_not_in_hosts` (VD44 kept),
  `route_trusted_widened_prefix_kept` (`remote-read-paths` that does not cover: passed over),
  `phase_widened_nested_same_source` (a nested `local:` is read from the same host),
  `phase_widened_nested_other_project` (`project: other/x` with `api-includes`: `host not enabled`, no request),
  property `route_widened_iff` (∀ slot × in resolve set × allowed: read ⟺ allowed ∧ (in the set ∨ trusted)). Existing
  `route_vd44_unreadable` (a repository entry) stays as it is. Planted: widen both slots →
  `route_repo_entry_not_widened` red. Size ≈ 20.
  files: crates/pin-core/src/{follow.rs,run/pass/follow.rs} · verify: TC route_ && TC phase_ && TT sources && OPT0 · check: `grep -q 'fn route_repo_entry_not_widened' crates/pin-core/src/follow.rs` · depends: T9a

Lane C ends with TC '' && TT ''.

### Lane K — the switch, its layers and the gate (`.worktrees/v1e2b-k`; ∥ C; T10–T13)

- [ ] V1e2b.T10: The key `plugins.gitlab-ci.check-upstream` (D680; P §9.8, §11.6, PT-C22). Mirrors `api-sources` row for
  row (§A.2 K): `keys.rs` names `CHECK_UPSTREAM`, `GITLAB_CI_CHECK_UPSTREAM` and the row (§F.6); serde fields in
  `repo.rs` and `global.rs`, `env.rs`, the `cli.rs` pair, `defaults.rs`, fold and `Effective.check_upstream`; the
  `show.rs` line after `api-sources`; schemas regenerated; README key-table and Security rows, and the line in README's
  `config show` block (l.1815), without which `readme_defaults_block_equals_config_show` is red. RED:
  `tests/config_layers.rs` `check_upstream_layers`, called by `remote_switch_layers` (default `false  # default` in and
  outside CI; global, repository, env, flag; env `false` beats a repository `true`; `--no-check-upstream` beats env
  `true`), and `remote_switch_layers_group` extended by the key. Stub: none (no key → red). **Permitted changes** (each
  gains the new key, nothing else): `keys.rs` name and env lists (42 → 43), the tables in `config/mod.rs`, `cli.rs`,
  `show.rs` tests, `tests/cli.rs` (two lists), `tests/follow_base.rs` masks. Planted: default = `!is_ci` (`ByCi`) →
  `remote_switch_layers` red. Split T10a (key, layers, env, CLI, README rows) / T10b (show, schemas, masks) only if > 50
  lines. Size ≈ 45.
  files: crates/pin-core/src/keys.rs, crates/pin-toolkit/src/{config/mod.rs,config/repo.rs,config/global.rs,config/env.rs,cli.rs,defaults.rs,show.rs}, crates/pin-toolkit/schemas/*.json, README.md (key table, security rows, `config show` block), crates/pin-toolkit/tests/{config_layers.rs,cli.rs,follow_base.rs} · verify: TC keys && TT remote_switch && TT follow_base && TT readme_ && OPT0 · check: `grep -q 'plugins.gitlab-ci.check-upstream = false' README.md && grep -q 'PIN_TOOLKIT_CHECK_UPSTREAM' crates/pin-core/src/keys.rs` · depends: T1
- [ ] V1e2b.T11: The gate (D681; P §9.10, VD71, M-R carry-over). `remote_gate.rs`: a `REMOTE_READ_SWITCHES` row after
  `api-sources`, prompt `ask GitLab first for branch includes that have a local copy` (P l.1731, literal). `gate.rs`:
  the `SWITCH_FIELDS` row; its `hosts` = `api_includes_hosts` (resolve set ∩ allowed; its doc comment names both
  switches). `nix/hm-module.nix`: `remoteReadSwitches` and the option `plugins.gitlab-ci.check-upstream`. RED:
  `check_upstream_row_follows_api_sources` (name and prompt), `repo_only_check_upstream_gated` (`deny`: the line names
  the switch and the host, and the switch is off afterwards), property `check_upstream_gate_covers_reads` (∀ resolve set
  × allowed × copy host: a host that §F.2's rule would ask is a gate host). **Permitted changes**: `terminal.rs`
  `prompt_text_golden` gains the line `pin-toolkit:   check-upstream ask GitLab first …` in both bodies (the column
  stays `{:<14}`); `switch_fields_match_table` sets the field; the name list in `remote_gate.rs`;
  `tests/config_layers.rs` "unknown read" lists the fourth name. Planted: hosts = the primary only →
  `check_upstream_gate_covers_reads` red; no `SWITCH_FIELDS` row → `switch_fields_match_table` red. Size ≈ 25.
  files: crates/pin-core/src/policy/remote_gate.rs, crates/pin-toolkit/src/{gate.rs,terminal.rs}, crates/pin-toolkit/schemas/*.json, crates/pin-toolkit/tests/config_layers.rs, nix/hm-module.nix · verify: TC remote_gate && TT gate && TT prompt_text && TT config && NIX && OPT0 · check: `grep -q 'ask GitLab first for branch includes' crates/pin-core/src/policy/remote_gate.rs` · depends: T10
- [ ] V1e2b.T12: `ProjectEnv` gets the value after the gate (D680; VD71). `project_env::build`: `check_upstream:
  eff.check_upstream`; T1's marker goes. RED: `build_check_upstream_after_gate` (as `build_api_sources_after_gate`:
  denied → `false`, allowed → `true`). Stub: T1's `false`. Size ≈ 2.
  files: crates/pin-toolkit/src/project_env.rs · verify: TT build_ && OPT0 · check: `grep -q 'fn build_check_upstream_after_gate' crates/pin-toolkit/src/project_env.rs` · depends: T11
- [ ] V1e2b.T13: The gate knows the widened hosts (D683). `GitlabHosts.trusted_sources`: the URL hosts of the trusted
  slot; `api_sources_hosts` = allowed ∩ (resolve set ∪ trusted URL hosts), for the hosts of `sources`. RED:
  `api_sources_gate_names_widened_host` (the repository sets only `api-sources = true`, the global file maps a project
  to a host outside the resolve set and allows it: the request names that host),
  `api_sources_gate_repo_entry_not_widened`. **Permitted change** (stronger, not weaker): in
  `api_sources_gate_covers_reads` the restated rule of `route` gains "or a trusted entry's host" (D682). Planted: keep
  the resolve-set filter alone → `api_sources_gate_names_widened_host` red (a read that the prompt does not name). Size
  ≈ 15.
  files: crates/pin-toolkit/src/gate.rs · verify: TT gate && TT api_sources && OPT0 · check: `grep -q 'fn api_sources_gate_names_widened_host' crates/pin-toolkit/src/gate.rs` · depends: T12

Lane K ends with TT '' && TC keys && NIX.

**Join A** (orchestrator): merge C, then K into `v1e2b`; GATE, DRIFT, NIX; remove `.worktrees/v1e2b-{c,k}`, their
branches and targets. Only now does the binary have both the switch and the check, so every binary-level test comes
after this join.

### Serial — first end-to-end run and reviews

- [ ] V1e2b.T14: S48 end to end (VD58). New helper `tests/support/upstream.rs` with the whole interface of §G.1, which
  Fork B's lanes only read (included with `#[path]`, `tests/support/mod.rs` untouched). `tests/check_upstream.rs`:
  `helper_covers_its_interface` (each part of §G.1 used once: a second checkout with another origin, a tag, a redirect,
  a global, a group and a repository config, env and flags, a scripted terminal, a token in the log; each of `run`'s own
  checks panics when its condition is broken), `s48_default_reads_copy` (no request; `TAG` pinned; the `-v` note names
  `../lib`, `refs/remotes/origin/HEAD` and the commit), `s48_on_asks_gitlab` (∀ of flag,
  `PIN_TOOLKIT_CHECK_UPSTREAM=true`, global key: exactly one Files API request, and `skipped ($TAG is also used at
  teama/ci-lib:build.yml:7 (script))`). Test-only. Planted: `ByCi` → `s48_default_reads_copy` red (a request); read the
  copy first while on → `s48_on_asks_gitlab` red (`TAG` pinned).
  files: crates/pin-toolkit/tests/{support/upstream.rs,check_upstream.rs} · verify: `cargo test -p pin-toolkit --test check_upstream` && OPT0 · check: `grep -q 'fn s48_on_asks_gitlab' crates/pin-toolkit/tests/check_upstream.rs` · depends: Join A
- [ ] V1e2b.T15: Properties (V §10). In `tests/check_upstream.rs`, over S48's scenes: `upstream_default_no_request`
  (VD66), `upstream_adds_only_its_requests` (with the switch alone: at least one Files API request, and each names a
  file that a checkout of the scene has at a branch, at that checkout's origin host),
  `upstream_checkouts_bytes_unchanged` (also with `--update`), `upstream_group_equals_inside_app` (P5: equal rows from
  the group folder and from inside `app`), `upstream_second_run_no_edit`, `upstream_no_follow_no_request` (V §9:
  `--check-upstream --no-follow`). The second and third property are the helper's own checks, which `run` makes in every
  later scene too (§G.1), so T18–T27 need no list of scenes. Planted: ask for files that no copy has →
  `upstream_adds_only_its_requests` red; the phase ignores `follow` → `upstream_no_follow_no_request` red.
  files: crates/pin-toolkit/tests/check_upstream.rs · verify: `cargo test -p pin-toolkit --test check_upstream` && OPT0 · check: `grep -q 'fn upstream_adds_only_its_requests' crates/pin-toolkit/tests/check_upstream.rs` · depends: T14
- [ ] V1e2b.T16: CHECKPOINT REVIEW (fresh read-only subagent, `review` card): `BA..HEAD` against §C–§F and §E. Output
  `$RD/checkpoint-1.md`; fixes `T16a…` (RED first, spot check each), decisions from D688.
  files: — · verify: review file exists, verdict line · check: — · depends: T15
- [ ] V1e2b.T17: SECURITY REVIEW (∥ T16; `model: "anthropic/claude-opus-5-5"`, read-only, scratch under `.tmp/`). Scope:
  §G.2 U1–U12; which address is sent, where, with which token; the widened hosts and the gate; followed text in the new
  lines; blocking reads next to requests (D676); that `Read::Request` is made only from a route's own read or from
  `Upstream::Ask`, never from `Admitted::local` directly (§H); what a hostile checkout or a hostile GitLab answer can
  cost with the switch on. Output `$RD/security-review-1.md`; fixes `T17a…` as T16's.
  files: — · verify: review file exists, verdict line · check: — · depends: T15

**Fork B** (orchestrator; after every T16x/T17x fix; disk rule): test-only lanes A1 ∥ A2, disjoint files. A test that
needs a production change stops its lane; the orchestrator opens a fix task. Neither lane edits
`tests/support/upstream.rs`: what is still missing there goes into the lane's own test file. These tests are written
after the code, so a plant is their only red: every new test names the plant that turns it red, and it was seen (commit
body). A test that asserts that something is absent also asserts, in the same run, that the feature was at work.

### Lane A1 — refs, CI and failures (`.worktrees/v1e2b-a1`; `tests/check_upstream.rs`; T18–T21)

- [ ] V1e2b.T18: S48's other variants. `s48_local_tag_no_request` (`ref: v1`, a tag of the copy, switch on: no request
  for it, the note names `refs/tags/v1`; a second include without `ref` in the same run gives exactly one request),
  `s48_503_reads_copy_and_warns` (one request, the copy's rows, and exactly one warning `teama/ci-lib@HEAD: read from
  the local copy at <c>; GitLab could not be asked (HTTP 503)`, also in the JSON `warnings` with class `follow`).
  Planted: every ref is branch-like → `s48_local_tag_no_request` red; no fallback → `s48_503_reads_copy_and_warns` red.
  files: crates/pin-toolkit/tests/check_upstream.rs · verify: `cargo test -p pin-toolkit --test check_upstream` && OPT0 · check: `grep -q 'fn s48_503_reads_copy_and_warns' crates/pin-toolkit/tests/check_upstream.rs` · depends: Fork B
- [ ] V1e2b.T19: S49 and the CI twin (D684; PD44). `CI=true`, `--global-config G` with a `sources` path:
  `s49_ci_default_reads_copy` (no request), `s49_ci_on_asks_gitlab` (∀ of flag, env, key in `G`: one request, S48's
  skip), `ci_twin_check_upstream` (∀ {unset, on} × {200, 503}: stdout, JSON and request log with the CI job env equal
  those without it, `G` named in both). Planted: default `true` → `s49_ci_default_reads_copy` red; read the copy first
  while on → `s49_ci_on_asks_gitlab` red; `ByCi { local: true, ci: false }` → `ci_twin_check_upstream` red with the
  switch unset.
  files: crates/pin-toolkit/tests/check_upstream.rs · verify: `cargo test -p pin-toolkit --test check_upstream` && OPT0 · check: `grep -q 'fn ci_twin_check_upstream' crates/pin-toolkit/tests/check_upstream.rs` · depends: T18
- [ ] V1e2b.T20: Credentials and the no-credential note (r4 L3, D674; D31, D37; PT-C25).
  `upstream_no_credential_is_a_note` (401, 403, 404 without a token: no line at the default level, with `-v` the line,
  ending in the bind hint), `upstream_token_refused_warns` (the same statuses with `GITLAB_TOKEN`, and with
  `CI_JOB_TOKEN` on the CI server: one warning), `upstream_token_only_to_its_host` (one run, four checkouts, their hosts
  all in the resolve set: the primary with `GITLAB_TOKEN`; a `gitlab-hosts` host with its own `token-env`; one with
  `remote-reads = true` and no token; one that only the repository's `gitlab-hosts` names. Exactly one request to each
  of the first three: own token, own token, no token header; none to the fourth). Planted: a warning in both cases → the
  first red; a note in both → the second; `GITLAB_TOKEN` for every host (U4), and skip the allowed-host test → the
  third.
  files: crates/pin-toolkit/tests/check_upstream.rs · verify: `cargo test -p pin-toolkit --test check_upstream` && OPT0 · check: `grep -q 'fn upstream_no_credential_is_a_note' crates/pin-toolkit/tests/check_upstream.rs` · depends: T19
- [ ] V1e2b.T21: Components, nested files, two projects (D677–D679). `upstream_component_branch` (`…/build@main`, the
  copy has the second template: that one is asked), `upstream_new_nested_file_is_not_asked` (the row names the copy and
  `api-includes = false`; with `--api-includes` it is read), `upstream_two_projects_one_request` (a run over the group
  folder, two apps include the file: one request; on 503 one warning). Planted: ask for the first
  template → `upstream_component_branch` red; `check-upstream` also admits what no copy has →
  `upstream_new_nested_file_is_not_asked` red; the memo per project → `upstream_two_projects_one_request` red.
  files: crates/pin-toolkit/tests/check_upstream.rs · verify: `cargo test -p pin-toolkit --test check_upstream` && OPT0 · check: `grep -q 'fn upstream_two_projects_one_request' crates/pin-toolkit/tests/check_upstream.rs` · depends: T20

### Lane A2 — hosts, redirects, gate, widening (`.worktrees/v1e2b-a2`; `tests/upstream_hosts.rs`, `tests/sources_widened.rs`; T22–T27)

- [ ] V1e2b.T22: S53's `check-upstream` variant and row 74 (VD59). 2a's S53 scene (origin and `gitlab-hosts` name
  `evil.example.com`, the `sources` path is a checkout of `gitlab.example.com/teama/ci-lib`), `evil.example.com` answers
  503 and is also allowed in the global `[hosts]` (so a wrong host would be reached): `s53_check_goes_to_origin_host`
  (exactly one request, to `gitlab.example.com`; none to `evil`). An origin written as
  `git@gitlab.example.com:teama/ci-lib.git` gives the same (VD24). Planted: send the check to the include's host → red.
  files: crates/pin-toolkit/tests/upstream_hosts.rs · verify: `cargo test -p pin-toolkit --test upstream_hosts` && OPT0 · check: `grep -q 'fn s53_check_goes_to_origin_host' crates/pin-toolkit/tests/upstream_hosts.rs` · depends: Fork B
- [ ] V1e2b.T23: S69 (d) and row 91 (VD71, VD75, D672). Switch on: `s69d_host_not_allowed_reads_copy` (`remote-reads =
  false` for the primary: no request, S48's default row, one `-v` note `…; GitLab was not asked (remote reads to
  gitlab.example.com are not allowed)`, no warning), `row91_path_not_covered_reads_copy` (`… are not allowed for
  teama/ci-lib`), `upstream_host_not_enabled_reads_copy` (a `sources` path whose origin host is in no resolve set,
  though the global `[hosts]` allows it: no request, the note; §L Q1 (a)). Planted: skip the allowed-host
  test, `remote-read-paths`, the resolve set → the first, second, third red (a request).
  files: crates/pin-toolkit/tests/upstream_hosts.rs · verify: `cargo test -p pin-toolkit --test upstream_hosts` && OPT0 · check: `grep -q 'fn s69d_host_not_allowed_reads_copy' crates/pin-toolkit/tests/upstream_hosts.rs` · depends: T22
- [ ] V1e2b.T24: PT-C34 (k), redirects (VD76, PD71). `ptc34k_moved_reads_copy`: a 301 to `/api/v4/projects/123/…` on the
  same host, whose target would answer 200 with other text: one request, none to `/projects/123/`, the copy's rows, the
  `-v` note ends in `(project moved)`, no warning; the same for a `sources` path (the entry is not passed over).
  Planted: a client that follows redirects in `read_file` → red (a second request); no fallback for a 3xx → the
  `sources` row red (the entry is passed over).
  files: crates/pin-toolkit/tests/upstream_hosts.rs · verify: `cargo test -p pin-toolkit --test upstream_hosts` && OPT0 · check: `grep -q 'fn ptc34k_moved_reads_copy' crates/pin-toolkit/tests/upstream_hosts.rs` · depends: T23
- [ ] V1e2b.T25: Followed text and names in every sink (VD47, VD62, R8.3-1, D669). GitLab's text carries `glpat-secret`
  in values, names and image hosts: `guard_upstream_markers_every_sink` (default, `-v`, `--debug`, `--json`, `--check`,
  `--update`: first that GitLab's text was used, by its one request and a row that only its text gives; then no marker,
  no lookup at an untrusted registry); `upstream_ref_escaped_every_sink` (a nested include's branch name with U+202E,
  which a ref may hold, found in the copy, GitLab 503: the line is there, escaped); `upstream_nested_refused_is_silent`
  (host not allowed; the run file's include has its note; its nested include names a second project of that host, so its
  line would differ: no line); `upstream_sources_dir_never_printed` (a `sources` path, with a 503 and with a host that
  is not allowed: both lines of §F.3 are there, the folder is in neither). Planted, in this order: GitLab's text as a
  run file's; the raw ref; drop `!w.in_followed_file`; name the copy's folder in §F.3's lines.
  files: crates/pin-toolkit/tests/upstream_hosts.rs · verify: `cargo test -p pin-toolkit --test upstream_hosts` && OPT0 · check: `grep -q 'fn guard_upstream_markers_every_sink' crates/pin-toolkit/tests/upstream_hosts.rs` · depends: T24
- [ ] V1e2b.T26: The gate end to end (P §9.10, PT-C22). The switch only in the repository's file:
  `gate_check_upstream_modes` (∀ `allow`, `deny`, `ask` without a terminal: one request resp. none; the gate's line
  names `check-upstream` and `gitlab.example.com`; the rows of a denied run equal the default run's, those of an allowed
  run equal the rows of `--check-upstream` without the repository's key, and the two differ, V §10 rev. 8),
  `gate_prompt_names_check_upstream` (`ask` with a scripted terminal: the prompt line of P l.1731; `y` → the request).
  Planted: no `REMOTE_READ_SWITCHES` row → `deny` red (a request) and `gate_prompt_names_check_upstream` red; the gate
  turns the switch off under `allow` too → `allow` red.
  files: crates/pin-toolkit/tests/upstream_hosts.rs · verify: `cargo test -p pin-toolkit --test upstream_hosts` && OPT0 · check: `grep -q 'fn gate_check_upstream_modes' crates/pin-toolkit/tests/upstream_hosts.rs` · depends: T25
- [ ] V1e2b.T27: The N1 widening end to end (D682, D683). New `tests/sources_widened.rs`, primary `gitlab.example.com`,
  a global URL entry on `mirror.example.com`, no `gitlab-hosts`: `n1_global_entry_read_from_bound_host`
  (`[hosts."mirror.example.com"]` with `kind = "gitlab"`, `remote-reads = true`, `token-env`: with `--api-sources` one
  request there with its own token, never `GITLAB_TOKEN`; the same for the entry in the group file of a folder listed in
  `trusted-groups`, D682, Q1 (c)), `n1_repo_entry_not_widened` (the same entry in the
  repository's file: `host not enabled`, no request), `n1_needs_remote_reads` (`[hosts]` without `remote-reads`: `host
  not enabled`), `n1_nested_other_project_not_widened`, `n1_gate_names_host` (the repository sets `api-sources = true`,
  mode `deny`: the line names `mirror.example.com`, no request). Existing `vd44_url_host_outside_resolve_set` stays
  green unchanged. Planted: the resolve set alone → `n1_global_entry_read_from_bound_host` red;
  widen a repository entry → `n1_repo_entry_not_widened` and `vd44_url_host_outside_resolve_set` red; `host_enabled`
  skips `host_allowed` → `n1_needs_remote_reads` red; `Slot::Trusted` from `admit_with` →
  `n1_nested_other_project_not_widened` red; T13's filter by the resolve set alone → `n1_gate_names_host` red.
  files: crates/pin-toolkit/tests/sources_widened.rs · verify: `cargo test -p pin-toolkit --test sources_widened --test sources_hosts` && OPT0 · check: `grep -q 'fn n1_repo_entry_not_widened' crates/pin-toolkit/tests/sources_widened.rs` · depends: T26

**Join B** (orchestrator): merge A1, then A2; GATE, DRIFT, NIX; remove the lane worktrees, branches and targets.

### Serial close

- [ ] V1e2b.T28: ACCEPTANCE SWEEP. Re-plant every §E and §G.2 plant (one at a time, scratch branch), red seen, reverted;
  GATE NIX DRIFT OPT0 SPEC0; no `build-up: V1e2b` marker; greps: `fn upstream` and `enum Upstream` are `pub(crate)`;
  outside its definition and `#[cfg(test)]`, `gitlab_file(` is called only in `run/pass/follow.rs` and `file_raw(` only
  in `run/remote.rs` (both names are also in their own files' tests); `host_allowed(` in `follow.rs` only in `may_read`
  and `host_enabled` (D687); `git diff "$BA" --stat -- crates/pin-gitlab-ci` is empty; `assert_no_marker` in every test
  of the new files that reads a followed file; every box ticked; log `$RD/acceptance-1.md`.
  files: docs/plans/v1e2b-check-upstream.md (boxes) · verify: GATE && NIX && OPT0 && SPEC0 · check: `! grep -q '^|.*\[ \]' docs/plans/v1e2b-check-upstream.md` · depends: Join B
- [ ] V1e2b.T29: README. "Behaviour changes (V1e-2b)" (§D); "Remote reads": four reads, not three, and a
  `check-upstream` bullet (what is asked, when, the fallback, both lines, the limits §D 9 and 10, and the cost when
  GitLab does not answer, with R2's numbers and `--no-check-upstream` as the way out, §D 11); "Remote reads a repository
  turns on" names it; "Project sources": the Host bullet as widened, with its limits (§D 7, 8). The V1e-1b entry keeps
  its text and says that V1e-2b changes the last sentence of "Host not enabled". RED: `readme_behaviour_changes_v1e2b`
  (`tests/readme_keys.rs`: the entry names the switch, the default, tags and commits, both lines, `project moved`,
  `api-includes`, the widened host, `1 MiB`, `19 minutes`, `--no-check-upstream`); `scripts/check-readme-anchors.sh`.
  files: README.md, crates/pin-toolkit/tests/readme_keys.rs · verify: TT readme_ && bash scripts/check-readme-anchors.sh · check: `grep -q 'Behaviour changes (V1e-2b)' README.md` · depends: T28
- [ ] V1e2b.T30: CLOSE-OUT. Main spec §12 rows D670–D687 and the overflow used, D473 and D481 amended by D682 and D683
  (the hosts are no longer "∩ resolve set" for a trusted entry), D505 by D686, §14.1 "V1e-2b close-out" (built,
  deviations, carry-overs: §J, §R's last rows; V1f gets one more `REMOTE_READ_SWITCHES` precedent). V: VD44 and §5.3, §9
  "(VD44)" amended by D682; VD58 and §6.1 "As built" (D671–D679, and D685: a copy's file over 1 MiB is not asked, unlike
  §6.1's text); the open point on the two 404s closed (D675); §15.1 row 12 "V1e-2b built". P §9.8 "As built", PT-C22's
  and PT-C25's boxes, §11.1's row "GitLab API reads while following" (l.2257: the resolve set no longer bounds a trusted
  `sources` URL, D682). Outline: §1 ticked, §1 and §5 "CI-twin exception" corrected (D684). SPEC0 ends here.
  files: docs/superpowers/specs/{2026-11-09-pin-toolkit-design.md,2026-11-12-variable-resolution-design.md,2026-11-12-projects-policy-design.md}, docs/plans/v1e2-outline.md · verify: TT readme_keys · check: `grep -q 'V1e-2b close-out' docs/superpowers/specs/2026-11-09-pin-toolkit-design.md` · depends: T29
- [ ] V1e2b.T31: FINAL REVIEW (`model: "anthropic/claude-opus-5-5"`, read-only): `BA..HEAD` against this plan, the spec
  rows of §E and main's brief. Output `$RD/final-review-1.md`; fixes `T31a…` as T16's.
  files: — · verify: verdict approve · check: — · depends: T30

## Design notes (not router tasks; read first)

### §A Motivation

**A.1 Requirement.** Since V1e-2a a run reads an included project from a checkout the user already has. A checkout is
only as new as its last fetch: a stale `origin/HEAD` can lack a reader that GitLab sees, and then the tool pins a
variable it should leave alone (S48). `check-upstream` is the opt-in answer (owner, rounds 5 and 6): for a ref that can
move, ask GitLab first and use the checkout only when GitLab gives no text. The second part closes a gap of V1e-1b: a
`sources` URL in the user's own global config is refused unless the *repository* lists its host, although the user's own
`[hosts]` allows it (N1; owner approved option B on 2026-12-10).

**A.2 Touch points at BA** (`3e632a25`).
- C, pin-core: `follow.rs` `Sources::entry` l.118, `Admitted` l.307, `Admitted::local` l.318, `admit_as` l.397,
  `admit_on` l.429, `route` l.504, `try_url` l.566, `in_resolve_set` l.691, texts l.700–946, `reads_not_allowed` l.943.
  `run/pass/follow.rs` `phase` l.43: the slot l.127, the reads l.140, the loop over the outcomes l.152–238, `next_read`
  l.284. `run/remote.rs` `file_key` l.25, `read_file` l.50 (the hint), `local_file` l.105. `run.rs`
  `warn_follow_once` l.937, `warn_local_once` l.948, `note_follow_text_once` l.969, `flush_follow_overflow` l.985.
  `git/read_at.rs` `Located` l.61, `commit_at` l.422 (a commit id's `refname` is the id). `git.rs` `is_commit_sha` l.10
  (lower-case only). `plugin.rs` `ProjectEnv` l.343.
- K: `keys.rs` names l.232, row l.697, name list l.1321, env list l.1513 (count 42), the doc of `trusted-groups` l.639. `config/mod.rs` l.174, l.352,
  l.469, l.773, l.2391, l.3369; `config/global.rs` l.176, l.472, l.506; `config/repo.rs` l.284, l.451; `config/env.rs`
  l.92, l.248; `cli.rs` l.149, l.463, l.978, l.1001; `defaults.rs` l.93, l.223; `show.rs` l.608, tests l.1019, l.1065,
  l.1119, l.1777; `project_env.rs` l.43; `gate.rs` `GitlabHosts` l.68, `SWITCH_FIELDS` l.127, `api_includes_hosts`
  l.150, `api_sources_hosts` l.164, tests l.836–940, l.1446; `terminal.rs` l.112, l.243; `policy/remote_gate.rs` l.23,
  tests l.540, l.556; `nix/hm-module.nix` l.54, l.148; `config/schema.rs` l.155 reads the table.
- Tests: `tests/config_layers.rs` l.1715, l.1758, l.1803, l.2683; `tests/cli.rs` l.178, l.708; `tests/follow_base.rs`
  l.42, l.50, l.694, l.696; `tests/sources_hosts.rs` l.449 (VD44 with a repository entry and the host in the global
  `[hosts]`: already the negative case of D682); `tests/readme_keys.rs` l.661. README: `config show` block l.1919, key
  table l.1971, Security rows l.2298.

A.2 verified at BA (every §A.3 grep hits; between `32793999` and BA `follow.rs`, `run/pass/follow.rs`, `run/remote.rs`,
`git/read_at.rs`, `gate.rs`, `cli.rs` and `show.rs` are unchanged, `run.rs` moved by two lines). T0 also found:
- `ProjectEnv {` without `..`: `project_env.rs` l.32 only (and `Default`). `GitlabHosts {` without `..`: `gate.rs` l.90
  (`of`), l.787, l.1750 (tests; T13). `Layer {` without `..`: none in tests; the builders `global.rs` l.506, `env.rs`
  l.248, `cli.rs` l.463 end in `..Layer::default()` or list the switch.
- No other test enumerates the switches: `tests/remote_gate.rs` names the ones its own file turns on.
- No unit figure of this plan depends on the model budget. V1e-1d's merge changed what a use costs (80 units, D638, D707)
  and what a file's unread documents cost (D710 moot); GitLab's text passes the same charge as a copy's.
- V1e-2a's T38 to T40 are closed; security review 5's L1 is fixed (`c2cf8ec0`, in BA).
- Carry-over added to lane K (T10b): the description of `trusted-groups` in `keys.rs`, the schema and the Home Manager
  option names group files only; it must name the checkouts directly inside a listed folder, too (V1e-2a's t40a report).

**A.3 Greps T0 runs** (each must hit): `grep -n 'fn next_read' crates/pin-core/src/run/pass/follow.rs`; `grep -n 'Before
any request is under way' crates/pin-core/src/run/pass/follow.rs`; `grep -n 'fn try_url' crates/pin-core/src/follow.rs`;
`grep -n 'pub refname' crates/pin-core/src/git/read_at.rs`; `grep -n 'HINT_BIND' crates/pin-core/src/run/remote.rs`;
`grep -n 'pub sources: BTreeSet' crates/pin-toolkit/src/gate.rs`; `grep -n 'remoteReadSwitches = ' nix/hm-module.nix`;
`grep -rn 'api-sources' crates/*/src crates/*/tests nix README.md` (every list of switches).

**A.4 Consumers of the new state.** `ProjectEnv.check_upstream` → `follow::upstream` only. `Effective.check_upstream` →
`project_env::build`, the gate, `config show`. `GitlabHosts.trusted_sources` → `api_sources_hosts` only.

### §B Approach

**B.1 Data flow.** key/env/flag → fold → gate (`off` when not applied) → `ProjectEnv.check_upstream` → phase:
`next_read` finds the file in a copy (`Via::Local`, `Located`) → slot → `upstream(env, address, located)`: `Local` →
read the copy (2a); `Refused(why)` → read the copy, then a note; `Ask(address)` → `gitlab_file` in the round's batch →
after the batch: text → used; no text → `fall_back`: the copy's text and one line → charge, `insert_as(written key,
origin address)`, nested wants: unchanged from 2a.

**B.2 Why there.** Whether a ref can move is only known once the copy has been looked into, and "asks only for files
that have a local copy" (P §9.8) is then true by construction. `route` and the plugin do not change. The address asked
is the address 2a already records for the file, so slots, memo, file host and nested includes need no new rule.

**B.3 Lane file ownership.**

| Lane | Files (exclusive) |
|---|---|
| 0 | pin-core `plugin.rs`, `follow.rs` (vocabulary); toolkit `project_env.rs` (one field) |
| C | pin-core `follow.rs`, `run.rs`, `run/remote.rs`, `run/pass/follow.rs` |
| K | pin-core `keys.rs`, `policy/remote_gate.rs`; toolkit `config/*`, `cli.rs`, `defaults.rs`, `show.rs`, `gate.rs`, `terminal.rs`, `project_env.rs`, schemas; `nix/hm-module.nix`; README (key table, security rows, `config show` block); `tests/{config_layers,cli,follow_base}.rs` |
| serial | `tests/support/upstream.rs`, `tests/check_upstream.rs` |
| A1 / A2 | `tests/check_upstream.rs` / `tests/upstream_hosts.rs`, `tests/sources_widened.rs` (both only read `tests/support/upstream.rs`) |
| close | README, `tests/readme_keys.rs`, specs, outline |

### §C Decisions (D670–D687; overflow left D688–D694)

| # | Choice | Rationale | Rejected alternative, why |
|---|---|---|---|
| D670 | The check sits in the phase, between "found in a copy" and "read the copy" | the ref test needs the copy's refs; a file without a copy never reaches it (P §9.8) | a step in `route` before the copies: it would have to guess the ref's kind and would ask for files that no copy has |
| D671 | Branch-like = the copy found the file at a name that is not `refs/tags/…`, and the ref as written is not 40 lower-case hex digits; no ref is branch-like | V §6.1's definition, read off `Located.refname`; a branch that is named like a commit id is read locally, as V says | matching the ref's text only: `v1` is a tag in one project and a branch in another |
| D672 | Order: switch, ref kind, resolve set, allowed host, `remote-read-paths`; all for the copy's origin address. Not allowed → the copy is read and one `verbose` note says why, for a run file's include only | D444's order; VD71 "local copy first, a note"; a nested label is text of a followed file that no request carried (D655 rev. 2, D563) | VD44's "unreadable" for a host outside the set: there is a good local text |
| D673 | Texts §F.3. `<project>` is the checkout's origin path, `<ref>` the want's, `HEAD` without one, escaped and cut; `<commit>` full. "could not be asked (…)" when a request was made, "was not asked (…)" when none was | V §6.1's sentence; D669; the origin path equals the config key, so a followed spelling never shows | the include's label: V fixes `<project>@<ref>`, which also makes one line for many files |
| D674 | Every outcome but a text falls back to the copy. A `follow` warning, except a `verbose` note for a 3xx, and for 401/403/404 without a credential (recognised by the bind hint that `read_file` adds in exactly that case). `CI_JOB_TOKEN` is a credential. The warnings count in D505's 50 | VD58, r4 L3, VD76; one rule for "no credential" in one place; README promises at most 50 `follow` warnings | a new `NotRead` variant (every match changes for one caller) |
| D675 | A 404 falls back whatever it says is missing. This closes V §15's open point | GitLab can tell the cases apart (`lib/api/files.rb`, `assign_file_vars!`: `not_found!('Commit')`, `not_found!('File')`; read on `master`, 2026-12-25), but only in the error body, which we do not read today and a proxy may replace. A file that is really gone breaks the pipeline in GitLab, so no pin is lost or wrong; the warning shows `HTTP 404` | "unreadable" for a missing file: V allows it, not demands it; more code, and a stale but working checkout would skip every use |
| D676 | The fallback reads the copy after all requests of the round have ended; its line, and "was not asked" too, is printed only if the copy gave a text | `gix` blocks the one-thread runtime (2a R10, review N1), which would stall other requests; the line says "read from the local copy" | reading the copy beforehand: up to 1 MiB of work per file that GitLab usually makes useless |
| D677 | The request and its fallback share one slot (one address), one request per address and run, one followed file. GitLab's text is charged without a blob id. A text that `external_ok` refuses is unreadable, with no fallback | VD45, VD43, D478, 2a T24a; "on success the API's text is used" (V §6.1): GitLab would refuse that file too | falling back after an invalid text: pins against a file GitLab does not use |
| D678 | A nested include of a checked file is looked for in the same copy and then checked itself. A file that GitLab has and the copy lacks is not asked without `api-includes` | V §6.1 "fetched the same way"; P §9.8: `check-upstream` asks "only for files that have a local copy". Safe: the pipeline's variables are skipped and the reason names the switch that helps | reading it under `check-upstream`: a request the switch does not promise |
| D679 | Of a component's two templates, only the one found in the copy is asked; a 404 for it falls back and never moves on | D660 already chose the template; D674. Limit: a template that GitLab has added at the place looked up first goes unnoticed, without a line, as long as the old one is still there (rare; README) | asking for the first template although no copy has it: D678's rule again |
| D680 | The key mirrors `api-sources`: global, group, repository, env, flag pair; class `Leak`; default `false` everywhere, no `ByCi`; shown and listed after `api-sources` | P §9.8, §11.6, PD64, owner A2 | — |
| D681 | Gate hosts = resolve set ∩ allowed, as `api-includes`; never "unused". The prompt keeps its column width | the gate runs before the checkouts are looked for, and must name every host a check can reach | looking for checkouts before the gate: file system work for a question that is seldom asked |
| D682 | A URL entry of the trusted slot (the global file, or a group file the user listed) may name a host outside the resolve set if the global `[hosts]` allows remote reads to it (`kind = "gitlab"` with `remote-reads = true`, or implied by `remote-read-paths`). Same for further files of the same project and ref. Repository entries and all other reads: unchanged. Amends VD44, D473 | owner, option B. `ProjectEnv.remote_reads` holds exactly these hosts and the primary, and only the global file fills it; a gated group file is in the repository slot (D592, D601), so it is not widened. The owner's words name the *global config*; the group file of a folder listed in `trusted-groups` is included on purpose (the outline's "trusted-slot"): listing the folder trusts its file (PD32, D609), and the global `[hosts]` still decides the host. §L Q1 (c) puts it to the owner | only the global file: then the same entry works in one of the user's trusted files and not in the other; adding the host to the resolve set: a repository's own includes and components would reach it too |
| D683 | The gate's `api-sources` hosts include these widened hosts | a repository can turn `api-sources` on; the prompt must name every host that is then asked (gate ⊇ reads) | — |
| D684 | The CI-twin property has no exception for `check-upstream` | V §10 rev. 6 removed it, since the default is off in and outside CI. The outline (§1, §5) still names the rev. 4 exception; T30 corrects it | an exception: it would hide a returning `ByCi` |
| D685 | A file that is over 1 MiB in the copy is not asked: the include `could not be read (too large)`, as in 2a. Departs from V §6.1; README limit | `locate` ends with `TooLarge` and gives no `Located`, so there is no ref name to judge and no text to fall back to. Safe: the uses are skipped, with a reason | `TooLarge` with ref name and commit, and a third kind of batch entry without a fallback: more code for a CI file that is over 1 MiB in the checkout and small in GitLab |
| D686 | When the cap of 50 hides a line of `upstream_failed`, the summary says so (§F.3); else it stays as it is | today's summary promises that each skipped use names its include, but after a fallback nothing is skipped: nothing would tell of the old copy | a cap of its own: README promises at most 50 |
| D687 | One host test, `may_read`, for `admit_on`, `try_url` and `upstream`, each with its own texts; one type, `Read`, says for each slot whether a request is sent, and only `Read::Request` holds the address to send | this test guards tokens: order and widening are in one place. The phase already holds an `Admitted` that passed no host test (`Admitted::local`); with `Read` it cannot reach `gitlab_file` by falling through | three copies of the test; an `Option<Admitted>` and a `filter`, which one edit breaks |

### §D Behaviour (README "Behaviour changes (V1e-2b)")

1. New switch `check-upstream`, off by default: `[plugins.gitlab-ci] check-upstream`, `PIN_TOOLKIT_CHECK_UPSTREAM`,
   `--check-upstream` / `--no-check-upstream`. Without it nothing changes.
2. With it, a file that a local checkout has at a branch (or at the default branch) is asked of the checkout's GitLab
   host first, and GitLab's text is used. Tags and commit ids are still read locally, without a request.
3. When GitLab gives no text, the checkout is read and a warning says so: `teama/ci-lib@HEAD: read from the local copy
   at <commit>; GitLab could not be asked (HTTP 503)`. Without a credential for the host, a 401, 403 or 404 is only a
   `-v` note; so is `project moved`.
4. If remote reads to the host are not allowed, there is no request; a `-v` note says `…; GitLab was not asked (<why>)`.
5. It does not need `api-includes`, and does not replace it: a file that no checkout has is still read only with
   `api-includes`, also when GitLab's newer version of an included file asks for it.
6. A repository can turn the switch on; `repo-remote-reads` decides, and the prompt has a line for it.
7. A `sources` URL in your global config, or in a group file you trust, works on every host that your global `[hosts]`
   allows for remote reads. The repository no longer has to list that host. A repository's own entries still need it.
8. A file read that way can include further files of the same project and ref. Another project on that host needs its
   own `sources` entry.
9. Limit: a file that is over 1 MiB in your checkout is not asked; its include `could not be read (too large)`, as
   without the switch.
10. Limit: of a component's two possible files only the one your checkout has is asked. If GitLab has since added the
    other one, that is not noticed.
11. When GitLab does not answer at all (VPN off), each file waits for `limits.http-timeout-secs` (30 s), 4 at a time: 10
    files take about 90 seconds, the most a project can have (150) about 19 minutes, and each further project adds its
    own files. `--no-check-upstream` skips that.

### §E Scenario coverage

| Outline item | Check (task) | Planted violation → red | Seen |
|---|---|---|---|
| S48 default | `s48_default_reads_copy` (T14), `phase_upstream_off_no_request` (T5) | `ByCi` for the default | [ ] |
| S48 on: flag, env, global key | `s48_on_asks_gitlab` (T14), `phase_upstream_text_wins` (T5) | read the copy first while on (`TAG` pinned) | [ ] |
| S48 local tag | `s48_local_tag_no_request` (T18), `branch_like_iff_no_tag_no_sha` (T2) | treat every ref as branch-like | [ ] |
| S48 503 | `s48_503_reads_copy_and_warns` (T18), `phase_upstream_failure_reads_copy` (T6) | no fallback | [ ] |
| S49 | `s49_ci_default_reads_copy`, `s49_ci_on_asks_gitlab` (T19) | `ByCi` | [ ] |
| S53 `check-upstream` variant, row 74 | `s53_check_goes_to_origin_host` (T22), `phase_upstream_asks_origin_host_only` (T5) | ask the include's host | [ ] |
| S69 (d), row 91 | `s69d_host_not_allowed_reads_copy`, `row91_path_not_covered_reads_copy` (T23), `upstream_ask_iff` (T3) | skip the host test | [ ] |
| PT-C22 (`check-upstream`) | `remote_switch_layers`, `remote_switch_layers_group` (T10), `s48_default_reads_copy` | default `!is_ci` | [ ] |
| Gate, prompt line (P l.1731), M-R rows | `check_upstream_row_follows_api_sources`, `prompt_text_golden`, `switch_fields_match_table`, `check_upstream_gate_covers_reads` (T11), NIX (`remoteReadSwitches`), `gate_check_upstream_modes`, `gate_prompt_names_check_upstream` (T26) | no table row; hosts = the primary only | [ ] |
| Redirects off, PT-C34 (k) | `ptc34k_moved_reads_copy` (T24), T6's 301 row | follow the redirect | [ ] |
| r4 L3, no credential | `upstream_no_credential_is_a_note` (T20), `unbound_refusal_iff_hint` (T4) | a warning in both cases | [ ] |
| CI twin (D684) | `ci_twin_check_upstream` (T19) | `ByCi { local: true, ci: false }` | [ ] |
| N1 widening | `route_trusted_host_widened`, `route_repo_entry_not_widened` (T9), `n1_*` (T27) | widen a repository entry | [ ] |
| N1 in the gate (D683) | `api_sources_gate_names_widened_host` (T13), `n1_gate_names_host` (T27) | filter by the resolve set alone | [ ] |
| VD66: only its own requests | `upstream_adds_only_its_requests` (T15), `phase_upstream_requests_iff_copy_has_file` (T5), and the helper's check in every binary run (§G.1) | ask for files no copy has | [ ] |
| V §6.1: a `sources` URL is unaffected | `phase_upstream_url_entry_unaffected` (T5) | the copies before the URL entry | [ ] |
| PT-C25, this read's share | `upstream_token_only_to_its_host` (T20), `s69d_host_not_allowed_reads_copy` (T23) | `GITLAB_TOKEN` for every host; skip the allowed-host test | [ ] |
| V §9: `follow = false` | `upstream_no_follow_no_request` (T15) | the phase ignores `follow` | [ ] |
| D676: the copy only after a failure; true lines | `phase_upstream_copy_read_only_on_failure`, `phase_upstream_copy_unreadable` (T6) | read the copy before the request; print the note before the read | [ ] |
| D685: over 1 MiB in the copy | `phase_upstream_requests_iff_copy_has_file` (T5) | `TooLarge` passes the copy over | [ ] |
| D686: the summary past 50 lines | `warn_follow_text_once_counts_in_cap` (T4) | always today's summary | [ ] |
| V §10 bytes, P5, idempotence | T15 | write to a checkout (2a T23's plant) | [ ] |
| D677 one slot, one request | `phase_upstream_one_slot` (T7), `upstream_two_projects_one_request` (T21) | a second slot; a memo per project | [ ] |
| D678, D679 | T8, T21 | a 404 moves to the next template | [ ] |

### §F Snippets

**F.1 Vocabulary** (T1):
```rust
// plugin.rs, ProjectEnv
/// `check-upstream` after the gate: GitLab is asked before a local copy for a ref that can move (VD58, D670).
pub check_upstream: bool,

// follow.rs
/// Whether GitLab is asked before the local copy that has the file is read (VD58).
pub(crate) enum Upstream {
    /// No: the switch is off, or the ref is a tag of the copy or a commit id.
    Local,
    /// Yes, for the copy's own address.
    Ask(Admitted),
    /// It may not be asked: why.
    Refused(String),
}
impl Sources {
    pub(crate) fn found(&self, project: &str, in_followed_file: bool) -> Option<(Slot, &SourceEntry)>;
    pub fn entry(&self, project: &str, in_followed_file: bool) -> Option<&SourceEntry> {
        self.found(project, in_followed_file).map(|(_, e)| e)
    }
}
```

**F.2 The test** (T2, T3; `follow.rs`):
```rust
/// `l` was found at a ref that can move (VD58): neither a tag of the copy nor a commit id.
fn branch_like(git_ref: Option<&str>, l: &Located) -> bool {
    !l.refname.starts_with("refs/tags/") && !git_ref.is_some_and(is_commit_sha)
}

/// Why no request may go to a host.
enum Denied {
    /// Outside the resolve set.
    NotEnabled,
    /// Remote reads to this host (`host_key` form) are not allowed.
    Host(String),
    /// Remote reads to this host are not allowed for the project.
    Path(String),
}

/// The one host test before a request (D444's order, D687): resolve set, allowed host, path prefix. The host in
/// `host_key` form. `project`: `None` when it does not parse; then only the host is judged, and the caller refuses.
/// T9 adds `slot` and `host_enabled` (§F.5).
fn may_read(env: &ProjectEnv, host: &str, project: Option<&ProjectPath>) -> Result<String, Denied> {
    let key = host_key(host).filter(|k| in_resolve_set(env, k)).ok_or(Denied::NotEnabled)?;
    if !env.remote_reads.host_allowed(&key) {
        return Err(Denied::Host(key));
    }
    if project.is_some_and(|p| !env.remote_reads.allows(&key, p)) {
        return Err(Denied::Path(key));
    }
    Ok(key)
}

/// `a`: the address of the file `l` in its copy ([`Admitted::local`]), so its host is the copy's origin (VD59).
pub(crate) fn upstream(env: &ProjectEnv, a: &Admitted, l: &Located) -> Upstream {
    if !env.check_upstream || !branch_like(a.git_ref(), l) {
        return Upstream::Local;
    }
    match may_read(env, a.host(), Some(a.project())) {
        Ok(_) => Upstream::Ask(a.clone()),
        Err(Denied::NotEnabled) => Upstream::Refused(unknown_host(a.host())),
        Err(Denied::Host(h)) => Upstream::Refused(reads_not_allowed(&h)),
        Err(Denied::Path(h)) => Upstream::Refused(format!("{} for {}", reads_not_allowed(&h), a.project().as_str())),
    }
}
```

**F.3 Texts** (T4; exact):
```rust
/// VD58: `<project>@<ref>: read from the local copy at <commit>; GitLab could not be asked (<msg>)`.
pub fn upstream_failed(a: &Admitted, l: &Located, msg: &str) -> String;
/// VD71: `<project>@<ref>: read from the local copy at <commit>; GitLab was not asked (<why>)`.
pub fn upstream_refused(a: &Admitted, l: &Located, why: &str) -> String;
// <ref>: `HEAD` for none, else `escape(&clip(r, TEXT_MAX))`.
// <why>: `remote reads to <h> are not allowed`, `… are not allowed for <p>`, `host not enabled: <h>`.
// <msg>: `HTTP 503`, `HTTP 404; bind it in <path>`, `too large`, `not UTF-8`, `project moved`, or a transport error's class.

/// `text` says that a read without a credential was refused (401, 403, 404): it ends in the hint to bind one (D453; r4 L3).
pub(crate) fn unbound_refusal(text: &str) -> bool;                    // run/remote.rs
/// One `follow` warning `text` per text and run, counted as `warn_follow_once`'s are (D505).
pub(crate) fn warn_follow_text_once(&self, text: &str);                // run.rs, Ctx
/// D505's summary when the cap hid a line of `upstream_failed` (D686); `flush_follow_overflow` chooses, and resets.
pub fn overflow_summary_upstream(n: usize) -> String;                  // follow.rs
// `<n> more follow warning(s) not shown; some say that a file was read from the local copy, as GitLab could not be asked`
```

**F.4 The phase** (T5, T6; changes only, `run/pass/follow.rs`):
```rust
type Found = (LocalCopy, Located);

/// Where the text of a read that got a slot comes from (D687).
enum Read {
    /// GitLab, for an address that passed the host test. `copy`: the copy that has the file too, read if GitLab gives
    /// no text.
    Request { a: Admitted, copy: Option<Found> },
    /// The copy. `refused`: why GitLab is not asked although the ref can move.
    Copy { copy: Found, refused: Option<String> },
}

/// `a`: the address the route decided on; `local`: its copy, for a `Via::Local` read, whose `a` passed no host test.
fn first_read(env: &ProjectEnv, a: &Admitted, local: Option<Found>) -> Read {
    let Some(copy) = local else {
        return Read::Request { a: a.clone(), copy: None };
    };
    match upstream(env, a, &copy.1) {
        Upstream::Local => Read::Copy { copy, refused: None },
        Upstream::Ask(a) => Read::Request { a, copy: Some(copy) },
        Upstream::Refused(why) => Read::Copy { copy, refused: Some(why) },
    }
}

// A read that got a slot: the batch's tuples gain `read`.
let read = first_read(env, &a, r.local.take());

// The reads.
let first = match read {
    Read::Copy { copy: (c, l), .. } => Ok(ctx.local_file(c, l)),       // before any request is under way: it blocks
    Read::Request { a, .. } => Err(a),
};
async move {
    match first {
        Ok(text) => text,
        Err(a) => {
            let _permit = sem.acquire().await.expect("semaphore is never closed");
            ctx.gitlab_file(a).await
        }
    }
}

// The outcomes. `from_copy`: the text is the copy's.
let (text, copy, from_copy) = match (read, text) {
    (Read::Copy { copy, refused }, text) => {
        // Only when the copy was read (D676), and not for a nested include, as D655 rev. 2.
        if let (Ok(_), Some(why), false) = (&text, &refused, w.in_followed_file) {
            ctx.note_follow_text_once(&upstream_refused(&a, &copy.1, why));
        }
        (text, Some(copy), true)
    }
    // Every request of the round has ended: reading the copy blocks (D676).
    (Read::Request { a, copy: Some(c) }, Err(why)) => (fall_back(ctx, &a, &c, &why), Some(c), true),
    (Read::Request { copy, .. }, text) => (text, copy, false),
};
let from = copy.as_ref().filter(|_| from_copy);
// D655's note and the charge's blob id use `from`, not `copy`; `via` keeps `copy`, so nested includes find it (D678).

/// The text of the copy, and the line that says why it is not GitLab's (VD58, D674).
fn fall_back(ctx: &Ctx, a: &Admitted, (c, l): &Found, why: &NotRead) -> Result<Arc<str>, NotRead> {
    let text = ctx.local_file(c, l)?;
    let (msg, warn) = match why {
        NotRead::Unreadable(t) => (t.as_str(), !unbound_refusal(t)),
        NotRead::Transport { class, .. } => (class.as_str(), true),    // never the request URL (D578)
        // The only note of a read is `MOVED` (VD76).
        NotRead::Note(_) | NotRead::NotFollowed => (PROJECT_MOVED, false),
    };
    let line = upstream_failed(a, l, msg);
    if warn { ctx.warn_follow_text_once(&line) } else { ctx.note_follow_text_once(&line) }
    Ok(text)
}
```
The arms below (404 → next alternative, `MOVED && used`, `Transport && used`) stay: after `fall_back` a failure is only
the copy's own (`not UTF-8`, a broken object, the time limit of D700), so none of them can match.

**F.5 One host test, and the widening** (T9a, T9; `follow.rs`):
```rust
// T9a. admit_on: let p = ProjectPath::parse(project); then may_read(env, host, p.as_ref()): `NotEnabled` → `Unreadable(
// unknown_host(host))`, `Host(h)` → `not_allowed(local, &h)`, `Path(h)` → `not_allowed_for(local, &h, p)`; then no `p` →
// `invalid_path(local)`: the host is judged before the path, as today.
// try_url: the switch, then may_read(env, host, Some(project)): `NotEnabled` ends the route (`entry_host_unknown`),
// `Host(h)` → passed(&reads_not_allowed(&h)), `Path(_)` → passed(PATH_NOT_ALLOWED).

// T9.
/// VD44 as D682 amends it: `key` is in the resolve set, or an entry of the user's own config names it and the global
/// `[hosts]` allows remote reads to it.
fn host_enabled(env: &ProjectEnv, slot: Slot, key: &str) -> bool {
    in_resolve_set(env, key) || (slot == Slot::Trusted && env.remote_reads.host_allowed(key))
}
// may_read(env, slot, host, project): `.filter(|k| host_enabled(env, slot, k))`; the rest as in T3.
// try_url: the slot that `found` gives. upstream: `Slot::Repo` (Q1 (a)).
// admit_on(env, e, on, off, local, slot): `Slot::Repo` from `admit_with`; `Slot::Trusted` from `admit_as(.., Via::Url)`: the
// file that names `e` was itself read from this host, project and ref, so its entry has passed this test already.
```

**F.6 Settings** (T10, T11):
```rust
Key::new(name::GITLAB_CI_CHECK_UPSTREAM, Kind::Bool, Dflt::Bool(false), GREC,
    "Ask GitLab first for included files at a branch that a local copy has (see README \"Remote reads\")")
.env("PIN_TOOLKIT_CHECK_UPSTREAM").flags(&["--check-upstream", "--no-check-upstream"]).class(Class::Leak)
RemoteRead { name: name::CHECK_UPSTREAM, prompt: "ask GitLab first for branch includes that have a local copy" }
SwitchField { name: name::CHECK_UPSTREAM, get: |e| e.check_upstream, off: |e| e.check_upstream = false, hosts: api_includes_hosts }
```

**F.7 Gate hosts of `api-sources`** (T13):
```rust
// GitlabHosts: pub trusted_sources: BTreeSet<String>  — the URL hosts of `eff.sources.trusted`
.filter(|h| (c.gitlab.resolve.contains(*h) || c.gitlab.trusted_sources.contains(*h)) && c.gitlab.allowed.host_allowed(h))
```

### §G Test data

**G.1 Scene** (`tests/support/upstream.rs`, T14). A scratch `$HOME` with the group folder `g/`; `app` = the `follow-api`
fixture's pipeline (`TAG` is defined in line 5, the image that uses it is in line 7). `lib` is stale: its `build.yml`
does not read `TAG`; the GitLab stub serves the fixture's `build.yml`, which reads it in line 7. Model for the stub:
`tests/sources_hosts.rs`, which already serves GitLab host `H` under `/gl/H`, so a request to a wrong host shows. New
here: a status, a body and a `Location` per file, tokens in the log, and real checkouts (`test_support::repo`). No 2a
test file changes. Everything that is not served is 404 and logged.

The whole interface; T14's self-test uses each part, and Fork B's lanes add nothing to it:
```rust
impl Scene {
    pub fn new(name: &str) -> Self;                          // `app` and the stale `lib`
    /// `files` at `branch` of `origin` (`None`: `refs/remotes/origin/HEAD`) in `g/<rel>`; `url`: https or `git@…`. The commit.
    pub fn checkout(&self, rel: &str, url: &str, branch: Option<&str>, files: &[(&str, &str)]) -> String;
    pub fn tag(&self, rel: &str, tag: &str, files: &[(&str, &str)]) -> String;
    pub fn app(&self, pipeline: &str);
    pub fn repo_config(&self, text: &str);
    pub fn group_config(&self, text: &str);                  // `g/`, listed in `trusted-groups`
    pub fn global(&self, text: &str) -> PathBuf;             // the default file; its path for `--global-config`
    pub fn serve(&self, host: &str, project: &str, file: &str, status: u16, body: &str);
    pub fn redirect(&self, host: &str, project: &str, file: &str, location: &str);  // a 301
    pub async fn run(&self, o: Opts<'_>) -> Ran;
}
pub struct Opts<'a> { cwd: &'a str, argv: &'a [&'a str], env: &'a [(&'a str, &'a str)], term: Option<Arc<ScriptedTerminal>>, expect: Expect }
/// Which Files API requests the run may make.
pub enum Expect { None, Upstream, Any }                      // `Any`: `api-includes` or `api-sources` is on
pub struct Ran { out: Output, reads: Vec<Read>, transcript: String }
pub struct Read { host: String, project: String, file: String, git_ref: String, token: Option<(String, String)> }  // header, value
```
`run` checks after every run: `None` → no Files API request; `Upstream` → at least one, and each names a (host, project,
ref, file) that `checkout` recorded for a branch; the bytes of every checkout are as before; `assert_no_marker`. The
hosts of all checkouts, configs and `serve` calls get a base at the stub, so no request can reach the network.

**G.2 Security checklist.**

| Invariant | Check | Plant | Seen |
|---|---|---|---|
| U1 a request only if: switch ∧ the copy has the file ∧ branch-like ∧ resolve set ∧ allowed host ∧ path covered | T3, T5 | skip each condition | [ ] |
| U2 it goes to the checkout's origin host, for the checkout's origin project | T3, T5, T22 | the include's host | [ ] |
| U3 no redirect followed | T6, T24 | a client that follows | [ ] |
| U4 only the credential bound to that host (three hosts in one run) | T20, T27 | `GITLAB_TOKEN` for every host | [ ] |
| U5 the new lines: ref escaped and cut; no request URL; no folder of a `sources` path; nothing about a nested include that was not asked | T4, T6, T25 | print the raw ref; print the transport error's text | [ ] |
| U6 GitLab's text is followed text in every sink | T25 | as a run file's text | [ ] |
| U7 ≤ 150 slots over all routes, one request per address and run, ≤ 50 `follow` warnings | T4, T7, T21 | a second slot; an uncounted warning | [ ] |
| U8 a repository's `true` passes the gate, which names every host a check can reach | T11, T26 | no table row | [ ] |
| U9 a repository's `gitlab-hosts` alone allows no host | T3, T20 (its fourth host) | skip the allowed-host test | [ ] |
| U10 the widening: trusted slot only, allowed hosts only, `remote-read-paths` kept, named by the gate | T9, T13, T27 | widen both slots; resolve-set filter in the gate | [ ] |
| U11 a default run makes no request | T14, T15 | `ByCi` | [ ] |
| U12 no checkout is written | T15 | write to a checkout | [ ] |

### §H Type checking and testing strategy

- **Principles gate**: the repository has no principles document and no Artifact contract; the layout is that of 2a.
  N/A.
- **Type checker** (clippy `-D warnings`): `ProjectEnv.check_upstream` meets the one literal without `..`
  (`project_env.rs`); `Upstream`, `Denied` and `Read` are matched without `_`; the new `slot` parameter of `may_read`
  makes every caller decide. What the types do **not** prove: only `follow.rs` can build an `Admitted`, but the phase
  holds one that passed no host test (`Admitted::local`), and `gitlab_file` would take it. `Read` keeps it out: only
  `Read::Request` is sent, and `first_read` is the one place that makes it, from a read the route admitted or from
  `Upstream::Ask`. T17 checks that place.
- **Units** (pin-core): T2–T4, T9a, T9; builder repositories only where a real `Located` is needed. **Phase** (builder
  repositories and wiremock): T5–T9. **Toolkit units**: T10–T13. **Binary**: T14, T15, T18–T27. **Nix**: NIX at T11 (the
  option and the enum) and the joins.
- **Properties**: T2, T3, T4 (`…_iff_…`), T5 (requests), T7 (order), T9, T11 and T13 (gate ⊇ reads), T15; expected
  values derive from the definition and the request log. Literals only for the texts a user reads (§F.3) and the prompt.
- Layers that do not apply: `pin-gitlab-ci` (untouched), `gix` acceptance (DENY, STATIC: no dependency change).

### §J Coverage gap (human runs)

- `check-upstream` against a real GitLab with a stale checkout, once with a token and once without (V §10's own gap).
- A default-branch rename on GitLab (`HEAD` there, an old `origin/HEAD` here).
- A run with GitLab unreachable and many includes: how long it takes (calculated in R2, not measured).

### §K Risks

- R1 BA moves: 2a still gets small fixes, and V1e-1d may merge before. V1e-1d's diff touches `plugin.rs`, `run.rs` and
  other files of `run/pass/`, but neither `follow.rs`; T0 re-checks §A.2.
- R2 GitLab cannot be reached. Every checked file costs one request, at most 150 per project (V R16). A transport error
  is not retried, but on a host that drops packets (VPN off) each request waits `limits.http-timeout-secs` = 30 s, and
  `concurrency` = 4 run at once. Calculated: 150 files = ⌈150 / 4⌉ × 30 s = 38 × 30 s = 1 140 s, **about 19 minutes per
  project**; 10 files = 3 × 30 s = 90 s. Nested includes can add rounds. In a group run each project adds the files that
  no earlier one asked for (one request per address and run, failures too). A refused connection or an unknown host name
  usually fails at once; a 503 is retried (4 attempts, at most 60 s of waiting per request), so a slow one can cost
  more. The switch may stand in the global config (O-1), so an ordinary offline day meets this. Accepted and documented
  (§D 11, T29, §O): opt-in, and `--no-check-upstream` is the way out. No circuit breaker in this part (main,
  2026-12-25). "Give up after the first failure" would depend on which answer came first (VD43); a rule per round
  ("every request to a host in a round failed") would not, and can be added later.
- R3 mixed versions: if GitLab answers for one file and not for the next, the model mixes a new and a stale file. V
  accepts it; the warning names the stale one.
- R4 the borrows in §F.4 (the batch's futures borrow `read` until `join_all` ends; `from` borrows `copy`, which
  `via.insert` later moves): `from`'s last use is the charge, before the insert. If the borrow checker objects, clone
  the blob id first.
- R5 `phase` grows (it is ≈ 240 lines). `first_read` and `fall_back` are functions of their own; no other refactor in
  this part.
- R6 `follow_limits::chain_of_150_large_files` fails on a busy machine (2a security review 3): rerun it alone before
  calling a gate red.

### §L Open questions

**Q1. How far does the widening (option B) reach?** Approved on 2026-12-10, in these words: "a global-config sources URL
counts as usable when its host is bound in the global [hosts]".
- (a) `check-upstream` for a `sources` *path* whose checkout comes from such a host; (b) with `api-includes`, *other*
  projects named inside a file read from such a host. **Answered by the owner, 2026-12-25: neither** ("`sources` URLs
  only (as approved)"). (a) reads the checkout and says why with `-v`; (b) stays `host not enabled`.
- (c) **Open for an objection: a `sources` URL in a *group file*.** The approved words name the global config only. The
  plan goes further: the same entry also works in the group file of a folder that the user listed in `trusted-groups`
  (D682). Reason: listing the folder trusts its file, and the host must still be allowed in the global `[hosts]`.
  **Default: yes, included.** If the owner objects: the widening also tests that the entry's layer is `global`, in T9
  (the slot that `try_url` hands to `may_read`) and in T13 (`trusted_sources`), and T27's group row turns into `host not
  enabled`.

Answered here, no owner needed: the two 404s (D675), a new nested file (D678), the CI-twin exception (D684: V §10 rev. 6
against the outline's older wording), warnings under D505's cap (D674, D686), a file over 1 MiB in the copy (D685),
notes for nested includes (D672).

### §M Suggested batches

| Batch | Tasks | Agent |
|---|---|---|
| Lane 0 | T0, T1 | sonnet high |
| C1, C2, C3 | T2–T4, T5–T8, T9a and T9 | opus high |
| K | T10–T13 | sonnet high |
| serial | T14, T15 | sonnet high |
| reviews | T16 (review card), T17 (Opus) | — |
| A1, A2 | T18–T21, T22–T27 | sonnet high (A2: guard and gate, high) |
| close | T28–T30; T31 Opus | sonnet high |

### §N Decisions taken alone (main may overrule by number)

D670–D681 and D683–D687 as in §C; D682's group file is with the owner (§L Q1 (c)). Process: two build lanes with the K
lane owning every settings file; one shared new test helper, so no existing test file but the listed ones changes; T7
and T8 are test-only by design, because sharing the address with 2a's read should make them green by construction: each
needs its plant seen red.

### §P Plan review (`$RD/plan-review.md`): where each finding went

| Finding | Applied in |
|---|---|
| M1 over 1 MiB | D685, T5, §D 9, T30 (2a's behaviour kept) |
| M2 URL entry next to a copy | T5, §E |
| M3 one host, PT-C25 | T20 (four hosts), acceptance, §E, U4, U9 |
| M4 negative tests | T18, T25, T27, and Fork B's rule: a plant for every test of T18–T27 |
| M5 helper | T14, T15, §G.1 (`run` checks every scene, so no scene table) |
| M6 GitLab unreachable | R2, §D 11, T29, §O; no circuit breaker (main) |
| M7 group files | D682 kept, §L Q1 (c), §O |
| L1, L2 true lines, copy read late | D676, T6, §F.4 |
| L3, L10 types, one host test | D687, T3, T5, T9a, §F.2, §F.4, §F.5, §H, T17 |
| L4 greps | T28 |
| L5 overflow line | D686, T4 |
| L6, L7, L8 | T10; T15; T26 |
| L9 spec texts | T30 |
| L11 added template | D679, §D 10, T29 |
| L12 fixture lines | §G.1 |

### §R Residuals carried over from V1e-2a

| Residual (source) | Here |
|---|---|
| `gix` blocks the async phase (2a R10, plan review N1, T39's carry-over) | closed for this use: D676, T6 |
| one address, two texts, one `external_ok` result (security review 1, checkpoint M1; T24a) | GitLab's text is charged without a blob id, so never under the copy's result: D677, T7 |
| no note for nested includes (checkpoint L1, D655 rev. 2) | same rule for the new note: D672, T25 |
| labels, refs and warnings are cut and counted (security review 1 M3, D698, D505) | D673, D674, T4 |
| the run's budget for looking into copies (D697, D700) | a copy that is not searched has not "found" the file: no check, 2a's reason. When only the time for reading is spent, the fallback says `could not be read (limit of 60 s …)` |
| a git file swapped after its check (2a R4) | the window grows by the round's requests, but the fallback reads a blob by the id found before, and the id is checked (D664) |
| a run folder's checkout is trusted as the run is (2a R5) | with the switch on it can cause a request for the project it names, at an allowed host: what `api-includes` would send. README (T29) |
| nested anchors hide a reader (security review 5, L1) | being fixed on `v1e2a`; T0 confirms |
| hostile-model memory and time (2a R9, security review 4 P3, fix round 4 §6: conditional includes × jobs) | unchanged: GitLab's text passes the same `external_ok` and unit budget. Not this part's |

### §O Overview for the owner (plain language)

Two parts, both already agreed in principle: a new switch, and your option B for `sources` URLs. One point at the end
goes a little further than you approved; say so if you do not want it.

**1. The switch `check-upstream`.** Since V1e-2a, pin-toolkit reads included files of other projects from a checkout you
already have. A checkout is only as new as your last `git fetch`. Example: your `ci-lib` checkout is a week old, and in
GitLab its `build.yml` now also pushes an image with `$TAG`. The tool cannot see that and pins `$TAG`, although it
should leave it alone. With `check-upstream` on, the tool asks GitLab first:

| The include names | What happens |
|---|---|
| a branch, or nothing (the default branch) | GitLab is asked first, and its version of the file is used |
| a tag your checkout has, or a commit id | your checkout is read, no request: these are not expected to move |
| a file that no checkout of yours has | not this switch's job; `api-includes` decides, as today |

When GitLab gives no file, your checkout is used after all, and a warning says so:

```
teama/ci-lib@HEAD: read from the local copy at <commit>; GitLab could not be asked (HTTP 503)
```

If you have no token for that host and GitLab answers "not allowed" or "not found", the line shows only with `-v`.
Otherwise every run would warn about every private project.

- It is off by default, on your machine and in CI. Without it, no request is made.
- Set it in any config file, with `PIN_TOOLKIT_CHECK_UPSTREAM`, or with `--check-upstream` / `--no-check-upstream`.
- Requests go only to hosts you allowed for remote reads, with that host's own token. Redirects are not followed.
- If a repository turns it on, your `repo-remote-reads` setting decides, as for the other switches.
- A limit to know: if GitLab's newer file includes another file that your checkout does not have at all, that file is
  not fetched. The variables of that pipeline are then skipped, and the message names `api-includes`, which would help.
- Another limit: an included file that is over 1 MiB in your checkout is not asked for. It counts as unreadable, as
  today.

**When GitLab cannot be reached, a run gets slow.** With the VPN off, for example, each file can wait 30 seconds for an
answer, four files at a time, before your checkout is used:

| Files to check | Extra time (calculated) |
|---|---|
| 10 | about 1.5 minutes |
| 150, the most per project | about 19 minutes |

In a run over several projects, each project adds its own files. If you set the switch in your global config, this can
hit you on any offline day. The way out is `--no-check-upstream` for that run. The tool does not give up early by
itself.

**2. `sources` URLs on your own hosts (option B).** Today a `sources` URL in your global config works only if the
*repository* also lists that host. After this change it is enough that your own global config allows the host:

```toml
[hosts."mirror.example.com"]
kind = "gitlab"
remote-reads = true

[plugins.gitlab-ci.sources]
"teama/ci-lib" = "https://mirror.example.com/teama/ci-lib"
```

A repository's own entries get no new rights.

**Wider than your words: group files.** You approved this for your *global config*. The plan also accepts such an entry
in the group file of a folder that you listed in `trusted-groups`. The reason: by listing the folder you already trust
that file, and the host must still be allowed in your global config. Whoever can edit that group file can then point a
project at any host you allowed. **If you do not want this, say so**; it is a small change, and only the global config
counts then.

**Not included, as you decided on 2026-12-25** (`sources` URLs only):

- A `sources` entry that is a *folder*, whose checkout comes from such a host: `check-upstream` does not ask there. Your
  checkout is read, and `-v` says why.
- A file read from such a host that includes *another* project on that host: the include stays "host not enabled". A
  `sources` entry of its own fixes it.
