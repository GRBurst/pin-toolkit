# Plan: m4b2-component-updates
<!-- task-router plan v1. Edit only checkboxes; change the plan with amend_plan. -->
Request: Implement milestone M4b-2 of docs/superpowers/specs/2026-11-09-pin-toolkit-design.md (§10 row M4b-2; D14; §6.2 sketches `existing_comment` / `tags()`; §6.7 memo; §6.8 release age; §14.1 G1 review M2): component and include `--update` from the GitLab tag list (`order_by=version`, paginated, memoised per `(host, project)`), comment-aware re-pin of already pinned refs (the `# <ver>` comment names the version a SHA stands for; `--check` therefore verifies comment ↔ SHA), GitLab tag dates for the release-age guard (`created_at`; null → `release_age.unknown`), and the version comment appended to a line that already has a comment (G1 M2). Host gate and credentials unchanged (D37/D45/D71). READ the "Design notes" section at the end of this file FIRST (behaviour table, decisions, snippets, scenario map, planted violations, interactions with the variable/policy designs). Base: branch m4b2 at 976171a (worktree /home/pallon/projects/pin-ci-images.worktrees/m4b2; contains DF1, G1, F3). One milestone, strictly sequential tasks.
Invariants:
  - Cargo env for every check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH`. T14 and T17 run `bash scripts/gate.sh`. One commit per task: `git -c commit.gpgsign=false commit`
  - RED first: a new symbol is first added as a stub (`todo!()`-free: return `None`/`Pick::Keep`/`Err("todo")`/empty) so the new tests compile and fail on an assertion. A test marked "guard (green at RED)" pins behaviour an earlier task already built: its planted violation is its red. Commit body: "red seen: <test>: <failure>" and "planted: <what> -> red seen"
  - Existing tests stay unchanged except (each named again in its task, with the reason): pin-gitlab-ci tests/e2e_components.rs `existing_comment_unchanged` (T7, G1 M2: expected line becomes `ref: {SHA2}  # keep  # main`; rename to `existing_comment_gets_the_version_appended`); tests/common/mod.rs helpers `check_comments_present` (T7: the `!o_line.contains('#')` exemption is dropped, a re-pin row is exempt), `line_diff` and `check_spans` (T12: accept the one comment-item replacement of an `updated` pinned ref). A pattern that only needs `..` for the new `shared_line` field (T6) is not a behaviour change; list it in the T6 commit body
  - Insta snapshots: exactly three existing snapshots change, all in T7 and all `pin__file` of pin-gitlab-ci: `fixture_snapshots__ci-include__pin__file.snap` (lines 1, 11 gain `  # main` / `  # develop` after their comment), `fixture_snapshots__ci-quoted-comment__pin__file.snap` (line 7 gains `  # main`), `fixture_snapshots__ci-include-components__pin__file.snap` (line 9 gains `  # 1.2.3`). No human/json snapshot changes. New snapshots only in T12 (fixture `ci-update-components.yml`: 2 file + 4 toolkit). Check (SNAPCHECK): `test -z "$(git diff --name-only --diff-filter=MD 976171a -- '*.snap' | grep -vE 'crates/pin-gitlab-ci/tests/snapshots/fixture_snapshots__(ci-include|ci-quoted-comment|ci-include-components)__pin__file\.snap$')"` and `test -z "$(find crates -name '*.snap.new' -not -path '*/target/*')"`
  - JSON schema v1, `Status` values, exit-code table, kind ids, config keys and every existing reason text stay unchanged. No new reason text except the `tag list: …` errors of components/includes (same prefix as images) and the two existing release-age texts now also produced for components/includes
  - No new crates, dependencies or Cargo.lock changes. `decide_image` and every image path are untouched (`git diff --quiet 976171a -- crates/pin-core/src/oci`)
  - Credentials: the tag list is fetched only through `Ctx::gitlab_tags(host, project)` (D38), after the plugin's host gate, with the same per-host client (and token) as `Ctx::gitlab_resolve`; page URLs are built from the client's base URL only, never from a response header (D71). A pinned SHA whose line has no usable version comment sends no request (as today)
  - Byte-exact edits: per target at most one token replacement, plus either one `  # <ver>` insertion at the line end (unpinned token) or one replacement of the version item inside the existing comment (`updated` pinned token). Nothing else on the line changes
  - Tests write only under target/ or the existing scratch helpers (`repo()`, `scratch_copy`, `tmp_dir`). ci/smoke stays unchanged
  - README changes only in T16, the spec only in T17 (last). Existing README anchors stay (scripts/check-readme-anchors.sh). Production diff ≈ 330 lines; no task > 50 production lines

## M4b2: component/include `--update` via GitLab tag lists, comment-aware re-pin (D14 verify), GitLab tag dates for release age, version comment after an existing comment (≈ 330 production lines, ≈ 800 test lines). (branch: milestone; depends: —)
Acceptance: every row of the behaviour table (Design notes §D) is executed by the check named in the scenario map (§E); `--check` on a pinned component/include whose single version comment resolves to another SHA reports `pinned` and exits 1 without writing; `--update` bumps components and includes (unpinned and pinned-with-comment) to `ver::docker::pick_latest_stable` over the GitLab tag list (same major unless `--update-major`), writing the new SHA and version comment; `--min-age-days N` uses tag `created_at`, null → `release_age.unknown`; catalog-managed, templated, host-gated and comment-less SHA refs behave as before (no request); a line with an existing comment gets `  # <ver>` appended; D37/D45 hold for the tag list; only the three named snapshots change; README and spec as built; gate.sh green
- [x] M4b2.T1: pin-core edit.rs: `existing_comment`, `version_comment`, `comment_insert` (Design notes §F.1). Stubs first (`None`). RED: unit tests in edit.rs `existing_comment_table`, `version_comment_table`, `comment_insert_after_existing_comment` (tables in §G.1). GREEN: bodies of §F.1. CLEAN: `trailing_comment` doc gets "see [`comment_insert`] for the M4b-2 rule"; it stays (public, unchanged). Planted: (a) in `existing_comment` take the FIRST qualifying `#` instead of the last -> existing_comment_table red (row `x  # note  # 1.0.0`); (b) drop the "preceded by space/tab" condition -> existing_comment_table red (row `a#b`); (c) allow `,` in `version_comment` -> version_comment_table red (row `main, dev`).
  files: crates/pin-core/src/edit.rs · forbidden: changing `trailing_comment`, `coalesce_comments`, `apply` · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-core --lib edit::` · depends: —
- [x] M4b2.T2: pin-core ver/age.rs: `Pick` and `pick_dated` (§F.2). Stub returns `Pick::Keep`. RED: unit tests `pick_dated_table` (§G.2 rows) and `pick_dated_matches_brute_force` (property: for every cur ∈ C, min_days ∈ {0, 7, 14, 400}, unknown ∈ {Allow, Block}, allow_major ∈ {false, true} over the fixed dated tag set T of §G.2, `pick_dated` equals the brute-force oracle of §G.2, which uses only `ver::docker::{parse, compare}` and `is_old_enough`). Planted: (a) treat an unknown date as old enough under `Block` -> pick_dated_table red (row "unknown, block"); (b) drop the age filter (use the unfiltered candidate) -> pick_dated_matches_brute_force red; (c) `Blocked` always with the "no candidate" text -> pick_dated_table red (row "unknown, block" reason).
  files: crates/pin-core/src/ver/age.rs · forbidden: changing `is_old_enough`, `parse_rfc3339_unix`, `ver::docker`, `decide_image` · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-core --lib ver::` · depends: M4b2.T1
- [x] M4b2.T3: REFACTOR pin-core gitlab.rs: split `get_text` into `get_page(&self, url) -> Result<Option<(String, Option<String>)>, Lookup>` (body + raw `x-next-page` header, read before `text()` consumes the response) and `get_text` = `get_page(url).await.map(|o| o.map(|(b, _)| b))`. No behaviour change. Evidence (commit body): `cargo test -p pin-core --all-features gitlab` and `cargo test -p pin-gitlab-ci --test e2e_components --test plugin` pass before and after with identical test counts; `git diff --stat` touches gitlab.rs only. Planted: return `Ok(None)` from `get_page` for every 2xx -> e2e_components red; revert.
  files: crates/pin-core/src/gitlab.rs · forbidden: changing error texts, redirect policy or token headers · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-core --all-features gitlab && cargo test -p pin-gitlab-ci --test e2e_components --test plugin` · depends: M4b2.T2
- [x] M4b2.T4: pin-core: `pub struct Tag { pub name: String, pub commit: String, pub created_unix: Option<i64> }` in `pin_core::git` (public module: the `gitlab` module is crate-private without test-support) and `GitLabClient::tags(&self, project) -> Result<Vec<Tag>, GitLabError>` (§F.3). Stub `Err(Unresolved("todo"))`. RED: wiremock unit tests in gitlab.rs (§G.3): `tags_follow_x_next_page`, `tags_query_is_version_desc_per_page_100`, `tags_created_at_annotated_and_lightweight`, `tags_404_names_the_project`, `tags_malformed_bodies`, `tags_next_page_must_increase`, `tags_send_the_token_header` (PRIVATE-TOKEN and JOB-TOKEN variants), `tags_401_maps_like_resolve`. Planted: (a) stop after page 1 -> tags_follow_x_next_page red; (b) follow a `Link` header URL instead of building `page=n` -> tags_follow_x_next_page red (the mock's Link points at another origin and is never mounted); (c) use `commit.created_at` instead of `created_at` -> tags_created_at_annotated_and_lightweight red.
  files: crates/pin-core/src/gitlab.rs, crates/pin-core/src/git.rs · forbidden: a page cap, following response URLs, changing `resolve` · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-core --all-features gitlab::` · depends: M4b2.T3
