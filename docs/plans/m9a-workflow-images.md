# Plan: m9a-workflow-images

<!-- task-router plan v1. Edit only checkboxes; change the plan with amend_plan. -->

Request: build M9a, the first part of `docs/plans/m9-github-actions-design.md` ("the design"; approved by the owner on
2026-12-25, images first): a new plugin `github-actions` that pins **container images** in GitHub workflow and action files
(`uses: docker://…`, `container:`, `services:`, `runs.image`). Actions (`uses: owner/repo@v4`) are M9b, updates of actions M9c.
Spec: `docs/superpowers/specs/2026-11-09-pin-toolkit-design.md` §3, §4 rows A2 and A3, §6.1, §10 row M9, §12 D149.

Branch and review status:
- Branch `m9a`, worktree `<repo>/.worktrees/m9a`, from `main` after the merges of `v1e1d` and `v1e2a`. **BA** = that `main`
  commit; T0 records its sha (a named commit, never `merge-base`). Line numbers here are those of `a550f18f`.
- `$RD = <repo>/.superpowers/sdd/2026-12-25-m9/` (not committed): reviews, corpus result.
- Decisions **D830–D846** (no number ≥ D830 is used on any branch at planning time; T0 checks again).
- Plan review 2026-12-25: "accept with fixes" (`$RD/m9a-plan-review.md`); all findings are worked in (§Plan review).

Invariants:
- Env: `source <repo>/.tmp/env.sh`, `export CARGO_TARGET_DIR=<repo>/.worktrees/.target-m9a-<name>`. A target is 20–40 GB: at
  most **two** at once. The serial target `main` is lent to lane W in fork A, and to lane E, then D, in fork B; the second
  one is `g` (fork A) or `n` (fork B) and is deleted at the join. Never `pkill`/`killall`, never push.
- `TA f` = `INSTA_UPDATE=no cargo test --locked -p pin-github-actions --all-features f`; `TT f` = the same for `pin-toolkit`;
  `TN f` = `… -p pin-toolkit --no-default-features f`; `TL f` = `… -p pin-toolkit --no-default-features --features gitlab-ci f`.
  `f` filters test **names**; an integration file needs `--test <file>`. A command that runs 0 tests has failed.
  GATE = `bash scripts/gate.sh` after `git add -N crates docs nix .github` (nix does not see untracked files). NIX = `bash scripts/nix-check.sh --fallback`.
- `check:` lines are grep-only. One task = one commit, `git -c commit.gpgsign=false commit`, `M9a.Tn: <summary>`, body
  `red seen: <test>: <failure>` and `planted: <what> -> <test> red seen`.
- RED first, against a typed wrong stub (`vec![]`, `None`, a skip with reason `todo`; no `todo!()`).
- **SNAP0:** no existing `.snap` is changed or deleted (`test -z "$(git diff --name-only --diff-filter=MD "$BA" -- '*.snap')"`)
  and no `*.snap.new` exists. 37 JSON goldens would gain an idle `github-actions` block; T13 masks it (D839).
- **CORE0:** no production file of `pin-core`, `pin-gitlab-ci` or `pin-helm` changes
  (`git diff --quiet "$BA" -- crates/pin-core/src crates/pin-gitlab-ci crates/pin-helm`).
- Existing tests change only where §Existing tests changed names them. Any other red test: stop and report.
- D38: no `RegistryClient`, `reqwest`, `std::env`, `std::fs` in `crates/pin-github-actions/src`. No new external dependency.
- **OLD0 (D844):** a file that another plugin claims today is handled by that plugin exactly as before.
- **A test that expects "nothing happens" has a positive control** in the same test: a sibling image that is pinned, or the
  exact skip row. "No request" means: the request log equals that of the sibling alone.
- **FILES0:** the tracked files that match the plugin's default globs are exactly `.github/workflows/{ci,image-pins}.yml` and
  `.github/actions/{image-pin,image-pin-steps}/action.yml`. Fixtures therefore never have the name `action.yml`.
- JSON v1, statuses, exit codes and existing reason texts stay. One new reason text: `expression`.

## M9a: images in GitHub workflows (≈ 260 production lines, ≈ 1100 test lines; 26 tasks) (branch: m9a; depends: v1e1d, v1e2a merged)

Acceptance:
- Design scenarios 1, 2, 3 and 12 and every row B1–B33 of §Behaviour pass by the test named there.
- **Runner proof:** a real GitHub run accepted every form the plugin writes; its URL stands in this file (T3). No merge without it.
- SNAP0, CORE0 at every commit; GATE and NIX green at the final commit; the final review has no open H/M.

### Lane 0 — base and scaffold (serial; worktree `m9a`)

- [ ] M9a.T0: Baseline. Precondition: `v1e1d` and `v1e2a` are in `main`; else stop. Create branch and worktree; add a line
  `BA verified (<sha>)` below this list; GATE at BA. Run every command of §Anchors and correct this plan where an anchor moved.
  `git grep -nE '\bD8[3-9][0-9]\b' $(git branch --format='%(refname)')`: a taken number moves this plan's block. Save the
  test names of the three legs (`TT`/`TN`/`TL` with `-- --list`) to `$RD/tests-ba-{full,none,gitlab}.txt` for T4.
  files: docs/plans/m9a-workflow-images.md · verify: GATE · check: `grep -q '^BA verified (' docs/plans/m9a-workflow-images.md` · depends: —
