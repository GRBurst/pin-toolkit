# Plan: g1-include-components
<!-- task-router plan v1. Edit only checkboxes; change the plan with amend_plan. -->
Request: Implement milestone G1 of docs/superpowers/specs/2026-11-09-pin-toolkit-design.md (§4 rows C3/C3b, §10 G1 row, D26, R6, §14.1 DF1 note): discover and pin GitLab's documented component include form `include: - component: <host>/<path>@<ver>` (C3b), **literal hosts only**. Owner-approved scope (`.superpowers/sdd/2026-11-12-variables/open-questions.md` Q6, main checkout): the `$CI_SERVER_FQDN`/`$CI_SERVER_HOST` alias is NOT part of G1 (it moves to variable resolution V1); such entries are reported `skipped (templated host)`, never silently ignored. C3b is the existing `component` kind: same `PinTarget::Component`, same `policy::resolve_component` (pin, `--update`, release age, catalog-managed, host gate, D37/D45 credentials through `Ctx::gitlab_resolve`), same trailing `  # <version>` comment. READ the "Design notes" section at the end of this file FIRST (motivation, decisions, snippets, scenario map, planted violations). Base: branch g1 at fda6286 (worktree /home/pallon/projects/pin-ci-images.worktrees/g1). One milestone, strictly sequential tasks.
Invariants:
  - Cargo env for every check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH`. The last code task and the last task run `bash scripts/gate.sh`. One commit per task: `git -c commit.gpgsign=false commit`
  - RED first: before any production code, each task's new tests are seen failing on an assertion (G1 adds no new public symbol, so no API-shape task; the one new private fn in T2 starts as a stub returning `false`). A test marked "guard (green at RED)" pins behaviour that already holds once its dependency is merged: its planted violation is its red. Note "red seen: <test>: <failure>" in the commit body
  - Every new check gets the planted violation listed in its task, seen red once, then reverted. Note "planted: <what> -> red seen" in the commit body
  - Existing tests stay unchanged except: discover.rs `yaml_include_forms` (its case `("include:\n  - component: gitlab.com/g/p/c@1.0\n", vec![])` is removed and the array length goes 12 -> 11; reason: G1 makes it a target, spec §14.1 DF1 note) and discover.rs `image_paths_include_inputs` (expected kinds become `["component", "component", "image"]`; reason: the include item's `component` is now a C3b target). No existing fixture file changes (the parity record hashes them)
  - Existing insta snapshots stay byte-identical (INSTA_UPDATE=no; no existing fixture has an include component, Q6 evidence). Only the snapshots of the two new fixtures are added, each reviewed against the status table in Design notes §D. Check: `test -z "$(git diff --name-only --diff-filter=MD fda6286 -- '*.snap')"`
  - pin-core is untouched (`git diff --quiet fda6286 -- crates/pin-core`): G1 is plugin-local. No new crates, dependencies or Cargo.lock changes. JSON report schema v1, the kind ids, the exit-code table and every existing error/skip text stay unchanged (`templated host` is the one new reason text)
  - Credentials: an include component resolves only through `policy::resolve_component` -> `Ctx::gitlab_resolve(Some(host), …)`, after the host gate. A `$`-host (`$CI_SERVER_FQDN`, `$CI_SERVER_HOST`, `${…}`) never builds a client, never sends a request and is never mapped to any host
  - Byte-exact edits: per include component only the value token (quotes kept) is replaced and at most one `  # <version>` is inserted at its line end (coalesced per line); `inputs:` and every other sibling stay byte-identical
  - Tests write only under target/ or the existing scratch helpers (`repo()`, `scratch_copy`), never into tracked paths. ci/smoke/pins.yml stays unpinned in git
  - README changes only in T9, the spec only in T10 (last). Existing README anchors stay (scripts/check-readme-anchors.sh). Diff target <= 400 changed lines excluding generated snapshots