- [x] M4b2.T5: pin-core run.rs: `Ctx::gitlab_tags(&self, host: Option<&str>, project: &str) -> Result<Vec<git::Tag>, String>` memoised per `(host, project)` (None keyed as the primary), errors cached, D45 mapping as `gitlab_resolve`; `Ctx::gitlab_primary(&self) -> &str` (= `env.gitlab.primary`, for reason texts) (§F.4). Stub `Err("todo".into())`. RED: unit tests next to the existing memo tests (run.rs ~1210, same wiremock style): `gitlab_tags_memoised_per_host_and_project` (two calls, `None` and `Some(primary)`, → one request per page, `.expect(1)`), `gitlab_tags_error_cached` (500 → same Err twice, one request), `gitlab_tags_untrusted_host_names_the_global_config` (non-primary anonymous host, 401 → the D45 text), `gitlab_primary_is_the_primary`. Planted: (a) key the memo by project only -> a test with two hosts (`gitlab_tags_memoised_per_host_and_project` second half: host B gets its own request) red; (b) skip `not_trusted` -> gitlab_tags_untrusted_host_names_the_global_config red.
  files: crates/pin-core/src/run.rs · forbidden: changing `gitlab_resolve`, `UpdatePolicy`, `decide_image` · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-core --all-features run:: && git diff --quiet 976171a -- crates/pin-core/src/oci` · depends: M4b2.T4
- [x] M4b2.T6: pin-gitlab-ci discover.rs: field `shared_line: bool` on `PinTarget::Component` and `PinTarget::IncludeRef` (true iff another Component or IncludeRef target, any kind state, lies on the same line), set by a post-pass in `discover_with` after sorting; accessor `PinTarget::shared_line()` (false for Image/Unsupported) (§F.5). Construct with `false` first. RED: unit tests `shared_line_flow_sequence` (`include: [{project: g/a, ref: main}, {project: g/b, ref: dev}]\n` → both true), `shared_line_component_pair` (`include: [{component: gitlab.com/g/p/a@1.0.0}, {component: gitlab.com/g/p/b@1.0.0}]\n` → both true), `shared_line_single_targets` (block include items one per line, a root `component:`, a flow single include `include: { project: g/p, ref: main }` → all false; a multi-line flow sequence with one item per line → all false). Planted: key the count by `start` instead of `line` -> shared_line_flow_sequence red.
  files: crates/pin-gitlab-ci/src/discover.rs (+ any test file whose exhaustive pattern needs `..`, listed in the commit body) · forbidden: changing which targets are discovered, spans or `comment_ok`; discovery_parity record edits · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-gitlab-ci --lib && cargo test -p pin-gitlab-ci --test discovery_parity --test plugin` · depends: M4b2.T5
- [x] M4b2.T7: G1 M2: the version comment is appended after an existing comment. policy.rs `pinned()` uses `comment_insert` instead of `trailing_comment` (§F.6 step 1). RED (in this order, one failing at a time): plugin.rs `pin_appends_version_after_existing_comment` (component `component: gitlab.com/g/p/c@1.0.0  # keep this note\n` → edits = [replace token, insert(line end, "  # 1.0.0")]; include block `ref: main  # keep` → insert "  # main"; flow `include: { project: g/p, ref: main }  # flow\n` → insert after `# flow`; CRLF line → before `\r\n`); then the changed existing test e2e_components `existing_comment_unchanged` → renamed `existing_comment_gets_the_version_appended`, expected `include:\n  project: g/p\n  ref: {SHA2}  # keep  # main\n` (reason: spec §14.1 G1 review M2); then `check_comments_present` drops its `!o_line.contains('#')` exemption and exempts a pinned row whose `old` is already a SHA (`is_commit_sha` of the part after the last `@`, or of `old` itself with quotes stripped) (reason: G1 M2 makes the comment unconditional; re-pins write no comment). GREEN: §F.6 step 1. Then `INSTA_UPDATE=always cargo test -p pin-gitlab-ci --test fixture_snapshots` once and review: exactly the three snapshots named in Invariants change, each diff only appends `  # <ref>` at the named lines. Planted: (a) revert to `trailing_comment` -> pinned_ref_comments_present_over_all_fixtures red (ci-include line 1) and the three snapshots red; (b) insert the comment twice -> one_comment_per_line_over_all_fixtures red.
  files: crates/pin-gitlab-ci/src/policy.rs, crates/pin-gitlab-ci/tests/plugin.rs, crates/pin-gitlab-ci/tests/e2e_components.rs, crates/pin-gitlab-ci/tests/common/mod.rs, the three .snap files · forbidden: any other snapshot change; touching the token replacement · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-gitlab-ci && INSTA_UPDATE=no cargo test -p pin-toolkit --test fixture_snapshots && test -z "$(git diff --name-only --diff-filter=MD 976171a -- '*.snap' | grep -vE 'crates/pin-gitlab-ci/tests/snapshots/fixture_snapshots__(ci-include|ci-quoted-comment|ci-include-components)__pin__file\.snap$')"` · depends: M4b2.T6
- [x] M4b2.T8: Comment-aware re-pin = D14 verify, components and includes (§F.6 steps 2–3: `current`, `RefDecision`, `decide_ref` WITHOUT the update branch, `written`). RED: plugin.rs tests over the fakes (S(p,r) := `fake_hex("{p}@{r}", 40)`, p URL-encoded): `repin_component_matching_comment_is_ok` (`component: gitlab.com/g/p/c@{S(g%2Fp,1.0.0)}  # 1.0.0` → Ok, no edit); `repin_component_moved_tag_is_pinned` (`…@e3262fdd0914fa823210cdb79a8c421e2cef79d8  # 1.0.0` → Pinned, edits = [replace token with `gitlab.com/g/p/c@{S(g%2Fp,1.0.0)}`], no comment edit); `repin_include_branch_comment` (`ref: e3262f…  # main` → Pinned to S(g%2Fp,main)); `repin_include_flow_comment` (flow single include, comment after `}`); `sha_without_usable_comment_is_ok_without_request` (table: no comment; `# keep this note`; `# main, dev`; `# ~latest`; `# $V`; `# e3262f…`; shared flow lines `include: [{project: g/a, ref: <sha>}, {project: g/b, ref: <sha>}]  # main, dev` and the same with `  # main`; a comment_ok=false line from discover.rs `comment_ok` tests → Ok, `fakes.gitlab.received_requests()` unchanged); `repin_comment_not_found_is_unresolved` (`component: gitlab.com/g/missing/c@e3262f…  # 1.0.0` → `unresolved (g/missing:1.0.0 not found (no tag or branch))`, the client's existing text); `repin_keeps_gates` (other host with comment → `host not enabled: …`, no client; `$`-host → `templated host`). Guards (green at RED): existing plugin/e2e/idempotence tests (a second run now re-resolves and stays ok). If an existing test asserts that a second run sends no GitLab request, STOP and report (not expected; none found by the planner). Planted: (a) `current()` uses `existing_comment` instead of `version_comment` -> sha_without_usable_comment_is_ok_without_request red (rows `# keep this note`, `# main, dev`); (d) `current()` ignores `shared_line` -> the same test red (shared row `  # main`); (b) compare the resolved SHA with the comment instead of the token -> repin_component_moved_tag_is_pinned red; (c) read the comment when `comment_ok` is false -> red on the comment_ok row.
  files: crates/pin-gitlab-ci/src/policy.rs, crates/pin-gitlab-ci/tests/plugin.rs · forbidden: the update branch (T10); changing gate order or reason texts · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-gitlab-ci && INSTA_UPDATE=no cargo test -p pin-toolkit` · depends: M4b2.T7
- [x] M4b2.T9: Test infra: FakeGitLab serves `GET /projects/{p}/repository/tags` (the 5-segment path; query `page`, `per_page` honoured; `x-next-page` set; body items `{name, commit: {id: S(p,name)}, created_at}`) from the table in §G.4 (projects `g%2Fp`, `g%2Fv`, `g%2Fmany`, `g%2Fbroken` → 500, `g%2Fmissing*` → 404, any other → `[]`). Guard (green at RED): the whole pin-gitlab-ci and pin-toolkit suites unchanged (no existing test requests the list). New test `fake_tag_list_pages_and_ids` in plugin.rs: `ctx.gitlab_tags(None, "g/many")` has 250 names in 3 requests, and for every tag t of `g/p`, `t.commit == ctx.gitlab_resolve(None, "g/p", &t.name)` (list and single-tag endpoint agree). Planted: `x-next-page` always empty -> fake_tag_list_pages_and_ids red.
  files: crates/pin-gitlab-ci/tests/common/mod.rs, crates/pin-gitlab-ci/tests/plugin.rs · forbidden: changing the single-tag/branch responses of FakeGitLab; production changes · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-gitlab-ci && INSTA_UPDATE=no cargo test -p pin-toolkit` · depends: M4b2.T8