- [ ] M9a.T1: Crate scaffold. RED: `meta` in `src/lib.rs` (id `github-actions`; kinds `docker-action`, `container`, in this
  order; each help names its keys), against `KINDS = []`. GREEN: `Cargo.toml` (§F.1), workspace dependency, `Cargo.lock`
  (`cargo metadata --offline`), `src/{lib.rs,position.rs,discover.rs}` with the types of §F and stubs: `position` → `None`,
  `discover` → `Ok(vec![])`, `resolve` → the skeleton skipped with `todo`. **Changed test:** `skip_sites.rs` `KNOWN_MENTIONS`
  gains the skeleton line of the new crate (20 → 21, before `pin-gitlab-ci`). Planted: kind id `docker` → `meta` red.
  files: Cargo.toml, Cargo.lock, crates/pin-github-actions/{Cargo.toml,src/*}, crates/pin-core/tests/skip_sites.rs · verify: TA '' && `cargo test --locked -p pin-core --all-features --test skip_sites` · check: `grep -q 'pin-github-actions' Cargo.toml && grep -q 'pub enum Target' crates/pin-github-actions/src/discover.rs` · depends: T0

**Fork A:** lanes P, W and G from the T1 commit. P needs no cargo target. P may also start before T0, on its own branch from
`main`: it touches no crate, and its result decides whether the written form is right at all.

### Lane P — runner proof (`.worktrees/m9a-p`; ∥ W, G)

- [ ] M9a.T2: The proof workflow (§G.1, texts ready; checked at planning with actionlint 1.7.12 and zizmor 1.32.0). It runs an
  image in every form the plugin writes, each tag naming an **older version than its digest** (D846), and compares the version inside
  with that of the digest. RED: with the workflow added,
  `nix build .#checks.x86_64-linux.workflows` fails (`unpinned uses: above`). GREEN: in that check only, the accepted
  forms of §F.6, and `.github/actions` in its file set, in the `uses:` grep and in the zizmor call. Planted: (a) drop the
  digest of a `docker://` line in the workflow, then of the one in the composite action → red each time;
  (b) `actions/checkout@v7` → red.
  files: .github/workflows/image-pins.yml, .github/actions/{image-pin,image-pin-steps}/action.yml, nix/checks.nix (`workflows` only) · verify: `nix build -L .#checks.x86_64-linux.workflows` · check: `grep -q 'docker://alpine:3.19.0@sha256:' .github/workflows/image-pins.yml && grep -q 'actions/image-pin-steps' .github/workflows/image-pins.yml` · depends: —
- [ ] M9a.T3: **Owner step** (question O1). Main prepares the local branch `m9a-runner-proof` (§Runner proof: `github/main`
  plus the three proof files, nothing else). The owner pushes it, waits for the workflow `image-pins` and gives main the run
  URL. Main replaces the line `Runner proof: pending` by URL, commit, date and runner version, after checking the points there. A red run stops M9a: the output format is a design question then, not a fix.
  files: docs/plans/m9a-workflow-images.md · verify: §Runner proof · check: `grep -qE '^Runner proof: https://github\.com/.*/actions/runs/[0-9]+' docs/plans/m9a-workflow-images.md` · depends: T2 (blocks only T24)

### Lane W — the "known, not built" example moves (`.worktrees/m9a-w`; target `main`; crates/pin-toolkit only; ∥ G)

After T14 the full build has every plugin, so no test there can show "plugin X not in this build". The example becomes `helm`
in builds without it. The feature exists already, so this is a pure test change that is green before and after (D838).

- [ ] M9a.T4: Integration tests. Per §Existing tests changed, rows W1–W6. Rule: a test **about** the unbuilt plugin gets
  `#[cfg(not(feature = "helm"))]` and names `helm`; a row or warning inside a larger test moves to its own test with that
  `cfg`, and the rest keeps running in every build. Evidence in the commit body: comparison with T0's lists; ∀ moved test:
  in `TN` or `TL`, not in the full build; ∀ other test: listed as before. Planted: `not_in_build` returns `Ok` for `helm` →
  W3, W4, W5 red in `TL`.
  files: crates/pin-toolkit/tests/{cli,aliases,exit_codes,config_layers,projects,verbosity}.rs · verify: TT '' && TN '' && TL '' · check: `! grep -rn 'plugin github-actions not in this build' crates/pin-toolkit/tests && grep -q 'fn pin_helm_alias_not_in_build' crates/pin-toolkit/tests/aliases.rs` · depends: T1
- [ ] M9a.T5: Unit tests of `show.rs`, rows W7 and W8. Planted: (a) an unbuilt plugin prints its default lines →
  `plugins_unbuilt_lists_set_keys_only` red in `TN`; (b) `ignore` names only the highest layer →
  `origin_plugin_lists_and_kinds` red in `TT` **and** `TN`.
  files: crates/pin-toolkit/src/show.rs (tests only) · verify: TT show && TN show · check: `! grep -q '"github-actions"' crates/pin-toolkit/src/show.rs` · depends: T4

### Lane G — the crate (`.worktrees/m9a-g`; target `g`; crates/pin-github-actions only; ∥ W)

- [ ] M9a.T6: Positions (D793, D830). RED: `position_table` (every row of §G.2), property `position_only_listed` (∀ path of a
  fixed-seed generator over the keys `jobs, runs, steps, uses, image, container, services, parallel, with, env, x` and
  indexes, length ≤ 7: `position(p).is_some()` ⟺ the path's text form matches one of the regexes in the test). GREEN: §F.2.
  Planted: (a) accept `[.., Key("image")]` anywhere → both red; (b) no `parallel` arm → the table red.
  files: crates/pin-github-actions/src/position.rs · verify: TA position · check: `grep -q 'fn position_only_listed' crates/pin-github-actions/src/position.rs` · depends: T1
- [ ] M9a.T7: Images and "no row" (B1–B8, B21–B23). RED: `image_table` (kind, value without prefix, exact token span, line),
  `no_row_table`. GREEN: `image` and the `Image` half of `scalar` (§F.3). Planted: (a) `eq_ignore_ascii_case` for steps too →
  the row `DOCKER://alpine` red; (b) no `docker://` cut in `container:` → B3 red; (c) `runs.image: Dockerfile` as image → red.
  files: crates/pin-github-actions/src/discover.rs · verify: TA table · check: `grep -q 'fn no_row_table' crates/pin-github-actions/src/discover.rs` · depends: T6
- [ ] M9a.T8: Skips and aliases (B12–B18). RED: `skip_table` (reason text and class), `reason_precedence` (expression → anchored value → block scalar →
  multi-line scalar, by pairs), `alias_table`, `alias_flood_is_linear` (one anchored text of 1 MB, 100 000 aliases: < 2 s in a
  debug build; Σ of all row texts ≤ 2 × file size). GREEN: the rest of §F.3. Planted: (a) copy the anchor's text into each
  alias row → the flood red; (b) no `read` set → B15 red; (c) drop the `Services` arm → `services: ${{ … }}` red.
  files: crates/pin-github-actions/src/discover.rs · verify: TA '' · check: `grep -q 'fn alias_flood_is_linear' crates/pin-github-actions/src/discover.rs` · depends: T7
- [ ] M9a.T9: The plugin. `tests/common/mod.rs` = the pin-helm harness without its helm parts (§G.3). RED in
  `tests/plugin.rs`, through `DynPlugin::plan`: `pins_keep_the_prefix` (B1–B8), `current_is_ok` (B9), `stale_is_repinned`
  (B10), `update_bumps_the_tag` (B11), `skips_send_no_request` (∀ rows B12–B14, B16, B18–B20: exactly the
  expected skip row, and the request log equals that of the pinned sibling image alone), `ignore_matches_without_prefix` (B27,
  sibling pinned), `action_file_without_docker_is_not_parsed` (B33: templated text at the path `charts/a/templates/action.yaml`
  → no row, no error; the same text as `x.yml` → error; with `Docker://` added → error; a real action file → its rows), `off_rule_row` and `kind_off_finds_nothing` (B26), `unresolved_leaves_the_others` (B24). GREEN: §F.4. Planted:
  (a) pass `start + DOCKER.len()` as token start → `pins_keep_the_prefix` red on the quoted row; (b) ignore key with prefix →
  red; (c) resolve a `Skip` → `skips_send_no_request` red; (d) no `may_hold_images` → B33 red; (e) `may_hold_images` with a
  case-sensitive search → B33 red.
  files: crates/pin-github-actions/src/lib.rs, crates/pin-github-actions/tests/{plugin.rs,common/mod.rs} · verify: TA '' · check: `grep -q 'pin_inline_image' crates/pin-github-actions/src/lib.rs && ! grep -rnE 'RegistryClient|reqwest|std::env|std::fs' crates/pin-github-actions/src` · depends: T8
- [ ] M9a.T10: Fixtures and properties (scenario 12, B29). Fixtures of §G.4 with new snapshots `<stem>__{file,human}`;
  `tests/fixture_properties.rs`: P1–P5 of §Properties; `tests/tree_parity.rs`. Test-only. Planted: (a) edit one byte left of
  the token → P1 red; (b) hide the rows of one position → P3 red; (c) append the digest again on a pinned token → P2 red.
  files: crates/pin-github-actions/tests/{fixtures/*.yml,snapshots/*,fixture_snapshots.rs,fixture_properties.rs,tree_parity.rs} · verify: TA '' · check: `grep -q 'fn second_run_has_no_edits' crates/pin-github-actions/tests/fixture_properties.rs` · depends: T9
- [ ] M9a.T11: Real files. `tests/corpus.rs`, `#[ignore]`: ∀ `*.yml|yaml` below `PIN_CORPUS_DIR`: the plugin's `scan` (with the real file name) returns `Ok`, else
  the file and its message are printed and the test fails; prints files, targets by kind, skips by reason. Run it once over
  `.github` of the repositories in §G.5; result → `$RD/corpus.md`. A file that GitHub accepts and we refuse is a finding for
  main (M8a found its worst bug this way). Not part of GATE.
  files: crates/pin-github-actions/tests/corpus.rs · verify: `PIN_CORPUS_DIR=<dir> cargo test --locked -p pin-github-actions --test corpus -- --ignored --nocapture` · check: `grep -q 'PIN_CORPUS_DIR' crates/pin-github-actions/tests/corpus.rs` · depends: T9

- [ ] M9a.T12: **Join A.** Merge P, W, G; remove their worktrees and branches and the target `g`; GATE.
  files: — · verify: GATE · check: `git log --oneline -20 | grep -q 'M9a.T12'` · depends: T2, T5, T10, T11

### Serial — into the binary (worktree `m9a`)

- [ ] M9a.T13: Goldens ignore the idle plugin (D839). RED: unit `idle_block_is_dropped_only_when_idle` in
  `tests/support/mod.rs` (idle block → dropped; a count ≠ 0 or an error entry → stays, and the count assertion panics).
  GREEN: `without_idle_github_actions` (§F.5), used in `drift.rs` `record` (JSON stdout only)
  and `anyway_keys_off.rs` `rendered` (only for the mode `--json`; it also runs `-v`, whose text has no such block);
  `follow_base.rs`: `json_view` drops the same entry, `NEW_KEYS` gains `plugins.github-actions.{run,files,ignore}`. No
  behaviour yet: the plugin is not compiled, so the helper expects 0 blocks. Planted: always return the text unchanged → red
  after T14's wiring (do it there, name it in T14's commit).
  files: crates/pin-toolkit/tests/{support/mod.rs,drift.rs,anyway_keys_off.rs,follow_base.rs} · verify: TT idle_block && TT '--test drift --test follow_base --test anyway_keys_off' && SNAP0 · check: `grep -q 'fn without_idle_github_actions' crates/pin-toolkit/tests/support/mod.rs` · depends: T12
- [ ] M9a.T13a: Default globs of `github-actions` yield (D844, OLD0). RED: `yielding_claim_steps_back` in `walk.rs` (walked **and**
  explicit; claims `p1`, `p2` and the yielding `y`: `y` alone → `y`; `p1`+`y` → `p1`, no conflict; `p1`+`p2`+`y` → the
  existing error, which names only `p1` and `p2`; `p1`+`y` with an empty `yields` → the existing error), `yields_only_with_default_files` in
  `enable.rs` (`github-actions` without `files` → true, also with `run = true`; with `files`, in any layer → false; `gitlab-ci`,
  `helm` → false), against `yields` → `false`. GREEN: §F.9. No behaviour yet: the plugin is not built. Planted: (a) ignore the
  configured `files` → the second red; (b) filter only walked files → the first red.
  files: crates/pin-toolkit/src/{walk,enable,defaults,projects}.rs · verify: TT yield && TT walk && TN '' && SNAP0 · check: `grep -q 'fn yielding_claim_steps_back' crates/pin-toolkit/src/walk.rs && grep -q 'pub fn yields' crates/pin-toolkit/src/enable.rs` · depends: T13
- [ ] M9a.T14: Wiring: built and on by default (D792). RED: new `tests/github_actions.rs` `workflow_images_are_pinned`
  (**scenario 1**: one file with `container: alpine:3.20` and a service map `image: redis:7`; the file after the run equals the
  input with the two digests inserted), `defaults.rs` `github_actions_files_glob_table` (§G.6). GREEN: feature
  `github-actions = ["dep:pin-github-actions"]`, in `default`; dependency and dev-dependency; `known.rs` `compiled()` pushes it
  last (`KNOWN` order); the four globs in `defaults.rs`. ≈ 15 production lines. **Changed tests:** rows B1x–B8x of §Existing
  tests changed, each expectation conditional on `cfg!(feature = "github-actions")`; the three new lines in README's defaults
  block. Planted: (a) push before `HELM` → `compiled_in_known_order` red; (b) leave it out of `default` →
  `default_features_are_every_plugin` red; (c) `**/.github/workflows/*.yml` → the glob table red; (d) T13's. NIX is red until T18.
  files: crates/pin-toolkit/{Cargo.toml,src/known.rs,src/defaults.rs,src/projects.rs}, Cargo.lock, crates/pin-toolkit/tests/{github_actions,cli,config_layers,run,helm_values,readme_defaults}.rs, README.md (defaults block only) · verify: TT '' && TN '' && TL '' && `cargo test --locked -p pin-toolkit --no-default-features --features github-actions` && SNAP0 · check: `grep -q 'github-actions = \["dep:pin-github-actions"\]' crates/pin-toolkit/Cargo.toml && grep -q '"\*\*/action.yaml"' crates/pin-toolkit/src/defaults.rs` · depends: T13a

**Fork B:** lanes E and N from the T14 commit; D starts when E is finished and takes over its target (all three run cargo, and
only two targets are allowed).

### Lane E — end to end (`.worktrees/m9a-e`; target `main`; tests only; ∥ N)

- [ ] M9a.T15: Scenarios in `tests/github_actions.rs`. `second_run_is_ok` (**scenario 2**: both rows `ok`, exit 0, bytes and
  mtime unchanged), `expression_sends_no_request` (**scenario 3**: the row is `skipped (expression)` with class `unknown-value`, the
  sibling is pinned, only the sibling's requests are seen), `twice_without_edits_lf_and_crlf` (**scenario 12**),
  `check_is_red_until_pinned` (`--check`: exit 1 and no write, then 0 after the pin), `unresolved_exits_1` (B24),
  `broken_yaml_exits_2_others_written` (B25), `templated_action_is_ignored` (B33: exit 0, sibling pinned), `only_root_workflows_are_read` (`sub/.github/workflows/x.yml` has no row,
  `sub/dir/action.yml` has one), `alias_name_runs_the_plugin_alone` (argv[0] `pin-github-actions`), `one_request_per_image`
  (the same image in `.gitlab-ci.yml` and a workflow: one manifest request). Planted: (a) skip `apply` for CRLF files → 12 red;
  (b) map a scan error to an empty target list → B25 red.
  files: crates/pin-toolkit/tests/github_actions.rs · verify: TT '--test github_actions' · check: `grep -q 'fn twice_without_edits_lf_and_crlf' crates/pin-toolkit/tests/github_actions.rs` · depends: T14
- [ ] M9a.T16: Switches, claims and safety. `opt_outs` (∀ of `[plugins.github-actions] run = false`, `--skip`, a `[[pin.rules]]`
  entry with `style = "off"`, `--pin github-actions:container=off`, `ignore`, `files`: exit 0 and the image unchanged. Controls:
  the same workflow without the switch is pinned; an image in `.gitlab-ci.yml` is pinned in **every** case; with
  `container=off` a `docker://` step of the same file is pinned), `rule_for_the_action_kind_has_no_effect` (B30, sibling pinned),
  `other_claims_win` (B28, B32; walked and explicit: rows, exit code, requests and file bytes equal those of the same run with
  `--skip github-actions`, and gitlab-ci's pin is there), `configured_files_claim_twice` (B31, walked and explicit),
  `unknown_registry_gets_no_login` (`GITHUB_TOKEN` and a docker login for `ghcr.io` set; the file names
  `evil.example.com/x:1`: its fake receives **at least one** request, none has `authorization`, and the image is pinned),
  `control_characters_are_escaped` (`"alpine:\e[31m"`: the row is there, without a raw escape). Planted: (a) drop `escape` in the
  row → red; (b) `discover` → `Ok(vec![])` → `opt_outs` and `unknown_registry_gets_no_login` red; (c) `yields` → `false` →
  `other_claims_win` red.
  files: crates/pin-toolkit/tests/github_actions.rs · verify: TT '--test github_actions' · check: `grep -q 'fn unknown_registry_gets_no_login' crates/pin-toolkit/tests/github_actions.rs && grep -q 'fn other_claims_win' crates/pin-toolkit/tests/github_actions.rs` · depends: T15
- [ ] M9a.T17: Live test `live_workflow_images_pin` next to `live_helm_values_pin` (`PIN_CI_LIVE=1`, else a SKIP line): a
  workflow with `docker://alpine:3.20` and `container: alpine:3.20` gets `@sha256:<64 hex>` twice, `--check` then exits 0.
  Run it once by hand.
  files: crates/pin-toolkit/tests/live.rs · verify: `PIN_CI_LIVE=1 cargo test --locked -p pin-toolkit --test live live_workflow` · check: `grep -q 'fn live_workflow_images_pin' crates/pin-toolkit/tests/live.rs` · depends: T14

### Lane N — gate, nix, proof tie (`.worktrees/m9a-n`; target `n`; ∥ E, D)

- [ ] M9a.T18: Gate and nix (§F.7). RED: NIX at T14 fails with `gitlab-ci disabled: trimmed build` and `duplicate plugins: must
  be the same derivation`. GREEN: the assertions with three plugins; a `github-actions` leg in both feature matrices;
  `pin-github-actions` in the D38 lists and as its own test run in gate.sh; new check `nextest-gitlab-ci` (D841). Planted:
  `trimmed` expects `[ "helm" ]` → red.
  files: nix/checks.nix, scripts/gate.sh · verify: GATE && NIX · check: `grep -q 'nextest-gitlab-ci' nix/checks.nix && grep -q 'pin-github-actions' scripts/gate.sh && grep -q 'for f in "" helm gitlab-ci github-actions' nix/checks.nix` · depends: T14
- [ ] M9a.T19: The proof files are what the plugin writes, and this repository's own `--check` leaves them alone. RED in
  `crates/pin-github-actions/tests/proof.rs` (`include_str!` of the three proof files): `plugin_writes_the_proven_files` (a text
  regex, not the plugin, removes every `@sha256:<64 hex>`: exactly 8; the plugin runs against a fake that serves the two digests
  for `alpine:3.19.0`, `alpine:latest` and `redis:7.0.15-alpine`: exactly 8 rows, all `pinned`, and the files equal the
  committed ones byte for byte), `proof_covers_every_form` (the set of (place, shape, prefix, tag) = the eight rows of §G.1; place
  and shape come from the **path** by regexes in the test, not from `position`), `proof_tags_name_another_version` (∀ tagged
  form: the tag is not the version the workflow tests for). RED in `crates/pin-toolkit/tests/proof_config.rs`
  (`cfg(feature = "github-actions")`): `own_config_ignores_only_the_proof` (scratch repository with the three files and this
  repository's `.pin-toolkit.toml`, a fake with other digests for the three tags, `github-actions --check`: without the
  `ignore` key 8 `pinned` rows and exit 1; with it no row and exit 0; an added workflow with `alpine:3.20` has a row in both).
  GREEN: §F.10 in `.pin-toolkit.toml`; the proof files and `.pin-toolkit.toml` in `nix/common.nix`'s file set (as `.gitlab-ci.yml`
  is). Planted: (a) write the tag form without tag → the first red; (b) `discover` → `Ok(vec![])` → the first red; (c) delete
  the composite action's step, then the service text → the second red each time; (d) drop `alpine@*` from `ignore` → the last red.
  files: crates/pin-github-actions/tests/proof.rs, crates/pin-toolkit/tests/proof_config.rs, .pin-toolkit.toml, nix/common.nix · verify: TA '--test proof' && TT '--test proof_config' && NIX · check: `grep -q 'fn plugin_writes_the_proven_files' crates/pin-github-actions/tests/proof.rs && grep -q 'image-pins.yml' nix/common.nix && grep -q 'plugins.github-actions' .pin-toolkit.toml` · depends: T18

### Lane D — documentation (`.worktrees/m9a-d`; after E, on its target `main`; ∥ N)

- [ ] M9a.T20: README (§H). RED: `readme_behaviour_changes_m9a` in `tests/readme_keys.rs`: the entry exists and has the
  phrases of §H.2; the whole README has none of `known, not built`, `not built yet`, `unused until built`,
  `plugin github-actions not in this build`. GREEN: §H.
  files: README.md, crates/pin-toolkit/tests/readme_keys.rs · verify: TT readme && `bash scripts/check-readme-anchors.sh` · check: `grep -q 'Behaviour changes (M9a)' README.md && grep -q 'fn readme_behaviour_changes_m9a' crates/pin-toolkit/tests/readme_keys.rs` · depends: T17

### Join B and close-out (serial; worktree `m9a`)

- [ ] M9a.T21: **Join B.** Merge E, N, D; remove worktrees, branches and the target `n`; GATE and NIX.
  files: — · verify: GATE && NIX · check: `git log --oneline -20 | grep -q 'M9a.T21'` · depends: T16, T17, T19, T20
- [ ] M9a.T22: Final review of `BA..HEAD` by a fresh read-only reviewer (Opus), with §Security checklist → `$RD/m9a-review.md`.
  Fixes as `T22a…`, RED first; H and M must be closed.
  files: as found · verify: verdict line in the file · check: — · depends: T21
- [ ] M9a.T23: Spec close-out. §4 A2, A3 (output, skip reasons `expression`, `anchored value`); §6.1 (crate, feature, default);
  §10: row M9 becomes M9a (done), M9b, M9c; §12: D790–D799 as far as built, D830–D846; D149 gets "superseded by D838"; D39 and D792 get "narrowed by D844"; §14.1:
  what stays open (§Coverage gap).
  files: docs/superpowers/specs/2026-11-09-pin-toolkit-design.md, docs/plans/m9a-workflow-images.md · verify: TT readme · check: `grep -q '^| D846 ' docs/superpowers/specs/2026-11-09-pin-toolkit-design.md` · depends: T22
- [ ] M9a.T24: Done. GATE and NIX at the final commit; the runner proof is recorded (T3) and its commit has the same proof files as
  HEAD (`git diff --quiet <proof sha> HEAD -- .github/workflows/image-pins.yml .github/actions`); by hand, with network:
  `pin-toolkit --check` in this repository exits 0. It has no `github-actions` row: `ci.yml` has no image and the proof images are
  ignored (D846); that the check is not blind is shown by T19 `own_config_ignores_only_the_proof` and T17. Report to main; the merge is main's.
  files: — · verify: GATE && NIX · check: `grep -qE '^Runner proof: https://github\.com/' docs/plans/m9a-workflow-images.md` · depends: T23, T3

### Lanes and files (disjoint)

| Fork | Lane | Files |
|---|---|---|
| A | P (T2) | `.github/workflows/image-pins.yml`, `.github/actions/**`, `nix/checks.nix` |
| A | W (T4–T5) | `crates/pin-toolkit/tests/{cli,aliases,exit_codes,config_layers,projects,verbosity}.rs`, `crates/pin-toolkit/src/show.rs` |
| A | G (T6–T11) | `crates/pin-github-actions/**` |
| B | E (T15–T17) | `crates/pin-toolkit/tests/{github_actions,live}.rs` |
| B | N (T18–T19) | `nix/{checks,common}.nix`, `scripts/gate.sh`, `.pin-toolkit.toml`, `crates/pin-github-actions/tests/proof.rs`, `crates/pin-toolkit/tests/proof_config.rs` |
| B, after E | D (T20) | `README.md`, `crates/pin-toolkit/tests/readme_keys.rs` |

T3 is main's edit of this plan on the integration branch, never in a lane.

## Runner proof

Runner proof: pending

**Why.** The runner's code passes the text after `docker://` unchanged to `docker pull` (`PipelineTemplateConverter.cs` l.341 and
l.601, `ActionManager.cs` l.1467, `DockerCommandManager.cs` l.96, read on 2026-12-25). But Docker's reference documents only
`NAME[:TAG|@DIGEST]`, one or the other, and GitHub's server checks a workflow before any runner sees it; that code is not
public. So "image:tag@sha256:…" is common practice, not a documented promise, and one real run has to show it.

**How.** GitHub's `main` (`b0084fdb`) is 589 commits behind the local one. A push of `m9a-p` would publish all of
them, so the proof branch starts at `github/main` and adds only the three files.

```sh
# main prepares it (local only)
git worktree add .worktrees/m9a-proof -b m9a-runner-proof github/main && cd .worktrees/m9a-proof
git checkout m9a-p -- .github/workflows/image-pins.yml .github/actions
git -c commit.gpgsign=false commit -m 'Runner proof for image pins (M9a)'
git diff --stat github/main..HEAD          # exactly three files

# the owner, once (agents never push)
git push github m9a-runner-proof           # starts the workflow image-pins; ci.yml does not run for branches
gh run watch                               # or the Actions tab of the repository
git push github --delete m9a-runner-proof  # afterwards
```

**Why the tags are wrong on purpose (D846).** If tag and digest name the same image, a runner that drops the digest is green
too. So every tagged form has an older tag (`alpine:3.19.0`, `redis:7.0.15-alpine`) and the digest of a newer image (`3.20.3`,
`7.2.5`; all five looked up on 2026-12-25). Each job tests the version, so green means: the digest was used, at that place.

**What main checks before recording it:**
1. The three jobs `steps`, `container-text`, `container-map` are green and no step was skipped.
2. The log of `container-text` has two lines `redis_version:7.2.5`.
3. As a cross-check, the log has `docker pull alpine:3.19.0@sha256:1e42bbe2…`: tag and digest were passed on together.

**Later.** The workflow stays (D840): it runs again when one of its files changes and by hand (`workflow_dispatch`).

## Existing tests changed

| Row | Test | Change and reason |
|---|---|---|
| W1 | `cli.rs` `plugins_notes_an_unbuilt_only_plugin` | `--only helm`; `cfg(all(gitlab-ci, not(helm)))`; its `--only nope` half becomes `plugins_unknown_only_is_an_error` and runs in every build |
| W2 | `aliases.rs` `pin_github_actions_alias_not_in_build` | → `pin_helm_alias_not_in_build`, `cfg(not(helm))` |
| W3 | `exit_codes.rs` rows 11, 12 | → own test `unbuilt_plugin_rows`, `cfg(not(helm))`, id `helm` |
| W4 | `config_layers.rs` `only_and_subcommand_rules` | the three rows with exit 2 for the unbuilt plugin → `only_and_subcommand_rules_unbuilt`, `cfg(all(gitlab-ci, not(helm)))`; the `--skip github-actions` and `pin-ci` rows stay. `not_built_plugin_in_config_is_a_notice` → `cfg(not(helm))`, table and rule name `helm` |
| W5 | `projects.rs` `cli_enable_error_is_fatal_once`, `plan_notices_once_per_run`, const `NOT_BUILT` | `cfg(not(helm))`, id `helm` |
| W6 | `verbosity.rs` case `warned`, `default_prints_warnings` | table `[plugins.helm] run = true`; the third warning and the count are expected only without `helm` |
| W7 | `show.rs` `plugins_unbuilt_lists_set_keys_only` | id `helm`, `cfg(not(helm))`; it runs in the no-plugin leg, which nix has |
| W8 | `show.rs` `origin_plugin_lists_and_kinds`, `origin_options_and_hosts` | id `helm`, **no** `cfg`: they test how layers combine, in every build. Lines that end in `  # default` (only a built helm has them) are dropped before the comparison; the expected lines stay |
| B1x | `cli.rs` `plugins_lists_compiled_and_known` (and W1's listing) | new `github_actions_listing(state)` next to `helm_listing` |
| B2x | `cli.rs` `config_show_prints_defaults`, `config_show_prints_global_and_repo_values` | new `github_actions_defaults(run)`: the lines `run`, `files`, `ignore` |
| B3x | `config_layers.rs` `helm_ids()` | → `other_ids()`: `helm`, `github-actions`, each if built; `cfg!(any(…))` l.90 gains the feature |
| B4x | `run.rs` `json_plugins_are_the_enabled_plugins` | the key set gains `github-actions` |
| B5x | `helm_values.rs` l.158, l.288 | JSON plugin ids gain `github-actions`; the file's `cfg(all(…))` gains the feature |
| B6x | `projects.rs` (src) `union_ids_start_and_routed_projects` | ids gain `github-actions`; the "all off" config turns it off too |
| B7x | `defaults.rs` `gitlab_ci_files` | its last line (`github-actions` has no files) goes; T14's glob table replaces it |
| B8x | `readme_defaults.rs` | `cfg(all(…))` gains the feature; README block gains three lines |
| B9x | `walk.rs` unit tests that call `route` | unchanged: a `route(inputs, claims, forced)` in `mod tests` passes `&[]` for the new parameter |
| — | `skip_sites.rs` `KNOWN_MENTIONS` | one skeleton line of the new crate (T1) |
| — | `drift.rs`, `anyway_keys_off.rs`, `follow_base.rs` | T13's mask; no assertion gets weaker: a plugin that reports anything is not masked |

## Design notes (read first)

### Motivation

`container: node:22` in a workflow runs whatever the tag points to today. GitHub's own lockfile does not cover images (design
§2), so M9a writes the digest behind the tag, exactly as the tool does in GitLab files.

### Approach

One pure scan (`yaml::scan`, no template masking) walks the values of a file. `position(path)` decides whether a value stands
where GitHub expects an image. The value without `docker://` goes, together with the **token as written** (quotes and prefix
included), to the existing `pin_inline_image`. That function appends or replaces what follows the last `@`, so the prefix
survives without new edit code. Everything after the scan (registry, logins, `--update`, release age, moved tags, policy,
report) exists already. Two guards protect users who upgrade: the default globs yield to other plugins (D844), and an action file
without `docker://` is not parsed (D845).

### Facts the plan rests on (checked 2026-12-25)

| Fact | Source | Consequence |
|---|---|---|
| In `uses:` and `container:`/`services:` the prefix `docker://` must be lower case; in `runs.image` any case works | `PipelineTemplateConverter.cs` l.341, l.601 (`Ordinal`); `ActionManager.cs` l.1467 (`OrdinalIgnoreCase`) | D832 |
| An empty `container:` or service image means "no container" | `ConvertToJobContainer` returns `null` | no row (B21) |
| `runs.image` without `docker://` is a Dockerfile path or an error | `DockerUtil.IsDockerfile`, `ActionManager.cs` l.1479 | no row |
| A tagless `docker://alpine@sha256:…` is looked up as `latest`, and an exact tag whose digest differs is re-pinned: both make `--check` red | `oci/image_ref.rs` l.135, `oci/decide.rs` l.64–80, `moved.rs` l.52 | D846 |
| Two claims for one file are an error today, exit 2 | `walk.rs` l.440 | D844 |
| `services:` as a whole may be an expression | `workflow-v1.0.json`: `services` has a `context` | D836 |
| `parallel:` groups hold ordinary steps, also nested ones | `workflow-v1.0.json`: `parallel-steps` → `steps-item` | `step_uses` recurses |
| GitHub accepts YAML anchors and aliases | [reusing configurations](https://docs.github.com/en/actions/reference/workflows-and-actions/reusing-workflow-configurations) | D835 |
| `splice_value` and `splice_update` keep everything before the last `:`/`@` | `crates/pin-core/src/oci/splice.rs` | the prefix needs no code (T9 proves it) |
| The nix check `workflows` refuses every `uses:` that is not a full commit SHA, and any zizmor finding | `nix/checks.nix` l.289–317 | T2 changes it |
| `./` action references are a zizmor finding (`self-repository`), `$/` is unknown to actionlint 1.7.12 | both run at planning | `./` with an ignore comment |

### Decisions

| # | Choice | Rationale | Rejected |
|---|---|---|---|
| D830 | The position in the document decides, not the file name: `jobs.*` and `runs.*` positions are read in every claimed file | users can set `files`; the two shapes never collide | workflow or action by path: wrong for configured files |
| D831 | A row's `reference` and the `ignore` key are the image without `docker://`; `old` and `new` show the token as written | `ignore = ["alpine:*"]` works alike in all plugins | with prefix: a second spelling for one image |
| D832 | Prefix case as the runner has it | we must not pin what the runner refuses | ignore the case everywhere |
| D833 | A `uses:` that is not `docker://` has no row in M9a; rules for the kind `action` are accepted and do nothing | design §3; as `chart-dependency` since M8a; README says it | a `skipped` row for each action: noise that M9b removes again |
| D834 | Block and multi-line values keep C1's texts `block scalar`, `multi-line scalar` | one image rule for all plugins (D797) | pin single-line blocks: a special case nobody needs |
| D835 | An alias where an image is expected → `skipped (anchored value)`, reference = `*name`. No row if it stands for a container or service map whose image was read where it is written, or for a whole step, job or `services:` map | D798; nothing is dropped silently, nothing is reported twice; the text of the anchor is not copied, so 100 000 aliases stay small | show the anchor's text: memory grows with aliases × text length |
| D836 | `services: ${{ … }}` → one row `skipped (expression)` | otherwise the services of a job vanish from the report | no row |
| D837 | Images without a tag are pinned (`alpine` → `alpine@sha256:…`) | D797, as C1 | skip as in Helm: there the chart may supply a tag, here nobody does |
| D838 | The "known, not built" example is `helm` in builds without it (supersedes D149) | every plugin is built now; the behaviour is still tested in the legs that can show it | an invented plugin id in `KNOWN`: test data in the product; delete the tests |
| D839 | Frozen goldens are compared after removing the **idle** `github-actions` block; no snapshot is recorded again | the goldens guard V1e work on other branches ("never re-recorded"); the new key itself is asserted in `run.rs` | re-record 37 files: hides other changes and conflicts with those branches |
| D840 | The proof workflow stays in the repository; T19 ties it to the plugin's output | GitHub can change its behaviour; the plugin's format cannot drift from the proven one | a one-off branch: the evidence ages |
| D841 | New nix check: `pin-toolkit` tests with only `gitlab-ci` | W1, W3, the first half of W4 and the warning of W6 need gitlab-ci **and** an unbuilt plugin; CI has no such test leg today | only gate.sh: CI would lose tests it runs now |
| D842 | `GITHUB_TOKEN` for `ghcr.io` stays as it is; the check of `GITHUB_SERVER_URL` comes with M9b (D810) | design §7; no new credential code in M9a | do it here: a change in credential code would need its own security review |
| D843 | Only `position` and `discover` are new logic; the test harness is copied from pin-helm, reduced | each plugin crate has its own harness today | a shared harness in `pin-core::test_support`: a refactor of two crates |
| D844 | **The default globs of `github-actions` yield:** a file that another enabled plugin claims too goes to that plugin, walked or explicit, `.github/` included. With `plugins.github-actions.files` set, D39 applies as always. *Deviation* from D39 (two claims → error) and D792 (on by default for all files of design §4); decided by main on 2026-12-25 | switching a new plugin on must not take a file from gitlab-ci or turn a working run into exit 2. Who writes `files` for the plugin has decided, so an overlap is an error again | D39 unchanged with a release note: breaks existing users. Yield always: hides a conflict the user wrote. `gitlab-ci` by name: a helm `files` glob has the same problem |
| D845 | A file named `action.yml` or `action.yaml` without the text `docker://` (any case) has no targets and is not parsed | the name is generic: a Helm `templates/action.yaml` is no YAML and would turn `--check` into exit 2. In a real action file every image has that text | mask templates as pin-helm does: guesses in a format that has none. Only `.github/**/action.yml`: misses actions at the root, where published actions have them |
| D846 | The proof images have tags that contradict their digests, and `.pin-toolkit.toml` ignores exactly these | only so does a green run prove that the digest is used; and the tool would "repair" them | matching tags: a runner that drops the digest stays green. No tagless form: B8 stays unproven |

### Gate (spec §2 goals and §3)

| Principle | Result |
|---|---|
| Byte splices, idempotent | PASS: P1, P2, scenario 12 |
| Nothing is skipped silently | **VIOLATION**, accepted in the design: action references have no row until M9b. Need: ship images alone. Simpler alternative: rows for all actions, which M9b would replace (D833). README names the gap. Files that yield (D844) are reported by the plugin that keeps them |
| Immutable id wherever the consumer accepts it | PASS: the runner proof checks the consumer |
| No secret in files or output; no token to a host named only by a file | PASS: no credential code; T16 `unknown_registry_gets_no_login` |
| Only `--update` changes versions | PASS: `update_bumps_the_tag`, `pins_keep_the_prefix` |
| Light dependencies, no runtime tools | PASS: no new external crate |
| Tests first, planted violations | PASS: every task names them |
| One file, one plugin (D39) | PASS, narrowed by D844: still one plugin per file, but chosen instead of refused |
| Existing tests preserved | PASS: §Existing tests changed |

### Files to read first

The design §4, §8, §10; `crates/pin-helm/src/lib.rs` and `crates/pin-helm/tests/**` (the pattern to follow);
`crates/pin-core/src/oci/decide.rs` l.190–281, `oci/splice.rs`, `yaml.rs` l.40–130, `plugin.rs` l.400–470;
`crates/pin-toolkit/src/{known,defaults,enable}.rs`, `walk.rs` l.387–455, `projects.rs` l.205–245; `crates/pin-toolkit/tests/{helm_values,follow_base}.rs`,
`tests/support/mod.rs`; `nix/{checks,common,plugins}.nix`; `scripts/gate.sh`.

### Anchors (T0 re-checks; the two branches change pin-core)

| Anchor | Command | If it changed |
|---|---|---|
| `pin_inline_image(ctx, plugin, src, line, start, end, value, kind)` | `grep -n -A10 'pub async fn pin_inline_image' crates/pin-core/src/oci/decide.rs` | adapt §F.4. `v1e1d` changes other functions of this file |
| `ScalarRef` fields `path, line, span, style, value, anchor, parent_anchor`; `Node::Alias { path, id, span, .. }` | `sed -n '/pub struct ScalarRef/,/^}/p;/pub enum Node/,/^}/p' crates/pin-core/src/yaml.rs` | adapt §F.3. `v1e1d` adds `scan_breaks`, no field |
| `Plugin` trait: required items | `grep -n 'type \|fn ' crates/pin-core/src/plugin.rs` | `v1e1d` adds `record_slot` with a default; nothing to do |
| `Finding` fields | `sed -n '/pub struct Finding/,/^}/p' crates/pin-core/src/plugin.rs` | §F.4 skeleton |
| `KNOWN_MENTIONS` length | `grep -n 'KNOWN_MENTIONS: ' crates/pin-core/tests/skip_sites.rs` | T1's count |
| Features of `pin-core` in pin-toolkit | `grep -n 'pin-core' crates/pin-toolkit/Cargo.toml` | `v1e2a` adds `local`; keep it |
| Feature legs | `grep -n 'for f in' scripts/gate.sh nix/checks.nix` | T18 adds to what is there (`v1e2a` may add a `local` leg) |
| Uses of the example plugin | `grep -rn 'github-actions' crates/pin-toolkit/src crates/pin-toolkit/tests --include='*.rs'` | a new hit joins §Existing tests changed |
| JSON goldens with all plugins | `grep -lE '^ *"helm": \{' crates/pin-toolkit/tests/snapshots/*.snap` | a new file joins T13 (`helm_values__*` run one plugin and stay) |

### Type checking

`cargo check -p pin-github-actions` after each GREEN; clippy `-D warnings` and the feature legs at the joins. Expected
rejections: a non-exhaustive `match` on `Position` or `Target`; `unexpected_cfgs` for `feature = "github-actions"` before T14
(why W uses `helm`).

### Testing strategy

| Layer | Covers | Needs |
|---|---|---|
| Unit, pure (`position`, `discover`) | which values are images, spans, skip reasons, aliases | nothing |
| Plugin (`tests/plugin.rs`, fixtures) | decisions and edits through `DynPlugin::plan` and `pin_file` | loopback fake registry |
| Binary (`tests/github_actions.rs`) | globs, exit codes, JSON, switches, credentials | loopback fakes, scratch repositories |
| Nix | plugin set, workflow lint, feature legs | nix |
| Corpus, live (by hand) | real files, Docker Hub | network |
| GitHub run (owner, once) | the consumer accepts the written form | a push to GitHub |

### Behaviour

`D(x)` = digest of `x`. Rows are in files with the needed frame around them (`jobs: {j: {…}}`).

| # | Input | Result | Test |
|---|---|---|---|
| B1 | `container: alpine:3.20` | `pinned`, `alpine:3.20@D` | `image_table`, `pins_keep_the_prefix`, scenario 1 |
| B2 | `container: {image: "node:22"}` | `pinned`, double quotes and flow style kept | same |
| B3 | `container:` ⏎ `image: 'docker://ghcr.io/o/a:v1'` | `pinned`, `'docker://ghcr.io/o/a:v1@D'`, reference `ghcr.io/o/a:v1` | same |
| B4 | `services: {a: redis:7, b: {image: redis:7}}` | two `pinned` rows | same, scenario 1 |
| B5 | step `uses: docker://alpine:3.20`, also inside `parallel:` | `pinned`, kind `docker-action` | same |
| B6 | the same in `runs.steps` | `pinned` | same |
| B7 | `runs.image: docker://a/b:1`, `Docker://a/b:1` | `pinned`, prefix as written | same |
| B8 | `container: alpine` | `pinned`, `alpine@D(latest)` | same |
| B9 | digest is current | `ok`, no edit | `current_is_ok`, scenario 2 |
| B10 | digest is old | the moved-tag rules of C1 decide (floating: quiet re-pin) | `stale_is_repinned` |
| B11 | `--update`, `docker://alpine:3.20` | `updated`, `docker://alpine:3.21@D` | `update_bumps_the_tag` |
| B12 | the value contains `${{` (whole or part, also `services:` itself) | `skipped (expression)`, class `unknown-value`, no request | `skip_table`, scenario 3 |
| B13 | `image: &i alpine:3.20` | `skipped (anchored value)` | `skip_table` |
| B14 | `image: *i` | `skipped (anchored value)`, reference `*i` | `alias_table` |
| B15 | `container: *c`, and `&c` marks a container map with an image | no row here, one row at the map | `alias_table` |
| B16 | `container: *e`, and `&e` marks another map | `skipped (anchored value)` | `alias_table` |
| B17 | anchor on a job, a step or a container map | pinned once, where written | `alias_table`, fixture `anchors` |
| B18 | `image: >-` ⏎ `alpine:3.20`; a quoted value over two lines | `skipped (block scalar)`; `skipped (multi-line scalar)` | `skip_table` |
| B19 | `"alpine\x3a3.20"` | `skipped (escaped characters)`, no request | `skips_send_no_request` |
| B20 | `container: Alpine:3.20`, `uses: docker://` | `skipped (unparseable reference)`, no request | `skips_send_no_request` |
| B21 | `runs.image: Dockerfile`; `container:` or service empty, `null`, `''`, `docker://` | no row | `no_row_table` |
| B22 | `with.image`, `env.uses`, `env.container`, `on.workflow_call.inputs.image`, top-level `image` | no row | `no_row_table`, `position_only_listed` |
| B23 | `uses: actions/checkout@v6`, `./x`, `$/x`, `jobs.j.uses` | no row in M9a (D833) | `no_row_table` |
| B24 | the registry does not know the image | `unresolved (…)`, exit 1, other rows pinned | `unresolved_leaves_the_others`, `unresolved_exits_1` |
| B25 | a workflow, or an action file with `docker://`, is not YAML | file error, exit 2, other files written | `broken_yaml_exits_2_others_written` |
| B26 | rule `style = "off"` that needs the location / that turns the kind off | `skipped (pinning off by …)` / no row | `off_rule_row`, `kind_off_finds_nothing`, `opt_outs` |
| B27 | `ignore = ["alpine:*"]`, `uses: docker://alpine:3.20` | no row, no request | `ignore_matches_without_prefix` |
| B28 | `.gitlab/ci/action.yml`, default `files` | gitlab-ci handles it as before; no error, no `github-actions` row (D844) | `yielding_claim_steps_back`, `other_claims_win` |
| B29 | LF and CRLF, run twice | the second run has no edit | `second_run_has_no_edits`, scenario 12 |
| B30 | `what = "github-actions:action"`, `style = "off"` | accepted, no notice, no effect | `rule_for_the_action_kind_has_no_effect` |
| B31 | B28 with `plugins.github-actions.files = ["**/action.yml"]` | existing error of D39: file error and exit 2; explicit: exit 2 before the run | `yields_only_with_default_files`, `configured_files_claim_twice` |
| B32 | `plugins.gitlab-ci.files = ["ci/**/*.yml", ".github/**/*.yml"]`; `ci/x/action.yml`, `.github/workflows/a.yml` | both stay gitlab-ci's (D844) | `other_claims_win` |
| B33 | `templates/action.yaml` with `{{ … }}`, without `docker://` | no row, no error (D845) | `action_file_without_docker_is_not_parsed`, `templated_action_is_ignored` |

### Scenario coverage

| Design | Executed by |
|---|---|
| Scenario 1 (container and service map, every other byte the same) | `github_actions.rs` `workflow_images_are_pinned` (T14); P1 over all fixtures (T10) |
| Scenario 2 (second run) | `second_run_is_ok` (T15) |
| Scenario 3 (expression, no request) | `expression_sends_no_request` (T15); `skips_send_no_request` (T9) |
| Scenario 12 (any fixture, LF or CRLF, twice) | `second_run_has_no_edits` (T10); `twice_without_edits_lf_and_crlf` (T15) |
| §4 positions, "not a reference", skip table (image rows) | `position_table`, `image_table`, `no_row_table`, `skip_table` (T6–T8) |
| §8 rows that apply (unresolved → 1, not YAML → 2, others still pinned) | `unresolved_exits_1`, `broken_yaml_exits_2_others_written` (T15) |
| §11 "lose the example of a known, not built plugin" | T4, T5, `nextest-gitlab-ci` (T18) |
| §13 assumption 1 (the runner accepts tag and digest) | §Runner proof (T2, T3), `plugin_writes_the_proven_files` (T19) |
| §13 assumption 2 (reading the lockfile) | not M9a: images in locked workflows are pinned (D813) |
| Scenarios 4–11 | M9b, M9c |

### Properties

- P1 `byte_exact_over_all_fixtures`: outside the replaced tokens `old = new`; every edit replaces exactly one scalar token.
- P2 `second_run_has_no_edits`: ∀ fixture × {LF, CRLF}: `run(run(f)) = run(f)`, and the second run has no `pinned` or `updated`.
- P3 `rows_equal_positions`: ∀ fixture: rows = {values at a listed position that name an image} ∪ {aliases of B14 and B16},
  computed in the test from `yaml::scan` and path regexes, not from `discover`.
- P4 `values_grow_by_a_digest`: rescan after a pin: every edited value = old value + `@sha256:<64 hex>`; every other
  (path, value) is unchanged.
- P5 `skipped_files_send_nothing`: a file with ≥ 1 row whose rows are all `skipped` causes 0 requests.
- `position_only_listed` (T6), `alias_flood_is_linear` (T8), `plugin_writes_the_proven_files` (T19).

### F. Snippets

**F.1 `crates/pin-github-actions/Cargo.toml`**: that of `crates/pin-helm/Cargo.toml` with the name changed (pin-core features
`oci`, `yaml`; dev: pin-core `test-support`, tokio, serde_json, wiremock, insta), plus `regex` as dev-dependency (P3, T6).

**F.2 `position.rs`**

```rust
/// Where GitHub expects an image (D793).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Position {
    /// `jobs.*.container`, `jobs.*.services.*`: the text, or `image:` of the map.
    Container,
    /// `jobs.*.services` itself: only an expression is reported (D836).
    Services,
    /// `uses:` of a step, in a job or a composite action.
    StepUses,
    /// `runs.image` of an action file.
    ActionImage,
}

pub fn position(path: &[PathSeg]) -> Option<Position> {
    let [Key(top), rest @ ..] = path else { return None };
    match (top.as_str(), rest) {
        ("jobs", [Key(_), Key(k), tail @ ..]) => match (k.as_str(), tail) {
            ("container", _) => image_of(tail),
            ("services", []) => Some(Position::Services),
            ("services", [Key(_), tail @ ..]) => image_of(tail),
            ("steps", _) => step_uses(tail),
            _ => None,
        },
        ("runs", [Key(k)]) if k == "image" => Some(Position::ActionImage),
        ("runs", [Key(k), tail @ ..]) if k == "steps" => step_uses(tail),
        _ => None,
    }
}

/// The value itself, or its `image:`.
fn image_of(tail: &[PathSeg]) -> Option<Position> {
    let image = match tail {
        [] => true,
        [Key(k)] => k == "image",
        _ => false,
    };
    image.then_some(Position::Container)
}

/// `[i].uses`, also inside `[i].parallel` groups (depth is bounded by `yaml::MAX_DEPTH`).
fn step_uses(tail: &[PathSeg]) -> Option<Position> {
    match tail {
        [Index(_), Key(k)] if k == "uses" => Some(Position::StepUses),
        [Index(_), Key(k), rest @ ..] if k == "parallel" => step_uses(rest),
        _ => None,
    }
}
```

**F.3 `discover.rs`**

```rust
pub const DOCKER: &str = "docker://";
const EXPRESSION: &str = "${{";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// `text[start..end]` is the token as written (quotes, prefix); `value` the image without `docker://`.
    Image { kind: &'static str, line: usize, start: usize, end: usize, value: String },
    /// Reported `skipped (<reason>)`, never resolved. `reference` and `old` end at the first line break.
    Skip { kind: &'static str, line: usize, start: usize, reference: String, old: String,
           reason: (ReasonClass, &'static str) },
}

/// Every image of `text`, sorted by position; `Err`: not valid YAML.
pub fn discover(text: &str) -> Result<Vec<Target>, ScanError>;
// 1. nodes = yaml::scan(text, ScanOpts::default())
// 2. scalars: `scalar(text, s)`; each target's `s.parent_anchor` goes into `read: HashSet<usize>`
// 3. aliases: `alias_kind(position(path)?, id, &anchored, &read)` → Skip { reference: "*name", old: "*name", (Policy, "anchored value") }
//    (`anchored: HashMap<usize, &ScalarRef>` = scalars with an anchor; line from `LineIndex`)
// 4. sort by start

/// Kind and image of `value` at `p`; `None`: not an image (no row).
fn image(p: Position, value: &str) -> Option<(&'static str, &str)> {
    match p {
        Position::Container => {
            let v = value.strip_prefix(DOCKER).unwrap_or(value);
            (!v.is_empty()).then_some((CONTAINER, v))
        }
        Position::Services => value.contains(EXPRESSION).then_some((CONTAINER, value)),
        Position::StepUses => value.strip_prefix(DOCKER).map(|v| (DOCKER_ACTION, v)),
        Position::ActionImage => {
            let prefix = value.get(..DOCKER.len())?;
            prefix.eq_ignore_ascii_case(DOCKER).then_some((DOCKER_ACTION, &value[DOCKER.len()..]))
        }
    }
}

/// First match wins.
fn reason(s: &ScalarRef, token: &str) -> Option<(ReasonClass, &'static str)> {
    if s.value.contains(EXPRESSION) { Some((UnknownValue, "expression")) }
    else if s.anchor.is_some() { Some((Policy, "anchored value")) }
    else if s.style == Style::Block { Some((Policy, "block scalar")) }
    else if token.contains('\n') { Some((Policy, "multi-line scalar")) }
    else { None }
}

/// `None`: the anchored node is read where it is written, or it is no image.
fn alias_kind(p: Position, id: usize, anchored: &HashMap<usize, &ScalarRef>, read: &HashSet<usize>)
    -> Option<&'static str> {
    match p {
        Position::Services => None,
        Position::Container => (!read.contains(&id)).then_some(CONTAINER),
        Position::StepUses | Position::ActionImage => image(p, &anchored.get(&id)?.value).map(|(kind, _)| kind),
    }
}
```

A null (`Plain` and one of ``, `~`, `null`, `Null`, `NULL`) is no target.

**F.4 `lib.rs`**: `ID = "github-actions"`, `DOCKER_ACTION = "docker-action"`, `CONTAINER = "container"`; `GithubActions` as `Helm`
in pin-helm, `type Parsed = ()`. `scan(path, text, on)` = no targets if `!may_hold_images(path, text)`, else `discover`, keeping targets whose kind is in `on`. `ignore_key` = `value` or
`reference`. `resolve`:

```rust
match t {
    Target::Image { kind, line, start, end, value } =>
        pin_inline_image(ctx, ID, src, *line, *start, *end, value, kind).await,
    Target::Skip { kind, line, reference, old, reason: (class, text), .. } =>
        finding(kind, *line, reference, old).skipped(Skip::new(*class, *text)),
}

/// D845: `action.yml` is a generic name. In an action file every image has `docker://`; without it the file is not parsed.
fn may_hold_images(path: &Path, text: &str) -> bool {
    let action = path.file_name().is_some_and(|n| n == "action.yml" || n == "action.yaml");
    !action || text.as_bytes().windows(DOCKER.len()).any(|w| w.eq_ignore_ascii_case(DOCKER.as_bytes()))
}
```

`finding` is the skeleton of pin-helm (`status: Status::Unresolved,` is the line `skip_sites.rs` lists).

**F.5 `tests/support/mod.rs`**

```rust
/// The entry of an enabled plugin that had no file, as `--json` prints it.
const IDLE: &str = concat!(
    "    \"github-actions\": {\n      \"summary\": {\n        \"pinned\": 0,\n        \"ok\": 0,\n",
    "        \"updated\": 0,\n        \"skipped\": 0,\n        \"unresolved\": 0\n      },\n",
    "      \"errors\": []\n    },\n");

/// D839: `json` without that entry; the goldens are older than the plugin. An entry with any
/// count or error is not idle: then the assertion fails.
pub fn without_idle_github_actions(json: &str) -> String {
    let built = pin_toolkit::known::compiled_plugin("github-actions").is_some();
    assert_eq!(json.matches(IDLE).count(), usize::from(built), "{json}");
    json.replacen(IDLE, "", 1)
}
```

The plugin map is a `BTreeMap`, so `github-actions` comes first and the comma after it is always there while `gitlab-ci` is
enabled. Split the pure part (`text, expected count`) from the build lookup, so that the unit test can cover both.

**F.6 `nix/checks.nix` `workflows`** (T2): the accepted `uses:` forms become

```
uses: ([^@ ]+@[0-9a-f]{40} # v[0-9]|docker://[^@ ]+@sha256:[0-9a-f]{64}$|\./)
```

and the search covers both folders (`"''${wf[@]}"` has only workflows):

```sh
if grep -rnE '^\s*(-\s+)?uses:' .github/workflows .github/actions | grep -vE '<the pattern above>'; then
```

`fileset = lib.fileset.unions [ ../.github/workflows ../.github/actions ];`, and `zizmor --offline .github/workflows
.github/actions`. The digests of `container:`, `services:` and `runs.image` are held by T19 (exactly 8). Action files have no permissions block: the `yq` loop stays on `wf`.

**F.7 `nix/checks.nix`, `scripts/gate.sh`** (T18)

| Place | New |
|---|---|
| `noPlugins` | also `github-actions.enable = false` |
| `trimmed` assertion | `[ "github-actions" "helm" ]` |
| duplicates / order | `[ "gitlab-ci" "helm" "github-actions" "gitlab-ci" ]` / `[ "helm" "gitlab-ci" "github-actions" ]` |
| `for f in "" helm gitlab-ci` (both files) | `… github-actions` |
| D38 `cargo check` and `cargo tree` lists (both files) | `pin-github-actions` |
| gate.sh, "pin-helm alone" | the same for `pin-github-actions` |
| `nextest-gitlab-ci` | copy of `nextest-no-default`: `pnameSuffix = "-gl"`, `cargoExtraArgs = "--locked -p pin-toolkit --no-default-features --features gitlab-ci"` |

**F.8 `defaults.rs`**

```rust
// GitHub reads workflows only at the root, action files anywhere (D792).
files: &[".github/workflows/*.yml", ".github/workflows/*.yaml", "**/action.yml", "**/action.yaml"],
```

**F.9 Yielding claims (T13a, D844).** `PluginDefaults` gains `yields: bool`: "the default globs step back for any other plugin's
claim"; `true` only for `github-actions`.

```rust
// enable.rs
/// D844: `id` runs with default globs that yield; configured `files` are a claim like any other (D39).
pub fn yields(eff: &Effective, id: &str) -> bool {
    defaults::plugin(id).yields && eff.plugins.get(id).is_none_or(|pl| pl.files.is_none())
}

// walk.rs: `route(inputs, claims, yields: &[&'static str], forced)`, after `ids` is collected
if ids.iter().any(|id| !yields.contains(id)) {
    ids.retain(|id| !yields.contains(id));
}

// projects.rs `prepare_one`
let yields: Vec<&'static str> = plan.ids().into_iter().filter(|id| yields(eff, id)).collect();
```

`claims` holds enabled plugins only, so with `--skip gitlab-ci` or `--only github-actions` the file is `github-actions`'s. A
subcommand or alias (`forced`) returns before this code and stays as it is.

**F.10 `.pin-toolkit.toml`** (T19). The released 0.1.1 that runs GitLab's `dogfood` job knows the table and its `ignore` key.

```toml
# The runner proof (.github/workflows/image-pins.yml) needs tags that contradict their digests, and one image without a tag.
[plugins.github-actions]
ignore = ["alpine@*", "alpine:3.19.0@*", "redis:7.0.15-alpine@*"]
```

### G. Test data

**G.1 Proof files.** The digests are those of `alpine:3.20.3` and `redis:7.2.5-alpine` on Docker Hub (2026-12-25); the tags name
older versions (D846). Checked at planning with actionlint 1.7.12, zizmor 1.32.0 and the grep of §F.6. The eight forms:

| Form | Place (from the path) | Shape | `docker://` | Tag |
|---|---|---|---|---|
| step | `jobs.*.steps[*].uses` | text | yes | yes |
| step without a tag | `jobs.*.steps[*].uses` | text | yes | no |
| step of a composite action | `runs.steps[*].uses` | text | yes | yes |
| Docker action | `runs.image` | text | yes | yes |
| container text | `jobs.*.container` | text | no | yes |
| container map | `jobs.*.container.image` | map | yes | yes |
| service text | `jobs.*.services.*` | text | no | yes |
| service map | `jobs.*.services.*.image` | map | no | yes |

`.github/workflows/image-pins.yml`:

```yaml
# Runs an image in every form pin-toolkit writes (M9a, docs/plans/m9a-workflow-images.md). Every tag names an older
# version than the digest, on purpose: a runner that drops the digest runs the wrong version and the job fails.
# `.pin-toolkit.toml` ignores these images. Keep the forms in step with crates/pin-github-actions/tests/proof.rs.
name: image-pins

on:
  workflow_dispatch:
  push:
    paths: [".github/workflows/image-pins.yml", ".github/actions/**"]

permissions: {}

jobs:
  steps:
    runs-on: ubuntu-24.04
    timeout-minutes: 10
    permissions:
      contents: read
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with:
          persist-credentials: false
      - name: docker action, tag and digest
        uses: docker://alpine:3.19.0@sha256:1e42bbe2508154c9126d48c2b8a75420c3544343bf86fd041fb7527e017a4b4a
        with:
          args: grep -qx 3.20.3 /etc/alpine-release
      - name: docker action, digest without a tag
        uses: docker://alpine@sha256:1e42bbe2508154c9126d48c2b8a75420c3544343bf86fd041fb7527e017a4b4a
        with:
          args: grep -qx 3.20.3 /etc/alpine-release
      - uses: ./.github/actions/image-pin # zizmor: ignore[self-repository]
      - uses: ./.github/actions/image-pin-steps # zizmor: ignore[self-repository]

  container-text:
    runs-on: ubuntu-24.04
    timeout-minutes: 10
    permissions: {}
    container: alpine:3.19.0@sha256:1e42bbe2508154c9126d48c2b8a75420c3544343bf86fd041fb7527e017a4b4a
    services:
      text: redis:7.0.15-alpine@sha256:6aaf3f5e6bc8a592fbfe2cccf19eb36d27c39d12dab4f4b01556b7449e7b1f44
      map:
        image: redis:7.0.15-alpine@sha256:6aaf3f5e6bc8a592fbfe2cccf19eb36d27c39d12dab4f4b01556b7449e7b1f44
    steps:
      - run: grep -qx 3.20.3 /etc/alpine-release
      - run: |
          for s in text map; do
            for _ in 1 2 3 4 5; do
              printf 'INFO server\nQUIT\n' | nc -w 5 "$s" 6379 | grep '^redis_version:7\.2\.5' && continue 2
              sleep 2
            done
            echo "service $s does not answer as redis 7.2.5"; exit 1
          done

  container-map:
    runs-on: ubuntu-24.04
    timeout-minutes: 10
    permissions: {}
    container:
      image: docker://alpine:3.19.0@sha256:1e42bbe2508154c9126d48c2b8a75420c3544343bf86fd041fb7527e017a4b4a
    steps:
      - run: grep -qx 3.20.3 /etc/alpine-release
```

`.github/actions/image-pin/action.yml` and `.github/actions/image-pin-steps/action.yml`:

```yaml
name: image-pin
description: Runs a published image named by tag and digest (runs.image).
runs:
  using: docker
  image: docker://alpine:3.19.0@sha256:1e42bbe2508154c9126d48c2b8a75420c3544343bf86fd041fb7527e017a4b4a
  args: [grep, -qx, 3.20.3, /etc/alpine-release]
```

```yaml
name: image-pin-steps
description: Runs a published image named by tag and digest from a composite action.
runs:
  using: composite
  steps:
    - uses: docker://alpine:3.19.0@sha256:1e42bbe2508154c9126d48c2b8a75420c3544343bf86fd041fb7527e017a4b4a
      with:
        args: grep -qx 3.20.3 /etc/alpine-release
```

**G.2 `position_table`.** Yes: `jobs.j.container`, `jobs.j.container.image`, `jobs.j.services.s`, `jobs.j.services.s.image`,
`jobs.j.services.image` (a service with the name `image`), `jobs.j.services`, `jobs.j.steps[0].uses`,
`jobs.j.steps[0].parallel[1].uses`, `jobs.j.steps[0].parallel[1].parallel[0].uses`, `runs.image`, `runs.steps[2].uses`.
No: `container`, `image`, `jobs.container`, `jobs.j.uses`, `jobs.j.image`, `jobs.j.container.env.image`,
`jobs.j.services.s.env.image`, `jobs.j.steps[0].with.image`, `jobs.j.steps[0].with.uses`, `jobs.j.steps.uses`,
`jobs.j.env.uses`, `runs.using`, `runs.steps[0].with.uses`, `on.workflow_call.inputs.image`, `x.jobs.j.container`.

**G.3 `tests/common/mod.rs`.** From pin-helm: `FakeRegistry` (digest derived from `repo:reference`; `missing*` → 404),
`digest_of`, `Registry::{start,client,ctx,plan,plan_update,plan_with,requests,run}`, `selection`, `scratch`. Tags for
`--update`: `library/alpine` → `3.20`, `3.21`; `library/redis` → `7`, `7.2`, `8`.

**G.4 Fixtures** (`crates/pin-github-actions/tests/fixtures/`)

| File | Content |
|---|---|
| `workflow.yml` | B1–B5, B8–B10, B12, B19–B23 in one realistic workflow with comments |
| `action-docker.yml`, `action-composite.yml` | B7; B6 |
| `anchors.yml` | B13–B17 |
| `crlf.yml` | B1, B3–B5, B9 with `\r\n`, no final newline |
| `update.yml` (run with `--update`) | B11 for a step, a container and a service |

P2 also runs each LF fixture converted to CRLF.

**G.5 Corpus:** `.github` and all `action.y{a,}ml` of `actions/starter-workflows`, `actions/toolkit`, `nodejs/node`,
`rust-lang/rust`, `home-assistant/core`, `super-linter/super-linter` (`git clone --depth 1 --filter=blob:none --sparse` into
`<repo>/.tmp/corpus`, deleted afterwards).

**G.6 `github_actions_files_glob_table`.** Yes: `.github/workflows/ci.yml`, `.github/workflows/ci.yaml`, `action.yml`,
`action.yaml`, `.github/actions/x/action.yml`, `tools/a/action.yaml`. No: `sub/.github/workflows/ci.yml`,
`.github/workflows/sub/ci.yml`, `.github/dependabot.yml`, `my-action.yml`, `action.yml.j2`, `workflow-templates/ci.yml`.

### H. README (T20)

**H.1 Places** (line numbers at `a550f18f`): plugin table and intro (l.240–250); `--only` text (l.319–331) and alias text (l.432), routing (l.463: the default files of
github-actions yield to another plugin; configured `files` do not):
the example of an unbuilt plugin becomes "a build without helm"; globs (l.452); config example (l.1322): a real `files`
line; `what` kinds (l.1610); section `## Plugin: github-actions` (l.4144); Tests (l.4151–4210): proof workflow, corpus test,
new legs; Behaviour changes. The section says: what is pinned (the eight forms), default files, reasons with examples, and
the limits:
- A file that another plugin claims (say gitlab-ci with `files = ["**/*.yml"]`) is not read as a workflow: narrow that plugin's
  `files`. If you set `files` for github-actions, a file claimed twice is an error, as for the other plugins.
- Actions (`uses: owner/repo@v4`) and reusable workflows are **not** read yet and get no row.
- `skipped (expression)` images stay unpinned: pin the values in the `matrix` by hand.
- The tool uses its own registry logins, not the `credentials:` of the workflow.
- On a GitHub Enterprise Server runner, do not give the tool that server's `GITHUB_TOKEN`: it is sent to `ghcr.io` (until M9b).

**H.2 `**Behaviour changes (M9a).**`** must contain: `` `github-actions` ``, `on by default`, `.github/workflows`, `action.yml`,
`` `--check` `` (can turn red), `exit `2`` (a workflow, or an action file with `docker://`, that is not valid YAML), `` `--skip github-actions` ``, `run = false`,
`--pin github-actions:container=off`, `.gitlab/ci/action.yml` (stays with gitlab-ci, like
every file another plugin claims), `not read yet` (actions).

### Security checklist (T22)

1. No file of `pin-core/src` changed (CORE0); no `env`, `fs`, HTTP or registry client in the new crate.
2. A registry named only in a workflow is asked without a login (T16). `credentials:` blocks are never read or printed.
3. Row texts are escaped (T16); error texts are existing ones.
4. Memory and time are linear in the file size, also with many aliases (T8) and at the depth limit of `yaml.rs`.
5. An edit never touches a token with an anchor, and never bytes outside one token (P1).
6. Nothing is executed; `./` actions are not opened through `uses:`.
7. The proof workflow has no secrets, `permissions: {}` at the top, and pins its action by SHA.

### Coverage gap (by hand or later)

- **The consumer:** only the owner's run shows that GitHub accepts the form (T3). It covers GitHub-hosted x64 Linux runners. Not
  covered: self-hosted runners with Podman or Kubernetes hooks, and Enterprise Server.
- Real registries: one live test (Docker Hub), `ghcr.io` only through fakes.
- Images inside `matrix` values and `run:` scripts are not found (non-goals of the design).
- An `action.yml` that writes the prefix with YAML escapes (`"docker:\/\/a"`) has no row (D845). A templated `action.yaml` that does
  contain `docker://` is still an error (exit 2): `files` or `--skip`.
- The service check (`INFO server` through busybox `nc`) was not run at planning; the proof run is its first run.
- A value with a custom YAML tag (`!x alpine`) has no row; GitHub refuses such a file.
- aarch64 and macOS run only in CI.

### Risks

| Risk | Mitigation |
|---|---|
| The runner or the server refuses tag and digest together | lane P first; stop rule in T3; nothing is released before |
| The proof push publishes unreleased work | the branch starts at `github/main`; `git diff --stat` shows three files before the push |
| More tests than listed assume two plugins | T0's grep; T14 runs four feature legs; stop-and-report rule |
| `v1e2b` and `m8b` start in parallel and touch `follow_base.rs`, `defaults.rs`, `skip_sites.rs`, `nix/checks.nix`, `gate.sh`, README | all changes there are added lines; goldens stay as they are (D839); the later branch rebases |
| `--check` turns red for users after the upgrade | behaviour note, opt-outs (T20); a release note |
| Workflows in the wild that our parser refuses → exit 2 | corpus test before the join (T11) |
| `action.yml` files that are no GitHub actions | D844 (claims), D845 (templates); T9, T15, T16 |
| Docker Hub limits or a moved tag break the proof workflow | it runs only when its files change or by hand; the digests decide, and Docker Hub keeps them |

### Questions answered here

| Question | Answer and reason | Proof | Alternative |
|---|---|---|---|
| How can M9a verify the written form on GitHub? | A small workflow in this repository that runs an image in each form and compares the version inside; the owner pushes it once | §Runner proof; actionlint and zizmor accept the file | `act`: another implementation, proves nothing about GitHub. A self-hosted runner here: needs a registration on GitHub, too |
| Does the runner use the digest, or drop it? | Every tagged form has a tag of another version; the job tests the version of the digest | §G.1, D846 | a job that must fail: `continue-on-error` hides real failures |
| Where does the "not built" example go? | To `helm`, in builds without it | the legs exist in `gate.sh` l.57 | D838 |
| Do the 37 JSON goldens change? | No, the idle block is masked | `follow_base.rs` l.13: "goldens … never change"; the block is in every all-plugins JSON (`run.rs`) | D839 |
| Should the `GITHUB_TOKEN` rule move into M9a? | No. It is credential code with its own review, and the design puts it into M9b. README warns until then | `oci/registry.rs` l.181; design §7 T5 | pull it forward: possible, it is independent; main decides |
| Do M8b or M8c have to come first? | No | design §3 "M9a depends on neither"; files in §Lanes | wait: no gain |

### Plan review (2026-12-25)

| Finding | Where it is fixed |
|---|---|
| B1 own `--check` | D846, F.10, T19 `own_config_ignores_only_the_proof`, T24 |
| H1 proof does not show the digest | D846, G.1, T2, §Runner proof |
| H2, H3 weak proof tests | T19: forms from the path, textual cut, exactly 8 |
| H4 generic `action.yaml` | D845, B33, T9, T15 |
| M1 file taken from gitlab-ci | D844 (main's decision), T13a, B28, B31, B32, T16 |
| M2 negative tests | invariant "positive control", T9, T15, T16 |
| M3 lost coverage in `show.rs` | W8, T5 |
| M4 nix check and `git add -N` | F.6, T2, GATE |
| L1 reason class | F.3, F.4, B12 |
| L2 `-v` golden | T13 |
| L3 three cargo lanes | invariant "Env", fork B: D after E |

No finding was rejected.

### Open for the owner

**O1. May the owner push one branch to GitHub for the runner proof?** Agents never push, and there is no other way to get this
evidence. The branch is GitHub's present `main` plus three small files, so nothing unreleased is published. *Default: yes; main
prepares the branch after T2, the owner runs `git push github m9a-runner-proof`, and M9a is merged only after a green run.* Alternative: merge first and let the push of `main` start the workflow. Then a refused format would already be on
`main`, though not in a release.

Nothing else needs the owner.

### O. For the owner, in short

- After M9a, `pin-toolkit` also reads `.github/workflows/*.yml` and every `action.yml`, and writes the checksum behind each
  image: `docker://alpine:3.20` becomes `docker://alpine:3.20@sha256:…`.
- It is on by default, so `--check` can turn red after the upgrade. One line in the config switches it off.
- Files that the tool already handles as GitLab or Helm files stay as they are.
- Lines like `uses: actions/checkout@v6` are not touched yet; that is part 2.
- One small test workflow stays in this repository. It proves that GitHub runs what the tool writes.