## G1: gitlab-ci C3b: `include:` items `component: <literal-host>/<path>@<ver>` pinned as kind `component`; `$`-hosts `skipped (templated host)`; DF1 smoke, README, spec (~360 lines excl. snapshots, ~30 production). (branch: milestone; depends: —)
Acceptance: a `component` scalar that is a direct key of a root `include:` mapping (`include: {…}`, `include:\n  component:`) or of a root `include:` sequence item (block or flow) is a `PinTarget::Component` of kind `component`, in every YAML document of a claimed file; `inputs:` descendants, string items, `local/remote/template/project` items and non-root (`job.include`, `job.trigger.include`) entries are not; each include component's Finding (status, reason, new, comment) equals the root `component:` Finding for the same value in pin, `--update`, `--update --min-age-days 14` and `--check`; a `$`-host component (either form) is `skipped (templated host)` with no client built; `--kind gitlab-ci:component=off` and `ignore` drop it like a root component; D37 (job token only to CI_SERVER_HOST) and D45 hold for it; existing tests/snapshots unchanged except the two named tests; two new fixtures with reviewed snapshots satisfy every fixture property; ci/smoke pins 5 (incl. an include component); README and spec as built; gate.sh green
- [x] G1.T1: RED: discover.rs unit tests (exact names, inputs and expectations in Design notes §E.1): `include_component_block_list_item`, `include_component_single_block_map`, `include_component_single_flow_map`, `include_component_flow_sequence`, `include_component_inputs_untouched`, `include_string_items_not_components`, `include_component_root_only`, `include_component_templated_host_kept`, `include_component_block_scalar_unsupported`, `include_component_comment_ok_false_inside_multiline_sibling`, `include_component_multidoc`, `include_and_root_components_sorted`. Change the two named existing tests (Invariants; reason: spec §14.1). GREEN: in `discover_with`'s include-mapping branch add the match arm `"component" => out.push(yaml_target(text, s, COMPONENT, comment_ok(s.line)))` (Design notes §F.1). CLEAN: module doc, `discover`/`discover_with` docs and the `PinTarget::Component` doc name both forms (C3, C3b); `KINDS[2].help` becomes `"component: references, top-level and include: items (C3, C3b)"`; the discovery_parity.rs header sentence "G1 adds `include: - component:` targets to `ADDED` or retires this test" becomes "G1 added no exception: no recorded fixture has an include component". Planted: (a) claim `component` at any depth below a root include (`s.path.first() == Some(&PathSeg::Key("include".into()))` instead of `is_include_mapping(m)`) -> include_component_inputs_untouched red; (b) pass `true` instead of `comment_ok(s.line)` -> include_component_comment_ok_false_inside_multiline_sibling red; (c) build `PinTarget::Component` directly instead of via `yaml_target` -> include_component_block_scalar_unsupported red.
  files: crates/pin-gitlab-ci/src/discover.rs, crates/pin-gitlab-ci/src/lib.rs, crates/pin-gitlab-ci/tests/discovery_parity.rs · forbidden: a new PinTarget variant or kind id; changing `parse_component_ref`, `is_include_mapping` or the image/include rules; editing any fixture or the parity record · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-gitlab-ci --lib && cargo test -p pin-gitlab-ci --test discovery_parity --test plugin && INSTA_UPDATE=no cargo test -p pin-gitlab-ci --test fixture_snapshots` · depends: —
- [x] G1.T2: RED: policy.rs unit `templated_host_table` (Design notes §E.2) and tests/plugin.rs `include_component_templated_host_skipped` (`include:\n  - component: $CI_SERVER_FQDN/g/p/c@1.0.0\n` and the `$CI_SERVER_HOST` and `${CI_SERVER_FQDN}` spellings: scan + resolve -> status Skipped, reason `templated host`, kind `component`, edits empty, `ctx.resolvers_built()` empty) and `root_component_templated_host_skipped` (same for `component: $CI_SERVER_FQDN/g/p/c@1.0.0\n`; reason: C3b is "same as C3", one rule for both forms). Guard (green at RED): `component_unparseable_reason_unchanged` (`gitlab.com/g/p/c` with no `@`, and `gitlab.com/$G/c` with no `@`, in both forms -> `unparseable reference`). Stubs first: `fn templated_host(value: &str) -> bool { false }` wired into `resolve_component`'s `parts == None` arm. GREEN: the body of Design notes §F.2. Planted: `templated_host` = `value.contains('$')` -> templated_host_table red (row `gitlab.com/$G/c`) and component_unparseable_reason_unchanged red.
  files: crates/pin-gitlab-ci/src/policy.rs, crates/pin-gitlab-ci/tests/plugin.rs · forbidden: resolving or mapping `$CI_SERVER_*` to any host (V1); changing `parse_component_ref`; changing any other reason text · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-gitlab-ci --lib policy:: && cargo test -p pin-gitlab-ci --test plugin` · depends: G1.T1