- [x] M4b2.T10: `--update` for components and includes: the update branch of `decide_ref` (§F.6 step 4) and the `updated` finding (comment insert for an unpinned token, comment-item replace for a pinned one). Call sites pass `&ctx.update` explicitly (M-C seam, §I). RED: plugin.rs `update_component_unpinned` (`@1.0.0` → Updated, new `gitlab.com/g/p/c@{S(g%2Fp,1.1.0)}`… per §G.4 expectations, comment `  # <picked>`), `update_component_pinned_rewrites_comment_item` (`@{S(g%2Fp,1.0.0)}  # 1.0.0` → Updated, edits = [replace token, replace(comment item span, picked)]), `update_include_unpinned_and_pinned` (`g/v`, `v1.2.3`), `update_respects_allow_major` (property over cur ∈ {1.0.0, 1.1.0, 2.0.0, v1.2.3} × allow_major: the written version equals `pick_latest_stable(cur, names(list), allow_major)` or no update when it is None — the expectation is computed from `pin_core::ver::docker` and the fake list), `update_branch_and_catalog_untouched` (`@main` → Pinned, no list request; `@~latest`, `@1.0` → catalog-managed, no request), `update_tag_list_error` (`gitlab.com/g/broken/c@1.0.0`: the single tag resolves, the list answers 500 (G.4) → `unresolved (tag list: gitlab api: 500 …)`, the exact text as the client produces it), `update_pinned_without_comment_stays_ok` (no request). Planted: (a) ignore `allow_major` -> update_respects_allow_major red; (b) write the SHA of the current version instead of the picked tag's `commit` -> update_include_unpinned_and_pinned red; (c) insert a new comment instead of replacing the item -> update_component_pinned_rewrites_comment_item red.
  files: crates/pin-gitlab-ci/src/policy.rs, crates/pin-gitlab-ci/tests/plugin.rs · forbidden: changing `decide_image`/`ver::docker`; a second resolve request for the picked tag (its SHA comes from the list) · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-gitlab-ci && INSTA_UPDATE=no cargo test -p pin-toolkit` · depends: M4b2.T9
- [x] M4b2.T11: Release age from GitLab tag dates, guard tests (green at RED: T10 already calls `pick_dated`). plugin.rs with `Ctx { update: UpdatePolicy { enabled: true, min_age_days: d, unknown_age: a, .. }, now_unix: NOW }` (NOW fixed, §G.4 dates relative to it): `age_guard_picks_old_enough` (g/p, d=14: 1.2.0 too young → update to 1.1.0), `age_guard_no_candidate_skips` (d=400 on cur 1.1.0 → `skipped (release age: no candidate ≥ 400d)`, no edit), `age_unknown_allow_updates` (g/v, cur v1.2.3, unknown lightweight v1.3.0, d=14, Allow → updated to v1.3.0), `age_unknown_block_skips` (same, Block → `skipped (release age unknown (gitlab.com; release_age.unknown = block))`), `age_unknown_block_include_names_primary` (include on g/v with primary `gitlab.com` → same text with the primary host), `age_guard_off_by_default` (d=0 → newest compatible). Planted: (a) pass `min_age_days = 0` to `pick_dated` -> age_guard_picks_old_enough red; (b) pass the component path instead of the host as label -> age_unknown_block_skips red.
  files: crates/pin-gitlab-ci/tests/plugin.rs · forbidden: production changes (a non-planted red is a T2/T10 bug: stop and report) · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-gitlab-ci --test plugin` · depends: M4b2.T10