- [x] G1.T3: tests/plugin.rs, all guard (green at RED) after T1/T2: `include_component_resolves_like_root_component` (property over the value table V of Design notes §E.3: for each v, the Finding of `include:\n  - component: {v}\n    inputs:\n      stage: build\n` and of `component: {v}\n` against the same fresh Ctx (gitlab.com -> fakes) have equal (kind, status, reason, new) and equal comment insertion text, and every include edit lies inside the component line; the include file's `inputs:` bytes are unchanged after `pin_core::edit::apply`); `include_component_pin_has_replacement_and_comment` (block item `gitlab.com/g/p/c@1.0.0`: edits == [replace(token span, `gitlab.com/g/p/c@{fake_hex("g%2Fp@1.0.0", 40)}`), insert(line end, `  # 1.0.0`)], derived like include_pin_has_replacement_and_comment); `include_component_kind_off` (`component` off: no Component target, the IncludeRef of a sibling `project`/`ref` item stays); `include_component_ignore_key` (`ignore_key` == the value with quotes stripped); `include_component_other_host_builds_no_client` (`other.example/g/p/c@1.0.0` -> `host not enabled: other.example`, `resolvers_built()` empty). Planted: (a) build the include-item target with kind INCLUDE (`yaml_target(text, s, INCLUDE, …)`) -> include_component_resolves_like_root_component and include_component_kind_off red; (b) `ignore_key` returns `None` for `PinTarget::Component` -> include_component_ignore_key red.
  files: crates/pin-gitlab-ci/tests/plugin.rs · forbidden: production changes (a red here that is not a planted one is a T1/T2 bug: stop and report) · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-gitlab-ci --test plugin` · depends: G1.T2
- [x] G1.T4: New fixtures crates/pin-gitlab-ci/tests/fixtures/ci-include-components.yml and ci-include-components-flow.yml (exact texts: Design notes §D). RED: with INSTA_UPDATE=no, pin-gitlab-ci `fixture_snapshots` and pin-toolkit `toolkit_snapshots_over_fixtures` fail on the missing snapshots. GREEN: `INSTA_UPDATE=always` once for both tests, then review the 6 new .snap files (2 file, 2 human, 2 json) row by row against the status table in Design notes §D; every existing snapshot unchanged. Then the fixture properties run over the new fixtures unchanged (`byte_exact_over_all_fixtures`, `idempotent_over_all_fixtures`, `one_comment_per_line_over_all_fixtures`, `crlf_preserved_over_all_fixtures`, `pinned_ref_comments_present_over_all_fixtures`, `edits_touch_only_reference_spans_over_all_fixtures`); `discovery_parity` is unaffected (new fixtures are not in the record). Planted: (a) drop T1's `"component"` arm -> both snapshot tests red on the new snapshots; (b) in `policy::pinned` push the comment splice twice -> one_comment_per_line_over_all_fixtures red (the new fixtures' lines included). Revert both.
  files: crates/pin-gitlab-ci/tests/fixtures/ci-include-components.yml (new), crates/pin-gitlab-ci/tests/fixtures/ci-include-components-flow.yml (new), crates/pin-gitlab-ci/tests/snapshots/fixture_snapshots__ci-include-components*__pin__file.snap (new, 2), crates/pin-toolkit/tests/snapshots/fixture_snapshots__ci-include-components*__pin__{human,json}.snap (new, 4) · forbidden: editing existing fixtures, existing snapshots or the parity record; images outside docker.io/ghcr.io in fixtures (pin_once panics) · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && INSTA_UPDATE=no cargo test -p pin-gitlab-ci --test fixture_snapshots --test fixture_properties --test discovery_parity && INSTA_UPDATE=no cargo test -p pin-toolkit --test fixture_snapshots && test -z "$(git diff --name-only --diff-filter=MD fda6286 -- '*.snap')" && test -z "$(find crates -name '*.snap.new' -not -path '*/target/*')"` · depends: G1.T3
- [x] G1.T5: New crates/pin-toolkit/tests/include_components.rs (`#![cfg(feature = "gitlab-ci")]`, `#[path = "../../pin-gitlab-ci/tests/common/mod.rs"] mod common; mod support;` as in tests/run.rs, `tune` = `support::fakes`). Guard (green at RED): `include_component_semantics_match_root_component` (Design notes §E.4: per mode M ∈ {[], [--update], [--update, --min-age-days, 14], [--check]} a fresh repo with `r{i}.gitlab-ci.yml` = `component: {v_i}\n` per v_i ∈ V and one `i.gitlab-ci.yml` holding every v_i as a block include item with an `inputs:` sibling; `--json` rows keyed by `reference`: the root rows and the include rows are equal maps of (kind, status, reason, new), every include row has kind `component` and plugin `gitlab-ci`; the exit code equals the P-exit of Design notes §E.4); `include_component_check_then_pin_then_check` (`include:\n  - component: gitlab.com/g/p/c@1.0.0\n`: `--check` exits 1 with the row `pinned` and the file byte-identical; a plain run exits 0 and writes `  - component: gitlab.com/g/p/c@{fake_hex("g%2Fp@1.0.0",40)}  # 1.0.0`; a second `--check` exits 0 with the row `ok`). Planted: (a) pass `false` instead of `comment_ok(s.line)` in T1's arm (include rows become `skipped (no safe place for comment)`) -> include_component_semantics_match_root_component red; (b) T1's `"component"` arm removed -> include_component_check_then_pin_then_check red.
  files: crates/pin-toolkit/tests/include_components.rs (new) · forbidden: production changes; network access (only the fakes: gitlab.com -> the fake GitLab) · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-toolkit --test include_components` · depends: G1.T4
- [x] G1.T6: tests/include_components.rs, guard (green at RED): `include_component_in_claimed_local_file` (repo: `.gitlab-ci.yml` = `include:\n  - local: .gitlab/ci/build.yml\n  - local: ci/other.yml\n`; `.gitlab/ci/build.yml` and `ci/other.yml` each `include:\n  - component: gitlab.com/g/p/c@1.0.0\n`; one run: `.gitlab/ci/build.yml` (claimed by the default glob `.gitlab/ci/**/*.yml`) is pinned, `ci/other.yml` (claimed by no glob) is byte-identical and named in no row; stdout ends `pinned: 1, ok: 0, updated: 0, skipped: 0, unresolved: 0`) and `include_component_files_glob_decides` (same repo plus `.pin-toolkit.toml` `version = 1\n[plugins.gitlab-ci]\nfiles = ["ci/*.yml"]\n`: now only `ci/other.yml` is pinned; the `local:` include is never followed). Planted: add `.pin-toolkit.toml` with `files = [".gitlab-ci.yml", ".gitlab/ci/**/*.yml", "ci/*.yml"]` to include_component_in_claimed_local_file's repo -> red (pinned: 2, ci/other.yml changed). Revert.
  files: crates/pin-toolkit/tests/include_components.rs · forbidden: following `local:` includes (discovery stays per file; the walk and `files` decide) · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-toolkit --test include_components` · depends: G1.T5
- [x] G1.T7: tests/credentials.rs. Add helpers `pin_ci(name, ci_text, extra, args, vars, a, b)` and `failing_ci(name, ci_text, host, args)`: copies of `pin` / `failing_component` that take the CI file text (planner's call: ~30 duplicated test lines instead of a refactor of helpers 10 existing tests use; the existing helpers stay byte-identical). Guard (green at RED): `include_component_job_token_only_to_ci_server_host` (as `ci_job_token_never_sent_to_another_host`, CI text `include:\n  - project: g/p\n    ref: main\n  - component: {A}/g/q/c@main\n`: `require(&a, "JOB-TOKEN", "jt")`, `forbid(&b, "JOB-TOKEN")`, vars CI_JOB_TOKEN/CI_SERVER_HOST=A, `--gitlab-host B`), `include_component_untrusted_host_names_the_global_config` (as `untrusted_host_failure_names_the_global_config`, include form on B: stdout contains the exact D45 text). Planted: in policy::resolve_component call `ctx.gitlab_resolve(None, …)` (primary instead of `parts.host`) -> include_component_job_token_only_to_ci_server_host red. Then run the gate.
  files: crates/pin-toolkit/tests/credentials.rs · forbidden: production changes; changing any existing test or helper · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-toolkit --test credentials && git diff --quiet fda6286 -- crates/pin-core && bash scripts/gate.sh` · depends: G1.T6
- [x] G1.T8: DF1 smoke (spec §14.1 note). ci/smoke/pins.yml: header line 4 becomes `# Both component forms are pinned since G1 (spec C3, C3b).`; prepend to `include:` the item `  - component: gitlab.com/components/secret-detection/secret-detection@2.4.0` with `    inputs:` / `      stage: test`. ci/smoke/smoke.sh: `pinned: 4, ok: 0` -> `pinned: 5, ok: 0` (and its fail text "expected 5 pinned"), `ok: 4` -> `ok: 5` (and "with 5 ok"), add `has '  - component: gitlab\.com/components/secret-detection/secret-detection@[0-9a-f]{40}  # 2\.4\.0'` and `has '      stage: test'` (inputs untouched). Planted: run the network check below with T1's arm removed (pre-G1 binary) -> `smoke: FAIL: first run: expected 5 pinned`. If no network: note "network smoke not run" in the commit body (coverage gap, owner runs it on gitlab.com).
  files: ci/smoke/pins.yml, ci/smoke/smoke.sh · forbidden: pinning ci/smoke/pins.yml in place; bash-isms (busybox sh); new CI/CD variables · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && shellcheck -s sh ci/smoke/smoke.sh && grep -q 'pinned: 5, ok: 0' ci/smoke/smoke.sh && grep -q 'ok: 5,' ci/smoke/smoke.sh && grep -q '^  - component: gitlab.com/components/' ci/smoke/pins.yml && ! grep -qE 'sha256:|@[0-9a-f]{40}' ci/smoke/pins.yml && cargo build -p pin-toolkit && { PATH=$PWD/target/debug:$PATH sh ci/smoke/smoke.sh .tmp/smoke-g1 || echo 'G1.T8: network smoke failed or offline (coverage gap; owner runs it on gitlab.com)'; }` · depends: G1.T7
- [x] G1.T9: README.md `### Components & includes`: the "component references" bullet covers both forms (root `component:` line and `include:` items: block list, single mapping, flow), with the block example of Design notes §G and the note that `inputs:` stays untouched; `#### What gets skipped`: new bullet **templated host** (`include: - component: $CI_SERVER_FQDN/…` or `$CI_SERVER_HOST`, GitLab's form for the instance's own components: `skipped (templated host)`; not resolved yet); the "Never targets" paragraph adds: string include items, a `component:` below `inputs:`, job-level and `trigger:` includes; `#### GitLab hosts and auth` sentence on component hosts applies to both forms; the Report kinds line (README:379) and a one-line behaviour note "since G1 files with `include: - component:` get new `component` rows; `--kind gitlab-ci:component=off` turns them off (R6)". `### Pinning image inputs`: the "Built-in locations keep their kind" bullet adds that an include item's `component` is pinned as `component`. Planted: `bash scripts/check-readme-anchors.sh` red on a temporarily renamed `#### What gets skipped` heading; revert.
  files: README.md · forbidden: renaming existing headings; spec edits; promising `$CI_SERVER_FQDN` support in a version · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && bash scripts/check-readme-anchors.sh && grep -qF 'skipped (templated host)' README.md && grep -qF -- '- component: gitlab.com/' README.md && grep -qF 'component=off' README.md` · depends: G1.T8
- [x] G1.T10: Spec docs/superpowers/specs/2026-11-09-pin-toolkit-design.md as built: C3 row "Impossible / skipped" adds "`$`-host → `skipped (templated host)` (G1, D73)"; C3b row: Output "same as C3, literal hosts only; a `$CI_SERVER_FQDN`/`$CI_SERVER_HOST` host → `skipped (templated host)`; the alias moves to variable resolution V1 (D73)", Milestone "done (G1)" — the old sentence "`$CI_SERVER_FQDN`/`$CI_SERVER_HOST` host maps to the configured GitLab host, and the variable text is kept" is removed; §10 G1 row: "done: gitlab-ci C3b `include: - component:`, literal hosts (alias → V1, D73)"; the D34 order line marks G1 ✓; D26 gains "As built (G1): literal hosts only (D73)"; new row D73 (Design notes §H, exact text); §8.4 DF1 as-built: the smoke now also pins an include component (pinned 5), and "What it does not prove: … `include: - component:` (G1)" drops that item; §14.1 DF1 note (line ~1180) struck through with "Done in G1: …"; R6 unchanged. Then run the gate.
  files: docs/superpowers/specs/2026-11-09-pin-toolkit-design.md · forbidden: renumbering decisions; editing unrelated sections; the variable-resolution design (another branch) · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && S=docs/superpowers/specs/2026-11-09-pin-toolkit-design.md && grep -q '^| D73 ' $S && ! grep -qF 'host maps to the configured GitLab host' $S && grep -qF 'templated host' $S && grep -q '^| G1 | done' $S && git diff --quiet fda6286 -- crates/pin-core && test -z "$(git diff --name-only --diff-filter=MD fda6286 -- '*.snap')" && bash scripts/gate.sh` · depends: G1.T9

## Design notes (not router tasks; read first)

### A. Motivation

Spec §4 C3b: GitLab's documented component form is an `include:` item `- component: <host>/<path>@<ver>`; pin-toolkit today pins only the legacy root `component:` key (`discover.rs::is_component_path`), and `discover.rs` asserts that the include form yields no targets. Every owner pipeline uses the include form (open-questions Q6, Ex1–Ex7, Ex11), and DF1 had to smoke a root `component:` fixture instead of a pipeline (§14.1). G1 makes the include form a `component` target with C3's semantics (R6: C3b counts as the `component` kind). Owner scope (Q6): literal hosts only; `$CI_SERVER_FQDN`/`$CI_SERVER_HOST` are reported, not resolved, until V1.

### B. Approach (shape of the diff)

- `discover.rs`: one match arm in the existing include-mapping branch. That branch already receives every scalar whose path is `[include, Key(k)]` or `[include, Index(n), Key(k)]` at the document root, in block and flow style, for a single mapping or a sequence item. Adding `"component"` there yields a `PinTarget::Component` via `yaml_target` (so block/multi-line scalars become `Unsupported{kind: "component"}`) with `comment_ok(s.line)`. `inputs:` descendants have longer paths and never reach the arm; string items are not mapping keys; `job.include` is not root. Nothing else in discovery changes; `image-paths` still never claims include keys.
- `policy.rs`: `resolve_component`'s `parts == None` arm reports `templated host` when the host segment holds `$`, else `unparseable reference` (unchanged).
- `lib.rs`: the `component` KindSpec help text.
- Tests: discover units, plugin-level equivalence/guards, two fixtures (snapshots + all fixture properties for free), toolkit e2e (`--check`, JSON, modes, walk scope), credentials guards. Then smoke, README, spec.

### C. Decisions

| # | Choice | Rationale | Rejected alternative, why |
|---|---|---|---|
| 1 | Reuse `PinTarget::Component` and kind `component` | R6/D26: C3b is the `component` kind with C3's rules; zero new resolve code, JSON/kinds/config unchanged | new variant/kind `include-component`: new kind id, config key and README row for identical behaviour |
| 2 | Arm inside the include-mapping branch | the branch already encodes "root include mapping or item" for block/flow/single/list (C4 tests); one rule for both | a separate `is_include_component_path`: duplicates `is_include_mapping` and could drift |
| 3 | `$`-host → `skipped (templated host)`, both forms (planner's call) | owner: reported, not silent; "unparseable reference" misleads for GitLab's documented form; mirrors `templated reference` of includes; one rule for C3 and C3b | keep `unparseable reference` (zero code, but wrong message); map to primary host (forbidden: V1, D73) |
| 4 | Detection in policy, not discovery (planner's call) | `parts == None` already marks it; discovery stays structural; `Unsupported` means "cannot be spliced" | `Unsupported{reason: "templated host"}`: overloads the splice meaning |
| 5 | Only root `include:` (planner's call) | matches C4 and spec C3b ("`include:` items"); `trigger: include:` is a child-pipeline include, not a component of this pipeline | job-level/`trigger:` includes: unspecified in the spec, own milestone if wanted (open question 2) |
| 6 | A mapping with both `component` and `project`/`ref` yields both targets (planner's call) | GitLab rejects such an item; reporting both is loud, not silent; no special case | dedupe/priority rule: code for an invalid input |
| 7 | No `local:` follow (planner's call) | "only files the walk claims": discovery is per file; `files` globs decide (T6) | follow `local:` includes: new walk semantics, out of scope |
| 8 | Two new fixtures, existing ones untouched | parity record hashes existing fixtures; snapshots of existing fixtures must stay byte-identical | adding items to ci-components.yml: breaks parity hash and changes reviewed snapshots |
| 9 | Smoke: add an include item, keep the root `component:` | proves both forms on gitlab.com with the job token; pinned 4 → 5 | replace the root item: loses the C3 end-to-end check |

### Gate (repository invariants of docs/plans/df1-fixes-1.md, applied to G1)

| Principle | Result |
|---|---|
| RED first / API-shape only for new symbols | PASS: no new public symbol; T2's private fn is stubbed `false` |
| Planted violation per new check | PASS: listed per task; T3/T5/T6/T7 are guards with plants |
| Existing tests unchanged except named | PASS: two discover.rs tests, reasons stated; credentials.rs gets new helpers, old ones untouched |
| Insta snapshots unchanged | PASS: only new snapshot files; check in T4/T10 |
| stdout/JSON v1/exit codes unchanged | PASS: new rows only for new targets (R6, intended); one new reason text |
| pin-core never reads the process env | N/A: pin-core untouched |
| No new crates/deps | PASS |
| Credentials stay on their origin (D37/D45/D71) | PASS: same `Ctx::gitlab_resolve(Some(host))` path, host gate first; T7 guards |
| No secret in output | PASS: no new output besides `templated host` |
| No real sleeps | PASS: fakes only; no retries triggered |
| No std Mutex across await | N/A: no async production code |
| Tests write under target/ or scratch helpers | PASS |
| Spec edited only at the end; README in its task; anchors kept | PASS: T9, T10 |
| Diff ≤ 400 lines; > 50 production lines split | PASS: ~30 production lines |

No VIOLATION, no complexity-tracking rows.

### Files to read first (implementer; not read by the planner beyond what the tasks cite)

crates/pin-gitlab-ci/src/discover.rs (whole; esp. `discover_with`, `yaml_target`, `is_include_mapping`, tests `yaml_include_forms`, `comment_ok_is_false_inside_a_multiline_sibling`, `image_paths_include_inputs`), crates/pin-gitlab-ci/src/policy.rs (`resolve_component`, `pinned`), crates/pin-gitlab-ci/src/lib.rs, crates/pin-gitlab-ci/tests/plugin.rs (`component_host_enabled_by_env`, `include_pin_has_replacement_and_comment`, `unsupported_target_is_skipped_without_client`), crates/pin-gitlab-ci/tests/common/mod.rs (`FakeGitLab`, `fake_hex`, `fixtures`, `pin_once`), crates/pin-gitlab-ci/tests/fixture_properties.rs, crates/pin-gitlab-ci/tests/discovery_parity.rs, crates/pin-toolkit/tests/{run.rs,exit_codes.rs,credentials.rs,fixture_snapshots.rs,support/mod.rs}, crates/pin-core/src/edit.rs (`trailing_comment`, `coalesce_comments`), ci/smoke/{pins.yml,smoke.sh}, README §Components & includes, spec §4 C3/C3b, §8.4, §10, §14.1, D26/D34/D37/D45.

### Type checking

rustc + clippy (`-D warnings`, in gate.sh incl. the feature matrix). Expected rejections: none new (no new types); a non-exhaustive match is impossible since no variant is added. `templated_host` unused before T2's wiring → keep it wired in the stub.

### Testing strategy per layer

- Discovery units (discover.rs): path rules, spans, `comment_ok`, Unsupported, multi-doc. Pure, no IO.
- Policy unit (policy.rs): `templated_host` table. Pure.
- Plugin integration (tests/plugin.rs): scan + resolve against `start_fakes`; equivalence property root vs include; kind off; ignore key; host gate (`resolvers_built`).
- Fixture layer (fixture_snapshots, fixture_properties, both crates): edited file + human + JSON snapshots; byte-exact, idempotent (re-parse of the edited YAML), one comment per line, CRLF, comment presence, edits only in reference spans.
- Toolkit e2e (tests/include_components.rs, credentials.rs): the binary's `execute` with fakes: modes, `--check` purity and exit codes, JSON fields, walk/`files` scope, D37/D45.
- Shell layer (ci/smoke): shellcheck offline; real gitlab.com run optional locally, authoritative on gitlab.com.
- Live (`PIN_CI_LIVE`): not extended — N/A, the smoke covers the real-network half.

### Scenario coverage (scenario → the one check that executes it)

| Scenario | Check |
|---|---|
| block list item `- component:` | `include_component_block_list_item` |
| single block mapping `include:\n  component:` | `include_component_single_block_map` |
| single flow mapping `include: {component: …}` | `include_component_single_flow_map` |
| flow sequence, string vs map items | `include_component_flow_sequence` |
| string items / local / remote / template not targets | `include_string_items_not_components` |
| `inputs:` siblings untouched (discovery) | `include_component_inputs_untouched` |
| `inputs:` bytes untouched (edit) | `include_component_resolves_like_root_component` + `byte_exact_over_all_fixtures` |
| root only (job/trigger include) | `include_component_root_only` |
| multi-document file | `include_component_multidoc` |
| block / multi-line scalar | `include_component_block_scalar_unsupported` |
| comment placement inside multi-line flow sibling | `include_component_comment_ok_false_inside_multiline_sibling` |
| several components on one flow line → one comment | `one_comment_per_line_over_all_fixtures` (flow fixture line 6) |
| byte-exact splices | `byte_exact_over_all_fixtures`, `edits_touch_only_reference_spans_over_all_fixtures` |
| same semantics as C3 (pin, update, release age, catalog, sha ok, missing, host gate) | `include_component_resolves_like_root_component`, `include_component_semantics_match_root_component` |
| `$CI_SERVER_FQDN`/`$CI_SERVER_HOST` → `skipped (templated host)`, no client | `include_component_templated_host_skipped` |
| root form gets the same reason | `root_component_templated_host_skipped` |
| other unparseable stays `unparseable reference` | `component_unparseable_reason_unchanged` |
| kind toggle | `include_component_kind_off` |
| `ignore` | `include_component_ignore_key` |
| host gate | `include_component_other_host_builds_no_client` |
| `--check` (exit 1, pure; then 0/ok) | `include_component_check_then_pin_then_check` |
| JSON kind/plugin fields | `include_component_semantics_match_root_component` + json snapshots |
| human report | human snapshots (T4) |
| components in claimed local files only | `include_component_in_claimed_local_file`, `include_component_files_glob_decides` |
| D37 job token only to CI_SERVER_HOST | `include_component_job_token_only_to_ci_server_host` |
| D45 untrusted-host message | `include_component_untrusted_host_names_the_global_config` |
| idempotence | `idempotent_over_all_fixtures`, `include_component_check_then_pin_then_check` |
| DF1 smoke on gitlab.com | ci/smoke/smoke.sh (gitlab.com; coverage gap locally) |
| README / spec as built | T9/T10 greps + check-readme-anchors.sh |

### Properties (derived from the system under test, not literals)

- P-equiv: ∀v ∈ V, ∀mode: Finding(include-form v) ≅ Finding(root-form v) on (kind, status, reason, new, comment text). The expected value is computed by the code under test on the root form, so new statuses or reason texts never need a plan edit.
- P-byte-exact / P-idempotent / P-one-comment / P-span: the existing fixture properties, applied to the new fixtures by the `fixtures()` glob.
- P-unchanged: `git diff --name-only --diff-filter=MD fda6286 -- '*.snap'` empty; `git diff --quiet fda6286 -- crates/pin-core`.
- Literals only where the literal is the criterion: `templated host`, the D45 text, the smoke summary lines.

### D. Fixtures (exact texts) and expected snapshot rows

`ci-include-components.yml`:

```yaml
# G1 (spec C3b): include: - component: items, block form
include:
  - component: gitlab.com/g/p/build@1.0.0
    inputs:
      stage: build
      image: alpine:3.20
      component: gitlab.com/g/p/not-a-target@1.0.0
  - component: "gitlab.com/g/sub/p/lint@v2.1.0"
  - component: gitlab.com/g/p/kept@1.2.3  # keep this note
  - local: /ci/local.yml
  - "templates/plain.yml"
  - project: g/p
    ref: main
    file: /a.yml
  - component: gitlab.com/g/p/cat@~latest
  - component: gitlab.com/g/p/partial@1.0
  - component: $CI_SERVER_FQDN/g/p/self@1.0.0
  - component: other.example.com/g/p/foreign@1.0.0
  - component: gitlab.com/g/p/sha@e3262fdd0914fa823210cdb79a8c421e2cef79d8
  - component: gitlab.com/g/missing/x@1.0.0
  - component: gitlab.com/g/p/branch@main
job:
  image: alpine:3.20
  include:
    - component: gitlab.com/g/p/nested@1.0.0
```

Expected rows (1-based lines): 3 component pinned `# 1.0.0`; 8 component pinned, quotes kept; 9 component pinned, no second comment; 13 include pinned `# main`; 15 component `skipped (catalog-managed version)`; 16 same; 17 component `skipped (templated host)`; 18 component `skipped (host not enabled: other.example.com)`; 19 component `ok`; 20 component `unresolved (…not found…)` (text as the fake/core produce it; compare with ci-components' g/missing row); 21 component pinned (branch); 23 image pinned. No rows for lines 6, 7, 10, 11, 25.

`ci-include-components-flow.yml`:

```yaml
spec:
  inputs:
    stage:
      default: test
---
include: [{ component: gitlab.com/g/p/a@1.0.0 }, { component: "gitlab.com/g/p/b@2.0.0", inputs: { stage: "$[[ inputs.stage ]]" } }]
---
include: { component: 'gitlab.com/g/p/single-flow@1.0.0', inputs: { stage: build } }
---
include:
  component: gitlab.com/g/p/single-block@1.0.0
  inputs:
    stage: build
---
include: [
  { component: gitlab.com/g/p/c@3.0.0 },
  { component: gitlab.com/g/p/d@v4.0.0, inputs: { x: 1 } },
]
```

Expected: line 6 two components pinned, ONE comment `  # 1.0.0, 2.0.0` after `]`; line 8 pinned, single quotes kept, comment after `}`; line 11 pinned; lines 16 and 17 pinned, comment at each line end (inside the multi-line flow sequence; the idempotence property re-parses the edited file, proving it is valid YAML). If line 16/17 comment placement produces YAML the scanner rejects, STOP and report (decision needed; do not special-case).

### E. Test details

E.1 discover.rs (each asserts targets as `(variant, line, value)` and, for pinned forms, `&text[start..end]` == the written token incl. quotes):
- `include_component_block_list_item`: `"include:\n  - component: gitlab.com/g/p/c@1.0.0\n"` → `[Component{line 1, parts Some{host gitlab.com, project g/p, name c, version 1.0.0}, comment_ok true}]`.
- `include_component_single_block_map`: `"include:\n  component: gitlab.com/g/p/c@1.0.0\n  inputs:\n    stage: test\n"` → one Component, line 1.
- `include_component_single_flow_map`: `"include: { component: \"gitlab.com/g/p/c@1.0.0\", inputs: { a: 1 } }\n"` → one Component, token `"gitlab.com/g/p/c@1.0.0"` (quoted).
- `include_component_flow_sequence`: `"include: [{component: gitlab.com/g/p/a@1.0.0}, \"x.yml\", {component: gitlab.com/g/p/b@2.0.0}, {project: g/p, ref: main}]\n"` → `[Component a, Component b, IncludeRef main]` sorted by start.
- `include_component_inputs_untouched`: `"include:\n  - component: gitlab.com/g/p/c@1.0.0\n    inputs:\n      component: gitlab.com/g/p/x@1.0.0\n      image: alpine:3.20\n      nested:\n        component: gitlab.com/g/p/y@1.0.0\n"` → exactly one target, the line-1 Component.
- `include_string_items_not_components`: `"include:\n  - gitlab.com/g/p/c@1.0.0\n  - local: a.yml\n  - remote: https://example.com/c.yml\n  - template: Auto-DevOps.gitlab-ci.yml\n"` and `"include: gitlab.com/g/p/c@1.0.0\n"` → `[]`.
- `include_component_root_only`: `"job:\n  include:\n    - component: gitlab.com/g/p/c@1.0.0\n"`, `"job:\n  trigger:\n    include:\n      - component: gitlab.com/g/p/c@1.0.0\n"`, `"x:\n  - include:\n      component: gitlab.com/g/p/c@1.0.0\n"` → `[]` each.
- `include_component_templated_host_kept`: `$CI_SERVER_FQDN/g/p/c@1.0.0`, `$CI_SERVER_HOST/g/p/c@1.0.0`, `${CI_SERVER_FQDN}/g/p/c@1.0.0` as block items → one Component each with `parts: None`.
- `include_component_block_scalar_unsupported`: `"include:\n  - component: >-\n      gitlab.com/g/p/c@1.0.0\n"` → `[Unsupported{kind: "component", reason: "block scalar"}]`; `"include: [{component: \"gitlab.com/g/p/c\\\n  @1.0.0\"}]\n"` → `reason: "multi-line scalar"`.
- `include_component_comment_ok_false_inside_multiline_sibling`: true for `"include: [{component: gitlab.com/g/p/c@1.0.0}]\n"` and `"include:\n  - component: gitlab.com/g/p/c@1.0.0\n    inputs:\n      a: 1\n"`; false for `"include: [{component: gitlab.com/g/p/c@1.0.0, inputs: {a: \"x\\\n  y\"}}]\n"`.
- `include_component_multidoc`: `"spec:\n  inputs:\n    v:\n      default: x\n---\ninclude:\n  - component: gitlab.com/g/p/c@1.0.0\n"` → one Component at line 6.
- `include_and_root_components_sorted`: `"component: gitlab.com/g/p/r@1.0.0\ninclude:\n  - component: gitlab.com/g/p/i@1.0.0\n  - project: g/p\n    ref: main\n"` → `[Component line 0, Component line 2, IncludeRef line 4]`.

E.2 `templated_host_table` (policy.rs): `$CI_SERVER_FQDN/g/p/c@1.0.0` → true; `$CI_SERVER_HOST/g/p/c@1` → true; `${CI_SERVER_FQDN}/g/p/c@1.0.0` → true; `$X` → true; `gitlab.com/$G/c` → false; `gitlab.com/g/p/c@$V` → false; `gitlab.com/g/p/c` → false; `` → false.

E.3 V (plugin and toolkit): `gitlab.com/g/p/c@1.0.0` (tag), `gitlab.com/g/p/c@main` (branch), `gitlab.com/g/p/c@~latest`, `gitlab.com/g/p/c@1.0`, `gitlab.com/g/p/c@e3262fdd0914fa823210cdb79a8c421e2cef79d8`, `other.example.com/g/p/c@1.0.0`, `$CI_SERVER_FQDN/g/p/c@1.0.0`, `$CI_SERVER_HOST/g/p/c@1.0.0`, `gitlab.com/g/missing/c@1.0.0`, `gitlab.com/g/p/c` (unparseable). Values are distinct, so `reference` keys rows uniquely.

E.4 Toolkit P-exit: exit = 1 iff any row unresolved, or `--check` and any row pinned/updated (as `exit_codes.rs::p_exit`; copy the 10-line helper, do not import across test crates).

### F. Snippets

F.1 discover.rs, inside `discover_with` (replaces the existing `match k.as_str()` block):

```rust
} else if let [m @ .., PathSeg::Key(k)] = &s.path[..]
    && is_include_mapping(m)
{
    let entry = includes.entry(s.parent).or_default();
    match k.as_str() {
        "project" => entry.0 = entry.0.or(Some(s)),
        "ref" => entry.1 = entry.1.or(Some(s)),
        // C3b (G1): GitLab's documented component include form
        "component" => out.push(yaml_target(text, s, COMPONENT, comment_ok(s.line))),
        _ => {}
    }
}
```

F.2 policy.rs:

```rust
/// A component whose host segment is a CI variable (`$CI_SERVER_FQDN/…`,
/// `${CI_SERVER_HOST}/…`): reported, never resolved or mapped (G1, D73;
/// variable resolution V1 owns the alias).
fn templated_host(value: &str) -> bool {
    value.split('/').next().is_some_and(|h| h.contains('$'))
}

// in resolve_component:
let Some(parts) = parts else {
    let reason = if templated_host(t.value()) { "templated host" } else { "unparseable reference" };
    return with(f, Status::Skipped, Some(reason.into()));
};
```

(Only the first `/`-segment is inspected: `gitlab.com/$G/c` → false; `$X` (no `/`) → true, and it is unparseable anyway. The rule runs only when `parts` is `None`, so `gitlab.com/g/p/c@$V` never reaches it.)

### G. README example

```yaml
include:
  - component: gitlab.com/acme/widget/build@1.0.0
    inputs:
      stage: build
# →
include:
  - component: gitlab.com/acme/widget/build@0d7a3b1c2e4f5a6b7c8d9e0f1a2b3c4d5e6f7a8b  # 1.0.0
    inputs:
      stage: build
```

### H. Spec D73 row (exact)

`| D73 | G1 pins C3b for literal hosts only. A component whose host is a CI variable (`$CI_SERVER_FQDN`, `$CI_SERVER_HOST`, `${…}`), in either form (C3, C3b), is `skipped (templated host)`: no client, no request, no host mapping. The `$CI_SERVER_FQDN`/`$CI_SERVER_HOST` alias moves to variable resolution V1 (its design §6.6/VD23 computes the host with different rules) | owner (2026-11-12, `.superpowers/sdd/2026-11-12-variables/open-questions.md` Q6); reason text planner's call | one rule set for the alias; no silent skips; no credential sent to an assumed host |`

### Planted violations (summary; tick in the commit body when the red was seen)

- [ ] T1 a/b/c · [ ] T2 · [ ] T3 a/b · [ ] T4 a/b · [ ] T5 a/b · [ ] T6 · [ ] T7 · [ ] T8 (network) · [ ] T9

### Coverage gap (run by a human)

- gitlab.com: the smoke job (`ci/smoke/smoke.sh`) with the job token — GitLab accepting `@<sha>` on the pinned include component and the real secret-detection tag; locally only if the network is available (T8), authoritative after the owner's push (as O9).
- GitLab's own parse of a pinned multi-line flow include with comments (fixture line 16/17) is proven only by our YAML scanner, not by GitLab CI Lint; owner may lint once.
- `trigger: include: - component:` and job-level includes are deliberately not targets (decision 5).
- `$CI_SERVER_FQDN` resolution itself: V1.

### Risks

1. Multi-line flow include comments (flow fixture lines 16/17): if the scanner rejects the edited YAML, idempotence fails — stop and report (don't special-case).
2. `yaml_include_forms` panics on non-IncludeRef targets: removing the component case is required, not optional.
3. Reason change for root `$`-host components is a visible C3 behaviour change (no existing test pins it); owner may prefer `unparseable reference`.
4. T8's network check depends on gitlab.com/ECR reachability; offline it degrades to shellcheck + greps.

### Open questions (answered as planner's call unless the parent overrides)

1. Reason text `templated host`, also for root `component:` — planner's call: yes (decision 3).
2. `trigger: include:` / job-level component includes — planner's call: out of G1 scope, listed as non-targets in README.
3. Security review before merge (new targets reach credentialed `Ctx::gitlab_resolve`, but through unchanged code) — parent decides; planner suggests one review of T1–T7's diff.
4. V1 baseline: the variables design's "byte-identical to `fda6286`" must move to the G1 merge commit — outside this branch; parent to forward.