- [x] M4b2.T12: Fixture `crates/pin-gitlab-ci/tests/fixtures/ci-update-components.yml` (text in §G.5; the name starts `ci-update`, so `modes()` runs pin AND update). First the harness: `line_diff` accepts, when a row on the line is `updated`, a remaining difference confined to the version item of the original line's `existing_comment` (both sides single items); `check_spans` accepts per finding one extra replacement iff it equals the `version_comment` range of the original line (reason: an updated pinned ref rewrites its comment item; T12 is the first fixture with one). RED: with INSTA_UPDATE=no the new snapshots are missing (pin-gitlab-ci `fixture_snapshots` 2, pin-toolkit `fixture_snapshots` 4). GREEN: `INSTA_UPDATE=always` once for both, review the 6 files row by row against §G.5; then every fixture property runs green over the new fixture in both modes (`byte_exact`, `idempotent`, `one_comment_per_line`, `crlf_preserved`, `pinned_ref_comments_present`, `edits_touch_only_reference_spans`). Planted: (a) T10's comment replacement writes `{picked}x` -> idempotent_over_all_fixtures red (the second run re-pins `1.2.0x`); (b) drop the `line_diff` extension -> byte_exact_over_all_fixtures red (update mode); (c) drop the `check_spans` extension -> edits_touch_only_reference_spans_over_all_fixtures red.
  files: crates/pin-gitlab-ci/tests/common/mod.rs, crates/pin-gitlab-ci/tests/fixtures/ci-update-components.yml (new), crates/pin-gitlab-ci/tests/snapshots/fixture_snapshots__ci-update-components__{pin,update}__file.snap (new), crates/pin-toolkit/tests/snapshots/fixture_snapshots__ci-update-components__{pin,update}__{human,json}.snap (new) · forbidden: existing fixtures, existing snapshots beyond T7's three, the parity record · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && INSTA_UPDATE=no cargo test -p pin-gitlab-ci --test fixture_snapshots --test fixture_properties --test discovery_parity && INSTA_UPDATE=no cargo test -p pin-toolkit --test fixture_snapshots && test -z "$(git diff --name-only --diff-filter=MD 976171a -- '*.snap' | grep -vE 'crates/pin-gitlab-ci/tests/snapshots/fixture_snapshots__(ci-include|ci-quoted-comment|ci-include-components)__pin__file\.snap$')" && test -z "$(find crates -name '*.snap.new' -not -path '*/target/*')"` · depends: M4b2.T11
- [x] M4b2.T13: New crates/pin-toolkit/tests/component_updates.rs (`#![cfg(feature = "gitlab-ci")]`, `#[path = "../../pin-gitlab-ci/tests/common/mod.rs"] mod common; mod support;` as include_components.rs). Guards (green at RED): `check_verifies_comment_against_sha` (repo with `component: gitlab.com/g/p/c@e3262f…  # 1.0.0` and an include `ref: {S(g%2Fp,v1.2.3)}  # v1.2.3`: `--check --json` exits 1, the component row `pinned` with `new` = `gitlab.com/g/p/c@{S(g%2Fp,1.0.0)}`, the include row `ok`, file byte-identical; plain run exits 0 and writes it; `--check` again exits 0 with both `ok`); `update_modes_rows_and_exit` (per mode ∈ {[--update], [--update, --update-major], [--update, --min-age-days, 14], [--update, --min-age-days, 14] + env PIN_TOOLKIT_RELEASE_AGE_UNKNOWN=block, [--check, --update]}: the JSON rows of a fixed file equal the plugin-level Findings of the same file under the same `UpdatePolicy` (computed with `common::plan_once`-style Ctx) on (kind, status, reason, new), exit = P-exit (copy the 10-line `p_exit` of exit_codes.rs)); `update_then_check_is_clean` (`--update` then `--check --update` exits 0, all ok). Planted: (a) `current()` returns `None` for every SHA token (no verify) -> check_verifies_comment_against_sha red; (b) `decide_ref` treats `update.enabled` as always true -> check_verifies_comment_against_sha red (the plain `--check` row becomes `updated`).
  files: crates/pin-toolkit/tests/component_updates.rs (new) · forbidden: production changes; network (fakes only) · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-toolkit --test component_updates` · depends: M4b2.T12
- [ ] M4b2.T14: tests/credentials.rs guards (green at RED), using G1's `pin_ci`/`failing_ci` helpers: `update_tag_list_job_token_only_to_ci_server_host` (as `include_component_job_token_only_to_ci_server_host`, CI text `component: {A}/g/q/c@1.0.0\ninclude:\n  - project: g/p\n    ref: v1.0.0\n`, args `--update`: every request to A, including `/projects/g%2Fq/repository/tags`, carries `JOB-TOKEN: jt`; B gets none — `forbid(&b, "JOB-TOKEN")`), `update_tag_list_untrusted_host_names_the_global_config` (component on B, single tag 200, list 401 → stdout row reason contains `tag list: ` and the exact D45 text), `update_skips_disabled_host_without_request` (`other.example/g/p/c@1.0.0` with `--update` → `host not enabled: other.example`, B and A receive no request). Planted: in `Ctx::gitlab_tags` use the primary client for every host -> update_tag_list_job_token_only_to_ci_server_host red. Then run the gate.
  files: crates/pin-toolkit/tests/credentials.rs · forbidden: production changes; changing existing tests or helpers · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-toolkit --test credentials && git diff --quiet 976171a -- crates/pin-core/src/oci && bash scripts/gate.sh` · depends: M4b2.T13
- [ ] M4b2.T15: Opt-in live test in crates/pin-gitlab-ci/tests/live.rs (gate `PIN_CI_LIVE=1`, else notice + pass, as the file's other tests): `live_gitlab_component_tags` — anonymous Ctx on gitlab.com: `gitlab_tags(None, "components/secret-detection")` contains `2.4.0`; its `commit` equals `gitlab_resolve(None, "components/secret-detection", "2.4.0")`; every `created_unix`, when Some, is ≤ now. Planted: assert `2.4.0` absent -> red when run live (record "live not run" in the commit body if offline: coverage gap).
  files: crates/pin-gitlab-ci/tests/live.rs · forbidden: running live by default; tokens in the test · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-gitlab-ci --test live && { PIN_CI_LIVE=1 cargo test -p pin-gitlab-ci --test live live_gitlab_component_tags || echo 'M4b2.T15: live run failed or offline (coverage gap; owner runs it)'; }` · depends: M4b2.T14
- [ ] M4b2.T16: README.md. `### Tag updates (--update)`: new paragraph "Components and includes (since M4b-2)": tag list of the component's project (component host) or the include's project (primary host), same versioning and `--update-major` rule, the SHA of the picked tag written with its version comment; pinned refs with a version comment ARE bumped (unlike images: Renovate does not read `@sha  # ver`, spec §2 non-goal note); branches, catalog-managed and comment-less SHAs are not; `tag list:` errors. `### Release age guard`: GitLab tags use the tag's creation date; lightweight tags have none → `release_age.unknown` (`allow` default, `block` skips with the existing text). `### Components & includes`: replace the paragraph "A line that already has a trailing comment is left as-is …" by the M4b-2 rule (version appended: `…@<sha>  # keep this note  # 1.0.0`) and a new subsection-less paragraph "Re-pin and `--check`": a pinned SHA whose line carries one version comment is re-resolved every run; a moved tag/branch is re-pinned (`pinned`), so `--check` fails (D14); not verified: no comment, prose, a list `# a, b`, or several refs on one line. The "On a flow line with several includes where only some are pinned …" paragraph becomes: the later run appends a second comment for the rest. `### Exit codes` unchanged. Planted: `bash scripts/check-readme-anchors.sh` red on a temporarily renamed `### Release age guard`; revert.
  files: README.md · forbidden: renaming headings; spec edits · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && bash scripts/check-readme-anchors.sh && grep -qF '# keep this note  # 1.0.0' README.md && ! grep -qF 'A line that already has a trailing comment is left as-is' README.md && grep -qF 'release_age.unknown' README.md` · depends: M4b2.T15
- [ ] M4b2.T17: Spec as built (docs/superpowers/specs/2026-11-09-pin-toolkit-design.md): §4 C3/C4 Output adds "re-pinned from its version comment; `--update` bumps (M4b-2, D75)"; §6.2 sketch: `existing_comment` line → as built (`existing_comment`, `version_comment`, `comment_insert`), `tags()` → as built, `Ctx::gitlab_tags`; §6.5 as-built note for D14 (re-pin row `pinned`, exit 1 under `--check`); §6.7 as built: tag-list memo `(host, project)`, errors cached; §6.8 as built: GitLab `created_at`, null → unknown; §10 M4b-2 row "done: …"; D34 order marks M4b-2 ✓; D14 gains "As built (M4b-2, D75)"; new rows D75 (comment model and re-pin), D76 (tag list: paging, order not relied on, SHA from the list), D77 (tag dates) — exact texts in §H; §14.1 G1 note: M2 struck through "Done in M4b-2"; header line 5 "next" updated. Then the gate.
  files: docs/superpowers/specs/2026-11-09-pin-toolkit-design.md · forbidden: renumbering decisions; editing the variable/policy designs (other branch) · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && S=docs/superpowers/specs/2026-11-09-pin-toolkit-design.md && grep -q '^| D75 ' $S && grep -q '^| D76 ' $S && grep -q '^| D77 ' $S && grep -q '^| M4b-2 | done' $S && git diff --quiet 976171a -- crates/pin-core/src/oci && test -z "$(git diff --name-only --diff-filter=MD 976171a -- '*.snap' | grep -vE 'crates/pin-gitlab-ci/tests/snapshots/fixture_snapshots__(ci-include|ci-quoted-comment|ci-include-components)__pin__file\.snap$')" && bash scripts/gate.sh` · depends: M4b2.T16

## Design notes (not router tasks; read first)

### A. Motivation

Spec §10 M4b-2 and §2 (non-goals note): Renovate pins images but does not read `component: …@<sha>  # 1.0.0` or `ref: <sha>  # v1.2.3`, so pin-toolkit must be the updater for components and includes. After the first pin the token is a SHA; only the trailing `# <ver>` comment still says which version it stands for. M4b-2 makes that comment the source of truth for pinned refs: it is re-resolved each run (comment-aware re-pin; D14: `--check` thereby verifies comment ↔ SHA, like pinact's verify), and `--update` bumps it via the GitLab tag list with the image versioning rules. GitLab tag dates feed the release-age guard (§6.8). G1 review M2: a line that already has a comment lost the version on pin; the version is now appended.

### B. Approach (shape of the diff)

- pin-core `edit.rs`: three pure fns (comment model). `ver/age.rs`: `pick_dated`, the image double-pick generalised to dated tag lists. `git.rs`: `Tag`. `gitlab.rs`: `get_page` refactor + `GitLabClient::tags` (paginated). `run.rs`: `Ctx::gitlab_tags` (memo, D45) + `Ctx::gitlab_primary`.
- pin-gitlab-ci `discover.rs`: `shared_line` per Component/IncludeRef. `policy.rs`: `current` (token or version comment), `decide_ref` (resolve, optional update), `written` (token + comment edits); `resolve_component`/`resolve_include` keep every gate in today's order and call them.
- Tests: pin-core units (comment table, pick property, wiremock client, memo), FakeGitLab tag list, plugin tests, one fixture (pin+update), toolkit e2e, credentials guards, live opt-in. Then README, spec.

### C. Decisions

| # | Choice | Rationale | Rejected alternative, why |
|---|---|---|---|
| 1 | Re-pin pinned refs from their version comment in every run; a mismatch is a `pinned` row (exit 1 under `--check`) (planner's call) | mirrors images (`alpine:3.20@sha256:old` re-pins); D14's verify falls out of the existing `--check` rule; no new status (schema v1) | verify only under `--check` with `unresolved (comment mismatch …)`: a second code path, and a plain run would never repair it; a new status: schema change |
| 2 | Version comment = last comment segment after the token (last `#` preceded by space/tab), used only if one item (no whitespace, `,`, `#`, quotes, brackets), the target has `comment_ok` and no other component/include target is on its line (planner's call) | matches what pin writes (`  # v`, appended after any existing comment); safe on coalesced lines | positional mapping of `# a, b` to the refs on a line: ambiguous after partial pins; parsing prose: guesses |
| 3 | Append `  # <ver>` at the line end even when a comment exists (G1 M2) | one rule; reads back as the last segment; byte-exact | prepend into the comment: rewrites human text; `; ver` separators: a second convention |
| 4 | Pinned refs ARE bumped by `--update` (unlike images) | spec §2: pin-toolkit is the only updater for these forms | mirror images (no bump of pinned refs): leaves M4b-2's purpose unmet |
| 5 | Candidate = `ver::docker::pick_latest_stable` over all tag names; GitLab's `order_by=version&sort=desc` is requested but not relied on | "consistent with image updates" (allow_major, suffix/length compatibility, prerelease excluded) | GitLab's order: different semver rules than images; early stop by page: breaks the per-project memo for different current versions |
| 6 | All pages, `page=n` built from the base URL, stop when `x-next-page` is empty, error if it does not increase; no page cap (planner's call) | D71 (never follow response URLs); mirrors the registry tag list (no cap) | `Link` header: an absolute URL from the server; a cap: silently drops old tags |
| 7 | Picked tag's SHA from the list's `commit.id` (no second request) | one request fewer; the list and the tag endpoint return the same `commit.id` (T9 checks the fake agrees) | `gitlab_resolve(picked)`: extra request per update |
| 8 | Tag date = `created_at`; null (lightweight tag) or unparseable → age unknown → `release_age.unknown` (allow: counts as old enough; block: not) (planner's call; owner question 2) | spec §6.8 "unknown → policy"; the commit date can be far older than the release | `commit.committed_date`: makes a fresh tag of an old commit look old (defeats the guard); Releases API: one more request per project |
| 9 | Guard active iff `min_age_days > 0` for GitLab (timestamps always fetched with the list) | GitLab has dates in the same response | the docker.io-only condition of images: GitLab is not docker.io |
| 10 | Pure `pick_dated` in pin-core; `decide_image` untouched | zero image risk; reusable for M8b/M9 | refactor `decide_image` onto it: docker.io's "missing = not old enough" rule differs; image snapshots at risk |
| 11 | `decide_ref` takes `&UpdatePolicy` as a parameter | M-C replaces `Ctx.update` by `Decision.update`: two call sites change, nothing else | read `ctx.update` inside: M-C has to dig into the policy |
| 12 | `Tag` in `pin_core::git` | the `gitlab` module is crate-private outside test-support (D38) | make `gitlab` public: breaks D38 |
| 13 | Gate order unchanged; a pinned SHA without usable comment sends no request | host gate first (D37/D45 unchanged); today's no-network `ok` kept | resolve every SHA: requests for refs that cannot be verified |
| 14 | `comment_ok == false` + a needed comment edit → `skipped (no safe place for comment)`, now also on lines that already had a `#` (edge) | one rule; before, such lines were pinned without comment | special-case: two rules |

### Gate (repository invariants, applied to M4b-2)

| Principle | Result |
|---|---|
| RED first; stubs for new symbols | PASS: T1, T2, T4, T5, T6 stub; T7, T8, T10 red on assertions |
| Planted violation per new check | PASS: per task; guards (T9, T11, T13, T14) have plants |
| Existing tests unchanged except named | PASS: `existing_comment_unchanged` (T7), `check_comments_present` (T7), `line_diff`/`check_spans` (T12), `..` patterns (T6); reasons stated |
| Insta snapshots unchanged except named | PASS: three `pin__file` snapshots (T7, intended, G1 M2); new ones T12 only; SNAPCHECK in T7/T12/T17 |
| stdout/JSON v1/exit codes unchanged | PASS: no new status or key; new rows' contents follow existing semantics; `tag list:` prefix exists for images |
| pin-core never reads the process env | PASS: no env access added |
| No new crates/deps | PASS (serde_json, reqwest, wiremock already present) |
| Credentials stay on their origin (D37/D45/D71) | PASS: same per-host client; page URLs from base; T5/T14 guards |
| No secret in output | PASS: tokens only in headers; reasons are client texts |
| No real sleeps | PASS: fakes; fixed `now_unix` in age tests; far-future dates for "young" in fixtures |
| No std Mutex across await | PASS: Memo is `RefCell` + tokio `OnceCell` as today |
| Tests write under target/ or scratch helpers | PASS |
| Spec at the end; README in its task; anchors kept | PASS: T16, T17 |
| > 50 production lines split | PASS: largest task T8 ≈ 50 |

No VIOLATION, no complexity-tracking rows.

### Files to read first (implementer)

crates/pin-gitlab-ci/src/policy.rs (whole), crates/pin-gitlab-ci/src/discover.rs (`PinTarget`, `discover_with`, `comment_ok`, tests near 470–840), crates/pin-gitlab-ci/src/lib.rs, crates/pin-core/src/edit.rs, crates/pin-core/src/ver/{age.rs,docker.rs}, crates/pin-core/src/oci/decide.rs (the double-pick to mirror), crates/pin-core/src/gitlab.rs, crates/pin-core/src/git.rs, crates/pin-core/src/run.rs (`UpdatePolicy`, `AgePolicy`, `Memo`, `Memos`, `Ctx::gitlab_resolve`, `not_trusted`, memo tests ~1200), crates/pin-core/src/oci/registry.rs `list_tags` (paging style), crates/pin-gitlab-ci/tests/common/mod.rs (FakeGitLab, `fake_hex`, `plan_once`, property helpers), tests/plugin.rs, tests/e2e_components.rs, tests/fixture_properties.rs, crates/pin-toolkit/tests/{include_components.rs,credentials.rs,exit_codes.rs,support/mod.rs}, README §Tag updates / §Release age guard / §Components & includes, spec §6.2, §6.5, §6.7, §6.8, D14, D37, D45, D71.

### Type checking

rustc + clippy `-D warnings` over the feature matrix (gate.sh). Expected rejections: (1) T6's new field breaks any exhaustive `PinTarget::{Component,IncludeRef}` struct pattern/literal → add `..` / `shared_line: false` (listed); (2) `Ctx::gitlab_tags` must stay `#[cfg(feature = "gitlab")]`, `Tag` in `git` is ungated; (3) stubs must be used or `#[allow(dead_code)]`-free: wire each stub at its call site in the same task; (4) `pick_dated` needs `crate::run::{UpdatePolicy, AgePolicy}` — `run` is ungated, fine.

### Testing strategy per layer

- pin-core units: comment model tables (T1); `pick_dated` table + brute-force property (T2); wiremock client paging/errors/headers (T4); memo/D45 (T5). Pure or local mock, no network.
- Discovery units: `shared_line` (T6).
- Plugin integration (tests/plugin.rs, FakeGitLab): append rule (T7), re-pin/verify (T8), update incl. allow_major property (T10), release age with fixed `now_unix` (T11).
- Fixture layer: new `ci-update-components.yml` in pin and update modes; every existing fixture property (byte-exact, idempotent, one comment per line, CRLF, comments present, spans) runs over it (T12); the three intended snapshot diffs (T7).
- Toolkit e2e (component_updates.rs, credentials.rs): `--check` verify and exit codes, update modes vs plugin Findings, D37/D45 for the list (T13, T14).
- Live (`PIN_CI_LIVE`): gitlab.com tag list (T15), opt-in.
- Shell smoke (ci/smoke): N/A — it runs the released image; unchanged. Its second `--check` will re-resolve `main` once a release contains M4b-2 (risk 4).

### D. Behaviour table (component `h/p/n@V`, include `ref: V`; after today's gates: unparseable/templated host/host gate/templated reference — unchanged and first)

| Token V | Version comment c (D.2) | Mode | Requests | Row |
|---|---|---|---|---|
| SHA | none / prose / `a, b` / shared line / `comment_ok` false / c is SHA, `$…`, catalog-managed | any | none | `ok` (as today) |
| SHA | c | pin, `--check` | resolve c | `ok` if resolve(c) = V, else `pinned` (token → `…@resolve(c)`, comment kept) |
| SHA | c, `parse(c)` Some | `--update` | resolve c, list | pick → `updated` (token → SHA(t), comment item c → t); `Blocked(r)` → `skipped (r)`; none → as pin row |
| SHA | c branch-like (`parse(c)` None) | `--update` | resolve c | as pin row |
| catalog-managed (component) | — | any | none | `skipped (catalog-managed version)` |
| tag/branch | — | pin | resolve V | `pinned` `…@sha  # V` (appended after an existing comment) |
| `parse(V)` Some | — | `--update` | resolve V, list | `updated` `…@SHA(t)  # t` / `skipped (release age …)` / `pinned` |
| any | — | resolve error | — | `unresolved (<client text>)` (as today) |
| any | — | list error | — | `unresolved (tag list: <text>)` |

`--check` = dry run + exit 1 on any `pinned`/`updated` row (unchanged rule) ⇒ D14 verify. Component host = `parts.host`; include host = primary (`None`).

D.2 version comment: `version_comment(text, lines, t.line(), t.end())` when `t.comment_ok() && !t.shared_line()`.

### E. Scenario coverage (scenario → the one check)

| Scenario | Check |
|---|---|
| comment body found after token, last segment, tab/space rule | `existing_comment_table` |
| single item vs list/prose | `version_comment_table` |
| append after an existing comment, CRLF | `comment_insert_after_existing_comment`, `pin_appends_version_after_existing_comment` |
| G1 M2 on fixtures (3 snapshots) | T7 snapshot review + `pinned_ref_comments_present_over_all_fixtures` |
| tag list pagination per host | `tags_follow_x_next_page`, `fake_tag_list_pages_and_ids` |
| `order_by=version` query, D71 page URLs | `tags_query_is_version_desc_per_page_100`, plant T4(b) |
| tag dates annotated vs lightweight | `tags_created_at_annotated_and_lightweight` |
| list errors (404, malformed, 401, loop) | `tags_404_names_the_project`, `tags_malformed_bodies`, `tags_401_maps_like_resolve`, `tags_next_page_must_increase` |
| memo per (host, project), errors cached | `gitlab_tags_memoised_per_host_and_project`, `gitlab_tags_error_cached` |
| D45 on the list | `gitlab_tags_untrusted_host_names_the_global_config`, `update_tag_list_untrusted_host_names_the_global_config` |
| D37 job token only to CI_SERVER_HOST | `update_tag_list_job_token_only_to_ci_server_host` |
| host gate before any list request | `update_skips_disabled_host_without_request`, `repin_keeps_gates` |
| shared lines | `shared_line_*`, `sha_without_usable_comment_is_ok_without_request` |
| re-pin: match ok / moved → pinned / branch / flow | `repin_*` |
| comment ref missing → unresolved | `repin_comment_not_found_is_unresolved` |
| SHA without usable comment: ok, no request | `sha_without_usable_comment_is_ok_without_request`, `update_pinned_without_comment_stays_ok` |
| `--check` verify end to end, exit codes, no write | `check_verifies_comment_against_sha` |
| update unpinned / pinned (comment item) / include | `update_component_unpinned`, `update_component_pinned_rewrites_comment_item`, `update_include_unpinned_and_pinned` |
| semver ordering & allow_major consistent with images | `update_respects_allow_major`, `pick_dated_matches_brute_force` |
| catalog-managed & branches untouched by update | `update_branch_and_catalog_untouched` |
| release age known / no candidate / unknown allow / unknown block / primary label / off | T11 `age_*` |
| update modes rows = plugin Findings; JSON | `update_modes_rows_and_exit` + T12 json snapshots |
| byte-exact, idempotent update | T12 fixture properties (update mode) |
| list error → `tag list:` | `update_tag_list_error` |
| real gitlab.com list | `live_gitlab_component_tags` (opt-in) |
| README / spec | T16/T17 greps, anchors |

### Properties

- P-pick: ∀ cur, d, a, m over §G.2: `pick_dated` = brute force (oracle independent of `pick_latest_stable`'s loop: filter compatible-stable-greater (and major unless m), filter eligible by age rule, max by `docker::compare`).
- P-update-consistent: ∀ cur ∈ table, m: written version = `pick_latest_stable(cur, names(fake list), m)` (expectation computed from pin-core, not literals).
- P-idempotent/P-byte-exact/P-span/P-one-comment: existing fixture properties, now also in update mode over the new fixture.
- P-no-request: ∀ unverifiable SHA forms: `received_requests()` unchanged.
- P-toolkit-equiv: ∀ mode: toolkit JSON rows = plugin Findings (same policy) on (kind, status, reason, new).
- Literals only where they are the criterion: reason texts (`tag list: …`, release-age texts, D45), the appended comment bytes in T7.

### F. Snippets

F.1 edit.rs:

```rust
/// The body of the last comment on `line` after the token ending at
/// `token_end` (spec §6.2 `existing_comment`, M4b-2): the bytes after the
/// last `#` that follows a space or tab, leading spaces/tabs and trailing
/// whitespace trimmed (may be empty). `None` when no such `#` lies in
/// `token_end..line_end`, `token_end` is past the line end, or the line does
/// not exist.
pub fn existing_comment(text: &str, lines: &LineIndex, line: usize, token_end: usize) -> Option<std::ops::Range<usize>> {
    let line_end = lines.line_end(line)?;
    if token_end > line_end { return None; }
    let seg = &text.as_bytes()[token_end..line_end];
    let hash = (1..seg.len()).rev().find(|&i| seg[i] == b'#' && matches!(seg[i - 1], b' ' | b'\t'))?;
    let body = &text[token_end + hash + 1..line_end];
    let start = token_end + hash + 1 + (body.len() - body.trim_start_matches([' ', '\t']).len());
    let end = (token_end + hash + 1 + body.trim_end().len()).max(start);
    Some(start..end)
}

/// [`existing_comment`] when its body is one version item: non-empty and
/// free of whitespace and of `,#"'{}[]` (a coalesced `a, b` or prose is not).
pub fn version_comment(text: &str, lines: &LineIndex, line: usize, token_end: usize) -> Option<std::ops::Range<usize>> {
    let r = existing_comment(text, lines, line, token_end)?;
    let b = &text[r.clone()];
    (!b.is_empty() && !b.chars().any(|c| c.is_whitespace() || ",#\"'{}[]".contains(c))).then_some(r)
}

/// `"  # {orig}"` at the end of `line` (M4b-2, G1 review M2): unlike
/// [`trailing_comment`], also after an existing comment. `None` when the
/// line does not exist or `token_end` is past its end.
pub fn comment_insert(lines: &LineIndex, line: usize, token_end: usize, orig: &str) -> Option<Splice> {
    let line_end = lines.line_end(line)?;
    (token_end <= line_end).then(|| Splice::insert(line_end, format!("{COMMENT}{orig}")))
}
```

F.2 ver/age.rs:

```rust
/// The `--update` outcome over a dated tag list (M4b-2): the double-pick of
/// `decide_image` (M4b-1) for resolvers whose list carries dates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pick { Keep, To(String), Blocked(String) }

/// `tags` = (name, creation unix time; `None` = unknown). Guard iff
/// `u.min_age_days > 0`; an unknown date is old enough iff
/// `u.unknown_age == AgePolicy::Allow`. `host` names the reason.
pub fn pick_dated(cur: &str, tags: &[(String, Option<i64>)], u: &crate::run::UpdatePolicy, now_unix: i64, host: &str) -> Pick {
    use crate::ver::docker::pick_latest_stable;
    let names: Vec<String> = tags.iter().map(|t| t.0.clone()).collect();
    let Some(c) = pick_latest_stable(cur, &names, u.allow_major).filter(|c| c != cur) else { return Pick::Keep };
    if u.min_age_days == 0 { return Pick::To(c); }
    let days = u64::from(u.min_age_days);
    let old = |ts: Option<i64>| ts.map_or(u.unknown_age == crate::run::AgePolicy::Allow, |t| is_old_enough(t, now_unix, days));
    let aged: Vec<String> = tags.iter().filter(|t| old(t.1)).map(|t| t.0.clone()).collect();
    match pick_latest_stable(cur, &aged, u.allow_major) {
        Some(a) if a != cur => Pick::To(a),
        _ if tags.iter().any(|t| t.0 == c && t.1.is_none()) =>
            Pick::Blocked(format!("release age unknown ({host}; release_age.unknown = block)")),
        _ => Pick::Blocked(format!("release age: no candidate ≥ {days}d")),
    }
}
```

(The "unknown" text can only arise under `Block`: under `Allow` an unknown candidate is eligible.)

F.3 gitlab.rs (after T3's `get_page`):

```rust
/// All tags of `project` (M4b-2): `GET {base}/projects/{id}/repository/tags?order_by=version&sort=desc&per_page=100&page={n}`,
/// n = 1, then each `x-next-page` until it is absent or empty. Page URLs come from `base_url` only (D71).
/// 404 → `Unresolved("{project} not found")`; a body that is not an array, an item without `name` or
/// `commit.id`, or an `x-next-page` that is not an integer > n → `gitlab api: malformed response`;
/// other failures as [`GitLabClient::resolve`]. `created_at` null/unparseable → `None`.
pub async fn tags(&self, project: &str) -> Result<Vec<crate::git::Tag>, GitLabError> {
    let mut out = Vec::new();
    let mut page: u32 = 1;
    loop {
        let url = format!("{}/projects/{}/repository/tags?order_by=version&sort=desc&per_page=100&page={page}", self.base(), url_encode(project));
        let (body, next) = match self.get_page(&url).await {
            Ok(Some(p)) => p,
            Ok(None) => return Err(GitLabError::Unresolved(format!("{project} not found"))),
            Err(Lookup::Error(e)) => return Err(e),
            Err(_) => return Err(malformed_err()),
        };
        out.extend(parse_tags(&body)?);   // serde_json::Value walk; created_at via ver::age::parse_rfc3339_unix
        match next.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            None => return Ok(out),
            Some(n) => match n.parse::<u32>() { Ok(n) if n > page => page = n, _ => return Err(malformed_err()) },
        }
    }
}
```

F.4 run.rs: add `gitlab_tags: Memo<(String, String), Result<Vec<crate::git::Tag>, String>>` to `Memos` (`#[cfg(feature = "gitlab")]`), and

```rust
/// The tags of `project` on GitLab `host` (`None` = primary), memoised per
/// `(host, project)` with errors (§6.7); failures map like `gitlab_resolve` (D45).
#[cfg(feature = "gitlab")]
pub async fn gitlab_tags(&self, host: Option<&str>, project: &str) -> Result<Vec<crate::git::Tag>, String> {
    let hosts = self.gitlab().map_err(str::to_string)?;
    let host = host.unwrap_or(hosts.primary_host());
    self.memo.gitlab_tags.get((host.to_string(), project.to_string()), || async {
        let client = hosts.get(host).ok_or_else(|| format!("gitlab: no client for {host}"))?;
        client.tags(project).await.map_err(|e| self.not_trusted(host).unwrap_or_else(|| e.to_string()))
    }).await
}

/// The primary GitLab host (reason texts of includes).
pub fn gitlab_primary(&self) -> &str { &self.env.gitlab.primary }
```

F.5 discover.rs, end of `discover_with` (after the sort):

```rust
// M4b-2: a version comment is attributable only when its line holds one
// component/include target (coalesced `# a, b` and partial pins are not).
let mut per_line: HashMap<usize, usize> = HashMap::new();
for t in &out { if matches!(t, PinTarget::Component { .. } | PinTarget::IncludeRef { .. }) { *per_line.entry(t.line()).or_default() += 1; } }
for t in &mut out { if let PinTarget::Component { line, shared_line, .. } | PinTarget::IncludeRef { line, shared_line, .. } = t { *shared_line = per_line[line] > 1; } }
```

F.6 policy.rs:

Step 1 (T7): in `pinned()` replace `trailing_comment(src.text, &src.lines, t.line(), t.end(), orig)` by `comment_insert(&src.lines, t.line(), t.end(), orig)`.

Step 2–3 (T8):

```rust
/// The version a target stands for (M4b-2): the token, or — for a token that
/// is already a SHA — its line's version comment. `None` = nothing to
/// decide: `ok`, no request (a SHA without a usable comment).
struct Current<'a> { version: &'a str, pinned: Option<&'a str>, comment: Option<std::ops::Range<usize>> }

fn current<'a>(src: &'a Source<'_>, t: &PinTarget, token: &'a str) -> Option<Current<'a>> {
    if !is_commit_sha(token) { return Some(Current { version: token, pinned: None, comment: None }); }
    if !t.comment_ok() || t.shared_line() { return None; }
    let r = version_comment(src.text, &src.lines, t.line(), t.end())?;
    let v = &src.text[r.clone()];
    (!is_commit_sha(v) && !v.contains('$') && !is_catalog_managed(v))
        .then_some(Current { version: v, pinned: Some(token), comment: Some(r) })
}

enum RefDecision { Current, Pin { sha: String }, Update { version: String, sha: String }, Skip(String) }

async fn decide_ref(ctx: &Ctx, update: &UpdatePolicy, host: Option<&str>, project: &str, cur: &Current<'_>) -> Result<RefDecision, String> {
    let sha = ctx.gitlab_resolve(host, project, cur.version).await?;
    // T10 inserts the update branch here (step 4).
    Ok(if cur.pinned == Some(sha.as_str()) { RefDecision::Current } else { RefDecision::Pin { sha } })
}

/// `f` written: token → `new_value`; comment: insert `  # {version}` for an
/// unpinned token, replace the comment item for an updated pinned one,
/// nothing for a re-pin. A needed comment edit without `comment_ok` →
/// `skipped (no safe place for comment)` (unchanged rule).
fn written(mut f: Finding, src: &Source<'_>, t: &PinTarget, cur: &Current<'_>, new_value: &str, status: Status, version: &str) -> Finding {
    let comment = match &cur.comment {
        Some(r) if status == Status::Updated => Some(Splice::replace(r.start, r.end, version)),
        Some(_) => None,
        None => comment_insert(&src.lines, t.line(), t.end(), version),
    };
    if comment.is_some() && !t.comment_ok() {
        return with(f, Status::Skipped, Some("no safe place for comment".into()));
    }
    let new_token = requote(&src.text[t.start()..t.end()], new_value);
    f.status = status;
    f.edits = std::iter::once(Splice::replace(t.start(), t.end(), new_token.clone())).chain(comment).collect();
    f.new = Some(new_token);
    f
}
```

`resolve_component` after the templated-reference gate: `let Some(cur) = current(src, t, &parts.version) else { return with(f, Status::Ok, None) };` then `if cur.pinned.is_none() && is_catalog_managed(cur.version) { …catalog-managed… }`, then `match decide_ref(ctx, &ctx.update, Some(&parts.host), &parts.project, &cur).await` → `Err(e)` unresolved; `Current` ok; `Skip(r)` skipped; `Pin { sha }` → `written(f, src, t, &cur, &format!("{}/{}/{}@{sha}", parts.host, parts.project, parts.name), Status::Pinned, cur.version)`; `Update { version, sha }` → same with `Status::Updated, &version`. `resolve_include`: `current(src, t, value)` (None → ok), then the `$` check only for `cur.pinned.is_none()`, then `decide_ref(ctx, &ctx.update, None, project, &cur)`; new value = the SHA. `pinned()` is then unused → delete it in T8 (its T7 change moves into `written`).

Step 4 (T10), inside `decide_ref` after the resolve:

```rust
if update.enabled && ver::docker::parse(cur.version).is_some() {
    let tags = ctx.gitlab_tags(host, project).await.map_err(|e| format!("tag list: {e}"))?;
    let dated: Vec<(String, Option<i64>)> = tags.iter().map(|t| (t.name.clone(), t.created_unix)).collect();
    let label = host.unwrap_or(ctx.gitlab_primary());
    match pick_dated(cur.version, &dated, update, ctx.now_unix, label) {
        Pick::To(v) => {
            let sha = tags.iter().find(|t| t.name == v).map(|t| t.commit.clone()).unwrap_or_default();
            return Ok(RefDecision::Update { version: v, sha });
        }
        Pick::Blocked(r) => return Ok(RefDecision::Skip(r)),
        Pick::Keep => {}
    }
}
```

(`unwrap_or_default` never hits: `v` comes from `tags`; no panic path in production.)

### G. Test data

G.1 T1 tables (line 0, `token_end` = index after the token `x`):
- `existing_comment`: `x\n` → None; `x  # 1.0.0\n` → `1.0.0`; `x  # keep this note\n` → `keep this note`; `x  # note  # 1.0.0\n` → `1.0.0`; `x\t# v1\r\n` → `v1` (before `\r`); `x  #\n` → empty range; `xa#b\n` with token `xa` → None (no space before `#`); `"x#" #c` with token `"x#"` → `c`; `x  # 1.0.0   \n` → `1.0.0` (trailing spaces trimmed); token_end past line end → None.
- `version_comment`: `1.0.0`, `v1.2.3`, `main`, `feature/x` → Some; `keep this note`, `main, dev`, `a#b`, `b"}`, empty → None.
- `comment_insert`: `x  # keep\n` → insert at 8 `  # 1.0.0`; `x\r\n` → before `\r`; missing line → None.

G.2 T2: T = { `1.0.0`(old), `1.1.0`(old), `1.2.0`(unknown), `1.2.1`(young), `2.0.0`(old), `2.1.0`(unknown), `1.3.0rc1`(old, prerelease), `1.2.0-alpine`(old, suffix) } with NOW = 1_800_000_000, old = NOW − 400 d, young = NOW − 3 d, host label `gitlab.com`; C = {1.0.0, 1.1.0, 1.2.1, 2.0.0, main, 9.9.9}. `pick_dated_table` rows (cur, d, unknown, m → Pick): (1.0.0, 0, Allow, f) → To(1.2.1); (1.0.0, 14, Allow, f) → To(1.2.0); (1.0.0, 14, Block, f) → To(1.1.0); (1.1.0, 14, Block, f) → Blocked("release age: no candidate ≥ 14d"); (2.0.0, 14, Block, f) → Blocked("release age unknown (gitlab.com; release_age.unknown = block)"); (2.0.0, 14, Allow, f) → To(2.1.0); (1.0.0, 0, Allow, t) → To(2.1.0); (1.0.0, 14, Block, t) → To(2.0.0); (1.2.1, 0, Allow, f) → Keep (prerelease and suffix excluded); (main, 0, Allow, f) → Keep; (9.9.9, 0, Allow, t) → Keep. Brute force: `eligible = |n| parse(n) stable ∧ suffix/len compatible with cur ∧ compare(n, cur) = Greater ∧ (m ∨ major equal)`; `cand = max_by(compare) eligible`; `aged = eligible ∩ old-rule`; mapping as F.2.

G.3 T4 wiremock: page 1 `x-next-page: 2` items 1.0.0 (annotated, `created_at` "2020-01-01T00:00:00.000+02:00"), 1.1.0 (`created_at: null`); page 2 `x-next-page: 3`; page 3 `x-next-page: ""` (and a second variant without the header). Matchers on `query_param("order_by","version")`, `("sort","desc")`, `("per_page","100")`, `("page","n")`. Malformed: `{}`; `[{"name":"a"}]`; `[{"commit":{"id":"x"}}]`; next-page `1` on page 1; next-page `abc`. Link plant: page 1 also sends `Link: <http://127.0.0.1:9/…page=2>; rel="next"`.

G.4 FakeGitLab tag lists (OLD = "2020-01-01T00:00:00Z", YOUNG = "2999-01-01T00:00:00.000+02:00" (future: never old enough with real `now`), null = lightweight): `g%2Fp`: 1.0.0 OLD, 1.1.0 OLD, 1.2.0 YOUNG, 2.0.0 OLD, 1.3.0beta1 OLD, 1.2.0-alpine OLD. `g%2Fv`: v1.2.3 OLD, v1.3.0 null, v1.4.0 YOUNG, v2.0.0 OLD. `g%2Fmany`: 3.0.0 … 3.0.249 OLD (paging). `g%2Fbroken`: list → 500 (single tags resolve as for any project). Commit id of every item = `fake_hex("{p}@{name}", 40)` (= the single-tag endpoint). T11 uses fixed `now_unix` = `parse_rfc3339_unix("2026-11-20T00:00:00Z")` so OLD is old and YOUNG is young; d = 14 / 400. Expected with real now and d = 0 (fixtures): cur 1.0.0 → 1.2.0; cur v1.2.3 → v1.4.0; with `--update-major`: 1.0.0 → 2.0.0, v1.2.3 → v2.0.0.

G.5 `ci-update-components.yml` (S(p,r) = `fake_hex("{p}@{r}", 40)`, computed once and pasted; SHA0 = `e3262fdd0914fa823210cdb79a8c421e2cef79d8`):

```yaml
# M4b-2: component/include updates and comment-aware re-pin
component: gitlab.com/g/p/root@1.0.0
include:
  - component: gitlab.com/g/v/vee@v1.2.3
  - component: gitlab.com/g/p/same@<S(g%2Fp,1.0.0)>  # 1.0.0
  - component: gitlab.com/g/p/moved@<SHA0>  # 1.1.0
  - component: gitlab.com/g/p/noted@1.0.0  # keep this note
  - component: gitlab.com/g/p/bare@<SHA0>
  - component: gitlab.com/g/p/prose@<SHA0>  # keep this note
  - component: gitlab.com/g/p/branch@<S(g%2Fp,main)>  # main
  - component: gitlab.com/g/p/cat@~latest
  - project: g/v
    ref: v1.2.3
  - project: g/v
    ref: <S(g%2Fv,v1.2.3)>  # v1.2.3
---
include: [{ project: g/a, ref: <SHA0> }, { project: g/b, ref: <SHA0> }]  # main, dev
```

Expected pin mode (1-based lines): 2 pinned `# 1.0.0`; 4 pinned `# v1.2.3`; 5 ok; 6 pinned (re-pin to S(g%2Fp,1.1.0), comment kept); 7 pinned, `  # 1.0.0` appended after `# keep this note`; 8 ok; 9 ok (prose); 10 ok; 11 skipped (catalog-managed version); 13 pinned `# v1.2.3`; 15 ok; 17 two ok (shared line). Update mode: 2 updated → S(g%2Fp,1.2.0) `# 1.2.0`; 4 updated → S(g%2Fv,v1.4.0) `# v1.4.0`; 5 updated, comment item 1.0.0 → 1.2.0; 6 updated → 1.2.0 (comment item 1.1.0 → 1.2.0); 7 updated, `  # 1.2.0` appended; 8, 9 ok; 10 pinned? no: `main` resolves to S(g%2Fp,main) = token → ok; 11 skipped; 13 updated `# v1.4.0`; 15 updated, item v1.2.3 → v1.4.0; 17 ok ×2. The second run of each mode is all settled (`ok`) — the idempotence property.

### H. Spec rows (exact)

`| D75 | M4b-2 comment model: pin appends `  # <ver>` at the line end, also after an existing comment (G1 review M2). A pinned SHA's version is its line's last comment segment when that is one item (no whitespace, `,`, `#`, quotes, brackets), the target's comment place is safe and no other component/include target shares the line; otherwise the SHA is `ok` without a request. Such a ref is re-resolved every run: a different SHA is a `pinned` row (re-pin, comment kept), so `--check` exits 1 (D14 verify). `--update` bumps pinned and unpinned components and includes; for a pinned ref the comment item is replaced | planner (M4b-2 plan), main | mirrors image re-pin; no new status; Renovate does not read these forms (§2) |`

`| D76 | GitLab tag list: `GET /projects/:id/repository/tags?order_by=version&sort=desc&per_page=100&page=n`, all pages via `x-next-page` (must increase), page URLs from the base URL only (D71); memo `(host, project)` with errors; candidate = `ver::docker::pick_latest_stable` over the names (GitLab's order not relied on); the picked tag's SHA is the list's `commit.id`; errors `tag list: {e}` | planner (M4b-2 plan) | same versioning as images; no response URL is followed; one request fewer per update |`

`| D77 | Release age for GitLab tags: the tag's `created_at`; null (lightweight tag) or unparseable → unknown → `release_age.unknown` (`allow`: eligible; `block`: not; `skipped (release age unknown ({host}; release_age.unknown = block))` when the newest candidate is unknown and nothing older qualifies). Guard iff `min_age_days > 0`. `pick_dated` (pin-core `ver::age`) is the shared double-pick | planner (M4b-2 plan); owner may revise (commit date / Releases API) | spec §6.8; the commit date can make a fresh release look old |`

### I. Interactions with the variable-resolution (V) and projects-policy (P) designs (worktree vars, 807820f) — for sequencing, not planned here

- **M-C** (P §8.9: `Ctx` loses `pub update`, gains `Decision`): M4b-2's `decide_ref` takes `&UpdatePolicy`; M-C changes its two call sites (`resolve_component`, `resolve_include`) to pass the per-target `Decision.update` (subject `plugin = gitlab-ci`, kind `component`/`include`, `where = literal`). `[update]`/`[release_age]` → `[pin]` renames README wording M4b-2 adds (T16).
- **M-V** (P §8.7, line ~912 "Components and includes have no update yet (M4b-2)"): stale after M4b-2. `style = version` must decide what `--update` does for components/includes (P currently writes "written as `repo:new` without digest" for images only). Flag to the designs' owner.
- **M-O** (P §10.6 reason classes, "each skip carries its class where it is written"): M4b-2 adds creation sites to classify: component/include `release age …` skips → `policy`; `tag list: …` unresolved → `error`; D45 via the list → `trust`; re-pin `pinned` rows have no class (not skipped). The end-of-run summary counts them. No new JSON key from M4b-2, so no schema conflict.
- **M-P/M-O/M-C snapshot changes** (JSON `projects`, `warnings`, `reason_class`): touch pin-toolkit json snapshots; M4b-2 changes none of the existing ones and adds 4 toolkit snapshots (ci-update-components) — whichever lands second regenerates only those. M4b-2's three changed snapshots are pin-gitlab-ci `pin__file` (no overlap).
- **V1 baseline (V §15.1: the commit V1a starts from)**: will contain M4b-2's behaviour (re-pin requests for pinned refs with comments, appended comments). VG4/S14 zero-drift is measured against it, so M4b-2 must merge before V1a starts, or V1a's baseline moves. V1c (computed component host) must route its composed host through the same gate → `decide_ref` path; nothing in M4b-2 bypasses the gate.
- **V1d sharing / one row per group**: a version comment sits at the edit site; V must keep "comment at the line of the edited token", which `written` already does per target.

### Planted violations (tick in the commit body when the red was seen)

- [x] T1 a/b/c · [x] T2 a/b/c · [x] T3 · [x] T4 a/b/c · [x] T5 a/b · [x] T6 · [x] T7 a/b · [x] T8 a/b/c/d · [x] T9 · [x] T10 a/b/c · [x] T11 a/b · [x] T12 a/b/c · [x] T13 a/b · [ ] T14 · [ ] T15 (live) · [ ] T16

### Coverage gap (run by a human)

- gitlab.com: the real tag list (paging beyond one page, `x-next-page` behaviour, `created_at` on real component releases) — T15 opt-in; not in CI.
- The CI smoke and dogfood jobs run the released image: M4b-2 is exercised there only after a release. Then the smoke's second `--check` re-resolves `ref: …  # main` (risk 4).
- Job-token access to `/repository/tags` on gitlab.com (documented in GitLab's job-token endpoint list, READ_REPOSITORIES) — proven only by wiremock locally.
- GitLab CI's acceptance of a pinned component with a two-comment line (`# keep this note  # 1.0.0`) — plain YAML comment, scanner-verified only.

### Risks

1. Hand-written one-word comments after a pinned SHA (`# TODO`, `# pinned`) are read as versions: the run reports `unresolved (… not found …)`, exit 1 (loud, not silent; owner question 3).
2. Every run now makes one GitLab request per pinned ref with a version comment (memoised per `(host, project, ref)`); rate limits on large repos (mirrors images).
3. Branch comments (`# main`) re-pin to the branch head every run; `--check` fails after each push to that branch (owner question 4).
4. ci/smoke: after the next release, the second `--check` races with a push to `main` between the two runs (the smoke already warns for the first run).
5. `ver::docker::parse` strips `v`: a project mixing `v1.2.3` and `1.3.0` tags can bump across the series (same as images).
6. Lines where pinned and unpinned refs share a flow line keep `ok` without verification (shared_line); documented limitation.
7. T6's new field may break exhaustive patterns in tests (mechanical `..` edits, listed).

### Open questions

1. (owner) A pinned SHA no longer matches its version comment: re-pin it on a normal run (like images; `--check` fails) — or never rewrite and report an error so a human looks first? Planner's call: re-pin.
2. (owner) Lightweight GitLab tags have no creation date. Treat as unknown age (default: allowed; with `release_age.unknown = block`: skipped), use the commit date (may make a fresh release look old), or ask the Releases API (one extra request per project)? Planner's call: unknown.
3. (owner) A one-word comment after a pinned SHA is read as its version (a stray `# TODO` then fails the run). Acceptable, or only accept comments that look like a version? Planner's call: accept, document.
4. (owner) Include pinned to a branch (`ref: <sha>  # main`): refresh to the newest commit on every run (like `alpine:latest@sha256:…`), or only verify version-like comments and leave branches frozen? Planner's call: refresh.
5. (parent) Security review of T4/T5/T14 (new credentialed endpoint) before merge — planner suggests one review of the pin-core diff.
6. (parent) Forward §I to the variable/policy designs' owner (P §8.7 line ~912 is stale after M4b-2; M-O must classify the new reason sites; V1 baseline must include M4b-2).
